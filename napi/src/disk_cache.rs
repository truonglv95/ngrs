//! Single-file crash-safe persistent disk cache (`.angular/cache/ngrs-cache.bin`).
//!
//! Consolidates all `@ngrs/*` caches (`program`, `linker`, `sass`, `global-sass`, `fonts`,
//! `bun-test`) into a single binary append-log + atomic-compacting store per workspace — matching
//! `@angular/build`'s single-store `.angular/cache` footprint while avoiding external C/LMDB/SQLite
//! build dependencies across all 8 OS/CPU N-API targets.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, RwLock};
use std::time::UNIX_EPOCH;

const FILE_MAGIC: &[u8; 8] = b"NGRSC001";
const RECORD_SYNC: u8 = 0xA5;
const KIND_PUT: u8 = 0x01;
const KIND_DELETE: u8 = 0x02;
const MAX_KEY_BYTES: usize = 64 * 1024;
const MAX_VAL_BYTES: usize = 512 * 1024 * 1024;
const COMPACT_MIN_DEAD_BYTES: usize = 4 * 1024 * 1024;

#[derive(Default)]
struct CacheInner {
    entries: HashMap<String, Arc<[u8]>>,
    live_bytes: usize,
    dead_bytes: usize,
    synced_len: u64,
    synced_mtime_ns: u128,
}

pub struct NativeDiskCache {
    file_path: PathBuf,
    inner: RwLock<CacheInner>,
    write_lock: Mutex<()>,
}

static GLOBAL_CACHES: LazyLock<Mutex<HashMap<PathBuf, Arc<NativeDiskCache>>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

#[inline]
fn fnv1a_64_record(kind: u8, key: &[u8], val: &[u8]) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    let mut h = OFFSET;
    h ^= u64::from(kind);
    h = h.wrapping_mul(PRIME);
    for &b in key {
        h ^= u64::from(b);
        h = h.wrapping_mul(PRIME);
    }
    for &b in val {
        h ^= u64::from(b);
        h = h.wrapping_mul(PRIME);
    }
    h
}

#[inline]
fn composite_key(namespace: &str, key: &str) -> String {
    let mut out = String::with_capacity(namespace.len() + 1 + key.len());
    out.push_str(namespace);
    out.push('\0');
    out.push_str(key);
    out
}

fn file_len_and_mtime_ns(path: &Path) -> Option<(u64, u128)> {
    let meta = fs::metadata(path).ok()?;
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    Some((meta.len(), mtime_ns))
}

fn is_stop_dir(path: &Path) -> bool {
    let norm = path.to_string_lossy().replace('\\', "/");
    let trimmed = norm.trim_end_matches('/');
    if trimmed.is_empty() || (trimmed.len() == 2 && trimmed.as_bytes()[1] == b':') {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "/users" | "/home" | "/var" | "/private" | "/tmp" | "/private/tmp" | "/private/var"
    ) {
        return true;
    }
    for prefix in ["/users/", "/home/"] {
        if let Some(rest) = lower.strip_prefix(prefix)
            && !rest.is_empty()
            && !rest.contains('/')
        {
            return true;
        }
    }
    for env_key in ["HOME", "USERPROFILE"] {
        if let Ok(home) = std::env::var(env_key) {
            let home_norm = home.replace('\\', "/");
            let home_trimmed = home_norm.trim_end_matches('/');
            if !home_trimmed.is_empty() && trimmed.eq_ignore_ascii_case(home_trimmed) {
                return true;
            }
        }
    }
    false
}

/// Maps any workspace root, subproject root, `.angular/cache` directory, or legacy
/// `.angular/cache/<subdir>` path to `<workspaceRoot>/.angular/cache/ngrs-cache.bin` (or
/// `<customDir>/ngrs-cache.bin` when an explicit non-project cache directory is supplied).
pub fn resolve_cache_bin_path(dir_or_root: &str) -> PathBuf {
    let raw = Path::new(dir_or_root);
    if raw
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n == "ngrs-cache.bin")
    {
        return raw.to_path_buf();
    }

    let norm = dir_or_root.replace('\\', "/");
    if let Some(idx) = norm.find("/.angular/cache") {
        let prefix = &norm[..idx + "/.angular/cache".len()];
        return PathBuf::from(prefix).join("ngrs-cache.bin");
    }

    let is_project_or_workspace = [
        "angular.json",
        "nx.json",
        "pnpm-workspace.yaml",
        "package.json",
        "tsconfig.json",
        "tsconfig.app.json",
    ]
    .iter()
    .any(|marker| raw.join(marker).exists());

    if is_project_or_workspace {
        let mut cur: Option<&Path> = Some(raw);
        let mut nearest_pkg: Option<PathBuf> = None;
        for _ in 0..12 {
            let Some(dir) = cur else {
                break;
            };
            if is_stop_dir(dir) {
                break;
            }
            if ["angular.json", "nx.json", "pnpm-workspace.yaml"]
                .iter()
                .any(|m| dir.join(m).exists())
            {
                return dir.join(".angular").join("cache").join("ngrs-cache.bin");
            }
            if nearest_pkg.is_none() && dir.join("package.json").exists() {
                nearest_pkg = Some(dir.to_path_buf());
            }
            cur = dir.parent();
        }
        let ws_root = nearest_pkg.unwrap_or_else(|| raw.to_path_buf());
        return ws_root
            .join(".angular")
            .join("cache")
            .join("ngrs-cache.bin");
    }

    raw.join("ngrs-cache.bin")
}

impl NativeDiskCache {
    pub fn open_for(dir_or_root: &str) -> Arc<Self> {
        let file_path = resolve_cache_bin_path(dir_or_root);
        let canon_key = if let Some(parent) = file_path.parent() {
            fs::canonicalize(parent)
                .map(|p| p.join("ngrs-cache.bin"))
                .unwrap_or_else(|_| file_path.clone())
        } else {
            file_path.clone()
        };

        {
            let guard = GLOBAL_CACHES.lock().unwrap();
            if let Some(existing) = guard.get(&canon_key) {
                return Arc::clone(existing);
            }
        }

        let instance = Arc::new(Self {
            file_path: canon_key.clone(),
            inner: RwLock::new(CacheInner::default()),
            write_lock: Mutex::new(()),
        });
        instance.sync_from_disk();

        let mut guard = GLOBAL_CACHES.lock().unwrap();
        Arc::clone(guard.entry(canon_key).or_insert(instance))
    }

    fn parse_slice_into(buf: &[u8], state: &mut CacheInner) {
        let mut pos = 0usize;
        while pos < buf.len() {
            if pos + FILE_MAGIC.len() <= buf.len() && &buf[pos..pos + FILE_MAGIC.len()] == FILE_MAGIC
            {
                pos += FILE_MAGIC.len();
                continue;
            }
            // Need at least 1 (sync) + 1 (kind) + 4 (key_len) + 4 (val_len) + 8 (checksum) = 18 bytes
            if pos + 18 > buf.len() || buf[pos] != RECORD_SYNC {
                break;
            }
            let kind = buf[pos + 1];
            if kind != KIND_PUT && kind != KIND_DELETE {
                break;
            }
            let key_len = u32::from_le_bytes([buf[pos + 2], buf[pos + 3], buf[pos + 4], buf[pos + 5]])
                as usize;
            let val_len = u32::from_le_bytes([buf[pos + 6], buf[pos + 7], buf[pos + 8], buf[pos + 9]])
                as usize;
            if key_len > MAX_KEY_BYTES || val_len > MAX_VAL_BYTES {
                break;
            }
            let checksum = u64::from_le_bytes([
                buf[pos + 10],
                buf[pos + 11],
                buf[pos + 12],
                buf[pos + 13],
                buf[pos + 14],
                buf[pos + 15],
                buf[pos + 16],
                buf[pos + 17],
            ]);
            let record_end = match (pos + 18).checked_add(key_len).and_then(|n| n.checked_add(val_len))
            {
                Some(end) if end <= buf.len() => end,
                _ => break, // Truncated tail record — stop cleanly
            };
            let key_bytes = &buf[pos + 18..pos + 18 + key_len];
            let val_bytes = &buf[pos + 18 + key_len..record_end];
            if fnv1a_64_record(kind, key_bytes, val_bytes) != checksum {
                break; // Corrupted tail record — stop cleanly
            }
            if let Ok(key_str) = std::str::from_utf8(key_bytes) {
                let record_wire_len = 18 + key_len + val_len;
                if kind == KIND_PUT {
                    let arc_val: Arc<[u8]> = Arc::from(val_bytes);
                    if let Some(prev) = state.entries.insert(key_str.to_owned(), arc_val) {
                        let prev_wire = 18 + key_len + prev.len();
                        state.live_bytes = state.live_bytes.saturating_sub(prev_wire);
                        state.dead_bytes += prev_wire;
                    }
                    state.live_bytes += record_wire_len;
                } else if let Some(prev) = state.entries.remove(key_str) {
                    let prev_wire = 18 + key_len + prev.len();
                    state.live_bytes = state.live_bytes.saturating_sub(prev_wire);
                    state.dead_bytes += prev_wire + record_wire_len;
                }
            }
            pos = record_end;
        }
    }

    pub fn sync_from_disk(&self) {
        let Some((disk_len, disk_mtime_ns)) = file_len_and_mtime_ns(&self.file_path) else {
            return;
        };
        {
            let r = self.inner.read().unwrap();
            if r.synced_len == disk_len && r.synced_mtime_ns == disk_mtime_ns {
                return;
            }
        }

        let mut w = self.inner.write().unwrap();
        if w.synced_len == disk_len && w.synced_mtime_ns == disk_mtime_ns {
            return;
        }

        // Incremental tail read if file strictly grew!
        if w.synced_len > 0 && disk_len > w.synced_len {
            if let Ok(mut f) = File::open(&self.file_path)
                && f.seek(SeekFrom::Start(w.synced_len)).is_ok()
            {
                let mut tail = Vec::with_capacity((disk_len - w.synced_len) as usize);
                if f.read_to_end(&mut tail).is_ok() {
                    Self::parse_slice_into(&tail, &mut w);
                    w.synced_len = disk_len;
                    w.synced_mtime_ns = disk_mtime_ns;
                    return;
                }
            }
        }

        // Full reload (initial open or after atomic compaction by another process)
        if let Ok(bytes) = fs::read(&self.file_path) {
            let mut fresh = CacheInner::default();
            Self::parse_slice_into(&bytes, &mut fresh);
            fresh.synced_len = disk_len;
            fresh.synced_mtime_ns = disk_mtime_ns;
            *w = fresh;
        }
    }

    pub fn get_bytes(&self, namespace: &str, key: &str) -> Option<Arc<[u8]>> {
        let full_key = composite_key(namespace, key);
        if let Some(hit) = self.inner.read().unwrap().entries.get(&full_key) {
            return Some(Arc::clone(hit));
        }
        // Check if another worker process appended since our last sync
        self.sync_from_disk();
        self.inner.read().unwrap().entries.get(&full_key).cloned()
    }

    pub fn get_string(&self, namespace: &str, key: &str) -> Option<String> {
        let bytes = self.get_bytes(namespace, key)?;
        std::str::from_utf8(&bytes).ok().map(str::to_owned)
    }

    fn encode_put_record(out: &mut Vec<u8>, full_key: &str, val: &[u8]) {
        let key_bytes = full_key.as_bytes();
        if key_bytes.len() > MAX_KEY_BYTES || val.len() > MAX_VAL_BYTES {
            return;
        }
        let checksum = fnv1a_64_record(KIND_PUT, key_bytes, val);
        out.reserve(18 + key_bytes.len() + val.len());
        out.push(RECORD_SYNC);
        out.push(KIND_PUT);
        out.extend_from_slice(&(key_bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&(val.len() as u32).to_le_bytes());
        out.extend_from_slice(&checksum.to_le_bytes());
        out.extend_from_slice(key_bytes);
        out.extend_from_slice(val);
    }

    pub fn set_bytes(&self, namespace: &str, key: &str, val: &[u8]) {
        self.set_batch_bytes(namespace, &[(key, val)]);
    }

    pub fn set_batch_bytes(&self, namespace: &str, items: &[(&str, &[u8])]) {
        if items.is_empty() {
            return;
        }

        let mut wire_buf = Vec::new();
        let should_compact;

        {
            let _guard = self.write_lock.lock().unwrap();
            let file_exists_non_empty = self
                .file_path
                .metadata()
                .map(|m| m.len() > 0)
                .unwrap_or(false);
            if !file_exists_non_empty {
                if let Some(parent) = self.file_path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                wire_buf.extend_from_slice(FILE_MAGIC);
            }

            {
                let mut w = self.inner.write().unwrap();
                for &(k, v) in items {
                    let full_key = composite_key(namespace, k);
                    if full_key.len() > MAX_KEY_BYTES || v.len() > MAX_VAL_BYTES {
                        continue;
                    }
                    if let Some(existing) = w.entries.get(&full_key)
                        && existing.as_ref() == v
                    {
                        continue;
                    }
                    Self::encode_put_record(&mut wire_buf, &full_key, v);
                    let record_wire = 18 + full_key.len() + v.len();
                    if let Some(prev) = w.entries.insert(full_key.clone(), Arc::from(v)) {
                        let prev_wire = 18 + full_key.len() + prev.len();
                        w.live_bytes = w.live_bytes.saturating_sub(prev_wire);
                        w.dead_bytes += prev_wire;
                    }
                    w.live_bytes += record_wire;
                }
                should_compact = w.dead_bytes >= COMPACT_MIN_DEAD_BYTES
                    && w.dead_bytes > w.live_bytes / 2;
            }

            if wire_buf.is_empty() || wire_buf.as_slice() == FILE_MAGIC {
                return;
            }

            if let Ok(mut f) = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.file_path)
            {
                let _ = f.write_all(&wire_buf);
                let _ = f.flush();
            }

            if should_compact {
                self.compact_locked();
            } else if let Some((len, mtime_ns)) = file_len_and_mtime_ns(&self.file_path) {
                let mut w = self.inner.write().unwrap();
                w.synced_len = len;
                w.synced_mtime_ns = mtime_ns;
            }
        }
    }

    fn compact_locked(&self) {
        let Some(parent) = self.file_path.parent() else {
            return;
        };
        let tmp_name = format!(
            "ngrs-cache.bin.tmp.{}.{:?}",
            std::process::id(),
            std::thread::current().id()
        )
        .replace(|c: char| !c.is_ascii_alphanumeric() && c != '.' && c != '-', "_");
        let tmp_path = parent.join(tmp_name);

        let snapshot_bytes = {
            let r = self.inner.read().unwrap();
            let mut buf = Vec::with_capacity(FILE_MAGIC.len() + r.live_bytes);
            buf.extend_from_slice(FILE_MAGIC);
            for (k, v) in &r.entries {
                Self::encode_put_record(&mut buf, k, v);
            }
            buf
        };

        if fs::write(&tmp_path, &snapshot_bytes).is_ok() {
            if fs::rename(&tmp_path, &self.file_path).is_ok() {
                if let Some((len, mtime_ns)) = file_len_and_mtime_ns(&self.file_path) {
                    let mut w = self.inner.write().unwrap();
                    w.dead_bytes = 0;
                    w.synced_len = len;
                    w.synced_mtime_ns = mtime_ns;
                }
            } else {
                let _ = fs::remove_file(&tmp_path);
            }
        }
    }

    pub fn stats(&self) -> (String, u32, u64) {
        self.sync_from_disk();
        let file_size = fs::metadata(&self.file_path).map_or(0, |m| m.len());
        let count = self.inner.read().unwrap().entries.len() as u32;
        (self.file_path.to_string_lossy().into_owned(), count, file_size)
    }
}

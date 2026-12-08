//! Single-file crash-safe persistent disk cache (`.angular/cache/ngrs-cache.bin`).
//!
//! Consolidates all `@ngrs/*` caches (`program`, `linker`, `sass`, `global-sass`, `fonts`,
//! `bun-test`) into a single binary append-log + atomic-compacting store per workspace — matching
//! `@angular/build`'s single-store `.angular/cache` footprint while avoiding external C/LMDB/SQLite
//! build dependencies across all 8 OS/CPU N-API targets.

use indexmap::IndexMap;
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, RwLock};
use std::time::UNIX_EPOCH;

const FILE_MAGIC: &[u8; 8] = b"NGRSC001";
const RECORD_SYNC: u8 = 0xA5;
const KIND_PUT: u8 = 0x01;
const KIND_DELETE: u8 = 0x02;
const MAX_KEY_BYTES: usize = 64 * 1024;
const MAX_VAL_BYTES: usize = 512 * 1024 * 1024;
const EAGER_INLINE_VAL_BYTES: usize = 4 * 1024;
const COMPACT_MIN_DEAD_BYTES: usize = 4 * 1024 * 1024;
const DEFAULT_MAX_LIVE_BYTES: usize = 512 * 1024 * 1024;

#[derive(Clone)]
enum CacheEntry {
    InMemory(Arc<[u8]>),
    OnDisk {
        val_offset: u64,
        val_len: u32,
        checksum: u64,
    },
}

impl CacheEntry {
    #[inline]
    fn val_len(&self) -> usize {
        match self {
            Self::InMemory(b) => b.len(),
            Self::OnDisk { val_len, .. } => *val_len as usize,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamespaceCacheStats {
    pub namespace: String,
    pub entry_count: u32,
    pub live_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DetailedDiskCacheStats {
    pub file_path: String,
    pub entry_count: u32,
    pub file_size_bytes: u64,
    pub live_bytes: u64,
    pub dead_bytes: u64,
    pub max_bytes: u64,
    pub namespaces: Vec<NamespaceCacheStats>,
}

#[derive(Default)]
struct CacheInner {
    entries: IndexMap<String, CacheEntry>,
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

pub fn configured_max_live_bytes() -> usize {
    if let Ok(raw_bytes) = std::env::var("NGRS_CACHE_MAX_BYTES")
        && let Ok(parsed) = raw_bytes.trim().parse::<usize>()
    {
        return parsed;
    }
    if let Ok(raw_mb) = std::env::var("NGRS_CACHE_MAX_MB")
        && let Ok(parsed_mb) = raw_mb.trim().parse::<usize>()
    {
        return parsed_mb.saturating_mul(1024 * 1024);
    }
    DEFAULT_MAX_LIVE_BYTES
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
                .map(crate::strip_windows_verbatim_path)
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

    fn parse_reader_into(file: File, start_offset: u64, file_len: u64, state: &mut CacheInner) {
        let mut reader = BufReader::with_capacity(64 * 1024, file);
        let mut pos = start_offset;
        let mut header = [0u8; 18];
        let mut key_buf = Vec::with_capacity(256);

        while pos < file_len {
            // Check for 8-byte `NGRSC001` file header magic at offset 0 (or concatenated segments).
            if pos + (FILE_MAGIC.len() as u64) <= file_len {
                let mut first = [0u8; 1];
                if reader.read_exact(&mut first).is_err() {
                    break;
                }
                if first[0] == FILE_MAGIC[0] {
                    let mut rest_magic = [0u8; 7];
                    if reader.read_exact(&mut rest_magic).is_ok()
                        && rest_magic == FILE_MAGIC[1..]
                    {
                        pos += FILE_MAGIC.len() as u64;
                        continue;
                    }
                    break;
                }
                if first[0] != RECORD_SYNC || pos + 18 > file_len {
                    break;
                }
                header[0] = RECORD_SYNC;
                if reader.read_exact(&mut header[1..18]).is_err() {
                    break;
                }
            } else {
                break;
            }

            let kind = header[1];
            if kind != KIND_PUT && kind != KIND_DELETE {
                break;
            }
            let key_len =
                u32::from_le_bytes([header[2], header[3], header[4], header[5]]) as usize;
            let val_len =
                u32::from_le_bytes([header[6], header[7], header[8], header[9]]) as usize;
            if key_len > MAX_KEY_BYTES || val_len > MAX_VAL_BYTES {
                break;
            }
            let checksum = u64::from_le_bytes([
                header[10], header[11], header[12], header[13], header[14], header[15], header[16],
                header[17],
            ]);
            let Some(val_offset) = pos.checked_add(18).and_then(|n| n.checked_add(key_len as u64))
            else {
                break;
            };
            let Some(record_end) = val_offset.checked_add(val_len as u64) else {
                break;
            };
            if record_end > file_len {
                break; // Truncated tail record — stop cleanly
            }

            key_buf.resize(key_len, 0);
            if reader.read_exact(&mut key_buf).is_err() {
                break;
            }

            // Small payloads (<= 4 KiB) are already inside the 64 KiB BufReader buffer — verify &
            // retain immediately. Large payloads (e.g. multi-MB `program` / `linker` blobs) stay
            // lazy on disk via O(1) `seek_relative` until actually requested!
            let entry_opt = if val_len <= EAGER_INLINE_VAL_BYTES || kind == KIND_DELETE {
                let mut val_buf = vec![0u8; val_len];
                if reader.read_exact(&mut val_buf).is_err() {
                    break;
                }
                if fnv1a_64_record(kind, &key_buf, &val_buf) != checksum {
                    break; // Corrupted tail record — stop cleanly
                }
                Some(CacheEntry::InMemory(Arc::from(val_buf)))
            } else {
                if reader.seek_relative(val_len as i64).is_err() {
                    break;
                }
                Some(CacheEntry::OnDisk {
                    val_offset,
                    val_len: val_len as u32,
                    checksum,
                })
            };

            if let (Ok(key_str), Some(entry)) = (std::str::from_utf8(&key_buf), entry_opt) {
                let record_wire_len = 18 + key_len + val_len;
                if kind == KIND_PUT {
                    if let Some(prev) = state.entries.shift_remove(key_str) {
                        let prev_wire = 18 + key_len + prev.val_len();
                        state.live_bytes = state.live_bytes.saturating_sub(prev_wire);
                        state.dead_bytes += prev_wire;
                    }
                    state.entries.insert(key_str.to_owned(), entry);
                    state.live_bytes += record_wire_len;
                } else if let Some(prev) = state.entries.shift_remove(key_str) {
                    let prev_wire = 18 + key_len + prev.val_len();
                    state.live_bytes = state.live_bytes.saturating_sub(prev_wire);
                    state.dead_bytes += prev_wire + record_wire_len;
                }
            }
            pos = record_end;
        }
    }

    fn read_on_disk_value(
        file_path: &Path,
        full_key: &str,
        val_offset: u64,
        val_len: u32,
        checksum: u64,
    ) -> Option<Arc<[u8]>> {
        let mut f = File::open(file_path).ok()?;
        f.seek(SeekFrom::Start(val_offset)).ok()?;
        let mut buf = vec![0u8; val_len as usize];
        f.read_exact(&mut buf).ok()?;
        if fnv1a_64_record(KIND_PUT, full_key.as_bytes(), &buf) != checksum {
            return None;
        }
        Some(Arc::from(buf))
    }

    pub fn sync_from_disk(&self) {
        let Some((disk_len, disk_mtime_ns)) = file_len_and_mtime_ns(&self.file_path) else {
            if self.inner.read().unwrap().synced_len > 0 {
                let mut w = self.inner.write().unwrap();
                if file_len_and_mtime_ns(&self.file_path).is_none() {
                    *w = CacheInner::default();
                }
            }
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

        // Incremental tail scan if file strictly grew!
        if w.synced_len > 0 && disk_len > w.synced_len {
            if let Ok(mut f) = File::open(&self.file_path)
                && f.seek(SeekFrom::Start(w.synced_len)).is_ok()
            {
                let start = w.synced_len;
                Self::parse_reader_into(f, start, disk_len, &mut w);
                w.synced_len = disk_len;
                w.synced_mtime_ns = disk_mtime_ns;
                return;
            }
        }

        // Full header-index reload (skips reading >4 KiB payloads via O(1) seek_relative!)
        if let Ok(f) = File::open(&self.file_path) {
            let mut fresh = CacheInner::default();
            Self::parse_reader_into(f, 0, disk_len, &mut fresh);
            fresh.synced_len = disk_len;
            fresh.synced_mtime_ns = disk_mtime_ns;
            *w = fresh;
        }
    }

    fn lookup_entry(&self, full_key: &str) -> Option<Arc<[u8]>> {
        let lazy_spec = {
            let r = self.inner.read().unwrap();
            match r.entries.get(full_key)? {
                CacheEntry::InMemory(arc) => return Some(Arc::clone(arc)),
                CacheEntry::OnDisk {
                    val_offset,
                    val_len,
                    checksum,
                } => (*val_offset, *val_len, *checksum),
            }
        };

        let arc = Self::read_on_disk_value(
            &self.file_path,
            full_key,
            lazy_spec.0,
            lazy_spec.1,
            lazy_spec.2,
        )?;

        let mut w = self.inner.write().unwrap();
        if let Some(slot) = w.entries.get_mut(full_key)
            && matches!(
                slot,
                CacheEntry::OnDisk {
                    val_offset,
                    checksum,
                    ..
                } if *val_offset == lazy_spec.0 && *checksum == lazy_spec.2
            )
        {
            *slot = CacheEntry::InMemory(Arc::clone(&arc));
        }
        Some(arc)
    }

    pub fn get_bytes(&self, namespace: &str, key: &str) -> Option<Arc<[u8]>> {
        let full_key = composite_key(namespace, key);
        if let Some(hit) = self.lookup_entry(&full_key) {
            return Some(hit);
        }
        // Check if another worker process appended since our last sync
        self.sync_from_disk();
        self.lookup_entry(&full_key)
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
        self.set_batch_bytes_with_limit(namespace, items, configured_max_live_bytes());
    }

    pub(crate) fn set_batch_bytes_with_limit(
        &self,
        namespace: &str,
        items: &[(&str, &[u8])],
        max_live: usize,
    ) {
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

            let mut evicted_any = false;
            {
                let mut w = self.inner.write().unwrap();
                for &(k, v) in items {
                    let full_key = composite_key(namespace, k);
                    if full_key.len() > MAX_KEY_BYTES || v.len() > MAX_VAL_BYTES {
                        continue;
                    }
                    if let Some(CacheEntry::InMemory(existing)) = w.entries.get(&full_key)
                        && existing.as_ref() == v
                    {
                        continue;
                    }
                    Self::encode_put_record(&mut wire_buf, &full_key, v);
                    let record_wire = 18 + full_key.len() + v.len();
                    if let Some(prev) = w.entries.shift_remove(&full_key) {
                        let prev_wire = 18 + full_key.len() + prev.val_len();
                        w.live_bytes = w.live_bytes.saturating_sub(prev_wire);
                        w.dead_bytes += prev_wire;
                    }
                    w.entries
                        .insert(full_key, CacheEntry::InMemory(Arc::from(v)));
                    w.live_bytes += record_wire;
                }

                if max_live > 0 && w.live_bytes > max_live && !w.entries.is_empty() {
                    let target_live = (max_live / 4).saturating_mul(3).max(max_live / 2);
                    let total_entries = w.entries.len();
                    let mut projected_live = w.live_bytes;
                    let mut evicted_bytes = 0usize;
                    let mut drop_count = 0usize;
                    for (idx, (ek, ev)) in w.entries.iter().enumerate() {
                        if projected_live <= target_live {
                            break;
                        }
                        // Preserve the newest entry if it alone fits within `max_live`.
                        if idx + 1 == total_entries && projected_live <= max_live {
                            break;
                        }
                        let ew = 18 + ek.len() + ev.val_len();
                        projected_live = projected_live.saturating_sub(ew);
                        evicted_bytes += ew;
                        drop_count += 1;
                    }
                    if drop_count > 0 {
                        w.entries.drain(0..drop_count);
                        w.live_bytes = projected_live;
                        w.dead_bytes += evicted_bytes;
                        evicted_any = true;
                    }
                }

                should_compact = evicted_any
                    || (w.dead_bytes >= COMPACT_MIN_DEAD_BYTES
                        && w.dead_bytes > w.live_bytes / 2);
            }

            if (wire_buf.is_empty() || wire_buf.as_slice() == FILE_MAGIC) && !evicted_any {
                return;
            }

            if !evicted_any
                && !wire_buf.is_empty()
                && wire_buf.as_slice() != FILE_MAGIC
                && let Ok(mut f) = OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&self.file_path)
            {
                let _ = f.write_all(&wire_buf);
                let _ = f.flush();
            }

            if should_compact {
                if let Some(parent) = self.file_path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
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

        // Materialize any surviving lazy `OnDisk` entries before replacing `self.file_path`.
        let pending_disk_reads: Vec<(String, u64, u32, u64)> = {
            let r = self.inner.read().unwrap();
            r.entries
                .iter()
                .filter_map(|(k, v)| match v {
                    CacheEntry::OnDisk {
                        val_offset,
                        val_len,
                        checksum,
                    } => Some((k.clone(), *val_offset, *val_len, *checksum)),
                    CacheEntry::InMemory(_) => None,
                })
                .collect()
        };
        if !pending_disk_reads.is_empty() {
            let mut loaded_pairs = Vec::with_capacity(pending_disk_reads.len());
            for (k, off, len, csum) in pending_disk_reads {
                if let Some(arc) = Self::read_on_disk_value(&self.file_path, &k, off, len, csum) {
                    loaded_pairs.push((k, arc));
                }
            }
            let mut w = self.inner.write().unwrap();
            for (k, arc) in loaded_pairs {
                if let Some(slot) = w.entries.get_mut(&k)
                    && matches!(slot, CacheEntry::OnDisk { .. })
                {
                    *slot = CacheEntry::InMemory(arc);
                }
            }
        }

        let snapshot_bytes = {
            let r = self.inner.read().unwrap();
            let mut buf = Vec::with_capacity(FILE_MAGIC.len() + r.live_bytes);
            buf.extend_from_slice(FILE_MAGIC);
            for (k, v) in &r.entries {
                if let CacheEntry::InMemory(bytes) = v {
                    Self::encode_put_record(&mut buf, k, bytes);
                }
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

    pub fn clear(&self, namespace: Option<&str>) -> u32 {
        let ns_filter = namespace.map(str::trim).filter(|s| !s.is_empty());
        self.sync_from_disk();
        let _guard = self.write_lock.lock().unwrap();

        if let Some(ns) = ns_filter {
            let prefix = format!("{ns}\0");
            let removed;
            let is_now_empty = {
                let mut w = self.inner.write().unwrap();
                let before = w.entries.len();
                w.entries.retain(|k, _| !k.starts_with(&prefix));
                removed = (before - w.entries.len()) as u32;
                if removed == 0 {
                    return 0;
                }
                w.live_bytes = w
                    .entries
                    .iter()
                    .map(|(k, v)| 18 + k.len() + v.val_len())
                    .sum();
                w.entries.is_empty()
            };

            if is_now_empty {
                let _ = fs::remove_file(&self.file_path);
                let mut w = self.inner.write().unwrap();
                w.dead_bytes = 0;
                w.synced_len = 0;
                w.synced_mtime_ns = 0;
            } else {
                self.compact_locked();
            }
            removed
        } else {
            let removed = {
                let mut w = self.inner.write().unwrap();
                let count = w.entries.len() as u32;
                *w = CacheInner::default();
                count
            };
            let _ = fs::remove_file(&self.file_path);
            removed
        }
    }

    pub fn compact(&self) -> DetailedDiskCacheStats {
        self.sync_from_disk();
        {
            let _guard = self.write_lock.lock().unwrap();
            let has_entries = !self.inner.read().unwrap().entries.is_empty();
            if has_entries && self.file_path.exists() {
                self.compact_locked();
            }
        }
        self.detailed_stats()
    }

    pub fn detailed_stats(&self) -> DetailedDiskCacheStats {
        self.sync_from_disk();
        let file_size = fs::metadata(&self.file_path).map_or(0, |m| m.len());
        let r = self.inner.read().unwrap();
        let mut by_ns: HashMap<String, (u32, u64)> = HashMap::new();
        for (full_key, val) in &r.entries {
            let ns = full_key
                .split_once('\0')
                .map_or("<default>", |(prefix, _)| prefix);
            let wire_bytes = (18 + full_key.len() + val.val_len()) as u64;
            let slot = by_ns.entry(ns.to_owned()).or_insert((0, 0));
            slot.0 += 1;
            slot.1 += wire_bytes;
        }
        let mut namespaces: Vec<NamespaceCacheStats> = by_ns
            .into_iter()
            .map(|(namespace, (entry_count, live_bytes))| NamespaceCacheStats {
                namespace,
                entry_count,
                live_bytes,
            })
            .collect();
        namespaces.sort_by(|a, b| a.namespace.cmp(&b.namespace));

        DetailedDiskCacheStats {
            file_path: self.file_path.to_string_lossy().into_owned(),
            entry_count: r.entries.len() as u32,
            file_size_bytes: file_size,
            live_bytes: r.live_bytes as u64,
            dead_bytes: r.dead_bytes as u64,
            max_bytes: configured_max_live_bytes() as u64,
            namespaces,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_temp_cache_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "ngrs_disk_cache_test_{tag}_{}_{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn namespace_stats_and_selective_clear() {
        let dir = make_temp_cache_dir("ns_clear");
        let dir_str = dir.to_string_lossy().into_owned();
        let cache = NativeDiskCache::open_for(&dir_str);

        cache.set_bytes("sass", "a.scss", b".a { color: red; }");
        cache.set_bytes("sass", "b.scss", b".b { color: blue; }");
        cache.set_bytes("linker", "core.mjs", b"export const linked = 1;");

        let stats = cache.detailed_stats();
        assert_eq!(stats.entry_count, 3);
        assert_eq!(stats.namespaces.len(), 2);
        assert_eq!(stats.namespaces[0].namespace, "linker");
        assert_eq!(stats.namespaces[0].entry_count, 1);
        assert_eq!(stats.namespaces[1].namespace, "sass");
        assert_eq!(stats.namespaces[1].entry_count, 2);

        let removed_sass = cache.clear(Some("sass"));
        assert_eq!(removed_sass, 2);
        assert_eq!(cache.get_string("sass", "a.scss"), None);
        assert_eq!(
            cache.get_string("linker", "core.mjs").as_deref(),
            Some("export const linked = 1;")
        );

        let removed_all = cache.clear(None);
        assert_eq!(removed_all, 1);
        assert!(!Path::new(&stats.file_path).exists());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn evicts_oldest_entries_when_exceeding_max_live_bytes() {
        let dir = make_temp_cache_dir("lru_evict");
        let dir_str = dir.to_string_lossy().into_owned();
        let cache = NativeDiskCache::open_for(&dir_str);

        let payload = vec![b'x'; 200];
        // Each record is ~18 + 8 ("ns\0key_0") + 200 = 226 bytes.
        // Cap at 600 bytes -> fits at most 2 records; exceeding 600 evicts down to <= 450 (2 records).
        for idx in 0..6 {
            let k = format!("key_{idx}");
            cache.set_batch_bytes_with_limit("ns", &[(&k, payload.as_slice())], 600);
        }

        let stats = cache.detailed_stats();
        assert!(stats.live_bytes <= 600, "live_bytes={} should be <= 600", stats.live_bytes);
        assert!(stats.file_size_bytes <= 620, "compacted file_size_bytes={} should be bounded", stats.file_size_bytes);
        assert_eq!(cache.get_bytes("ns", "key_0"), None, "oldest key_0 must be evicted");
        assert_eq!(cache.get_bytes("ns", "key_1"), None, "oldest key_1 must be evicted");
        assert!(cache.get_bytes("ns", "key_5").is_some(), "newest key_5 must be retained");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn lazy_on_disk_index_skips_large_blobs_until_requested_and_survives_compaction() {
        let dir = make_temp_cache_dir("lazy_large_blob");
        let dir_str = dir.to_string_lossy().into_owned();
        let cache = NativeDiskCache::open_for(&dir_str);

        let large_blob: Vec<u8> = (0..32_768).map(|i| (i % 251) as u8).collect();
        cache.set_bytes("program", "big_snap", &large_blob);
        cache.set_bytes("lint", "small_rep", b"{\"ok\":true}");

        // Simulate a fresh cold process opening the existing `ngrs-cache.bin` from disk.
        let fresh = NativeDiskCache {
            file_path: resolve_cache_bin_path(&dir_str),
            inner: RwLock::new(CacheInner::default()),
            write_lock: Mutex::new(()),
        };
        fresh.sync_from_disk();

        // Large >4 KiB `program` blob is indexed lazily as `OnDisk`, while small `lint` is inline!
        {
            let r = fresh.inner.read().unwrap();
            assert!(matches!(
                r.entries.get("program\0big_snap"),
                Some(CacheEntry::OnDisk { .. })
            ));
            assert!(matches!(
                r.entries.get("lint\0small_rep"),
                Some(CacheEntry::InMemory(_))
            ));
        }

        // Compaction materializes surviving `OnDisk` entries cleanly, and subsequent `get_bytes` matches 1:1.
        let compacted = fresh.compact();
        assert_eq!(compacted.entry_count, 2);
        assert_eq!(
            fresh.get_bytes("program", "big_snap").as_deref(),
            Some(large_blob.as_slice())
        );

        let _ = fs::remove_dir_all(&dir);
    }
}

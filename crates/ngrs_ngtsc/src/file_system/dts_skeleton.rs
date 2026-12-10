//! Process-wide shared `node_modules/**/*.d.ts` compacted skeleton cache.
//!
//! Strips non-`@deprecated` `JSDoc`/block comments and non-`///` line comments from external
//! `node_modules/**/*.d.ts` files while preserving:
//! - Exact `\n` line counts (1:1 diagnostic line numbers)
//! - Triple-slash directives (`/// <reference ... />`, `/// <amd-module ... />`)
//! - `@deprecated` `JSDoc` blocks (preserving `TS6385` / LSP strikethrough diagnostics)
//! - String and template literals (`'...'`, `"..."`, `` `...` ``)
//!
//! Shared across `OsFileSystem` (`ngrs compile`, `ngrs lint`, `ngrs migrate`),
//! `OverlayFileSystem` (`ngrs lsp`), and `NgrsProgram` (`napi`).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::perf::recorder::ClockInstant;

use rustc_hash::FxHashMap;

use super::os_fs::OsFileSystem;
use super::types::{AbsoluteFsPath, FsResult};

const MAX_IN_MEMORY_DTS_ENTRIES: usize = 8192;

struct CachedDtsEntry {
    mtime_secs: u64,
    mtime_nanos: u32,
    orig_size: u64,
    verified_at: ClockInstant,
    skeleton: Arc<str>,
}

static MEM_HITS: AtomicU64 = AtomicU64::new(0);
static DISK_HITS: AtomicU64 = AtomicU64::new(0);
static MISSES: AtomicU64 = AtomicU64::new(0);
static BYTES_SAVED: AtomicU64 = AtomicU64::new(0);

fn global_dts_mem_cache() -> &'static RwLock<FxHashMap<String, CachedDtsEntry>> {
    static STORE: OnceLock<RwLock<FxHashMap<String, CachedDtsEntry>>> = OnceLock::new();
    STORE.get_or_init(|| RwLock::new(FxHashMap::default()))
}

#[derive(Debug, Clone, Copy)]
pub struct DtsSkeletonStatsSnapshot {
    pub memory_entries: u32,
    pub memory_hits: u64,
    pub disk_hits: u64,
    pub misses: u64,
    pub bytes_saved: u64,
}

pub fn get_dts_skeleton_stats() -> DtsSkeletonStatsSnapshot {
    let memory_entries = global_dts_mem_cache()
        .read()
        .map_or(0, |g| g.len() as u32);
    DtsSkeletonStatsSnapshot {
        memory_entries,
        memory_hits: MEM_HITS.load(Ordering::Relaxed),
        disk_hits: DISK_HITS.load(Ordering::Relaxed),
        misses: MISSES.load(Ordering::Relaxed),
        bytes_saved: BYTES_SAVED.load(Ordering::Relaxed),
    }
}

pub fn clear_dts_skeleton_mem_cache() {
    if let Ok(mut guard) = global_dts_mem_cache().write() {
        guard.clear();
    }
    MEM_HITS.store(0, Ordering::Relaxed);
    DISK_HITS.store(0, Ordering::Relaxed);
    MISSES.store(0, Ordering::Relaxed);
    BYTES_SAVED.store(0, Ordering::Relaxed);
}

#[inline]
#[allow(clippy::case_sensitive_file_extension_comparisons)]
pub fn is_dts_file_path(raw_path: &str) -> bool {
    let lower = raw_path.to_ascii_lowercase();
    lower.ends_with(".d.ts") || lower.ends_with(".d.mts") || lower.ends_with(".d.cts")
}

#[inline]
pub fn is_cacheable_node_modules_dts(raw_path: &str) -> bool {
    if !is_dts_file_path(raw_path) {
        return false;
    }
    raw_path.contains("/node_modules/") || raw_path.contains("\\node_modules\\")
}

#[inline]
pub fn normalize_dts_cache_key(raw_path: &str) -> String {
    let stripped = if let Some(rest) = raw_path
        .strip_prefix(r"\\?\")
        .or_else(|| raw_path.strip_prefix("//?/"))
    {
        rest
    } else {
        raw_path
    };
    stripped.replace('\\', "/")
}

pub fn stat_mtime_and_size(path: &str) -> Option<(u64, u32, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let dur = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((dur.as_secs(), dur.subsec_nanos(), meta.len()))
}

pub fn lookup_dts_skeleton_mem(norm_key: &str, raw_target_path: &str) -> Option<Arc<str>> {
    let now = ClockInstant::now();
    let guard = global_dts_mem_cache().read().ok()?;
    let entry = guard.get(norm_key)?;
    if now.duration_since(entry.verified_at).as_millis() < 2000 {
        MEM_HITS.fetch_add(1, Ordering::Relaxed);
        return Some(Arc::clone(&entry.skeleton));
    }
    if let Some((sec, nan, sz)) = stat_mtime_and_size(raw_target_path)
        && sec == entry.mtime_secs
        && nan == entry.mtime_nanos
        && sz == entry.orig_size
    {
        MEM_HITS.fetch_add(1, Ordering::Relaxed);
        return Some(Arc::clone(&entry.skeleton));
    }
    None
}

pub fn store_dts_skeleton_mem(
    key: String,
    mtime_secs: u64,
    mtime_nanos: u32,
    orig_size: u64,
    skeleton: Arc<str>,
) {
    let verified_at = ClockInstant::now();
    if let Ok(mut guard) = global_dts_mem_cache().write() {
        if guard.len() >= MAX_IN_MEMORY_DTS_ENTRIES && !guard.contains_key(&key) {
            guard.clear();
        }
        guard.insert(
            key,
            CachedDtsEntry {
                mtime_secs,
                mtime_nanos,
                orig_size,
                verified_at,
                skeleton,
            },
        );
    }
}

#[inline]
pub fn record_dts_disk_hit() {
    DISK_HITS.fetch_add(1, Ordering::Relaxed);
}

#[inline]
pub fn record_dts_miss_and_bytes_saved(orig_len: u64, compacted_len: u64) {
    MISSES.fetch_add(1, Ordering::Relaxed);
    if orig_len > compacted_len {
        BYTES_SAVED.fetch_add(orig_len - compacted_len, Ordering::Relaxed);
    }
}

/// Reads and compacts `node_modules/**/*.d.ts` via the process-wide in-memory skeleton cache
/// (used by `OsFileSystem` and `OverlayFileSystem` in pure-Rust CLI / LSP).
pub fn read_cached_node_modules_dts_mem(
    os_fs: &OsFileSystem,
    target: &AbsoluteFsPath,
) -> FsResult<String> {
    let norm_key = normalize_dts_cache_key(target.as_str());
    if let Some(skel) = lookup_dts_skeleton_mem(&norm_key, target.as_str()) {
        return Ok(skel.as_ref().to_owned());
    }
    let stat_opt = stat_mtime_and_size(target.as_str());
    let raw_text = os_fs.read_file_raw(target)?;
    let orig_len = raw_text.len() as u64;
    let compacted = compact_dts_skeleton(&raw_text);
    record_dts_miss_and_bytes_saved(orig_len, compacted.len() as u64);

    let (sec, nan, sz) = stat_opt.unwrap_or_else(|| {
        let fallback_sec = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        (fallback_sec, 0, orig_len)
    });
    let skel_arc: Arc<str> = Arc::from(compacted.as_str());
    store_dts_skeleton_mem(norm_key, sec, nan, sz, skel_arc);
    Ok(compacted)
}

/// Strips non-`@deprecated` block comments (`/* ... */`) and non-directive line comments (`// ...`)
/// from a `.d.ts` source string while preserving exact `\n` line counts, `/// <reference ... />`
/// triple-slash directives, and all string/template literals.
pub fn compact_dts_skeleton(src: &str) -> String {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0usize;

    while i < len {
        let b = bytes[i];

        // String or template literal: copy verbatim including escaped characters
        if b == b'\'' || b == b'"' || b == b'`' {
            let quote = b;
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(len);
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            out.push_str(&src[start..i]);
            continue;
        }

        // Block comment `/* ... */`
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            let end = if i + 1 < len {
                i += 2;
                i
            } else {
                i = len;
                len
            };
            let comment_slice = &src[start..end];
            if comment_slice.contains("@deprecated") {
                out.push_str(comment_slice);
            } else {
                let newline_count = memchr::memchr_iter(b'\n', comment_slice.as_bytes()).count();
                if newline_count == 0 {
                    out.push(' ');
                } else {
                    for _ in 0..newline_count {
                        out.push('\n');
                    }
                }
            }
            continue;
        }

        // Line comment `// ...`
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            let start = i;
            let is_triple_slash = i + 2 < len && bytes[i + 2] == b'/';
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            if is_triple_slash {
                out.push_str(&src[start..i]);
            }
            continue;
        }

        // Fast copy chunk of regular code bytes until next quote or `/`
        let chunk_start = i;
        i += 1;
        while i < len {
            let c = bytes[i];
            if c == b'/' || c == b'\'' || c == b'"' || c == b'`' {
                break;
            }
            i += 1;
        }
        out.push_str(&src[chunk_start..i]);
    }

    out
}

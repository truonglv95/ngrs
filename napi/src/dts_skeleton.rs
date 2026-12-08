//! Cross-Project & Cross-Process Shared Immutable `node_modules/**/*.d.ts` Skeleton Cache (N-API + Disk Layer).
//!
//! Layers `.angular/cache/ngrs-cache.bin` (`"dts-skeleton"` namespace) binary persistence on top of
//! [`ngrs_ngtsc::file_system::dts_skeleton`]'s process-wide `Arc<str>` skeleton store.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use ngrs_ngtsc::file_system::{AbsoluteFsPath, FsResult, OsFileSystem, dts_skeleton as core_skel};

use crate::disk_cache::NativeDiskCache;
use crate::program_snapshot::fnv1a_128_hex;

const DTS_BIN_MAGIC: &[u8; 8] = b"NGRSDTS1";

pub(crate) use core_skel::{
    clear_dts_skeleton_mem_cache, get_dts_skeleton_stats, is_cacheable_node_modules_dts,
};

/// Reads an immutable `node_modules/**/*.d.ts` file through the process-wide `Arc<str>` skeleton
/// cache and `.angular/cache/ngrs-cache.bin` `"dts-skeleton"` store.
pub(crate) fn read_cached_node_modules_dts(
    os_fs: &OsFileSystem,
    target: &AbsoluteFsPath,
    cache_root_dir: Option<&str>,
) -> FsResult<String> {
    let norm_key = core_skel::normalize_dts_cache_key(target.as_str());

    // 1. Process-wide stat-free (2s epoch) / mtime-verified memory cache hit
    if let Some(skel) = core_skel::lookup_dts_skeleton_mem(&norm_key, target.as_str()) {
        return Ok(skel.as_ref().to_owned());
    }

    let stat_opt = core_skel::stat_mtime_and_size(target.as_str());
    let disk_key = fnv1a_128_hex(&["ngrs-dts-skel-v1", &norm_key]);

    // 2. Cross-process `.angular/cache/ngrs-cache.bin` (`"dts-skeleton"`) hit
    if let (Some(cache_root), Some((sec, nan, sz))) = (cache_root_dir, stat_opt)
        && let Some(raw_blob) =
            NativeDiskCache::open_for(cache_root).get_bytes("dts-skeleton", &disk_key)
        && let Some(decoded) = decode_dts_blob(&raw_blob, sec, nan, sz)
    {
        core_skel::record_dts_disk_hit();
        let skel_arc: Arc<str> = Arc::from(decoded.as_str());
        core_skel::store_dts_skeleton_mem(norm_key, sec, nan, sz, skel_arc);
        return Ok(decoded);
    }

    // 3. Cold raw disk read -> compact JSDoc skeleton -> store in RAM & `ngrs-cache.bin`
    let raw_text = os_fs.read_file_raw(target)?;
    let orig_len = raw_text.len() as u64;
    let compacted = core_skel::compact_dts_skeleton(&raw_text);
    core_skel::record_dts_miss_and_bytes_saved(orig_len, compacted.len() as u64);

    let (sec, nan, sz) = stat_opt.unwrap_or_else(|| {
        let fallback_sec = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        (fallback_sec, 0, orig_len)
    });

    if let Some(cache_root) = cache_root_dir {
        let blob = encode_dts_blob(sec, nan, sz, &compacted);
        NativeDiskCache::open_for(cache_root).set_bytes("dts-skeleton", &disk_key, &blob);
    }

    let skel_arc: Arc<str> = Arc::from(compacted.as_str());
    core_skel::store_dts_skeleton_mem(norm_key, sec, nan, sz, skel_arc);
    Ok(compacted)
}

fn encode_dts_blob(mtime_secs: u64, mtime_nanos: u32, orig_size: u64, skeleton: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(28 + skeleton.len());
    out.extend_from_slice(DTS_BIN_MAGIC);
    out.extend_from_slice(&mtime_secs.to_le_bytes());
    out.extend_from_slice(&mtime_nanos.to_le_bytes());
    out.extend_from_slice(&orig_size.to_le_bytes());
    out.extend_from_slice(skeleton.as_bytes());
    out
}

fn decode_dts_blob(
    blob: &[u8],
    expected_secs: u64,
    expected_nanos: u32,
    expected_size: u64,
) -> Option<String> {
    if blob.len() < 28 || &blob[..8] != DTS_BIN_MAGIC {
        return None;
    }
    let secs = u64::from_le_bytes(blob[8..16].try_into().ok()?);
    let nanos = u32::from_le_bytes(blob[16..20].try_into().ok()?);
    let size = u64::from_le_bytes(blob[20..28].try_into().ok()?);
    if secs != expected_secs || nanos != expected_nanos || size != expected_size {
        return None;
    }
    std::str::from_utf8(&blob[28..]).ok().map(str::to_owned)
}

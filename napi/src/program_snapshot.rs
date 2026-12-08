//! Binary `NGRSNAP2` Program Snapshot Codec & Multi-Core Watched-File Fingerprinting.

use ngrs_ngtsc::file_system::{AbsoluteFsPath, OsFileSystem};
use ngrs_ngtsc::perform_compile::ParsedConfiguration;

use crate::disk_cache;
use crate::program_sass_utils::{canonicalize_with_existing_ancestor, normalize_forward_slashes};
use crate::{EmittedFile, NgrsDiagnostic, NgrsProgramOptions};

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct WatchedFileStamp {
    pub(crate) path: String,
    pub(crate) mtime_secs: u64,
    pub(crate) mtime_nanos: u32,
    pub(crate) size: u64,
    pub(crate) hash128: Option<String>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct PersistedEmittedSource {
    pub(crate) sf_name: String,
    pub(crate) js_out_path: String,
    pub(crate) js: String,
    pub(crate) map_json: Option<String>,
    pub(crate) dts: Option<String>,
    pub(crate) resources: Vec<String>,
    pub(crate) hmr_ids: Vec<String>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct PersistedCompiledStyle {
    pub(crate) path: String,
    pub(crate) css: String,
    pub(crate) partials: Vec<String>,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct PersistedProgramSnapshot {
    pub(crate) root_names: Vec<String>,
    pub(crate) files: Vec<PersistedEmittedSource>,
    pub(crate) extra_outputs: Vec<EmittedFile>,
    pub(crate) compiled_styles: Vec<PersistedCompiledStyle>,
    pub(crate) diagnostics: Vec<NgrsDiagnostic>,
    pub(crate) watched_files: Vec<WatchedFileStamp>,
}

pub(crate) struct PendingProgramSnapshot {
    pub(crate) cache_root_dir: String,
    pub(crate) program_cache_key: String,
    pub(crate) root_names: Vec<String>,
    pub(crate) files: Vec<PersistedEmittedSource>,
    pub(crate) extra_outputs: Vec<EmittedFile>,
    pub(crate) compiled_styles: Vec<PersistedCompiledStyle>,
    pub(crate) candidate_watch_paths: Vec<String>,
}

pub(crate) fn compute_program_cache_key(
    project_file: &AbsoluteFsPath,
    os_fs: &OsFileSystem,
    base_norm: &str,
    canon_base_norm: &str,
    cache_root_dir: &str,
    project_options: &NgrsProgramOptions,
    cached_config: &ParsedConfiguration,
) -> String {
    let canon_project = normalize_forward_slashes(
        canonicalize_with_existing_ancestor(project_file, os_fs).as_str(),
    );
    let opts_json = serde_json::to_string(project_options).unwrap_or_default();
    let cfg_fingerprint = format!(
        "{:?}|{:?}|{}",
        cached_config.ts_options,
        cached_config.ng_options.compilation_mode,
        cached_config
            .ng_options
            .angular_core_version
            .as_deref()
            .unwrap_or("")
    );
    fnv1a_128_hex(&[
        "ngrs-program-snapshot-v1",
        env!("CARGO_PKG_VERSION"),
        &canon_project,
        base_norm,
        canon_base_norm,
        cache_root_dir,
        &opts_json,
        &cfg_fingerprint,
    ])
}

const SNAPSHOT_BIN_MAGIC: &[u8; 8] = b"NGRSNAP2";

fn bin_put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn bin_put_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn bin_put_str(out: &mut Vec<u8>, s: &str) {
    bin_put_u32(out, s.len() as u32);
    out.extend_from_slice(s.as_bytes());
}

fn bin_put_opt_str(out: &mut Vec<u8>, opt: Option<&str>) {
    if let Some(s) = opt {
        out.push(1);
        bin_put_str(out, s);
    } else {
        out.push(0);
    }
}

fn bin_put_str_vec(out: &mut Vec<u8>, list: &[String]) {
    bin_put_u32(out, list.len() as u32);
    for s in list {
        bin_put_str(out, s);
    }
}

struct BinCursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> BinCursor<'a> {
    fn new(buf: &'a [u8], pos: usize) -> Self {
        Self { buf, pos }
    }

    fn read_u8(&mut self) -> Option<u8> {
        let b = *self.buf.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }

    fn read_u32(&mut self) -> Option<u32> {
        let end = self.pos.checked_add(4)?;
        let s = self.buf.get(self.pos..end)?;
        self.pos = end;
        Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }

    fn read_u64(&mut self) -> Option<u64> {
        let end = self.pos.checked_add(8)?;
        let s = self.buf.get(self.pos..end)?;
        self.pos = end;
        Some(u64::from_le_bytes([
            s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
        ]))
    }

    fn read_bytes(&mut self) -> Option<&'a [u8]> {
        let len = self.read_u32()? as usize;
        let end = self.pos.checked_add(len)?;
        let slice = self.buf.get(self.pos..end)?;
        self.pos = end;
        Some(slice)
    }

    fn read_str(&mut self) -> Option<String> {
        let bytes = self.read_bytes()?;
        std::str::from_utf8(bytes).ok().map(str::to_owned)
    }

    fn read_opt_str(&mut self) -> Option<Option<String>> {
        match self.read_u8()? {
            0 => Some(None),
            1 => self.read_str().map(Some),
            _ => None,
        }
    }

    fn read_str_vec(&mut self) -> Option<Vec<String>> {
        let count = self.read_u32()? as usize;
        if count > 1_000_000 {
            return None;
        }
        let mut out = Vec::with_capacity(count.min(4096));
        for _ in 0..count {
            out.push(self.read_str()?);
        }
        Some(out)
    }
}

pub(crate) fn encode_persisted_program_snapshot(snap: &PersistedProgramSnapshot) -> Vec<u8> {
    let approx_js_bytes: usize = snap
        .files
        .iter()
        .map(|f| {
            64 + f.sf_name.len()
                + f.js_out_path.len()
                + f.js.len()
                + f.map_json.as_ref().map_or(0, String::len)
                + f.dts.as_ref().map_or(0, String::len)
        })
        .sum();
    let mut out = Vec::with_capacity(256 + approx_js_bytes);
    out.extend_from_slice(SNAPSHOT_BIN_MAGIC);

    bin_put_str_vec(&mut out, &snap.root_names);

    bin_put_u32(&mut out, snap.files.len() as u32);
    for f in &snap.files {
        bin_put_str(&mut out, &f.sf_name);
        bin_put_str(&mut out, &f.js_out_path);
        bin_put_str(&mut out, &f.js);
        bin_put_opt_str(&mut out, f.map_json.as_deref());
        bin_put_opt_str(&mut out, f.dts.as_deref());
        bin_put_str_vec(&mut out, &f.resources);
        bin_put_str_vec(&mut out, &f.hmr_ids);
    }

    bin_put_u32(&mut out, snap.extra_outputs.len() as u32);
    for e in &snap.extra_outputs {
        bin_put_str(&mut out, &e.path);
        bin_put_str(&mut out, &e.js);
        bin_put_opt_str(&mut out, e.dts.as_deref());
    }

    bin_put_u32(&mut out, snap.compiled_styles.len() as u32);
    for cs in &snap.compiled_styles {
        bin_put_str(&mut out, &cs.path);
        bin_put_str(&mut out, &cs.css);
        bin_put_str_vec(&mut out, &cs.partials);
    }

    let diag_json = serde_json::to_vec(&snap.diagnostics).unwrap_or_else(|_| b"[]".to_vec());
    bin_put_u32(&mut out, diag_json.len() as u32);
    out.extend_from_slice(&diag_json);

    bin_put_u32(&mut out, snap.watched_files.len() as u32);
    for wf in &snap.watched_files {
        bin_put_str(&mut out, &wf.path);
        bin_put_u64(&mut out, wf.mtime_secs);
        bin_put_u32(&mut out, wf.mtime_nanos);
        bin_put_u64(&mut out, wf.size);
        bin_put_opt_str(&mut out, wf.hash128.as_deref());
    }

    out
}

pub(crate) fn decode_persisted_program_snapshot(raw: &[u8]) -> Option<PersistedProgramSnapshot> {
    if !raw.starts_with(SNAPSHOT_BIN_MAGIC) {
        return serde_json::from_slice::<PersistedProgramSnapshot>(raw).ok();
    }
    let mut cur = BinCursor::new(raw, SNAPSHOT_BIN_MAGIC.len());
    let root_names = cur.read_str_vec()?;

    let files_len = cur.read_u32()? as usize;
    if files_len > 1_000_000 {
        return None;
    }
    let mut files = Vec::with_capacity(files_len.min(4096));
    for _ in 0..files_len {
        files.push(PersistedEmittedSource {
            sf_name: cur.read_str()?,
            js_out_path: cur.read_str()?,
            js: cur.read_str()?,
            map_json: cur.read_opt_str()?,
            dts: cur.read_opt_str()?,
            resources: cur.read_str_vec()?,
            hmr_ids: cur.read_str_vec()?,
        });
    }

    let extra_len = cur.read_u32()? as usize;
    if extra_len > 1_000_000 {
        return None;
    }
    let mut extra_outputs = Vec::with_capacity(extra_len.min(1024));
    for _ in 0..extra_len {
        extra_outputs.push(EmittedFile {
            path: cur.read_str()?,
            js: cur.read_str()?,
            dts: cur.read_opt_str()?,
        });
    }

    let styles_len = cur.read_u32()? as usize;
    if styles_len > 1_000_000 {
        return None;
    }
    let mut compiled_styles = Vec::with_capacity(styles_len.min(1024));
    for _ in 0..styles_len {
        compiled_styles.push(PersistedCompiledStyle {
            path: cur.read_str()?,
            css: cur.read_str()?,
            partials: cur.read_str_vec()?,
        });
    }

    let diag_bytes = cur.read_bytes()?;
    let diagnostics: Vec<NgrsDiagnostic> = serde_json::from_slice(diag_bytes).ok()?;

    let watched_len = cur.read_u32()? as usize;
    if watched_len > 1_000_000 {
        return None;
    }
    let mut watched_files = Vec::with_capacity(watched_len.min(4096));
    for _ in 0..watched_len {
        watched_files.push(WatchedFileStamp {
            path: cur.read_str()?,
            mtime_secs: cur.read_u64()?,
            mtime_nanos: cur.read_u32()?,
            size: cur.read_u64()?,
            hash128: cur.read_opt_str()?,
        });
    }

    Some(PersistedProgramSnapshot {
        root_names,
        files,
        extra_outputs,
        compiled_styles,
        diagnostics,
        watched_files,
    })
}

pub(crate) fn finalize_and_persist_snapshot(
    pending: PendingProgramSnapshot,
    diagnostics: &[NgrsDiagnostic],
) {
    let stamp_one = |raw_p: String| -> Option<WatchedFileStamp> {
        let (mtime_secs, mtime_nanos, size) = stat_mtime_and_size(&raw_p)?;
        let norm_p = normalize_forward_slashes(&raw_p);
        let hash128 = if !norm_p.contains("/node_modules/") && size <= 4 * 1024 * 1024 {
            std::fs::read(&raw_p)
                .ok()
                .map(|bytes| fnv1a_128_bytes(&bytes))
        } else {
            None
        };
        Some(WatchedFileStamp {
            path: raw_p,
            mtime_secs,
            mtime_nanos,
            size,
            hash128,
        })
    };

    let watched_opt: Option<Vec<WatchedFileStamp>> = if pending.candidate_watch_paths.len() >= 32 {
        use rayon::prelude::*;
        ngrs_ngtsc::worker_pool().install(|| {
            pending
                .candidate_watch_paths
                .into_par_iter()
                .map(stamp_one)
                .collect()
        })
    } else {
        pending
            .candidate_watch_paths
            .into_iter()
            .map(stamp_one)
            .collect()
    };
    let Some(watched_files) = watched_opt else {
        return;
    };

    let snapshot = PersistedProgramSnapshot {
        root_names: pending.root_names,
        files: pending.files,
        extra_outputs: pending.extra_outputs,
        compiled_styles: pending.compiled_styles,
        diagnostics: diagnostics.to_vec(),
        watched_files,
    };
    let bytes = encode_persisted_program_snapshot(&snapshot);
    disk_cache::NativeDiskCache::open_for(&pending.cache_root_dir).set_bytes(
        "program",
        &pending.program_cache_key,
        &bytes,
    );
}

pub(crate) fn fnv1a_128_bytes(bytes: &[u8]) -> String {
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h2: u64 = 0x8422_2325_cbf2_9ce4;
    for &b in bytes {
        h1 ^= u64::from(b);
        h1 = h1.wrapping_mul(0x0100_0000_01b3);
        h2 ^= u64::from(b).rotate_left(3);
        h2 = h2.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h1:016x}{h2:016x}")
}

pub(crate) fn fnv1a_128_hex(parts: &[&str]) -> String {
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h2: u64 = 0x8422_2325_cbf2_9ce4;
    for part in parts {
        for &b in part.as_bytes() {
            h1 ^= u64::from(b);
            h1 = h1.wrapping_mul(0x0100_0000_01b3);
            h2 ^= u64::from(b).rotate_left(3);
            h2 = h2.wrapping_mul(0x0100_0000_01b3);
        }
        h1 ^= 0xff;
        h1 = h1.wrapping_mul(0x0100_0000_01b3);
        h2 ^= 0xfe;
        h2 = h2.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h1:016x}{h2:016x}")
}

pub(crate) fn stat_mtime_and_size(path_str: &str) -> Option<(u64, u32, u64)> {
    let meta = std::fs::metadata(path_str).ok()?;
    let (secs, nanos) = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or((0, 0), |d| (d.as_secs(), d.subsec_nanos()));
    Some((secs, nanos, meta.len()))
}

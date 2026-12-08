//! Pure-Rust Sass (`grass_compiler`), Global Stylesheet Bundler & Critical CSS N-API Bindings.

use super::*;

#[derive(Debug, Default)]
pub(crate) struct SharedSassFsCache {
    files: RwLock<FxHashMap<PathBuf, Arc<[u8]>>>,
    is_file: RwLock<FxHashMap<PathBuf, bool>>,
    is_dir: RwLock<FxHashMap<PathBuf, bool>>,
    canon: RwLock<FxHashMap<PathBuf, PathBuf>>,
}

impl SharedSassFsCache {
    pub(crate) fn check_is_dir(&self, path: &Path) -> bool {
        if let Some(&hit) = self.is_dir.read().unwrap().get(path) {
            return hit;
        }
        let val = path.is_dir();
        self.is_dir.write().unwrap().insert(path.to_path_buf(), val);
        val
    }

    pub(crate) fn check_is_file(&self, path: &Path) -> bool {
        if let Some(&hit) = self.is_file.read().unwrap().get(path) {
            return hit;
        }
        let val = path.is_file();
        self.is_file.write().unwrap().insert(path.to_path_buf(), val);
        val
    }

    pub(crate) fn read_bytes(&self, path: &Path) -> std::io::Result<Arc<[u8]>> {
        if let Some(hit) = self.files.read().unwrap().get(path) {
            return Ok(Arc::clone(hit));
        }
        let bytes: Arc<[u8]> = Arc::from(std::fs::read(path)?);
        self.files
            .write()
            .unwrap()
            .insert(path.to_path_buf(), Arc::clone(&bytes));
        Ok(bytes)
    }

    pub(crate) fn canonicalize_cached(&self, path: &Path) -> std::io::Result<PathBuf> {
        if let Some(hit) = self.canon.read().unwrap().get(path) {
            return Ok(hit.clone());
        }
        let real = crate::strip_windows_verbatim_path(std::fs::canonicalize(path)?);
        self.canon
            .write()
            .unwrap()
            .insert(path.to_path_buf(), real.clone());
        Ok(real)
    }
}

pub(crate) fn normalize_sass_fs_path(path: &Path) -> std::borrow::Cow<'_, Path> {
    let Some(s) = path.to_str() else {
        return std::borrow::Cow::Borrowed(path);
    };
    if s.contains("/node_modules/~") || s.contains("\\node_modules\\~") {
        let replaced = s
            .replace("/node_modules/~", "/node_modules/")
            .replace("\\node_modules\\~", "\\node_modules\\");
        return std::borrow::Cow::Owned(PathBuf::from(replaced));
    }
    std::borrow::Cow::Borrowed(path)
}

pub(crate) fn push_unique_path(paths: &mut Vec<PathBuf>, candidate: PathBuf) {
    if !paths.contains(&candidate) {
        paths.push(candidate);
    }
}

pub(crate) fn collect_sass_load_paths(
    entry_file: Option<&Path>,
    explicit_load_paths: Option<&[String]>,
) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(parent) = entry_file.and_then(Path::parent) {
        if !parent.as_os_str().is_empty() {
            push_unique_path(&mut out, parent.to_path_buf());
        }
    }
    if let Some(paths) = explicit_load_paths {
        for raw in paths {
            if !raw.is_empty() {
                push_unique_path(&mut out, PathBuf::from(raw));
            }
        }
    }

    let mut roots_to_walk: Vec<PathBuf> = Vec::new();
    if let Some(parent) = entry_file.and_then(Path::parent) {
        if !parent.as_os_str().is_empty() {
            roots_to_walk.push(parent.to_path_buf());
        }
    }
    if let Some(paths) = explicit_load_paths {
        if let Some(first) = paths.first() {
            let pb = PathBuf::from(first);
            if !roots_to_walk.contains(&pb) {
                roots_to_walk.push(pb);
            }
        }
    }
    if roots_to_walk.is_empty() {
        if let Ok(cwd) = std::env::current_dir() {
            roots_to_walk.push(cwd);
        }
    }

    for start in &roots_to_walk {
        let mut cursor: Option<&Path> = Some(start.as_path());
        while let Some(dir) = cursor {
            let nm = dir.join("node_modules");
            if nm.is_dir() {
                push_unique_path(&mut out, nm);
            }
            cursor = dir.parent();
        }
    }

    out
}

pub(crate) fn normalize_lexical_path(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push(comp.as_os_str());
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

pub(crate) fn relative_posix_path(from_dir: &Path, to_path: &Path) -> Option<String> {
    let from_norm = normalize_lexical_path(from_dir);
    let to_norm = normalize_lexical_path(to_path);
    let from_comps: Vec<_> = from_norm.components().collect();
    let to_comps: Vec<_> = to_norm.components().collect();

    if from_comps.first() != to_comps.first() {
        return None;
    }

    let mut common = 0usize;
    while common < from_comps.len()
        && common < to_comps.len()
        && from_comps[common] == to_comps[common]
    {
        common += 1;
    }

    let mut parts: Vec<String> = Vec::new();
    for _ in common..from_comps.len() {
        parts.push("..".to_owned());
    }
    for comp in &to_comps[common..] {
        parts.push(comp.as_os_str().to_string_lossy().into_owned());
    }
    if parts.is_empty() {
        return Some(".".to_owned());
    }
    let joined = parts.join("/");
    if joined.starts_with('.') {
        Some(joined)
    } else {
        Some(format!("./{joined}"))
    }
}

pub(crate) fn contains_ascii_url_call(bytes: &[u8]) -> bool {
    if bytes.len() < 4 {
        return false;
    }
    for i in 0..=bytes.len() - 4 {
        if bytes[i].eq_ignore_ascii_case(&b'u')
            && bytes[i + 1].eq_ignore_ascii_case(&b'r')
            && bytes[i + 2].eq_ignore_ascii_case(&b'l')
            && bytes[i + 3] == b'('
        {
            return true;
        }
    }
    false
}

pub(crate) fn should_skip_sass_url_rebase(unquoted: &str) -> bool {
    let trimmed = unquoted.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('/')
        || trimmed.starts_with('#')
        || trimmed.starts_with('$')
        || trimmed.starts_with('~')
        || trimmed.contains("#{")
        || trimmed.contains("://")
    {
        return true;
    }
    let lower_prefix: String = trimmed.chars().take(12).map(|c| c.to_ascii_lowercase()).collect();
    lower_prefix.starts_with("data:")
        || lower_prefix.starts_with("http:")
        || lower_prefix.starts_with("https:")
        || lower_prefix.starts_with("blob:")
}

/// Rebases relative `url(...)` references inside a Sass partial located in `partial_dir` so they
/// resolve accurately relative to `root_dir` after `grass_compiler` flattens partials into a
/// single CSS output.
pub(crate) fn rebase_sass_partial_urls(src: &str, partial_dir: &Path, root_dir: &Path) -> Option<String> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut out: Option<String> = None;
    let mut last_copied = 0usize;
    let mut i = 0usize;

    let is_ident_byte = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b >= 0x80;

    while i < len {
        let b = bytes[i];
        // Skip `/* ... */` block comments
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(len);
            continue;
        }
        // Skip `// ...` single-line Sass comments
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Skip standalone quoted strings outside `url(...)`
        if b == b'\'' || b == b'"' {
            let quote = b;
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
            continue;
        }

        if i + 4 <= len
            && b.eq_ignore_ascii_case(&b'u')
            && bytes[i + 1].eq_ignore_ascii_case(&b'r')
            && bytes[i + 2].eq_ignore_ascii_case(&b'l')
            && bytes[i + 3] == b'('
            && (i == 0 || !is_ident_byte(bytes[i - 1]))
        {
            let args_start = i + 4;
            let mut j = args_start;
            while j < len && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < len && (bytes[j] == b'\'' || bytes[j] == b'"') {
                let quote = bytes[j];
                let content_start = j + 1;
                let mut k = content_start;
                while k < len {
                    if bytes[k] == b'\\' {
                        k = (k + 2).min(len);
                        continue;
                    }
                    if bytes[k] == quote {
                        break;
                    }
                    k += 1;
                }
                if k < len && bytes[k] == quote {
                    let content_end = k;
                    let mut close = k + 1;
                    while close < len && bytes[close].is_ascii_whitespace() {
                        close += 1;
                    }
                    if close < len && bytes[close] == b')' {
                        let raw_inner = &src[content_start..content_end];
                        if !should_skip_sass_url_rebase(raw_inner) {
                            let split_idx = raw_inner.find(['?', '#']).unwrap_or(raw_inner.len());
                            let (clean_rel, suffix) = raw_inner.split_at(split_idx);
                            let target = partial_dir.join(clean_rel.trim());
                            if clean_rel.starts_with("./")
                                || clean_rel.starts_with("../")
                                || target.exists()
                            {
                                if let Some(rebased) = relative_posix_path(root_dir, &target) {
                                    let buf = out.get_or_insert_with(|| {
                                        String::with_capacity(src.len() + 32)
                                    });
                                    buf.push_str(&src[last_copied..content_start]);
                                    buf.push_str(&rebased);
                                    buf.push_str(suffix);
                                    last_copied = content_end;
                                }
                            }
                        }
                        i = close + 1;
                        continue;
                    }
                }
            } else {
                let content_start = j;
                let mut k = content_start;
                let mut valid = true;
                while k < len && bytes[k] != b')' {
                    if bytes[k] == b'\\' {
                        k = (k + 2).min(len);
                        continue;
                    }
                    if bytes[k] == b'(' || bytes[k] == b'\'' || bytes[k] == b'"' {
                        valid = false;
                        break;
                    }
                    k += 1;
                }
                if valid && k < len && bytes[k] == b')' {
                    let raw_inner = src[content_start..k].trim_end();
                    let content_end = content_start + raw_inner.len();
                    if !should_skip_sass_url_rebase(raw_inner) {
                        let split_idx = raw_inner.find(['?', '#']).unwrap_or(raw_inner.len());
                        let (clean_rel, suffix) = raw_inner.split_at(split_idx);
                        let target = partial_dir.join(clean_rel.trim());
                        if clean_rel.starts_with("./")
                            || clean_rel.starts_with("../")
                            || target.exists()
                        {
                            if let Some(rebased) = relative_posix_path(root_dir, &target) {
                                let buf = out
                                    .get_or_insert_with(|| String::with_capacity(src.len() + 32));
                                buf.push_str(&src[last_copied..content_start]);
                                buf.push_str(&rebased);
                                buf.push_str(suffix);
                                last_copied = content_end;
                            }
                        }
                    }
                    i = k + 1;
                    continue;
                }
            }
        }

        i += 1;
    }

    if let Some(mut buf) = out {
        buf.push_str(&src[last_copied..]);
        Some(buf)
    } else {
        None
    }
}

#[derive(Debug, Default)]
pub(crate) struct TrackingSassFs {
    pub(crate) loaded: Mutex<IndexSet<String>>,
    shared_cache: Option<Arc<SharedSassFsCache>>,
    track_partials: bool,
    root_dir: Option<PathBuf>,
    load_paths: Vec<PathBuf>,
    known_import_dirs: Mutex<Vec<PathBuf>>,
    entry_override: Option<(PathBuf, Vec<u8>)>,
}

impl TrackingSassFs {
    fn seed_known_dirs(
        root_dir: Option<&Path>,
        shared_cache: Option<&SharedSassFsCache>,
    ) -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if let Some(dir) = root_dir {
            if !dir.as_os_str().is_empty() {
                push_unique_path(&mut dirs, dir.to_path_buf());
                let canon_res = if let Some(c) = shared_cache {
                    c.canonicalize_cached(dir)
                } else {
                    std::fs::canonicalize(dir).map(crate::strip_windows_verbatim_path)
                };
                if let Ok(canon) = canon_res {
                    push_unique_path(&mut dirs, canon);
                }
            }
        }
        dirs.sort_by(|a, b| b.as_os_str().len().cmp(&a.as_os_str().len()));
        dirs
    }

    pub(crate) fn canonicalize_dir_with_ancestor(
        dir: &Path,
        shared_cache: Option<&SharedSassFsCache>,
    ) -> PathBuf {
        let mut cur = dir;
        let mut suffix: Vec<std::ffi::OsString> = Vec::new();
        loop {
            let res = if let Some(c) = shared_cache {
                c.canonicalize_cached(cur)
            } else {
                std::fs::canonicalize(cur).map(crate::strip_windows_verbatim_path)
            };
            if let Ok(mut real) = res {
                for comp in suffix.into_iter().rev() {
                    real.push(comp);
                }
                return real;
            }
            let Some(name) = cur.file_name() else {
                return dir.to_path_buf();
            };
            suffix.push(name.to_os_string());
            let Some(parent) = cur.parent() else {
                return dir.to_path_buf();
            };
            if parent.as_os_str().is_empty() {
                return dir.to_path_buf();
            }
            cur = parent;
        }
    }

    pub(crate) fn new_configured(
        shared_cache: Option<Arc<SharedSassFsCache>>,
        track_partials: bool,
        root_dir: Option<PathBuf>,
        load_paths: Vec<PathBuf>,
        entry_override: Option<(PathBuf, Vec<u8>)>,
    ) -> Self {
        let canon_root_dir = root_dir
            .as_deref()
            .map(|d| Self::canonicalize_dir_with_ancestor(d, shared_cache.as_deref()));
        let mut known = Self::seed_known_dirs(root_dir.as_deref(), shared_cache.as_deref());
        if let Some(ref cr) = canon_root_dir {
            push_unique_path(&mut known, cr.clone());
            known.sort_by(|a, b| b.as_os_str().len().cmp(&a.as_os_str().len()));
        }
        Self {
            loaded: Mutex::new(IndexSet::new()),
            shared_cache,
            track_partials,
            root_dir: canon_root_dir,
            load_paths,
            known_import_dirs: Mutex::new(known),
            entry_override,
        }
    }

    fn record_import_dir(&self, dir_opt: Option<&Path>) {
        let Some(dir) = dir_opt else {
            return;
        };
        if dir.as_os_str().is_empty() {
            return;
        }
        let mut guard = self.known_import_dirs.lock().unwrap();
        if guard.iter().any(|d| d == dir) {
            return;
        }
        let len = dir.as_os_str().len();
        let pos = guard
            .iter()
            .position(|d| d.as_os_str().len() < len)
            .unwrap_or(guard.len());
        guard.insert(pos, dir.to_path_buf());
    }

    pub(crate) fn check_file_direct(&self, path: &Path) -> bool {
        if let Some(ref c) = self.shared_cache {
            c.check_is_file(path)
        } else {
            path.is_file()
        }
    }

    fn resolve_file_path<'a>(&self, raw_path: &'a Path) -> std::borrow::Cow<'a, Path> {
        let norm_path = normalize_sass_fs_path(raw_path);
        if let Some((ref entry_path, _)) = self.entry_override {
            if norm_path.as_ref() == entry_path.as_path() {
                return norm_path;
            }
        }
        if self.check_file_direct(norm_path.as_ref()) {
            self.record_import_dir(norm_path.parent());
            return norm_path;
        }

        // `grass_compiler` 0.13.4 omits `load_paths` lookup when an `@use` / `@forward` / `@import`
        // specifier carries an explicit `.css`, `.scss`, or `.sass` extension (`visitor.rs:829-838`).
        // Fallback through `self.load_paths` here so `@use 'primeicons/primeicons.css'`,
        // `@use 'primeflex/primeflex.scss'`, and `@use 'node_modules/ckeditor5/dist/ckeditor5.css'`
        // resolve identically to `sass-embedded`!
        if !self.load_paths.is_empty()
            && norm_path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("css")
                        || ext.eq_ignore_ascii_case("scss")
                        || ext.eq_ignore_ascii_case("sass")
                })
            && !norm_path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.contains("..import"))
        {
            let mut rel_candidates: Vec<PathBuf> = Vec::new();
            if !norm_path.is_absolute() {
                rel_candidates.push(norm_path.as_ref().to_path_buf());
            } else {
                let dirs = self.known_import_dirs.lock().unwrap().clone();
                for dir in dirs {
                    if let Ok(rel) = norm_path.strip_prefix(&dir) {
                        if !rel.as_os_str().is_empty() {
                            push_unique_path(&mut rel_candidates, rel.to_path_buf());
                        }
                    }
                }
            }

            for rel in rel_candidates {
                let rel_lossy = rel.to_string_lossy();
                let trimmed_rel: &Path = if let Some(after_tilde) = rel_lossy.strip_prefix('~') {
                    Path::new(after_tilde.trim_start_matches(['/', '\\']))
                } else {
                    rel.as_path()
                };
                if trimmed_rel.as_os_str().is_empty() {
                    continue;
                }
                for lp in &self.load_paths {
                    let cand = lp.join(trimmed_rel);
                    let norm_cand = normalize_sass_fs_path(&cand);
                    if self.check_file_direct(norm_cand.as_ref()) {
                        let owned = norm_cand.into_owned();
                        self.record_import_dir(owned.parent());
                        return std::borrow::Cow::Owned(owned);
                    }
                }
            }
        }

        norm_path
    }
}

impl grass_compiler::Fs for TrackingSassFs {
    fn is_dir(&self, raw_path: &Path) -> bool {
        let norm_path = normalize_sass_fs_path(raw_path);
        let path = norm_path.as_ref();
        if let Some((ref entry_path, _)) = self.entry_override {
            if path == entry_path.as_path() {
                return false;
            }
        }
        if let Some(ref c) = self.shared_cache {
            return c.check_is_dir(path);
        }
        path.is_dir()
    }

    fn is_file(&self, raw_path: &Path) -> bool {
        let resolved = self.resolve_file_path(raw_path);
        let path = resolved.as_ref();
        if let Some((ref entry_path, _)) = self.entry_override {
            if path == entry_path.as_path() {
                return true;
            }
        }
        self.check_file_direct(path)
    }

    fn read(&self, raw_path: &Path) -> std::io::Result<Vec<u8>> {
        let resolved_path = self.resolve_file_path(raw_path);
        let path = resolved_path.as_ref();
        if let Some((ref entry_path, ref entry_bytes)) = self.entry_override {
            if path == entry_path.as_path() {
                return Ok(entry_bytes.clone());
            }
        }

        let mut bytes = if let Some(ref c) = self.shared_cache {
            c.read_bytes(path)?.to_vec()
        } else {
            std::fs::read(path)?
        };
        let resolved = if let Some(ref c) = self.shared_cache {
            c.canonicalize_cached(path)
                .unwrap_or_else(|_| path.to_path_buf())
        } else {
            std::fs::canonicalize(path)
                .map(crate::strip_windows_verbatim_path)
                .unwrap_or_else(|_| path.to_path_buf())
        };
        self.record_import_dir(resolved.parent());
        if self.track_partials || self.shared_cache.is_none() {
            let norm = normalize_forward_slashes(&resolved.to_string_lossy());
            self.loaded.lock().unwrap().insert(norm);
        }

        let partial_parent = resolved.parent().or_else(|| path.parent());
        if let (Some(root_dir), Some(partial_dir)) = (&self.root_dir, partial_parent) {
            if partial_dir != root_dir.as_path() && contains_ascii_url_call(&bytes) {
                if let Ok(src) = std::str::from_utf8(&bytes) {
                    if let Some(rebased) = rebase_sass_partial_urls(src, partial_dir, root_dir) {
                        bytes = rebased.into_bytes();
                    }
                }
            }
        }

        Ok(bytes)
    }

    fn canonicalize(&self, raw_path: &Path) -> std::io::Result<PathBuf> {
        let resolved = self.resolve_file_path(raw_path);
        let path = resolved.as_ref();
        if let Some((ref entry_path, _)) = self.entry_override {
            if path == entry_path.as_path() {
                return Ok(entry_path.clone());
            }
        }
        let canon = if let Some(ref c) = self.shared_cache {
            if !self.track_partials && path.is_absolute() {
                Ok(path.to_path_buf())
            } else {
                c.canonicalize_cached(path)
            }
        } else {
            std::fs::canonicalize(path).map(crate::strip_windows_verbatim_path)
        };
        if let Ok(ref real) = canon {
            self.record_import_dir(real.parent());
        }
        canon
    }
}

/// Compiles a `.scss` or `.sass` stylesheet file on disk to CSS using the pure-Rust
/// `grass_compiler` engine (avoiding loading `Dart2JS` `sass`).
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn compile_sass(
    file_path: String,
    load_paths: Option<Vec<String>>,
    minify: Option<bool>,
) -> napi::Result<String> {
    let entry_path = Path::new(&file_path);
    let resolved_load_paths = collect_sass_load_paths(Some(entry_path), load_paths.as_deref());
    let tracking_fs = TrackingSassFs::new_configured(
        None,
        false,
        entry_path.parent().map(Path::to_path_buf),
        resolved_load_paths.clone(),
        None,
    );
    let style = if minify == Some(true) {
        grass_compiler::OutputStyle::Compressed
    } else {
        grass_compiler::OutputStyle::Expanded
    };
    let opts = grass_compiler::Options::default()
        .fs(&tracking_fs)
        .style(style)
        .logger(&grass_compiler::NullLogger)
        .load_paths(resolved_load_paths.as_slice());
    grass_compiler::from_path(&file_path, &opts)
        .map_err(|err| napi::Error::from_reason(err.to_string()))
}

#[derive(Debug, Default)]
pub(crate) struct CollectingSassLogger {
    pub(crate) warnings: Mutex<Vec<NgrsDiagnostic>>,
}

impl grass_compiler::Logger for CollectingSassLogger {
    fn debug(&self, _location: codemap::SpanLoc, _message: &str) {}

    fn warn(&self, location: codemap::SpanLoc, message: &str) {
        let file_name = location.file.name().to_owned();
        let norm_file = normalize_forward_slashes(&file_name);
        if norm_file.contains("/node_modules/") {
            return;
        }
        let line_0 = location.begin.line;
        let col_0 = location.begin.column as u32;
        let line_text = Some(location.file.source_line(line_0).trim_end_matches(['\r', '\n']).to_owned());
        self.warnings.lock().unwrap().push(NgrsDiagnostic {
            code: DEFAULT_ERROR_CODE,
            category: "warning".to_owned(),
            message: message.to_owned(),
            file: (!file_name.is_empty()).then_some(norm_file),
            start: None,
            length: Some(1),
            line: Some((line_0 as u32).saturating_add(1)),
            column: Some(col_0.saturating_add(1)),
            character: Some(col_0),
            line_text,
            source: Some("sass".to_owned()),
            plugin: Some("angular-sass".to_owned()),
            related_information: None,
        });
    }
}

pub(crate) fn find_matching_call_args<'a>(rest_after_open_paren: &'a str) -> Option<&'a str> {
    let mut depth = 1usize;
    let bytes = rest_after_open_paren.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\'' | b'"' => {
                let q = bytes[i];
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == q {
                        break;
                    }
                    i += 1;
                }
            }
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&rest_after_open_paren[..i]);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

pub(crate) fn split_top_level_comma_args(args_src: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    let bytes = args_src.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'\'' | b'"' => {
                let q = bytes[i];
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == q {
                        break;
                    }
                    i += 1;
                }
            }
            b'(' | b'[' => depth += 1,
            b')' | b']' => depth = depth.saturating_sub(1),
            b',' if depth == 0 => {
                out.push(args_src[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    let tail = args_src[start..].trim();
    if !tail.is_empty() {
        out.push(tail);
    }
    out
}

pub(crate) fn collect_sass_deprecation_warnings_for_source(
    file_path: &str,
    source: &str,
    silence_deprecations: &[String],
) -> Vec<NgrsDiagnostic> {
    let norm_file = normalize_forward_slashes(file_path);
    if norm_file.is_empty() || norm_file.contains("/node_modules/") {
        return Vec::new();
    }
    let silence_global = silence_deprecations
        .iter()
        .any(|s| s == "global-builtin" || s == "import");
    let silence_color = silence_deprecations
        .iter()
        .any(|s| s == "color-functions");
    if silence_global && silence_color {
        return Vec::new();
    }

    const DEPRECATED_COLOR_FNS: &[(&str, &str)] = &[
        ("darken", "color.adjust"),
        ("lighten", "color.adjust"),
        ("saturate", "color.adjust"),
        ("desaturate", "color.adjust"),
        ("adjust-hue", "color.adjust"),
        ("opacify", "color.adjust"),
        ("fade-in", "color.adjust"),
        ("transparentize", "color.adjust"),
        ("fade-out", "color.adjust"),
        ("mix", "color.mix"),
    ];

    // Skip files defining custom `@function` overrides for the same name.
    let mut warnings = Vec::new();
    let line_starts = compute_ecma_line_starts(source);
    let bytes = source.as_bytes();
    let mut i = 0usize;
    let mut in_block_comment = false;

    while i < bytes.len() {
        if in_block_comment {
            if i + 1 < bytes.len() && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                in_block_comment = false;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            in_block_comment = true;
            i += 2;
            continue;
        }
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if bytes[i] == b'\'' || bytes[i] == b'"' {
            let q = bytes[i];
            i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == q {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }

        if bytes[i].is_ascii_alphabetic() {
            let prev = if i > 0 { Some(bytes[i - 1]) } else { None };
            let valid_boundary = !prev.is_some_and(|b| {
                b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'$' | b'@' | b'#')
            });
            let ident_start = i;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_')
            {
                i += 1;
            }
            let ident = &source[ident_start..i];
            if valid_boundary
                && i < bytes.len()
                && bytes[i] == b'('
                && let Some(&(_, replacement)) =
                    DEPRECATED_COLOR_FNS.iter().find(|&&(name, _)| name == ident)
                && !source.contains(&format!("@function {ident}"))
                && let Some(args_raw) = find_matching_call_args(&source[i + 1..])
            {
                let args = split_top_level_comma_args(args_raw);
                // Require >= 2 arguments so 1-arg CSS `filter: saturate(50%)` is never flagged!
                if args.len() >= 2 {
                    let (line_idx, col_byte) =
                        position_to_line_and_byte_offset(ident_start as u32, &line_starts);
                    let line_start_byte = line_starts[line_idx] as usize;
                    let line_end_byte = line_starts
                        .get(line_idx + 1)
                        .map_or(source.len(), |&s| s as usize);
                    let raw_line = &source[line_start_byte..line_end_byte];
                    let clean_line = raw_line.trim_end_matches(['\r', '\n']).to_owned();
                    let char_col0 = source
                        [line_start_byte..line_start_byte + col_byte as usize]
                        .encode_utf16()
                        .count() as u32;
                    let line_1 = (line_idx as u32).saturating_add(1);

                    if !silence_global {
                        let global_note = format!(
                            "Global built-in functions are deprecated and will be removed in Dart Sass 3.0.0.\nUse {replacement} instead.\n\nMore info and automated migrator: https://sass-lang.com/d/import"
                        );
                        warnings.push(NgrsDiagnostic {
                            code: DEFAULT_ERROR_CODE,
                            category: "warning".to_owned(),
                            message: "Deprecation".to_owned(),
                            file: Some(norm_file.clone()),
                            start: Some(ident_start as u32),
                            length: Some(1),
                            line: Some(line_1),
                            column: Some(char_col0.saturating_add(1)),
                            character: Some(char_col0),
                            line_text: Some(clean_line.clone()),
                            source: Some("sass".to_owned()),
                            plugin: Some("angular-sass".to_owned()),
                            related_information: Some(vec![NgrsRelatedInformation {
                                message: global_note,
                                file: None,
                                start: None,
                                length: None,
                                line: None,
                                column: None,
                                character: None,
                                line_text: None,
                            }]),
                        });
                    }

                    if !silence_color && ident != "mix" {
                        let amount_arg = args[1];
                        let suggestion_lines = match ident {
                            "darken" => format!(
                                "color.scale($color, $lightness: -{amount_arg})\ncolor.adjust($color, $lightness: -{amount_arg})"
                            ),
                            "lighten" => format!(
                                "color.scale($color, $lightness: {amount_arg})\ncolor.adjust($color, $lightness: {amount_arg})"
                            ),
                            "saturate" => format!(
                                "color.scale($color, $saturation: {amount_arg})\ncolor.adjust($color, $saturation: {amount_arg})"
                            ),
                            "desaturate" => format!(
                                "color.scale($color, $saturation: -{amount_arg})\ncolor.adjust($color, $saturation: -{amount_arg})"
                            ),
                            "adjust-hue" => format!("color.adjust($color, $hue: {amount_arg})"),
                            "opacify" | "fade-in" => format!(
                                "color.scale($color, $alpha: {amount_arg})\ncolor.adjust($color, $alpha: {amount_arg})"
                            ),
                            "transparentize" | "fade-out" => format!(
                                "color.scale($color, $alpha: -{amount_arg})\ncolor.adjust($color, $alpha: -{amount_arg})"
                            ),
                            _ => format!("{replacement}($color, {amount_arg})"),
                        };
                        let color_note = format!(
                            "{ident}() is deprecated. Suggestions:\n\n{suggestion_lines}\n\nMore info: https://sass-lang.com/d/color-functions"
                        );
                        warnings.push(NgrsDiagnostic {
                            code: DEFAULT_ERROR_CODE,
                            category: "warning".to_owned(),
                            message: "Deprecation".to_owned(),
                            file: Some(norm_file.clone()),
                            start: Some(ident_start as u32),
                            length: Some(1),
                            line: Some(line_1),
                            column: Some(char_col0.saturating_add(1)),
                            character: Some(char_col0),
                            line_text: Some(clean_line),
                            source: Some("sass".to_owned()),
                            plugin: Some("angular-sass".to_owned()),
                            related_information: Some(vec![NgrsRelatedInformation {
                                message: color_note,
                                file: None,
                                start: None,
                                length: None,
                                line: None,
                                column: None,
                                character: None,
                                line_text: None,
                            }]),
                        });
                    }
                }
            }
            continue;
        }
        i += 1;
    }

    warnings
}

pub(crate) fn collect_all_sass_warnings_for_compilation(
    entry_file: &str,
    entry_source_opt: Option<&str>,
    loaded_files: &[String],
    logger_warnings: Vec<NgrsDiagnostic>,
    silence_deprecations: &[String],
) -> Vec<NgrsDiagnostic> {
    let mut out = logger_warnings;
    let mut scanned = FxHashSet::default();
    let norm_entry = normalize_forward_slashes(entry_file);
    if !norm_entry.is_empty() && scanned.insert(norm_entry.clone()) {
        if let Some(src) = entry_source_opt {
            out.extend(collect_sass_deprecation_warnings_for_source(
                &norm_entry,
                src,
                silence_deprecations,
            ));
        } else if let Ok(src) = std::fs::read_to_string(entry_file) {
            out.extend(collect_sass_deprecation_warnings_for_source(
                &norm_entry,
                &src,
                silence_deprecations,
            ));
        }
    }
    for loaded in loaded_files {
        let norm_loaded = normalize_forward_slashes(loaded);
        if !norm_loaded.contains("/node_modules/")
            && scanned.insert(norm_loaded.clone())
            && let Ok(src) = std::fs::read_to_string(loaded)
        {
            out.extend(collect_sass_deprecation_warnings_for_source(
                &norm_loaded,
                &src,
                silence_deprecations,
            ));
        }
    }
    out
}

/// Compiles a `.scss` or `.sass` stylesheet file on disk to CSS and returns all resolved file
/// paths read during compilation (`@use` / `@forward` / `@import` partials) for Vite HMR tracking.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn compile_sass_with_deps(
    file_path: String,
    load_paths: Option<Vec<String>>,
    minify: Option<bool>,
) -> napi::Result<SassResult> {
    let entry_path = Path::new(&file_path);
    let resolved_load_paths = collect_sass_load_paths(Some(entry_path), load_paths.as_deref());
    let tracking_fs = TrackingSassFs::new_configured(
        None,
        true,
        entry_path.parent().map(Path::to_path_buf),
        resolved_load_paths.clone(),
        None,
    );
    let style = if minify == Some(true) {
        grass_compiler::OutputStyle::Compressed
    } else {
        grass_compiler::OutputStyle::Expanded
    };
    let sass_logger = CollectingSassLogger::default();
    let opts = grass_compiler::Options::default()
        .fs(&tracking_fs)
        .style(style)
        .logger(&sass_logger)
        .load_paths(resolved_load_paths.as_slice());
    let css = grass_compiler::from_path(&file_path, &opts)
        .map_err(|err| napi::Error::from_reason(err.to_string()))?;
    let loaded_files: Vec<String> = tracking_fs.loaded.into_inner().unwrap().into_iter().collect();
    let warnings = collect_all_sass_warnings_for_compilation(
        &file_path,
        None,
        &loaded_files,
        sass_logger.warnings.into_inner().unwrap(),
        &[],
    );
    Ok(SassResult {
        css,
        loaded_files,
        warnings,
    })
}

/// Compiles an in-memory `.scss` or `.sass` source string associated with `file_path` (supporting
/// Vite `transform(raw, id)`, `additionalData`, and `<style lang="scss">` blocks) using pure-Rust
/// `grass_compiler`, returning compiled CSS and all resolved partial paths read from disk.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn compile_sass_source_with_deps(
    source: String,
    file_path: String,
    load_paths: Option<Vec<String>>,
    minify: Option<bool>,
    indented: Option<bool>,
) -> napi::Result<SassResult> {
    let orig_path = Path::new(&file_path);
    let want_indented = indented.unwrap_or_else(|| {
        orig_path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("sass"))
    });
    let expected_ext = if want_indented { "sass" } else { "scss" };
    let has_matching_ext = orig_path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(expected_ext));
    let effective_entry = if has_matching_ext {
        orig_path.to_path_buf()
    } else {
        PathBuf::from(format!("{file_path}.{expected_ext}"))
    };
    let root_dir = orig_path.parent().map(Path::to_path_buf);
    let resolved_load_paths = collect_sass_load_paths(Some(orig_path), load_paths.as_deref());
    let tracking_fs = TrackingSassFs::new_configured(
        None,
        true,
        root_dir,
        resolved_load_paths.clone(),
        Some((effective_entry.clone(), source.clone().into_bytes())),
    );
    let style = if minify == Some(true) {
        grass_compiler::OutputStyle::Compressed
    } else {
        grass_compiler::OutputStyle::Expanded
    };
    let syntax = if want_indented {
        grass_compiler::InputSyntax::Sass
    } else {
        grass_compiler::InputSyntax::Scss
    };
    let sass_logger = CollectingSassLogger::default();
    let opts = grass_compiler::Options::default()
        .fs(&tracking_fs)
        .style(style)
        .input_syntax(syntax)
        .logger(&sass_logger)
        .load_paths(resolved_load_paths.as_slice());
    let css = grass_compiler::from_path(&effective_entry, &opts)
        .map_err(|err| napi::Error::from_reason(err.to_string()))?;
    let loaded_files: Vec<String> = tracking_fs.loaded.into_inner().unwrap().into_iter().collect();
    let warnings = collect_all_sass_warnings_for_compilation(
        &file_path,
        Some(&source),
        &loaded_files,
        sass_logger.warnings.into_inner().unwrap(),
        &[],
    );
    Ok(SassResult {
        css,
        loaded_files,
        warnings,
    })
}

/// Compiles an inline `.scss` or `.sass` stylesheet string to CSS using pure-Rust `grass_compiler`.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn compile_sass_string(
    source: String,
    load_paths: Option<Vec<String>>,
    minify: Option<bool>,
    indented: Option<bool>,
) -> napi::Result<String> {
    let resolved_load_paths = collect_sass_load_paths(None, load_paths.as_deref());
    let tracking_fs = TrackingSassFs::new_configured(
        None,
        false,
        None,
        resolved_load_paths.clone(),
        None,
    );
    let style = if minify == Some(true) {
        grass_compiler::OutputStyle::Compressed
    } else {
        grass_compiler::OutputStyle::Expanded
    };
    let syntax = if indented == Some(true) {
        grass_compiler::InputSyntax::Sass
    } else {
        grass_compiler::InputSyntax::Scss
    };
    let opts = grass_compiler::Options::default()
        .fs(&tracking_fs)
        .style(style)
        .input_syntax(syntax)
        .logger(&grass_compiler::NullLogger)
        .load_paths(resolved_load_paths.as_slice());
    grass_compiler::from_string(source, &opts)
        .map_err(|err| napi::Error::from_reason(err.to_string()))
}

#[napi(object)]
pub struct GlobalStyleBundleOptions {
    pub workspace_root: String,
    pub project_root: Option<String>,
    pub project_source_root: Option<String>,
    pub include_paths: Option<Vec<String>>,
    pub minify: Option<bool>,
    pub remove_special_comments: Option<bool>,
    pub asset_map: Option<HashMap<String, String>>,
}

/// Bundles one or more global `.scss`, `.sass`, or `.css` stylesheets (resolving `@use`, `@forward`,
/// and recursive plain-CSS `@import`s, rebasing relative `url(...)` assets, and optionally minifying)
/// 100% natively in Rust.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn bundle_global_style(
    files: Vec<String>,
    options: GlobalStyleBundleOptions,
) -> napi::Result<SassResult> {
    let input = styles_pipeline::GlobalStyleBundleInput {
        files,
        workspace_root: options.workspace_root,
        project_root: options.project_root,
        project_source_root: options.project_source_root,
        include_paths: options.include_paths.unwrap_or_default(),
        minify: options.minify.unwrap_or(false),
        remove_special_comments: options.remove_special_comments.unwrap_or(true),
        asset_map: options.asset_map.unwrap_or_default(),
    };
    styles_pipeline::bundle_global_style_native(&input).map_err(napi::Error::from_reason)
}

#[napi(object)]
pub struct InlineCriticalCssOptions {
    pub output_path: String,
    pub deploy_url: Option<String>,
    pub minify: Option<bool>,
    pub auto_csp: Option<bool>,
    pub stylesheets: Option<HashMap<String, String>>,
}

/// Extracts and inlines critical above-the-fold CSS (`:root`, matching elements, `@font-face`,
/// `@keyframes`, `@media`) into `html` and converts local `<link rel="stylesheet">` tags into
/// non-blocking `media="print"` links with `<noscript>` fallbacks and `ngCspNonce` / `ngCspMedia`
/// CSP support, 100% natively in Rust without `beasties` or `postcss`.
#[napi]
#[allow(clippy::needless_pass_by_value)]
pub fn inline_critical_css(html: String, options: InlineCriticalCssOptions) -> String {
    let input = styles_pipeline::CriticalCssInlineInput {
        html,
        output_path: options.output_path,
        deploy_url: options.deploy_url,
        minify: options.minify.unwrap_or(true),
        auto_csp: options.auto_csp.unwrap_or(false),
        stylesheets: options.stylesheets.unwrap_or_default(),
    };
    styles_pipeline::inline_critical_css_native(&input)
}

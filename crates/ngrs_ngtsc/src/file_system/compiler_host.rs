//! `NgtscCompilerHost` and `tsrs_vfs::FS` adapter bridging `ngrs_ngtsc` [`FileSystem`] to `tsrs_compiler`.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/file_system/src/compiler_host.ts`.

use std::sync::Arc;
use std::time::SystemTime;

use rustc_hash::FxHashSet;
use tsrs_ast::{ExternalModuleIndicatorOptions, SourceFile, SourceFileParseOptions};
use tsrs_compiler::{CompilerHost, Program, ProgramOptions};
use tsrs_core::{
    CompilerOptions, NewLineKind, P, ScriptTarget, ensure_script_kind_from_file_name, tspath,
};
use tsrs_tsoptions::{
    ParseConfigHost, ParsedCommandLine, get_default_lib_file_name,
    new_tsconfig_source_file_from_file_path, parse_json_source_file_config_file_content,
};
use tsrs_vfs::{Entries, FS, FileInfo, FileMode};

use super::api::FileSystem;
use super::logical::CanonicalFileNameProvider;
use super::types::{AbsoluteFsPath, FsResult};

/// Adapts any `ngrs_ngtsc` [`FileSystem`] (including `MockFileSystem` and `OsFileSystem`) to
/// `tsrs_vfs::FS`, so it can be passed directly into `tsrs_compiler::new_compiler_host` and
/// `tsrs_compiler::new_program`.
///
/// Embedded TypeScript standard libraries (`bundled:///libs/...`) are also served transparently.
pub struct NgtscVfsAdapter {
    fs: Arc<dyn FileSystem>,
}

impl NgtscVfsAdapter {
    pub fn new(fs: Arc<dyn FileSystem>) -> Self {
        Self { fs }
    }

    pub fn fs(&self) -> &dyn FileSystem {
        &*self.fs
    }

    pub fn fs_arc(&self) -> &Arc<dyn FileSystem> {
        &self.fs
    }

    fn normalize_export_rel(rel: &str) -> String {
        if rel.starts_with("./") || rel.starts_with("../") {
            rel.to_string()
        } else {
            format!("./{}", rel.trim_start_matches('/'))
        }
    }

    fn resolve_existing_dts(&self, pkg_dir: &str, rel: &str) -> Option<String> {
        let norm = Self::normalize_export_rel(rel);
        let abs = tspath::combine_paths(pkg_dir, &[&norm]);
        self.file_exists(&abs).then_some(norm)
    }

    fn has_js_export_condition(cond_map: &serde_json::Map<String, serde_json::Value>) -> bool {
        const JS_CONDS: &[&str] = &[
            "default",
            "import",
            "require",
            "module",
            "node",
            "browser",
            "es2022",
            "es2020",
            "es2015",
            "esm2022",
            "esm2020",
            "fesm2022",
            "fesm2020",
            "development",
            "production",
        ];
        JS_CONDS.iter().any(|k| cond_map.contains_key(*k))
    }

    fn dts_from_cond_targets(
        &self,
        pkg_dir: &str,
        cond_map: &serde_json::Map<String, serde_json::Value>,
    ) -> Option<String> {
        for val in cond_map.values() {
            let Some(target) = val.as_str() else {
                continue;
            };
            for (ext, replacements) in [
                (".mjs", &[".d.mts", ".d.ts"][..]),
                (".cjs", &[".d.cts", ".d.ts"][..]),
                (".js", &[".d.ts"][..]),
            ] {
                if let Some(stem) = target.strip_suffix(ext) {
                    for rep in replacements {
                        let cand = format!("{stem}{rep}");
                        if let Some(found) = self.resolve_existing_dts(pkg_dir, &cand) {
                            return Some(found);
                        }
                    }
                }
            }
        }
        None
    }

    fn prepend_types_condition(
        cond_map: &mut serde_json::Map<String, serde_json::Value>,
        dts_rel: String,
    ) {
        let mut updated = serde_json::Map::with_capacity(cond_map.len() + 1);
        updated.insert("types".to_string(), serde_json::Value::String(dts_rel));
        for (k, v) in std::mem::take(cond_map) {
            updated.insert(k, v);
        }
        *cond_map = updated;
    }

    /// Legacy Angular Package Format (APF v12–v15) packages in `node_modules` often declare
    /// top-level `"typings": "./index.d.ts"` alongside `"exports": { ".": { "es2020": "...", "default": "..." } }`
    /// without `"types"` inside `"exports"`. Under TS 7 `moduleResolution: "bundler"`, `package.json`
    /// `exports` are respected and non-TS `.mjs` targets are skipped without falling back to top-level
    /// `"typings"` unless `"types"` is present as the first condition in `"exports"`.
    fn augment_legacy_apf_package_json_exports(
        &self,
        pkg_json_path: &str,
        raw: &str,
    ) -> Option<String> {
        let mut root: serde_json::Value = serde_json::from_str(raw).ok()?;
        let top_types = root
            .get("typings")
            .and_then(serde_json::Value::as_str)
            .or_else(|| root.get("types").and_then(serde_json::Value::as_str))
            .map(str::to_string);
        let pkg_dir = self.fs.dirname_str(pkg_json_path);
        let exports_map = root.get_mut("exports")?.as_object_mut()?;
        if exports_map.is_empty() {
            return None;
        }

        let is_subpath_map = exports_map
            .keys()
            .any(|k| k == "." || k.starts_with("./"));
        let mut changed = false;

        if !is_subpath_map {
            if !exports_map.contains_key("types")
                && !exports_map.contains_key("typings")
                && Self::has_js_export_condition(exports_map)
            {
                let dts = top_types
                    .as_deref()
                    .and_then(|t| self.resolve_existing_dts(&pkg_dir, t))
                    .or_else(|| self.resolve_existing_dts(&pkg_dir, "./index.d.ts"))
                    .or_else(|| self.dts_from_cond_targets(&pkg_dir, exports_map));
                if let Some(dts_rel) = dts {
                    Self::prepend_types_condition(exports_map, dts_rel);
                    changed = true;
                }
            }
        } else {
            for (subpath_key, subpath_val) in exports_map.iter_mut() {
                let Some(cond_map) = subpath_val.as_object_mut() else {
                    continue;
                };
                if cond_map.contains_key("types")
                    || cond_map.contains_key("typings")
                    || !Self::has_js_export_condition(cond_map)
                    || subpath_key.contains('*')
                {
                    continue;
                }
                let dts = if subpath_key == "." {
                    top_types
                        .as_deref()
                        .and_then(|t| self.resolve_existing_dts(&pkg_dir, t))
                        .or_else(|| self.resolve_existing_dts(&pkg_dir, "./index.d.ts"))
                        .or_else(|| self.dts_from_cond_targets(&pkg_dir, cond_map))
                } else if let Some(sub_rel) = subpath_key.strip_prefix("./") {
                    let sec_pkg_abs = self.fs.resolve(&[&pkg_dir, sub_rel, "package.json"]);
                    let from_sec_pkg = self
                        .fs
                        .read_file(&sec_pkg_abs)
                        .ok()
                        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                        .and_then(|v| {
                            v.get("typings")
                                .and_then(serde_json::Value::as_str)
                                .or_else(|| v.get("types").and_then(serde_json::Value::as_str))
                                .map(str::to_string)
                        })
                        .and_then(|sec_t| {
                            let combined = tspath::combine_paths(sub_rel, &[&sec_t]);
                            self.resolve_existing_dts(&pkg_dir, &combined)
                        });
                    from_sec_pkg
                        .or_else(|| {
                            self.resolve_existing_dts(&pkg_dir, &format!("./{sub_rel}/index.d.ts"))
                        })
                        .or_else(|| {
                            self.resolve_existing_dts(&pkg_dir, &format!("./{sub_rel}.d.ts"))
                        })
                        .or_else(|| self.dts_from_cond_targets(&pkg_dir, cond_map))
                } else {
                    None
                };

                if let Some(dts_rel) = dts {
                    Self::prepend_types_condition(cond_map, dts_rel);
                    changed = true;
                }
            }
        }

        changed.then(|| serde_json::to_string(&root).ok()).flatten()
    }
}

/// Converts any `ngrs_ngtsc` [`FileSystem`] into an `Arc<dyn tsrs_vfs::FS>` wrapped with
/// `tsrs_vfs::bundled::wrap_fs` so all `bundled:///libs/lib.*.d.ts` entries and directory listings
/// work out of the box with `tsrs_compiler::new_compiler_host` and `tsrs_compiler::new_program`.
pub fn into_tsrs_vfs(fs: Arc<dyn FileSystem>) -> Arc<dyn FS> {
    Arc::new(tsrs_vfs::bundled::wrap_fs(NgtscVfsAdapter::new(fs)))
}

impl FS for NgtscVfsAdapter {
    fn use_case_sensitive_file_names(&self) -> bool {
        self.fs.is_case_sensitive()
    }

    fn file_exists(&self, path: &str) -> bool {
        if tsrs_vfs::bundled::embedded_file(path).is_some() {
            return true;
        }
        let abs_path = self.fs.resolve(&[path]);
        self.fs.stat(&abs_path).is_ok_and(|s| s.is_file())
    }

    fn read_file(&self, path: &str) -> Option<String> {
        if let Some(embedded) = tsrs_vfs::bundled::embedded_file(path) {
            return Some(embedded.to_string());
        }
        let abs_path = self.fs.resolve(&[path]);
        let raw = self.fs.read_file(&abs_path).ok()?;
        let path_str = abs_path.as_str();
        if (path_str.ends_with("/package.json") || path_str.ends_with("\\package.json"))
            && (path_str.contains("/node_modules/") || path_str.contains("\\node_modules\\"))
            && raw.contains("\"exports\"")
            && let Some(augmented) = self.augment_legacy_apf_package_json_exports(path_str, &raw)
        {
            return Some(augmented);
        }
        Some(raw)
    }

    fn write_file(&self, path: &str, data: &str) -> Result<(), String> {
        let abs_path = self.fs.resolve(&[path]);
        if self
            .fs
            .write_file(&abs_path, data.as_bytes(), false)
            .is_ok()
        {
            return Ok(());
        }
        let parent = AbsoluteFsPath::new_unchecked(self.fs.dirname_str(abs_path.as_str()));
        self.fs.ensure_dir(&parent).map_err(|e| e.to_string())?;
        self.fs
            .write_file(&abs_path, data.as_bytes(), false)
            .map_err(|e| e.to_string())
    }

    fn append_file(&self, path: &str, data: &str) -> Result<(), String> {
        let abs_path = self.fs.resolve(&[path]);
        let mut current = if self.file_exists(abs_path.as_str()) {
            self.fs
                .read_file(&abs_path)
                .map_err(|e| e.to_string())?
        } else {
            String::new()
        };
        current.push_str(data);
        self.write_file(abs_path.as_str(), &current)
    }

    fn remove(&self, path: &str) -> Result<(), String> {
        let abs_path = self.fs.resolve(&[path]);
        let Ok(st) = self.fs.lstat(&abs_path) else {
            return Ok(());
        };
        if st.is_directory() {
            self.fs.remove_deep(&abs_path).map_err(|e| e.to_string())
        } else {
            self.fs.remove_file(&abs_path).map_err(|e| e.to_string())
        }
    }

    fn chtimes(&self, path: &str, _a_time: SystemTime, _m_time: SystemTime) -> Result<(), String> {
        let abs_path = self.fs.resolve(&[path]);
        if !self.fs.exists(&abs_path) {
            return Err(format!("ENOENT: {abs_path} does not exist"));
        }
        Ok(())
    }

    fn directory_exists(&self, path: &str) -> bool {
        if path == "bundled:///libs" || path == "bundled:///" {
            return true;
        }
        let abs_path = self.fs.resolve(&[path]);
        self.fs.stat(&abs_path).is_ok_and(|s| s.is_directory())
    }

    fn get_accessible_entries(&self, path: &str) -> Entries {
        let abs_path = self.fs.resolve(&[path]);
        if let Some(fast) = self.fs.get_accessible_entries_fast(&abs_path) {
            return fast;
        }
        let Ok(children) = self.fs.readdir(&abs_path) else {
            return Entries::default();
        };

        let mut files = Vec::new();
        let mut directories = Vec::new();
        let mut symlinks = FxHashSet::default();

        for child in children {
            let name = child.as_str();
            if name == "." || name == ".." {
                continue;
            }
            let child_path =
                AbsoluteFsPath::new_unchecked(self.fs.join_str(abs_path.as_str(), &[name]));
            if self
                .fs
                .lstat(&child_path)
                .is_ok_and(|st| st.is_symbolic_link())
            {
                symlinks.insert(name.to_string());
            }
            if let Ok(st) = self.fs.stat(&child_path) {
                if st.is_directory() {
                    directories.push(child.into_string());
                } else if st.is_file() {
                    files.push(child.into_string());
                }
            }
        }

        Entries {
            files,
            directories,
            symlinks: Some(symlinks),
        }
    }

    fn stat(&self, path: &str) -> Option<FileInfo> {
        if let Some(embedded) = tsrs_vfs::bundled::embedded_file(path) {
            let name = path.rsplit('/').next().unwrap_or(path).to_string();
            return Some(FileInfo {
                name,
                size: embedded.len() as i64,
                mode: FileMode::None,
                mod_time: None,
            });
        }
        if path == "bundled:///libs" || path == "bundled:///" {
            return Some(FileInfo {
                name: "libs".to_string(),
                size: 0,
                mode: FileMode::Dir,
                mod_time: None,
            });
        }

        let abs_path = self.fs.resolve(&[path]);
        let st = self.fs.stat(&abs_path).ok()?;
        let name = self.fs.basename(abs_path.as_str(), None).into_string();
        if st.is_directory() {
            Some(FileInfo {
                name,
                size: 0,
                mode: FileMode::Dir,
                mod_time: None,
            })
        } else if st.is_file() {
            Some(FileInfo {
                name,
                size: 0,
                mode: FileMode::None,
                mod_time: None,
            })
        } else {
            None
        }
    }

    fn realpath(&self, path: &str) -> String {
        if path.starts_with("bundled:///") {
            return path.to_string();
        }
        let abs_path = self.fs.resolve(&[path]);
        self.fs
            .realpath(&abs_path)
            .map_or_else(|_| abs_path.into_string(), AbsoluteFsPath::into_string)
    }
}

/// Compiler host backed by an `ngrs_ngtsc` [`FileSystem`] and integrated with `tsrs_compiler`.
///
/// Mirrors Angular's `NgtscCompilerHost`.
pub struct NgtscCompilerHost {
    fs: Arc<dyn FileSystem>,
    vfs: Arc<dyn FS>,
    options: CompilerOptions,
    current_directory: String,
    default_lib_location: String,
    tsrs_host: Arc<dyn CompilerHost>,
}

impl NgtscCompilerHost {
    pub fn new(fs: Arc<dyn FileSystem>, options: CompilerOptions) -> Self {
        let current_directory = fs.pwd().into_string();
        let fs_default_lib = fs.get_default_lib_location();
        // If the configured FileSystem explicitly contains its default lib directory (e.g. a mock
        // `/node_modules/typescript/lib`), use it; otherwise fall back to `tsrs_vfs::bundled::default_lib_path()`
        // so `MockFileSystem` tests get TypeScript's embedded `lib.*.d.ts` automatically.
        let effective_tsrs_lib = if fs.exists(&fs_default_lib) {
            fs_default_lib.as_str().to_string()
        } else {
            tsrs_vfs::bundled::default_lib_path()
        };
        let vfs = into_tsrs_vfs(Arc::clone(&fs));
        let tsrs_host = tsrs_compiler::new_cached_fs_compiler_host(
            &current_directory,
            Arc::clone(&vfs),
            &effective_tsrs_lib,
            None,
            None,
            None,
        );

        Self {
            fs,
            vfs,
            options,
            current_directory,
            default_lib_location: fs_default_lib.into_string(),
            tsrs_host,
        }
    }

    pub fn with_defaults(fs: Arc<dyn FileSystem>) -> Self {
        Self::new(fs, CompilerOptions::default())
    }

    /// Underlying `ngrs_ngtsc` [`FileSystem`].
    pub fn fs(&self) -> &dyn FileSystem {
        &*self.fs
    }

    /// Cloned `Arc` to the underlying [`FileSystem`].
    pub fn fs_arc(&self) -> &Arc<dyn FileSystem> {
        &self.fs
    }

    /// `tsrs_vfs::FS` adapter suitable for `tsrs_compiler::new_compiler_host`.
    pub fn vfs(&self) -> &Arc<dyn FS> {
        &self.vfs
    }

    /// `tsrs_compiler::CompilerHost` suitable for `tsrs_compiler::ProgramOptions::new` and
    /// `tsrs_compiler::new_program`.
    pub fn tsrs_host(&self) -> Arc<dyn CompilerHost> {
        Arc::clone(&self.tsrs_host)
    }

    pub fn options(&self) -> &CompilerOptions {
        &self.options
    }

    /// Parses a single `SourceFile` via `tsrs_parser` if `file_name` exists as a regular file.
    ///
    /// Mirrors `NgtscCompilerHost.getSourceFile(fileName, languageVersion)`.
    pub fn get_source_file(
        &self,
        file_name: &str,
        _language_version: ScriptTarget,
    ) -> Option<P<SourceFile>> {
        if !file_name.starts_with("bundled:///") && !self.file_exists(file_name) {
            return None;
        }
        let abs = self.fs.resolve(&[file_name]);
        let path = tspath::to_path(
            abs.as_str(),
            &self.current_directory,
            self.use_case_sensitive_file_names(),
        );
        let parse_opts = SourceFileParseOptions {
            file_name: abs.into_string(),
            path,
            external_module_indicator_options: ExternalModuleIndicatorOptions::default(),
        };
        if let Some(embedded) = tsrs_vfs::bundled::embedded_file(file_name) {
            let script_kind = ensure_script_kind_from_file_name(file_name);
            return Some(tsrs_parser::parse_source_file_embedded(
                parse_opts,
                embedded,
                script_kind,
            ));
        }
        self.tsrs_host.get_source_file(parse_opts)
    }

    pub fn get_default_lib_file_name(&self, options: &CompilerOptions) -> String {
        let lib_file = get_default_lib_file_name(options);
        self.fs.join_str(&self.default_lib_location, &[lib_file])
    }

    pub fn get_default_lib_location(&self) -> &str {
        &self.default_lib_location
    }

    pub fn write_file(&self, file_name: &str, data: &str) -> FsResult<()> {
        let path = self.fs.resolve(&[file_name]);
        if self.fs.write_file(&path, data.as_bytes(), false).is_ok() {
            return Ok(());
        }
        let dir = AbsoluteFsPath::new_unchecked(self.fs.dirname_str(path.as_str()));
        self.fs.ensure_dir(&dir)?;
        self.fs.write_file(&path, data.as_bytes(), false)
    }

    pub fn get_current_directory(&self) -> String {
        self.fs.pwd().into_string()
    }

    pub fn get_canonical_file_name(&self, file_name: &str) -> String {
        if self.use_case_sensitive_file_names() {
            file_name.to_string()
        } else {
            file_name.to_lowercase()
        }
    }

    pub fn use_case_sensitive_file_names(&self) -> bool {
        self.fs.is_case_sensitive()
    }

    pub fn get_new_line(&self) -> &'static str {
        match self.options.new_line {
            NewLineKind::CRLF => "\r\n",
            NewLineKind::LF => "\n",
            NewLineKind::None => {
                if cfg!(windows) {
                    "\r\n"
                } else {
                    "\n"
                }
            }
        }
    }

    pub fn file_exists(&self, file_name: &str) -> bool {
        self.vfs.file_exists(file_name)
    }

    pub fn directory_exists(&self, dir_name: &str) -> bool {
        self.vfs.directory_exists(dir_name)
    }

    pub fn read_file(&self, file_name: &str) -> Option<String> {
        self.vfs.read_file(file_name)
    }

    pub fn realpath(&self, path: &str) -> String {
        self.vfs.realpath(path)
    }

    /// Parses a `tsconfig.json` string against this host's virtual/physical [`FileSystem`].
    pub fn parse_tsconfig_json(&self, tsconfig_path: &str, json_text: &str) -> ParsedCommandLine {
        let abs_config = self.fs.resolve(&[tsconfig_path]);
        let cwd = self.get_current_directory();
        let base_dir = self.fs.dirname_str(abs_config.as_str());
        let tsconfig_sf = new_tsconfig_source_file_from_file_path(
            abs_config.as_str(),
            tspath::to_path(abs_config.as_str(), &cwd, self.use_case_sensitive_file_names()),
            json_text,
        );
        parse_json_source_file_config_file_content(
            tsconfig_sf,
            self,
            &base_dir,
            None,
            None,
            abs_config.as_str(),
            &[],
            None,
        )
    }

    /// Creates a `tsrs_compiler::Program` backed by this host's [`FileSystem`].
    pub fn create_program(&self, config: P<ParsedCommandLine>) -> &'static Program {
        let mut opts = ProgramOptions::new(config, self.tsrs_host());
        opts.single_threaded = self.options.single_threaded;
        opts.checker_regions = true;
        tsrs_compiler::new_program(&tsrs_core::Context::background(), opts).expect("background Context cannot be canceled")
    }

    /// Creates a single-threaded `tsrs_compiler::Program` (avoids spawning multi-hundred-MB
    /// worker/checker thread pools in unit tests and embedded invocations).
    pub fn create_single_threaded_program(&self, config: P<ParsedCommandLine>) -> &'static Program {
        let mut opts = ProgramOptions::new(config, self.tsrs_host());
        opts.single_threaded = tsrs_core::Tristate::True;
        opts.checker_regions = true;
        tsrs_compiler::new_program(&tsrs_core::Context::background(), opts).expect("background Context cannot be canceled")
    }
}

impl CanonicalFileNameProvider for NgtscCompilerHost {
    fn get_canonical_file_name(&self, file_name: &str) -> String {
        Self::get_canonical_file_name(self, file_name)
    }
}

impl ParseConfigHost for NgtscCompilerHost {
    fn fs(&self) -> &dyn FS {
        &*self.vfs
    }

    fn get_current_directory(&self) -> &str {
        &self.current_directory
    }
}

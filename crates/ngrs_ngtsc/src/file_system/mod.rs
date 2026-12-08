//! Port of `@angular/compiler-cli/src/ngtsc/file_system/` built on `tsrs_vfs`.
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/file_system/`

pub mod api;
pub mod compiler_host;
pub mod dts_skeleton;
pub mod helpers;
pub mod logical;
pub mod os_fs;
pub mod testing;
pub mod types;

pub use api::{FileSystem, InvalidFileSystem, PathManipulation, ReadonlyFileSystem};
pub use compiler_host::{NgtscCompilerHost, NgtscVfsAdapter, into_tsrs_vfs};
pub use helpers::{
    ScopedThreadFileSystemGuard, absolute_from, absolute_from_source_file, active_file_system_opt,
    basename, dirname, extname, get_file_system, get_source_file_or_error,
    is_file_system_configured, is_local_relative_path, is_root, is_rooted, join, read_directory,
    relative, relative_from, reset_file_system, resolve, set_file_system, set_global_file_system,
    to_relative_import, to_relative_import_str, try_absolute_from, try_relative_from,
    with_file_system,
};
pub use logical::{CanonicalFileNameProvider, LogicalFileSystem, LogicalProjectPath};
pub use os_fs::{
    NodeJSFileSystem, NodeJSPathManipulation, NodeJSReadonlyFileSystem, OsFileSystem,
};
pub use types::{
    AbsoluteFsPath, FileStats, FileSystemError, FsResult, PathSegment, PathString, PathStyle,
    RelativePath, is_any_rooted, normalize_separators, posix_basename, posix_dirname,
    posix_is_rooted, posix_join, posix_normalize, posix_relative, posix_resolve, strip_extension,
    win32_basename, win32_dirname, win32_is_rooted, win32_join, win32_normalize, win32_relative,
    win32_resolve,
};

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tsrs_compiler::ProgramOptions;
    use tsrs_core::{P, ScriptTarget};

    use super::testing::{
        MockFileSystemNative, MockFileSystemPosix, MockFileSystemWindows, MockFolder, MockOsKind,
        init_mock_file_system, run_in_each_file_system,
    };
    use super::*;

    #[test]
    fn posix_and_win32_path_manipulation() {
        // POSIX
        assert_eq!(posix_resolve("/a/b", &["../c", "d.ts"]).as_str(), "/a/c/d.ts");
        assert_eq!(posix_resolve("/a/b", &["/x/y", "z.ts"]).as_str(), "/x/y/z.ts");
        assert_eq!(posix_dirname("/a/b/c.ts"), "/a/b");
        assert_eq!(posix_dirname("/a"), "/");
        assert_eq!(posix_dirname("/"), "/");
        assert_eq!(posix_basename("/a/b/foo.ts", Some(".ts")).as_str(), "foo");
        assert_eq!(types::extname("/a/b/foo.d.ts"), ".ts");
        assert_eq!(types::extname("/a/b/.gitignore"), "");
        assert_eq!(posix_join("/a/b", &["../c", "./d"]).as_str(), "/a/c/d");
        assert_eq!(posix_relative("/a/b/c", "/a/d/e.ts").as_str(), "../../d/e.ts");
        assert!(AbsoluteFsPath::new_unchecked("/").is_root());
        assert!(!AbsoluteFsPath::new_unchecked("/a").is_root());

        // Windows
        assert_eq!(
            win32_resolve("C:/work", &["D:\\foo\\test.txt"]).as_str(),
            "D:/foo/test.txt"
        );
        assert_eq!(
            win32_resolve("C:/work", &["/sub/file.ts"]).as_str(),
            "C:/sub/file.ts"
        );
        assert_eq!(win32_dirname("C:/a/b"), "C:/a");
        assert_eq!(win32_dirname("C:/a"), "C:/");
        assert_eq!(win32_dirname("C:/"), "C:/");
        assert!(AbsoluteFsPath::new_unchecked("C:/").is_root());
        assert_eq!(
            win32_relative("C:\\a\\b\\c", "D:\\a\\b\\d"),
            RelativePath::Absolute(AbsoluteFsPath::new_unchecked("D:/a/b/d"))
        );
        assert_eq!(
            win32_relative("C:/a/b/c", "C:/a/d/e.ts").as_str(),
            "../../d/e.ts"
        );

        // strip_extension
        assert_eq!(strip_extension("/a/b.d.ts"), "/a/b");
        assert_eq!(strip_extension("/a/b.tsx"), "/a/b");
        assert_eq!(strip_extension("/a/b.ts"), "/a/b");
        assert_eq!(strip_extension("/a/b.js"), "/a/b");
        assert_eq!(strip_extension("/a/b.css"), "/a/b.css");
    }

    #[test]
    fn helpers_absolute_from_and_relative_from() {
        run_in_each_file_system(|os| {
            let abs = absolute_from("/test.txt");
            if os == MockOsKind::Windows {
                assert_eq!(abs.as_str(), "C:/test.txt");
                assert_eq!(
                    absolute_from("D:\\foo\\test.txt").as_str(),
                    "D:/foo/test.txt"
                );
                assert!(try_relative_from("C:/a/b/c.txt").is_err());
            } else {
                assert_eq!(abs.as_str(), "/test.txt");
            }
            assert!(try_absolute_from("test.txt").is_err());

            let rel = relative_from("a/b/c.txt");
            assert_eq!(rel.as_str(), "a/b/c.txt");
            assert!(try_relative_from("/a/b/c.txt").is_err());
        });
    }

    #[test]
    #[should_panic(expected = "FileSystem has not been configured")]
    fn invalid_file_system_panics_when_unconfigured() {
        reset_file_system();
        let _ = absolute_from("/foo.ts");
    }

    #[test]
    fn mock_file_system_symlinks_and_operations() {
        run_in_each_file_system(|_os| {
            let fs = get_file_system();
            let target_path = fs.resolve(&["/link/target"]);
            let symlink_path = fs.resolve(&["/src/symlink"]);
            let pkg_in_target = fs.resolve(&[target_path.as_str(), "package.json"]);
            let pkg_via_symlink = fs.resolve(&[symlink_path.as_str(), "package.json"]);

            fs.ensure_dir(&target_path).unwrap();
            fs.ensure_dir(&fs.resolve(&["/src"])).unwrap();
            fs.write_file_str(&pkg_in_target, "{}").unwrap();
            fs.symlink(&target_path, &symlink_path).unwrap();

            assert!(fs.exists(&pkg_via_symlink));
            assert!(!fs.exists(&fs.resolve(&[symlink_path.as_str(), "unknown.json"])));
            assert_eq!(fs.read_file(&pkg_in_target).unwrap(), "{}");
            assert_eq!(fs.read_file(&pkg_via_symlink).unwrap(), "{}");

            assert_eq!(fs.realpath(&pkg_via_symlink).unwrap(), pkg_in_target);
            assert_eq!(fs.realpath(&pkg_in_target).unwrap(), pkg_in_target);

            assert!(!fs.stat(&symlink_path).unwrap().is_symbolic_link());
            assert!(fs.stat(&symlink_path).unwrap().is_directory());
            assert!(fs.lstat(&symlink_path).unwrap().is_symbolic_link());

            assert!(!fs.stat(&pkg_via_symlink).unwrap().is_symbolic_link());
            assert!(!fs.lstat(&pkg_via_symlink).unwrap().is_symbolic_link());

            // Exclusive write fails when file already exists
            assert!(fs.write_file(&pkg_in_target, b"{}", true).is_err());

            // copy_file, move_file, readdir, remove_file, remove_deep
            let copy_dest = fs.resolve(&["/src/copied.json"]);
            fs.copy_file(&pkg_in_target, &copy_dest).unwrap();
            assert_eq!(fs.read_file(&copy_dest).unwrap(), "{}");

            let moved_dest = fs.resolve(&["/src/moved.json"]);
            fs.move_file(&copy_dest, &moved_dest).unwrap();
            assert!(!fs.exists(&copy_dest));
            assert_eq!(fs.read_file(&moved_dest).unwrap(), "{}");

            let entries = fs.readdir(&fs.resolve(&["/src"])).unwrap();
            assert!(entries.iter().any(|e| e.as_str() == "moved.json"));

            fs.remove_file(&moved_dest).unwrap();
            assert!(!fs.exists(&moved_dest));

            fs.remove_deep(&fs.resolve(&["/src"])).unwrap();
            assert!(!fs.exists(&fs.resolve(&["/src"])));
        });
    }

    #[test]
    fn logical_file_system_spec() {
        run_in_each_file_system(|_os| {
            let fs = get_file_system();
            let host = NgtscCompilerHost::with_defaults(Arc::clone(&fs));

            // Single root
            let lfs = LogicalFileSystem::new(vec![absolute_from("/test")], &host);
            assert_eq!(
                lfs.logical_path_of_file(&absolute_from("/test/foo/foo.ts"))
                    .as_deref(),
                Some("/foo/foo")
            );
            assert_eq!(
                lfs.logical_path_of_file(&absolute_from("/test/bar/bar.ts"))
                    .as_deref(),
                Some("/bar/bar")
            );
            assert_eq!(
                lfs.logical_path_of_file(&absolute_from("/not-test/bar.ts")),
                None
            );
            assert_eq!(
                lfs.logical_path_of_file(&absolute_from("/test2/bar.ts")),
                None
            );
            assert_eq!(
                lfs.logical_path_of_file(&absolute_from("/test/node_modules/pkg/index.d.ts")),
                None
            );

            // Multi-root & nested rootDirs
            let nested = LogicalFileSystem::new(
                vec![absolute_from("/test"), absolute_from("/test/dist")],
                &host,
            );
            assert_eq!(
                nested
                    .logical_path_of_file(&absolute_from("/test/foo.ts"))
                    .as_deref(),
                Some("/foo")
            );
            assert_eq!(
                nested
                    .logical_path_of_file(&absolute_from("/test/dist/foo.ts"))
                    .as_deref(),
                Some("/foo")
            );

            // `/` root and trailing slash root
            let root_lfs = LogicalFileSystem::new(vec![absolute_from("/")], &host);
            assert_eq!(
                root_lfs
                    .logical_path_of_file(&absolute_from("/foo/foo.ts"))
                    .as_deref(),
                Some("/foo/foo")
            );
            let slash_lfs = LogicalFileSystem::new(vec![absolute_from("/test/")], &host);
            assert_eq!(
                slash_lfs
                    .logical_path_of_file(&absolute_from("/test/foo/foo.ts"))
                    .as_deref(),
                Some("/foo/foo")
            );

            // Casing preservation & case-sensitivity matching
            let case_lfs = LogicalFileSystem::new(vec![absolute_from("/Test")], &host);
            assert_eq!(
                case_lfs
                    .logical_path_of_file(&absolute_from("/Test/foo/Foo.ts"))
                    .as_deref(),
                Some("/foo/Foo")
            );
            if host.use_case_sensitive_file_names() {
                assert_eq!(
                    case_lfs.logical_path_of_file(&absolute_from("/test/car/CAR.ts")),
                    None
                );
            } else {
                assert_eq!(
                    case_lfs
                        .logical_path_of_file(&absolute_from("/test/car/CAR.ts"))
                        .as_deref(),
                    Some("/car/CAR")
                );
            }

            // relative_path_between
            assert_eq!(
                LogicalProjectPath::relative_path_between(
                    &LogicalProjectPath::new_unchecked("/foo"),
                    &LogicalProjectPath::new_unchecked("/bar"),
                )
                .as_str(),
                "./bar"
            );
            assert_eq!(
                LogicalProjectPath::relative_path_between(
                    &LogicalProjectPath::new_unchecked("/foo/index"),
                    &LogicalProjectPath::new_unchecked("/bar/index"),
                )
                .as_str(),
                "../bar/index"
            );
            assert_eq!(
                LogicalProjectPath::relative_path_between(
                    &LogicalProjectPath::new_unchecked("/fOO"),
                    &LogicalProjectPath::new_unchecked("/bAR"),
                )
                .as_str(),
                "./bAR"
            );
        });
    }

    #[test]
    fn ngtsc_compiler_host_and_tsrs_program_integration() {
        run_in_each_file_system(|_os| {
            let fs = get_file_system();
            let dir = absolute_from("/a/b/c");
            fs.ensure_dir(&dir).unwrap();
            let host = NgtscCompilerHost::with_defaults(Arc::clone(&fs));

            // Directory should NOT report as a file
            assert!(!host.file_exists(dir.as_str()));
            assert_eq!(host.read_file(dir.as_str()), None);
            assert!(host.get_source_file(dir.as_str(), ScriptTarget::ES2015).is_none());
            assert_eq!(host.use_case_sensitive_file_names(), fs.is_case_sensitive());
            assert_eq!(
                host.get_canonical_file_name("AbCd.ts"),
                if fs.is_case_sensitive() {
                    "AbCd.ts"
                } else {
                    "abcd.ts"
                }
            );
        });

        // Full end-to-end integration with tsrs_compiler::new_compiler_host & tsrs_compiler::new_program
        let mock_fs = Arc::new(
            MockFileSystemPosix::with_files(
                true,
                [
                    (
                        "/project/tsconfig.json",
                        r#"{
                        "compilerOptions": {
                            "target": "es2022",
                            "module": "es2022",
                            "strict": true,
                            "noLib": true
                        },
                        "files": ["src/dep.ts", "src/app.ts"]
                    }"#,
                    ),
                    ("/project/src/dep.ts", "export const GREETING: string = 'hello ngtsc';"),
                    (
                        "/project/src/app.ts",
                        "import { GREETING } from './dep';\nexport class AppComponent { msg = GREETING; }\n",
                    ),
                ],
            )
            .unwrap(),
        );
        mock_fs.chdir(&AbsoluteFsPath::new_unchecked("/project"));

        let fs_dyn: Arc<dyn FileSystem> = mock_fs;
        with_file_system(Arc::clone(&fs_dyn), || {
            let ng_host = NgtscCompilerHost::with_defaults(Arc::clone(&fs_dyn));
            let tsconfig_text = fs_dyn
                .read_file(&absolute_from("/project/tsconfig.json"))
                .unwrap();
            let parsed_config =
                ng_host.parse_tsconfig_json("/project/tsconfig.json", &tsconfig_text);
            assert!(
                parsed_config.errors.is_empty(),
                "Unexpected tsconfig errors: {:?}",
                parsed_config.errors
            );

            // Pass NgtscVfsAdapter directly into tsrs_compiler::new_compiler_host & new_program
            let tsrs_host = tsrs_compiler::new_compiler_host(
                "/project",
                into_tsrs_vfs(Arc::clone(&fs_dyn)),
                &tsrs_vfs::bundled::default_lib_path(),
                None,
                None,
                None,
            );
            let mut prog_opts = ProgramOptions::new(P::new(parsed_config), tsrs_host);
            prog_opts.single_threaded = tsrs_core::Tristate::True;
            let program = tsrs_compiler::new_program(&tsrs_core::Context::background(), prog_opts).expect("background Context cannot be canceled");

            let app_sf =
                get_source_file_or_error(program, &absolute_from("/project/src/app.ts")).unwrap();
            assert_eq!(
                absolute_from_source_file(&app_sf).as_str(),
                "/project/src/app.ts"
            );
            assert!(
                get_source_file_or_error(program, &absolute_from("/project/src/missing.ts"))
                    .is_err()
            );

            // Verify read_directory glob matching against MockFileSystem
            let matched = read_directory(
                Arc::clone(&fs_dyn),
                "/project",
                &[".ts"],
                &[],
                &["src/**/*"],
                None,
            );
            assert_eq!(matched.len(), 2);
            assert!(matched.contains(&"/project/src/app.ts".to_string()));
            assert!(matched.contains(&"/project/src/dep.ts".to_string()));
        });
    }

    #[test]
    fn os_file_system_roundtrip_and_mock_variants() {
        // Verify MockFileSystemWindows, MockFileSystemNative, mount/dump
        let win =
            MockFileSystemWindows::with_files(false, [("C:/app/main.ts", "export {};")]).unwrap();
        assert!(win.exists(&AbsoluteFsPath::new_unchecked("C:/app/main.ts")));
        assert!(win.exists(&AbsoluteFsPath::new_unchecked("c:/APP/MAIN.TS")));
        let mut extra = MockFolder::new();
        extra.insert(
            "util.ts".to_string(),
            "util.ts".to_string(),
            testing::MockEntity::File(b"export const x = 1;".to_vec()),
        );
        win.mount(&AbsoluteFsPath::new_unchecked("C:/lib"), &extra)
            .unwrap();
        assert_eq!(
            win.read_file(&AbsoluteFsPath::new_unchecked("C:/lib/util.ts"))
                .unwrap(),
            "export const x = 1;"
        );
        assert!(!win.dump().is_empty());

        let native = MockFileSystemNative::with_files([("/tmp/native.ts", "const a = 1;")]).unwrap();
        let resolved_native = native.resolve(&["/tmp/native.ts"]);
        assert_eq!(native.read_file(&resolved_native).unwrap(), "const a = 1;");

        // Verify OsFileSystem against a unique temporary directory
        let os_fs = OsFileSystem::new();
        let base_tmp = std::env::temp_dir();
        let unique_dir = os_fs.resolve(&[
            &base_tmp.to_string_lossy(),
            &format!("ngrs_ngtsc_fs_test_{}", std::process::id()),
        ]);
        let _ = os_fs.remove_deep(&unique_dir);
        os_fs.ensure_dir(&unique_dir).unwrap();

        let file_a = os_fs.resolve(&[unique_dir.as_str(), "hello.ts"]);
        os_fs.write_file_str(&file_a, "export const v = 42;").unwrap();
        assert!(os_fs.exists(&file_a));
        assert!(os_fs.stat(&file_a).unwrap().is_file());
        assert_eq!(os_fs.read_file(&file_a).unwrap(), "export const v = 42;");

        // Exclusive write fails
        assert!(os_fs.write_file(&file_a, b"dup", true).is_err());

        // Symlink + realpath + lstat
        let link_a = os_fs.resolve(&[unique_dir.as_str(), "link.ts"]);
        os_fs.symlink(&file_a, &link_a).unwrap();
        assert!(os_fs.lstat(&link_a).unwrap().is_symbolic_link());
        assert!(os_fs.stat(&link_a).unwrap().is_file());
        assert_eq!(
            os_fs.realpath(&link_a).unwrap(),
            os_fs.realpath(&file_a).unwrap()
        );

        let entries = os_fs.readdir(&unique_dir).unwrap();
        assert_eq!(entries.len(), 2);

        os_fs.remove_deep(&unique_dir).unwrap();
        assert!(!os_fs.exists(&unique_dir));

        let _ = init_mock_file_system(MockOsKind::Unix, None);
        reset_file_system();
    }
}

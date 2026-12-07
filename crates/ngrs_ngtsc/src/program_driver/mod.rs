//! Port of `@angular/compiler-cli/src/ngtsc/program_driver/` built on `tsrs_compiler` and `tsrs_vfs`.
//!
//! Provides the [`ProgramDriver`] abstraction and [`TsCreateProgramDriver`] implementation used by
//! Angular's template type-checking pipeline to apply in-memory `.ngtypecheck.ts` shim updates and
//! inline TCB modifications without touching the underlying file system.
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/program_driver/`

pub mod api;
pub mod ts_create_program_driver;

pub use api::{
    FileUpdate, InliningMode, NG_ORIGINAL_FILE, ProgramDriver, UpdateMode, clear_original_file,
    get_original_file, get_original_text, has_original_file, set_original_file,
    set_original_file_metadata, to_original_source_file, unredirect_source_file,
};
pub use ts_create_program_driver::TsCreateProgramDriver;

#[cfg(test)]
mod tests {
    use std::ptr;
    use std::sync::Arc;

    use indexmap::IndexMap;
    use pretty_assertions::assert_eq;
    use tsrs_compiler::{Context, Program, ProgramOptions, new_compiler_host, new_program};
    use tsrs_core::tspath::ComparePathsOptions;
    use tsrs_core::{
        CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
    };
    use tsrs_tsoptions::new_parsed_command_line;
    use tsrs_vfs::{FS, bundled, vfstest};

    use crate::file_system::AbsoluteFsPath;

    use super::*;

    fn test_compiler_options() -> CompilerOptions {
        CompilerOptions {
            target: ScriptTarget::ES2022,
            module: ModuleKind::ES_NEXT,
            module_resolution: ModuleResolutionKind::BUNDLER,
            strict: Tristate::True,
            no_lib: Tristate::True,
            single_threaded: Tristate::True,
            ..CompilerOptions::default()
        }
    }

    fn make_test_program(files: &[(&str, &str)], root_files: &[&str]) -> &'static Program {
        crate::file_system::set_file_system(Arc::new(
            crate::file_system::testing::MockFileSystemPosix::new(true),
        ));
        let vfs = vfstest::from_map(files.iter().map(|&(k, v)| (k, v)), true);
        let fs: Arc<dyn FS> = Arc::new(bundled::wrap_fs(vfs));
        let opts = P::new(test_compiler_options());
        let cmd = P::new(new_parsed_command_line(
            opts,
            root_files.iter().map(|&f| f.to_owned()).collect(),
            Vec::new(),
            ComparePathsOptions {
                use_case_sensitive_file_names: true,
                current_directory: "/".to_owned(),
            },
        ));
        let host = new_compiler_host("/", fs, &bundled::default_lib_path(), None, None, None);
        let mut prog_opts = ProgramOptions::new(cmd, host);
        prog_opts.single_threaded = Tristate::True;
        new_program(&tsrs_core::Context::background(), prog_opts).expect("background Context cannot be canceled")
    }

    #[test]
    fn skips_rebuild_when_updates_are_empty_and_no_prior_overlays_exist() {
        let program = make_test_program(
            &[("/app/main.ts", "export class NotACmp {}")],
            &["/app/main.ts"],
        );
        let mut driver =
            TsCreateProgramDriver::from_program(program, vec!["ngtypecheck".to_owned()]);

        assert!(driver.supports_inline_operations());
        assert_eq!(driver.inlining_mode(), InliningMode::InlineOps);
        assert!(ptr::eq(driver.get_program(), program));

        driver.update_files(IndexMap::new(), UpdateMode::Complete);
        assert!(ptr::eq(driver.get_program(), program));

        driver.update_files(IndexMap::new(), UpdateMode::Incremental);
        assert!(ptr::eq(driver.get_program(), program));
    }

    #[test]
    fn updates_ngtypecheck_shim_files_and_surfaces_semantic_diagnostics_in_memory() {
        let program = make_test_program(
            &[(
                "/app/cmp.ts",
                "export class AppCmp { count: number = 42; }\n",
            )],
            &["/app/cmp.ts"],
        );

        let mut driver =
            TsCreateProgramDriver::from_program(program, vec!["ngtypecheck".to_owned()]);
        let shim_path = AbsoluteFsPath::new_unchecked("/app/cmp.ngtypecheck.ts");

        // Add an out-of-line TCB shim with a type mismatch (`string` <- `number`).
        let mut updates = IndexMap::new();
        updates.insert(
            shim_path.clone(),
            FileUpdate::shim(
                "import { AppCmp } from './cmp';\nexport function _tcb(ctx: AppCmp) { const bad: string = ctx.count; }\n",
            ),
        );
        driver.update_files(updates, UpdateMode::Complete);

        let updated_prog = driver.get_program();
        assert!(!ptr::eq(updated_prog, program));
        assert!(updated_prog.single_threaded());

        // Original VFS was never mutated on disk.
        assert!(
            !program
                .host()
                .fs()
                .file_exists("/app/cmp.ngtypecheck.ts")
        );

        let shim_sf = updated_prog
            .get_source_file("/app/cmp.ngtypecheck.ts")
            .expect("shim source file should exist in updated program");
        assert!(!has_original_file(shim_sf));

        let diags = updated_prog.get_semantic_diagnostics(&Context::default(), Some(shim_sf));
        assert_eq!(diags.len(), 1);
        assert_eq!(diags[0].code(), 2322); // Type 'number' is not assignable to type 'string'.

        // Fix the TCB shim via an incremental update and confirm diagnostics clear.
        let mut fix_updates = IndexMap::new();
        fix_updates.insert(
            shim_path,
            FileUpdate::shim(
                "import { AppCmp } from './cmp';\nexport function _tcb(ctx: AppCmp) { const ok: number = ctx.count; }\n",
            ),
        );
        driver.update_files(fix_updates, UpdateMode::Incremental);

        let fixed_prog = driver.get_program();
        let fixed_shim_sf = fixed_prog
            .get_source_file("/app/cmp.ngtypecheck.ts")
            .expect("fixed shim source file");
        let fixed_diags =
            fixed_prog.get_semantic_diagnostics(&Context::default(), Some(fixed_shim_sf));
        assert!(fixed_diags.is_empty(), "expected 0 diagnostics, got {fixed_diags:?}");
    }

    #[test]
    fn complete_vs_incremental_update_modes_and_ng_original_file_tracking() {
        let program = make_test_program(
            &[
                ("/app/a.ts", "class PrivateCmp { label: number = 10; }\nexport {};\n"),
                ("/app/b.ts", "export class PublicCmp { title: string = 'ok'; }\n"),
            ],
            &["/app/a.ts", "/app/b.ts"],
        );
        let orig_a_sf = program.get_source_file("/app/a.ts").expect("orig a.ts");
        let orig_b_sf = program.get_source_file("/app/b.ts").expect("orig b.ts");

        let mut driver =
            TsCreateProgramDriver::from_program(program, vec!["ngtypecheck".to_owned()]);

        // 1. Inline TCB modification on `/app/a.ts` with `FileUpdate::inline`.
        let mut first = IndexMap::new();
        first.insert(
            AbsoluteFsPath::new_unchecked("/app/a.ts"),
            FileUpdate::inline(
                orig_a_sf,
                "class PrivateCmp { label: number = 10; }\nfunction _inlineTcb(c: PrivateCmp) { const s: string = c.label; }\nexport {};\n",
            ),
        );
        driver.update_files(first, UpdateMode::Complete);

        let prog1 = driver.get_program();
        let updated_a_sf = prog1.get_source_file("/app/a.ts").expect("updated a.ts");
        assert_eq!(get_original_file(updated_a_sf), Some(orig_a_sf));
        assert_eq!(to_original_source_file(updated_a_sf), orig_a_sf);
        assert_eq!(
            get_original_text(updated_a_sf).as_deref(),
            Some(orig_a_sf.text())
        );
        assert_eq!(to_original_source_file(orig_b_sf), orig_b_sf);

        let diags_a = prog1.get_semantic_diagnostics(&Context::default(), Some(updated_a_sf));
        assert_eq!(diags_a.len(), 1);
        assert_eq!(diags_a[0].code(), 2322);

        // 2. Incremental update adds `/app/b.ngtypecheck.ts` WITHOUT reverting `/app/a.ts`.
        let mut second = IndexMap::new();
        second.insert(
            AbsoluteFsPath::new_unchecked("/app/b.ngtypecheck.ts"),
            FileUpdate::shim(
                "import { PublicCmp } from './b';\nexport const _check: number = new PublicCmp().title;\n",
            ),
        );
        driver.update_files(second, UpdateMode::Incremental);
        assert_eq!(driver.overlay_count(), 2);

        let prog2 = driver.get_program();
        let a_in_prog2 = prog2.get_source_file("/app/a.ts").expect("a.ts in prog2");
        let b_shim_in_prog2 = prog2
            .get_source_file("/app/b.ngtypecheck.ts")
            .expect("b.ngtypecheck.ts in prog2");
        assert_eq!(get_original_file(a_in_prog2), Some(orig_a_sf));
        assert_eq!(
            prog2
                .get_semantic_diagnostics(&Context::default(), Some(a_in_prog2))
                .len(),
            1
        );
        assert_eq!(
            prog2
                .get_semantic_diagnostics(&Context::default(), Some(b_shim_in_prog2))
                .len(),
            1
        );

        // 3. Complete update with only `/app/b.ngtypecheck.ts` reverts `/app/a.ts` back to original!
        let mut third = IndexMap::new();
        third.insert(
            AbsoluteFsPath::new_unchecked("/app/b.ngtypecheck.ts"),
            FileUpdate::shim(
                "import { PublicCmp } from './b';\nexport const _check: string = new PublicCmp().title;\n",
            ),
        );
        driver.update_files(third, UpdateMode::Complete);
        assert_eq!(driver.overlay_count(), 1);

        let prog3 = driver.get_program();
        let reverted_a = prog3.get_source_file("/app/a.ts").expect("reverted a.ts");
        assert_eq!(reverted_a.text(), orig_a_sf.text());
        assert!(
            prog3
                .get_semantic_diagnostics(&Context::default(), Some(reverted_a))
                .is_empty()
        );

        // 4. Empty Complete update clears remaining overlays and restores `original_program`.
        driver.update_files(IndexMap::new(), UpdateMode::Complete);
        assert_eq!(driver.overlay_count(), 0);
        assert!(ptr::eq(driver.get_program(), program));
    }

    #[test]
    fn reuses_program_when_single_existing_file_updates_without_structural_changes() {
        let program = make_test_program(
            &[
                ("/main.ts", "export const NOT_A_COMPONENT = true;\n"),
                ("/main.ngtypecheck.ts", "export const VERSION = 1;\n"),
            ],
            &["/main.ts", "/main.ngtypecheck.ts"],
        );
        let mut driver =
            TsCreateProgramDriver::from_program(program, vec!["ngtypecheck".to_owned()]);

        let mut updates = IndexMap::new();
        updates.insert(
            AbsoluteFsPath::new_unchecked("/main.ngtypecheck.ts"),
            FileUpdate::shim("export const VERSION = 2;\n"),
        );
        driver.update_files(updates, UpdateMode::Complete);

        let updated = driver.get_program();
        assert!(updated.is_reuse_of(program));
        assert_eq!(
            updated
                .get_source_file("/main.ts")
                .expect("main.ts")
                ,
            program.get_source_file("/main.ts").expect("orig main.ts")
        );
        assert_eq!(
            updated
                .get_source_file("/main.ngtypecheck.ts")
                .expect("shim")
                .text(),
            "export const VERSION = 2;\n"
        );
    }

    #[test]
    fn inlining_mode_controls_supports_inline_operations() {
        let program = make_test_program(&[("/main.ts", "export {};")], &["/main.ts"]);
        let mut driver = TsCreateProgramDriver::from_program(program, Vec::new())
            .with_inlining_mode(InliningMode::Error);
        assert!(!driver.supports_inline_operations());

        driver.set_inlining_mode(InliningMode::CopySourceToTcb);
        assert!(driver.supports_inline_operations());
        assert_eq!(driver.get_source_file_version(program.get_source_files()[0]), None);
    }
}

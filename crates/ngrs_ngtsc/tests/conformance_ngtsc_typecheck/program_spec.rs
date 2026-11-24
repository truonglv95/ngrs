// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/test/program_spec.ts`.

use std::sync::Arc;

use indexmap::IndexMap;
use ngrs_ngtsc::file_system::{AbsoluteFsPath, NgtscCompilerHost, absolute_from, get_file_system};
use ngrs_ngtsc::program_driver::{FileUpdate, ProgramDriver, TsCreateProgramDriver, UpdateMode};
use ngrs_ngtsc::shims::{
    NgFileShimData, ShimReferenceTagger, sf_extension_data, untag_all_ts_files,
    with_sf_extension_data_mut,
};
use ngrs_ngtsc::typecheck::api::OptimizeFor;
use pretty_assertions::assert_eq;
use tsrs_compiler::{Context as TsCompilerContext, Program};
use tsrs_core::{
    CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
    tspath::ComparePathsOptions,
};
use tsrs_tsoptions::new_parsed_command_line;

use crate::test_support::{SetupOverrides, TypeCheckingTarget, init_fs, setup};

fn create_update(text: &str) -> FileUpdate {
    FileUpdate {
        new_text: text.to_owned(),
        original_file: None,
        original_text: None,
    }
}

fn make_single_file_program_with_typecheck_shim() -> (
    &'static Program,
    NgtscCompilerHost,
    CompilerOptions,
    AbsoluteFsPath,
    AbsoluteFsPath,
) {
    init_fs();
    let fs = get_file_system();
    let main_path = absolute_from("/main.ts");
    let typecheck_path = absolute_from("/main.ngtypecheck.ts");
    fs.write_file_str(&main_path, "export const NOT_A_COMPONENT = true;")
        .unwrap();
    fs.write_file_str(&typecheck_path, "export const VERSION = 1;")
        .unwrap();

    let opts = CompilerOptions {
        target: ScriptTarget::ES2022,
        module: ModuleKind::ES_NEXT,
        module_resolution: ModuleResolutionKind::BUNDLER,
        no_lib: Tristate::True,
        single_threaded: Tristate::True,
        ..CompilerOptions::default()
    };
    let host = NgtscCompilerHost::new(Arc::clone(&fs), opts.clone());
    let cmd = P::new(new_parsed_command_line(
        P::new(opts.clone()),
        vec![
            main_path.as_str().to_owned(),
            typecheck_path.as_str().to_owned(),
        ],
        Vec::new(),
        ComparePathsOptions {
            use_case_sensitive_file_names: host.use_case_sensitive_file_names(),
            current_directory: host.get_current_directory(),
        },
    ));
    let program = host.create_single_threaded_program(cmd);

    let sf = program.get_source_file(main_path.as_str()).unwrap();
    let typecheck_sf = program.get_source_file(typecheck_path.as_str()).unwrap();

    let mut tagger = ShimReferenceTagger::new(["ngtypecheck"]);
    tagger.tag(sf);
    tagger.finalize();

    with_sf_extension_data_mut(typecheck_sf, |ext| {
        ext.file_shim = Some(NgFileShimData::new(main_path.clone(), "ngtypecheck"));
    });

    (program, host, opts, main_path, typecheck_path)
}

fn make_program_where_shim_is_included_via_reference() -> (
    &'static Program,
    NgtscCompilerHost,
    CompilerOptions,
    AbsoluteFsPath,
    AbsoluteFsPath,
) {
    init_fs();
    let fs = get_file_system();
    let main_path = absolute_from("/main.ts");
    let typecheck_path = absolute_from("/main.ngtypecheck.ts");
    fs.write_file_str(&main_path, "export const NOT_A_COMPONENT = true;")
        .unwrap();
    fs.write_file_str(&typecheck_path, "export const VERSION = 1;")
        .unwrap();

    let opts = CompilerOptions {
        target: ScriptTarget::ES2022,
        module: ModuleKind::ES_NEXT,
        module_resolution: ModuleResolutionKind::BUNDLER,
        composite: Tristate::True,
        declaration: Tristate::True,
        no_lib: Tristate::True,
        single_threaded: Tristate::True,
        ..CompilerOptions::default()
    };
    let host = NgtscCompilerHost::new(Arc::clone(&fs), opts.clone());

    let cmd = P::new(new_parsed_command_line(
        P::new(opts.clone()),
        vec![
            main_path.as_str().to_owned(),
            typecheck_path.as_str().to_owned(),
        ],
        Vec::new(),
        ComparePathsOptions {
            use_case_sensitive_file_names: host.use_case_sensitive_file_names(),
            current_directory: host.get_current_directory(),
        },
    ));
    let program = host.create_single_threaded_program(cmd);

    let main_sf = program.get_source_file(main_path.as_str()).unwrap();
    let mut shim_tagger = ShimReferenceTagger::new(["ngtypecheck"]);
    shim_tagger.tag(main_sf);
    shim_tagger.finalize();

    let typecheck_sf = program.get_source_file(typecheck_path.as_str()).unwrap();
    with_sf_extension_data_mut(typecheck_sf, |ext| {
        ext.file_shim = Some(NgFileShimData::new(main_path.clone(), "ngtypecheck"));
    });

    (program, host, opts, main_path, typecheck_path)
}

#[test]
fn should_not_be_created_if_no_components_need_to_be_checked() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let mut res = setup(
        vec![TypeCheckingTarget::new(file_name.clone()).with_source("export class NotACmp {}")],
        SetupOverrides::default(),
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    res.template_type_checker
        .get_diagnostics_for_file(sf, OptimizeFor::WholeProgram);

    assert!(
        std::ptr::eq(res.program_strategy.lock().unwrap().get_program(), res.program),
        "Template type-checking created a new Program even though it had no changes."
    );
}

#[test]
fn should_have_complete_reuse_if_no_structural_changes_are_made_to_shims() {
    let (program, host, options, main_path, typecheck_path) =
        make_single_file_program_with_typecheck_shim();
    let orig_main_sf = program.get_source_file(main_path.as_str()).unwrap();
    let mut program_strategy = TsCreateProgramDriver::new(
        program,
        host.tsrs_host(),
        options,
        vec!["ngtypecheck".to_owned()],
    );

    let mut updates = IndexMap::new();
    updates.insert(typecheck_path.clone(), create_update("export const VERSION = 2;"));
    program_strategy.update_files(updates, UpdateMode::Complete);

    let updated_prog = program_strategy.get_program();
    let updated_main_sf = updated_prog.get_source_file(main_path.as_str()).unwrap();
    let updated_shim_sf = updated_prog
        .get_source_file(typecheck_path.as_str())
        .unwrap();
    assert_eq!(orig_main_sf, updated_main_sf);
    assert_eq!(updated_shim_sf.text(), "export const VERSION = 2;");
}

#[test]
fn should_have_complete_reuse_if_no_structural_changes_are_made_to_input_files() {
    let (program, host, options, main_path, typecheck_path) =
        make_single_file_program_with_typecheck_shim();
    let orig_shim_sf = program.get_source_file(typecheck_path.as_str()).unwrap();
    let mut program_strategy = TsCreateProgramDriver::new(
        program,
        host.tsrs_host(),
        options,
        vec!["ngtypecheck".to_owned()],
    );

    let mut updates = IndexMap::new();
    updates.insert(
        main_path.clone(),
        create_update("export const STILL_NOT_A_COMPONENT = true;"),
    );
    program_strategy.update_files(updates, UpdateMode::Complete);

    let updated_prog = program_strategy.get_program();
    let updated_shim_sf = updated_prog
        .get_source_file(typecheck_path.as_str())
        .unwrap();
    let updated_main_sf = updated_prog.get_source_file(main_path.as_str()).unwrap();
    assert_eq!(orig_shim_sf, updated_shim_sf);
    assert_eq!(
        updated_main_sf.text(),
        "export const STILL_NOT_A_COMPONENT = true;"
    );
}

#[test]
fn should_retain_shim_tags_on_shared_source_files_after_update_files() {
    let (program, host, options, main_path, typecheck_path) =
        make_program_where_shim_is_included_via_reference();
    let mut program_strategy = TsCreateProgramDriver::new(
        program,
        host.tsrs_host(),
        options,
        vec!["ngtypecheck".to_owned()],
    );

    let mut updates = IndexMap::new();
    updates.insert(typecheck_path.clone(), create_update("export const VERSION = 2;"));
    program_strategy.update_files(updates, UpdateMode::Complete);

    let orig_main_sf = program.get_source_file(main_path.as_str()).unwrap();
    let ext = sf_extension_data(orig_main_sf);
    assert!(ext.tagged_reference_files.is_some());
    assert_eq!(
        orig_main_sf.referenced_files().len(),
        ext.tagged_reference_files.as_ref().unwrap().len()
    );

    let updated_prog = program_strategy.get_program();
    let updated_main_sf = updated_prog.get_source_file(main_path.as_str()).unwrap();
    let ctx = TsCompilerContext::default();
    let _ = updated_prog.get_semantic_diagnostics(&ctx, Some(updated_main_sf));
    assert!(updated_prog.get_source_file(typecheck_path.as_str()).is_some());
}

#[test]
fn should_retain_shim_tags_on_shared_source_files_after_incremental_update_files() {
    let (program, host, options, main_path, typecheck_path) =
        make_program_where_shim_is_included_via_reference();
    let mut program_strategy = TsCreateProgramDriver::new(
        program,
        host.tsrs_host(),
        options,
        vec!["ngtypecheck".to_owned()],
    );

    let mut updates1 = IndexMap::new();
    updates1.insert(typecheck_path.clone(), create_update("export const VERSION = 2;"));
    program_strategy.update_files(updates1, UpdateMode::Complete);

    let mut updates2 = IndexMap::new();
    updates2.insert(typecheck_path.clone(), create_update("export const VERSION = 3;"));
    program_strategy.update_files(updates2, UpdateMode::Incremental);

    let orig_main_sf = program.get_source_file(main_path.as_str()).unwrap();
    let ext = sf_extension_data(orig_main_sf);
    assert!(ext.tagged_reference_files.is_some());
    assert_eq!(
        orig_main_sf.referenced_files().len(),
        ext.tagged_reference_files.as_ref().unwrap().len()
    );

    let updated_prog = program_strategy.get_program();
    let updated_main_sf = updated_prog.get_source_file(main_path.as_str()).unwrap();
    let ctx = TsCompilerContext::default();
    let _ = updated_prog.get_semantic_diagnostics(&ctx, Some(updated_main_sf));
    assert_eq!(
        updated_prog
            .get_source_file(typecheck_path.as_str())
            .unwrap()
            .text(),
        "export const VERSION = 3;"
    );
}

#[test]
fn should_allow_untagging_the_input_program_for_emit_after_update_files() {
    let (program, host, options, main_path, typecheck_path) =
        make_program_where_shim_is_included_via_reference();
    let mut program_strategy = TsCreateProgramDriver::new(
        program,
        host.tsrs_host(),
        options,
        vec!["ngtypecheck".to_owned()],
    );

    let mut updates = IndexMap::new();
    updates.insert(typecheck_path, create_update("export const VERSION = 2;"));
    program_strategy.update_files(updates, UpdateMode::Complete);

    let main_sf = program.get_source_file(main_path.as_str()).unwrap();
    let ext_before = sf_extension_data(main_sf);
    assert!(ext_before.tagged_reference_files.is_some());
    assert_eq!(
        main_sf.referenced_files().len(),
        ext_before.tagged_reference_files.as_ref().unwrap().len()
    );

    untag_all_ts_files(program);

    let ext_after = sf_extension_data(main_sf);
    assert!(ext_after.original_referenced_files.is_some());
    assert_eq!(
        main_sf.referenced_files(),
        ext_after.original_referenced_files.as_ref().unwrap().as_slice()
    );
    for r in main_sf.referenced_files() {
        assert!(!r.file_name.contains("ngtypecheck"));
    }
}

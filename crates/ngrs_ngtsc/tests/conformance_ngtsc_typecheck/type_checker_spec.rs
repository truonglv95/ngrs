// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/test/type_checker_spec.ts`.

use ngrs_ngtsc::diagnostics::{ErrorCode, ng_error_code};
use ngrs_ngtsc::file_system::absolute_from;
use ngrs_ngtsc::program_driver::{InliningMode, ProgramDriver};
use ngrs_ngtsc::typecheck::api::OptimizeFor;
use pretty_assertions::assert_eq;
use tsrs_ast::get_source_file_of_node;

use crate::test_support::{
    SetupOverrides, TestDeclaration, TestDirective, TypeCheckingTarget, all_enabled_config,
    get_class, init_fs, setup,
};

fn node_text(node: tsrs_core::P<tsrs_ast::Node>) -> String {
    let sf = get_source_file_of_node(node).expect("SourceFile");
    let start = ngrs_ngtsc::util::node_start(node, Some(sf)).unwrap() as usize;
    let end = node.end().source_offset().unwrap() as usize;
    sf.text()[start..end].to_owned()
}

#[test]
fn should_batch_diagnostic_operations_when_requested_in_whole_program_mode() {
    init_fs();
    let file1 = absolute_from("/file1.ts");
    let file2 = absolute_from("/file2.ts");
    let mut res = setup(
        vec![
            TypeCheckingTarget::new(file1.clone()).with_template("Cmp1", "<div></div>"),
            TypeCheckingTarget::new(file2.clone()).with_template("Cmp2", "<span></span>"),
        ],
        SetupOverrides::default(),
    );

    let sf1 = res.program.get_source_file(file1.as_str()).unwrap();
    let sf2 = res.program.get_source_file(file2.as_str()).unwrap();

    res.template_type_checker
        .get_diagnostics_for_file(sf1, OptimizeFor::WholeProgram);
    let ttc_program1 = res.program_strategy.lock().unwrap().get_program();

    res.template_type_checker
        .get_diagnostics_for_file(sf2, OptimizeFor::WholeProgram);
    let ttc_program2 = res.program_strategy.lock().unwrap().get_program();

    assert!(std::ptr::eq(ttc_program1, ttc_program2));
}

#[test]
fn should_not_batch_diagnostic_operations_when_requested_in_single_file_mode() {
    init_fs();
    let file1 = absolute_from("/file1.ts");
    let file2 = absolute_from("/file2.ts");
    let mut res = setup(
        vec![
            TypeCheckingTarget::new(file1.clone()).with_template("Cmp1", "<div></div>"),
            TypeCheckingTarget::new(file2.clone()).with_template("Cmp2", "<span></span>"),
        ],
        SetupOverrides::default(),
    );

    let sf1 = res.program.get_source_file(file1.as_str()).unwrap();
    let sf2 = res.program.get_source_file(file2.as_str()).unwrap();

    res.template_type_checker
        .get_diagnostics_for_file(sf1, OptimizeFor::SingleFile);
    let ttc_program1 = res.program_strategy.lock().unwrap().get_program();

    let ttc_sf2_before = ttc_program1
        .get_source_file("/file2.ngtypecheck.ts")
        .unwrap();
    assert!(!ttc_sf2_before.text().contains("Cmp2"));

    res.template_type_checker
        .get_diagnostics_for_file(sf2, OptimizeFor::SingleFile);
    let ttc_program2 = res.program_strategy.lock().unwrap().get_program();

    let ttc_sf2_after = ttc_program2
        .get_source_file("/file2.ngtypecheck.ts")
        .unwrap();
    assert!(ttc_sf2_after.text().contains("Cmp2"));
    assert!(!std::ptr::eq(ttc_program1, ttc_program2));
}

#[test]
fn should_allow_access_to_the_type_check_block_of_a_component() {
    init_fs();
    let file1 = absolute_from("/file1.ts");
    let file2 = absolute_from("/file2.ts");
    let mut res = setup(
        vec![
            TypeCheckingTarget::new(file1.clone()).with_template("Cmp1", "<div>{{value}}</div>"),
            TypeCheckingTarget::new(file2).with_template("Cmp2", "<span></span>"),
        ],
        SetupOverrides::default(),
    );

    let cmp1 = get_class(res.program.get_source_file(file1.as_str()).unwrap(), "Cmp1");
    let block = res
        .template_type_checker
        .get_type_check_block(&cmp1)
        .expect("expected TCB");
    let text = node_text(block);
    assert!(text.contains(": i0.Cmp1"), "text: {text}");
    assert!(text.contains("value"), "text: {text}");
}

#[test]
fn should_clear_old_inlines_when_necessary() {
    init_fs();
    let file1 = absolute_from("/file1.ts");
    let file2 = absolute_from("/file2.ts");
    let dir_file = absolute_from("/dir.ts");
    let dir_decl = TestDeclaration::Directive(
        TestDirective::new("TestDir", Some("[dir]"))
            .in_file(dir_file.clone())
            .generic(true),
    );
    let mut res = setup(
        vec![
            TypeCheckingTarget::new(file1.clone())
                .with_template("CmpA", "<div dir></div>")
                .with_declarations(vec![dir_decl.clone()]),
            TypeCheckingTarget::new(file2.clone())
                .with_template("CmpB", "<div dir></div>")
                .with_declarations(vec![dir_decl]),
            TypeCheckingTarget::new(dir_file).with_source(
                r"
                interface NotExported {}
                export abstract class TestDir<T extends NotExported> {}
                ",
            ),
        ],
        SetupOverrides::default(),
    );

    let cmp_a = get_class(res.program.get_source_file(file1.as_str()).unwrap(), "CmpA");
    let cmp_b = get_class(res.program.get_source_file(file2.as_str()).unwrap(), "CmpB");

    assert!(res.template_type_checker.get_type_check_block(&cmp_a).is_some());
    assert!(res.template_type_checker.get_type_check_block(&cmp_b).is_some());

    let prev_program = res.program_strategy.lock().unwrap().get_program();
    assert!(res.template_type_checker.get_type_check_block(&cmp_a).is_some());
    assert!(!std::ptr::eq(
        res.program_strategy.lock().unwrap().get_program(),
        prev_program
    ));
}

// `when inlining is unsupported`

#[test]
fn should_not_produce_errors_for_components_that_do_not_require_inlining() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let dir_file = absolute_from("/dir.ts");
    let mut res = setup(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_source("export class Cmp {}")
                .with_template("Cmp", "<div dir></div>")
                .with_declarations(vec![TestDeclaration::Directive(
                    TestDirective::new("TestDir", Some("[dir]")).in_file(dir_file.clone()),
                )]),
            TypeCheckingTarget::new(dir_file).with_source("export class TestDir {}"),
        ],
        SetupOverrides {
            inlining: Some(false),
            ..SetupOverrides::default()
        },
    );

    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let diags = res
        .template_type_checker
        .get_diagnostics_for_file(sf, OptimizeFor::WholeProgram);
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_produce_errors_for_components_that_require_tcb_inlining() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let mut res = setup(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_source(
                    r"
                abstract class Cmp {
                  value: string = 'hello';
                }
              ",
                )
                .with_template("Cmp", "<div></div>"),
        ],
        SetupOverrides {
            inlining: Some(false),
            ..SetupOverrides::default()
        },
    );

    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let diags = res
        .template_type_checker
        .get_diagnostics_for_file(sf, OptimizeFor::WholeProgram);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::InlineTcbRequired));
}

#[test]
fn should_generate_tcb_in_shim_file_when_inlining_is_unsupported_but_required() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let mut res = setup(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_source("abstract class Cmp {} // not exported, so requires inline")
                .with_template("Cmp", "<div></div>"),
        ],
        SetupOverrides {
            inlining_mode: Some(InliningMode::CopySourceToTcb),
            ..SetupOverrides::default()
        },
    );

    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let diags = res
        .template_type_checker
        .get_diagnostics_for_file(sf, OptimizeFor::WholeProgram);
    assert_eq!(diags.len(), 0);

    let cmp = get_class(sf, "Cmp");
    let block = res
        .template_type_checker
        .get_type_check_block(&cmp)
        .expect("expected TCB");
    assert!(node_text(block).contains("Cmp"));
}

#[test]
fn should_filter_out_diagnostics_from_copied_source_in_copy_source_to_tcb_mode() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let mut res = setup(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_source(
                    r"
                abstract class Cmp {
                  value: string = 1; // Semantic error
                }
              ",
                )
                .with_template("Cmp", "<div></div>"),
        ],
        SetupOverrides {
            inlining_mode: Some(InliningMode::CopySourceToTcb),
            ..SetupOverrides::default()
        },
    );

    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let diags = res
        .template_type_checker
        .get_diagnostics_for_file(sf, OptimizeFor::WholeProgram);
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_filter_out_template_errors_in_copy_source_to_tcb_mode() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let mut res = setup(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_source(
                    r"
                abstract class Cmp {
                  value: string = 'hello';
                }
              ",
                )
                .with_template("Cmp", "<div>{{nonExisting}}</div>"),
        ],
        SetupOverrides {
            inlining_mode: Some(InliningMode::CopySourceToTcb),
            ..SetupOverrides::default()
        },
    );

    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let diags = res
        .template_type_checker
        .get_diagnostics_for_file(sf, OptimizeFor::WholeProgram);
    assert_eq!(diags.len(), 1);
    assert!(
        diags[0]
            .diagnostic
            .flatten_message()
            .contains("Property 'nonExisting' does not exist on type 'Cmp'")
    );
}

// `getTemplateOfComponent()`

#[test]
fn should_provide_access_to_a_components_real_template() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let mut res = setup(
        vec![TypeCheckingTarget::new(file_name.clone()).with_template("Cmp", "<div>Template</div>")],
        SetupOverrides::default(),
    );
    let cmp = get_class(res.program.get_source_file(file_name.as_str()).unwrap(), "Cmp");
    let nodes = res
        .template_type_checker
        .get_template(&cmp, OptimizeFor::WholeProgram)
        .expect("template nodes");
    assert_eq!(nodes[0].source_span().start.file.content, "<div>Template</div>");
}

// `non-exported directives in the same file as an exported component`

const HELPER_SOURCE: &str = r"
        class HelperDir {
          appHelper!: string;
        }

        export class Cmp {
          open = true;
          items = [{id: 1, src: '/photo.jpg'}];
        }
      ";

const HELPER_TEMPLATE: &str = r#"
        @if (open) {
          @for (item of items; track item.id) {
            <img [appHelper]="item.src" />
          }
        }
      "#;

fn helper_declarations() -> Vec<TestDeclaration> {
    vec![TestDeclaration::Directive(
        TestDirective::new("HelperDir", Some("img[appHelper]")).with_input("appHelper", "appHelper"),
    )]
}

#[test]
fn non_exported_directives_should_type_check_the_template_in_copy_source_to_tcb_mode() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let mut cfg = all_enabled_config();
    cfg.enable_template_type_checker = true;

    let mut res = setup(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_source(HELPER_SOURCE)
                .with_template("Cmp", HELPER_TEMPLATE)
                .with_declarations(helper_declarations()),
        ],
        SetupOverrides {
            inlining_mode: Some(InliningMode::CopySourceToTcb),
            config: Some(cfg),
            ..SetupOverrides::default()
        },
    );

    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let diags = res
        .template_type_checker
        .get_diagnostics_for_file(sf, OptimizeFor::WholeProgram);
    assert_eq!(diags.len(), 0);

    let block = res
        .template_type_checker
        .get_type_check_block(&get_class(sf, "Cmp"))
        .expect("TCB");
    assert!(node_text(block).contains("HelperDir"));

    let shim_sf = res
        .program_strategy
        .lock()
        .unwrap()
        .get_program()
        .get_source_file("/main.ngtypecheck.ts")
        .unwrap();
    assert!(shim_sf.text().contains("class HelperDir"));
    assert!(!shim_sf.text().contains("from './main'"));
}

#[test]
fn non_exported_directives_should_report_template_errors_in_copy_source_to_tcb_mode() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let mut cfg = all_enabled_config();
    cfg.enable_template_type_checker = true;

    let mut res = setup(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_source(HELPER_SOURCE)
                .with_template("Cmp", r#"<img [appHelper]="1" />"#)
                .with_declarations(helper_declarations()),
        ],
        SetupOverrides {
            inlining_mode: Some(InliningMode::CopySourceToTcb),
            config: Some(cfg),
            ..SetupOverrides::default()
        },
    );

    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let diags = res
        .template_type_checker
        .get_diagnostics_for_file(sf, OptimizeFor::WholeProgram);
    assert_eq!(diags.len(), 1);
    assert!(
        diags[0]
            .diagnostic
            .flatten_message()
            .contains("Type 'number' is not assignable to type 'string'")
    );
}

#[test]
fn non_exported_directives_should_inline_the_type_check_block_when_inlining_is_supported() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let mut cfg = all_enabled_config();
    cfg.enable_template_type_checker = true;

    let mut res = setup(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_source(HELPER_SOURCE)
                .with_template("Cmp", HELPER_TEMPLATE)
                .with_declarations(helper_declarations()),
        ],
        SetupOverrides {
            inlining_mode: Some(InliningMode::InlineOps),
            config: Some(cfg),
            ..SetupOverrides::default()
        },
    );

    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let diags = res
        .template_type_checker
        .get_diagnostics_for_file(sf, OptimizeFor::WholeProgram);
    assert_eq!(diags.len(), 0);

    let updated_sf = res
        .program_strategy
        .lock()
        .unwrap()
        .get_program()
        .get_source_file(file_name.as_str())
        .unwrap();
    assert!(updated_sf.text().contains("function _tcb"));
}

#[test]
fn non_exported_directives_should_inline_the_type_check_block_when_the_component_is_at_the_end_of_the_file()
 {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let mut cfg = all_enabled_config();
    cfg.enable_template_type_checker = true;

    let mut res = setup(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_source(HELPER_SOURCE.trim())
                .with_template("Cmp", HELPER_TEMPLATE)
                .with_declarations(helper_declarations()),
        ],
        SetupOverrides {
            inlining_mode: Some(InliningMode::InlineOps),
            config: Some(cfg),
            ..SetupOverrides::default()
        },
    );

    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let diags = res
        .template_type_checker
        .get_diagnostics_for_file(sf, OptimizeFor::WholeProgram);
    assert_eq!(diags.len(), 0);

    let updated_sf = res
        .program_strategy
        .lock()
        .unwrap()
        .get_program()
        .get_source_file(file_name.as_str())
        .unwrap();
    assert!(updated_sf.text().contains("function _tcb"));
}

#[test]
fn non_exported_directives_should_produce_a_diagnostic_when_inlining_is_unsupported() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let mut cfg = all_enabled_config();
    cfg.enable_template_type_checker = true;

    let mut res = setup(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_source(HELPER_SOURCE)
                .with_template("Cmp", HELPER_TEMPLATE)
                .with_declarations(helper_declarations()),
        ],
        SetupOverrides {
            inlining: Some(false),
            config: Some(cfg),
            ..SetupOverrides::default()
        },
    );

    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let diags = res
        .template_type_checker
        .get_diagnostics_for_file(sf, OptimizeFor::WholeProgram);
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::InlineTcbRequired));
}

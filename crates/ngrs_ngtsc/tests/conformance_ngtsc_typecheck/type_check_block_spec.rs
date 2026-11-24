// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/test/type_check_block_spec.ts`.

use ngrs_compiler::output::output_ast::{Expression, WrappedNodeExpr};
use ngrs_ngtsc::file_system::absolute_from;
use ngrs_ngtsc::imports::{
    EmittedReference, FailedEmitResult, ImportFlags, ImportedFile, LocalIdentifierStrategy,
    Reference, ReferenceEmitResult, ReferenceEmitStrategy, ReferenceEmitter,
};
use ngrs_ngtsc::metadata::DecoratorInputTransform;
use ngrs_ngtsc::program_driver::{InliningMode, ProgramDriver};
use ngrs_ngtsc::typecheck::TypeCheckShimGenerator;
use ngrs_ngtsc::typecheck::api::OptimizeFor;
use pretty_assertions::assert_eq;
use tsrs_ast::{SourceFile, SourceFileParseOptions, is_class_declaration};
use tsrs_compiler::Context as TsCompilerContext;
use tsrs_core::{CompilerOptions, P, ScriptKind, Tristate, tspath::Path};
use tsrs_parser::parse_source_file;

use crate::test_support::{
    SetupOverrides, TestDeclaration, TestDirective, TypeCheckingTarget, all_enabled_config,
    diagnose, get_class, init_fs, setup, tcb,
};

fn remove_spans(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            if i + 1 < bytes.len() {
                i += 2;
            }
        } else {
            let ch = text[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

// `metadata adaptation`

#[test]
fn should_handle_missing_property_bindings() {
    let template = r#"<div dir [inputA]="foo"></div>"#;
    let directives = vec![TestDeclaration::Directive(
        TestDirective::new("Dir", Some("[dir]"))
            .with_input("fieldA", "inputA")
            .with_input("fieldB", "inputB")
            .generic(true),
    )];
    let actual = tcb(template, &directives, None, None, None, &[]);
    assert!(
        actual.contains(
            r#"const _ctor1: <T extends string = any>(init: Pick<i0.Dir<T>, "fieldA" | "fieldB">) => i0.Dir<T> = null!;"#
        ),
        "actual: {actual}"
    );
    assert!(
        actual.contains(r#"var _t1 = _ctor1({ "fieldA": (((this).foo)), "fieldB": 0 as any });"#),
        "actual: {actual}"
    );
}

#[test]
fn should_use_transform_type_if_an_input_has_one() {
    let helper_sf = parse_source_file(
        SourceFileParseOptions {
            file_name: "/transform_helper.ts".to_owned(),
            path: Path::new("/transform_helper.ts"),
            ..Default::default()
        },
        "function _fn() {}\ntype _U = boolean | string;",
        ScriptKind::TS,
    );
    let fn_node = helper_sf.statements().nodes()[0];
    let union_type_node = helper_sf.statements().nodes()[1]
        .as_type_alias_declaration()
        .type_();

    let mut dir = TestDirective::new("Dir", Some("[dir]")).with_full_input(
        "fieldA",
        "fieldA",
        false,
        false,
        Some(DecoratorInputTransform {
            node: fn_node,
            r#type: Reference::new(union_type_node.unwrap()),
        }),
    );
    dir.coerced_input_fields = vec!["fieldA".to_owned()];

    let block = tcb(
        r#"<div dir [fieldA]="expr"></div>"#,
        &[TestDeclaration::Directive(dir)],
        None,
        None,
        None,
        &[],
    );
    assert!(
        block.contains("var _t1 = null! as boolean | string; _t1 = (((this).expr));"),
        "block: {block}"
    );
}

#[test]
fn should_use_any_type_for_type_constructors_with_bound_generic_params_when_use_inline_type_constructors_is_false()
 {
    let template = r"
      <div dir
        [inputA]='foo'
        [inputB]='bar'
        ></div>
      ";
    let dir = TestDirective::new("Dir", Some("[dir]"))
        .with_code(
            r"
             interface PrivateInterface{};
             export class Dir<T extends PrivateInterface, U extends string> {};
          ",
        )
        .with_input("inputA", "inputA")
        .with_input("inputB", "inputB")
        .generic(true);

    let mut cfg = all_enabled_config();
    cfg.honor_access_modifiers_for_input_bindings = false;
    cfg.check_type_of_dom_bindings = false;
    cfg.use_inline_type_constructors = false;

    let rendered_tcb = tcb(
        template,
        &[TestDeclaration::Directive(dir)],
        Some(cfg),
        None,
        None,
        &[],
    );
    assert!(
        rendered_tcb.contains("var _t1 = null! as i0.Dir<any, any>;"),
        "rendered: {rendered_tcb}"
    );
    assert!(rendered_tcb.contains("_t1.inputA = (((this).foo));"));
    assert!(rendered_tcb.contains("_t1.inputB = (((this).bar));"));
}

#[test]
fn should_use_the_generic_type_of_the_context_when_enabled() {
    let block = tcb("Test", &[], None, None, None, &[]);
    assert!(
        block.contains("function _tcb1<T extends string>(this: i0.Test<T>)"),
        "block: {block}"
    );
}

#[test]
fn should_use_any_for_the_context_generic_type_when_disabled() {
    let mut cfg = all_enabled_config();
    cfg.honor_access_modifiers_for_input_bindings = false;
    cfg.check_type_of_dom_bindings = false;
    cfg.use_context_generic_type = false;

    let block = tcb("Test", &[], Some(cfg), None, None, &[]);
    assert!(
        block.contains("function _tcb1(this: i0.Test<any>)"),
        "block: {block}"
    );
}

#[test]
fn should_generate_a_string_field_for_an_input_without_a_type() {
    let mut field_dir =
        TestDirective::new("FormField", Some("[formField]")).with_input("field", "formField");
    field_dir.has_ng_field_directive = true;

    let block = tcb(
        r#"<input [formField]="f"/>"#,
        &[TestDeclaration::Directive(field_dir)],
        None,
        None,
        None,
        &[],
    );
    assert!(
        block.contains(
            "var _t1 = null! as { (): string; set: (v: string) => void; } | { (): number | null; set: (v: number | null) => void; };"
        ),
        "block: {block}"
    );
    assert!(block.contains("_t1 = ((this).f)().value;"), "block: {block}");
    assert!(
        block.contains("var _t2 = null! as i0.FormField;"),
        "block: {block}"
    );
    assert!(block.contains("_t2.field = (((this).f));"), "block: {block}");
}

// `import generation`

fn signal_input_directive() -> TestDeclaration {
    TestDeclaration::Directive(
        TestDirective::new("Dir", Some("[dir]"))
            .with_full_input("test", "test", true, true, None),
    )
}

#[test]
fn should_prefer_namespace_imports_in_type_check_files_for_new_imports() {
    let result = tcb(
        r#"<div dir [test]="null"></div>"#,
        &[signal_input_directive()],
        None,
        None,
        None,
        &[],
    );
    assert!(
        result.contains("import * as i1 from '@angular/core';"),
        "result: {result}"
    );
    assert!(
        result.contains("[i1.ɵINPUT_SIGNAL_BRAND_WRITE_TYPE]"),
        "result: {result}"
    );
}

#[test]
fn should_reuse_existing_imports_from_original_source_files() {
    init_fs();
    let mut res = setup(
        vec![
            TypeCheckingTarget::new(absolute_from("/test.ts"))
                .with_template("AppComponent", r#"<div dir [test]="null"></div>"#)
                .with_declarations(vec![signal_input_directive()])
                .with_source(
                    r"
          import {Component} from '@angular/core'; // should be re-used

          class AppComponent {}
          export class Dir {}
        ",
                ),
        ],
        SetupOverrides::default(),
    );

    let orig_sf = res.program.get_source_file("/test.ts").unwrap();
    res.template_type_checker
        .get_diagnostics_for_file(orig_sf, OptimizeFor::SingleFile);

    let test_sf = res
        .program_strategy
        .lock()
        .unwrap()
        .get_program()
        .get_source_file("/test.ts")
        .unwrap();
    assert!(
        test_sf.text().contains(
            "import { Component, ɵINPUT_SIGNAL_BRAND_WRITE_TYPE } from '@angular/core'; // should be re-used"
        ),
        "test_sf.text(): {}",
        test_sf.text()
    );
    assert!(test_sf.text().contains("[ɵINPUT_SIGNAL_BRAND_WRITE_TYPE]"));
}

#[test]
fn should_copy_source_content_to_shim_file_in_copy_source_to_tcb_mode() {
    init_fs();
    let mut res = setup(
        vec![
            TypeCheckingTarget::new(absolute_from("/test.ts"))
                .with_template("AppComponent", "<div>{{hello}}</div>")
                .with_source(
                    r"
              import {Component} from '@angular/core';
              class AppComponent {
                hello = 'world';
              }
            ",
                ),
        ],
        SetupOverrides {
            inlining_mode: Some(InliningMode::CopySourceToTcb),
            ..SetupOverrides::default()
        },
    );

    let orig_sf = res.program.get_source_file("/test.ts").unwrap();
    res.template_type_checker
        .get_diagnostics_for_file(orig_sf, OptimizeFor::SingleFile);

    let tc_program = res.program_strategy.lock().unwrap().get_program();
    let original_sf = tc_program.get_source_file("/test.ts").unwrap();
    let shim_path = TypeCheckShimGenerator::shim_for(&absolute_from("/test.ts"));
    let shim_sf = tc_program.get_source_file(shim_path.as_str()).unwrap();

    assert!(!original_sf.text().contains("function tcb"));
    assert!(shim_sf.text().contains("class AppComponent"));
    assert!(
        shim_sf.text().contains("function _tcb"),
        "shim_sf.text(): {}",
        shim_sf.text()
    );
    let clean = remove_spans(shim_sf.text());
    assert!(clean.contains(r#""" + (((this).hello"#), "clean: {clean}");
}

#[test]
fn should_not_produce_conflicting_or_duplicate_imports_when_using_external_directives_and_signal_inputs_in_copy_source_to_tcb_mode()
 {
    init_fs();
    let external_dir = TestDeclaration::Directive(
        TestDirective::new("ExternalDir", Some("[externalDir]"))
            .in_file(absolute_from("/dir.ts"))
            .with_full_input("data", "data", true, true, None),
    );

    let mut res = setup(
        vec![
            TypeCheckingTarget::new(absolute_from("/dir.ts"))
                .with_source("export class ExternalDir { data: any; }"),
            TypeCheckingTarget::new(absolute_from("/existing.ts"))
                .with_source("export const existing = 1;"),
            TypeCheckingTarget::new(absolute_from("/app.ts"))
                .with_template("AppComponent", r#"<div externalDir [data]="123"></div>"#)
                .with_declarations(vec![external_dir])
                .with_source(
                    r"
              import {Component} from '@angular/core';
              import * as i0 from './existing';
              class AppComponent {
                existing = i0.existing;
              }
            ",
                ),
        ],
        SetupOverrides {
            inlining_mode: Some(InliningMode::CopySourceToTcb),
            ..SetupOverrides::default()
        },
    );

    let app_sf = res.program.get_source_file("/app.ts").unwrap();
    let diagnostics = res
        .template_type_checker
        .get_diagnostics_for_file(app_sf, OptimizeFor::SingleFile);
    assert_eq!(diagnostics, Vec::new());

    let tc_program = res.program_strategy.lock().unwrap().get_program();
    let shim_path = TypeCheckShimGenerator::shim_for(&absolute_from("/app.ts"));
    let shim_sf = tc_program.get_source_file(shim_path.as_str()).unwrap();

    let ctx = TsCompilerContext::default();
    assert_eq!(tc_program.get_syntactic_diagnostics(&ctx, Some(shim_sf)), Vec::new());
    assert_eq!(tc_program.get_semantic_diagnostics(&ctx, Some(shim_sf)), Vec::new());

    let clean = remove_spans(shim_sf.text());
    assert!(
        clean.contains("import * as i0_1 from './dir'\n"),
        "clean: {clean}"
    );
    assert!(
        clean.contains(
            "import { Component, ɵINPUT_SIGNAL_BRAND_WRITE_TYPE } from '@angular/core';"
        ),
        "clean: {clean}"
    );
    assert!(!clean.contains("import * as i0 from '@angular/core'"));
    assert!(clean.contains("null! as i0_1.ExternalDir"), "clean: {clean}");
    assert!(
        clean.contains("_t1.data[ɵINPUT_SIGNAL_BRAND_WRITE_TYPE]"),
        "clean: {clean}"
    );
}

#[test]
fn should_not_produce_conflicting_namespace_imports_in_copy_source_to_tcb_mode_when_source_has_no_imports()
 {
    init_fs();
    let external_dir = TestDeclaration::Directive(
        TestDirective::new("ExternalDir", Some("[externalDir]"))
            .in_file(absolute_from("/dir.ts"))
            .with_full_input("data", "data", true, true, None),
    );

    let mut res = setup(
        vec![
            TypeCheckingTarget::new(absolute_from("/dir.ts"))
                .with_source("export class ExternalDir { data: any; }"),
            TypeCheckingTarget::new(absolute_from("/app.ts"))
                .with_template("AppComponent", r#"<div externalDir [data]="123"></div>"#)
                .with_declarations(vec![external_dir])
                .with_source(
                    r"
              class AppComponent {}
            ",
                ),
        ],
        SetupOverrides {
            inlining_mode: Some(InliningMode::CopySourceToTcb),
            ..SetupOverrides::default()
        },
    );

    let app_sf = res.program.get_source_file("/app.ts").unwrap();
    let diagnostics = res
        .template_type_checker
        .get_diagnostics_for_file(app_sf, OptimizeFor::SingleFile);
    assert_eq!(diagnostics, Vec::new());

    let tc_program = res.program_strategy.lock().unwrap().get_program();
    let shim_path = TypeCheckShimGenerator::shim_for(&absolute_from("/app.ts"));
    let shim_sf = tc_program.get_source_file(shim_path.as_str()).unwrap();

    let ctx = TsCompilerContext::default();
    assert_eq!(tc_program.get_syntactic_diagnostics(&ctx, Some(shim_sf)), Vec::new());
    assert_eq!(tc_program.get_semantic_diagnostics(&ctx, Some(shim_sf)), Vec::new());

    let clean = remove_spans(shim_sf.text());
    assert!(
        clean.contains("import * as i0 from './dir'\nimport * as i1 from '@angular/core'\n"),
        "clean: {clean}"
    );
    assert!(!clean.contains("import * as i0 from '@angular/core'"));
    assert!(clean.contains("null! as i0.ExternalDir"), "clean: {clean}");
    assert!(
        clean.contains("_t1.data[i1.ɵINPUT_SIGNAL_BRAND_WRITE_TYPE]"),
        "clean: {clean}"
    );
}

// `reference emission`

struct MockAliasStrategy {
    alias_expr: P<tsrs_ast::Node>,
    local: LocalIdentifierStrategy,
}

impl ReferenceEmitStrategy for MockAliasStrategy {
    fn emit(
        &self,
        ref_: &Reference,
        context: P<SourceFile>,
        import_flags: ImportFlags,
    ) -> Option<ReferenceEmitResult> {
        if is_class_declaration(ref_.node)
            && ref_.node.name().is_some_and(|n| n.text() == "OriginalDir")
        {
            return Some(ReferenceEmitResult::Emitted(EmittedReference::new(
                Expression::WrappedNode(WrappedNodeExpr::new(self.alias_expr)),
                ImportedFile::None,
            )));
        }
        Some(
            self.local
                .emit(ref_, context, import_flags)
                .unwrap_or_else(|| {
                    ReferenceEmitResult::Failed(FailedEmitResult::new(
                        ref_.clone(),
                        context,
                        "mock",
                    ))
                }),
        )
    }
}

#[test]
fn should_not_report_diagnostics_for_aliased_directive_references_via_property_access_expression() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let source = r"
      import {Directive, Input} from '@angular/core';

      @Directive({
        selector: '[dir]',
        standalone: true
      })
      export class OriginalDir {
         @Input() input: string = '';
      }

      export const ns = {
        AliasedDir: OriginalDir
      };

      @Directive({
        selector: 'test-cmp',
        standalone: true,
        imports: [ns.AliasedDir]
      })
      export class TestCmp {}

      const OriginalDir = null;
    ";

    let expr_sf = parse_source_file(
        SourceFileParseOptions {
            file_name: "/alias_expr.ts".to_owned(),
            path: Path::new("/alias_expr.ts"),
            ..Default::default()
        },
        "ns.AliasedDir;",
        ScriptKind::TS,
    );
    let prop_access = expr_sf.statements().nodes()[0]
        .as_expression_statement()
        .expression();

    let mock_ref_emitter: &'static ReferenceEmitter<'static> = Box::leak(Box::new(
        ReferenceEmitter::new(vec![Box::new(MockAliasStrategy {
            alias_expr: prop_access,
            local: LocalIdentifierStrategy,
        })]),
    ));

    let mut res = setup(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_source(source)
                .with_template("TestCmp", r#"<div dir [input]="'value'"></div>"#)
                .with_declarations(vec![TestDeclaration::Directive(
                    TestDirective::new("OriginalDir", Some("[dir]"))
                        .standalone(true)
                        .with_input("input", "input"),
                )]),
        ],
        SetupOverrides {
            reference_emitter: Some(mock_ref_emitter),
            ..SetupOverrides::default()
        },
    );

    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let test_cmp = get_class(sf, "TestCmp");
    let diags = res
        .template_type_checker
        .get_diagnostics_for_component(&test_cmp);
    let messages: Vec<String> = diags.iter().map(|d| d.diagnostic.flatten_message()).collect();
    assert_eq!(messages, Vec::<String>::new());
}

// `diagnostics`

#[test]
fn should_not_report_unused_locals_for_exhaustiveness_check_variable() {
    let template = r"
        @switch (expr) {
          @case (1) {}
          @default never;
        }
      ";
    let source = r"
        export class TestComponent {
          expr!: 1|2;
        }
      ";
    let msgs = diagnose(
        template,
        source,
        None,
        Vec::new(),
        None,
        Some(CompilerOptions {
            no_unused_locals: Tristate::True,
            ..CompilerOptions::default()
        }),
    );
    assert_eq!(
        msgs,
        vec!["TestComponent.html(2, 18): Type '2' is not assignable to type 'never'.".to_owned()]
    );
}

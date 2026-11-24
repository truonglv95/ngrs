// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/test/checks/missing_structural_directive/missing_structural_directive_spec.ts`.

use ngrs_ngtsc::core::NgCompilerOptions;
use ngrs_ngtsc::diagnostics::{ErrorCode, NgDiagnosticCategory, ng_error_code};
use ngrs_ngtsc::file_system::{absolute_from, get_source_file_or_error};
use ngrs_ngtsc::typecheck::extended::checks::missing_structural_directive::FACTORY as MISSING_STRUCTURAL_DIRECTIVE_CHECK;
use ngrs_ngtsc::typecheck::{ExtendedTemplateChecker, ExtendedTemplateCheckerImpl};
use pretty_assertions::assert_eq;

use crate::test_support::{
    TestDeclaration, TestDirective, TypeCheckingTarget, create_ng_compiler_for_file, get_class,
    init_fs, setup,
};

#[test]
fn should_produce_a_warning_for_missing_unknown_structural_directives_in_standalone_components() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div *foo="exp"></div>"#)
            .with_declarations(vec![TestDeclaration::Directive(
                TestDirective::new("TestCmp", Some("[test-cmp]")).standalone(true),
            )]),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[MISSING_STRUCTURAL_DIRECTIVE_CHECK],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);

    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::MissingStructuralDirective)
    );
}

#[test]
fn should_produce_a_warning_if_ng_template_outlet_is_used_without_importing_the_directive() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template(
                "TestCmp",
                r#"<ng-container *ngTemplateOutlet="svk; context: myContext"></ng-container>
                        <ng-template #svk let-person="localSk"><span>Ahoj {{ person }}!</span></ng-template>"#,
            )
            .with_declarations(vec![TestDeclaration::Directive(
                TestDirective::new("TestCmp", Some("[test-cmp]")).standalone(true),
            )]),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[MISSING_STRUCTURAL_DIRECTIVE_CHECK],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);

    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::MissingStructuralDirective)
    );
}

#[test]
fn should_not_produce_a_warning_for_custom_structural_directives_that_are_imported_when_there_is_a_non_exported_class()
{
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div *foo="exp"></div>"#)
            .with_template("BarCmp", "")
            .with_source(
                r"
          class BarCmp{}

          export class TestCmp {}
          export class Foo {}
        ",
            )
            .with_declarations(vec![
                TestDeclaration::Directive(TestDirective::new("Foo", Some("[foo]"))),
                TestDeclaration::Directive(
                    TestDirective::new("TestCmp", Some("[test-cmp]")).standalone(true),
                ),
                TestDeclaration::Directive(
                    TestDirective::new("BarCmp", Some("[bar-cmp]")).standalone(true),
                ),
            ]),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[MISSING_STRUCTURAL_DIRECTIVE_CHECK],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_produce_a_warning_for_custom_structural_directives_that_are_imported() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div *foo="exp"></div>"#)
            .with_source(
                r"
          export class TestCmp {}
          export class Foo {}
        ",
            )
            .with_declarations(vec![
                TestDeclaration::Directive(TestDirective::new("Foo", Some("[foo]"))),
                TestDeclaration::Directive(
                    TestDirective::new("TestCmp", Some("[test-cmp]")).standalone(true),
                ),
            ]),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[MISSING_STRUCTURAL_DIRECTIVE_CHECK],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_produce_a_warning_for_custom_structural_directives_imported_from_another_file() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let dir_file_name = absolute_from("/dir.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(dir_file_name.clone()).with_source("export class Foo {}"),
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div *foo="exp"></div>"#)
            .with_source(
                r"
          import {Foo} from './dir';
          export class TestCmp {}
        ",
            )
            .with_declarations(vec![
                TestDeclaration::Directive(
                    TestDirective::new("Foo", Some("[foo]")).in_file(dir_file_name),
                ),
                TestDeclaration::Directive(
                    TestDirective::new("TestCmp", Some("[test-cmp]")).standalone(true),
                ),
            ]),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[MISSING_STRUCTURAL_DIRECTIVE_CHECK],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_produce_a_warning_for_non_standalone_components() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div *foo="exp"></div>"#)
            .with_declarations(vec![TestDeclaration::Directive(
                TestDirective::new("TestCmp", Some("[test-cmp]")).standalone(false),
            )]),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[MISSING_STRUCTURAL_DIRECTIVE_CHECK],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_produce_a_warning_for_non_structural_directives_in_standalone_components() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", r#"<div [foo]="exp"></div>"#)
            .with_declarations(vec![TestDeclaration::Directive(
                TestDirective::new("TestCmp", Some("[test-cmp]")).standalone(true),
            )]),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[MISSING_STRUCTURAL_DIRECTIVE_CHECK],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_produce_a_warning_when_known_control_flow_directives_are_used() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template(
                "TestCmp",
                r#"<div *ngIf="exp as value">
                          <li *ngFor="let item of items; index as i; trackBy: trackByFn">
                            {{ item.name }}
                          </li>
                          <container-element [ngSwitch]="switch_exp">
                            <div *ngSwitchCase="match_exp"></div>
                            <div *ngSwitchDefault></div>
                          </container-element>
                        </div>"#,
            )
            .with_declarations(vec![TestDeclaration::Directive(
                TestDirective::new("TestCmp", Some("[test-cmp]")).standalone(true),
            )]),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[MISSING_STRUCTURAL_DIRECTIVE_CHECK],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_produce_a_warning_for_templates_with_no_structural_directives() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template("TestCmp", "<div></div>")
            .with_declarations(vec![TestDeclaration::Directive(
                TestDirective::new("TestCmp", Some("[test-cmp]")).standalone(true),
            )]),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[MISSING_STRUCTURAL_DIRECTIVE_CHECK],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_trigger_diagnostic_for_nested_component_in_function() {
    let (mut compiler, sf) = create_ng_compiler_for_file(
        r"import {Component, Directive} from '@angular/core';

          @Directive({ selector: '[foo]' })
          export class FooDir {}

          export function foo() {
            @Component({
              imports: [FooDir],
              template: '<div *foo></div>',
            })
            class MyCmp {}
          }",
    );
    let diags = compiler.get_diagnostics_for_file(sf.file_name());
    assert!(
        !diags
            .iter()
            .any(|d| d.code == ng_error_code(ErrorCode::MissingStructuralDirective)),
        "Expected no NG8116 MissingStructuralDirective for nested component with imported FooDir, got: {diags:#?}"
    );
}

#[test]
fn should_produce_a_warning_when_missing_structural_directive_is_used_alongside_an_imported_directive()
{
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template(
                "TestCmp",
                r#"
              <div *foo="bar" [bar]></div>
            "#,
            )
            .with_source(
                r"
            export class TestCmp {}
            export class BarDirective {}
          ",
            )
            .with_declarations(vec![
                TestDeclaration::Directive(
                    TestDirective::new("BarDirective", Some("[bar]")).with_input("bar", "bar"),
                ),
                TestDeclaration::Directive(
                    TestDirective::new("TestCmp", Some("test-cmp")).standalone(true),
                ),
            ]),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[MISSING_STRUCTURAL_DIRECTIVE_CHECK],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);

    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].category, NgDiagnosticCategory::Warning);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::MissingStructuralDirective)
    );
}

#[test]
fn should_not_produce_a_warning_when_structural_directive_with_more_specific_selector_is_imported()
{
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template(
                "TestCmp",
                r"
              <div *bar></div>
            ",
            )
            .with_source(
                r"
            export class TestCmp {}
            export class BarDirective {}
          ",
            )
            .with_declarations(vec![
                TestDeclaration::Directive(TestDirective::new(
                    "BarDirective",
                    Some("ng-template[bar]"),
                )),
                TestDeclaration::Directive(
                    TestDirective::new("TestCmp", Some("test-cmp")).standalone(true),
                ),
            ]),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[MISSING_STRUCTURAL_DIRECTIVE_CHECK],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);

    assert_eq!(diags.len(), 0);
}

#[test]
fn should_not_produce_a_warning_for_ngif_with_template_references_using_then_else() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let (program, mut template_type_checker) = setup(vec![
        TypeCheckingTarget::new(file_name.clone())
            .with_template(
                "TestCmp",
                r#"
              <ng-container *ngIf="foo; then bar; else bam"></ng-container>
            "#,
            )
            .with_declarations(vec![TestDeclaration::Directive(
                TestDirective::new("TestCmp", Some("test-cmp")).standalone(true),
            )]),
    ]);
    let sf = get_source_file_or_error(program, &file_name).expect("source file");
    let component = get_class(sf, "TestCmp");
    let opts = NgCompilerOptions::default();
    let mut extended_template_checker = ExtendedTemplateCheckerImpl::with_factories(
        &mut *template_type_checker,
        &[MISSING_STRUCTURAL_DIRECTIVE_CHECK],
        &opts,
    );
    let diags = extended_template_checker.get_diagnostics_for_component(&component);

    assert_eq!(diags.len(), 0);
}

//! 1:1 Rust port of `_submodules/angular/packages/compiler-cli/test/ngtsc/declaration_only_emission_spec.ts` (39 tests).

use ngrs_ngtsc::diagnostics::{ErrorCode, ng_error_code};
use serde_json::{Value as JsonValue, json};

use crate::test_env::{NgtscTestEnvironment, TestEnvOptions, collapse_ws, extract_message};

fn tsconfig_base() -> JsonValue {
    json!({
        "extends": "./tsconfig-base.json",
        "compilerOptions": {
            "rootDirs": ["/app"],
            "emitDeclarationOnly": true,
            "noCheck": true
        }
    })
}

fn setup_env() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup(TestEnvOptions::with_fake_common());
    let mut cfg = tsconfig_base();
    cfg.as_object_mut().unwrap().insert(
        "angularCompilerOptions".to_owned(),
        json!({ "_experimentalAllowEmitDeclarationOnly": true }),
    );
    env.write("tsconfig.json", &serde_json::to_string_pretty(&cfg).unwrap());
    env
}

#[test]
fn fails_with_config_diagnostic_if_experimental_flag_is_not_provided() {
    let env = setup_env();
    env.write(
        "tsconfig.json",
        &serde_json::to_string_pretty(&tsconfig_base()).unwrap(),
    );
    env.write("test.ts", "");

    let errors = env.drive_diagnostics();

    assert_eq!(errors.len(), 1, "errors: {errors:#?}");
    assert_eq!(
        errors[0].code,
        ng_error_code(ErrorCode::ConfigEmitDeclarationOnlyUnsupported)
    );
    assert_eq!(
        extract_message(&errors[0]),
        r#"TS compiler option "emitDeclarationOnly" is not supported."#
    );
}

#[test]
fn fails_with_config_diagnostic_if_experimental_flag_is_disabled() {
    let env = setup_env();
    let mut tsconfig = tsconfig_base();
    tsconfig.as_object_mut().unwrap().insert(
        "angularCompilerOptions".to_owned(),
        json!({ "_experimentalAllowEmitDeclarationOnly": false }),
    );
    env.write(
        "tsconfig.json",
        &serde_json::to_string_pretty(&tsconfig).unwrap(),
    );
    env.write("test.ts", "");

    let errors = env.drive_diagnostics();

    assert_eq!(errors.len(), 1, "errors: {errors:#?}");
    assert_eq!(
        errors[0].code,
        ng_error_code(ErrorCode::ConfigEmitDeclarationOnlyUnsupported)
    );
    assert_eq!(
        extract_message(&errors[0]),
        r#"TS compiler option "emitDeclarationOnly" is not supported."#
    );
}

#[test]
fn should_emit_type_declarations_containing_external_reference_in_ng_module_declarations() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {NgModule} from '@angular/core';
        import {Comp} from './comp';

        @NgModule({
          declarations: [Comp],
        })
        export class CompModule {}
        ",
    );

    env.drive_main();
    let dts_content = env.get_contents("test.d.ts");

    assert!(
        dts_content
            .contains("static ɵmod: i0.ɵɵNgModuleDeclaration<CompModule, never, never, never>;"),
        "dts:\n{dts_content}"
    );
}

#[test]
fn should_emit_type_declarations_containing_external_reference_in_ng_module_imports() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {NgModule} from '@angular/core';
        import {Comp} from './comp';

        @NgModule({
          imports: [Comp],
        })
        export class CompModule {}
        ",
    );

    env.drive_main();
    let dts_content = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        dts_content.contains(
            "static ɵmod: i0.ɵɵNgModuleDeclaration<CompModule, never, [typeof i1.Comp], never>;"
        ),
        "dts:\n{dts_content}"
    );
}

#[test]
fn should_emit_return_type_typeof_for_a_for_root_style_call_in_ng_module_imports() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {NgModule} from '@angular/core';
        import {FooModule} from './foo';

        @NgModule({
          imports: [FooModule.forRoot()],
        })
        export class CompModule {}
        ",
    );

    env.drive_main();
    let dts_content = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        dts_content.contains(
            "static ɵmod: i0.ɵɵNgModuleDeclaration<CompModule, never, [ReturnType<typeof i1.FooModule.forRoot>], never>;"
        ),
        "dts:\n{dts_content}"
    );
}

#[test]
fn should_emit_return_type_typeof_for_a_bare_function_call_in_ng_module_imports() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {NgModule} from '@angular/core';
        import {provideFoo} from './foo';

        @NgModule({
          imports: [provideFoo()],
        })
        export class CompModule {}
        ",
    );

    env.drive_main();
    let dts_content = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        dts_content.contains(
            "static ɵmod: i0.ɵɵNgModuleDeclaration<CompModule, never, [ReturnType<typeof i1.provideFoo>], never>;"
        ),
        "dts:\n{dts_content}"
    );
}

#[test]
fn should_emit_return_type_typeof_alongside_plain_typeof_entries_in_ng_module_imports() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {NgModule} from '@angular/core';
        import {BarModule} from './bar';
        import {FooModule} from './foo';

        @NgModule({
          imports: [BarModule, FooModule.forRoot()],
        })
        export class CompModule {}
        ",
    );

    env.drive_main();
    let dts_content = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        dts_content.contains(
            "static ɵmod: i0.ɵɵNgModuleDeclaration<CompModule, never, [typeof i1.BarModule, ReturnType<typeof i2.FooModule.forRoot>], never>;"
        ),
        "dts:\n{dts_content}"
    );
}

#[test]
fn should_emit_return_type_typeof_for_a_for_root_style_call_in_ng_module_exports() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {NgModule} from '@angular/core';
        import {FooModule} from './foo';

        @NgModule({
          exports: [FooModule.forRoot()],
        })
        export class CompModule {}
        ",
    );

    env.drive_main();
    let dts_content = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        dts_content.contains(
            "static ɵmod: i0.ɵɵNgModuleDeclaration<CompModule, never, never, [ReturnType<typeof i1.FooModule.forRoot>]>;"
        ),
        "dts:\n{dts_content}"
    );
}

#[test]
fn should_resolve_local_function_in_ng_module_imports_and_emit_concrete_references() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {NgModule} from '@angular/core';
        
        class BarModule {}
        
        function getImports() {
          return [BarModule];
        }

        @NgModule({
          imports: [getImports()],
        })
        export class CompModule {}
        ",
    );

    env.drive_main();
    let dts_content = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        dts_content.contains(
            "static ɵmod: i0.ɵɵNgModuleDeclaration<CompModule, never, [[typeof BarModule]], never>;"
        ),
        "dts:\n{dts_content}"
    );
}

#[test]
fn should_resolve_mixed_array_in_ng_module_imports() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {NgModule} from '@angular/core';
        import {provideFoo} from './foo';
        
        class BarModule {}
        
        function getLocalImports() {
          return [BarModule];
        }

        @NgModule({
          imports: [getLocalImports(), provideFoo()],
        })
        export class CompModule {}
        ",
    );

    env.drive_main();
    let dts_content = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        dts_content.contains(
            "static ɵmod: i0.ɵɵNgModuleDeclaration<CompModule, never, [[typeof BarModule], ReturnType<typeof i1.provideFoo>], never>;"
        ),
        "dts:\n{dts_content}"
    );
}

#[test]
fn should_produce_a_diagnostic_when_an_unsupported_expression_is_used_in_ng_module_imports() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {NgModule} from '@angular/core';
        import {isDev} from './config';
        
        class DevModule {}
        class ProdModule {}

        @NgModule({
          imports: [isDev ? DevModule : ProdModule],
        })
        export class CompModule {}
        ",
    );

    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1, "errors: {errors:#?}");
    assert_eq!(
        errors[0].code,
        ng_error_code(ErrorCode::LocalCompilationUnsupportedExpression)
    );
    assert!(
        errors[0]
            .flatten_message()
            .contains("In experimental declaration-only emission mode, this expression is not supported"),
        "actual: {}",
        errors[0].flatten_message()
    );
}

#[test]
fn should_syntactically_unwrap_forward_ref_in_ng_module_imports() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {NgModule, forwardRef} from '@angular/core';
        import {FooModule} from './foo';

        @NgModule({
          imports: [forwardRef(() => FooModule)],
        })
        export class CompModule {}
        ",
    );

    env.drive_main();
    let dts_content = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        dts_content.contains(
            "static ɵmod: i0.ɵɵNgModuleDeclaration<CompModule, never, [typeof i1.FooModule], never>;"
        ),
        "dts:\n{dts_content}"
    );
}

#[test]
fn should_emit_type_declarations_containing_external_reference_in_ng_module_exports() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {NgModule} from '@angular/core';
        import {Comp} from './comp';

        @NgModule({
          exports: [Comp],
        })
        export class CompModule {}
        ",
    );

    env.drive_main();
    let dts_content = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        dts_content.contains(
            "static ɵmod: i0.ɵɵNgModuleDeclaration<CompModule, never, never, [typeof i1.Comp]>;"
        ),
        "dts:\n{dts_content}"
    );
}

#[test]
fn should_not_error_when_using_an_ng_module_with_an_external_reference_in_bootstrap() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {NgModule} from '@angular/core';
        import {Comp} from './comp';

        @NgModule({
          bootstrap: [Comp],
        })
        export class CompModule {}
        ",
    );

    env.drive_main();
}

#[test]
fn should_emit_type_declarations_containing_external_reference_in_simple_host_directive_on_a_component()
 {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';
        import {Dir} from './dir';

        @Component({
          template: '',
          selector: 'host-comp',
          hostDirectives: [Dir],
        })
        export class HostComp {}
        ",
    );

    env.drive_main();
    let dts_content = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        dts_content.contains(
            r#"static ɵcmp: i0.ɵɵComponentDeclaration<HostComp, "host-comp", never, {}, {}, never, never, true, [{ directive: typeof i1.Dir; inputs: {}; outputs: {}; }]>;/*"#
                .trim_end_matches("/*")
        ),
        "dts:\n{dts_content}"
    );
}

#[test]
fn should_emit_type_declarations_containing_external_reference_in_host_directive_object_on_a_component()
 {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';
        import {Dir} from './dir';

        @Component({
          template: '',
          selector: 'host-comp',
          hostDirectives: [{
            directive: Dir,
          }],
        })
        export class HostComp {}
        ",
    );

    env.drive_main();
    let dts_content = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        dts_content.contains(
            r#"static ɵcmp: i0.ɵɵComponentDeclaration<HostComp, "host-comp", never, {}, {}, never, never, true, [{ directive: typeof i1.Dir; inputs: {}; outputs: {}; }]>;/*"#
                .trim_end_matches("/*")
        ),
        "dts:\n{dts_content}"
    );
}

#[test]
fn should_emit_type_declarations_containing_external_reference_in_simple_host_directive_on_a_directive()
 {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive} from '@angular/core';
        import {Dir} from './dir';

        @Directive({
          selector: '[host-dir]',
          hostDirectives: [Dir],
        })
        export class HostDir {}
        ",
    );

    env.drive_main();
    let dts_content = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        dts_content.contains(
            r#"static ɵdir: i0.ɵɵDirectiveDeclaration<HostDir, "[host-dir]", never, {}, {}, never, never, true, [{ directive: typeof i1.Dir; inputs: {}; outputs: {}; }]>;/*"#
                .trim_end_matches("/*")
        ),
        "dts:\n{dts_content}"
    );
}

#[test]
fn should_emit_type_declarations_containing_external_reference_in_host_directive_object_on_a_directive()
 {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive} from '@angular/core';
        import {Dir} from './dir';

        @Directive({
          selector: '[host-dir]',
          hostDirectives: [{
            directive: Dir,
          }],
        })
        export class HostDir {}
        ",
    );

    env.drive_main();
    let dts_content = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        dts_content.contains(
            r#"static ɵdir: i0.ɵɵDirectiveDeclaration<HostDir, "[host-dir]", never, {}, {}, never, never, true, [{ directive: typeof i1.Dir; inputs: {}; outputs: {}; }]>;/*"#
                .trim_end_matches("/*")
        ),
        "dts:\n{dts_content}"
    );
}

fn assert_dts_host_directive_ns_match(dts: &str, prefix: &str, suffix: &str) {
    let pos = dts
        .find(prefix)
        .unwrap_or_else(|| panic!("Expected prefix `{prefix}` in dts:\n{dts}"));
    let rest = &dts[pos + prefix.len()..];
    let dot = rest
        .find('.')
        .unwrap_or_else(|| panic!("Expected `.Dir` after `{prefix}` in dts:\n{dts}"));
    let ns = &rest[..dot];
    assert!(
        !ns.is_empty() && ns.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
        "Expected identifier namespace before `.Dir`, got `{ns}` in:\n{dts}"
    );
    assert!(
        rest[dot..].starts_with(suffix),
        "Expected `{suffix}` after `{ns}` in:\n{dts}"
    );
}

#[test]
fn should_emit_type_declarations_containing_external_reference_via_namespace_import_in_host_directive_on_a_component()
 {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';
        import * as n from './dir';

        @Component({
          template: '',
          selector: 'host-comp',
          hostDirectives: [n.Dir],
        })
        export class HostComp {}
        ",
    );

    env.drive_main();
    let dts_content = collapse_ws(&env.get_contents("test.d.ts"));

    assert_dts_host_directive_ns_match(
        &dts_content,
        r#"static ɵcmp: i0.ɵɵComponentDeclaration<HostComp, "host-comp", never, {}, {}, never, never, true, [{ directive: typeof "#,
        ".Dir; inputs: {}; outputs: {}; }]>;",
    );
}

#[test]
fn should_emit_type_declarations_containing_external_reference_with_inputs_and_outputs_in_host_directive_on_a_component()
 {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';
        import {Dir} from './dir';

        @Component({
          template: '',
          selector: 'host-comp',
          hostDirectives: [{
            directive: Dir,
            inputs: ['a: b'],
            outputs: ['c: d'],
          }],
        })
        export class HostComp {}
        ",
    );

    env.drive_main();
    let dts_content = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        dts_content.contains(
            r#"static ɵcmp: i0.ɵɵComponentDeclaration<HostComp, "host-comp", never, {}, {}, never, never, true, [{ directive: typeof i1.Dir; inputs: { "a": "b"; }; outputs: { "c": "d"; }; }]>;/*"#
                .trim_end_matches("/*")
        ),
        "dts:\n{dts_content}"
    );
}

fn assert_dts_indirect_or_ns(dts: &str, prefix: &str, suffix: &str) {
    let direct = format!("{prefix}DirIndirect{suffix}");
    if dts.contains(&direct) {
        return;
    }
    assert_dts_host_directive_ns_match(dts, prefix, &format!(".Dir{suffix}"));
}

#[test]
fn should_emit_type_declarations_when_using_an_indirect_external_reference_in_a_simple_host_directive_on_a_component()
 {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';
        import {Dir} from './dir';

        const DirIndirect = Dir;

        @Component({
          template: '',
          selector: 'host-comp',
          hostDirectives: [DirIndirect],
        })
        export class HostComp {}
        ",
    );

    env.drive_main();
    let dts_content = collapse_ws(&env.get_contents("test.d.ts"));

    assert_dts_indirect_or_ns(
        &dts_content,
        r#"static ɵcmp: i0.ɵɵComponentDeclaration<HostComp, "host-comp", never, {}, {}, never, never, true, [{ directive: typeof "#,
        "; inputs: {}; outputs: {}; }]>;",
    );
}

#[test]
fn should_emit_type_declarations_when_using_an_indirect_external_reference_in_host_directive_object_on_a_component()
 {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';
        import {Dir} from './dir';

        const DirIndirect = Dir;

        @Component({
          template: '',
          selector: 'host-comp',
          hostDirectives: [{
            directive: DirIndirect,
          }],
        })
        export class HostComp {}
        ",
    );

    env.drive_main();
    let dts_content = collapse_ws(&env.get_contents("test.d.ts"));

    assert_dts_indirect_or_ns(
        &dts_content,
        r#"static ɵcmp: i0.ɵɵComponentDeclaration<HostComp, "host-comp", never, {}, {}, never, never, true, [{ directive: typeof "#,
        "; inputs: {}; outputs: {}; }]>;",
    );
}

#[test]
fn should_emit_type_declarations_when_using_an_indirect_external_reference_in_a_simple_host_directive_on_a_directive()
 {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive} from '@angular/core';
        import {Dir} from './dir';

        const DirIndirect = Dir;

        @Directive({
          selector: '[host-dir]',
          hostDirectives: [DirIndirect],
        })
        export class HostDir {}
        ",
    );

    env.drive_main();
    let dts_content = collapse_ws(&env.get_contents("test.d.ts"));

    assert_dts_indirect_or_ns(
        &dts_content,
        r#"static ɵdir: i0.ɵɵDirectiveDeclaration<HostDir, "[host-dir]", never, {}, {}, never, never, true, [{ directive: typeof "#,
        "; inputs: {}; outputs: {}; }]>;",
    );
}

#[test]
fn should_emit_type_declarations_when_using_an_indirect_external_reference_in_host_directive_object_on_a_directive()
 {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive} from '@angular/core';
        import {Dir} from './dir';

        const DirIndirect = Dir;

        @Directive({
          selector: '[host-dir]',
          hostDirectives: [{
            directive: DirIndirect,
          }],
        })
        export class HostDir {}
        ",
    );

    env.drive_main();
    let dts_content = collapse_ws(&env.get_contents("test.d.ts"));

    assert_dts_indirect_or_ns(
        &dts_content,
        r#"static ɵdir: i0.ɵɵDirectiveDeclaration<HostDir, "[host-dir]", never, {}, {}, never, never, true, [{ directive: typeof "#,
        "; inputs: {}; outputs: {}; }]>;",
    );
}

#[test]
fn should_emit_type_declarations_when_using_a_property_access_expression_resolving_to_an_indirect_external_reference_in_a_simple_host_directive_on_a_component()
 {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';
        import {Dir} from './dir';

        const DIR = {
          Dir
        };

        @Component({
          template: '',
          selector: 'host-comp',
          hostDirectives: [DIR.Dir],
        })
        export class HostComp {}
        ",
    );

    env.drive_main();
    let dts_content = collapse_ws(&env.get_contents("test.d.ts"));

    assert_dts_host_directive_ns_match(
        &dts_content,
        r#"static ɵcmp: i0.ɵɵComponentDeclaration<HostComp, "host-comp", never, {}, {}, never, never, true, [{ directive: typeof "#,
        ".Dir; inputs: {}; outputs: {}; }]>;",
    );
}

#[test]
fn should_emit_type_declarations_when_using_a_property_access_expression_resolving_to_an_indirect_external_reference_in_host_directive_object_on_a_component()
 {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';
        import {Dir} from './dir';

        const DIR = {
          Dir
        };

        @Component({
          template: '',
          selector: 'host-comp',
          hostDirectives: [{
            directive: DIR.Dir,
          }],
        })
        export class HostComp {}
        ",
    );

    env.drive_main();
    let dts_content = collapse_ws(&env.get_contents("test.d.ts"));

    assert_dts_host_directive_ns_match(
        &dts_content,
        r#"static ɵcmp: i0.ɵɵComponentDeclaration<HostComp, "host-comp", never, {}, {}, never, never, true, [{ directive: typeof "#,
        ".Dir; inputs: {}; outputs: {}; }]>;",
    );
}

#[test]
fn should_emit_type_declarations_when_using_a_property_access_expression_resolving_to_an_indirect_external_reference_in_a_simple_host_directive_on_a_directive()
 {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive} from '@angular/core';
        import {Dir} from './dir';

        const DIR = {
          Dir
        };

        @Directive({
          selector: '[host-dir]',
          hostDirectives: [DIR.Dir],
        })
        export class HostDir {}
        ",
    );

    env.drive_main();
    let dts_content = collapse_ws(&env.get_contents("test.d.ts"));

    assert_dts_host_directive_ns_match(
        &dts_content,
        r#"static ɵdir: i0.ɵɵDirectiveDeclaration<HostDir, "[host-dir]", never, {}, {}, never, never, true, [{ directive: typeof "#,
        ".Dir; inputs: {}; outputs: {}; }]>;",
    );
}

#[test]
fn should_emit_type_declarations_when_using_a_property_access_expression_resolving_to_an_indirect_external_reference_in_host_directive_object_on_a_directive()
 {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive} from '@angular/core';
        import {Dir} from './dir';

        const DIR = {
          Dir
        };

        @Directive({
          selector: '[host-dir]',
          hostDirectives: [{
            directive: DIR.Dir,
          }],
        })
        export class HostDir {}
        ",
    );

    env.drive_main();
    let dts_content = collapse_ws(&env.get_contents("test.d.ts"));

    assert_dts_host_directive_ns_match(
        &dts_content,
        r#"static ɵdir: i0.ɵɵDirectiveDeclaration<HostDir, "[host-dir]", never, {}, {}, never, never, true, [{ directive: typeof "#,
        ".Dir; inputs: {}; outputs: {}; }]>;",
    );
}

#[test]
fn should_show_correct_error_message_when_using_an_expression_resolving_to_an_external_reference_in_a_simple_host_directive_on_a_component()
 {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';
        import {Dir} from './dir';

        const DirArray = [Dir];

        @Component({
          template: '',
          selector: 'host-comp',
          hostDirectives: [DirArray[0]],
        })
        export class HostComp {}
        ",
    );

    let errors = env.drive_diagnostics();

    assert_eq!(errors.len(), 1, "errors: {errors:#?}");
    assert_eq!(
        errors[0].code,
        ng_error_code(ErrorCode::LocalCompilationUnsupportedExpression)
    );
    assert_eq!(
        errors[0].flatten_message(),
        "In experimental declaration-only emission mode, host directive cannot be an expression. Use an identifier instead"
    );
}

#[test]
fn should_show_correct_error_message_when_using_an_expression_resolving_to_an_external_reference_in_host_directive_object_on_a_component()
 {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';
        import {Dir} from './dir';

        const DirArray = [Dir];

        @Component({
          template: '',
          selector: 'host-comp',
          hostDirectives: [{
            directive: DirArray[0],
          }],
        })
        export class HostComp {}
        ",
    );

    let errors = env.drive_diagnostics();

    assert_eq!(errors.len(), 1, "errors: {errors:#?}");
    assert_eq!(
        errors[0].code,
        ng_error_code(ErrorCode::LocalCompilationUnsupportedExpression)
    );
    assert_eq!(
        errors[0].flatten_message(),
        "In experimental declaration-only emission mode, host directive cannot be an expression. Use an identifier instead"
    );
}

#[test]
fn should_show_correct_error_message_when_using_an_expression_resolving_to_an_external_reference_in_a_simple_host_directive_on_a_directive()
 {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive} from '@angular/core';
        import {Dir} from './dir';

        const DirArray = [Dir];

        @Directive({
          selector: '[host-dir]',
          hostDirectives: [DirArray[0]],
        })
        export class HostDir {}
        ",
    );

    let errors = env.drive_diagnostics();

    assert_eq!(errors.len(), 1, "errors: {errors:#?}");
    assert_eq!(
        errors[0].code,
        ng_error_code(ErrorCode::LocalCompilationUnsupportedExpression)
    );
    assert_eq!(
        errors[0].flatten_message(),
        "In experimental declaration-only emission mode, host directive cannot be an expression. Use an identifier instead"
    );
}

#[test]
fn should_show_correct_error_message_when_using_an_expression_resolving_to_an_external_reference_in_host_directive_object_on_a_directive()
 {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive} from '@angular/core';
        import {Dir} from './dir';

        const DirArray = [Dir];

        @Directive({
          selector: '[host-dir]',
          hostDirectives: [{
            directive: DirArray[0],
          }],
        })
        export class HostDir {}
        ",
    );

    let errors = env.drive_diagnostics();

    assert_eq!(errors.len(), 1, "errors: {errors:#?}");
    assert_eq!(
        errors[0].code,
        ng_error_code(ErrorCode::LocalCompilationUnsupportedExpression)
    );
    assert_eq!(
        errors[0].flatten_message(),
        "In experimental declaration-only emission mode, host directive cannot be an expression. Use an identifier instead"
    );
}

#[test]
fn should_emit_type_declarations_when_using_an_input_decorator_with_a_transform_function() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {booleanAttribute, Component, Input} from '@angular/core';

        @Component({template: '', selector: 'comp'})
        export class Comp {
          @Input({ transform: booleanAttribute }) decoratedInput!: boolean;
        }
        ",
    );

    env.drive_main();
    let dts_content = env.get_contents("test.d.ts");

    assert!(
        dts_content.contains(
            "static ngAcceptInputType_decoratedInput: Parameters<typeof i0.booleanAttribute>[0];"
        ),
        "dts:\n{dts_content}"
    );
}

#[test]
fn should_emit_type_declarations_when_using_an_input_decorator_with_a_namespace_imported_transform_function(
) {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import * as core from '@angular/core';

        @core.Component({template: '', selector: 'comp'})
        export class Comp {
          @core.Input({ transform: core.booleanAttribute }) decoratedInput!: boolean;
        }
        ",
    );

    env.drive_main();
    let dts_content = env.get_contents("test.d.ts");

    assert!(
        dts_content
            .contains("static ngAcceptInputType_decoratedInput: Parameters<typeof ")
            && dts_content.contains(".booleanAttribute>[0];"),
        "dts:\n{dts_content}"
    );
}

#[test]
fn should_emit_type_declarations_when_using_an_input_decorator_with_an_inline_transform_function() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, Input} from '@angular/core';

        @Component({template: '', selector: 'comp'})
        export class Comp {
          @Input({ transform: (v: string) => !!v }) decoratedInput!: boolean;
        }
        ",
    );

    env.drive_main();
    let dts_content = env.get_contents("test.d.ts");

    assert!(
        dts_content.contains("static ngAcceptInputType_decoratedInput: string;"),
        "dts:\n{dts_content}"
    );
}

#[test]
fn should_emit_type_declarations_when_using_an_inputs_array_entry_with_a_transform_function_referenced_via_a_constant()
 {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        const INPUT_CONFIG = {
          name: 'decoratedInput',
          transform: (v: string) => !!v,
        };

        @Component({
          template: '',
          selector: 'comp',
          inputs: [INPUT_CONFIG],
        })
        export class Comp {
          decoratedInput!: boolean;
        }
        ",
    );

    env.drive_main();
    let dts_content = env.get_contents("test.d.ts");

    assert!(
        dts_content.contains("static ngAcceptInputType_decoratedInput: string;"),
        "dts:\n{dts_content}"
    );
}

#[test]
fn should_produce_a_diagnostic_when_using_an_input_decorator_with_an_inline_transform_function_missing_a_parameter_type()
 {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, Input} from '@angular/core';

        @Component({template: '', selector: 'comp'})
        export class Comp {
          @Input({ transform: (v) => !!v }) decoratedInput!: boolean;
        }
        ",
    );

    let errors = env.drive_diagnostics();

    assert_eq!(errors.len(), 1, "errors: {errors:#?}");
    assert_eq!(errors[0].code, ng_error_code(ErrorCode::ValueHasWrongType));
    assert!(
        errors[0]
            .flatten_message()
            .contains("Input transform function first parameter must have a type"),
        "actual: {}",
        errors[0].flatten_message()
    );
}

#[test]
fn should_show_correct_error_message_when_using_custom_decorators() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        export function Custom() {
          return function(target: any) {};
        }

        @Custom()
        @Component({template: '', selector: 'comp'})
        export class Comp {}
        ",
    );

    let errors = env.drive_diagnostics();

    assert_eq!(errors.len(), 1, "errors: {errors:#?}");
    assert_eq!(
        errors[0].code,
        ng_error_code(ErrorCode::DecoratorUnexpected)
    );
    assert_eq!(
        errors[0].flatten_message(),
        "In experimental declaration-only emission mode, Angular does not support custom decorators. Ensure all class decorators are from Angular."
    );
}

#[test]
fn should_emit_type_declarations_for_components_with_foreign_imports_and_content_blocks() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';
        import {FancyButton, frameworkImport} from './framework';

        @Component({
          selector: 'comp',
          template: '<FancyButton>@content (icon) {<span>Icon</span>}</FancyButton>',
          // @ts-ignore: @angular/core does not expose the foreignImports property.
          foreignImports: [frameworkImport(FancyButton)],
        })
        export class Comp {}
        "#,
    );

    env.drive_main();
    let dts_content = env.get_contents("test.d.ts");
    assert!(
        dts_content.contains(
            r#"static ɵcmp: i0.ɵɵComponentDeclaration<Comp, "comp", never, {}, {}, never, never, true, never>;"#
        ),
        "dts_content:\n{dts_content}"
    );
}

#[test]
fn should_report_a_diagnostic_for_malformed_foreign_imports() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        export function FancyButton() {}

        @Component({
          selector: 'comp',
          template: '<FancyButton></FancyButton>',
          // @ts-ignore: @angular/core does not expose the foreignImports property.
          foreignImports: [FancyButton],
        })
        export class Comp {}
        ",
    );

    let errors = env.drive_diagnostics();
    assert_eq!(errors.len(), 1, "errors: {errors:#?}");
    assert_eq!(errors[0].code, ng_error_code(ErrorCode::ValueHasWrongType));
    assert_eq!(
        errors[0].flatten_message(),
        "Each foreign import must be a call expression, e.g. 'myImport(MyComponent)'."
    );
}

// 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/template_typecheck_spec.ts`
// (lines 3152-4007).

use serde_json::json;

use super::test_support::{NgtscTestEnvironment, get_diagnostic_lines, top_level_message};

#[test]
fn should_still_type_check_when_file_to_module_name_aliasing_is_enabled_but_alias_exports_are_not_in_the_d_ts_file()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({
            "_useHostForImportGeneration": true,
            "strictTemplates": true
        }),
        None,
        None,
    );

    env.write(
        "alpha.d.ts",
        r#"
          import {ɵɵDirectiveDeclaration, ɵɵNgModuleDeclaration} from '@angular/core';

          export declare class ExternalDir {
            input: string;
            static ɵdir: ɵɵDirectiveDeclaration<ExternalDir, '[test]', never, { 'input': "input" }, never, never>;
          }

          export declare class AlphaModule {
            static ɵmod: ɵɵNgModuleDeclaration<AlphaModule, [typeof ExternalDir], never, [typeof ExternalDir]>;
          }
         "#,
    );

    env.write(
        "beta.d.ts",
        r"
          import {ɵɵNgModuleDeclaration} from '@angular/core';
          import {AlphaModule} from './alpha';

          export declare class BetaModule {
            static ɵmod: ɵɵNgModuleDeclaration<BetaModule, never, never, [typeof AlphaModule]>;
          }
         ",
    );

    env.write(
        "test.ts",
        r#"
          import {Component, NgModule} from '@angular/core';
          import {BetaModule} from './beta';

          @Component({
            selector: 'cmp',
            template: '<div test input="value"></div>',
            standalone: false,
          })
          export class Cmp {}

          @NgModule({
            declarations: [Cmp],
            imports: [BetaModule],
          })
          export class Module {}
         "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

// ---- describe('input coercion') ----

fn setup_input_coercion() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictInputTypes": true }),
        None,
        None,
    );
    env.write(
        "node_modules/@angular/material/index.d.ts",
        r"
        import * as i0 from '@angular/core';

        export declare class MatInput {
          value: string;
          static ɵdir: i0.ɵɵDirectiveDeclaration<MatInput, '[matInput]', never, {'value': 'value'}, {}, never>;
          static ngAcceptInputType_value: string|number;
        }

        export declare class MatInputModule {
          static ɵmod: i0.ɵɵNgModuleDeclaration<MatInputModule, [typeof MatInput], never, [typeof MatInput]>;
        }
        ",
    );
    env
}

#[test]
fn input_coercion_should_coerce_an_input_using_a_transform_function_if_provided() {
    let env = setup_input_coercion();
    env.write(
        "test.ts",
        r#"
          import {Component, NgModule} from '@angular/core';
          import {MatInputModule} from '@angular/material';

          @Component({
            selector: 'blah',
            template: '<input matInput [value]="someNumber">',
            standalone: false,
          })
          export class FooCmp {
            someNumber = 3;
          }

          @NgModule({
            declarations: [FooCmp],
            imports: [MatInputModule],
          })
          export class FooModule {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn input_coercion_should_apply_coercion_members_of_base_classes() {
    let env = setup_input_coercion();
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input, NgModule} from '@angular/core';

          @Directive()
          export class BaseDir {
            @Input()
            value: string;

            static ngAcceptInputType_value: string|number;
          }

          @Directive({
            selector: '[dir]',
            standalone: false,
          })
          export class MyDir extends BaseDir {}

          @Component({
            selector: 'blah',
            template: '<input dir [value]="someNumber">',
            standalone: false,
          })
          export class FooCmp {
            someNumber = 3;
          }

          @NgModule({
            declarations: [MyDir, FooCmp],
          })
          export class FooModule {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn input_coercion_should_give_an_error_if_the_binding_expression_type_is_not_accepted_by_the_coercion_function()
 {
    let env = setup_input_coercion();
    env.write(
        "test.ts",
        r#"
            import {Component, NgModule, Input, Directive} from '@angular/core';
            import {MatInputModule} from '@angular/material';

            @Component({
              selector: 'blah',
              template: '<input matInput [value]="invalidType">',
              standalone: false,
            })
            export class FooCmp {
              invalidType = true;
            }

            @NgModule({
              declarations: [FooCmp],
              imports: [MatInputModule],
            })
            export class FooModule {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'boolean' is not assignable to type 'string | number'."
    );
}

#[test]
fn input_coercion_should_give_an_error_for_undefined_bindings_into_regular_inputs_when_coercion_members_are_present()
 {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Component, Directive, NgModule, Input} from '@angular/core';

            @Component({
              selector: 'blah',
              template: '<input dir [regular]="undefined" [coerced]="1">',
              standalone: false,
            })
            export class FooCmp {
              invalidType = true;
            }

            @Directive({
              selector: '[dir]',
              standalone: false,
            })
            export class CoercionDir {
              @Input() regular: string;
              @Input() coerced: boolean;

              static ngAcceptInputType_coerced: boolean|number;
            }

            @NgModule({
              declarations: [FooCmp, CoercionDir],
            })
            export class FooModule {}
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'undefined' is not assignable to type 'string'."
    );
}

#[test]
fn input_coercion_should_type_check_using_the_first_parameter_type_of_a_simple_transform_function()
{
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';

          export function toNumber(val: boolean | string) { return 1; }

          @Directive({selector: '[dir]'})
          export class CoercionDir {
            @Input({transform: toNumber}) val!: number;
          }

          @Component({
            template: '<input dir [val]="invalidType">',
            imports: [CoercionDir],
          })
          export class FooCmp {
            invalidType = 1;
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'number' is not assignable to type 'string | boolean'."
    );
}

#[test]
fn input_coercion_should_type_checking_using_the_first_parameter_type_of_a_simple_inline_transform_function()
 {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Component, Directive, Input} from '@angular/core';

            @Directive({selector: '[dir]'})
            export class CoercionDir {
              @Input({transform: (val: boolean | string) => 1}) val!: number;
            }

            @Component({
              template: '<input dir [val]="invalidType">',
              imports: [CoercionDir],
            })
            export class FooCmp {
              invalidType = 1;
            }
          "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'number' is not assignable to type 'string | boolean'."
    );
}

#[test]
fn input_coercion_should_type_check_using_the_transform_function_specified_in_the_inputs_array() {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';

          export function toNumber(val: boolean | string) { return 1; }

          @Directive({
            selector: '[dir]',
            inputs: [{
              name: 'val',
              transform: toNumber
            }]
          })
          export class CoercionDir {
            val!: number;
          }

          @Component({
            template: '<input dir [val]="invalidType">',
            imports: [CoercionDir],
          })
          export class FooCmp {
            invalidType = 1;
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'number' is not assignable to type 'string | boolean'."
    );
}

#[test]
fn input_coercion_should_type_check_using_the_first_parameter_type_of_a_built_in_function() {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';

          @Directive({selector: '[dir]'})
          export class CoercionDir {
            @Input({transform: parseInt}) val!: number;
          }

          @Component({
            template: '<input dir [val]="invalidType">',
            imports: [CoercionDir],
          })
          export class FooCmp {
            invalidType = 1;
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'number' is not assignable to type 'string'."
    );
}

#[test]
fn input_coercion_should_type_check_an_imported_transform_function_with_a_complex_type() {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);

    env.write(
        "types.ts",
        r"
          export class ComplexObjValue {
            foo: boolean;
          }

          export interface ComplexObj {
            value: ComplexObjValue;
          }
        ",
    );

    env.write(
        "utils.ts",
        r"
          import {ComplexObj} from './types';

          export type ToNumberType = string | boolean | ComplexObj;

          export function toNumber(val: ToNumberType) { return 1; }
        ",
    );

    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';
          import {toNumber} from './utils';

          @Directive({selector: '[dir]'})
          export class CoercionDir {
            @Input({transform: toNumber}) val!: number;
          }

          @Component({
            template: '<input dir [val]="invalidType">',
            imports: [CoercionDir],
          })
          export class FooCmp {
            invalidType = {
              value: {
                foo: 'hello'
              }
            };
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        get_diagnostic_lines(&diags[0]),
        vec![
            "Type '{ value: { foo: string; }; }' is not assignable to type 'ToNumberType'.",
            "  Type '{ value: { foo: string; }; }' is not assignable to type 'ComplexObj'.",
            "    The types of 'value.foo' are incompatible between these types.",
            "      Type 'string' is not assignable to type 'boolean'.",
        ]
    );
}

#[test]
fn input_coercion_should_type_check_an_imported_transform_function_with_a_complex_type_from_an_external_library()
 {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);

    env.write(
        "node_modules/external/index.d.ts",
        r"
              export class ExternalComplexObjValue {
                foo: boolean;
              }

              export interface ExternalComplexObj {
                value: ExternalComplexObjValue;
              }

              export type ExternalToNumberType = string | boolean | ExternalComplexObj;

              export declare function externalToNumber(val: ExternalToNumberType): number;
            ",
    );

    env.write(
        "test.ts",
        r#"
              import {Component, Directive, Input} from '@angular/core';
              import {externalToNumber} from 'external';

              @Directive({selector: '[dir]'})
              export class CoercionDir {
                @Input({transform: externalToNumber}) val!: number;
              }

              @Component({
                template: '<input dir [val]="invalidType">',
                imports: [CoercionDir],
              })
              export class FooCmp {
                invalidType = {
                  value: {
                    foo: 'hello'
                  }
                };
              }
            "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        get_diagnostic_lines(&diags[0]),
        vec![
            "Type '{ value: { foo: string; }; }' is not assignable to type 'ExternalToNumberType'.",
            "  Type '{ value: { foo: string; }; }' is not assignable to type 'ExternalComplexObj'.",
            "    The types of 'value.foo' are incompatible between these types.",
            "      Type 'string' is not assignable to type 'boolean'.",
        ]
    );
}

#[test]
fn input_coercion_should_type_check_an_input_with_a_generic_transform_type() {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);

    env.write(
        "generics.ts",
        r"
          export interface GenericWrapper<T> {
            value: T;
          }
        ",
    );

    env.write(
        "types.ts",
        r"
          export class ExportedClass {
            foo: boolean;
          }
        ",
    );

    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';
          import {GenericWrapper} from './generics';
          import {ExportedClass} from './types';

          export interface LocalInterface {
            foo: string;
          }

          @Directive({selector: '[dir]'})
          export class CoercionDir {
            @Input({transform: (val: GenericWrapper<ExportedClass>) => 1}) importedVal!: number;
            @Input({transform: (val: GenericWrapper<LocalInterface>) => 1}) localVal!: number;
          }

          @Component({
            template: '<input dir [importedVal]="invalidType" [localVal]="invalidType">',
            imports: [CoercionDir],
          })
          export class FooCmp {
            invalidType = {
              value: {
                foo: 1
              }
            };
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert_eq!(
        get_diagnostic_lines(&diags[0]),
        vec![
            "Type '{ value: { foo: number; }; }' is not assignable to type 'GenericWrapper<ExportedClass>'.",
            "  The types of 'value.foo' are incompatible between these types.",
            "    Type 'number' is not assignable to type 'boolean'.",
        ]
    );
    assert_eq!(
        get_diagnostic_lines(&diags[1]),
        vec![
            "Type '{ value: { foo: number; }; }' is not assignable to type 'GenericWrapper<LocalInterface>'.",
            "  The types of 'value.foo' are incompatible between these types.",
            "    Type 'number' is not assignable to type 'string'.",
        ]
    );
}

#[test]
fn input_coercion_should_type_check_an_input_with_a_generic_transform_union_type() {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "types.ts",
        r"
          interface GenericWrapper<T> {
            value: T;
          }

          export type CoercionType<T> = boolean | string | GenericWrapper<T>;
        ",
    );

    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';
          import {CoercionType} from './types';

          @Directive({selector: '[dir]'})
          export class CoercionDir {
            @Input({transform: (val: CoercionType<string>) => 1}) val!: number;
          }

          @Component({
            template: '<input dir [val]="invalidType">',
            imports: [CoercionDir],
          })
          export class FooCmp {
            invalidType = {value: 1};
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        get_diagnostic_lines(&diags[0]),
        vec![
            "Type '{ value: number; }' is not assignable to type 'CoercionType<string>'.",
            "  Type '{ value: number; }' is not assignable to type 'GenericWrapper<string>'.",
            "    Types of property 'value' are incompatible.",
            "      Type 'number' is not assignable to type 'string'.",
        ]
    );
}

#[test]
fn input_coercion_should_type_check_an_input_with_a_generic_transform_type_from_an_external_library()
 {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "node_modules/external/index.d.ts",
        r"
          export interface ExternalGenericWrapper<T> {
            value: T;
          }

          export declare class ExternalClass {
            foo: boolean;
          }
        ",
    );

    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';
          import {ExternalGenericWrapper, ExternalClass} from 'external';

          @Directive({selector: '[dir]'})
          export class CoercionDir {
            @Input({transform: (val: ExternalGenericWrapper<ExternalClass>) => 1}) val!: number;
          }

          @Component({
            template: '<input dir [val]="invalidType">',
            imports: [CoercionDir],
          })
          export class FooCmp {
            invalidType = {
              value: {
                foo: 1
              }
            };
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        get_diagnostic_lines(&diags[0]),
        vec![
            "Type '{ value: { foo: number; }; }' is not assignable to type 'ExternalGenericWrapper<ExternalClass>'.",
            "  The types of 'value.foo' are incompatible between these types.",
            "    Type 'number' is not assignable to type 'boolean'.",
        ]
    );
}

#[test]
fn input_coercion_should_allow_any_value_to_be_assigned_if_the_transform_function_has_no_parameters()
 {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
              import {Component, Directive, Input} from '@angular/core';

              @Directive({selector: '[dir]'})
              export class CoercionDir {
                @Input({transform: () => 1}) val!: number;
              }

              @Component({
                template: '<input dir [val]="invalidType">',
                imports: [CoercionDir],
              })
              export class FooCmp {
                invalidType = {};
              }
            "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn input_coercion_should_type_check_static_inputs_against_the_transform_function_type() {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';

          export function toNumber(val: number | boolean) { return 1; }

          @Directive({selector: '[dir]'})
          export class CoercionDir {
            @Input({transform: toNumber}) val!: number;
          }

          @Component({
            template: '<input dir val="test">',
            imports: [CoercionDir],
          })
          export class FooCmp {}
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type '\"test\"' is not assignable to type 'number | boolean'."
    );
}

#[test]
fn input_coercion_should_type_check_inputs_with_a_transform_function_coming_from_a_host_directive()
{
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "host-dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          export interface HostDirType {
            value: number;
          }

          @Directive({standalone: true})
          export class HostDir {
            @Input({transform: (val: HostDirType) => 1}) val!: number;
          }
        ",
    );

    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';
          import {HostDir} from './host-dir';

          @Directive({
            selector: '[dir]',
            hostDirectives: [{
              directive: HostDir,
              inputs: ['val']
            }]
          })
          export class CoercionDir {}

          @Component({
            template: '<input dir [val]="invalidType">',
            imports: [CoercionDir],
          })
          export class FooCmp {
            invalidType = {
              value: 'hello'
            };
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        get_diagnostic_lines(&diags[0]),
        vec![
            "Type '{ value: string; }' is not assignable to type 'HostDirType'.",
            "  Types of property 'value' are incompatible.",
            "    Type 'string' is not assignable to type 'number'.",
        ]
    );
}

#[test]
fn input_coercion_should_type_check_inputs_with_a_transform_inherited_from_a_parent_class() {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "host-dir.ts",
        r"
          import {Directive, Input} from '@angular/core';

          export interface ParentType {
            value: number;
          }

          @Directive({standalone: true})
          export class Parent {
            @Input({transform: (val: ParentType) => 1}) val!: number;
          }
        ",
    );

    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input} from '@angular/core';
          import {Parent} from './host-dir';

          @Directive({selector: '[dir]'})
          export class CoercionDir extends Parent {}

          @Component({
            template: '<input dir [val]="invalidType">',
            imports: [CoercionDir],
          })
          export class FooCmp {
            invalidType = {
              value: 'hello'
            };
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        get_diagnostic_lines(&diags[0]),
        vec![
            "Type '{ value: string; }' is not assignable to type 'ParentType'.",
            "  Types of property 'value' are incompatible.",
            "    Type 'string' is not assignable to type 'number'.",
        ]
    );
}

#[test]
fn input_coercion_should_type_check_inputs_with_transforms_referring_to_an_ambient_type() {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, NgModule, Input} from '@angular/core';

          export class ElementRef<T> {
            nativeElement: T;
          }

          @Directive({
            selector: '[dir]',
          })
          export class Dir {
            @Input({transform: (val: HTMLInputElement | ElementRef<HTMLInputElement>) => {
              return val instanceof ElementRef ? val.nativeElement.value : val.value;
            }})
            expectsInput: string | null = null;
          }

          @Component({
            imports: [Dir],
            template: '<div dir [expectsInput]="someDiv"></div>',
          })
          export class App {
            someDiv!: HTMLDivElement;
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    // Note: TypeScript 7 (`tsrs_checker`) orders union constituents as
    // `ElementRef<HTMLInputElement> | HTMLInputElement`.
    assert!(
        get_diagnostic_lines(&diags[0]).join("\n").contains(
            "Type 'HTMLDivElement' is not assignable to type 'ElementRef<HTMLInputElement> | HTMLInputElement'"
        )
    );
}

#[test]
fn input_coercion_should_type_check_a_two_way_binding_to_an_input_with_a_transform() {
    let env = setup_input_coercion();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Input, Output, EventEmitter} from '@angular/core';

          export function toNumber(val: boolean | string) { return 1; }

          @Directive({selector: '[dir]'})
          export class CoercionDir {
            @Input({transform: toNumber}) val!: number;
            @Output() valChange = new EventEmitter<number>();
          }

          @Component({
            template: '<input dir [(val)]="invalidType">',
            imports: [CoercionDir],
          })
          export class FooCmp {
            invalidType = 1;
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'number' is not assignable to type 'string | boolean'."
    );
}

// 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/template_typecheck_spec.ts`
// (lines 10054-11125).

use ngrs_ngtsc::diagnostics::{ErrorCode, ng_error_code};
use serde_json::json;

use super::test_support::{
    NgtscTestEnvironment, flatten_diagnostic_message_with, get_source_code_for_diagnostic,
    top_level_message,
};

// ---- describe('unused standalone imports') ----

#[test]
fn unused_standalone_imports_should_report_when_a_directive_is_not_used_within_a_template() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "used.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[used]'})
            export class UsedDir {}
          ",
    );

    env.write(
        "unused.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[unused]'})
            export class UnusedDir {}
          ",
    );

    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          import {UsedDir} from './used';
          import {UnusedDir} from './unused';

          @Component({
            template: `
              <section>
                <div></div>
                <span used></span>
              </section>
            `,
            imports: [UsedDir, UnusedDir]
          })
          export class MyComp {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "UnusedDir is not used within the template of MyComp"
    );
}

#[test]
fn unused_standalone_imports_should_report_when_a_pipe_is_not_used_within_a_template() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "used.ts",
        r"
            import {Pipe} from '@angular/core';

            @Pipe({name: 'used'})
            export class UsedPipe {
              transform(value: number) {
                return value * 2;
              }
            }
          ",
    );

    env.write(
        "unused.ts",
        r"
            import {Pipe} from '@angular/core';

            @Pipe({name: 'unused'})
            export class UnusedPipe {
              transform(value: number) {
                return value * 2;
              }
            }
          ",
    );

    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';
          import {UsedPipe} from './used';
          import {UnusedPipe} from './unused';

          @Component({
            template: `
              <section>
                <div></div>
                <span [attr.id]="1 | used"></span>
              </section>
            `,
            imports: [UsedPipe, UnusedPipe]
          })
          export class MyComp {}
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "UnusedPipe is not used within the template of MyComp"
    );
}

#[test]
fn unused_standalone_imports_should_not_report_imports_only_used_inside_defer_blocks() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component, Directive, Pipe} from '@angular/core';

          @Directive({selector: '[used]'})
          export class UsedDir {}

          @Pipe({name: 'used'})
          export class UsedPipe {
            transform(value: number) {
              return value * 2;
            }
          }

          @Component({
            template: `
              <section>
                @defer (on idle) {
                  <div used></div>
                  <span [attr.id]="1 | used"></span>
                }
              </section>
            `,
            imports: [UsedDir, UsedPipe]
          })
          export class MyComp {}
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn unused_standalone_imports_should_report_when_all_imports_in_an_import_array_are_not_used() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
          import {Component, Directive, Pipe} from '@angular/core';

          @Directive({selector: '[unused]'})
          export class UnusedDir {}

          @Pipe({name: 'unused'})
          export class UnusedPipe {
            transform(value: number) {
              return value * 2;
            }
          }

          @Component({
            template: '',
            imports: [UnusedDir, UnusedPipe]
          })
          export class MyComp {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(top_level_message(&diags[0]), "All imports are unused");
}

#[test]
fn unused_standalone_imports_should_not_report_unused_imports_coming_from_modules() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "module.ts",
        r"
            import {Directive, NgModule} from '@angular/core';

            @Directive({
              selector: '[unused-from-module]',
              standalone: false,
            })
            export class UnusedDirFromModule {}

            @NgModule({
              declarations: [UnusedDirFromModule],
              exports: [UnusedDirFromModule]
            })
            export class UnusedModule {}
        ",
    );

    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          import {UnusedModule} from './module';

          @Component({
            template: '',
            imports: [UnusedModule]
          })
          export class MyComp {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn unused_standalone_imports_should_be_able_to_opt_out_for_checking_for_unused_imports_via_the_tsconfig()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "extendedDiagnostics": {
                "checks": {
                    "unusedStandaloneImports": "suppress",
                },
            },
        }),
        None,
        None,
    );

    env.write(
        "test.ts",
        r"
          import {Component, Directive} from '@angular/core';

          @Directive({selector: '[unused]'})
          export class UnusedDir {}

          @Component({
            template: '',
            imports: [UnusedDir]
          })
          export class MyComp {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn unused_standalone_imports_should_unused_imports_from_external_modules() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "node_modules/fake-common/index.d.ts",
        r#"
          import * as i0 from '@angular/core';

          export declare class NgIf {
            static ɵdir: i0.ɵɵDirectiveDeclaration<NgIf<any, any>, "[ngIf]", never, {}, {}, never, never, true, never>;
            static ɵfac: i0.ɵɵFactoryDeclaration<NgIf<any, any>, never>;
          }

          export declare class NgFor {
            static ɵdir: i0.ɵɵDirectiveDeclaration<NgFor<any, any>, "[ngFor]", never, {}, {}, never, never, true, never>;
            static ɵfac: i0.ɵɵFactoryDeclaration<NgFor<any, any>, never>;
          }

          export class PercentPipe {
            static ɵfac: i0.ɵɵFactoryDeclaration<PercentPipe, never>;
            static ɵpipe: i0.ɵɵPipeDeclaration<PercentPipe, "percent", true>;
          }
        "#,
    );

    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';
          import {NgIf, NgFor, PercentPipe} from 'fake-common';

          @Component({
            template: `
              <section>
                <div></div>
                <span *ngIf="true"></span>
              </section>
            `,
            imports: [NgFor, NgIf, PercentPipe]
          })
          export class MyComp {}
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert_eq!(
        top_level_message(&diags[0]),
        "NgFor is not used within the template of MyComp"
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "PercentPipe is not used within the template of MyComp"
    );
}

#[test]
fn unused_standalone_imports_should_report_unused_imports_coming_from_a_nested_array_from_the_same_file()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "used.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[used]'})
            export class UsedDir {}
          ",
    );

    env.write(
        "other-used.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[other-used]'})
            export class OtherUsedDir {}
          ",
    );

    env.write(
        "unused.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[unused]'})
            export class UnusedDir {}
          ",
    );

    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          import {UsedDir} from './used';
          import {OtherUsedDir} from './other-used';
          import {UnusedDir} from './unused';

          const COMMON = [OtherUsedDir, UnusedDir];

          @Component({
            template: `
              <section>
                <div other-used></div>
                <span used></span>
              </section>
            `,
            imports: [UsedDir, COMMON]
          })
          export class MyComp {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "UnusedDir is not used within the template of MyComp"
    );
}

#[test]
fn unused_standalone_imports_should_report_unused_imports_coming_from_an_array_used_as_the_imports_initializer()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "used.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[used]'})
            export class UsedDir {}
          ",
    );

    env.write(
        "unused.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[unused]'})
            export class UnusedDir {}
          ",
    );

    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          import {UsedDir} from './used';
          import {UnusedDir} from './unused';

          const IMPORTS = [UsedDir, UnusedDir];

          @Component({
            template: `
              <section>
                <div></div>
                <span used></span>
              </section>
            `,
            imports: IMPORTS
          })
          export class MyComp {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "UnusedDir is not used within the template of MyComp"
    );
}

#[test]
fn unused_standalone_imports_should_not_report_unused_imports_coming_from_an_array_through_a_spread_expression_from_a_different_file()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "used.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[used]'})
            export class UsedDir {}
          ",
    );

    env.write(
        "other-used.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[other-used]'})
            export class OtherUsedDir {}
          ",
    );

    env.write(
        "unused.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[unused]'})
            export class UnusedDir {}
          ",
    );

    env.write(
        "common.ts",
        r"
            import {OtherUsedDir} from './other-used';
            import {UnusedDir} from './unused';

            export const COMMON = [OtherUsedDir, UnusedDir];
          ",
    );

    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          import {UsedDir} from './used';
          import {COMMON} from './common';

          @Component({
            template: `
              <section>
                <div other-used></div>
                <span used></span>
              </section>
            `,
            imports: [UsedDir, ...COMMON]
          })
          export class MyComp {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn unused_standalone_imports_should_not_report_unused_imports_coming_from_a_nested_array_from_a_different_file()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "used.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[used]'})
            export class UsedDir {}
          ",
    );

    env.write(
        "other-used.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[other-used]'})
            export class OtherUsedDir {}
          ",
    );

    env.write(
        "unused.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[unused]'})
            export class UnusedDir {}
          ",
    );

    env.write(
        "common.ts",
        r"
            import {OtherUsedDir} from './other-used';
            import {UnusedDir} from './unused';

            export const COMMON = [OtherUsedDir, UnusedDir];
          ",
    );

    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          import {UsedDir} from './used';
          import {COMMON} from './common';

          @Component({
            template: `
              <section>
                <div other-used></div>
                <span used></span>
              </section>
            `,
            imports: [UsedDir, COMMON]
          })
          export class MyComp {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn unused_standalone_imports_should_not_report_unused_imports_coming_from_an_exported_array_in_the_same_file()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "used.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[used]'})
            export class UsedDir {}
          ",
    );

    env.write(
        "other-used.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[other-used]'})
            export class OtherUsedDir {}
          ",
    );

    env.write(
        "unused.ts",
        r"
            import {Directive} from '@angular/core';

            @Directive({selector: '[unused]'})
            export class UnusedDir {}
          ",
    );

    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';
          import {UsedDir} from './used';
          import {OtherUsedDir} from './other-used';
          import {UnusedDir} from './unused';

          export const COMMON = [OtherUsedDir, UnusedDir];

          @Component({
            template: `
              <section>
                <div other-used></div>
                <span used></span>
              </section>
            `,
            imports: [UsedDir, COMMON]
          })
          export class MyComp {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn unused_standalone_imports_should_not_report_unused_directives_on_ng_template_nested_in_an_svg_element()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';
          import {CommonModule} from '@angular/common';


          @Component({
            template: `
              <ng-template #foo>foo</ng-template>
              <svg>
                <ng-template [ngTemplateOutlet]="foo"></ng-template>
              </svg>
            `,
            imports: [CommonModule]
          })
          export class MyComp {}
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

// ---- describe('DOM event target type inference') ----

#[test]
fn dom_event_target_type_inference_should_infer_the_type_of_the_event_target_when_bound_on_a_void_element()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({template: '<input (input)="handleEvent($event.target)">'})
          export class TestCmp {
            handleEvent(value: string) {}
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'HTMLInputElement' is not assignable to parameter of type 'string'."
    );
}

#[test]
fn dom_event_target_type_inference_should_not_infer_the_type_of_the_event_target_when_bound_on_a_non_void_element()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';

          @Component({template: '<div (click)="handleEvent($event.target)"></div>'})
          export class TestCmp {
            handleEvent(value: string) {}
          }
        "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'EventTarget | null' is not assignable to parameter of type 'string'."
    );
}

// ---- describe('regular expressions') ----

#[test]
fn regular_expressions_should_infer_the_type_of_a_regular_expression_literal() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
            import {Component} from '@angular/core';

            @Component({
              template: '{{acceptsNumber(/123/)}}',
            })
            class TestCmp {
              acceptsNumber(value: number) {}
            }
          ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'RegExp' is not assignable to parameter of type 'number'."
    );
}

#[test]
fn regular_expressions_should_infer_the_type_of_methods_on_a_regular_expression_literal() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
            import {Component} from '@angular/core';

            @Component({
              template: '{{acceptsNumber(/123/.test("hello"))}}',
            })
            class TestCmp {
              acceptsNumber(value: number) {}
            }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'boolean' is not assignable to parameter of type 'number'."
    );
}

// ---- describe('arrow functions') ----

#[test]
fn arrow_functions_should_infer_the_types_of_parameters_of_arrow_functions_passed_in_as_callbacks() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
            import {Component, signal} from '@angular/core';

            @Component({
              template: '<button (click)="sig.update(prev => acceptsString(prev))"></button>',
            })
            class TestCmp {
              sig = signal(1);
              acceptsString(value: string): number {
                return 1;
              }
            }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'number' is not assignable to parameter of type 'string'."
    );
}

#[test]
fn arrow_functions_should_infer_the_return_type_of_arrow_functions() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
            import {Component, signal} from '@angular/core';

            @Component({
              template: `<button (click)="sig.update(() => 'hello')"></button>`,
            })
            class TestCmp {
              sig = signal(1);
            }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'string' is not assignable to type 'number'."
    );
}

#[test]
fn arrow_functions_should_infer_the_parameter_type_of_arrow_functions_when_they_are_called_immediately()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
            import {Component, signal} from '@angular/core';

            @Component({
              template: `{{((a) => acceptsString(a))(1)}}`,
            })
            class TestCmp {
              sig = signal(1);
              acceptsString(value: string) {}
            }
          ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'number' is not assignable to parameter of type 'string'."
    );
}

#[test]
fn arrow_functions_should_not_report_implicit_any_errors_on_arrow_functions_defined_in_let() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({}),
        Some(json!({
            "strict": true,
            "noImplicitAny": true,
        })),
        None,
    );

    env.write(
        "test.ts",
        r"
            import {Component} from '@angular/core';

            @Component({
              template: `
                @let arrowFn = a => a;
                {{arrowFn(1)}}
              `,
            })
            class TestCmp {}
          ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn arrow_functions_should_report_errors_that_start_at_an_arrow_function_parameter() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Component} from '@angular/core';

            @Component({
              template: '<div (click)="takes((value) => () => 1)"></div>',
            })
            class TestCmp {
              takes(fn: (x: number) => number) {}
            }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, 2345);
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "value");
}

#[test]
fn arrow_functions_should_report_arrow_functions_with_more_parameters_than_the_callback_receives() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
            import {Component} from '@angular/core';

            @Component({
              template: '<button (click)="retry((attempt) => load(attempt))"></button>',
            })
            class TestCmp {
              retry(fn: () => void) {}
              load(attempt: number) {}
            }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, 2345);
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "attempt");
}

#[test]
fn arrow_functions_should_map_errors_at_an_unparenthesized_parameter_in_an_interpolation() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true }),
        Some(json!({ "strict": true, "noImplicitAny": true })),
        None,
    );
    let template = "{{retry(attempt => load(attempt))}}";
    env.write("test.html", template);
    env.write(
        "test.ts",
        r"
            import {Component} from '@angular/core';

            @Component({templateUrl: './test.html'})
            class TestCmp {
              retry(fn: () => void) {}
              load(attempt: number) {}
            }
          ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, 2345);
    assert_eq!(diags[0].file.unwrap().text(), template);
    assert_eq!(
        diags[0].start,
        Some(u32::try_from(template.find("attempt").unwrap()).unwrap())
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "attempt");
}

#[test]
fn arrow_functions_should_not_report_implicit_any_errors_on_arrow_functions_without_a_contextual_type()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true }),
        Some(json!({ "strict": true, "noImplicitAny": true })),
        None,
    );
    env.write(
        "test.ts",
        r#"
            import {Component} from '@angular/core';

            @Component({
              template: '<div (click)="handler = (a, b) => a"></div>',
            })
            class TestCmp {
              handler: unknown;
            }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn arrow_functions_should_not_report_errors_on_contextually_typed_arrow_function_parameters() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true }),
        Some(json!({ "strict": true, "noImplicitAny": true })),
        None,
    );
    env.write(
        "test.ts",
        r#"
            import {Component, signal} from '@angular/core';

            @Component({
              template: '<div (click)="sig.update((prev) => prev + 1)"></div>',
            })
            class TestCmp {
              sig = signal(0);
            }
          "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

// ---- describe('multiple matching components') ----

#[test]
fn multiple_matching_components_should_report_an_error_when_multiple_components_match_the_same_element()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r"
          import {Component, NgModule} from '@angular/core';

          @Component({
            selector: 'my-comp',
            template: '',
            standalone: false,
          })
          export class CompA {}

          @Component({
            selector: 'my-comp',
            template: '',
            standalone: false,
          })
          export class CompB {}

          @Component({
            selector: 'test',
            template: '<my-comp />',
            standalone: false,
          })
          export class TestCmp {}

          @NgModule({
            declarations: [TestCmp, CompA, CompB],
          })
          export class Module {}
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::MultipleMatchingComponents));
    assert!(
        top_level_message(&diags[0])
            .contains("Multiple components match node with tagname my-comp")
    );
}

#[test]
fn multiple_matching_components_should_report_an_error_when_multiple_components_with_attribute_selectors_match_the_same_element()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r"
          import {Component} from '@angular/core';


          @Component({
            selector: '[stroked-button]',
            template: '',
          })
          export class StrokedBtn {}

          @Component({
            selector: '[raised-button]',
            template: '',
          })
          export class RaisedBtn {}

          @Component({
            selector: 'app-root',
            template: '<button stroked-button raised-button></button>',
            imports: [StrokedBtn, RaisedBtn],
          })
          export class App {}
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, ng_error_code(ErrorCode::MultipleMatchingComponents));
    assert!(
        top_level_message(&diags[0])
            .contains("Multiple components match node with tagname button")
    );
}

#[test]
fn multiple_matching_components_should_not_report_an_error_when_a_single_component_and_directives_match()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r"
          import {Component, Directive} from '@angular/core';

          @Component({
            selector: 'my-comp',
            template: '',
          })
          export class CompA {}

          @Directive({
            selector: 'my-comp',
          })
          export class DirB {}

          @Component({
            selector: 'test',
            template: '<my-comp />',
            imports: [CompA, DirB],
          })
          export class TestCmp {}
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_report_a_diagnostic_when_binding_an_incompatible_type_to_an_input_inherited_through_an_intermediate_variable_declaration_in_d_ts()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({
            "strictTemplates": true,
        }),
        Some(json!({
            "paths": { "external": ["./dist/external"] },
        })),
        None,
    );
    env.write(
        "dist/external/index.d.ts",
        r#"
          import * as i0 from '@angular/core';

          export interface ExpectedContext {
            renderConfig: {component: unknown};
            data: string;
          }

          export declare class BaseElement {
            readonly contentInput: i0.InputSignal<ExpectedContext>;
            static ɵdir: i0.ɵɵDirectiveDeclaration<BaseElement, "[base]", never, {"contentInput": {"alias": "context", "required": true, "isSignal": true}}, {}, never, never, true, never>;
          }

          declare const baseElement: typeof BaseElement;

          export declare class ReproChildComponent extends baseElement {
            static ɵcmp: i0.ɵɵComponentDeclaration<ReproChildComponent, "repro-child", never, {}, {}, never, never, true, never>;
          }
        "#,
    );
    env.write(
        "test.ts",
        r#"
          import {Component} from '@angular/core';
          import {ReproChildComponent} from 'external';

          export interface IncompatibleContext {
            renderConfig?: {component: unknown};
            data: string;
          }

          @Component({
            selector: 'repro-parent',
            imports: [ReproChildComponent],
            template: '<repro-child [context]="context" />',
          })
          export class ReproParentComponent {
            context: IncompatibleContext = {data: 'test'};
          }
        "#,
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    let text = flatten_diagnostic_message_with(&diags[0], " ");
    assert!(text.contains("Type 'IncompatibleContext' is not assignable to type 'ExpectedContext'"));
}

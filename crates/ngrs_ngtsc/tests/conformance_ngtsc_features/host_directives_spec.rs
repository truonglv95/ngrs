//! 1:1 Rust port of `_submodules/angular/packages/compiler-cli/test/ngtsc/host_directives_spec.ts` (42 tests).

use serde_json::json;

use crate::test_env::{NgtscTestEnvironment, TestEnvOptions, collapse_ws, extract_message};

fn setup_env() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup(TestEnvOptions::with_fake_common());
    env.tsconfig(json!({}));
    env
}

#[test]
fn should_generate_a_basic_host_directives_definition() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, Component} from '@angular/core';

        @Directive({selector: '[dir-a]'})
        export class DirectiveA {}

        @Directive({selector: '[dir-b]'})
        export class DirectiveB {}

        @Component({
          selector: 'my-comp',
          template: '',
          hostDirectives: [DirectiveA, DirectiveB],
          standalone: false,
        })
        export class MyComp {}
      ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let dts_contents = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        js_contents.contains("ɵɵdefineDirective({ type: DirectiveA"),
        "js:\n{js_contents}"
    );
    assert!(
        js_contents.contains("ɵɵdefineDirective({ type: DirectiveB"),
        "js:\n{js_contents}"
    );
    assert!(
        js_contents.contains("features: [i0.ɵɵHostDirectivesFeature([DirectiveA, DirectiveB])]"),
        "js:\n{js_contents}"
    );
    assert!(
        dts_contents.contains(
            r#"ɵɵComponentDeclaration<MyComp, "my-comp", never, {}, {}, never, never, false, [{ directive: typeof DirectiveA; inputs: {}; outputs: {}; }, { directive: typeof DirectiveB; inputs: {}; outputs: {}; }]>;/*"#
                .trim_end_matches("/*")
        ),
        "dts:\n{dts_contents}"
    );
}

#[test]
fn should_generate_a_host_directives_definition_that_has_inputs_and_outputs() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, Component, Input, Output, EventEmitter} from '@angular/core';

        @Directive({selector: '[dir-a]'})
        export class HostDir {
          @Input() value: number;
          @Input() color: string;
          @Output() opened = new EventEmitter();
          @Output() closed = new EventEmitter();
        }

        @Component({
          selector: 'my-comp',
          template: '',
          hostDirectives: [{
            directive: HostDir,
            inputs: ['value', 'color: colorAlias'],
            outputs: ['opened', 'closed: closedAlias'],
          }],
          standalone: false,
        })
        export class MyComp {}
      ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let dts_contents = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        js_contents.contains("ɵɵdefineDirective({ type: HostDir"),
        "js:\n{js_contents}"
    );
    assert!(
        js_contents.contains(
            r#"features: [i0.ɵɵHostDirectivesFeature([{ directive: HostDir, inputs: ["value", "value", "color", "colorAlias"], outputs: ["opened", "opened", "closed", "closedAlias"] }])]"#
        ),
        "js:\n{js_contents}"
    );
    assert!(
        dts_contents.contains(
            r#"ɵɵComponentDeclaration<MyComp, "my-comp", never, {}, {}, never, never, false, [{ directive: typeof HostDir; inputs: { "value": "value"; "color": "colorAlias"; }; outputs: { "opened": "opened"; "closed": "closedAlias"; }; }]>;/*"#
                .trim_end_matches("/*")
        ),
        "dts:\n{dts_contents}"
    );
}

#[test]
fn should_generate_a_host_directives_definition_that_has_aliased_inputs_and_outputs() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, Component, Input, Output, EventEmitter} from '@angular/core';

        @Directive({selector: '[dir-a]'})
        export class HostDir {
          @Input('valueAlias') value: number;
          @Input('colorAlias') color: string;
          @Output('openedAlias') opened = new EventEmitter();
          @Output('closedAlias') closed = new EventEmitter();
        }

        @Component({
          selector: 'my-comp',
          template: '',
          hostDirectives: [{
            directive: HostDir,
            inputs: ['valueAlias', 'colorAlias: customColorAlias'],
            outputs: ['openedAlias', 'closedAlias: customClosedAlias'],
          }],
          standalone: false,
        })
        export class MyComp {}
      ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let dts_contents = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        js_contents.contains("ɵɵdefineDirective({ type: HostDir"),
        "js:\n{js_contents}"
    );
    assert!(
        js_contents.contains(
            r#"features: [i0.ɵɵHostDirectivesFeature([{ directive: HostDir, inputs: ["valueAlias", "valueAlias", "colorAlias", "customColorAlias"], outputs: ["openedAlias", "openedAlias", "closedAlias", "customClosedAlias"] }])]"#
        ),
        "js:\n{js_contents}"
    );
    assert!(
        dts_contents.contains(
            r#"ɵɵComponentDeclaration<MyComp, "my-comp", never, {}, {}, never, never, false, [{ directive: typeof HostDir; inputs: { "valueAlias": "valueAlias"; "colorAlias": "customColorAlias"; }; outputs: { "openedAlias": "openedAlias"; "closedAlias": "customClosedAlias"; }; }]>;/*"#
                .trim_end_matches("/*")
        ),
        "dts:\n{dts_contents}"
    );
}

#[test]
fn should_generate_host_directives_definitions_for_a_chain_of_host_directives() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, Component} from '@angular/core';

        @Directive({standalone: true})
        export class DirectiveA {
        }

        @Directive({hostDirectives: [DirectiveA]})
        export class DirectiveB {
        }

        @Directive({hostDirectives: [DirectiveB]})
        export class DirectiveC {
        }

        @Component({
          selector: 'my-comp',
          template: '',
          hostDirectives: [DirectiveC],
          standalone: false,
        })
        export class MyComp {
        }
      ",
    );

    env.drive_main();

    let js_contents = env.get_contents("test.js");
    let dts_contents = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        js_contents.contains("ɵɵdefineDirective({ type: DirectiveA });"),
        "js:\n{js_contents}"
    );
    assert!(
        js_contents.contains(
            "ɵɵdefineDirective({ type: DirectiveB, features: [i0.ɵɵHostDirectivesFeature([DirectiveA])] });"
        ),
        "js:\n{js_contents}"
    );
    assert!(
        js_contents.contains(
            "ɵɵdefineDirective({ type: DirectiveC, features: [i0.ɵɵHostDirectivesFeature([DirectiveB])] });"
        ),
        "js:\n{js_contents}"
    );
    assert!(
        js_contents.contains(
            r#"ɵɵdefineComponent({ type: MyComp, selectors: [["my-comp"]], standalone: false, features: [i0.ɵɵHostDirectivesFeature([DirectiveC])]"#
        ),
        "js:\n{js_contents}"
    );

    assert!(
        dts_contents.contains(
            "ɵɵDirectiveDeclaration<DirectiveA, never, never, {}, {}, never, never, true, never>;"
        ),
        "dts:\n{dts_contents}"
    );
    assert!(
        dts_contents.contains(
            "ɵɵDirectiveDeclaration<DirectiveB, never, never, {}, {}, never, never, true, [{ directive: typeof DirectiveA; inputs: {}; outputs: {}; }]>;",
        ),
        "dts:\n{dts_contents}"
    );
    assert!(
        dts_contents.contains(
            "ɵɵDirectiveDeclaration<DirectiveC, never, never, {}, {}, never, never, true, [{ directive: typeof DirectiveB; inputs: {}; outputs: {}; }]>;",
        ),
        "dts:\n{dts_contents}"
    );
    assert!(
        dts_contents.contains(
            r#"ɵɵComponentDeclaration<MyComp, "my-comp", never, {}, {}, never, never, false, [{ directive: typeof DirectiveC; inputs: {}; outputs: {}; }]>;/*"#
                .trim_end_matches("/*")
        ),
        "dts:\n{dts_contents}"
    );
}

#[test]
fn should_generate_a_host_directives_definition_with_forward_references() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, Directive, forwardRef, Input} from '@angular/core';

        @Component({
          selector: 'my-component',
          template: '',
          hostDirectives: [forwardRef(() => DirectiveB)],
          standalone: false,
        })
        export class MyComponent {
        }

        @Directive({
          hostDirectives: [{directive: forwardRef(() => DirectiveA), inputs: ['value']}],
        })
        export class DirectiveB {
        }

        @Directive({})
        export class DirectiveA {
          @Input() value: any;
        }
      ",
    );

    env.drive_main();

    let js_contents = collapse_ws(&env.get_contents("test.js")).replace('\'', "\"");
    let dts_contents = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        js_contents.contains(
            "features: [i0.ɵɵHostDirectivesFeature(function () { return [DirectiveB]; })]"
        ),
        "js:\n{js_contents}"
    );
    assert!(
        js_contents.contains(
            r#"features: [i0.ɵɵHostDirectivesFeature(function () { return [{ directive: DirectiveA, inputs: ["value", "value"] }]; })]"#
        ),
        "js:\n{js_contents}"
    );
    assert!(
        js_contents
            .contains(r#"ɵɵdefineDirective({ type: DirectiveA, inputs: { value: "value" } });"#),
        "js:\n{js_contents}"
    );

    assert!(
        dts_contents.contains(
            r#"ɵɵComponentDeclaration<MyComponent, "my-component", never, {}, {}, never, never, false, [{ directive: typeof DirectiveB; inputs: {}; outputs: {}; }]>;/*"#
                .trim_end_matches("/*")
        ),
        "dts:\n{dts_contents}"
    );
    assert!(
        dts_contents.contains(
            r#"ɵɵDirectiveDeclaration<DirectiveB, never, never, {}, {}, never, never, true, [{ directive: typeof DirectiveA; inputs: { "value": "value"; }; outputs: {}; }]>;/*"#
                .trim_end_matches("/*")
        ),
        "dts:\n{dts_contents}"
    );
    assert!(
        dts_contents.contains(
            r#"ɵɵDirectiveDeclaration<DirectiveA, never, never, { "value": { "alias": "value"; "required": false; }; }, {}, never, never, true, never>;"#
        ),
        "dts:\n{dts_contents}"
    );
}

#[test]
fn should_generate_a_definition_if_the_host_directives_are_imported_from_other_files() {
    let env = setup_env();
    env.write(
        "dir-a.ts",
        r"
        import {Directive} from '@angular/core';

        @Directive({selector: '[dir-a]'})
        export class DirectiveA {}
      ",
    );

    env.write(
        "dir-b.ts",
        r"
        import {Directive, Input, Output, EventEmitter} from '@angular/core';

        @Directive({selector: '[dir-b]'})
        export class DirectiveB {
          @Input() input: any;
          @Output() output = new EventEmitter<any>();
        }
      ",
    );

    env.write(
        "test.ts",
        r"
        import {Component, forwardRef} from '@angular/core';
        import {DirectiveA} from './dir-a';
        import {DirectiveB} from './dir-b';

        @Component({
          selector: 'my-comp',
          template: '',
          hostDirectives: [
            forwardRef(() => DirectiveA),
            {
              directive: forwardRef(() => DirectiveB),
              inputs: ['input: inputAlias'],
              outputs: ['output: outputAlias']
            }
          ],
          standalone: false,
        })
        export class MyComp {}
      ",
    );

    env.drive_main();

    let js_contents = collapse_ws(&env.get_contents("test.js")).replace('\'', "\"");
    let dts_contents = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        js_contents.contains(r#"import { DirectiveA } from "./dir-a""#),
        "js:\n{js_contents}"
    );
    assert!(
        js_contents.contains(r#"import { DirectiveB } from "./dir-b""#),
        "js:\n{js_contents}"
    );
    assert!(
        js_contents.contains(
            r#"features: [i0.ɵɵHostDirectivesFeature(function () { return [DirectiveA, { directive: DirectiveB, inputs: ["input", "inputAlias"], outputs: ["output", "outputAlias"] }]; })]"#
        ) || js_contents.contains(
            r#"features: [i0.ɵɵHostDirectivesFeature(function () { return [i1.DirectiveA, { directive: i2.DirectiveB, inputs: ["input", "inputAlias"], outputs: ["output", "outputAlias"] }]; })]"#
        ),
        "js:\n{js_contents}"
    );

    assert!(
        dts_contents.contains(r#"import * as i1 from "./dir-a";"#),
        "dts:\n{dts_contents}"
    );
    assert!(
        dts_contents.contains(r#"import * as i2 from "./dir-b";"#),
        "dts:\n{dts_contents}"
    );
    assert!(
        dts_contents.contains(
            r#"ɵɵComponentDeclaration<MyComp, "my-comp", never, {}, {}, never, never, false, [{ directive: typeof i1.DirectiveA; inputs: {}; outputs: {}; }, { directive: typeof i2.DirectiveB; inputs: { "input": "inputAlias"; }; outputs: { "output": "outputAlias"; }; }]>;/*"#
                .trim_end_matches("/*")
        ) || dts_contents.contains(
            r#"ɵɵComponentDeclaration<MyComp, "my-comp", never, {}, {}, never, never, false, [{ directive: typeof DirectiveA; inputs: {}; outputs: {}; }, { directive: typeof DirectiveB; inputs: { "input": "inputAlias"; }; outputs: { "output": "outputAlias"; }; }]>;/*"#
                .trim_end_matches("/*")
        ),
        "dts:\n{dts_contents}"
    );
}

#[test]
fn should_generate_a_host_directives_definition_referring_to_external_directives() {
    let env = setup_env();
    env.write(
        "node_modules/external/index.d.ts",
        r#"
        import {ɵɵDirectiveDeclaration} from '@angular/core';

        export declare class ExternalDir {
          static ɵdir: ɵɵDirectiveDeclaration<ExternalDir, '[test]', never,
            {input: "input"}, {output: "output"}, never, never, true, never>;
        }
      "#,
    );

    env.write(
        "test.ts",
        r"
        import {Component, Directive, NgModule} from '@angular/core';
        import {ExternalDir} from 'external';

        @Component({
          template: '',
          hostDirectives: [{directive: ExternalDir, inputs: ['input: inputAlias'], outputs: ['output: outputAlias']}],
          standalone: false,
        })
        export class MyComp {}
      ",
    );

    env.drive_main();
    let js_contents = env.get_contents("test.js");
    let dts_contents = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        js_contents.contains(r#"import * as i1 from "external";"#)
            || js_contents.contains(r#"import { ExternalDir } from "external";"#)
            || js_contents.contains(r#"import { ExternalDir } from 'external';"#),
        "js:\n{js_contents}"
    );
    assert!(
        js_contents.contains(
            r#"features: [i0.ɵɵHostDirectivesFeature([{ directive: ExternalDir, inputs: ["input", "inputAlias"], outputs: ["output", "outputAlias"] }])]"#
        ) || js_contents.contains(
            r#"features: [i0.ɵɵHostDirectivesFeature([{ directive: i1.ExternalDir, inputs: ["input", "inputAlias"], outputs: ["output", "outputAlias"] }])]"#
        ),
        "js:\n{js_contents}"
    );

    assert!(
        dts_contents.contains(r#"import * as i1 from "external";"#),
        "dts:\n{dts_contents}"
    );
    assert!(
        dts_contents.contains(
            r#"ɵɵComponentDeclaration<MyComp, "ng-component", never, {}, {}, never, never, false, [{ directive: typeof i1.ExternalDir; inputs: { "input": "inputAlias"; }; outputs: { "output": "outputAlias"; }; }]>;/*"#
                .trim_end_matches("/*")
        ),
        "dts:\n{dts_contents}"
    );
}

#[test]
fn should_reference_host_directives_by_their_external_name() {
    let env = setup_env();
    env.write(
        "node_modules/external/index.d.ts",
        r"
        import {InternalDir} from './internal';
        export {InternalDir as ExternalDir} from './internal';
      ",
    );

    env.write(
        "node_modules/external/internal.d.ts",
        r"
        import {ɵɵDirectiveDeclaration} from '@angular/core';
        export declare class InternalDir {
          static ɵdir: ɵɵDirectiveDeclaration<InternalDir, '[test]', never, {}, {}, never, never, true, never>;
        }
      ",
    );

    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';
        import {ExternalDir} from 'external';

        @Component({
          template: '',
          hostDirectives: [ExternalDir],
          standalone: false,
        })
        export class MyComp {}
      ",
    );

    env.drive_main();
    let js_contents = env.get_contents("test.js");
    let dts_contents = collapse_ws(&env.get_contents("test.d.ts"));

    assert!(
        js_contents.contains(r#"import * as i1 from "external";"#)
            || js_contents.contains(r#"import { ExternalDir } from "external";"#)
            || js_contents.contains(r#"import { ExternalDir } from 'external';"#),
        "js:\n{js_contents}"
    );
    assert!(
        js_contents.contains("features: [i0.ɵɵHostDirectivesFeature([ExternalDir])]")
            || js_contents.contains("features: [i0.ɵɵHostDirectivesFeature([i1.ExternalDir])]"),
        "js:\n{js_contents}"
    );

    assert!(
        dts_contents.contains(r#"import * as i1 from "external";"#),
        "dts:\n{dts_contents}"
    );
    assert!(
        dts_contents.contains(
            r#"ɵɵComponentDeclaration<MyComp, "ng-component", never, {}, {}, never, never, false, [{ directive: typeof i1.ExternalDir; inputs: {}; outputs: {}; }]>;/*"#
                .trim_end_matches("/*")
        ),
        "dts:\n{dts_contents}"
    );
}

#[test]
fn should_produce_a_template_diagnostic_if_a_required_input_from_a_host_directive_is_missing() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
            import {Directive, Component, Input} from '@angular/core';

            @Directive({standalone: true})
            export class HostDir {
              @Input({alias: 'inputAlias', required: true})
              input: any;
            }

            @Directive({
              selector: '[dir]',
              hostDirectives: [{directive: HostDir, inputs: ['inputAlias: customAlias']}]
            })
            export class Dir {}

            @Component({
              template: '<div dir></div>',
              imports: [Dir]
            })
            class App {}
          ",
    );

    let diags = env.drive_diagnostics();
    let messages: Vec<&str> = diags.iter().map(extract_message).collect();

    assert_eq!(
        messages,
        vec!["Required input 'customAlias' from directive HostDir must be specified."]
    );
}

#[test]
fn should_not_produce_a_template_diagnostic_if_a_required_input_from_a_host_directive_is_bound() {
    let env = setup_env();
    env.write(
        "test.ts",
        r#"
            import {Directive, Component, Input} from '@angular/core';

            @Directive({standalone: true})
            export class HostDir {
              @Input({alias: 'inputAlias', required: true})
              input: any;
            }

            @Directive({
              selector: '[dir]',
              hostDirectives: [{directive: HostDir, inputs: ['inputAlias: customAlias']}]
            })
            export class Dir {}

            @Component({
              template: '<div dir [customAlias]="value"></div>',
              imports: [Dir]
            })
            class App {
              value = 123;
            }
          "#,
    );

    let diags = env.drive_diagnostics();
    let messages: Vec<&str> = diags.iter().map(extract_message).collect();
    assert!(messages.is_empty(), "messages: {messages:#?}");
}

mod deduplication {
    use super::*;

    #[test]
    fn should_expose_original_inputs_if_a_directive_matches_both_as_a_host_directive_and_through_the_template()
     {
        let env = setup_env();
        env.write(
            "test.ts",
            r#"
            import {Directive, Component, Input} from '@angular/core';

            @Directive({selector: '[dir]'})
            export class HostDir {
              @Input() value = 0;
              @Input({alias: 'otherAlias'}) other = false;
            }

            @Directive({
              selector: '[dir]',
              hostDirectives: [{directive: HostDir, inputs: ['value: valueAlias']}]
            })
            export class Dir {}

            @Component({
              selector: 'my-comp',
              template: '<div dir [value]="greeting" [valueAlias]="greeting" [otherAlias]="greeting"></div>',
              imports: [HostDir, Dir]
            })
            export class App {
              greeting = 'hi';
            }
          "#,
        );

        let mut diags: Vec<String> = env
            .drive_diagnostics()
            .into_iter()
            .map(|d| d.flatten_message())
            .collect();
        diags.sort();
        assert_eq!(diags.len(), 3, "diags: {diags:#?}");
        assert!(
            diags[0].starts_with(
                "Can't bind to 'valueAlias' since it isn't a known property of 'div'."
            ),
            "diag[0]: {}",
            diags[0]
        );
        assert_eq!(
            diags[1],
            "Type 'string' is not assignable to type 'boolean'."
        );
        assert_eq!(
            diags[2],
            "Type 'string' is not assignable to type 'number'."
        );
    }

    #[test]
    fn should_expose_original_outputs_if_a_directive_matches_both_as_a_host_directive_and_through_the_template()
     {
        let env = setup_env();
        env.write(
            "test.ts",
            r#"
            import {Directive, Component, Output, EventEmitter} from '@angular/core';

            @Directive({selector: '[dir]'})
            export class HostDir {
              @Output() eventOne = new EventEmitter<number>();
              @Output('twoAlias') eventTwo = new EventEmitter<boolean>();
            }

            @Directive({
              selector: '[dir]',
              hostDirectives: [{directive: HostDir, outputs: ['eventOne: oneAlias']}]
            })
            export class Dir {}

            @Component({
              selector: 'my-comp',
              template: '<div dir (eventOne)="expectsString($event)" (oneAlias)="expectsString($event)" (twoAlias)="expectsString($event)"></div>',
              imports: [HostDir, Dir]
            })
            export class App {
              expectsString(value: string) {}
            }
          "#,
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 3, "diags: {diags:#?}");
        assert_eq!(
            extract_message(&diags[0]),
            "Argument of type 'number' is not assignable to parameter of type 'string'."
        );
        assert_eq!(
            extract_message(&diags[1]),
            "Argument of type 'boolean' is not assignable to parameter of type 'string'."
        );
        assert_eq!(
            extract_message(&diags[2]),
            "Argument of type 'Event' is not assignable to parameter of type 'string'."
        );
    }

    #[test]
    fn should_combine_inputs_configuration_if_host_directive_is_exposed_multiple_times_with_non_conflicting_configurations()
     {
        let env = setup_env();
        env.write(
            "test.ts",
            r#"
            import {Directive, Component, Input} from '@angular/core';

            @Directive()
            export class HostDir {
              @Input() value = 0;
              @Input({alias: 'otherInput'}) other = false;
            }

            @Directive({
              selector: '[dir]',
              hostDirectives: [{directive: HostDir, inputs: ['value']}]
            })
            export class DirOne {}

            @Directive({
              selector: '[dir]',
              hostDirectives: [{directive: HostDir, inputs: ['otherInput: otherAlias']}]
            })
            export class DirTwo {}

            @Component({
              selector: 'my-comp',
              template: '<div dir [value]="greeting" [otherAlias]="greeting"></div>',
              imports: [DirOne, DirTwo]
            })
            export class App {
              greeting = 'hi';
            }
          "#,
        );

        let diagnostics = env.drive_diagnostics();
        assert_eq!(diagnostics.len(), 2, "diagnostics: {diagnostics:#?}");
        assert_eq!(
            extract_message(&diagnostics[0]),
            "Type 'string' is not assignable to type 'number'."
        );
        assert_eq!(
            extract_message(&diagnostics[1]),
            "Type 'string' is not assignable to type 'boolean'."
        );
    }

    #[test]
    fn should_combine_inputs_configuration_if_host_directive_is_exposed_multiple_times_with_identical_configurations()
     {
        let env = setup_env();
        env.write(
            "test.ts",
            r#"
            import {Directive, Component, Input} from '@angular/core';

            @Directive()
            export class HostDir {
              @Input() value = 0;
            }

            @Directive({
              selector: '[dir]',
              hostDirectives: [{directive: HostDir, inputs: ['value']}]
            })
            export class DirOne {}

            @Directive({
              selector: '[dir]',
              hostDirectives: [{directive: HostDir, inputs: ['value']}]
            })
            export class DirTwo {}

            @Component({
              selector: 'my-comp',
              template: '<div dir [value]="greeting"></div>',
              imports: [DirOne, DirTwo]
            })
            export class App {
              greeting = 'hi';
            }
          "#,
        );

        let diagnostics = env.drive_diagnostics();
        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert_eq!(
            extract_message(&diagnostics[0]),
            "Type 'string' is not assignable to type 'number'."
        );
    }

    #[test]
    fn should_combine_output_configuration_if_host_directive_is_exposed_multiple_times_with_non_conflicting_configurations()
     {
        let env = setup_env();
        env.write(
            "test.ts",
            r#"
            import {Directive, Component, Output, EventEmitter} from '@angular/core';

            @Directive()
            export class HostDir {
              @Output() myEvent = new EventEmitter<number>();
              @Output('otherOutput') myOtherEvent = new EventEmitter<boolean>();
            }

            @Directive({
              selector: '[dir]',
              hostDirectives: [{directive: HostDir, outputs: ['myEvent']}]
            })
            export class DirOne {}

            @Directive({
              selector: '[dir]',
              hostDirectives: [{directive: HostDir, outputs: ['otherOutput: otherAlias']}]
            })
            export class DirTwo {}

            @Component({
              selector: 'my-comp',
              template: '<div dir (myEvent)="expectsString($event)" (otherAlias)="expectsString($event)"></div>',
              imports: [DirOne, DirTwo]
            })
            export class App {
              expectsString(value: string) {}
            }
          "#,
        );

        let diagnostics = env.drive_diagnostics();
        assert_eq!(diagnostics.len(), 2, "diagnostics: {diagnostics:#?}");
        assert_eq!(
            extract_message(&diagnostics[0]),
            "Argument of type 'number' is not assignable to parameter of type 'string'."
        );
        assert_eq!(
            extract_message(&diagnostics[1]),
            "Argument of type 'boolean' is not assignable to parameter of type 'string'."
        );
    }

    #[test]
    fn should_combine_outputs_configuration_if_host_directive_is_exposed_multiple_times_with_identical_configurations()
     {
        let env = setup_env();
        env.write(
            "test.ts",
            r#"
            import {Directive, Component, Output, EventEmitter} from '@angular/core';

            @Directive()
            export class HostDir {
              @Output() myEvent = new EventEmitter<number>();
            }

            @Directive({
              selector: '[dir]',
              hostDirectives: [{directive: HostDir, outputs: ['myEvent']}]
            })
            export class DirOne {}

            @Directive({
              selector: '[dir]',
              hostDirectives: [{directive: HostDir, outputs: ['myEvent']}]
            })
            export class DirTwo {}

            @Component({
              selector: 'my-comp',
              template: '<div dir (myEvent)="expectsString($event)"></div>',
              imports: [DirOne, DirTwo]
            })
            export class App {
              expectsString(value: string) {}
            }
          "#,
        );

        let diagnostics = env.drive_diagnostics();
        assert_eq!(diagnostics.len(), 1, "diagnostics: {diagnostics:#?}");
        assert_eq!(
            extract_message(&diagnostics[0]),
            "Argument of type 'number' is not assignable to parameter of type 'string'."
        );
    }
}

mod validations {
    use super::*;

    #[test]
    fn should_produce_a_diagnostic_if_a_host_directive_is_not_standalone() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, Component, NgModule} from '@angular/core';

          @Directive({
            standalone: false
          })
          export class HostDir {}

          @Directive({
            hostDirectives: [HostDir],
            standalone: false,
          })
          export class Dir {}
        ",
        );

        let diags = env.drive_diagnostics();
        let messages: Vec<&str> = diags.iter().map(extract_message).collect();
        assert_eq!(messages, vec!["Host directive HostDir must be standalone"]);
    }

    #[test]
    fn should_produce_a_diagnostic_if_a_host_directive_is_not_a_directive() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, Pipe, Component, NgModule} from '@angular/core';

          @Pipe({name: 'hostDir'})
          export class HostDir {}

          @Directive({
            hostDirectives: [HostDir],
          })
          export class Dir {}
        ",
        );

        let diags = env.drive_diagnostics();
        let messages: Vec<&str> = diags.iter().map(extract_message).collect();
        assert_eq!(
            messages,
            vec!["HostDir must be a standalone directive to be used as a host directive"]
        );
    }

    #[test]
    fn should_produce_a_diagnostic_if_a_host_directive_is_a_component() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, Component, NgModule} from '@angular/core';

          @Component({template: ''})
          export class HostComp {}

          @Directive({
            hostDirectives: [HostComp],
          })
          export class Dir {}
        ",
        );

        let diags = env.drive_diagnostics();
        let messages: Vec<&str> = diags.iter().map(extract_message).collect();
        assert_eq!(
            messages,
            vec!["Host directive HostComp cannot be a component"]
        );
    }

    #[test]
    fn should_produce_a_diagnostic_if_host_directives_is_not_an_array() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';

          @Component({
            template: '',
            // @ts-ignore
            hostDirectives: {}
          })
          export class MyComp {}
        ",
        );

        let diags = env.drive_diagnostics();
        let messages: Vec<&str> = diags.iter().map(extract_message).collect();
        assert!(
            messages.contains(&"hostDirectives must be an array"),
            "messages: {messages:#?}"
        );
    }

    #[test]
    fn should_produce_a_diagnostic_if_a_host_directive_is_not_a_reference() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';

          const hostA = {} as any;

          @Component({
            template: '',
            hostDirectives: [hostA]
          })
          export class MyComp {}
        ",
        );

        let diags = env.drive_diagnostics();
        let messages: Vec<&str> = diags.iter().map(extract_message).collect();
        assert_eq!(messages, vec!["Host directive must be a reference"]);
    }

    #[test]
    fn should_produce_a_diagnostic_if_a_host_directive_is_not_a_reference_to_a_class() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Component} from '@angular/core';

          function hostA() {}

          @Component({
            template: '',
            // @ts-ignore
            hostDirectives: [hostA]
          })
          export class MyComp {}
        ",
        );

        let diags = env.drive_diagnostics();
        let messages: Vec<&str> = diags.iter().map(extract_message).collect();
        assert_eq!(
            messages,
            vec!["Host directive reference must be a class"]
        );
    }

    #[test]
    fn should_only_produce_a_diagnostic_once_in_a_chain_of_directives() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, Component, NgModule} from '@angular/core';

          @Directive({
            selector: '[dir-b]',
            standalone: false,
          })
          export class HostDirB {}

          @Directive({
            selector: '[dir-a]',
            hostDirectives: [HostDirB]
          })
          export class HostDirA {}

          @Component({
            selector: '[dir]',
            template: '',
            hostDirectives: [HostDirA],
            standalone: false,
          })
          export class Host {}
        ",
        );

        let diags = env.drive_diagnostics();
        let messages: Vec<&str> = diags.iter().map(extract_message).collect();
        assert_eq!(messages, vec!["Host directive HostDirB must be standalone"]);
    }

    #[test]
    fn should_produce_a_diagnostic_if_a_host_directive_output_does_not_exist() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, Output, EventEmitter} from '@angular/core';

          @Directive({standalone: true})
          class HostDir {
            @Output() foo = new EventEmitter();
          }

          @Directive({
            selector: '[dir]',
            hostDirectives: [{
              directive: HostDir,
              outputs: ['doesNotExist'],
            }],
            standalone: false,
          })
          class Dir {}
        ",
        );

        let diags = env.drive_diagnostics();
        let messages: Vec<&str> = diags.iter().map(extract_message).collect();
        assert_eq!(
            messages,
            vec!["Directive HostDir does not have an output with a public name of doesNotExist."]
        );
    }

    #[test]
    fn should_produce_a_diagnostic_if_a_host_directive_output_alias_does_not_exist() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, Output, EventEmitter} from '@angular/core';

          @Directive({standalone: true})
          class HostDir {
            @Output('alias') foo = new EventEmitter();
          }

          @Directive({
            selector: '[dir]',
            hostDirectives: [{
              directive: HostDir,
              outputs: ['foo'],
            }],
            standalone: false,
          })
          class Dir {}
        ",
        );

        let diags = env.drive_diagnostics();
        let messages: Vec<&str> = diags.iter().map(extract_message).collect();
        assert_eq!(
            messages,
            vec!["Directive HostDir does not have an output with a public name of foo."]
        );
    }

    #[test]
    fn should_produce_a_diagnostic_if_a_host_directive_input_does_not_exist() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, Input} from '@angular/core';

          @Directive({standalone: true})
          class HostDir {
            @Input() foo: any;
          }

          @Directive({
            selector: '[dir]',
            hostDirectives: [{
              directive: HostDir,
              inputs: ['doesNotExist'],
            }],
            standalone: false,
          })
          class Dir {}
        ",
        );

        let diags = env.drive_diagnostics();
        let messages: Vec<&str> = diags.iter().map(extract_message).collect();
        assert_eq!(
            messages,
            vec!["Directive HostDir does not have an input with a public name of doesNotExist."]
        );
    }

    #[test]
    fn should_produce_a_diagnostic_if_a_host_directive_input_alias_does_not_exist() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, Input} from '@angular/core';

          @Directive({standalone: true})
          class HostDir {
            @Input('alias') foo: any;
          }

          @Directive({
            selector: '[dir]',
            hostDirectives: [{directive: HostDir, inputs: ['foo']}],
            standalone: false,
          })
          class Dir {}
        ",
        );

        let diags = env.drive_diagnostics();
        let messages: Vec<&str> = diags.iter().map(extract_message).collect();
        assert_eq!(
            messages,
            vec!["Directive HostDir does not have an input with a public name of foo."]
        );
    }

    #[test]
    fn should_produce_a_diagnostic_if_a_host_directive_tries_to_alias_to_an_existing_input() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, Input} from '@angular/core';

          @Directive({selector: '[host-dir]'})
          class HostDir {
            @Input('colorAlias') color?: string;
            @Input() buttonColor?: string;
          }

          @Directive({
            selector: '[dir]',
            hostDirectives: [{directive: HostDir, inputs: ['colorAlias: buttonColor']}],
            standalone: false,
          })
          class Dir {}
        ",
        );

        let diags = env.drive_diagnostics();
        let messages: Vec<&str> = diags.iter().map(extract_message).collect();
        assert_eq!(
            messages,
            vec![
                "Cannot alias input colorAlias of host directive HostDir to buttonColor, because it already has a different input with the same public name."
            ]
        );
    }

    #[test]
    fn should_produce_a_diagnostic_if_a_host_directive_tries_to_alias_to_an_existing_input_alias() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
            import {Directive, Input} from '@angular/core';

            @Directive({selector: '[host-dir]'})
            class HostDir {
              @Input('colorAlias') color?: string;
              @Input('buttonColorAlias') buttonColor?: string;
            }

            @Directive({
              selector: '[dir]',
              hostDirectives: [{directive: HostDir, inputs: ['colorAlias: buttonColorAlias']}]
            })
            class Dir {}
          ",
        );

        let diags = env.drive_diagnostics();
        let messages: Vec<&str> = diags.iter().map(extract_message).collect();
        assert_eq!(
            messages,
            vec![
                "Cannot alias input colorAlias of host directive HostDir to buttonColorAlias, because it already has a different input with the same public name."
            ]
        );
    }

    #[test]
    fn should_not_produce_a_diagnostic_if_a_host_directive_input_aliases_to_the_same_name() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, Input} from '@angular/core';

          @Directive({selector: '[host-dir]'})
          class HostDir {
            @Input('color') color?: string;
          }

          @Directive({
            selector: '[dir]',
            hostDirectives: [{directive: HostDir, inputs: ['color: buttonColor']}]
          })
          class Dir {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert!(diags.is_empty(), "diags: {diags:#?}");
    }

    #[test]
    fn should_produce_a_diagnostic_if_a_host_directive_tries_to_alias_to_an_existing_output_alias() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, Output, EventEmitter} from '@angular/core';

          @Directive({selector: '[host-dir]'})
          class HostDir {
            @Output('clickedAlias') clicked = new EventEmitter();
            @Output('tappedAlias') tapped = new EventEmitter();
          }

          @Directive({
            selector: '[dir]',
            hostDirectives: [{directive: HostDir, outputs: ['clickedAlias: tappedAlias']}]
          })
          class Dir {}
        ",
        );

        let diags = env.drive_diagnostics();
        let messages: Vec<&str> = diags.iter().map(extract_message).collect();
        assert_eq!(
            messages,
            vec![
                "Cannot alias output clickedAlias of host directive HostDir to tappedAlias, because it already has a different output with the same public name."
            ]
        );
    }

    #[test]
    fn should_not_produce_a_diagnostic_if_a_host_directive_output_aliases_to_the_same_name() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, Output, EventEmitter} from '@angular/core';

          @Directive({selector: '[host-dir]'})
          class HostDir {
            @Output('clicked') clicked = new EventEmitter();
          }

          @Directive({
            selector: '[dir]',
            hostDirectives: [{directive: HostDir, outputs: ['clicked: wasClicked']}]
          })
          class Dir {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert!(diags.is_empty(), "diags: {diags:#?}");
    }

    #[test]
    fn should_produce_a_diagnostic_if_a_required_input_is_not_exposed_on_the_host() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, Component, Input} from '@angular/core';

          @Directive({selector: '[dir-a]'})
          export class HostDir {
            @Input({required: true}) input: any;
          }

          @Component({
            selector: 'my-comp',
            template: '',
            hostDirectives: [HostDir]
          })
          export class MyComp {}
        ",
        );

        let diags = env.drive_diagnostics();
        let messages: Vec<&str> = diags.iter().map(extract_message).collect();
        assert_eq!(
            messages,
            vec!["Required input 'input' from host directive HostDir must be exposed."]
        );
    }

    #[test]
    fn should_use_the_public_name_when_producing_diagnostics_about_missing_required_inputs() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
              import {Directive, Component, Input} from '@angular/core';

              @Directive({selector: '[dir-a]'})
              export class HostDir {
                @Input({required: true, alias: 'inputAlias'}) input: any;
              }

              @Component({
                selector: 'my-comp',
                template: '',
                hostDirectives: [HostDir]
              })
              export class MyComp {}
            ",
        );

        let diags = env.drive_diagnostics();
        let messages: Vec<&str> = diags.iter().map(extract_message).collect();
        assert_eq!(
            messages,
            vec!["Required input 'inputAlias' from host directive HostDir must be exposed."]
        );
    }

    #[test]
    fn should_not_produce_required_input_diagnostic_when_exposed_through_alias() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, Component, Input} from '@angular/core';

          @Directive({selector: '[dir-a]'})
          export class HostDir {
            @Input({required: true, alias: 'inputAlias'}) input: any;
          }

          @Component({
            selector: 'my-comp',
            template: '',
            hostDirectives: [{directive: HostDir, inputs: ['inputAlias']}]
          })
          export class MyComp {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert!(diags.is_empty(), "diags: {diags:#?}");
    }

    #[test]
    fn should_not_produce_required_input_diagnostic_when_exposed_through_alias_to_another_alias() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
              import {Directive, Component, Input} from '@angular/core';

              @Directive({selector: '[dir-a]'})
              export class HostDir {
                @Input({required: true, alias: 'inputAlias'}) input: any;
              }

              @Component({
                selector: 'my-comp',
                template: '',
                hostDirectives: [{directive: HostDir, inputs: ['inputAlias: customAlias']}]
              })
              export class MyComp {}
            ",
        );

        let diags = env.drive_diagnostics();
        assert!(diags.is_empty(), "diags: {diags:#?}");
    }

    #[test]
    fn should_not_produce_a_diagnostic_when_exposing_an_aliased_binding() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, EventEmitter} from '@angular/core';

          @Directive({
            outputs: ['opened: triggerOpened'],
            selector: '[trigger]',
          })
          export class Trigger {
            opened = new EventEmitter();
          }

          @Directive({
            selector: '[host]',
            hostDirectives: [{directive: Trigger, outputs: ['triggerOpened']}]
          })
          export class Host {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 0, "diags: {diags:#?}");
    }

    #[test]
    fn should_not_produce_a_diagnostic_when_exposing_an_inherited_aliased_binding() {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, EventEmitter} from '@angular/core';

          @Directive({standalone: true})
          export abstract class Base {
            opened = new EventEmitter();
          }

          @Directive({
            outputs: ['opened: triggerOpened'],
            selector: '[trigger]',
          })
          export class Trigger extends Base {}

          @Directive({
            selector: '[host]',
            hostDirectives: [{directive: Trigger, outputs: ['triggerOpened: hostOpened']}]
          })
          export class Host {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 0, "diags: {diags:#?}");
    }

    #[test]
    fn should_produce_a_diagnostic_if_an_input_is_exposed_under_multiple_names_in_a_chain_of_host_directives()
     {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, Component, Input} from '@angular/core';

          @Directive()
          class DuplicateHostDir {
            @Input() inp: any;
          }

          @Directive({hostDirectives: [{directive: DuplicateHostDir, inputs: ['inp: alias']}]})
          class HostOne {}

          @Directive({hostDirectives: [HostOne, {directive: DuplicateHostDir, inputs: ['inp']}]})
          class HostTwo {}

          @Directive({
            selector: '[dir]',
            hostDirectives: [HostTwo, {directive: DuplicateHostDir, inputs: ['inp: alias2']}],
          })
          class Dir {}

          @Component({
            template: '<div dir></div>',
            imports: [Dir],
          })
          class App {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert!(
            extract_message(&diags[0]).contains(
                r#"Input declared in DuplicateHostDir.inp is exposed under the following conflicting names: "alias", "inp", "alias2""#
            ),
            "actual: {}",
            extract_message(&diags[0])
        );
    }

    #[test]
    fn should_produce_a_diagnostic_if_an_aliased_input_is_exposed_under_multiple_names_in_a_chain_of_host_directives()
     {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, Component, Input} from '@angular/core';

          @Directive()
          class DuplicateHostDir {
            @Input({alias: 'foo'}) inp: any;
          }

          @Directive({hostDirectives: [{directive: DuplicateHostDir, inputs: ['foo']}]})
          class HostDir {}

          @Directive({
            selector: '[dir]',
            hostDirectives: [HostDir, {directive: DuplicateHostDir, inputs: ['foo: alias']}],
          })
          class Dir {}

          @Component({
            template: '<div dir></div>',
            imports: [Dir],
          })
          class App {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert!(
            extract_message(&diags[0]).contains(
                r#"Input declared in DuplicateHostDir.inp is exposed under the following conflicting names: "foo", "alias""#
            ),
            "actual: {}",
            extract_message(&diags[0])
        );
    }

    #[test]
    fn should_produce_a_diagnostic_if_an_output_is_exposed_under_multiple_names_in_a_chain_of_host_directives()
     {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, Component, Output, EventEmitter} from '@angular/core';

          @Directive()
          class DuplicateHostDir {
            @Output() myEvent = new EventEmitter<void>();
          }

          @Directive({hostDirectives: [{directive: DuplicateHostDir, outputs: ['myEvent']}]})
          class HostDir {}

          @Directive({
            selector: '[dir]',
            hostDirectives: [HostDir, {directive: DuplicateHostDir, outputs: ['myEvent: alias']}],
          })
          class Dir {}

          @Component({
            template: '<div dir></div>',
            imports: [Dir],
          })
          class App {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert!(
            extract_message(&diags[0]).contains(
                r#"Output declared in DuplicateHostDir.myEvent is exposed under the following conflicting names: "myEvent", "alias""#
            ),
            "actual: {}",
            extract_message(&diags[0])
        );
    }

    #[test]
    fn should_produce_a_diagnostic_if_an_aliased_output_is_exposed_under_multiple_names_in_a_chain_of_host_directives()
     {
        let env = setup_env();
        env.write(
            "test.ts",
            r"
          import {Directive, Component, Output, EventEmitter} from '@angular/core';

          @Directive()
          class DuplicateHostDir {
            @Output('foo') myEvent = new EventEmitter<void>();
          }

          @Directive({hostDirectives: [{directive: DuplicateHostDir, outputs: ['foo']}]})
          class HostDir {}

          @Directive({
            selector: '[dir]',
            hostDirectives: [HostDir, {directive: DuplicateHostDir, outputs: ['foo: alias']}],
          })
          class Dir {}

          @Component({
            template: '<div dir></div>',
            imports: [Dir],
          })
          class App {}
        ",
        );

        let diags = env.drive_diagnostics();
        assert_eq!(diags.len(), 1, "diags: {diags:#?}");
        assert!(
            extract_message(&diags[0]).contains(
                r#"Output declared in DuplicateHostDir.myEvent is exposed under the following conflicting names: "foo", "alias""#
            ),
            "actual: {}",
            extract_message(&diags[0])
        );
    }
}

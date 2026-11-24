// 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/template_typecheck_spec.ts`
// (lines 1642-3150).

use ngrs_ngtsc::diagnostics::{ErrorCode, ng_error_code};
use serde_json::json;

use super::test_support::{
    NgtscTestEnvironment, flatten_diagnostic_message_text, get_source_code_for_diagnostic,
    get_source_code_for_related, top_level_message,
};

#[test]
fn should_check_basic_usage_of_ng_if() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
    import {CommonModule} from '@angular/common';
    import {Component, NgModule} from '@angular/core';

    @Component({
      selector: 'test',
      template: '<div *ngIf="user">{{user.name}}</div>',
      standalone: false,
    })
    class TestCmp {
      user: {name: string}|null;
    }

    @NgModule({
      declarations: [TestCmp],
      imports: [CommonModule],
    })
    class Module {}
    "#,
    );

    env.drive_main();
}

#[test]
fn should_check_usage_of_ng_if_with_explicit_non_null_guard() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
    import {CommonModule} from '@angular/common';
    import {Component, NgModule} from '@angular/core';

    @Component({
      selector: 'test',
      template: '<div *ngIf="user !== null">{{user.name}}</div>',
      standalone: false,
    })
    class TestCmp {
      user: {name: string}|null;
    }

    @NgModule({
      declarations: [TestCmp],
      imports: [CommonModule],
    })
    class Module {}
    "#,
    );

    env.drive_main();
}

#[test]
fn should_check_usage_of_ng_if_when_using_let_to_capture_implicit_context_variable() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
    import {CommonModule} from '@angular/common';
    import {Component, NgModule} from '@angular/core';

    @Component({
      selector: 'test',
      template: '<div *ngIf="user; let u">{{u.name}}</div>',
      standalone: false,
    })
    class TestCmp {
      user: {name: string}|null|false;
    }

    @NgModule({
      declarations: [TestCmp],
      imports: [CommonModule],
    })
    class Module {}
    "#,
    );

    env.drive_main();
}

#[test]
fn should_check_usage_of_ng_if_when_using_as_to_capture_ng_if_context_variable() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
    import {CommonModule} from '@angular/common';
    import {Component, NgModule} from '@angular/core';

    @Component({
      selector: 'test',
      template: '<div *ngIf="user as u">{{u.name}}</div>',
      standalone: false,
    })
    class TestCmp {
      user: {name: string}|null|false;
    }

    @NgModule({
      declarations: [TestCmp],
      imports: [CommonModule],
    })
    class Module {}
    "#,
    );

    env.drive_main();
}

#[test]
fn should_check_basic_usage_of_ng_for() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
    import {CommonModule} from '@angular/common';
    import {Component, NgModule} from '@angular/core';

    @Component({
      selector: 'test',
      template: '<div *ngFor="let user of users">{{user.name}}</div>',
      standalone: false,
    })
    class TestCmp {
      users: {name: string}[];
    }

    @NgModule({
      declarations: [TestCmp],
      imports: [CommonModule],
    })
    class Module {}
    "#,
    );

    env.drive_main();
}

#[test]
fn should_report_an_error_inside_the_ng_for_template() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictInputTypes": true }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
    import {CommonModule} from '@angular/common';
    import {Component, NgModule} from '@angular/core';

    @Component({
      selector: 'test',
      template: '<div *ngFor="let user of users">{{user.does_not_exist}}</div>',
      standalone: false,
    })
    export class TestCmp {
      users: {name: string}[];
    }

    @NgModule({
      declarations: [TestCmp],
      imports: [CommonModule],
    })
    export class Module {}
    "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'does_not_exist' does not exist on type '{ name: string; }'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "does_not_exist");
}

#[test]
fn should_accept_an_ng_for_iteration_over_an_any_typed_value() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
    import {CommonModule} from '@angular/common';
    import {Component, NgModule} from '@angular/core';

    @Component({
      selector: 'test',
      template: '<div *ngFor="let user of users">{{user.name}}</div>',
      standalone: false,
    })
    export class TestCmp {
      users: any;
    }

    @NgModule({
      declarations: [TestCmp],
      imports: [CommonModule],
    })
    export class Module {}
    "#,
    );

    env.drive_main();
}

#[test]
fn should_accept_ng_for_iteration_over_a_query_list() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {CommonModule} from '@angular/common';
        import {Component, NgModule, QueryList} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<div *ngFor="let user of users">{{user.name}}</div>',
          standalone: false,
        })
        class TestCmp {
          users!: QueryList<{name: string}>;
        }

        @NgModule({
          declarations: [TestCmp],
          imports: [CommonModule],
        })
        class Module {}
    "#,
    );

    env.drive_main();
}

#[test]
fn should_accept_ng_for_iteration_when_track_by_is_used_with_a_wider_type() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {CommonModule} from '@angular/common';
        import {Component, NgModule} from '@angular/core';

        interface Base {
          id: string;
        }

        interface Derived extends Base {
          name: string;
        }

        @Component({
          selector: 'test',
          template: '<div *ngFor="let derived of derivedList; trackBy: trackByBase">{{derived.name}}</div>',
          standalone: false,
        })
        class TestCmp {
          derivedList!: Derived[];

          trackByBase(index: number, item: Base): string {
            return item.id;
          }
        }

        @NgModule({
          declarations: [TestCmp],
          imports: [CommonModule],
        })
        class Module {}
    "#,
    );

    env.drive_main();
}

#[test]
fn should_accept_ng_for_iteration_when_track_by_is_used_with_an_any_array() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {CommonModule} from '@angular/common';
        import {Component, NgModule} from '@angular/core';

        interface ItemType {
          id: string;
        }

        @Component({
          selector: 'test',
          template: '<div *ngFor="let item of anyList; trackBy: trackByBase">{{item.name}}</div>',
          standalone: false,
        })
        class TestCmp {
          anyList!: any[];

          trackByBase(index: number, item: ItemType): string {
            return item.id;
          }
        }

        @NgModule({
          declarations: [TestCmp],
          imports: [CommonModule],
        })
        class Module {}
    "#,
    );

    env.drive_main();
}

#[test]
fn should_reject_ng_for_iteration_when_track_by_is_incompatible_with_item_type() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {CommonModule} from '@angular/common';
        import {Component, NgModule} from '@angular/core';

        interface ItemType {
          id: string;
        }

        interface UnrelatedType {
          name: string;
        }

        @Component({
          selector: 'test',
          template: '<div *ngFor="let item of unrelatedList; trackBy: trackByBase">{{item.name}}</div>',
          standalone: false,
        })
        class TestCmp {
          unrelatedList!: UnrelatedType[];

          trackByBase(index: number, item: ItemType): string {
            return item.id;
          }
        }

        @NgModule({
          declarations: [TestCmp],
          imports: [CommonModule],
        })
        class Module {}
    "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0])
            .contains("is not assignable to type 'TrackByFunction<UnrelatedType>'.")
    );
}

#[test]
fn should_infer_the_context_of_ng_for() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {CommonModule} from '@angular/common';
        import {Component, NgModule} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<div *ngFor="let user of users as all">{{all.length}}</div>',
          standalone: false,
        })
        class TestCmp {
          users: {name: string}[];
        }

        @NgModule({
          declarations: [TestCmp],
          imports: [CommonModule],
        })
        class Module {}
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn should_allow_the_implicit_value_of_an_ng_for_to_be_invoked() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictInputTypes": true }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
        import {CommonModule} from '@angular/common';
        import {Component, NgModule} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<div *ngFor="let fn of functions">{{fn()}}</div>',
          standalone: false,
        })
        class TestCmp {
          functions = [() => 1, () => 2];
        }

        @NgModule({
          declarations: [TestCmp],
          imports: [CommonModule],
        })
        class Module {}
    "#,
    );

    env.drive_main();
}

#[test]
fn should_infer_the_context_of_ng_if() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);
    env.write(
        "test.ts",
        r#"
        import {CommonModule} from '@angular/common';
        import {Component, NgModule} from '@angular/core';
        @Component({
          selector: 'test',
          template: '<div *ngIf="getUser(); let user">{{user.nonExistingProp}}</div>',
          standalone: false,
        })
        class TestCmp {
          getUser(): {name: string} {
            return {name: 'frodo'};
          }
        }
        @NgModule({
          declarations: [TestCmp],
          imports: [CommonModule],
        })
        class Module {}
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'nonExistingProp' does not exist on type '{ name: string; }'."
    );
}

#[test]
fn should_report_an_error_with_an_unknown_local_ref_target() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<div #ref="unknownTarget"></div>',
          standalone: false,
        })
        class TestCmp {}

        @NgModule({
          declarations: [TestCmp],
        })
        class Module {}
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0])
            .starts_with("No directive found with exportAs 'unknownTarget'. Find more at ")
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "unknownTarget");
}

#[test]
fn should_treat_an_unknown_local_ref_target_as_type_any() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';

        @Component({
          selector: 'test',
          template: '<div #ref="unknownTarget">{{ use(ref) }}</div>',
          standalone: false,
        })
        class TestCmp {
          use(ref: string): string { return ref; }
        }

        @NgModule({
          declarations: [TestCmp],
        })
        class Module {}
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0])
            .starts_with("No directive found with exportAs 'unknownTarget'. Find more at ")
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "unknownTarget");
}

#[test]
fn should_report_an_error_with_an_unknown_pipe() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
        import {Component, NgModule} from '@angular/core';

        @Component({
          selector: 'test',
          template: '{{expr | unknown}}',
          standalone: false,
        })
        class TestCmp {
          expr = 3;
        }

        @NgModule({
          declarations: [TestCmp],
        })
        class Module {}
      ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "No pipe found with name 'unknown'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "unknown");
}

#[test]
fn should_report_an_error_with_an_unknown_pipe_even_if_strict_templates_is_disabled() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);
    env.write(
        "test.ts",
        r"
          import {Component, NgModule} from '@angular/core';

          @Component({
            selector: 'test',
            template: '{{expr | unknown}}',
            standalone: false,
          })
          class TestCmp {
            expr = 3;
          }

          @NgModule({
            declarations: [TestCmp],
          })
          class Module {}
        ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "No pipe found with name 'unknown'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "unknown");
}

#[test]
fn should_report_an_error_with_pipe_bindings() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r"
    import {CommonModule} from '@angular/common';
    import {Component, NgModule} from '@angular/core';

    @Component({
      selector: 'test',
      template: `
        checking the input type to the pipe:
        {{user | index: 1}}

        checking the return type of the pipe:
        {{(users | index: 1).does_not_exist}}

        checking the argument type:
        {{users | index: 'test'}}

        checking the argument count:
        {{users | index: 1:2}}
      `,
      standalone: false,
    })
    class TestCmp {
      user: {name: string};
      users: {name: string}[];
    }

    @NgModule({
      declarations: [TestCmp],
      imports: [CommonModule],
    })
    class Module {}
    ",
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 4);

    let all_errors = [
        "'does_not_exist' does not exist on type '{ name: string; }'",
        "Expected 2 arguments, but got 3.",
        "Argument of type 'string' is not assignable to parameter of type 'number'",
        "Argument of type '{ name: string; }' is not assignable to parameter of type 'unknown[]'",
    ];

    for expected in all_errors {
        assert!(
            diags
                .iter()
                .any(|d| flatten_diagnostic_message_text(d).contains(expected)),
            "Expected a diagnostic message with text: {expected}, got: {:#?}",
            diags
                .iter()
                .map(flatten_diagnostic_message_text)
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn should_constrain_types_using_type_parameter_bounds() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "strictInputTypes": true,
            "strictContextGenerics": true
        }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
    import {CommonModule} from '@angular/common';
    import {Component, Input, NgModule} from '@angular/core';

    @Component({
      selector: 'test',
      template: '<div *ngFor="let user of users">{{user.does_not_exist}}</div>',
      standalone: false,
    })
    class TestCmp<T extends {name: string}> {
      @Input() users: T[];
    }

    @NgModule({
      declarations: [TestCmp],
      imports: [CommonModule],
    })
    class Module {}
    "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'does_not_exist' does not exist on type 'T'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "does_not_exist");
}

#[test]
fn should_type_check_increment_decrement_operations() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({template: '<button (click)="name++"></button>'})
        class TestCmp {
          name = 'frodo';
        }
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "An arithmetic operand must be of type 'any', 'number', 'bigint' or an enum type."
    );
}

#[test]
fn should_type_check_increment_decrement_targets() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';

        @Component({template: '<button (click)="doesNotExist++"></button>'})
        class TestCmp {}
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'doesNotExist' does not exist on type 'TestCmp'."
    );
}

// ---- describe('microsyntax variables') ----

fn setup_microsyntax_variables() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
          import {CommonModule} from '@angular/common';
          import {Component, NgModule} from '@angular/core';

          @Component({
            selector: 'test',
            template: `<div *ngFor="let foo of foos as foos">
              {{foo.name}} of {{foos.nonExistingProp}}
            </div>
            `,
            standalone: false,
          })
          export class TestCmp {
            foos: {name: string}[];
          }

          @NgModule({
            declarations: [TestCmp],
            imports: [CommonModule],
          })
          export class Module {}
        "#,
    );
    env
}

#[test]
fn microsyntax_variables_should_be_treated_as_any_without_strict_templates() {
    let env = setup_microsyntax_variables();
    env.tsconfig(json!({ "strictTemplates": false }), None, None);

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn microsyntax_variables_should_be_correctly_inferred_under_strict_templates() {
    let env = setup_microsyntax_variables();
    env.tsconfig(json!({ "strictTemplates": true }), None, None);

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'nonExistingProp' does not exist on type '{ name: string; }[]'."
    );
}

#[test]
fn should_properly_type_check_inherited_directives() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictInputTypes": true }),
        None,
        None,
    );
    env.write(
        "test.ts",
        r#"
    import {Component, Directive, Input, NgModule} from '@angular/core';

    @Directive()
    class AbstractDir {
      @Input() fromAbstract!: number;
    }

    @Directive({
      selector: '[base]',
      standalone: false,
    })
    class BaseDir extends AbstractDir {
      @Input() fromBase!: string;
    }

    @Directive({
      selector: '[child]',
      standalone: false,
    })
    class ChildDir extends BaseDir {
      @Input() fromChild!: boolean;
    }

    @Component({
      selector: 'test',
      template: '<div child [fromAbstract]="true" [fromBase]="3" [fromChild]="4"></div>',
      standalone: false,
    })
    class TestCmp {}

    @NgModule({
      declarations: [TestCmp, ChildDir],
    })
    class Module {}
    "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 3);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'boolean' is not assignable to type 'number'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "fromAbstract");
    assert_eq!(
        top_level_message(&diags[1]),
        "Type 'number' is not assignable to type 'string'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[1]), "fromBase");
    assert_eq!(
        top_level_message(&diags[2]),
        "Type 'number' is not assignable to type 'boolean'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[2]), "fromChild");
}

#[test]
fn should_properly_type_check_inherited_directives_from_external_libraries() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.tsconfig(
        json!({ "strictTemplates": true, "strictInputTypes": true }),
        None,
        None,
    );

    env.write(
        "node_modules/external/index.d.ts",
        r"
        import * as i0 from '@angular/core';

        export declare class AbstractDir {
          fromAbstract: number;

          static ɵdir: i0.ɵɵDirectiveDeclaration<AbstractDir, never, never, {'fromAbstract': 'fromAbstract'}, never, never>;
        }

        export declare class BaseDir extends AbstractDir {
          fromBase: string;

          static ɵdir: i0.ɵɵDirectiveDeclaration<BaseDir, '[base]', never, {'fromBase': 'fromBase'}, never, never>;
        }

        export declare class ExternalModule {
          static ɵmod: i0.ɵɵNgModuleDeclaration<ExternalModule, [typeof BaseDir], never, [typeof BaseDir]>;
        }
      ",
    );

    env.write(
        "test.ts",
        r#"
        import {Component, Directive, Input, NgModule} from '@angular/core';
        import {BaseDir, ExternalModule} from 'external';

        @Directive({
          selector: '[child]',
          standalone: false,
        })
        class ChildDir extends BaseDir {
          @Input() fromChild!: boolean;
        }

        @Component({
          selector: 'test',
          template: '<div child [fromAbstract]="true" [fromBase]="3" [fromChild]="4"></div>',
          standalone: false,
        })
        class TestCmp {}

        @NgModule({
          declarations: [TestCmp, ChildDir],
          imports: [ExternalModule],
        })
        class Module {}
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 3);
    assert_eq!(
        top_level_message(&diags[0]),
        "Type 'boolean' is not assignable to type 'number'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "fromAbstract");
    assert_eq!(
        top_level_message(&diags[1]),
        "Type 'number' is not assignable to type 'string'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[1]), "fromBase");
    assert_eq!(
        top_level_message(&diags[2]),
        "Type 'number' is not assignable to type 'boolean'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[2]), "fromChild");
}

#[test]
fn should_detect_an_illegal_write_to_a_template_variable() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        import {CommonModule} from '@angular/common';

        @Component({
          selector: 'test',
          template: `
            <div *ngIf="x as y">
              <button (click)="y = !y">Toggle</button>
            </div>
          `,
          standalone: false,
        })
        export class TestCmp {
          x!: boolean;
        }

        @NgModule({
          declarations: [TestCmp],
          imports: [CommonModule],
        })
        export class Module {}
      "#,
    );

    let mut diags: Vec<(String, String)> = env
        .drive_diagnostics()
        .iter()
        .map(|d| {
            (
                get_source_code_for_diagnostic(d),
                top_level_message(d).to_owned(),
            )
        })
        .collect();
    diags.sort_by(|a, b| a.1.cmp(&b.1));
    assert_eq!(
        diags,
        vec![
            (
                "y = !y".to_owned(),
                "Cannot use variable 'y' as the left-hand side of an assignment expression. Template variables are read-only.".to_owned(),
            ),
            (
                "y".to_owned(),
                "Type 'false' is not assignable to type 'true'.".to_owned(),
            ),
        ]
    );
}

#[test]
fn should_detect_an_illegal_write_to_a_template_variable_through_update_operators() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';
        import {CommonModule} from '@angular/common';

        @Component({
          template: `
            <div *ngIf="x as y">
              <button (click)="y++">Increment</button>
              <button (click)="--y">Decrement</button>
            </div>
          `,
          imports: [CommonModule]
        })
        export class TestCmp {
          x!: number;
        }
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2);
    assert_eq!(
        diags
            .iter()
            .map(get_source_code_for_diagnostic)
            .collect::<Vec<_>>(),
        vec!["y++", "--y"]
    );
    assert_eq!(
        diags.iter().map(top_level_message).collect::<Vec<_>>(),
        vec![
            "Cannot use variable 'y' as the left-hand side of an assignment expression. Template variables are read-only.",
            "Cannot use variable 'y' as the left-hand side of an assignment expression. Template variables are read-only.",
        ]
    );
}

#[test]
fn should_detect_an_illegal_write_to_a_template_variable_through_an_update_operator_on_the_right_hand_side_of_an_assignment()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
        import {Component} from '@angular/core';
        import {CommonModule} from '@angular/common';

        @Component({
          template: `
            <div *ngIf="x as y">
              <button (click)="prop = y++">Increment</button>
            </div>
          `,
          imports: [CommonModule]
        })
        export class TestCmp {
          x!: number;
          prop = 0;
        }
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "prop = y++");
    assert_eq!(
        top_level_message(&diags[0]),
        "Cannot use variable 'y' as the left-hand side of an assignment expression. Template variables are read-only."
    );
}

// ---- describe('foreign component template semantics') ----

const FOREIGN_SETUP_CODE: &str = r"
        // We must redeclare foreignImports and ForeignComponent to test them since they are marked @internal.
        declare module '@angular/core' {
          export interface ForeignComponent<TProps> {}
          export function foreignImport<TProps>(render: (props: TProps) => any): ForeignComponent<TProps>;

          interface Component {
            foreignImports?: ForeignComponent<any>[];
          }
        }

        import {Component, ForeignComponent, foreignImport} from '@angular/core';


        function FancyButton() {}

        function frameworkImport(component: unknown): ForeignComponent<any> {
          return foreignImport(() => {});
        }
      ";

#[test]
fn foreign_component_should_detect_an_unsupported_event_binding_on_a_foreign_component() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r#"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton (click)="click()"></FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{
            click() {{}}
          }}
        "#
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::ForeignComponentUnsupportedBinding)
    );
    assert_eq!(
        top_level_message(&diags[0]),
        "Foreign components do not support event bindings."
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "<FancyButton (click)=\"click()\"></FancyButton>"
    );
}

#[test]
fn foreign_component_should_detect_an_unsupported_template_reference_on_a_foreign_component() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton #btn></FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::ForeignComponentUnsupportedBinding)
    );
    assert_eq!(
        top_level_message(&diags[0]),
        "Foreign components do not support references."
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "<FancyButton #btn></FancyButton>"
    );
}

#[test]
fn foreign_component_should_detect_unsupported_non_property_bindings_on_a_foreign_component() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r#"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton [class.blue]="true"></FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "#
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::ForeignComponentUnsupportedBinding)
    );
    assert_eq!(
        top_level_message(&diags[0]),
        "Foreign components only support static attributes and property bindings."
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "<FancyButton [class.blue]=\"true\"></FancyButton>"
    );
}

#[test]
fn foreign_component_should_allow_static_attributes_and_property_bindings_on_a_foreign_component() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r#"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton title="Click me" [disabled]="false"></FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "#
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn foreign_component_should_support_import_aliases_for_matching_foreign_components() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write("original.ts", "export function Original() {}");
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}
          import {{Original as Alias}} from './original';

          @Component({{
            selector: 'test',
            template: '<Alias />',
            foreignImports: [frameworkImport(Alias)],
          }})
          export class TestCmp {{}}
        "
        ),
    );
    env.drive_main();
}

#[test]
fn foreign_component_should_allow_content_block_when_used_as_a_direct_child_of_a_foreign_component()
{
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton> @content (icon) {{}} </FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn foreign_component_should_detect_content_block_used_outside_of_a_foreign_component() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<div> @content (icon) {{}} </div>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::InvalidContentPlacement)
    );
    assert_eq!(
        top_level_message(&diags[0]),
        "@content blocks are only valid as direct children of foreign components."
    );
}

#[test]
fn foreign_component_should_detect_content_block_nested_inside_a_foreign_component_but_not_as_a_direct_child()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton> <div> @content (icon) {{}} </div> </FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::InvalidContentPlacement)
    );
    assert_eq!(
        top_level_message(&diags[0]),
        "@content blocks are only valid as direct children of foreign components."
    );
}

#[test]
fn foreign_component_should_detect_content_block_nested_inside_a_block_like_if_within_a_foreign_component()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton> @if (true) {{ @content (icon) {{}} }} </FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::InvalidContentPlacement)
    );
    assert_eq!(
        top_level_message(&diags[0]),
        "@content blocks are only valid as direct children of foreign components."
    );
}

#[test]
fn foreign_component_should_detect_unnecessary_content_children_block_on_a_foreign_component() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton> @content (children) {{}} </FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::ForeignComponentContentUnnecessaryForChildren)
    );
    assert_eq!(
        top_level_message(&diags[0]),
        "Defining a @content (children) block with no parameters is unnecessary. Pass children as direct nested content of the foreign component instead."
    );
}

#[test]
fn foreign_component_should_allow_content_children_let_with_parameters() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton> @content (children; let arg) {{}} </FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn foreign_component_should_detect_duplicate_content_blocks_under_the_same_foreign_component() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton> @content (icon) {{}} @content (icon) {{}} </FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::ConflictingContentDeclaration)
    );
    assert_eq!(
        top_level_message(&diags[0]),
        "A @content block with the name 'icon' has already been defined for this component."
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "@content (icon) {}"
    );
    assert_eq!(diags[0].related_information.len(), 1);
    assert_eq!(
        diags[0].related_information[0].message_text,
        "The @content block 'icon' was first defined here."
    );
}

#[test]
fn foreign_component_should_allow_the_same_content_block_name_under_different_foreign_components() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: `
              <FancyButton> @content (icon) {{}} </FancyButton>
              <FancyButton> @content (icon) {{}} </FancyButton>
            `,
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 0);
}

#[test]
fn foreign_component_should_detect_a_conflict_between_a_content_block_name_and_an_input_property_binding()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r#"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton [icon]="myIcon"> @content (icon) {{square}} </FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{
            myIcon = document.createTextNode('circle');
          }}
        "#
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::ConflictingContentAndProperty)
    );
    assert_eq!(
        top_level_message(&diags[0]),
        "A @content block with the name 'icon' conflicts with a property on the parent component."
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "@content (icon) {square}"
    );
    assert_eq!(diags[0].related_information.len(), 1);
    assert_eq!(
        diags[0].related_information[0].message_text,
        "The property 'icon' is defined here."
    );
}

#[test]
fn foreign_component_should_detect_a_conflict_between_a_content_block_name_and_a_static_attribute()
{
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r#"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton icon="circle"> @content (icon) {{square}} </FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "#
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::ConflictingContentAndProperty)
    );
    assert_eq!(
        top_level_message(&diags[0]),
        "A @content block with the name 'icon' conflicts with a property on the parent component."
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "@content (icon) {square}"
    );
    assert_eq!(diags[0].related_information.len(), 1);
    assert_eq!(
        diags[0].related_information[0].message_text,
        "The property 'icon' is defined here."
    );
}

#[test]
fn foreign_component_should_detect_a_conflict_between_implicit_children_and_a_children_property_binding()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r#"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton [children]="myChildren"> <div>child</div> </FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{
            myChildren = [];
          }}
        "#
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::ConflictingContentAndProperty)
    );
    assert_eq!(
        top_level_message(&diags[0]),
        "A foreign component cannot have both a 'children' property and child nodes."
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "[children]=\"myChildren\""
    );
    assert_eq!(diags[0].related_information.len(), 1);
    assert_eq!(
        diags[0].related_information[0].message_text,
        "Child nodes are defined here."
    );
}

#[test]
fn foreign_component_should_detect_a_conflict_between_implicit_children_and_a_children_static_attribute()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r#"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            template: '<FancyButton children="Hello, property!">Hello, content!</FancyButton>',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "#
        ),
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::ConflictingContentAndProperty)
    );
    assert_eq!(
        top_level_message(&diags[0]),
        "A foreign component cannot have both a 'children' property and child nodes."
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "children=\"Hello, property!\""
    );
    assert_eq!(diags[0].related_information.len(), 1);
    assert_eq!(
        diags[0].related_information[0].message_text,
        "Child nodes are defined here."
    );
}

#[test]
fn foreign_component_should_detect_duplicate_content_blocks_in_an_external_template() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            templateUrl: './test.html',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{}}
        "
        ),
    );
    env.write(
        "test.html",
        "<FancyButton> @content (icon) {} @content (icon) {} </FancyButton>",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::ConflictingContentDeclaration)
    );
    assert!(
        diags[0]
            .file
            .expect("file")
            .file_name()
            .ends_with("test.html")
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "@content (icon) {}"
    );
    assert_eq!(diags[0].related_information.len(), 2);
    assert!(
        diags[0].related_information[0]
            .file
            .expect("file")
            .file_name()
            .ends_with("test.html")
    );
    assert_eq!(
        get_source_code_for_related(&diags[0].related_information[0]),
        "@content (icon) {}"
    );
    assert_eq!(
        diags[0].related_information[0].message_text,
        "The @content block 'icon' was first defined here."
    );
}

#[test]
fn foreign_component_should_detect_a_conflict_between_a_content_block_and_property_binding_in_an_external_template()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            templateUrl: './test.html',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{
            myIcon = document.createTextNode('circle');
          }}
        "
        ),
    );
    env.write(
        "test.html",
        "<FancyButton [icon]=\"myIcon\"> @content (icon) {square} </FancyButton>",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::ConflictingContentAndProperty)
    );
    assert!(
        diags[0]
            .file
            .expect("file")
            .file_name()
            .ends_with("test.html")
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "@content (icon) {square}"
    );
    assert_eq!(diags[0].related_information.len(), 2);
    assert!(
        diags[0].related_information[0]
            .file
            .expect("file")
            .file_name()
            .ends_with("test.html")
    );
    assert_eq!(
        get_source_code_for_related(&diags[0].related_information[0]),
        "[icon]=\"myIcon\""
    );
    assert_eq!(
        diags[0].related_information[0].message_text,
        "The property 'icon' is defined here."
    );
}

#[test]
fn foreign_component_should_detect_a_conflict_between_implicit_children_and_children_binding_in_an_external_template()
 {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        &format!(
            r"
          {FOREIGN_SETUP_CODE}

          @Component({{
            selector: 'test',
            templateUrl: './test.html',
            foreignImports: [frameworkImport(FancyButton)],
          }})
          export class TestCmp {{
            myChildren = [];
          }}
        "
        ),
    );
    env.write(
        "test.html",
        "<FancyButton [children]=\"myChildren\"> <div>child</div> </FancyButton>",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::ConflictingContentAndProperty)
    );
    assert!(
        diags[0]
            .file
            .expect("file")
            .file_name()
            .ends_with("test.html")
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "[children]=\"myChildren\""
    );
    assert_eq!(diags[0].related_information.len(), 2);
    assert!(
        diags[0].related_information[0]
            .file
            .expect("file")
            .file_name()
            .ends_with("test.html")
    );
    assert_eq!(
        get_source_code_for_related(&diags[0].related_information[0]),
        "<div>child</div>"
    );
    assert_eq!(
        diags[0].related_information[0].message_text,
        "Child nodes are defined here."
    );
}

#[test]
fn should_detect_a_duplicate_variable_declaration() {
    let env = NgtscTestEnvironment::setup_template_typecheck();
    env.write(
        "test.ts",
        r#"
        import {Component, NgModule} from '@angular/core';
        import {CommonModule} from '@angular/common';

        @Component({
          selector: 'test',
          template: `
            <div *ngFor="let i of items; let i = index">
              {{i}}
            </div>
          `,
          standalone: false,
        })
        export class TestCmp {
          items!: string[];
        }

        @NgModule({
          declarations: [TestCmp],
          imports: [CommonModule],
        })
        export class Module {}
      "#,
    );

    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        diags[0].code,
        ng_error_code(ErrorCode::DuplicateVariableDeclaration)
    );
    assert!(get_source_code_for_diagnostic(&diags[0]).contains("let i = index"));
}

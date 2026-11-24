// 1:1 port of `_submodules/angular/packages/compiler-cli/test/ngtsc/host_bindings_type_check_spec.ts`.

use pretty_assertions::assert_eq;
use serde_json::json;

use super::test_support::{
    NgtscTestEnvironment, get_source_code_for_diagnostic, top_level_message,
};

fn setup_env() -> NgtscTestEnvironment {
    let env = NgtscTestEnvironment::setup_without_common();
    env.tsconfig(
        json!({
            "strictTemplates": true,
            "strictAttributeTypes": true,
            "strictDomEventTypes": true,
            "strictOutputEventTypes": true,
        }),
        None,
        None,
    );
    env
}

#[test]
fn should_check_the_value_of_an_attribute_host_binding() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          template: '',
          host: {'[attr.id]': 'exists + doesNotExist'},
        })
        export class Comp {
          exists = 'exists';
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1, "Diagnostics: {diags:#?}");
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'doesNotExist' does not exist on type 'Comp'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "doesNotExist");
}

#[test]
fn should_check_the_value_of_a_style_host_binding() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          template: '',
          host: {'[style.color]': 'exists + doesNotExist'},
        })
        export class Comp {
          exists = 'exists';
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'doesNotExist' does not exist on type 'Comp'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "doesNotExist");
}

#[test]
fn should_check_the_value_of_a_class_host_binding() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          template: '',
          host: {'[class.foo]': 'exists + doesNotExist'},
        })
        export class Comp {
          exists = 'exists';
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'doesNotExist' does not exist on type 'Comp'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "doesNotExist");
}

#[test]
fn should_check_the_value_of_an_animation_host_binding() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          template: '',
          host: {'[@someAnimation]': 'exists + doesNotExist'},
        })
        export class Comp {
          exists = 'exists';
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'doesNotExist' does not exist on type 'Comp'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "doesNotExist");
}

#[test]
fn should_check_the_value_of_a_property_host_binding() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          template: '',
          host: {'[id]': 'exists + doesNotExist'},
        })
        export class Comp {
          exists = 'exists';
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'doesNotExist' does not exist on type 'Comp'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "doesNotExist");
}

#[test]
fn should_validate_host_bindings_against_the_schema() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          template: '',
          host: {'[foo]': '123'},
        })
        export class Comp {}
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0]).starts_with(
            "Can't bind to 'foo' since it isn't a known property of 'ng-component'. Find more at "
        ),
        "Unexpected message: {}",
        top_level_message(&diags[0])
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "[foo]");
}

#[test]
fn should_infer_the_element_name_from_the_selector() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          template: '',
          selector: 'input[foo]',
          host: {'[foo]': '123'},
        })
        export class Comp {}
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0]).starts_with(
            "Can't bind to 'foo' since it isn't a known property of 'input'. Find more at "
        ),
        "Unexpected message: {}",
        top_level_message(&diags[0])
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "[foo]");
}

#[test]
fn should_report_if_one_tag_name_supports_a_property_but_another_one_does_not() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          template: '',
          selector: 'input[foo], div[foo]',
          host: {'[value]': '123'},
        })
        export class Comp {}
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0]).starts_with(
            "Can't bind to 'value' since it isn't a known property of 'div'. Find more at "
        ),
        "Unexpected message: {}",
        top_level_message(&diags[0])
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "[value]");
}

#[test]
fn should_check_host_event_listeners() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          template: '',
          selector: 'button[foo]',
          host: {'(click)': 'handleEvent($event)'},
        })
        export class Comp {
          handleEvent(event: KeyboardEvent) {}
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'PointerEvent' is not assignable to parameter of type 'KeyboardEvent'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "$event");
}

#[test]
fn should_check_host_event_listeners_with_a_target() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          template: '',
          selector: 'button[foo]',
          host: {'(document:click)': 'handleEvent($event)'},
        })
        export class Comp {
          handleEvent(event: KeyboardEvent) {}
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'PointerEvent' is not assignable to parameter of type 'KeyboardEvent'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "$event");
}

#[test]
fn should_check_host_listener_decorator_with_a_target() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, HostListener} from '@angular/core';

        @Component({
          template: '',
          selector: 'button[foo]',
        })
        export class Comp {
          @HostListener('document:click', ['$event']) handleEvent(event: KeyboardEvent) {}
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'PointerEvent' is not assignable to parameter of type 'KeyboardEvent'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "$event");
}

#[test]
fn should_check_legacy_host_animation_event_listeners() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          template: '',
          selector: 'button[foo]',
          host: {'(@someAnimation.done)': 'handleEvent()'},
        })
        export class Comp {
          handleEvent(event: Event) {}
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Expected 1 arguments, but got 0."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "handleEvent");
}

#[test]
fn should_check_animation_event_listeners_in_host_object() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          template: '',
          selector: 'button[foo]',
          host: {'(animate.leave)': 'handleEvent($event)'},
        })
        export class Comp {
          handleEvent(event: Event) {}
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0]).contains(
            "Argument of type 'AnimationCallbackEvent' is not assignable to parameter of type 'Event'."
        ),
        "Unexpected message: {}",
        top_level_message(&diags[0])
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "$event");
}

#[test]
fn should_check_animation_event_listeners_in_host_listener_decorator() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, HostListener} from '@angular/core';

        @Component({
          template: '',
          selector: 'button[foo]',
        })
        export class Comp {
          @HostListener('animate.leave', ['$event'])
          handleEvent(event: Event) {}
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0]).contains(
            "Argument of type 'AnimationCallbackEvent' is not assignable to parameter of type 'Event'."
        ),
        "Unexpected message: {}",
        top_level_message(&diags[0])
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "$event");
}

#[test]
fn should_not_leak_let_from_the_template_into_the_host_bindings() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          host: {'[attr.id]': 'foo + bar'},
          template: `
            @let bar = 'bar';
            {{foo + bar}}
          `,
        })
        export class Comp {
          foo = 'foo';
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'bar' does not exist on type 'Comp'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "bar");
}

#[test]
fn should_not_leak_local_reference_from_the_template_into_the_host_bindings() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          host: {'[attr.id]': 'foo + bar.id'},
          template: `
            <div #bar></div>
            {{foo + bar.id}}
          `,
        })
        export class Comp {
          foo = 'foo';
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'bar' does not exist on type 'Comp'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "bar");
}

#[test]
fn should_be_able_to_report_diagnostics_both_from_a_static_inline_template_and_host_bindings() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          template: '<div>{{doesNotExistTemplate}}</div>',
          host: {'[attr.id]': 'doesNotExistHost'},
        })
        export class Comp {}
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2, "Diagnostics: {diags:#?}");
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'doesNotExistTemplate' does not exist on type 'Comp'."
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "Property 'doesNotExistHost' does not exist on type 'Comp'."
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "doesNotExistTemplate"
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[1]),
        "doesNotExistHost"
    );
}

#[test]
fn should_be_able_to_report_diagnostics_both_from_an_external_template_and_host_bindings() {
    let env = setup_env();
    env.write("template.html", "<div>{{doesNotExistTemplate}}</div>");
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          templateUrl: './template.html',
          host: {'[attr.id]': 'doesNotExistHost'},
        })
        export class Comp {}
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2, "Diagnostics: {diags:#?}");
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'doesNotExistTemplate' does not exist on type 'Comp'."
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "Property 'doesNotExistHost' does not exist on type 'Comp'."
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "doesNotExistTemplate"
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[1]),
        "doesNotExistHost"
    );
}

#[test]
fn should_be_able_to_report_diagnostics_both_from_a_dynamic_template_and_host_bindings() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        const templateRemainder = 'ExistTemplate}}</div>';

        @Component({
          template: '<div>{{doesNot' + templateRemainder,
          host: {'[attr.id]': 'doesNotExistHost'},
        })
        export class Comp {}
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2, "Diagnostics: {diags:#?}");
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'doesNotExistTemplate' does not exist on type 'Comp'."
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "Property 'doesNotExistHost' does not exist on type 'Comp'."
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        "doesNotExistTemplate"
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[1]),
        "doesNotExistHost"
    );
}

#[test]
fn should_check_host_binding_decorator_with_no_arguments() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, HostBinding} from '@angular/core';

        @Component({template: ''})
        export class Comp {
          @HostBinding() foo = 'foo';
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0]).starts_with(
            "Can't bind to 'foo' since it isn't a known property of 'ng-component'. Find more at "
        ),
        "Unexpected message: {}",
        top_level_message(&diags[0])
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "foo");
}

#[test]
fn should_check_host_binding_decorator_with_a_string_argument() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, HostBinding} from '@angular/core';

        @Component({template: ''})
        export class Comp {
          @HostBinding('foo') id = 'foo';
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(
        top_level_message(&diags[0]).starts_with(
            "Can't bind to 'foo' since it isn't a known property of 'ng-component'. Find more at "
        ),
        "Unexpected message: {}",
        top_level_message(&diags[0])
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "foo");
}

#[test]
fn should_check_host_listener_decorator_that_does_not_pass_enough_arguments() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, HostListener} from '@angular/core';

        @Component({template: ''})
        export class Comp {
          @HostListener('click') handleClick(event: MouseEvent) {};
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Expected 1 arguments, but got 0."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "handleClick");
}

#[test]
fn should_check_host_listener_decorator_that_passes_too_many_arguments() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, HostListener} from '@angular/core';

        @Component({template: ''})
        export class Comp {
          @HostListener('click', ['$event']) handleClick() {};
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Expected 0 arguments, but got 1."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "$event");
}

#[test]
fn should_infer_the_type_of_host_listener_parameters() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, HostListener} from '@angular/core';

        @Component({template: ''})
        export class Comp {
          @HostListener('click', ['$event']) handleClick(value: string) {};
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'PointerEvent' is not assignable to parameter of type 'string'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "$event");
}

#[test]
fn should_ignore_host_listener_parameters_that_are_not_static() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, HostListener} from '@angular/core';

        const two = 'null';

        @Component({template: ''})
        export class Comp {
          @HostListener('click', ['1', two, '3']) handleClick(value: string) {};
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Expected 1 arguments, but got 3."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "two");
}

#[test]
fn should_not_report_host_decorators_on_private_members() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, HostBinding, HostListener} from '@angular/core';

        @Component({template: ''})
        export class Comp {
          @HostBinding() private id = '123';
          @HostListener('click') private handleClick() {};
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert!(diags.is_empty(), "Expected 0 diagnostics, got: {diags:#?}");
}

#[test]
fn should_report_diagnostic_on_entire_expression_of_property_binding_if_node_contains_escaped_string()
{
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive} from '@angular/core';

        @Directive({
          host: {
            '[attr.id]': 'prefix + \'123\' + doesNotExist'
          },
        })
        export class Dir {
          prefix = 'prefix';
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'doesNotExist' does not exist on type 'Dir'."
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        r"prefix + \'123\' + doesNotExist"
    );
}

#[test]
fn should_report_diagnostic_on_entire_expression_of_event_binding_if_node_contains_escaped_string() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive} from '@angular/core';

        @Directive({
          host: {
            '(click)': 'handleClick(\'foo\')'
          },
        })
        export class Dir {
          handleClick(value: number) {}
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'string' is not assignable to parameter of type 'number'."
    );
    assert_eq!(
        get_source_code_for_diagnostic(&diags[0]),
        r"handleClick(\'foo\')"
    );
}

#[test]
fn should_preserve_diagnostic_location_of_nodes_that_occur_before_escaped_string() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive} from '@angular/core';

        @Directive({
          host: {
            '[attr.id]': 'getIdFromString(123) + \'foo\''
          },
        })
        export class Dir {
          getIdFromString(value: string) {
            return value;
          }
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'number' is not assignable to parameter of type 'string'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "123");
}

#[test]
fn should_not_check_non_static_host_bindings() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        const BINDINGS = {'[attr.id]': 'doesNotExist'};

        @Component({
          template: '',
          host: {
            ...BINDINGS,
          }
        })
        export class Comp {}
        ",
    );
    let diags = env.drive_diagnostics();
    assert!(diags.is_empty(), "Expected 0 diagnostics, got: {diags:#?}");
}

#[test]
fn should_check_host_bindings_on_a_directive() {
    let env = setup_env();
    env.write(
        "dir.ts",
        r"
        import {Directive, HostBinding, HostListener} from '@angular/core';

        @Directive({
          selector: 'button[dir]',
          host: {
            '[attr.id]': 'exists + literalBindingDoesNotExist',
            '(click)': 'literalListenerDoesNotExist($event)',
          }
        })
        export class SomeDir {
          exists = 'exists';

          @HostBinding('foo') doesNotExistDecorator = 123;

          @HostListener('mousedown')
          directiveDecoratorHostListener(event: Event) {}
        }
        ",
    );

    let mut pairs: Vec<(String, String)> = env
        .drive_diagnostics()
        .iter()
        .map(|d| {
            (
                get_source_code_for_diagnostic(d),
                top_level_message(d).to_owned(),
            )
        })
        .collect();
    pairs.sort_by(|a, b| a.1.cmp(&b.1));

    assert_eq!(pairs.len(), 4, "Pairs: {pairs:#?}");
    assert_eq!(pairs[0].0, "foo");
    assert!(
        pairs[0]
            .1
            .starts_with("Can't bind to 'foo' since it isn't a known property of 'button'. Find more at "),
        "Got: {}",
        pairs[0].1
    );
    assert_eq!(
        pairs[1],
        (
            "directiveDecoratorHostListener".to_owned(),
            "Expected 1 arguments, but got 0.".to_owned()
        )
    );
    assert_eq!(
        pairs[2],
        (
            "literalBindingDoesNotExist".to_owned(),
            "Property 'literalBindingDoesNotExist' does not exist on type 'SomeDir'.".to_owned()
        )
    );
    assert_eq!(
        pairs[3],
        (
            "literalListenerDoesNotExist".to_owned(),
            "Property 'literalListenerDoesNotExist' does not exist on type 'SomeDir'.".to_owned()
        )
    );
}

#[test]
fn should_not_check_host_bindings_if_the_compiler_flag_is_disabled() {
    let env = setup_env();
    env.tsconfig(json!({ "typeCheckHostBindings": false }), None, None);
    env.write(
        "test.ts",
        r"
        import {Component} from '@angular/core';

        @Component({
          template: '',
          host: {'[attr.id]': 'exists + doesNotExist'},
        })
        export class Comp {
          exists = 'exists';
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert!(diags.is_empty(), "Expected 0 diagnostics, got: {diags:#?}");
}

#[test]
fn should_check_component_listening_to_own_output() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, Output, EventEmitter} from '@angular/core';

        @Component({
          template: '',
          host: {'(customEvent)': 'expectsNumber($event)'},
        })
        export class Comp {
          @Output() customEvent = new EventEmitter<string>();

          expectsNumber(value: number) {}
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'string' is not assignable to parameter of type 'number'."
    );
}

#[test]
fn should_check_component_listening_to_output_from_host_directive() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, Directive, Output, EventEmitter} from '@angular/core';

        @Directive()
        export class HostDir {
          @Output() customEvent = new EventEmitter<string>();
        }

        @Component({
          template: '',
          host: {'(alias)': 'expectsNumber($event)'},
          hostDirectives: [{directive: HostDir, outputs: ['customEvent: alias']}]
        })
        export class Comp {
          expectsNumber(value: number) {}
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'string' is not assignable to parameter of type 'number'."
    );
}

#[test]
fn should_check_component_listening_to_own_output_and_from_host_directive() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Component, Directive, Output, EventEmitter} from '@angular/core';

        @Directive()
        export class HostDir {
          @Output() customEvent = new EventEmitter<string>();
        }

        @Component({
          template: '',
          host: {'(customEvent)': 'expectsNumber($event)'},
          hostDirectives: [{directive: HostDir, outputs: ['customEvent']}]
        })
        export class Comp {
          @Output() customEvent = new EventEmitter<boolean>();

          expectsNumber(value: number) {}
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2, "Diagnostics: {diags:#?}");
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'string' is not assignable to parameter of type 'number'."
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "Argument of type 'boolean' is not assignable to parameter of type 'number'."
    );
}

#[test]
fn should_check_directive_listening_to_own_output() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, Output, EventEmitter} from '@angular/core';

        @Directive({
          host: {'(customEvent)': 'expectsNumber($event)'},
        })
        export class Dir {
          @Output() customEvent = new EventEmitter<string>();

          expectsNumber(value: number) {}
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'string' is not assignable to parameter of type 'number'."
    );
}

#[test]
fn should_check_directive_listening_to_output_from_host_directive() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, Output, EventEmitter} from '@angular/core';

        @Directive()
        export class HostDir {
          @Output() customEvent = new EventEmitter<string>();
        }

        @Directive({
          host: {'(alias)': 'expectsNumber($event)'},
          hostDirectives: [{directive: HostDir, outputs: ['customEvent: alias']}]
        })
        export class Dir {
          expectsNumber(value: number) {}
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'string' is not assignable to parameter of type 'number'."
    );
}

#[test]
fn should_check_directive_listening_to_own_output_and_from_host_directive() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import {Directive, Output, EventEmitter} from '@angular/core';

        @Directive()
        export class HostDir {
          @Output() customEvent = new EventEmitter<string>();
        }

        @Directive({
          host: {'(customEvent)': 'expectsNumber($event)'},
          hostDirectives: [{directive: HostDir, outputs: ['customEvent']}]
        })
        export class Dir {
          @Output() customEvent = new EventEmitter<boolean>();

          expectsNumber(value: number) {}
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 2, "Diagnostics: {diags:#?}");
    assert_eq!(
        top_level_message(&diags[0]),
        "Argument of type 'string' is not assignable to parameter of type 'number'."
    );
    assert_eq!(
        top_level_message(&diags[1]),
        "Argument of type 'boolean' is not assignable to parameter of type 'number'."
    );
}

#[test]
fn should_check_generic_component() {
    let env = setup_env();
    env.write(
        "test.ts",
        r"
        import { Component, output } from '@angular/core';

        @Component({
          host: {
            '(customEvent)': 'doesNotExist()',
          },
          template: ''
        })
        export class App<T> {
          customEvent = output<T>();
        }
        ",
    );
    let diags = env.drive_diagnostics();
    assert_eq!(diags.len(), 1);
    assert_eq!(
        top_level_message(&diags[0]),
        "Property 'doesNotExist' does not exist on type 'App<T>'."
    );
    assert_eq!(get_source_code_for_diagnostic(&diags[0]), "doesNotExist");
}

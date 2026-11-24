//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/transform/jit/test/initializer_api_transforms_spec.ts`.

use std::rc::Rc;
use std::sync::Arc;

use indexmap::IndexMap;
use ngrs_ngtsc::imports::ImportedSymbolsTracker;
use ngrs_ngtsc::reflection::TypeScriptReflectionHost;
use ngrs_ngtsc::transform::{
    downlevel_decorators_transform_with_program, emit_transformed_js_with_program,
    initializer_api_jit_transform,
};
use tsrs_ast::{
    Node, NodeVisitorHooks, SourceFile, is_arrow_function, is_class_declaration, new_node_visitor,
};
use tsrs_core::collections::OrderedMap;
use tsrs_core::{CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate};
use tsrs_printer::{EmitContext, new_emit_context};

use crate::test_helpers_1::{create_vfs_program, omit_leading_whitespace};

const CORE_DTS: &str = r"
declare global {
    interface Object {}
    interface Function {}
    interface CallableFunction extends Function {}
    interface NewableFunction extends Function {}
    interface IArguments {}
    interface Number {}
    interface Boolean {}
    interface String {}
    interface Array<T> {}
    interface ReadonlyArray<T> {}
    interface RegExp {}
}
export declare const Directive: any;
export declare const Input: any;
export declare const Output: any;
export declare const input: any;
export declare const output: any;
export declare const model: any;
";

type PreTransformFn = dyn Fn(P<SourceFile>, P<EmitContext>) -> P<SourceFile>;

fn transform(
    contents: &str,
    post_downlevel_decorators_transform: bool,
    custom_pre_transform: Option<&PreTransformFn>,
) -> String {
    let mut files = IndexMap::new();
    files.insert("/core.d.ts".to_owned(), CORE_DTS.to_owned());
    files.insert("/test.ts".to_owned(), contents.to_owned());

    let mut paths = OrderedMap::default();
    paths.insert(
        "@angular/core".to_owned(),
        Some(vec!["./core.d.ts".to_owned()]),
    );

    let options = CompilerOptions {
        module: ModuleKind::ES_NEXT,
        module_resolution: ModuleResolutionKind::BUNDLER,
        target: ScriptTarget::ES2022,
        experimental_decorators: Tristate::True,
        base_url: "/".to_owned(),
        paths: Some(Arc::new(paths)),
        no_lib: Tristate::True,
        single_threaded: Tristate::True,
        ..CompilerOptions::default()
    };

    let program = create_vfs_program(&files, vec!["/test.ts".to_owned()], options, false);
    let test_file = program.get_source_file("/test.ts").unwrap();
    let reflection_host = TypeScriptReflectionHost::from_program(program);
    let import_tracker = ImportedSymbolsTracker::new();
    let emit_ctx = new_emit_context();

    let mut current_sf = test_file;
    if let Some(pre) = custom_pre_transform {
        current_sf = pre(current_sf, emit_ctx);
    }
    current_sf = initializer_api_jit_transform(
        current_sf,
        &reflection_host,
        &import_tracker,
        false,
        None,
        Some(emit_ctx),
    );
    if post_downlevel_decorators_transform {
        let mut diags = Vec::new();
        current_sf = downlevel_decorators_transform_with_program(
            current_sf,
            Some(program),
            &reflection_host,
            &mut diags,
            false,
            false,
            None,
            None,
            Some(emit_ctx),
        );
        assert!(diags.is_empty(), "unexpected diagnostics: {diags:?}");
    }

    let js = emit_transformed_js_with_program(program, current_sf, emit_ctx);
    omit_leading_whitespace(&js)
}

// ============================================================================
// describe('input()')
// ============================================================================

#[test]
fn input_should_add_input_decorator_for_a_signal_input() {
    let result = transform(
        r"
        import {input, Directive} from '@angular/core';

        @Directive({})
        class MyDir {
          someInput = input(0);
        }
      ",
        false,
        None,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
        __decorate([
          i0.Input({ isSignal: true, alias: "someInput", required: false })
          ], MyDir.prototype, "someInput", void 0);
      "#
        )),
        "actual:\n{result}"
    );
}

#[test]
fn input_should_add_input_decorator_for_a_required_signal_input() {
    let result = transform(
        r"
        import {input, Directive} from '@angular/core';

        @Directive({})
        class MyDir {
          someInput = input.required<string>();
        }
      ",
        false,
        None,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
        __decorate([
          i0.Input({ isSignal: true, alias: "someInput", required: true })
          ], MyDir.prototype, "someInput", void 0);
      "#
        )),
        "actual:\n{result}"
    );
}

#[test]
fn input_should_add_input_decorator_for_signal_inputs_with_alias_options() {
    let result = transform(
        r#"
        import {input, Directive} from '@angular/core';

        @Directive({})
        class MyDir {
          someInput = input(null, {alias: "public1"});
          someInput2 = input.required<string>({alias: "public2"});
        }
      "#,
        false,
        None,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
        __decorate([
          i0.Input({ isSignal: true, alias: "public1", required: false })
          ], MyDir.prototype, "someInput", void 0);
        __decorate([
          i0.Input({ isSignal: true, alias: "public2", required: true })
          ], MyDir.prototype, "someInput2", void 0);
      "#
        )),
        "actual:\n{result}"
    );
}

#[test]
fn input_should_add_input_decorator_for_signal_inputs_with_transforms() {
    let result = transform(
        r"
        import {input, Directive} from '@angular/core';

        @Directive({})
        class MyDir {
          someInput = input(0, {transform: v => v + 1});
          someInput2 = input.required<number>({transform: v => v + 1});
        }
      ",
        false,
        None,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
        __decorate([
          i0.Input({ isSignal: true, alias: "someInput", required: false })
          ], MyDir.prototype, "someInput", void 0);
        __decorate([
          i0.Input({ isSignal: true, alias: "someInput2", required: true })
          ], MyDir.prototype, "someInput2", void 0);
      "#
        )),
        "actual:\n{result}"
    );
}

#[test]
fn input_should_not_transform_input_decorator_for_non_signal_inputs() {
    let result = transform(
        r"
        import {Input, input, Directive} from '@angular/core';

        @Directive({})
        class MyDir {
          someInput = input.required<string>({});
          @Input({someOptionIndicatingThatNothingChanged: true}) nonSignalInput: number = 0;
        }
      ",
        false,
        None,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
        __decorate([
          i0.Input({ isSignal: true, alias: "someInput", required: true })
          ], MyDir.prototype, "someInput", void 0);
        __decorate([
          Input({ someOptionIndicatingThatNothingChanged: true })
          ], MyDir.prototype, "nonSignalInput", void 0);
      "#
        )),
        "actual:\n{result}"
    );
}

#[test]
fn input_should_not_transform_signal_inputs_with_an_existing_input_decorator() {
    let result = transform(
        r"
        import {Input, input, Directive} from '@angular/core';

        @Directive({})
        class MyDir {
          @Input() someInput = input.required<string>({});
        }
      ",
        false,
        None,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
        __decorate([
          Input()
          ], MyDir.prototype, "someInput", void 0);
      "#
        )),
        "actual:\n{result}"
    );
}

#[test]
fn input_should_preserve_existing_decorators_applied_on_signal_inputs_fields() {
    let result = transform(
        r"
        import {Input, input, Directive} from '@angular/core';

        declare const MyCustomDecorator: any;

        @Directive({})
        class MyDir {
          @MyCustomDecorator() someInput = input.required<string>({});
        }
      ",
        false,
        None,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
      __decorate([
        i0.Input({ isSignal: true, alias: "someInput", required: true }),
        MyCustomDecorator()
        ], MyDir.prototype, "someInput", void 0);
      "#
        )),
        "actual:\n{result}"
    );
}

#[test]
fn input_should_work_with_decorator_downleveling_post_transform() {
    let result = transform(
        r"
            import {input, Directive} from '@angular/core';

            @Directive({})
            class MyDir {
              someInput = input(0);
            }
          ",
        true,
        None,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
        static propDecorators = {
          someInput: [{ type: i0.Input, args: [{ isSignal: true, alias: "someInput", required: false },] }]
        };
      "#
        )),
        "actual:\n{result}"
    );
}

#[test]
fn input_should_migrate_if_the_class_decorator_is_downleveled_in_advance() {
    let fake_downlevel_pre_transform = |sf: P<SourceFile>, emit_ctx: P<EmitContext>| -> P<SourceFile> {
        let factory = emit_ctx.factory.as_node_factory().clone();
        let f_cb = factory.clone();
        let visit_fn: tsrs_ast::VisitFn = Rc::new(move |_visitor, node: P<Node>| {
            if is_class_declaration(node) {
                let cd = node.as_class_declaration();
                return Some(f_cb.update_class_declaration(
                    node,
                    None,
                    cd.name(),
                    cd.type_parameters(),
                    cd.heritage_clauses(),
                    cd.members(),
                ));
            }
            Some(node)
        });
        let mut nv = new_node_visitor(Some(visit_fn), Some(factory), NodeVisitorHooks::default());
        nv.visit_each_child(Some(sf.as_node()))
            .map_or(sf, |n| n.as_source_file_p())
    };

    let result = transform(
        r"
        import {input, Directive} from '@angular/core';

        @Directive({})
        class MyDir {
          someInput = input(0);
        }
      ",
        false,
        Some(&fake_downlevel_pre_transform),
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
        __decorate([
          i0.Input({ isSignal: true, alias: "someInput", required: false })
          ], MyDir.prototype, "someInput", void 0);
      "#
        )),
        "actual:\n{result}"
    );
}

#[test]
fn input_should_migrate_if_the_class_member_and_class_is_transformed_in_advance() {
    let fake_downlevel_pre_transform = |sf: P<SourceFile>, emit_ctx: P<EmitContext>| -> P<SourceFile> {
        let factory = emit_ctx.factory.as_node_factory().clone();
        let f_cb = factory.clone();
        let visit_fn: tsrs_ast::VisitFn = Rc::new(move |visitor, node: P<Node>| {
            if is_arrow_function(node) {
                let af = node.as_arrow_function();
                return Some(f_cb.update_arrow_function(
                    node,
                    node.modifiers(),
                    af.type_parameters(),
                    af.parameters(),
                    af.type_(),
                    af.full_signature(),
                    af.equals_greater_than_token(),
                    Some(f_cb.new_block(f_cb.new_node_list(Vec::new()), false)),
                ));
            }
            visitor.visit_each_child(Some(node))
        });
        let mut nv = new_node_visitor(Some(visit_fn), Some(factory), NodeVisitorHooks::default());
        nv.visit_each_child(Some(sf.as_node()))
            .map_or(sf, |n| n.as_source_file_p())
    };

    let result = transform(
        r"
        import {input, Directive} from '@angular/core';

        @Directive({})
        class MyDir {
          someInput = input({transform: () => {}});
        }
      ",
        false,
        Some(&fake_downlevel_pre_transform),
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
        __decorate([
          i0.Input({ isSignal: true, alias: "someInput", required: false })
          ], MyDir.prototype, "someInput", void 0);
      "#
        )),
        "actual:\n{result}"
    );
}

// ============================================================================
// describe('model()')
// ============================================================================

#[test]
fn model_should_add_input_and_output_decorators_for_a_model_input() {
    let result = transform(
        r"
        import {model, Directive} from '@angular/core';

        @Directive({})
        class MyDir {
          value = model(0);
        }
      ",
        false,
        None,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
        __decorate([
          i0.Input({ isSignal: true, alias: "value", required: false }),
          i0.Output("valueChange")
        ], MyDir.prototype, "value", void 0);
      "#
        )),
        "actual:\n{result}"
    );
}

#[test]
fn model_should_add_input_and_output_decorators_for_a_required_model_input() {
    let result = transform(
        r"
        import {model, Directive} from '@angular/core';

        @Directive({})
        class MyDir {
          value = model.required<string>();
        }
      ",
        false,
        None,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
        __decorate([
          i0.Input({ isSignal: true, alias: "value", required: true }),
          i0.Output("valueChange")
        ], MyDir.prototype, "value", void 0);
      "#
        )),
        "actual:\n{result}"
    );
}

#[test]
fn model_should_add_input_and_output_decorators_for_an_aliased_model_input() {
    let result = transform(
        r#"
        import {model, Directive} from '@angular/core';

        @Directive({})
        class MyDir {
          value = model(null, {alias: "alias"});
          value2 = model.required<string>({alias: "alias2"});
        }
      "#,
        false,
        None,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
        __decorate([
          i0.Input({ isSignal: true, alias: "alias", required: false }),
          i0.Output("aliasChange")
        ], MyDir.prototype, "value", void 0);
        __decorate([
          i0.Input({ isSignal: true, alias: "alias2", required: true }),
          i0.Output("alias2Change")
        ], MyDir.prototype, "value2", void 0);
      "#
        )),
        "actual:\n{result}"
    );
}

#[test]
fn model_should_not_transform_model_inputs_with_an_existing_input_decorator() {
    let result = transform(
        r"
        import {Input, model, Directive} from '@angular/core';

        @Directive({})
        class MyDir {
          @Input() value = model.required<string>();
        }
      ",
        false,
        None,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
        __decorate([
          Input()
          ], MyDir.prototype, "value", void 0);
      "#
        )),
        "actual:\n{result}"
    );
}

#[test]
fn model_should_not_transform_model_inputs_with_an_existing_output_decorator() {
    let result = transform(
        r"
        import {Output, model, Directive} from '@angular/core';

        @Directive({})
        class MyDir {
          @Output() value = model<string>();
        }
      ",
        false,
        None,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
        __decorate([
          Output()
          ], MyDir.prototype, "value", void 0);
      "#
        )),
        "actual:\n{result}"
    );
}

#[test]
fn model_should_preserve_existing_decorators_applied_on_model_input_fields() {
    let result = transform(
        r"
        import {model, Directive} from '@angular/core';

        declare const MyCustomDecorator: any;

        @Directive({})
        class MyDir {
          @MyCustomDecorator() value = model.required<string>({});
        }
      ",
        false,
        None,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
        __decorate([
          i0.Input({ isSignal: true, alias: "value", required: true }),
          i0.Output("valueChange"),
          MyCustomDecorator()
        ], MyDir.prototype, "value", void 0);
      "#
        )),
        "actual:\n{result}"
    );
}

#[test]
fn model_should_work_with_decorator_downleveling_post_transform() {
    let result = transform(
        r"
            import {model, Directive} from '@angular/core';

            @Directive({})
            class MyDir {
              someInput = model(0);
            }
          ",
        true,
        None,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
        static propDecorators = {
          someInput: [{ type: i0.Input, args: [{ isSignal: true, alias: "someInput", required: false },] }, { type: i0.Output, args: ["someInputChange",] }]
        };
      "#
        )),
        "actual:\n{result}"
    );
}

// ============================================================================
// describe('output()')
// ============================================================================

#[test]
fn output_should_insert_an_output_decorator() {
    let result = transform(
        r"
        import {output, Directive} from '@angular/core';

        @Directive({})
        class MyDir {
          someInput = output();
        }
      ",
        false,
        None,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
        __decorate([
          i0.Output("someInput")
          ], MyDir.prototype, "someInput", void 0);
      "#
        )),
        "actual:\n{result}"
    );
}

#[test]
fn output_should_insert_an_output_decorator_with_aliases() {
    let result = transform(
        r"
        import {output, Directive} from '@angular/core';

        @Directive({})
        class MyDir {
          someInput = output({alias: 'someAlias'});
        }
      ",
        false,
        None,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
        __decorate([
          i0.Output("someAlias")
          ], MyDir.prototype, "someInput", void 0);
      "#
        )),
        "actual:\n{result}"
    );
}

#[test]
fn output_should_not_change_an_existing_output_decorator() {
    let result = transform(
        r"
        import {output, Output, Directive} from '@angular/core';

        const bla = 'some string';

        @Directive({})
        class MyDir {
          @Output(bla) someInput = output({});
        }
      ",
        false,
        None,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
        __decorate([
          Output(bla)
          ], MyDir.prototype, "someInput", void 0);
      "#
        )),
        "actual:\n{result}"
    );
}

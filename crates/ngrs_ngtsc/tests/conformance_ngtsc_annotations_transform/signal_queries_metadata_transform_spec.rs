//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/transform/jit/test/signal_queries_metadata_transform_spec.ts`.

use std::sync::Arc;

use indexmap::IndexMap;
use ngrs_ngtsc::imports::ImportedSymbolsTracker;
use ngrs_ngtsc::reflection::TypeScriptReflectionHost;
use ngrs_ngtsc::transform::{
    downlevel_decorators_transform_with_program, emit_transformed_js_with_program,
    initializer_api_jit_transform,
};
use tsrs_core::collections::OrderedMap;
use tsrs_core::{CompilerOptions, ModuleKind, ModuleResolutionKind, ScriptTarget, Tristate};
use tsrs_printer::new_emit_context;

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
export declare const Component: any;

export declare const ViewChild: any;
export declare const ViewChildren: any;
export declare const ContentChild: any;
export declare const ContentChildren: any;

export declare const viewChild: any;
export declare const viewChildren: any;
export declare const contentChild: any;
export declare const contentChildren: any;
";

fn transform(contents: &str, post_downlevel_decorators_transform: bool) -> String {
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

    let mut current_sf = initializer_api_jit_transform(
        test_file,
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

#[test]
fn should_add_view_child_decorator_for_a_signal_view_child() {
    let result = transform(
        r"
      import {viewChild, Component} from '@angular/core';

      @Component({})
      class MyDir {
        el = viewChild('el');
      }
    ",
        false,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
      __decorate([
        i0.ViewChild('el', { isSignal: true })
      ], MyDir.prototype, "el", void 0);
    "#
        )),
        "actual:\n{result}"
    );
}

#[test]
fn should_add_view_child_decorator_for_a_required_view_child() {
    let result = transform(
        r"
      import {viewChild, Component} from '@angular/core';

      @Component({})
      class MyDir {
        el = viewChild.required('el');
      }
    ",
        false,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
      __decorate([
        i0.ViewChild('el', { isSignal: true })
      ], MyDir.prototype, "el", void 0);
    "#
        )),
        "actual:\n{result}"
    );
}

#[test]
fn should_add_view_child_decorator_for_view_child_with_read_option() {
    let result = transform(
        r"
      import {viewChild, Component} from '@angular/core';
      import * as bla from '@angular/core';

      const SomeToken = null!;

      @Component({})
      class MyDir {
        el = viewChild('el', {read: SomeToken});
        el2 = viewChild('el', {read: bla.Component});
      }
    ",
        false,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
      __decorate([
        bla.ViewChild('el', { ...{ read: SomeToken }, isSignal: true })
        ], MyDir.prototype, "el", void 0);
    "#
        )),
        "actual:\n{result}"
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
      __decorate([
        bla.ViewChild('el', { ...{ read: bla.Component }, isSignal: true })
        ], MyDir.prototype, "el2", void 0);
  "#
        )),
        "actual:\n{result}"
    );
}

#[test]
fn should_add_content_child_decorator_for_signal_queries_with_descendants_option() {
    let result = transform(
        r"
      import {contentChild, Directive} from '@angular/core';

      class X {}

      @Directive({})
      class MyDir {
        el = contentChild(X, {descendants: true});
      }
    ",
        false,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
      __decorate([
        i0.ContentChild(X, { ...{ descendants: true }, isSignal: true })
      ], MyDir.prototype, "el", void 0);
    "#
        )),
        "actual:\n{result}"
    );
}

#[test]
fn should_not_transform_decorators_for_non_signal_queries() {
    let result = transform(
        r"
      import {ViewChildren, viewChild, Component} from '@angular/core';

      @Component({})
      class MyDir {
        el = viewChild('el');
        @ViewChild('el', {someOptionIndicatingThatNothingChanged: true}) nonSignalQuery: any = null;
      }
    ",
        false,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
      __decorate([
        i0.ViewChild('el', { isSignal: true })
        ], MyDir.prototype, "el", void 0);
      __decorate([
        ViewChild('el', { someOptionIndicatingThatNothingChanged: true })
        ], MyDir.prototype, "nonSignalQuery", void 0);
    "#
        )),
        "actual:\n{result}"
    );
}

#[test]
fn should_not_transform_signal_queries_with_an_existing_decorator() {
    let result = transform(
        r"
        import {contentChildren, ContentChildren, Directive} from '@angular/core';

        @Directive({})
        class MyDir {
          @ContentChildren('els', {isSignal: true}) els = contentChildren('els');
        }
      ",
        false,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
      __decorate([
        ContentChildren('els', { isSignal: true })
        ], MyDir.prototype, "els", void 0);
      "#
        )),
        "actual:\n{result}"
    );
}

#[test]
fn should_preserve_existing_decorators_applied_on_signal_inputs_fields() {
    let result = transform(
        r"
        import {contentChild, Directive} from '@angular/core';

        declare const MyCustomDecorator: any;

        @Directive({})
        class MyDir {
          @MyCustomDecorator() bla = contentChild('el', {descendants: false});
        }
      ",
        false,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r#"
      __decorate([
        i0.ContentChild('el', { ...{ descendants: false }, isSignal: true }),
        MyCustomDecorator()
        ], MyDir.prototype, "bla", void 0);
      "#
        )),
        "actual:\n{result}"
    );
}

#[test]
fn should_work_with_decorator_downleveling_post_transform() {
    let result = transform(
        r"
      import {viewChild, Component} from '@angular/core';

      class X {}

      @Component({})
      class MyDir {
        el = viewChild('el', {read: X});
      }
    ",
        true,
    );
    assert!(
        result.contains(&omit_leading_whitespace(
            r"
      static propDecorators = {
        el: [{ type: i0.ViewChild, args: ['el', { ...{ read: X }, isSignal: true },] }]
      };
    "
        )),
        "actual:\n{result}"
    );
}

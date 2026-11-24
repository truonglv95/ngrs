//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/annotations/common/test/metadata_spec.ts`.

use ngrs_ngtsc::annotations::common::{compile_class_metadata, extract_class_metadata};
use ngrs_ngtsc::file_system::absolute_from;
use ngrs_ngtsc::reflection::TypeScriptReflectionHost;
use ngrs_ngtsc::translator::{
    ImportManager, TranslatorOptions, default_translator_emit_context,
    preset_import_manager_force_namespace_imports, translate_statement,
};
use pretty_assertions::assert_eq;
use tsrs_core::{CompilerOptions, NewLineKind, ScriptTarget, Tristate};
use tsrs_printer::{PrintHandlers, PrinterOptions, new_printer};

use crate::test_helpers_2::{get_class_declaration, make_program};

const CORE_DTS: &str = r"
export declare function Input(...args: any[]): any;
export declare function Inject(...args: any[]): any;
export declare function Component(...args: any[]): any;
export declare function Directive(...args: any[]): any;
export declare class Injector {}
";

fn collapse_whitespace(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_ws = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !in_ws {
                out.push(' ');
                in_ws = true;
            }
        } else {
            in_ws = false;
            out.push(ch);
        }
    }
    out.trim_end().to_owned()
}

fn compile_and_print(contents: &str, experimental_decorators: bool) -> String {
    let opts = CompilerOptions {
        target: ScriptTarget::ES2015,
        experimental_decorators: if experimental_decorators {
            Tristate::True
        } else {
            Tristate::False
        },
        ..CompilerOptions::default()
    };
    let out = make_program(
        &[
            ("/node_modules/@angular/core/index.d.ts", CORE_DTS),
            ("/index.ts", contents),
        ],
        Some(opts),
        true,
    );
    let host = TypeScriptReflectionHost::from_program(out.program);
    let target = get_class_declaration(out.program, "/index.ts", "Target");
    let Some(call) = extract_class_metadata(target.node, &host, false, false)
        .expect("extract_class_metadata should not fail")
    else {
        return String::new();
    };

    let sf = out
        .program
        .get_source_file(absolute_from("/index.ts").as_str())
        .unwrap();
    let mut im = ImportManager::new(preset_import_manager_force_namespace_imports());
    let stmt = compile_class_metadata(&call).to_stmt();
    let emit_ctx = default_translator_emit_context();
    let ts_stmt = translate_statement(
        sf,
        &stmt,
        &mut im,
        TranslatorOptions {
            emit_context: Some(emit_ctx),
            ..TranslatorOptions::default()
        },
    );
    let printer_opts = PrinterOptions {
        new_line: NewLineKind::LF,
        never_ascii_escape: true,
        terminate_unterminated_literals: true,
        ..PrinterOptions::default()
    };
    let mut printer = new_printer(printer_opts, PrintHandlers::default(), Some(emit_ctx));
    let res = printer.emit(ts_stmt, Some(sf));
    collapse_whitespace(&res)
}

#[test]
fn should_convert_decorated_class_metadata() {
    let res = compile_and_print(
        r"
    import {Component} from '@angular/core';

    @Component('metadata') class Target {}
    ",
        true,
    );
    assert_eq!(
        res,
        r#"((): any => { (typeof ngDevMode === "undefined" || ngDevMode) && i0.ɵsetClassMetadata(Target, [{ type: Component, args: ['metadata'] }], null, null); })();"#
    );
}

#[test]
fn should_convert_namespaced_decorated_class_metadata() {
    let res = compile_and_print(
        r"
    import * as core from '@angular/core';

    @core.Component('metadata') class Target {}
    ",
        true,
    );
    assert_eq!(
        res,
        r#"((): any => { (typeof ngDevMode === "undefined" || ngDevMode) && i0.ɵsetClassMetadata(Target, [{ type: core.Component, args: ['metadata'] }], null, null); })();"#
    );
}

#[test]
fn should_convert_decorated_class_constructor_parameter_metadata() {
    let res = compile_and_print(
        r"
    import {Component, Inject, Injector} from '@angular/core';
    const FOO = 'foo';

    @Component('metadata') class Target {
      constructor(@Inject(FOO) foo: any, bar: Injector) {}
    }
    ",
        true,
    );
    assert!(
        res.contains(
            "(): any => [{ type: undefined, decorators: [{ type: Inject, args: [FOO] }] }, { type: i0.Injector }], null);"
        ),
        "actual: {res}"
    );
}

#[test]
fn should_convert_decorated_field_metadata() {
    let res = compile_and_print(
        r"
    import {Component, Input} from '@angular/core';

    @Component('metadata') class Target {
      @Input() foo: string;

      @Input('value') bar: string;

      notDecorated: string;
    }
    ",
        true,
    );
    assert!(
        res.contains("{ foo: [{ type: Input }], bar: [{ type: Input, args: ['value'] }] })"),
        "actual: {res}"
    );
}

#[test]
fn should_convert_decorated_field_getter_setter_metadata() {
    let res = compile_and_print(
        r"
    import {Component, Input} from '@angular/core';

    @Component('metadata') class Target {
      @Input() get foo() { return this._foo; }
      set foo(value: string) { this._foo = value; }
      private _foo: string;

      get bar() { return this._bar; }
      @Input('value') set bar(value: string) { this._bar = value; }
      private _bar: string;
    }
    ",
        true,
    );
    assert!(
        res.contains("{ foo: [{ type: Input }], bar: [{ type: Input, args: ['value'] }] })"),
        "actual: {res}"
    );
}

#[test]
fn should_not_convert_non_angular_decorators_to_metadata() {
    let res = compile_and_print(
        r"
    declare function NotAComponent(...args: any[]): any;

    @NotAComponent('metadata') class Target {}
    ",
        true,
    );
    assert_eq!(res, "");
}

#[test]
fn should_preserve_quotes_around_class_member_names() {
    let res = compile_and_print(
        r"
        import {Component, Input} from '@angular/core';

        @Component('metadata') class Target {
          @Input() 'has-dashes-in-name' = 123;
          @Input() noDashesInName = 456;
        }
      ",
        true,
    );
    assert!(
        res.contains(
            r#"{ "has-dashes-in-name": [{ type: Input }], noDashesInName: [{ type: Input }] })"#
        ),
        "actual: {res}"
    );
}

#[test]
fn should_not_emit_metadata_for_ecmascript_private_fields() {
    let res = compile_and_print(
        r"
        import {Directive, Input} from '@angular/core';

         @Directive() class Target {
          @Input() #privateName = 123;
          @Input() publicName = 456;
        }
      ",
        false,
    );
    assert!(
        res.contains("{ publicName: [{ type: Input }] })"),
        "actual: {res}"
    );
}

//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/transform/jit/test/downlevel_decorators_transform_spec.ts`.

use std::rc::Rc;

use indexmap::IndexMap;
use ngrs_ngtsc::diagnostics::NgDiagnostic;
use ngrs_ngtsc::reflection::TypeScriptReflectionHost;
use ngrs_ngtsc::transform::{
    downlevel_decorators_transform_with_program, emit_transformed_js_with_program,
};
use pretty_assertions::assert_eq;
use tsrs_ast::{
    Node, NodeVisitorHooks, SourceFile, is_class_declaration, is_decorator, new_node_visitor,
};
use tsrs_compiler::Program;
use tsrs_core::{
    CompilerOptions, ModuleKind, ModuleResolutionKind, NewLineKind, P, ScriptTarget, Tristate,
};
use tsrs_printer::{EmitContext, PrintHandlers, PrinterOptions, new_emit_context, new_printer};

use crate::test_helpers_1::{
    create_vfs_program, dedent, emit_file_with_pre_transformed_sf, omit_leading_whitespace,
};

const DOM_GLOBALS_DTS: &str = r"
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
    interface TypedPropertyDescriptor<T> {
        enumerable?: boolean;
        configurable?: boolean;
        writable?: boolean;
        value?: T;
        get?: () => T;
        set?: (value: T) => void;
    }
    class HTMLElement {}
    class Document {}
}
export {};
";

type PreTransformFn = dyn Fn(P<SourceFile>, P<EmitContext>) -> P<SourceFile>;

struct DownlevelHarness {
    files: IndexMap<String, String>,
    diagnostics: Vec<NgDiagnostic>,
    is_closure_enabled: bool,
}

impl DownlevelHarness {
    fn new() -> Self {
        let mut files = IndexMap::new();
        files.insert("/dom_globals.d.ts".to_owned(), DOM_GLOBALS_DTS.to_owned());
        Self {
            files,
            diagnostics: Vec::new(),
            is_closure_enabled: false,
        }
    }

    fn write_file(&mut self, path: &str, contents: &str) {
        let normalized = if path.starts_with('/') {
            path.to_owned()
        } else {
            format!("/{path}")
        };
        self.files.insert(normalized, contents.to_owned());
    }

    fn default_options() -> CompilerOptions {
        CompilerOptions {
            module: ModuleKind::COMMON_JS,
            module_resolution: ModuleResolutionKind::NODE10,
            import_helpers: Tristate::True,
            target: ScriptTarget::ES2017,
            declaration: Tristate::True,
            experimental_decorators: Tristate::True,
            emit_decorator_metadata: Tristate::False,
            no_lib: Tristate::True,
            single_threaded: Tristate::True,
            ..CompilerOptions::default()
        }
    }

    fn transform(&mut self, contents: &str) -> (String, Option<String>) {
        self.transform_with_options(contents, Self::default_options(), &[])
    }

    fn transform_with_options(
        &mut self,
        contents: &str,
        options: CompilerOptions,
        pre_transformers: &[&PreTransformFn],
    ) -> (String, Option<String>) {
        self.write_file("/test.ts", contents);
        let program = create_vfs_program(
            &self.files,
            vec!["/test.ts".to_owned(), "/dom_globals.d.ts".to_owned()],
            options,
            false,
        );
        let test_file = program
            .get_source_file("/test.ts")
            .expect("expected /test.ts");
        let reflection_host = TypeScriptReflectionHost::from_program(program);
        let emit_ctx = new_emit_context();

        let mut current_sf = test_file;
        for pre in pre_transformers {
            current_sf = pre(current_sf, emit_ctx);
        }
        current_sf = downlevel_decorators_transform_with_program(
            current_sf,
            Some(program),
            &reflection_host,
            &mut self.diagnostics,
            false,
            self.is_closure_enabled,
            None,
            None,
            Some(emit_ctx),
        );

        let (raw_js, raw_dts) = emit_file_with_pre_transformed_sf(
            program,
            test_file,
            current_sf,
            emit_ctx,
            &mut self.diagnostics,
        );
        (
            omit_leading_whitespace(&raw_js),
            raw_dts.map(|d| omit_leading_whitespace(&d)),
        )
    }

    fn create_program_for_files(&self, root_files: Vec<String>) -> &'static Program {
        let options = CompilerOptions {
            module_resolution: ModuleResolutionKind::NODE_NEXT,
            import_helpers: Tristate::True,
            module: ModuleKind::ES_NEXT,
            target: ScriptTarget::ES_NEXT,
            declaration: Tristate::False,
            experimental_decorators: Tristate::True,
            emit_decorator_metadata: Tristate::False,
            no_lib: Tristate::True,
            single_threaded: Tristate::True,
            ..CompilerOptions::default()
        };
        create_vfs_program(&self.files, root_files, options, false)
    }
}

#[test]
fn should_downlevel_decorators_for_injectable_decorated_class() {
    let mut h = DownlevelHarness::new();
    let (output, _) = h.transform(
        r"
       import {Injectable} from '@angular/core';

       export class ClassInject {};

       @Injectable()
       export class MyService {
         constructor(v: ClassInject) {}
       }
     ",
    );
    assert_eq!(h.diagnostics.len(), 0);
    assert!(
        output.contains(&dedent(
            r"
       MyService.ctorParameters = () => [
           { type: ClassInject }
       ];
       exports.MyService = MyService = tslib_1.__decorate([
        (0, core_1.Injectable)()
       ], MyService);
       "
        )),
        "actual:\n{output}"
    );
}

#[test]
fn should_downlevel_decorators_for_directive_decorated_class() {
    let mut h = DownlevelHarness::new();
    let (output, _) = h.transform(
        r"
       import {Directive} from '@angular/core';

       export class ClassInject {};

       @Directive()
       export class MyDir {
         constructor(v: ClassInject) {}
       }
     ",
    );
    assert_eq!(h.diagnostics.len(), 0);
    assert!(
        output.contains(&dedent(
            r"
       MyDir.ctorParameters = () => [
           { type: ClassInject }
       ];
       exports.MyDir = MyDir = tslib_1.__decorate([
        (0, core_1.Directive)()
       ], MyDir);
       "
        )),
        "actual:\n{output}"
    );
}

#[test]
fn should_downlevel_decorators_for_component_decorated_class() {
    let mut h = DownlevelHarness::new();
    let (output, _) = h.transform(
        r"
       import {Component} from '@angular/core';

       export class ClassInject {};

       @Component({template: 'hello'})
       export class MyComp {
         constructor(v: ClassInject) {}
       }
     ",
    );
    assert_eq!(h.diagnostics.len(), 0);
    assert!(
        output.contains(&dedent(
            r"
       MyComp.ctorParameters = () => [
         { type: ClassInject }
       ];
       exports.MyComp = MyComp = tslib_1.__decorate([
        (0, core_1.Component)({ template: 'hello' })
       ], MyComp);"
        )),
        "actual:\n{output}"
    );
}

#[test]
fn should_downlevel_decorators_for_pipe_decorated_class() {
    let mut h = DownlevelHarness::new();
    let (output, _) = h.transform(
        r"
       import {Pipe} from '@angular/core';

       export class ClassInject {};

       @Pipe({selector: 'hello'})
       export class MyPipe {
         constructor(v: ClassInject) {}
       }
     ",
    );
    assert_eq!(h.diagnostics.len(), 0);
    assert!(
        output.contains(&dedent(
            r"
       MyPipe.ctorParameters = () => [
         { type: ClassInject }
       ];
       exports.MyPipe = MyPipe = tslib_1.__decorate([
        (0, core_1.Pipe)({ selector: 'hello' })
       ], MyPipe);
       "
        )),
        "actual:\n{output}"
    );
}

#[test]
fn should_not_downlevel_non_angular_class_decorators() {
    let mut h = DownlevelHarness::new();
    let (output, _) = h.transform(
        r"
       @SomeUnknownDecorator()
       export class MyClass {}
     ",
    );
    assert_eq!(h.diagnostics.len(), 0);
    assert!(
        output.contains(&dedent(
            r"
       exports.MyClass = MyClass = tslib_1.__decorate([
         SomeUnknownDecorator()
       ], MyClass);
     "
        )),
        "actual:\n{output}"
    );
    assert!(!output.contains("MyClass.decorators"));
}

#[test]
fn should_not_downlevel_non_angular_class_decorators_generated_by_a_builder() {
    let mut h = DownlevelHarness::new();
    let (output, _) = h.transform(
        r"
       @DecoratorBuilder().customClassDecorator
       export class MyClass {}
     ",
    );
    assert_eq!(h.diagnostics.len(), 0);
    assert!(
        output.contains(&dedent(
            r"
       exports.MyClass = MyClass = tslib_1.__decorate([
         DecoratorBuilder().customClassDecorator
       ], MyClass);
     "
        )),
        "actual:\n{output}"
    );
    assert!(!output.contains("MyClass.decorators"));
}

#[test]
fn should_downlevel_angular_decorated_class_member() {
    let mut h = DownlevelHarness::new();
    let (output, _) = h.transform(
        r"
       import {Input} from '@angular/core';

       export class MyDir {
         @Input() disabled: boolean = false;
       }
     ",
    );
    assert_eq!(h.diagnostics.len(), 0);
    assert!(
        output.contains(&dedent(
            r"
       MyDir.propDecorators = {
         disabled: [{ type: core_1.Input }]
       };
     "
        )),
        "actual:\n{output}"
    );
    assert!(!output.contains("tslib"), "actual:\n{output}");
}

#[test]
fn should_not_downlevel_class_member_with_unknown_decorator() {
    let mut h = DownlevelHarness::new();
    let (output, _) = h.transform(
        r"
       export class MyDir {
         @SomeDecorator() disabled: boolean = false;
       }
     ",
    );
    assert_eq!(h.diagnostics.len(), 0);
    assert!(
        output.contains(&dedent(
            r#"
       tslib_1.__decorate([
         SomeDecorator()
       ], MyDir.prototype, "disabled", void 0);
     "#
        )),
        "actual:\n{output}"
    );
    assert!(!output.contains("MyClass.propDecorators"));
}

#[test]
fn should_not_duplicate_constructor_parameters_for_classes_part_of_constructor_body() {
    let mut h = DownlevelHarness::new();
    let (output, _) = h.transform(
        r"
       import {Injectable} from '@angular/core';

       export class ZoneToken {}

       @Injectable()
       export class Wrapper {
         constructor(y: ZoneToken) {
           @Injectable()
           class ShouldBeProcessed {
             constructor(x: ZoneToken) {}
           }
         }
       }
     ",
    );
    assert_eq!(h.diagnostics.len(), 0);
    assert!(
        output.contains(&dedent(
            r"
      let Wrapper = class Wrapper {
        constructor(y) {
          let ShouldBeProcessed = class ShouldBeProcessed {
            constructor(x) { }
          };
          ShouldBeProcessed.ctorParameters = () => [
            { type: ZoneToken }
          ];
          ShouldBeProcessed = tslib_1.__decorate([
            (0, core_1.Injectable)()
          ], ShouldBeProcessed);
        }
      };
      exports.Wrapper = Wrapper;
    "
        )),
        "actual:\n{output}"
    );
}

#[test]
fn should_downlevel_angular_decorated_class_member_but_not_preserve_type() {
    let mut h = DownlevelHarness::new();
    h.write_file("/other-file.ts", "export class MyOtherClass {}");
    let (output, _) = h.transform(
        r"
       import {Input} from '@angular/core';
       import {MyOtherClass} from './other-file';

       export class MyDir {
         @Input() trigger: HTMLElement;
         @Input() fromOtherFile: MyOtherClass;
       }
     ",
    );
    assert_eq!(h.diagnostics.len(), 0);
    assert!(
        output.contains(&dedent(
            r"
       MyDir.propDecorators = {
         trigger: [{ type: core_1.Input }],
         fromOtherFile: [{ type: core_1.Input }]
       };
     "
        )),
        "actual:\n{output}"
    );
    assert!(!output.contains("HTMLElement"), "actual:\n{output}");
    assert!(!output.contains("MyOtherClass"), "actual:\n{output}");
}

#[test]
fn should_capture_constructor_type_metadata_with_emit_decorator_metadata_enabled() {
    let mut h = DownlevelHarness::new();
    h.write_file("/other-file.ts", "export class MyOtherClass {}");
    let mut opts = DownlevelHarness::default_options();
    opts.emit_decorator_metadata = Tristate::True;
    let (output, _) = h.transform_with_options(
        r"
       import {Directive} from '@angular/core';
       import {MyOtherClass} from './other-file';

       @Directive()
       export class MyDir {
         constructor(other: MyOtherClass) {}
       }
     ",
        opts,
        &[],
    );
    assert_eq!(h.diagnostics.len(), 0);
    assert!(
        output.contains(r#"const other_file_1 = require("./other-file");"#),
        "actual:\n{output}"
    );
    assert!(
        output.contains(&dedent(
            r#"
       MyDir.ctorParameters = () => [
         { type: other_file_1.MyOtherClass }
       ];
       exports.MyDir = MyDir = tslib_1.__decorate([
        (0, core_1.Directive)(),
        tslib_1.__metadata("design:paramtypes", [other_file_1.MyOtherClass])
       ], MyDir);
     "#
        )),
        "actual:\n{output}"
    );
}

#[test]
fn should_capture_constructor_type_metadata_with_emit_decorator_metadata_disabled() {
    let mut h = DownlevelHarness::new();
    h.write_file("/other-file.ts", "export class MyOtherClass {}");
    let mut opts = DownlevelHarness::default_options();
    opts.emit_decorator_metadata = Tristate::False;
    let (output, dts_output) = h.transform_with_options(
        r"
       import {Directive} from '@angular/core';
       import {MyOtherClass} from './other-file';

       @Directive()
       export class MyDir {
         constructor(other: MyOtherClass) {}
       }
     ",
        opts,
        &[],
    );
    assert_eq!(h.diagnostics.len(), 0);
    assert!(
        output.contains(r#"const other_file_1 = require("./other-file");"#),
        "actual:\n{output}"
    );
    assert!(
        output.contains(&dedent(
            r"
       MyDir.ctorParameters = () => [
         { type: other_file_1.MyOtherClass }
       ];
       exports.MyDir = MyDir = tslib_1.__decorate([
        (0, core_1.Directive)()
       ], MyDir);
     "
        )),
        "actual:\n{output}"
    );
    assert!(dts_output.as_deref().unwrap_or("").contains("import"));
}

#[test]
fn should_properly_serialize_constructor_parameter_with_external_qualified_name_type() {
    let mut h = DownlevelHarness::new();
    h.write_file("/other-file.ts", "export class MyOtherClass {}");
    let (output, _) = h.transform(
        r"
       import {Directive} from '@angular/core';
       import * as externalFile from './other-file';

       @Directive()
       export class MyDir {
         constructor(other: externalFile.MyOtherClass) {}
       }
     ",
    );
    assert_eq!(h.diagnostics.len(), 0);
    assert!(
        output.contains(r#"const externalFile = tslib_1.__importStar(require("./other-file"));"#),
        "actual:\n{output}"
    );
    assert!(
        output.contains(&dedent(
            r"
       MyDir.ctorParameters = () => [
         { type: externalFile.MyOtherClass }
       ];
       exports.MyDir = MyDir = tslib_1.__decorate([
        (0, core_1.Directive)()
       ], MyDir);
     "
        )),
        "actual:\n{output}"
    );
}

#[test]
fn should_properly_serialize_constructor_parameter_with_local_qualified_name_type() {
    let mut h = DownlevelHarness::new();
    let (output, _) = h.transform(
        r"
       import {Directive} from '@angular/core';

       namespace other {
         export class OtherClass {}
       };

       @Directive()
       export class MyDir {
         constructor(other: other.OtherClass) {}
       }
     ",
    );
    assert_eq!(h.diagnostics.len(), 0);
    assert!(output.contains("var other;"), "actual:\n{output}");
    assert!(
        output.contains(&dedent(
            r"
       MyDir.ctorParameters = () => [
         { type: other.OtherClass }
       ];
       exports.MyDir = MyDir = tslib_1.__decorate([
        (0, core_1.Directive)()
       ], MyDir);
     "
        )),
        "actual:\n{output}"
    );
}

#[test]
fn should_properly_downlevel_constructor_parameter_decorators() {
    let mut h = DownlevelHarness::new();
    let (output, _) = h.transform(
        r"
       import {Inject, Directive, DOCUMENT} from '@angular/core';

       @Directive()
       export class MyDir {
         constructor(@Inject(DOCUMENT) document: Document) {}
       }
     ",
    );
    assert_eq!(h.diagnostics.len(), 0);
    assert!(
        output.contains(&dedent(
            r"
       MyDir.ctorParameters = () => [
         { type: Document, decorators: [{ type: core_1.Inject, args: [core_1.DOCUMENT,] }] }
       ];
       exports.MyDir = MyDir = tslib_1.__decorate([
        (0, core_1.Directive)()
       ], MyDir);
     "
        )),
        "actual:\n{output}"
    );
}

#[test]
fn should_properly_downlevel_constructor_parameters_with_union_type() {
    let mut h = DownlevelHarness::new();
    let (output, _) = h.transform(
        r"
       import {Optional, Directive, NgZone} from '@angular/core';

       @Directive()
       export class MyDir {
         constructor(@Optional() ngZone: NgZone|null) {}
       }
     ",
    );
    assert_eq!(h.diagnostics.len(), 0);
    assert!(
        output.contains(&dedent(
            r"
       MyDir.ctorParameters = () => [
         { type: core_1.NgZone, decorators: [{ type: core_1.Optional }] }
       ];
       exports.MyDir = MyDir = tslib_1.__decorate([
        (0, core_1.Directive)()
       ], MyDir);
     "
        )),
        "actual:\n{output}"
    );
}

#[test]
fn should_add_nocollapse_if_closure_compiler_is_enabled() {
    let mut h = DownlevelHarness::new();
    h.is_closure_enabled = true;
    let (output, _) = h.transform(
        r"
       import {Directive} from '@angular/core';

       export class ClassInject {};

       @Directive()
       export class MyDir {
         constructor(v: ClassInject) {}
       }
     ",
    );
    assert_eq!(h.diagnostics.len(), 0);
    assert!(
        output.contains(&dedent(
            r"
      exports.MyDir = MyDir = tslib_1.__decorate([
        (0, core_1.Directive)()
        ], MyDir);
     "
        )),
        "actual:\n{output}"
    );
    assert!(
        output.contains(&dedent(
            r"
       /**
        * @type {function(): !Array<(null|{
        *   type: ?,
        *   decorators: (undefined|!Array<{type: !Function, args: (undefined|!Array<?>)}>),
        * })>}
        * @nocollapse
        */
        MyDir.ctorParameters = () => [
         { type: ClassInject }
       ];
     "
        )),
        "actual:\n{output}"
    );
}

#[test]
fn should_not_retain_unused_type_imports_due_to_decorator_downleveling_with_emit_decorator_metadata_enabled()
{
    let mut h = DownlevelHarness::new();
    h.write_file(
        "/external.ts",
        r"
       export class ErrorHandler {}
       export class ClassInject {}
     ",
    );
    let mut opts = DownlevelHarness::default_options();
    opts.module = ModuleKind::ES2015;
    opts.emit_decorator_metadata = Tristate::True;
    let (output, _) = h.transform_with_options(
        r"
       import {Directive, Inject} from '@angular/core';
       import {ErrorHandler, ClassInject} from './external';

       export class MyDir {
         private _errorHandler: ErrorHandler;
         constructor(@Inject(ClassInject) i: ClassInject) {}
       }
     ",
        opts,
        &[],
    );
    assert_eq!(h.diagnostics.len(), 0);
    assert!(!output.contains("Directive"), "actual:\n{output}");
    assert!(!output.contains("ErrorHandler"), "actual:\n{output}");
}

#[test]
fn should_not_retain_unused_type_imports_due_to_decorator_downleveling_with_emit_decorator_metadata_disabled()
{
    let mut h = DownlevelHarness::new();
    h.write_file(
        "/external.ts",
        r"
       export class ErrorHandler {}
       export class ClassInject {}
     ",
    );
    let mut opts = DownlevelHarness::default_options();
    opts.module = ModuleKind::ES2015;
    opts.emit_decorator_metadata = Tristate::False;
    let (output, _) = h.transform_with_options(
        r"
       import {Directive, Inject} from '@angular/core';
       import {ErrorHandler, ClassInject} from './external';

       export class MyDir {
         private _errorHandler: ErrorHandler;
         constructor(@Inject(ClassInject) i: ClassInject) {}
       }
     ",
        opts,
        &[],
    );
    assert_eq!(h.diagnostics.len(), 0);
    assert!(!output.contains("Directive"), "actual:\n{output}");
    assert!(!output.contains("ErrorHandler"), "actual:\n{output}");
}

#[test]
fn should_not_generate_invalid_reference_due_to_conflicting_parameter_name() {
    let mut h = DownlevelHarness::new();
    h.write_file(
        "/external.ts",
        r"
       export class Dep {
         greet() {}
       }
     ",
    );
    let mut opts = DownlevelHarness::default_options();
    opts.emit_decorator_metadata = Tristate::False;
    let (output, _) = h.transform_with_options(
        r"
       import {Directive} from '@angular/core';
       import {Dep} from './external';

       @Directive()
       export class MyDir {
         constructor(Dep: Dep) {
           Dep.greet();
         }
       }
     ",
        opts,
        &[],
    );
    assert_eq!(h.diagnostics.len(), 0);
    assert!(
        output.contains(r#"external_1 = require("./external");"#),
        "actual:\n{output}"
    );
    assert!(
        output.contains(&dedent(
            r"
       MyDir.ctorParameters = () => [
         { type: external_1.Dep }
       ];
       exports.MyDir = MyDir = tslib_1.__decorate([
        (0, core_1.Directive)()
       ], MyDir);
     "
        )),
        "actual:\n{output}"
    );
}

#[test]
fn should_be_able_to_serialize_circular_constructor_parameter_type() {
    let mut h = DownlevelHarness::new();
    let (output, _) = h.transform(
        r"
       import {Directive, Optional, Inject, SkipSelf} from '@angular/core';

       @Directive()
       export class MyDir {
         constructor(@Optional() @SkipSelf() @Inject(MyDir) parentDir: MyDir|null) {}
       }
     ",
    );
    assert_eq!(h.diagnostics.len(), 0);
    let expected_ts5 = dedent(
        r"
       let MyDir = class MyDir {
       constructor(parentDir) { }
       };
       exports.MyDir = MyDir;
       MyDir.ctorParameters = () => [
         { type: MyDir, decorators: [{ type: core_1.Optional }, { type: core_1.SkipSelf }, { type: core_1.Inject, args: [MyDir,] }] }
       ];
       exports.MyDir = MyDir = tslib_1.__decorate([
        (0, core_1.Directive)()
       ], MyDir);
     ",
    );
    let expected_ts7_alias = dedent(
        r"
       let MyDir = MyDir_1 = class MyDir {
       constructor(parentDir) { }
       };
       exports.MyDir = MyDir;
       MyDir.ctorParameters = () => [
         { type: MyDir_1, decorators: [{ type: core_1.Optional }, { type: core_1.SkipSelf }, { type: core_1.Inject, args: [MyDir_1,] }] }
       ];
       exports.MyDir = MyDir = MyDir_1 = tslib_1.__decorate([
        (0, core_1.Directive)()
       ], MyDir);
     ",
    );
    assert!(
        output.contains(&expected_ts5) || output.contains(&expected_ts7_alias),
        "actual:\n{output}"
    );
}

#[test]
fn should_create_diagnostic_if_property_name_is_non_serializable() {
    let mut h = DownlevelHarness::new();
    let _ = h.transform(
        r"
       import {Directive, ViewChild, TemplateRef} from '@angular/core';

       @Directive()
       export class MyDir {
         @ViewChild(TemplateRef) ['some' + 'name']: TemplateRef<any>|undefined;
       }
     ",
    );
    assert_eq!(h.diagnostics.len(), 1);
    assert_eq!(
        h.diagnostics[0].flatten_message(),
        "Cannot process decorators for class element with non-analyzable name."
    );
}

#[test]
fn should_not_capture_constructor_parameter_types_when_not_resolving_to_a_value() {
    let mut h = DownlevelHarness::new();
    h.write_file(
        "/external.ts",
        r"
       export interface IState {}
       export type IOverlay = {hello: true}&IState;
       export default interface {
         hello: false;
       }
       export const enum KeyCodes {A, B}
     ",
    );
    let (output, _) = h.transform(
        r"
       import {Directive, Inject} from '@angular/core';
       import * as angular from './external';
       import {IOverlay, KeyCodes} from './external';
       import TypeFromDefaultImport from './external';

       @Directive()
       export class MyDir {
         constructor(@Inject('$state') param: angular.IState,
                     @Inject('$overlay') other: IOverlay,
                     @Inject('$default') fromDefaultImport: TypeFromDefaultImport,
                     @Inject('$keyCodes') keyCodes: KeyCodes) {}
       }
     ",
    );
    assert_eq!(h.diagnostics.len(), 0);
    assert!(!output.contains("external"), "actual:\n{output}");
    assert!(
        output.contains(&dedent(
            r"
       MyDir.ctorParameters = () => [
         { type: undefined, decorators: [{ type: core_1.Inject, args: ['$state',] }] },
         { type: undefined, decorators: [{ type: core_1.Inject, args: ['$overlay',] }] },
         { type: undefined, decorators: [{ type: core_1.Inject, args: ['$default',] }] },
         { type: undefined, decorators: [{ type: core_1.Inject, args: ['$keyCodes',] }] }
       ];
       exports.MyDir = MyDir = tslib_1.__decorate([
        (0, core_1.Directive)()
       ], MyDir);
     "
        )),
        "actual:\n{output}"
    );
}

#[test]
fn should_allow_preceding_custom_transformers_to_strip_decorators() {
    let strip_all_decorators = |sf: P<SourceFile>, emit_ctx: P<EmitContext>| -> P<SourceFile> {
        let factory = emit_ctx.factory.as_node_factory().clone();
        let f_cb = factory.clone();
        let visit_fn: tsrs_ast::VisitFn = Rc::new(move |visitor, node: P<Node>| {
            if is_class_declaration(node) {
                let cd = node.as_class_declaration();
                let non_decos: Vec<P<Node>> = node
                    .modifier_nodes()
                    .iter()
                    .copied()
                    .filter(|&m| !is_decorator(m))
                    .collect();
                let mods = (!non_decos.is_empty()).then(|| f_cb.new_modifier_list(non_decos));
                return Some(f_cb.new_class_declaration(
                    mods,
                    cd.name(),
                    cd.type_parameters(),
                    cd.heritage_clauses(),
                    cd.members(),
                ));
            }
            visitor.visit_each_child(Some(node))
        });
        let mut nv = new_node_visitor(Some(visit_fn), Some(factory), NodeVisitorHooks::default());
        nv.visit_node(Some(sf.as_node()))
            .map_or(sf, |n| n.as_source_file_p())
    };

    let mut h = DownlevelHarness::new();
    let opts = DownlevelHarness::default_options();
    let (output, _) = h.transform_with_options(
        r"
       import {Directive} from '@angular/core';

       export class MyInjectedClass {}

       @Directive()
       export class MyDir {
         constructor(someToken: MyInjectedClass) {}
       }
     ",
        opts,
        &[&strip_all_decorators],
    );
    assert_eq!(h.diagnostics.len(), 0);
    assert!(!output.contains("MyDir.decorators"), "actual:\n{output}");
    assert!(!output.contains("MyDir.ctorParameters"), "actual:\n{output}");
    assert!(!output.contains("tslib"), "actual:\n{output}");
}

#[test]
fn should_capture_a_non_const_enum_used_as_a_constructor_type() {
    let mut h = DownlevelHarness::new();
    let (output, _) = h.transform(
        r"
       import {Component} from '@angular/core';

       export enum Values {A, B};

       @Component({template: 'hello'})
       export class MyComp {
         constructor(v: Values) {}
       }
     ",
    );
    assert_eq!(h.diagnostics.len(), 0);
    assert!(
        output.contains(&dedent(
            r"
       MyComp.ctorParameters = () => [
         { type: Values }
       ];
       exports.MyComp = MyComp = tslib_1.__decorate([
        (0, core_1.Component)({ template: 'hello' })
       ], MyComp);
       "
        )),
        "actual:\n{output}"
    );
}

#[test]
fn should_allow_for_type_only_references_to_be_removed_with_emit_decorator_metadata_from_custom_decorators()
{
    let mut h = DownlevelHarness::new();
    h.write_file(
        "/external-interface.ts",
        r"
        export interface ExternalInterface {
          id?: string;
        }
      ",
    );
    let mut opts = DownlevelHarness::default_options();
    opts.emit_decorator_metadata = Tristate::True;
    let (output, _) = h.transform_with_options(
        r"
            import { ExternalInterface } from './external-interface';

            export function CustomDecorator() {
              return <T>(target, propertyKey, descriptor: TypedPropertyDescriptor<T>) => {}
            }

            export class Foo {
              @CustomDecorator() static test(): ExternalInterface { return {}; }
            }
          ",
        opts,
        &[],
    );
    assert_eq!(h.diagnostics.len(), 0);
    assert!(!output.contains("ExternalInterface"), "actual:\n{output}");
    assert!(
        output.contains(r#"metadata("design:returntype", Object)"#),
        "actual:\n{output}"
    );
}

#[test]
fn transforming_multiple_files_should_work_correctly_for_multiple_files_that_import_distinct_declarations()
{
    let mut h = DownlevelHarness::new();
    h.write_file("foo_service.d.ts", "export declare class Foo {};");
    h.write_file(
        "foo.ts",
        r"
         import {Injectable} from '@angular/core';
         import {Foo} from './foo_service';

         @Injectable()
         export class MyService {
           constructor(foo: Foo) {}
         }
       ",
    );
    h.write_file("bar_service.d.ts", "export declare class Bar {};");
    h.write_file(
        "bar.ts",
        r"
         import {Injectable} from '@angular/core';
         import {Bar} from './bar_service';

         @Injectable()
         export class MyService {
           constructor(bar: Bar) {}
         }
       ",
    );

    let program = h.create_program_for_files(vec!["/foo.ts".to_owned(), "/bar.ts".to_owned()]);
    let reflection_host = TypeScriptReflectionHost::from_program(program);
    let mut diags = Vec::new();

    let mut emitted = IndexMap::new();
    for path in ["/foo.ts", "/bar.ts"] {
        let sf = program.get_source_file(path).unwrap();
        let emit_ctx = new_emit_context();
        let transformed = downlevel_decorators_transform_with_program(
            sf,
            Some(program),
            &reflection_host,
            &mut diags,
            false,
            false,
            None,
            None,
            Some(emit_ctx),
        );
        let js = emit_transformed_js_with_program(program, transformed, emit_ctx);
        emitted.insert(path.replace(".ts", ".js"), js);
    }

    assert!(emitted["/foo.js"].contains("import { Foo } from './foo_service';"));
    assert!(emitted["/bar.js"].contains("import { Bar } from './bar_service';"));
}

#[test]
fn transforming_multiple_files_should_not_result_in_a_stack_overflow_for_a_large_number_of_files() {
    let mut h = DownlevelHarness::new();
    h.write_file("foo.d.ts", "export declare class Foo {};");

    let number_of_test_files = 6500usize;
    let mut root_files = Vec::with_capacity(number_of_test_files);
    let template_source = r"
           import {Injectable} from '@angular/core';
           import {Foo} from './foo';

           @Injectable()
           export class MyService {
             constructor(foo: Foo) {}
           }
         ";
    for i in 0..number_of_test_files {
        let file = format!("/{i}.ts");
        h.write_file(&file, template_source);
        root_files.push(file);
    }

    let program = h.create_program_for_files(root_files.clone());
    let reflection_host = TypeScriptReflectionHost::from_program(program);
    let mut diags = Vec::new();

    let mut written = 0usize;
    for file in &root_files {
        let sf = program.get_source_file(file).unwrap();
        let emit_ctx = new_emit_context();
        let transformed = downlevel_decorators_transform_with_program(
            sf,
            Some(program),
            &reflection_host,
            &mut diags,
            false,
            false,
            None,
            None,
            Some(emit_ctx),
        );
        let output_text = emit_transformed_js_with_program(program, transformed, emit_ctx);
        written += 1;
        assert!(
            output_text.contains("import { Foo } from './foo';"),
            "Transform failed to preserve the import in {file}:\n{output_text}"
        );
    }
    assert_eq!(written, number_of_test_files);
}

#[test]
fn should_work_using_an_isolated_transform_operation() {
    let mut h = DownlevelHarness::new();
    h.write_file("foo_service.d.ts", "export declare class Foo {};");
    h.write_file(
        "foo.ts",
        r"
         import {Injectable} from '@angular/core';
         import {Foo} from './foo_service';

         @Injectable()
         export class MyService {
           constructor(foo: Foo) {}
         }
       ",
    );

    let program =
        h.create_program_for_files(vec!["/foo.ts".to_owned(), "/foo_service.d.ts".to_owned()]);
    let reflection_host = TypeScriptReflectionHost::from_program(program);
    let mut diags = Vec::new();
    let emit_ctx = new_emit_context();
    let foo_sf = program.get_source_file("/foo.ts").unwrap();
    let transformed = downlevel_decorators_transform_with_program(
        foo_sf,
        Some(program),
        &reflection_host,
        &mut diags,
        false,
        false,
        None,
        None,
        Some(emit_ctx),
    );
    assert_eq!(diags.len(), 0);

    let mut printer = new_printer(
        PrinterOptions {
            new_line: NewLineKind::LF,
            never_ascii_escape: true,
            ..PrinterOptions::default()
        },
        PrintHandlers::default(),
        Some(emit_ctx),
    );
    let output = printer.emit_source_file(transformed);
    assert_eq!(
        omit_leading_whitespace(&output),
        dedent(
            r"
       import { Injectable } from '@angular/core';
       import { Foo } from './foo_service';
       @Injectable()
       export class MyService {
           constructor(foo: Foo) { }
           static ctorParameters = () => [
               { type: Foo }
           ];
       }
       "
        )
    );
}

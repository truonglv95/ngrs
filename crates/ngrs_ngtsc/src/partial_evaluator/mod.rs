//! Port of `@angular/compiler-cli/src/ngtsc/partial_evaluator/`
//!
//! Statically evaluates TypeScript value expressions and `.d.ts` type annotations for Angular
//! decorator metadata analysis, template/host bindings, `forwardRef`, `$localize`, enums,
//! cross-file constant propagation, and causal diagnostic tracing.
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/partial_evaluator/`

pub mod builtin;
pub mod diagnostics;
pub mod dynamic;
pub mod interface;
pub mod interpreter;
pub mod result;
pub mod synthetic;

pub use builtin::{
    ArrayConcatBuiltinFn, ArraySliceBuiltinFn, CombinedForeignFunctionResolver, ForwardRefResolver,
    LocalizeBuiltinFn, StringConcatBuiltinFn, combine_resolvers, create_forward_ref_resolver,
    expand_forward_ref, strip_localize_head_block, strip_localize_part_block,
    try_unwrap_forward_ref, unwrap_expression,
};
pub use diagnostics::{
    describe_resolved_type, describe_resolved_type_with_max_depth, trace_dynamic_value,
};
pub use dynamic::{DynamicValue, DynamicValueReason, DynamicValueVisitor};
pub use interface::{
    DependencyTracker, ForeignFunctionResolver, ForeignTypeResolver, PartialEvaluator,
};
pub use interpreter::{EvalContext, EvalScope, StaticInterpreter};
pub use result::{
    EnumValue, KnownFn, KnownFnKind, ResolvedModule, ResolvedValue, ResolvedValueArray,
    ResolvedValueMap,
};
pub use synthetic::SyntheticValue;

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::sync::Arc;

    use indexmap::IndexMap;
    use pretty_assertions::assert_eq;
    use tsrs_ast::{Kind, Node, NodeFactory, SourceFile};
    use tsrs_compiler::{Program, ProgramOptions, new_compiler_host, new_program};
    use tsrs_core::{
        CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
        tspath::ComparePathsOptions,
    };
    use tsrs_tsoptions::new_parsed_command_line;
    use tsrs_vfs::{FS, bundled, vfstest};

    use super::*;
    use crate::diagnostics::NgRelatedInformation;
    use crate::imports::{OwningModule, Reference};
    use crate::reflection::TypeScriptReflectionHost;
    use crate::util::typescript::node_start_and_width;

    /// Builds a fast, single-threaded, `no_lib` `tsrs_compiler::Program` over virtual files.
    fn make_program(files: &[(&str, &str)]) -> &'static Program {
        let root_files: Vec<String> = files
            .iter()
            .filter(|(path, _)| !path.starts_with("/node_modules/"))
            .map(|(path, _)| (*path).to_owned())
            .collect();

        let vfs = vfstest::from_map(files.iter().map(|&(k, v)| (k, v)), true);
        let fs: Arc<dyn FS> = Arc::new(bundled::wrap_fs(vfs));

        let opts = P::new(CompilerOptions {
            target: ScriptTarget::ES2022,
            module: ModuleKind::ES_NEXT,
            module_resolution: ModuleResolutionKind::BUNDLER,
            experimental_decorators: Tristate::True,
            strict: Tristate::True,
            no_lib: Tristate::True,
            single_threaded: Tristate::True,
            ..CompilerOptions::default()
        });

        let cmd = P::new(new_parsed_command_line(
            opts,
            root_files,
            Vec::new(),
            ComparePathsOptions {
                use_case_sensitive_file_names: true,
                current_directory: "/".to_owned(),
            },
        ));

        let host = new_compiler_host("/", fs, &bundled::default_lib_path(), None, None, None);
        let mut prog_opts = ProgramOptions::new(cmd, host);
        prog_opts.single_threaded = Tristate::True;
        new_program(&tsrs_core::Context::background(), prog_opts).expect("background Context cannot be canceled")
    }

    fn get_var_decl(sf: P<SourceFile>, name: &str) -> P<Node> {
        for &stmt in sf.statements().nodes() {
            if tsrs_ast::is_variable_statement(stmt) {
                let list = stmt.as_variable_statement().declaration_list();
                for &decl in list.as_variable_declaration_list().declarations().nodes() {
                    if decl
                        .name()
                        .is_some_and(|n| tsrs_ast::is_identifier(n) && n.text() == name)
                    {
                        return decl;
                    }
                }
            }
        }
        panic!("variable `{name}` not found in {}", sf.file_name());
    }

    fn node_source_slice(node: P<Node>) -> String {
        let sf = tsrs_ast::get_source_file_of_node(node).expect("node should belong to SourceFile");
        let (start, width) = node_start_and_width(node, Some(sf)).expect("valid span");
        sf.text()[start as usize..(start + width) as usize].to_owned()
    }

    fn related_source_slice(info: &NgRelatedInformation) -> String {
        let sf = info.file.expect("related info should have file");
        sf.text()[info.start as usize..(info.start + info.length) as usize].to_owned()
    }

    fn make_expression<'a>(
        code: &str,
        expr: &str,
        supporting_files: &[(&'a str, &'a str)],
    ) -> (&'static Program, P<Node>) {
        let entry = format!("{code};\nconst target$ = {expr};");
        let mut all_files: Vec<(&str, &str)> = Vec::with_capacity(supporting_files.len() + 1);
        all_files.push(("/entry.ts", entry.as_str()));
        all_files.extend_from_slice(supporting_files);
        let program = make_program(&all_files);
        let sf = program.get_source_file("/entry.ts").expect("/entry.ts");
        let decl = get_var_decl(sf, "target$");
        let init = decl
            .as_variable_declaration()
            .initializer()
            .expect("target$ initializer");
        (program, init)
    }

    fn evaluate(code: &str, expr: &str) -> ResolvedValue {
        evaluate_files(code, expr, &[])
    }

    fn evaluate_files(code: &str, expr: &str, supporting_files: &[(&str, &str)]) -> ResolvedValue {
        let (program, expression) = make_expression(code, expr, supporting_files);
        let host = TypeScriptReflectionHost::from_program(program);
        let evaluator = PartialEvaluator::new(&host, None);
        evaluator.evaluate(expression)
    }

    fn evaluate_with_ffr(
        code: &str,
        expr: &str,
        supporting_files: &[(&str, &str)],
        ffr: &dyn ForeignFunctionResolver,
    ) -> ResolvedValue {
        let (program, expression) = make_expression(code, expr, supporting_files);
        let host = TypeScriptReflectionHost::from_program(program);
        let evaluator = PartialEvaluator::new(&host, None);
        evaluator.evaluate_with_resolver(expression, Some(ffr))
    }

    fn trace_expression(code: &str, expr: &str) -> Vec<NgRelatedInformation> {
        let (program, value_expr) =
            make_expression(code, expr, &[("/lib.d.ts", "declare const document: any;")]);
        let host = TypeScriptReflectionHost::from_program(program);
        let evaluator = PartialEvaluator::new(&host, None);
        let value = evaluator.evaluate(value_expr);
        let dyn_val = value
            .into_dynamic()
            .expect("expected expression to evaluate to DynamicValue");
        trace_dynamic_value(value_expr, &dyn_val)
    }

    #[derive(Default)]
    struct RecordingDependencyTracker {
        deps: RefCell<Vec<(String, String)>>,
        failures: RefCell<Vec<String>>,
    }

    impl DependencyTracker for RecordingDependencyTracker {
        fn add_dependency(&self, from: P<SourceFile>, on: P<SourceFile>) {
            self.deps
                .borrow_mut()
                .push((from.file_name().to_owned(), on.file_name().to_owned()));
        }

        fn record_dependency_analysis_failure(&self, file: P<SourceFile>) {
            self.failures.borrow_mut().push(file.file_name().to_owned());
        }
    }

    #[test]
    fn evaluates_primitives_literals_unary_binary_and_type_casts() {
        assert_eq!(evaluate("const a = true;", "a"), ResolvedValue::from(true));
        assert_eq!(
            evaluate("const a = false;", "a"),
            ResolvedValue::from(false)
        );
        assert_eq!(evaluate("const a = null;", "a"), ResolvedValue::Null);
        assert_eq!(
            evaluate("const a = undefined;", "a"),
            ResolvedValue::Undefined
        );
        assert_eq!(
            evaluate("const a = -123;", "a"),
            ResolvedValue::from(-123.0)
        );
        assert_eq!(
            evaluate("const a = 0xff, b = 0b101, c = 1_000;", "a + b + c"),
            ResolvedValue::from(1260.0)
        );
        assert_eq!(evaluate("const x = 3;", "!x"), ResolvedValue::from(false));
        assert_eq!(evaluate("const x = 3;", "!!x"), ResolvedValue::from(true));
        assert_eq!(evaluate("const x = 5;", "~x"), ResolvedValue::from(-6.0));
        assert_eq!(evaluate("const x = '42';", "+x"), ResolvedValue::from(42.0));

        // Arithmetic & bitwise
        assert_eq!(
            evaluate("const a = 6, b = 3;", "a + b"),
            ResolvedValue::from(9.0)
        );
        assert_eq!(
            evaluate("const a = 6, b = 3;", "a - b"),
            ResolvedValue::from(3.0)
        );
        assert_eq!(
            evaluate("const a = 6, b = 3;", "a * b"),
            ResolvedValue::from(18.0)
        );
        assert_eq!(
            evaluate("const a = 6, b = 3;", "a / b"),
            ResolvedValue::from(2.0)
        );
        assert_eq!(
            evaluate("const a = 6, b = 3;", "a % b"),
            ResolvedValue::from(0.0)
        );
        assert_eq!(
            evaluate("const a = 6, b = 3;", "a & b"),
            ResolvedValue::from(2.0)
        );
        assert_eq!(
            evaluate("const a = 6, b = 3;", "a | b"),
            ResolvedValue::from(7.0)
        );
        assert_eq!(
            evaluate("const a = 6, b = 3;", "a ^ b"),
            ResolvedValue::from(5.0)
        );
        assert_eq!(
            evaluate("const a = 6, b = 3;", "a ** b"),
            ResolvedValue::from(216.0)
        );
        assert_eq!(
            evaluate("const a = 6, b = 3;", "a << b"),
            ResolvedValue::from(48.0)
        );
        assert_eq!(
            evaluate("const a = -6, b = 2;", "a >> b"),
            ResolvedValue::from(-2.0)
        );
        assert_eq!(
            evaluate("const a = -6, b = 2;", "a >>> b"),
            ResolvedValue::from(1_073_741_822.0)
        );

        // Comparisons & equality
        assert_eq!(
            evaluate("const a = 2, b = 3;", "a < b"),
            ResolvedValue::from(true)
        );
        assert_eq!(
            evaluate("const a = 3, b = 3;", "a <= b"),
            ResolvedValue::from(true)
        );
        assert_eq!(
            evaluate("const a = 4, b = 3;", "a > b"),
            ResolvedValue::from(true)
        );
        assert_eq!(
            evaluate("const a = 2, b = 3;", "a >= b"),
            ResolvedValue::from(false)
        );
        assert_eq!(
            evaluate("const a: any = 3, b = '3';", "a == b"),
            ResolvedValue::from(true)
        );
        assert_eq!(
            evaluate("const a: any = 2, b = '3';", "a != b"),
            ResolvedValue::from(true)
        );
        assert_eq!(
            evaluate("const a: any = 3, b = '3';", "a === b"),
            ResolvedValue::from(false)
        );
        assert_eq!(
            evaluate("const a: any = 3, b = '3';", "a !== b"),
            ResolvedValue::from(true)
        );

        // Logical &&, ||, ??, ternary, parens, as, non-null, satisfies
        assert_eq!(
            evaluate("const a = 'hello', b = 'world';", "a && b"),
            ResolvedValue::from("world")
        );
        assert_eq!(
            evaluate("const a = false, b = 'world';", "a && b"),
            ResolvedValue::from(false)
        );
        assert_eq!(
            evaluate("const a = 'hello', b = 0;", "a && b"),
            ResolvedValue::from(0.0)
        );
        assert_eq!(
            evaluate("const a = false, b = 'world';", "a || b"),
            ResolvedValue::from("world")
        );
        assert_eq!(
            evaluate("const a: string | null = null;", "a ?? 'fallback'"),
            ResolvedValue::from("fallback")
        );
        assert_eq!(
            evaluate("const x = false; const y = x ? 'true' : 'false';", "y"),
            ResolvedValue::from("false")
        );
        assert_eq!(
            evaluate(
                "const a: string | null = 'ng';",
                "((a! as string) satisfies string)"
            ),
            ResolvedValue::from("ng")
        );
        assert_eq!(
            evaluate("const a = 3, b = 4;", "a * (a + b)"),
            ResolvedValue::from(21.0)
        );
    }

    #[test]
    fn evaluates_objects_arrays_spreads_computed_keys_and_builtins() {
        // Object literal: shorthand, computed keys, spread, property access
        let map = evaluate(
            "const k = 'dynKey'; const prop = 42; const base = { a: 1, b: 2 }; const merged = { ...base, b: 20, prop, [k]: 'ok' };",
            "merged",
        )
        .into_map()
        .expect("object map");
        assert_eq!(
            map.keys().map(String::as_str).collect::<Vec<_>>(),
            vec!["a", "b", "prop", "dynKey"]
        );
        assert_eq!(map.get("a").and_then(ResolvedValue::as_number), Some(1.0));
        assert_eq!(map.get("b").and_then(ResolvedValue::as_number), Some(20.0));
        assert_eq!(
            map.get("prop").and_then(ResolvedValue::as_number),
            Some(42.0)
        );
        assert_eq!(
            map.get("dynKey").and_then(ResolvedValue::as_string),
            Some("ok")
        );
        assert_eq!(
            evaluate("const obj: any = {};", "obj.missing"),
            ResolvedValue::Undefined
        );

        // Array literal, spread, indexing, out-of-bounds, .length, .slice(), .concat()
        assert_eq!(
            evaluate(
                "const a = [1, 2]; const b = [4, 5]; const c = [...a, 3, ...b];",
                "c"
            ),
            ResolvedValue::Array(vec![
                1.0.into(),
                2.0.into(),
                3.0.into(),
                4.0.into(),
                5.0.into()
            ])
        );
        assert_eq!(
            evaluate("const a = [1, 2, 3];", "a[1] + a[0]"),
            ResolvedValue::from(3.0)
        );
        assert_eq!(
            evaluate("const a = [1, 2, 3];", "a[-1]"),
            ResolvedValue::Undefined
        );
        assert_eq!(
            evaluate("const a = [1, 2, 3];", "a[3]"),
            ResolvedValue::Undefined
        );
        assert_eq!(
            evaluate("const a = [1, 2, 3];", "a.length + a['length']"),
            ResolvedValue::from(6.0)
        );
        assert_eq!(
            evaluate("const a = [1, 2, 3];", "a.slice()"),
            ResolvedValue::Array(vec![1.0.into(), 2.0.into(), 3.0.into()])
        );
        assert_eq!(
            evaluate("const a = [10, 20, 30, 40];", "a.slice(1, 3)"),
            ResolvedValue::Array(vec![20.0.into(), 30.0.into()])
        );
        assert_eq!(
            evaluate("const a = [1, 2], b = 3, c = [4, 5];", "a.concat(b, c)"),
            ResolvedValue::Array(vec![
                1.0.into(),
                2.0.into(),
                3.0.into(),
                4.0.into(),
                5.0.into()
            ])
        );

        // Template strings & String.prototype.concat
        assert_eq!(
            evaluate("const a = 2, b = 4;", "`1${a}3${b}5`"),
            ResolvedValue::from("12345")
        );
        assert_eq!(
            evaluate(
                "const a = '1', b = 2, c = '3', d = true, e = null;",
                "a.concat(b, c, d, e)"
            ),
            ResolvedValue::from("123truenull")
        );
    }

    #[test]
    fn evaluates_enums_auto_increment_strings_and_member_expressions() {
        let b_val = evaluate("enum Foo { A, B, C } const r = Foo.B;", "r")
            .into_enum()
            .expect("EnumValue");
        assert_eq!(b_val.enum_ref.debug_name(), Some("Foo"));
        assert_eq!(b_val.name, "B");
        assert_eq!(*b_val.resolved, ResolvedValue::Number(1.0));

        // Non-zero initializer + auto-increment + intra-enum member expression
        let done_val = evaluate(
            "enum Status { Idle, Running = 10, Done, Combined = Running + Done }",
            "Status.Done",
        )
        .into_enum()
        .expect("Status.Done");
        assert_eq!(*done_val.resolved, ResolvedValue::Number(11.0));

        let combined_val = evaluate(
            "enum Status { Idle, Running = 10, Done, Combined = Running + Done }",
            "Status.Combined",
        )
        .into_enum()
        .expect("Status.Combined");
        assert_eq!(*combined_val.resolved, ResolvedValue::Number(21.0));

        // String enum in template literal, `+`, and `.concat()`
        assert_eq!(
            evaluate("enum Test { VALUE = 'test' }", "`a.${Test.VALUE}.b`"),
            ResolvedValue::from("a.test.b")
        );
        assert_eq!(
            evaluate("enum Test { VALUE = 'test' }", "'a.' + Test.VALUE + '.b'"),
            ResolvedValue::from("a.test.b")
        );
        assert_eq!(
            evaluate(
                "enum Test { VALUE = 'test' }",
                "'a.'.concat(Test.VALUE, '.b')"
            ),
            ResolvedValue::from("a.test.b")
        );
    }

    #[test]
    fn evaluates_destructured_bindings_static_class_members_and_helper_functions() {
        let destruct_code = r"
            const { a: { b: [[c]] }, d = 99 } = { a: { b: [[1337]] } } as any;
            const [x, y] = [10, 20];
        ";
        assert_eq!(
            evaluate(destruct_code, "c + d + x + y"),
            ResolvedValue::from(1466.0)
        );

        // Static class fields & static methods (direct & indirect)
        assert_eq!(
            evaluate("class Foo { static bar = 'test'; }", "Foo.bar"),
            ResolvedValue::from("test")
        );
        assert_eq!(
            evaluate(
                "class Foo { static bar(x: string) { return x + '!'; } } const fn = Foo.bar;",
                "fn('ok')"
            ),
            ResolvedValue::from("ok!")
        );

        // Helper functions: default params, rest params, arrow helpers, object indirection
        assert_eq!(
            evaluate(
                "function foo(a: number, c = a * 2, ...rest: number[]) { return [a, c, rest]; }",
                "foo(3, undefined, ...[7, 8])"
            ),
            ResolvedValue::Array(vec![
                3.0.into(),
                6.0.into(),
                ResolvedValue::Array(vec![7.0.into(), 8.0.into()]),
            ])
        );
        assert_eq!(
            evaluate(
                "function double(n: number) { return n * 2; } const obj = { double };",
                "obj.double(21)"
            ),
            ResolvedValue::from(42.0)
        );
        assert!(matches!(
            evaluate(
                "const double = (n: number) => n * 2; const obj = { double };",
                "obj.double(21)"
            ),
            ResolvedValue::Dynamic(_)
        ));
    }

    #[test]
    fn evaluates_cross_file_imports_reexports_lazy_modules_and_dependency_tracking() {
        // Chain of re-exports & default exports
        assert_eq!(
            evaluate_files(
                "import * as mod from './direct-reexport';",
                "mod.value.property",
                &[
                    ("/const.ts", "export const value = { property: 'test' };"),
                    (
                        "/def.ts",
                        "import { value } from './const'; export default value;"
                    ),
                    (
                        "/indirect-reexport.ts",
                        "import value from './def'; export { value };"
                    ),
                    (
                        "/direct-reexport.ts",
                        "export { value } from './indirect-reexport';"
                    ),
                ],
            ),
            ResolvedValue::from("test")
        );

        // Module spread
        let mod_spread = evaluate_files(
            "import * as mod from './module'; const c = { ...mod, c: 3 };",
            "c",
            &[("/module.ts", "export const a = 1; export const b = 2;")],
        )
        .into_map()
        .expect("spread module map");
        assert_eq!(mod_spread.len(), 3);
        assert_eq!(mod_spread["a"], ResolvedValue::from(1.0));
        assert_eq!(mod_spread["b"], ResolvedValue::from(2.0));
        assert_eq!(mod_spread["c"], ResolvedValue::from(3.0));

        // Lazy module evaluation avoids infinite cycle across mutually-importing modules
        assert_eq!(
            evaluate_files(
                "import * as mod1 from './mod1';",
                "mod1.primary",
                &[
                    (
                        "/mod1.ts",
                        "import * as mod2 from './mod2'; export const primary = mod2.indirection; export const secondary = 2;"
                    ),
                    (
                        "/mod2.ts",
                        "import * as mod1 from './mod1'; export const indirection = mod1.secondary;"
                    ),
                ],
            ),
            ResolvedValue::from(2.0)
        );

        // Absolute module import tracks owning module + identifier in originating file + DependencyTracker
        let tracker = RecordingDependencyTracker::default();
        let (program, expr) = make_expression(
            "import { foo } from 'some_library';",
            "foo",
            &[(
                "/node_modules/some_library/index.d.ts",
                "export declare function foo(bar: any): any;",
            )],
        );
        let host = TypeScriptReflectionHost::from_program(program);
        let evaluator = PartialEvaluator::new(&host, Some(&tracker));
        let resolved_ref = evaluator
            .evaluate(expr)
            .into_reference()
            .expect("Reference");
        assert_eq!(resolved_ref.owned_by_module_guess(), Some("some_library"));
        let entry_sf = program.get_source_file("/entry.ts").unwrap();
        assert!(resolved_ref.get_identity_in(entry_sf).is_some());
        assert_eq!(
            *tracker.deps.borrow(),
            vec![(
                "/entry.ts".to_owned(),
                "/node_modules/some_library/index.d.ts".to_owned()
            )]
        );
    }

    #[test]
    fn evaluates_forward_ref_and_localize_and_foreign_function_resolvers() {
        let core_dts = (
            "/node_modules/@angular/core/index.d.ts",
            "export declare function forwardRef<T>(fn: () => T): T;",
        );

        // Direct `forwardRef(() => LaterClass)` without needing an explicit FFR!
        let direct_ref = evaluate_files(
            "import { forwardRef } from '@angular/core'; const ref = forwardRef(() => LaterClass); export class LaterClass {}",
            "ref",
            &[core_dts],
        )
        .into_reference()
        .expect("forwardRef should resolve directly to Reference");
        assert_eq!(direct_ref.debug_name(), Some("LaterClass"));
        assert!(direct_ref.synthetic);
        assert_eq!(direct_ref.owned_by_module_guess(), None);

        // `forwardRef(function() { return ExternalCls; })` with absolute module import
        let ext_ref = evaluate_files(
            "import { forwardRef } from '@angular/core'; import { ExternalCls } from 'ext-pkg';",
            "forwardRef(function () { return ExternalCls; })",
            &[
                core_dts,
                (
                    "/node_modules/ext-pkg/index.d.ts",
                    "export declare class ExternalCls {}",
                ),
            ],
        )
        .into_reference()
        .expect("ExternalCls Reference");
        assert_eq!(ext_ref.debug_name(), Some("ExternalCls"));
        assert_eq!(ext_ref.owned_by_module_guess(), Some("ext-pkg"));

        // Custom ForeignFunctionResolver returning SyntheticValue, then further access yields SyntheticInput
        let mwp_ffr = |_fn_ref: &Reference,
                       _call: P<Node>,
                       _resolve: &mut dyn FnMut(P<Node>) -> ResolvedValue,
                       _unresolvable: DynamicValue| {
            ResolvedValue::Synthetic(SyntheticValue::new(99usize))
        };
        let syn_val = evaluate_with_ffr(
            "declare function forRoot(): any;",
            "forRoot()",
            &[],
            &mwp_ffr,
        );
        assert_eq!(
            syn_val
                .as_synthetic()
                .and_then(|s| s.downcast_ref::<usize>()),
            Some(&99usize)
        );
        let syn_prop = evaluate_with_ffr(
            "declare function forRoot(): any;",
            "forRoot().ngModule",
            &[],
            &mwp_ffr,
        )
        .into_dynamic()
        .expect("Dynamic from SyntheticInput");
        assert!(syn_prop.is_from_synthetic_input());

        // `$localize` tagged template literals (plain, metadata header, and placeholder blocks)
        assert_eq!(
            evaluate(
                "declare const $localize: any; const user = 'World';",
                "$localize`:header|Greeting@@helloId:Hello, ${user}:INTERPOLATION:!`"
            ),
            ResolvedValue::from("Hello, World!")
        );
        assert_eq!(
            evaluate("declare const $localize: any;", "$localize`Simple label`"),
            ResolvedValue::from("Simple label")
        );
    }

    #[test]
    fn evaluates_dts_types_tuples_typeof_import_type_and_return_type() {
        assert_eq!(
            evaluate("declare const x: ['foo', 42, null, true];", "x"),
            ResolvedValue::Array(vec![
                "foo".into(),
                42.0.into(),
                ResolvedValue::Null,
                true.into(),
            ])
        );

        let tuple = evaluate_files(
            r"
            import * as ext from 'external';
            declare class Local {}
            declare const x: readonly [typeof ext.External, typeof Local, string];
            ",
            "x",
            &[(
                "/node_modules/external/index.d.ts",
                "export declare class External {}",
            )],
        )
        .into_array()
        .expect("tuple array");
        assert_eq!(tuple.len(), 3);
        assert_eq!(
            tuple[0].as_reference().and_then(Reference::debug_name),
            Some("External")
        );
        assert_eq!(
            tuple[0]
                .as_reference()
                .and_then(Reference::owned_by_module_guess),
            Some("external")
        );
        assert_eq!(
            tuple[1].as_reference().and_then(Reference::debug_name),
            Some("Local")
        );
        assert_eq!(
            tuple[1]
                .as_reference()
                .and_then(Reference::owned_by_module_guess),
            None
        );
        assert!(
            tuple[2]
                .as_dynamic()
                .is_some_and(DynamicValue::is_from_dynamic_type)
        );

        // `evaluate_type` with `ReturnType<typeof FooModule.forRoot>` and `ForeignTypeResolver`
        let program = make_program(&[
            (
                "/node_modules/mwp/index.d.ts",
                r"
                export interface ModuleWithProviders<T> { ngModule: T; }
                export declare class FeatureModule {
                    static forRoot(): ModuleWithProviders<FeatureModule>;
                }
                ",
            ),
            (
                "/entry.d.ts",
                r"
                import * as mwp from 'mwp';
                export declare const meta: [ReturnType<typeof mwp.FeatureModule.forRoot>];
                ",
            ),
        ]);
        let host = TypeScriptReflectionHost::from_program(program);
        let evaluator = PartialEvaluator::new(&host, None);
        let sf = program.get_source_file("/entry.d.ts").unwrap();
        let meta_type = get_var_decl(sf, "meta")
            .as_variable_declaration()
            .type_()
            .unwrap();
        let ftr = |tn: P<Node>| -> Option<P<Node>> {
            if tn.kind() == Kind::TypeReference {
                let args = tn.as_type_reference_node().type_arguments()?;
                args.nodes().first().copied()
            } else {
                None
            }
        };
        let evaluated = evaluator
            .evaluate_type(
                meta_type,
                Some(&OwningModule::new("entry-pkg", "/app.ts")),
                None,
                Some(&ftr),
            )
            .into_array()
            .expect("evaluated tuple");
        assert_eq!(
            evaluated[0].as_reference().and_then(Reference::debug_name),
            Some("FeatureModule")
        );
        assert_eq!(
            evaluated[0]
                .as_reference()
                .and_then(Reference::owned_by_module_guess),
            Some("mwp")
        );
    }

    #[test]
    fn detects_circular_references_and_dynamic_error_reasons() {
        let circ_var = evaluate("const a: any = b; const b: any = a;", "a")
            .into_dynamic()
            .expect("circular var DynamicValue");
        assert!(circ_var.is_from_dynamic_input());

        let circ_fn = evaluate("function loop(): any { return loop(); }", "loop()")
            .into_dynamic()
            .expect("circular fn DynamicValue");
        assert!(
            circ_fn.is_from_circular_reference()
                || circ_fn
                    .dynamic_input()
                    .is_some_and(|d| d.is_from_circular_reference() || d.is_from_dynamic_input())
        );

        let unsupported = evaluate("declare const window: any;", "'location' in window")
            .into_dynamic()
            .expect("unsupported binary op");
        assert!(unsupported.is_from_unsupported_syntax());
        assert_eq!(node_source_slice(unsupported.node), "'location' in window");

        let invalid_idx = evaluate("const a: any[] = []; const idx = 1.5;", "a[idx]")
            .into_dynamic()
            .expect("invalid float array index");
        assert!(invalid_idx.is_from_invalid_expression_type());
        assert_eq!(
            invalid_idx.invalid_expression_value(),
            Some(&ResolvedValue::Number(1.5))
        );

        let complex = evaluate(
            "function foo(bar: string) { const b = bar; return b; }",
            "foo('test')",
        )
        .into_dynamic()
        .expect("complex function call");
        assert!(complex.is_from_complex_function_call());
    }

    #[test]
    fn describes_resolved_types_and_traces_dynamic_values_accurately() {
        assert_eq!(describe_resolved_type(&ResolvedValue::Number(0.0)), "number");
        assert_eq!(
            describe_resolved_type(&ResolvedValue::Boolean(true)),
            "boolean"
        );
        assert_eq!(describe_resolved_type(&ResolvedValue::Null), "null");
        assert_eq!(
            describe_resolved_type(&ResolvedValue::Undefined),
            "undefined"
        );
        assert_eq!(
            describe_resolved_type(&ResolvedValue::from("text")),
            "string"
        );

        let mut nested_map = IndexMap::new();
        nested_map.insert("a".to_owned(), ResolvedValue::from(0.0));
        nested_map.insert("b-key".to_owned(), ResolvedValue::Map(IndexMap::new()));
        nested_map.insert(
            "arr".to_owned(),
            ResolvedValue::Array(vec![1.0.into(), 2.0.into()]),
        );
        assert_eq!(
            describe_resolved_type(&ResolvedValue::Map(nested_map)),
            "{ a: number; 'b-key': object; arr: Array }"
        );
        assert_eq!(
            describe_resolved_type(&ResolvedValue::Array(vec![
                1.0.into(),
                ResolvedValue::Array(vec![2.0.into()]),
            ])),
            "[number, Array]"
        );
        assert_eq!(
            describe_resolved_type(&ResolvedValue::from(StringConcatBuiltinFn::new("foo"))),
            "Function"
        );
        assert_eq!(
            describe_resolved_type(&ResolvedValue::Module(ResolvedModule::new(
                IndexMap::new(),
                |_| ResolvedValue::Undefined,
            ))),
            "(module)"
        );

        let factory = NodeFactory::default();
        let anon_fn = factory.new_function_declaration(
            None,
            None,
            None,
            None,
            Some(factory.new_node_list(vec![])),
            None,
            None,
            None,
        );
        assert_eq!(
            describe_resolved_type(&ResolvedValue::Reference(Reference::new(anon_fn))),
            "(anonymous)"
        );

        // 1. Origin points to different dynamic node -> excludes origin itself
        let t1 = trace_expression("const value = nonexistent;", "value");
        assert_eq!(t1.len(), 1);
        assert_eq!(t1[0].message_text, "Unknown reference.");
        assert_eq!(related_source_slice(&t1[0]), "nonexistent");

        // 2. Statement-level granularity across multi-hop chain into external declaration
        let t2 = trace_expression(
            "const firstChild = document.body.childNodes[0];\nconst child = firstChild.firstChild;",
            "child !== undefined",
        );
        assert_eq!(t2.len(), 4);
        assert_eq!(
            t2[0].message_text,
            "Unable to evaluate this expression statically."
        );
        assert_eq!(related_source_slice(&t2[0]), "child");
        assert_eq!(related_source_slice(&t2[1]), "firstChild");
        assert_eq!(related_source_slice(&t2[2]), "document.body");
        assert_eq!(
            t2[3].message_text,
            "A value for 'document' cannot be determined statically, as it is an external declaration."
        );
        assert_eq!(related_source_slice(&t2[3]), "document: any");

        // 3. Complex function call trace includes both call site and function declaration
        let t3 = trace_expression(
            "function complex() { const x = 1; return x; }",
            "complex()",
        );
        assert_eq!(t3.len(), 2);
        assert_eq!(
            t3[0].message_text,
            "Unable to evaluate function call of complex function. A function must have exactly one return statement."
        );
        assert_eq!(related_source_slice(&t3[0]), "complex()");
        assert_eq!(t3[1].message_text, "Function is declared here.");
        assert!(related_source_slice(&t3[1]).contains("const x = 1;"));

        // 4. Deep object destructuring of external reference
        let t4 = trace_expression(
            "const { doc: { body: { firstChild } } } = { doc: document };",
            "firstChild",
        );
        assert_eq!(t4.len(), 2);
        assert_eq!(related_source_slice(&t4[0]), "body: { firstChild }");
        assert_eq!(related_source_slice(&t4[1]), "document: any");
    }

    #[test]
    fn resolved_value_convenience_accessors_and_truthiness() {
        let num = ResolvedValue::from(42i32);
        assert!(num.is_number());
        assert_eq!(num.as_number(), Some(42.0));
        assert!(num.is_truthy());
        assert!(!ResolvedValue::Number(0.0).is_truthy());
        assert!(!ResolvedValue::Number(f64::NAN).is_truthy());

        let s = ResolvedValue::from("hello");
        assert!(s.is_string());
        assert_eq!(s.as_string(), Some("hello"));
        assert!(s.is_truthy());
        assert_eq!(s.into_string(), Some("hello".to_owned()));
        assert!(!ResolvedValue::from("").is_truthy());

        let b = ResolvedValue::from(true);
        assert!(b.is_bool());
        assert_eq!(b.as_bool(), Some(true));
        assert!(ResolvedValue::Null.is_null());
        assert!(ResolvedValue::Null.is_null_or_undefined());
        assert!(ResolvedValue::Undefined.is_undefined());
        assert!(ResolvedValue::Undefined.is_null_or_undefined());

        let arr = ResolvedValue::Array(vec![1.0.into(), 2.0.into()]);
        assert!(arr.is_array());
        assert_eq!(arr.as_array().map(<[_]>::len), Some(2));
        assert!(arr.is_truthy());

        let mut map = IndexMap::new();
        map.insert("k".to_owned(), ResolvedValue::from("v"));
        let map_val = ResolvedValue::Map(map);
        assert!(map_val.is_map());
        assert_eq!(
            map_val
                .as_map()
                .and_then(|m| m.get("k"))
                .and_then(ResolvedValue::as_string),
            Some("v")
        );
    }

    #[test]
    fn forward_ref_resolver_combinators_and_try_unwrap_forward_ref() {
        let program = make_program(&[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export declare function forwardRef<T>(fn: () => T): T;",
            ),
            (
                "/entry.ts",
                r"
                import * as core from '@angular/core';
                declare function customHelper(x: any): any;
                const wrapped = (core.forwardRef(() => TargetService) as any);
                const viaCustom = customHelper('resolved-by-second');
                export class TargetService {}
                ",
            ),
        ]);
        let host = TypeScriptReflectionHost::from_program(program);
        let sf = program.get_source_file("/entry.ts").unwrap();

        let wrapped_init = get_var_decl(sf, "wrapped")
            .as_variable_declaration()
            .initializer()
            .unwrap();
        let unwrapped = try_unwrap_forward_ref(wrapped_init, &host).expect("unwrapped TargetService");
        assert_eq!(unwrapped.text(), "TargetService");

        let fwd = create_forward_ref_resolver(false);
        let custom_ffr = |fn_ref: &Reference,
                          call: P<Node>,
                          resolve: &mut dyn FnMut(P<Node>) -> ResolvedValue,
                          unresolvable: DynamicValue| {
            if fn_ref.debug_name() == Some("customHelper") {
                resolve(call.as_call_expression().arguments().nodes()[0])
            } else {
                ResolvedValue::Dynamic(Box::new(unresolvable))
            }
        };
        let combined = combine_resolvers(vec![&fwd, &custom_ffr]);
        let evaluator = PartialEvaluator::new(&host, None);

        let r1 = evaluator
            .evaluate_with_resolver(wrapped_init, Some(&combined))
            .into_reference()
            .expect("Reference via ForwardRefResolver");
        assert_eq!(r1.debug_name(), Some("TargetService"));
        assert!(r1.synthetic);

        let via_custom_init = get_var_decl(sf, "viaCustom")
            .as_variable_declaration()
            .initializer()
            .unwrap();
        assert_eq!(
            evaluator.evaluate_with_resolver(via_custom_init, Some(&combined)),
            ResolvedValue::from("resolved-by-second")
        );
    }

    #[test]
    fn localize_downlevel_calls_escaped_colons_and_dynamic_interpolations() {
        assert_eq!(strip_localize_head_block("\\:literal colon"), ":literal colon");
        assert_eq!(strip_localize_head_block(":@@id:Hello"), "Hello");
        assert_eq!(
            evaluate(
                "declare function $localize(parts: any, ...subs: any[]): string;",
                "$localize([':@@id:Count: ', ':COUNT:!'], 5)"
            ),
            ResolvedValue::from("Count: 5!")
        );

        let dyn_loc = evaluate(
            "declare const $localize: any; declare const unknownObj: any;",
            "$localize`Hello ${unknownObj}`",
        )
        .into_dynamic()
        .expect("dynamic $localize interpolation");
        assert!(dyn_loc.is_from_dynamic_input());
        assert!(
            dyn_loc
                .dynamic_input()
                .is_some_and(DynamicValue::is_from_dynamic_string)
        );
    }

    #[test]
    fn broken_imports_record_dependency_analysis_failure_and_optional_chaining() {
        let tracker = RecordingDependencyTracker::default();
        let (program, expr) = make_expression(
            "import { Missing } from './does-not-exist';",
            "Missing",
            &[],
        );
        let host = TypeScriptReflectionHost::from_program(program);
        let evaluator = PartialEvaluator::new(&host, Some(&tracker));
        let val = evaluator.evaluate(expr).into_dynamic().expect("UnknownIdentifier");
        assert!(val.is_from_unknown_identifier());
        assert_eq!(*tracker.failures.borrow(), vec!["/entry.ts".to_owned()]);

        // Optional chaining (`?.` and `?.[idx]`) short-circuits on `null` and `undefined`
        assert_eq!(
            evaluate("const a: any = null;", "a?.prop"),
            ResolvedValue::Undefined
        );
        assert_eq!(
            evaluate("const a: any = undefined;", "a?.[0]"),
            ResolvedValue::Undefined
        );
    }

    #[test]
    fn evaluates_import_types_intersection_types_and_named_tuple_members() {
        let res = evaluate_files(
            r"
            declare const meta: [
                first: import('ext-lib').ExportedModule,
                second: string & 'literal-win',
            ];
            ",
            "meta",
            &[(
                "/node_modules/ext-lib/index.d.ts",
                "export declare class ExportedModule {}",
            )],
        )
        .into_array()
        .expect("meta tuple");
        assert_eq!(res.len(), 2);
        assert_eq!(
            res[0].as_reference().and_then(Reference::debug_name),
            Some("ExportedModule")
        );
        assert_eq!(
            res[0]
                .as_reference()
                .and_then(Reference::owned_by_module_guess),
            Some("ext-lib")
        );
        assert_eq!(res[1], ResolvedValue::from("literal-win"));
    }
}

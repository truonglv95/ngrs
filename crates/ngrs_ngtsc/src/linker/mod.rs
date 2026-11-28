//! # `@angular/compiler-cli/linker` — Ivy Partial-Declaration Linker
//!
//! 1:1 Rust port of `@angular/compiler-cli/linker` and `@angular/compiler-cli/linker/babel` built
//! directly on `tsrs_ast`, `tsrs_parser`, `tsrs_printer`, `tsrs_sourcemap`, and `ngrs_compiler`.
//!
//! Links partially compiled Angular libraries (`ɵɵngDeclareDirective`, `ɵɵngDeclareComponent`,
//! `ɵɵngDeclareNgModule`, `ɵɵngDeclarePipe`, `ɵɵngDeclareFactory`, `ɵɵngDeclareInjectable`,
//! `ɵɵngDeclareInjector`, `ɵɵngDeclareClassMetadata`, `ɵɵngDeclareClassMetadataAsync`,
//! `ɵɵngDeclareService`) into full Ivy runtime definitions (`ɵɵdefine*`).
//!
//! ## Reference
//!
//! - `_submodules/angular/packages/compiler-cli/linker/`
//! - `_submodules/angular/packages/compiler-cli/linker/babel/`

pub mod ast;
pub mod es2015_linker;
pub mod fatal_linker_error;
pub mod file_linker;
pub mod linker_import_generator;

// Public exports matching `@angular/compiler-cli/linker/index.ts`:
pub use ast::{
    AstHost, AstObject, AstValue, LinkerAstFactory, LinkerLineCol, LinkerSourceMapLocation, Range,
    TypeScriptAstHost, assert, is_ts_source_path,
};
pub use es2015_linker::{
    Es2015LinkerHooks, Es2015LinkerPlugin, LinkFileJsonResult, LinkFileResult,
    LinkerPluginOptions, create_es2015_linker_plugin, default_linker_plugin, link_file,
    link_file_to_json, link_file_with_hooks,
};
pub use fatal_linker_error::{FatalLinkerError, LinkerError, is_fatal_linker_error};
pub use file_linker::{
    ConstantScopePath, ConstantStatementsEntry, DECLARATION_FUNCTIONS, DEFAULT_LINKER_OPTIONS,
    DeclarationScope, EmitScope, FileLinker, GetSourceFileFn, LinkedDefinition, LinkerEnvironment,
    LinkerOptions, LinkerRange, LocalEmitScope, NO_STATEMENTS,
    PartialClassMetadataAsyncLinkerVersion1, PartialClassMetadataLinkerVersion1,
    PartialComponentLinkerVersion1, PartialDirectiveLinkerVersion1, PartialFactoryLinkerVersion1,
    PartialInjectableLinkerVersion1, PartialInjectorLinkerVersion1, PartialLinker,
    PartialLinkerOptions, PartialLinkerSelector, PartialNgModuleLinkerVersion1,
    PartialPipeLinkerVersion1, PartialServiceLinkerVersion1, SourceType, Translator,
    TsrsDeclarationScope, UnknownDeclarationVersionHandling, create_get_source_file,
    create_linker_map, needs_linking,
};
pub use linker_import_generator::LinkerImportGenerator;

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::Arc;

    use indexmap::IndexMap;
    use ngrs_compiler::ConstantPool;
    use ngrs_compiler::output::output_ast as o;
    use pretty_assertions::assert_eq;
    use tsrs_ast::{
        Node, SourceFile, SourceFileParseOptions, is_binary_expression, is_expression_statement,
        is_identifier, is_property_access_expression, is_variable_statement,
    };
    use tsrs_core::{P, ScriptKind};
    use tsrs_parser::parse_source_file;

    use super::file_linker::partial_linkers::util::SemVerRange;
    use super::*;
    use crate::file_system::testing::MockFileSystemPosix;
    use crate::file_system::{AbsoluteFsPath, FileSystem, ReadonlyFileSystem};
    use crate::logging::{Logger, MockLogger};
    use crate::sourcemaps::{RawSourceMap, SourceMapSegment, encode_vlq_mappings};
    use crate::translator::{
        AstFactory, ImportRequest, ObjectLiteralAssignment, ObjectLiteralProperty,
        TranslatorOptions, TypeScriptAstFactory, print_node,
    };

    fn parse_js(code: &str) -> P<SourceFile> {
        parse_js_named("/test.js", code)
    }

    fn parse_js_named(name: &str, code: &str) -> P<SourceFile> {
        let opts = SourceFileParseOptions {
            file_name: name.to_owned(),
            path: tsrs_core::tspath::Path::new(name),
            ..SourceFileParseOptions::default()
        };
        parse_source_file(opts, code, ScriptKind::JS)
    }

    fn expr_of(code: &str) -> P<Node> {
        let sf = parse_js(code);
        let stmt = sf.statements().nodes()[0];
        assert!(is_expression_statement(stmt));
        stmt.as_expression_statement().expression()
    }

    fn rhs_of(code: &str) -> P<Node> {
        let e = expr_of(code);
        assert!(is_binary_expression(e));
        e.as_binary_expression().right.get()
    }

    fn mock_plugin_options() -> (
        Arc<MockFileSystemPosix>,
        Arc<MockLogger>,
        LinkerPluginOptions,
    ) {
        let fs = Arc::new(MockFileSystemPosix::new(true));
        let logger = Arc::new(MockLogger::new());
        let opts = LinkerPluginOptions::new(
            Arc::clone(&fs) as Arc<dyn ReadonlyFileSystem>,
            Arc::clone(&logger) as Arc<dyn Logger>,
        );
        (fs, logger, opts)
    }

    // =========================================================================
    // 1. FatalLinkerError & is_fatal_linker_error
    // =========================================================================

    #[test]
    fn fatal_linker_error_and_predicate_match_spec() {
        let node = expr_of("foo");
        let err = FatalLinkerError::with_node(node, "Some message");
        assert_eq!(err.node, Some(node));
        assert_eq!(err.message, "Some message");
        assert_eq!(err.error_type(), "FatalLinkerError");
        assert!(is_fatal_linker_error(&err));

        let wrapped_fatal = LinkerError::from(err);
        assert!(is_fatal_linker_error(&wrapped_fatal));

        let plain_err = LinkerError::message("Plain error");
        assert!(!is_fatal_linker_error(&plain_err));
        assert!(!is_fatal_linker_error(&"not an error"));
    }

    // =========================================================================
    // 2. LinkerImportGenerator
    // =========================================================================

    #[test]
    fn linker_import_generator_handles_core_and_rejects_other_modules() {
        let sf = parse_js("var ngImport;");
        let mut factory = TypeScriptAstFactory::new(false);
        let ng_import = factory.create_identifier("ngImport");
        let generator = LinkerImportGenerator::new(factory.node_factory().clone(), ng_import);

        // Rejects non-`@angular/core` namespace & named imports
        let bad_ns = generator
            .try_add_import_request(&ImportRequest::namespace(sf, "other/import"))
            .unwrap_err();
        assert_eq!(
            bad_ns.message,
            "Unable to import from anything other than '@angular/core'"
        );

        let bad_named = generator
            .try_add_import_request(&ImportRequest::named(sf, "other/import", "someSymbol"))
            .unwrap_err();
        assert_eq!(
            bad_named.message,
            "Unable to import from anything other than '@angular/core'"
        );

        // Returns `ngImport` directly for `@angular/core` namespace import
        let ns_res = generator
            .try_add_import_request(&ImportRequest::namespace(sf, "@angular/core"))
            .unwrap();
        assert_eq!(ns_res, ng_import);

        // Returns `ngImport.someSymbol` property access for `@angular/core` named import
        let named_res = generator
            .try_add_import_request(&ImportRequest::named(sf, "@angular/core", "someSymbol"))
            .unwrap();
        assert!(is_property_access_expression(named_res));
        let pa = named_res.as_property_access_expression();
        assert_eq!(pa.expression(), ng_import);
        assert_eq!(pa.name().text(), "someSymbol");
    }

    // =========================================================================
    // 3. TypeScriptAstHost & AstValue / AstObject (typescript_ast_host_spec + babel_ast_host_spec + ast_value_spec)
    // =========================================================================

    #[test]
    fn typescript_ast_host_parses_all_js_ts_constructs_and_errors_1_to_1() {
        let host = TypeScriptAstHost::new();

        // getSymbolName
        assert_eq!(
            host.get_symbol_name(expr_of("someIdentifier")).as_deref(),
            Some("someIdentifier")
        );
        assert_eq!(
            host.get_symbol_name(expr_of("a.b.c.someIdentifier"))
                .as_deref(),
            Some("someIdentifier")
        );
        assert_eq!(host.get_symbol_name(expr_of("42")), None);

        // String literals (template strings return false!)
        assert!(host.is_string_literal(expr_of("\"moo\"")));
        assert!(host.is_string_literal(expr_of("'moo'")));
        assert!(!host.is_string_literal(expr_of("`moo`")));
        assert!(!host.is_string_literal(expr_of("42")));
        assert_eq!(host.parse_string_literal(expr_of("'moo'")).unwrap(), "moo");
        assert_eq!(
            host.parse_string_literal(expr_of("42")).unwrap_err().message,
            "Unsupported syntax, expected a string literal."
        );

        // Numeric literals
        assert!(host.is_numeric_literal(expr_of("42")));
        assert!(!host.is_numeric_literal(expr_of("'42'")));
        assert!((host.parse_numeric_literal(expr_of("42")).unwrap() - 42.0).abs() < f64::EPSILON);
        assert_eq!(
            host.parse_numeric_literal(expr_of("\"moo\""))
                .unwrap_err()
                .message,
            "Unsupported syntax, expected a numeric literal."
        );

        // Boolean literals including minified `!0` and `!1`
        assert!(host.is_boolean_literal(expr_of("true")));
        assert!(host.is_boolean_literal(expr_of("false")));
        assert!(host.is_boolean_literal(expr_of("!0")));
        assert!(host.is_boolean_literal(expr_of("!1")));
        assert!(!host.is_boolean_literal(expr_of("!2")));
        assert!(!host.is_boolean_literal(expr_of("~1")));
        assert!(host.parse_boolean_literal(expr_of("true")).unwrap());
        assert!(!host.parse_boolean_literal(expr_of("false")).unwrap());
        assert!(host.parse_boolean_literal(expr_of("!0")).unwrap());
        assert!(!host.parse_boolean_literal(expr_of("!1")).unwrap());
        assert_eq!(
            host.parse_boolean_literal(expr_of("'moo'"))
                .unwrap_err()
                .message,
            "Unsupported syntax, expected a boolean literal."
        );

        // Null
        assert!(host.is_null(expr_of("null")));
        assert!(!host.is_null(expr_of("undefined")));

        // Array literals
        assert!(host.is_array_literal(expr_of("[1, 2, 3]")));
        assert_eq!(host.parse_array_literal(expr_of("[]")).unwrap().len(), 0);
        assert_eq!(
            host.parse_array_literal(expr_of("['moo']")).unwrap().len(),
            1
        );
        assert_eq!(
            host.parse_array_literal(expr_of("[,]"))
                .unwrap_err()
                .message,
            "Unsupported syntax, expected element in array not to be empty."
        );
        assert_eq!(
            host.parse_array_literal(expr_of("[...[0, 1]]"))
                .unwrap_err()
                .message,
            "Unsupported syntax, expected element in array not to use spread syntax."
        );

        // Object literals (including shorthand, rejecting methods & spread)
        assert!(host.is_object_literal(rhs_of("x = { foo: 'bar', shorthand }")));
        let parsed_obj = host
            .parse_object_literal(rhs_of("x = { a: 'moo', 'b': 1, 2: true, shorthand }"))
            .unwrap();
        assert_eq!(parsed_obj.len(), 4);
        assert!(parsed_obj.contains_key("shorthand"));
        assert_eq!(
            host.parse_object_literal(rhs_of("x = { foo() {} }"))
                .unwrap_err()
                .message,
            "Unsupported syntax, expected a property assignment."
        );
        assert_eq!(
            host.parse_object_literal(rhs_of("x = { ...{ a: 'moo' } }"))
                .unwrap_err()
                .message,
            "Unsupported syntax, expected a property assignment."
        );

        // Function expressions & arrow functions
        assert!(host.is_function_expression(rhs_of("x = function() {}")));
        assert!(host.is_function_expression(rhs_of("x = () => true")));
        let fn_decl_stmt = parse_js("function foo() {}").statements().nodes()[0];
        assert!(!host.is_function_expression(fn_decl_stmt));

        let ret1 = host
            .parse_return_value(rhs_of("x = function() { return 'moo'; }"))
            .unwrap();
        assert_eq!(host.parse_string_literal(ret1).unwrap(), "moo");
        let ret2 = host.parse_return_value(rhs_of("x = () => 'moo'")).unwrap();
        assert_eq!(host.parse_string_literal(ret2).unwrap(), "moo");
        assert_eq!(
            host.parse_return_value(rhs_of("x = function() {}"))
                .unwrap_err()
                .message,
            "Unsupported syntax, expected a function body with a single return statement."
        );
        assert_eq!(
            host.parse_return_value(rhs_of("x = () => { const a = 1; return a; }"))
                .unwrap_err()
                .message,
            "Unsupported syntax, expected a function body with a single return statement."
        );
        assert_eq!(
            host.parse_return_value(rhs_of("x = function() { return; }"))
                .unwrap_err()
                .message,
            "Unsupported syntax, expected function to return a value."
        );

        // Parameters
        let params = host
            .parse_parameters(rhs_of("x = function(a, b) {}"))
            .unwrap();
        assert_eq!(params.len(), 2);
        assert_eq!(params[0].text(), "a");
        assert_eq!(params[1].text(), "b");
        assert_eq!(
            host.parse_parameters(rhs_of("x = function(a, ...rest) {}"))
                .unwrap_err()
                .message,
            "Unsupported syntax, expected an identifier."
        );

        // Call expressions
        assert!(host.is_call_expression(expr_of("foo(12, [])")));
        assert!(host.is_call_expression(expr_of("(foo)(1)")));
        assert_eq!(host.parse_callee(expr_of("foo()")).unwrap().text(), "foo");
        assert_eq!(host.parse_arguments(expr_of("foo(12, [])")).unwrap().len(), 2);
        assert_eq!(
            host.parse_arguments(expr_of("foo(1, ...[])"))
                .unwrap_err()
                .message,
            "Unsupported syntax, expected argument not to use spread syntax."
        );

        // Source range + missing parent error
        let moo = rhs_of("// preamble\nx = 'moo';");
        assert_eq!(
            host.get_range(moo).unwrap(),
            Range {
                start_line: 1,
                start_col: 4,
                start_pos: 16,
                end_pos: 21,
            }
        );
        let mut synth_factory = TypeScriptAstFactory::new(false);
        let synth_node = synth_factory.create_identifier("orphan");
        assert_eq!(
            host.get_range(synth_node).unwrap_err().message,
            "Unable to read range for node - it is missing parent information."
        );

        // AstObject & AstValue helpers
        let mut f = TypeScriptAstFactory::new(false);
        let lit_42_nested = f.create_literal(&o::LiteralValue::Int(42));
        let nested_obj = f.create_object_literal(vec![ObjectLiteralProperty::Property(
            ObjectLiteralAssignment {
                property_name: "x".to_owned(),
                value: lit_42_nested,
                quoted: false,
                leading_comments: Vec::new(),
            },
        )]);
        let lit_42 = f.create_literal(&o::LiteralValue::Int(42));
        let lit_x = f.create_literal(&o::LiteralValue::String("X".to_owned()));
        let lit_true = f.create_literal(&o::LiteralValue::Bool(true));
        let root_obj_node = f.create_object_literal(vec![
            ObjectLiteralProperty::Property(ObjectLiteralAssignment {
                property_name: "a".to_owned(),
                value: lit_42,
                quoted: false,
                leading_comments: Vec::new(),
            }),
            ObjectLiteralProperty::Property(ObjectLiteralAssignment {
                property_name: "b".to_owned(),
                value: lit_x,
                quoted: false,
                leading_comments: Vec::new(),
            }),
            ObjectLiteralProperty::Property(ObjectLiteralAssignment {
                property_name: "c".to_owned(),
                value: lit_true,
                quoted: false,
                leading_comments: Vec::new(),
            }),
            ObjectLiteralProperty::Property(ObjectLiteralAssignment {
                property_name: "d".to_owned(),
                value: nested_obj,
                quoted: false,
                leading_comments: Vec::new(),
            }),
        ]);
        let ast_obj = AstObject::parse(root_obj_node, &host).unwrap();
        assert!(ast_obj.has("a"));
        assert!(!ast_obj.has("missing"));
        assert!((ast_obj.get_number("a").unwrap() - 42.0).abs() < f64::EPSILON);
        assert_eq!(ast_obj.get_string("b").unwrap(), "X");
        assert!(ast_obj.get_boolean("c").unwrap());
        assert!(
            (ast_obj.get_object("d").unwrap().get_number("x").unwrap() - 42.0).abs() < f64::EPSILON
        );
        assert_eq!(
            ast_obj.get_node("missing").unwrap_err().message,
            "Expected property 'missing' to be present."
        );
    }

    // =========================================================================
    // 4. TsrsDeclarationScope (babel_declaration_scope_spec.ts)
    // =========================================================================

    fn find_var_init(sf: P<SourceFile>, target_name: &str) -> P<Node> {
        fn walk(node: P<Node>, target_name: &str, found: &mut Option<P<Node>>) {
            if found.is_some() {
                return;
            }
            if is_variable_statement(node) {
                for &decl in node
                    .as_variable_statement()
                    .declaration_list()
                    .as_variable_declaration_list()
                    .declarations()
                    .nodes()
                {
                    let vd = decl.as_variable_declaration();
                    if is_identifier(vd.name())
                        && vd.name().text() == target_name
                        && let Some(init) = vd.initializer()
                    {
                        *found = Some(init);
                        return;
                    }
                }
            }
            node.for_each_child(&mut |child| {
                walk(child, target_name, found);
                found.is_some()
            });
        }

        let mut found = None;
        walk(sf.as_node(), target_name, &mut found);
        found.expect("variable initializer found")
    }

    #[test]
    fn tsrs_declaration_scope_matches_babel_declaration_scope_spec() {
        // 1. ES module namespace import
        let sf1 = parse_js(
            "import * as core from '@angular/core';\nfunction foo() {\n  var TEST = core;\n}",
        );
        let init1 = find_var_init(sf1, "TEST");
        let scope1 = TsrsDeclarationScope::from_node(init1, SourceType::Module);
        assert_eq!(
            scope1.get_constant_scope_ref(init1),
            Some(ConstantScopePath::Program(sf1.as_node()))
        );

        // 2. ES module top-level var declaration with `export`
        let sf2 = parse_js("var core;\nexport function foo() {\n  var TEST = core;\n}");
        let init2 = find_var_init(sf2, "TEST");
        let scope2 = TsrsDeclarationScope::from_node(init2, SourceType::Unambiguous);
        assert_eq!(
            scope2.get_constant_scope_ref(init2),
            Some(ConstantScopePath::Program(sf2.as_node()))
        );

        // 3. Non-ES module (`SourceType::Script`) returns `None`
        let sf3 = parse_js("var core;\nfunction foo() {\n  var TEST = core;\n}");
        let init3 = find_var_init(sf3, "TEST");
        let scope3 = TsrsDeclarationScope::from_node(init3, SourceType::Script);
        assert_eq!(scope3.get_constant_scope_ref(init3), None);

        // 4. UMD IIFE function parameter returns `ConstantScopePath::Function`
        let sf4 = parse_js(
            "var core;\n(function(core) {\n  var BLOCK = 'block';\n  function foo() {\n    var TEST = core;\n  }\n})(core);",
        );
        let init4 = find_var_init(sf4, "TEST");
        let scope4 = TsrsDeclarationScope::from_node(init4, SourceType::Script);
        let resolved4 = scope4.get_constant_scope_ref(init4).unwrap();
        assert!(resolved4.is_function());
    }

    // =========================================================================
    // 5. Translator, EmitScope, LocalEmitScope, PartialLinkerSelector, needs_linking
    // =========================================================================

    #[test]
    fn translator_emit_scope_and_local_emit_scope_match_specs() {
        let emit_ctx = tsrs_printer::new_emit_context();
        let factory = Rc::new(RefCell::new(TypeScriptAstFactory::with_emit_context(
            false, emit_ctx,
        )));
        let translator = Translator::new(Rc::clone(&factory));
        let ng_import = factory.borrow_mut().create_identifier("core");

        // Translator expression vs statement mode
        let mut imp_gen =
            LinkerImportGenerator::new(factory.borrow().node_factory().clone(), ng_import);
        let assign_ast = o::variable("foo").set(o::literal(42));
        let expr_node = translator
            .translate_expression(&assign_ast, &mut imp_gen, TranslatorOptions::default())
            .unwrap();
        assert_eq!(
            crate::translator::print_node_with_context(expr_node, None, Some(emit_ctx)),
            "foo = 42"
        );
        let stmt_node = translator
            .translate_statement(
                &assign_ast.to_stmt(),
                &mut imp_gen,
                TranslatorOptions::default(),
            )
            .unwrap();
        assert_eq!(
            crate::translator::print_node_with_context(stmt_node, None, Some(emit_ctx)),
            "foo = 42;"
        );

        // EmitScope: without statements -> direct expression; with statements -> IIFE; constants separate
        let mut emit_scope = EmitScope::new(ng_import, translator.clone(), Rc::clone(&factory));
        let shared_arr = o::literal_arr(vec![o::literal("CONST")]);
        emit_scope.constant_pool.get_const_literal(shared_arr.clone(), false);
        emit_scope.constant_pool.get_const_literal(shared_arr, false);

        let core_ref = o::ExternalReference::new(Some("@angular/core"), Some("foo"));
        let direct_def = emit_scope
            .translate_definition(&LinkedDefinition::from_expression(
                o::import_expr(core_ref).prop("bar").call_fn(Vec::new()),
            ))
            .unwrap();
        assert_eq!(
            crate::translator::print_node_with_context(direct_def, None, Some(emit_ctx)),
            "core.foo.bar()"
        );

        let const_stmts = emit_scope.get_constant_statements().unwrap();
        assert_eq!(const_stmts.len(), 1);
        assert_eq!(
            crate::translator::print_node_with_context(const_stmts[0], None, Some(emit_ctx)),
            "const _c0 = [\"CONST\"];"
        );

        // LocalEmitScope: bundles constant pool statements into IIFE and errors on get_constant_statements()
        let mut local_scope = LocalEmitScope::new(ng_import, translator, Rc::clone(&factory));
        let local_arr = o::literal_arr(vec![o::literal("CONST")]);
        local_scope
            .constant_pool_mut()
            .get_const_literal(local_arr.clone(), false);
        local_scope
            .constant_pool_mut()
            .get_const_literal(local_arr, false);
        let local_def = local_scope
            .translate_definition(&LinkedDefinition::from_expression(
                o::fn_expr_full(Vec::new(), Vec::new(), None, None, Some("foo".to_owned())),
            ))
            .unwrap();
        let printed_local = print_node(local_def);
        assert!(printed_local.contains("const _c0 = [\"CONST\"];"));
        assert!(printed_local.contains("return function foo()"));
        assert!(local_scope.get_constant_statements().is_err());
    }

    #[test]
    fn partial_linker_selector_and_needs_linking_match_specs() {
        #[derive(Clone, Copy)]
        struct NamedDummyLinker(&'static str);
        impl PartialLinker<u8> for NamedDummyLinker {
            fn link_partial_declaration(
                &self,
                _cp: &mut ConstantPool,
                _meta: &AstObject<'_, u8>,
                _ver: &str,
            ) -> Result<LinkedDefinition, FatalLinkerError> {
                Ok(LinkedDefinition::from_expression(o::literal(self.0)))
            }
        }

        struct DummyU8Host;
        impl AstHost<u8> for DummyU8Host {
            fn get_symbol_name(&self, _: u8) -> Option<String> { None }
            fn is_string_literal(&self, _: u8) -> bool { false }
            fn parse_string_literal(&self, _: u8) -> Result<String, FatalLinkerError> { unreachable!() }
            fn is_numeric_literal(&self, _: u8) -> bool { false }
            fn parse_numeric_literal(&self, _: u8) -> Result<f64, FatalLinkerError> { unreachable!() }
            fn is_boolean_literal(&self, _: u8) -> bool { false }
            fn parse_boolean_literal(&self, _: u8) -> Result<bool, FatalLinkerError> { unreachable!() }
            fn is_null(&self, _: u8) -> bool { false }
            fn is_array_literal(&self, _: u8) -> bool { false }
            fn parse_array_literal(&self, _: u8) -> Result<Vec<u8>, FatalLinkerError> { unreachable!() }
            fn is_object_literal(&self, _: u8) -> bool { true }
            fn parse_object_literal(&self, _: u8) -> Result<IndexMap<String, u8>, FatalLinkerError> {
                Ok(IndexMap::new())
            }
            fn is_function_expression(&self, _: u8) -> bool { false }
            fn parse_return_value(&self, _: u8) -> Result<u8, FatalLinkerError> { unreachable!() }
            fn parse_parameters(&self, _: u8) -> Result<Vec<u8>, FatalLinkerError> { unreachable!() }
            fn is_call_expression(&self, _: u8) -> bool { false }
            fn parse_callee(&self, _: u8) -> Result<u8, FatalLinkerError> { unreachable!() }
            fn parse_arguments(&self, _: u8) -> Result<Vec<u8>, FatalLinkerError> { unreachable!() }
            fn get_range(&self, _: u8) -> Result<Range, FatalLinkerError> { unreachable!() }
        }

        // needs_linking
        for &decl_fn in DECLARATION_FUNCTIONS {
            assert!(needs_linking(
                "file.js",
                &format!("export class X {{ static def = i0.{decl_fn}({{}}); }}")
            ));
        }
        assert!(!needs_linking("file.js", "const foo = ngDeclareComponent;"));

        let make_selector = |handling: UnknownDeclarationVersionHandling| {
            let logger = Arc::new(MockLogger::new());
            let mut map: IndexMap<String, Vec<LinkerRange<u8>>> = IndexMap::new();
            map.insert(
                "declareA".to_owned(),
                vec![
                    LinkerRange::new(
                        SemVerRange::parse("<=12.0.0").unwrap(),
                        Rc::new(NamedDummyLinker("linkerA")),
                    ),
                    LinkerRange::new(
                        SemVerRange::parse("<=13.0.0").unwrap(),
                        Rc::new(NamedDummyLinker("linkerA2")),
                    ),
                ],
            );
            (
                PartialLinkerSelector::new(map, Arc::clone(&logger) as Arc<dyn Logger>, handling),
                logger,
            )
        };

        let pick_name = |sel: &PartialLinkerSelector<u8>, min_v: &str, ver: &str| -> String {
            let linker = sel.get_linker("declareA", min_v, ver).unwrap();
            let mut cp = ConstantPool::default();
            let dummy_host = DummyU8Host;
            let dummy_obj = AstObject::parse(0u8, &dummy_host).unwrap();
            match linker
                .link_partial_declaration(&mut cp, &dummy_obj, ver)
                .unwrap()
                .expression
            {
                o::Expression::Literal(lit) => match lit.value {
                    o::LiteralValue::String(s) => s,
                    _ => unreachable!(),
                },
                _ => unreachable!(),
            }
        };

        let (sel_err, _) = make_selector(UnknownDeclarationVersionHandling::Error);
        assert!(sel_err.supports_declaration("declareA"));
        assert!(!sel_err.supports_declaration("toString"));
        assert_eq!(pick_name(&sel_err, "11.1.2", "11.1.4"), "linkerA");
        assert_eq!(pick_name(&sel_err, "12.0.0", "12.1.0"), "linkerA");
        assert_eq!(pick_name(&sel_err, "12.0.1", "12.1.0"), "linkerA2");
        // Prereleases stripped
        assert_eq!(
            pick_name(&sel_err, "12.0.0-next.7", "12.0.0-next.7"),
            "linkerA"
        );
        assert_eq!(
            pick_name(&sel_err, "12.0.1-next.7", "12.0.1-next.7"),
            "linkerA2"
        );
        // 0.0.0-PLACEHOLDER
        assert_eq!(
            pick_name(&sel_err, "11.1.2", "0.0.0-PLACEHOLDER"),
            "linkerA2"
        );
        assert_eq!(
            pick_name(&sel_err, "0.0.0-PLACEHOLDER", "11.1.2"),
            "linkerA"
        );
        assert_eq!(
            sel_err
                .get_linker("$foo", "11.1.2", "11.2.0")
                .err()
                .unwrap()
                .as_str(),
            "Unknown partial declaration function $foo."
        );
        assert!(
            sel_err
                .get_linker("declareA", "13.1.0", "14.0.5")
                .err()
                .unwrap()
                .as_str()
                .contains("requires Angular version 13.1.0 or newer")
        );

        let (sel_warn, warn_logger) = make_selector(UnknownDeclarationVersionHandling::Warn);
        assert_eq!(pick_name(&sel_warn, "13.1.0", "14.0.5"), "linkerA2");
        assert_eq!(warn_logger.logs().warn.len(), 1);
        assert!(
            warn_logger.logs().warn[0][0]
                .contains("Attempting to continue using this version of Angular.")
        );

        let (sel_ignore, ignore_logger) = make_selector(UnknownDeclarationVersionHandling::Ignore);
        assert_eq!(pick_name(&sel_ignore, "13.1.0", "13.1.5"), "linkerA2");
        assert!(ignore_logger.logs().warn.is_empty());
    }

    // =========================================================================
    // 6. All 10 Partial Linkers + FileLinker + es2015_linker End-to-End
    // =========================================================================

    #[test]
    fn links_all_ten_partial_declaration_types_end_to_end() {
        let (_fs, _logger, opts) = mock_plugin_options();
        let jit_opts = opts.clone().with_linker_jit_mode(true);

        let input = r#"
import * as i0 from '@angular/core';

export class MyService {}
MyService.ɵfac = i0.ɵɵngDeclareFactory({ minVersion: "12.0.0", version: "0.0.0-PLACEHOLDER", ngImport: i0, type: MyService, deps: [{ token: OtherDep, optional: true, skipSelf: true }], target: i0.ɵɵFactoryTarget.Injectable });
MyService.ɵprov = i0.ɵɵngDeclareInjectable({ minVersion: "12.0.0", version: "0.0.0-PLACEHOLDER", ngImport: i0, type: MyService, providedIn: 'root', useClass: i0.forwardRef(function () { return AltService; }) });

export class CoreSvc {}
CoreSvc.ɵprov = i0.ɵɵngDeclareService({ minVersion: "12.0.0", version: "0.0.0-PLACEHOLDER", ngImport: i0, type: CoreSvc, autoProvided: false });

export class MyInj {}
MyInj.ɵinj = i0.ɵɵngDeclareInjector({ minVersion: "12.0.0", version: "0.0.0-PLACEHOLDER", ngImport: i0, type: MyInj, providers: [MyService], imports: [OtherMod] });

export class MyPipe {}
MyPipe.ɵpipe = i0.ɵɵngDeclarePipe({ minVersion: "14.0.0", version: "0.0.0-PLACEHOLDER", ngImport: i0, type: MyPipe, name: "myPipe", pure: false, isStandalone: true });

export class MyDir {}
MyDir.ɵdir = i0.ɵɵngDeclareDirective({
    minVersion: "14.0.0",
    version: "0.0.0-PLACEHOLDER",
    type: MyDir,
    isStandalone: true,
    selector: "[myDir]",
    inputs: { count: { classPropertyName: "count", publicName: "count", isSignal: true, isRequired: true, transformFunction: null }, legacy: ["pubLegacy", "legacyProp"] },
    outputs: { changed: "changed" },
    host: { attributes: { "role": "button" }, listeners: { "click": "onClick($event)" }, properties: { "class.active": "isActive" }, classAttribute: "btn", styleAttribute: "color: red" },
    queries: [{ propertyName: "items", predicate: ["itemRef"], descendants: true }],
    hostDirectives: [{ directive: i0.forwardRef(() => HostDir), inputs: ["inA", "aliasA"], outputs: ["outB", "aliasB"] }],
    exportAs: ["myDir"],
    usesOnChanges: true,
    usesInheritance: true,
    ngImport: i0
});

export class MyCmp {}
MyCmp.ɵcmp = i0.ɵɵngDeclareComponent({
    minVersion: "17.0.0",
    version: "0.0.0-PLACEHOLDER",
    type: MyCmp,
    isStandalone: true,
    selector: "my-cmp",
    ngImport: i0,
    template: "<div class=\"card\" [title]=\"user?.name\">@if (ready) { <span>{{ label | myPipe }}</span> } @defer { <lazy-comp /> }</div>",
    isInline: true,
    styles: [".card { display: block; }"],
    dependencies: [
        { kind: "directive", type: MyDir, selector: "[myDir]", inputs: ["count"], outputs: ["changed"], exportAs: ["myDir"] },
        { kind: "pipe", type: MyPipe, name: "myPipe" }
    ],
    deferBlockDependencies: [() => [Promise.resolve(LazyComp)]],
    changeDetection: i0.ChangeDetectionStrategy.OnPush,
    encapsulation: i0.ViewEncapsulation.Emulated
});

MyCmp.ɵ meta1 = i0.ɵɵngDeclareClassMetadata({
    minVersion: "12.0.0",
    version: "0.0.0-PLACEHOLDER",
    ngImport: i0,
    type: MyCmp,
    decorators: [{ type: Component, args: [{ selector: 'my-cmp', template: '' }] }],
    ctorParameters: () => [{ type: MyService }],
    propDecorators: { count: [{ type: Input }] }
});

MyCmp.ɵmetaAsync = i0.ɵɵngDeclareClassMetadataAsync({
    minVersion: "12.0.0",
    version: "0.0.0-PLACEHOLDER",
    ngImport: i0,
    type: MyCmp,
    resolveDeferredDeps: () => [import('./lazy').then(m => m.LazyComp)],
    resolveMetadata: (LazyComp) => ({
        decorators: [{ type: Component, args: [{ imports: [LazyComp] }] }],
        ctorParameters: null,
        propDecorators: null
    })
});

export class MyMod {}
MyMod.ɵmod = i0['ɵɵngDeclareNgModule']({
    minVersion: "14.0.0",
    version: "0.0.0-PLACEHOLDER",
    ngImport: i0,
    type: MyMod,
    bootstrap: () => [MyCmp],
    declarations: () => [MyCmp, MyDir, MyPipe],
    imports: [OtherMod],
    exports: [MyCmp],
    schemas: [CUSTOM_ELEMENTS_SCHEMA],
    id: "my-mod-id"
});
"#.replace("MyCmp.ɵ meta1", "MyCmp.ɵmeta1");

        // Standard AOT mode (omits NgModule declarations/imports/exports)
        let aot_res = link_file("/app/bundle.mjs", &input, &opts).unwrap();
        assert!(aot_res.has_linked_declarations);
        for &decl_fn in DECLARATION_FUNCTIONS {
            assert!(
                !aot_res.code.contains(decl_fn),
                "Expected {decl_fn} to be linked in:\n{}",
                aot_res.code
            );
        }
        assert!(aot_res.code.contains("i0.ɵɵdefineInjectable("));
        assert!(aot_res.code.contains("i0.ɵɵdefineService("));
        assert!(aot_res.code.contains("i0.ɵɵdefineInjector("));
        assert!(aot_res.code.contains("i0.ɵɵdefinePipe("));
        assert!(aot_res.code.contains("i0.ɵɵdefineDirective("));
        assert!(aot_res.code.contains("i0.ɵɵdefineComponent("));
        assert!(aot_res.code.contains("i0.ɵsetClassMetadata("));
        assert!(aot_res.code.contains("i0.ɵsetClassMetadataAsync("));
        assert!(aot_res.code.contains("i0.ɵɵdefineNgModule("));
        assert!(aot_res.code.contains("i0.ɵɵregisterNgModuleType(MyMod, \"my-mod-id\")"));
        assert!(aot_res.code.contains("i0.ɵɵdefer("));
        // Shared ConstantPool `const _c0 = ...` placed right below `import * as i0 from '@angular/core';`!
        let import_pos = aot_res.code.find("import * as i0 from '@angular/core';").unwrap();
        let const_pos = aot_res.code.find("const _c0 =").unwrap();
        let class_pos = aot_res.code.find("export class MyService").unwrap();
        assert!(import_pos < const_pos && const_pos < class_pos);
        assert!(!aot_res.code.contains("declarations:"));

        // JIT mode (`linkerJitMode: true`) emits NgModule declarations/imports/exports inline
        let jit_res = link_file("/app/bundle.mjs", &input, &jit_opts).unwrap();
        assert!(jit_res.code.contains("declarations: () => [MyCmp, MyDir, MyPipe]"));
    }

    #[test]
    fn component_linker_version_gates_block_syntax_optional_chaining_and_host_security() {
        let (_fs, _logger, opts) = mock_plugin_options();

        let link_cmp = |version: &str, tpl: &str| -> String {
            let src = format!(
                "import * as i0 from '@angular/core';\nexport class C {{}}\nC.ɵcmp = i0.ɵɵngDeclareComponent({{ minVersion: '0.0.0-PLACEHOLDER', version: '{version}', ngImport: i0, type: C, isInline: true, template: `{tpl}` }});"
            );
            link_file("/cmp.mjs", &src, &opts).unwrap().code
        };

        // Block syntax: enabled >= 17 & placeholder, disabled in 16.2.0
        assert!(link_cmp("17.0.0", "@defer {}").contains("ɵɵdefer("));
        assert!(link_cmp("0.0.0-PLACEHOLDER", "@defer {}").contains("ɵɵdefer("));
        assert!(
            link_cmp("16.2.0", "@Input() is a decorator. This is a brace }")
                .contains("@Input() is a decorator. This is a brace }")
        );

        // Optional chaining: `< 22` uses `== null`, `>= 22` and placeholder use `=== undefined`
        assert!(link_cmp("21.2.0", "{{ foo?.bar }}").contains(" == null"));
        assert!(!link_cmp("22.0.0", "{{ foo?.bar }}").contains(" == null"));
        assert!(!link_cmp("0.0.0-PLACEHOLDER", "{{ foo?.bar }}").contains(" == null"));

        // Host binding security validation rejects `attr.onmouseover` and `OnError`
        let unsafe_dir = "import * as i0 from '@angular/core';\nexport class D {}\nD.ɵdir = i0.ɵɵngDeclareDirective({ minVersion: '0.0.0-PLACEHOLDER', version: '22.0.6', ngImport: i0, type: D, host: { properties: { 'attr.onmouseover': 'this.pay' } } });";
        let err = link_file("/dir.mjs", unsafe_dir, &opts).unwrap_err();
        assert!(err.is_fatal());
        assert!(
            err.as_str()
                .contains("Binding to event attribute 'onmouseover' is disallowed for security reasons")
        );
    }

    #[test]
    fn external_template_source_mapping_and_umd_local_constant_scopes_work() {
        let (fs, _logger, opts) = mock_plugin_options();

        // 1. External `.html` template resolved via `.js.map`!
        let html_path = AbsoluteFsPath::new_unchecked("/pkg/my.component.html");
        let js_path = AbsoluteFsPath::new_unchecked("/pkg/my.component.js");
        let map_path = AbsoluteFsPath::new_unchecked("/pkg/my.component.js.map");

        let html_content = "<section>\n  <h1>{{ title }}</h1>\n</section>";
        let js_code = concat!(
            "import * as i0 from '@angular/core';\n",
            "export class ExtCmp {}\n",
            "ExtCmp.ɵcmp = i0.ɵɵngDeclareComponent({ minVersion: '17.0.0', version: '0.0.0-PLACEHOLDER', ngImport: i0, type: ExtCmp, template: '<section>\\n  <h1>{{ title }}</h1>\\n</section>' });\n",
            "//# sourceMappingURL=my.component.js.map\n"
        );

        // Compute exact UTF-16 column of the `'...'` template literal on line 2
        let line2 = js_code.lines().nth(2).unwrap();
        let tpl_byte = line2.find("'<section>").unwrap();
        let tpl_col = line2[..tpl_byte].encode_utf16().count();

        let input_map = RawSourceMap {
            version: 3,
            file: Some("my.component.js".to_owned()),
            source_root: None,
            sources: vec!["my.component.html".to_owned()],
            names: Vec::new(),
            sources_content: None,
            mappings: encode_vlq_mappings(&[
                vec![],
                vec![],
                vec![SourceMapSegment::mapped(tpl_col, 0, 0, 0)],
            ]),
        };

        fs.ensure_dir(&AbsoluteFsPath::new_unchecked("/pkg"))
            .unwrap();
        fs.write_file_str(&html_path, html_content).unwrap();
        fs.write_file_str(&js_path, js_code).unwrap();
        fs.write_file_str(&map_path, &input_map.to_json()).unwrap();

        let ext_res = link_file("/pkg/my.component.js", js_code, &opts).unwrap();
        assert!(ext_res.has_linked_declarations);
        assert!(
            ext_res.code.contains("ɵɵdomElementStart(0, \"section\")")
                || ext_res.code.contains("ɵɵelementStart(0, \"section\")"),
            "unexpected linked template output:\n{}",
            ext_res.code
        );
        let out_map = ext_res.map.expect("source map generated");
        assert!(
            out_map.sources.iter().any(|s| s.ends_with("my.component.html")),
            "expected external template in output sourcemap sources, got: {:?}",
            out_map.sources
        );

        // 2. UMD function parameter constant scope inserts `const _c0` at top of function body!
        let umd_code = r"
(function (i0) {
    class UmdCmp {}
    UmdCmp.ɵcmp = i0.ɵɵngDeclareComponent({ minVersion: '17.0.0', version: '0.0.0-PLACEHOLDER', ngImport: i0, type: UmdCmp, isInline: true, template: '<div></div>', queries: [{ propertyName: 'items', predicate: ['itemRef'], descendants: true }] });
})(ng.core);
";
        let umd_res = link_file("/pkg/umd.js", umd_code, &opts).unwrap();
        let fn_start = umd_res.code.find("function").unwrap();
        let fn_const = umd_res.code.find("const _c0 =").unwrap();
        let fn_class = umd_res.code.find("class UmdCmp").unwrap();
        assert!(fn_start < fn_const && fn_const < fn_class);

        // 3. Unbound `ngImport` wraps constants inside a local IIFE (`LocalEmitScope`)!
        let unbound_code = r"
function run() {
    class LocalCmp {}
    LocalCmp.ɵcmp = core.ɵɵngDeclareComponent({ minVersion: '17.0.0', version: '0.0.0-PLACEHOLDER', ngImport: core, type: LocalCmp, isInline: true, template: '<div></div>', queries: [{ propertyName: 'items', predicate: ['itemRef'], descendants: true }] });
}
";
        let unbound_res = link_file("/pkg/local.js", unbound_code, &opts).unwrap();
        assert!(unbound_res.code.contains("LocalCmp.ɵcmp = function () {"));
        assert!(unbound_res.code.contains("const _c0 ="));

        // 4. Missing `@angular/core` namespace import emitted when named `ɵɵngDeclare*` import is present
        let named_decl_import = r"
import { ɵɵngDeclarePipe } from '@angular/core';
export class AutoImpPipe {}
AutoImpPipe.ɵpipe = ɵɵngDeclarePipe({ minVersion: '14.0.0', version: '0.0.0-PLACEHOLDER', ngImport: i0, type: AutoImpPipe, name: 'autoImp' });
";
        let auto_imp_res = link_file("/pkg/auto.mjs", named_decl_import, &opts).unwrap();
        assert!(
            auto_imp_res
                .code
                .contains("import * as i0 from '@angular/core';")
                || auto_imp_res
                    .code
                    .contains("import * as i0 from \"@angular/core\";")
        );
        assert!(auto_imp_res.code.contains("i0.ɵɵdefinePipe("));

        // 5. `SourceType::Module` without imports inserts shared constants at very top of program
        let mod_no_imports = r"
var core;
class TopDir {}
TopDir.ɵdir = ɵɵngDeclareDirective({ minVersion: '14.0.0', version: '0.0.0-PLACEHOLDER', ngImport: core, type: TopDir, queries: [{ propertyName: 'q', predicate: ['refQ'], descendants: true }] });
";
        let mod_opts = opts.with_source_type(SourceType::Module);
        let mod_res = link_file("/pkg/top.js", mod_no_imports, &mod_opts).unwrap();
        let top_const = mod_res.code.find("const _c0 =").unwrap();
        let top_var = mod_res.code.find("var core;").unwrap();
        assert!(top_const < top_var);
    }
}

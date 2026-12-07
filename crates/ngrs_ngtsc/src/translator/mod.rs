//! Port of `@angular/compiler-cli/src/ngtsc/translator/`.
//!
//! Translates Angular Output AST (`ngrs_compiler::output::output_ast`) expressions, statements,
//! and `.d.ts` type annotations into `tsrs_ast` TypeScript AST nodes, managing imports via
//! [`ImportManager`].
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/translator/`

pub mod ast_factory;
pub mod context;
pub mod import_generator;
pub mod import_manager;
#[allow(clippy::module_inception)]
pub mod translator;
pub mod type_emitter;
pub mod type_translator;
pub mod typescript_ast_factory;
pub mod typescript_translator;

pub use ast_factory::{
    ArrowFunctionBodyNode, AstBinaryOperator, AstFactory, AstUnaryOperator, BuiltInType,
    DynamicImportTarget, ObjectLiteralAssignment, ObjectLiteralProperty, ObjectLiteralSpread,
    Parameter, SourceMapLocation, SourceMapRange, TemplateElement, TemplateLiteral,
    VariableDeclarationType,
};
pub use context::Context;
pub use import_generator::{ImportGenerator, ImportRequest, NoopImportGenerator};
pub use import_manager::{
    FinalizedImports, ImportManager, ImportManagerConfig, ImportTypeScriptTransform,
    create_ts_transform_for_import_manager, import_typescript_transform,
    preserve_reused_import_declaration, preset_import_manager_force_namespace_imports,
};
pub use translator::{
    ExpressionTranslatorVisitor, RecordWrappedNodeFn, TranslatorOptions, is_safe_access,
};
pub use type_emitter::{TypeEmitter, TypeReferenceTranslator, can_emit_type};
pub use type_translator::{translate_type, try_translate_type};
pub use typescript_ast_factory::{
    AttachedSourceMapRange, ExternalSourceMapSource, PureAnnotation,
    ScopedTranslatorEmitContextGuard, SourceMapLineAndCharacter, TypeScriptAstFactory,
    attach_comments, create_template_middle, create_template_tail,
    default_translator_emit_context, ts_int_expression, ts_numeric_expression,
};
pub use typescript_translator::{
    print_node, print_node_with_context, print_source_file, translate_expression,
    translate_statement, translate_statements,
};

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use indexmap::IndexMap;
    use ngrs_compiler::output::output_ast::{
        ArrayType, ArrowFunctionExpr, BinaryOperator, BinaryOperatorExpr, BOOL_TYPE,
        ConditionalExpr, DYNAMIC_TYPE, DeclareFunctionStmt, DeclareVarStmt, DynamicImportExpr,
        Expression, ExpressionType, ExternalExpr, ExternalReference, FixupExpr, FnParam,
        FunctionExpr, I18nMetaBlock, INFERRED_TYPE, IfStmt, InvokeFunctionExpr, JSDocComment,
        JSDocTag, JSDocTagName, LeadingComment, LiteralArrayExpr, LiteralExpr, LiteralMapEntry,
        LiteralMapExpr, LiteralPiece, LiteralValue, LocalizedString, MapType, NONE_TYPE,
        NUMBER_TYPE, NotExpr, ParenthesizedExpr, PlaceholderPiece, ReadKeyExpr, ReadPropExpr,
        ReadVarExpr, RegularExpressionLiteralExpr, ReturnStmt, STRING_TYPE, SpreadElementExpr,
        Statement, StmtModifier, TaggedTemplateLiteralExpr, TemplateLiteralElementExpr,
        TemplateLiteralExpr, TransplantedType, Type, TypeModifier, TypeofExpr, UnaryOperator,
        UnaryOperatorExpr, VoidExpr, WrappedNodeExpr, WriteKeyExpr, WritePropExpr, WriteVarExpr,
    };
    use ngrs_compiler::util::{ParseLocation, ParseSourceFile, ParseSourceSpan};
    use pretty_assertions::assert_eq;
    use tsrs_ast::{
        Kind, ModifierFlags, SourceFile, SourceFileParseOptions, is_class_declaration,
        is_interface_declaration, is_type_alias_declaration,
    };
    use tsrs_compiler::{Program, ProgramOptions, new_compiler_host, new_program};
    use tsrs_core::{
        CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptKind, ScriptTarget, Tristate,
        tspath::ComparePathsOptions,
    };
    use tsrs_parser::parse_source_file;
    use tsrs_printer::new_emit_context;
    use tsrs_tsoptions::new_parsed_command_line;
    use tsrs_vfs::{FS, bundled, vfstest};

    use super::*;
    use crate::imports::{
        AbsoluteModuleStrategy, LocalIdentifierStrategy, ModuleResolver, OwningModule, Reference,
        ReferenceEmitter, RelativePathStrategy,
    };
    use crate::reflection::TypeScriptReflectionHost;

    fn parse_ts(file_name: &str, code: &str) -> P<SourceFile> {
        let opts = SourceFileParseOptions {
            file_name: file_name.to_owned(),
            path: tsrs_core::tspath::Path::new(file_name),
            ..Default::default()
        };
        parse_source_file(opts, code, ScriptKind::TS)
    }

    /// Creates a single-threaded, `no_lib` `tsrs_compiler::Program` over virtual files.
    fn make_program(files: &[(&str, &str)]) -> &'static Program {
        let root_files: Vec<String> = files
            .iter()
            .filter(|(p, _)| !p.starts_with("/node_modules/"))
            .map(|(p, _)| (*p).to_owned())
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

    fn lit_int(n: i64) -> Expression {
        Expression::Literal(LiteralExpr::new(n, None, None))
    }

    fn lit_str(s: &str) -> Expression {
        Expression::Literal(LiteralExpr::new(s, None, None))
    }

    fn lit_bool(b: bool) -> Expression {
        Expression::Literal(LiteralExpr::new(b, None, None))
    }

    fn var(name: &str) -> Expression {
        Expression::ReadVar(ReadVarExpr::new(name))
    }

    #[test]
    fn context_switches_between_statement_and_expression_modes() {
        let expr_ctx = Context::new(false);
        assert!(!expr_ctx.is_statement);
        assert_eq!(expr_ctx.with_expression_mode(), Context::new(false));
        assert_eq!(expr_ctx.with_statement_mode(), Context::new(true));

        let stmt_ctx = Context::statement();
        assert!(stmt_ctx.is_statement);
        assert_eq!(stmt_ctx.with_statement_mode(), Context::new(true));
        assert_eq!(stmt_ctx.with_expression_mode(), Context::new(false));
    }

    #[test]
    fn translates_literals_operators_chains_regex_typeof_void_and_dynamic_imports() {
        let sf = parse_ts("/app/comp.ts", "export class AppComponent {}");

        // Negative numbers & primitives
        let neg_num = Expression::Literal(LiteralExpr::new(-42.5_f64, None, None));
        assert_eq!(
            print_node(translate_expression(
                sf,
                &neg_num,
                NoopImportGenerator::new(),
                TranslatorOptions::default()
            )),
            "-42.5"
        );

        let undef_expr = Expression::Literal(LiteralExpr::new(LiteralValue::Undefined, None, None));
        assert_eq!(
            print_node(translate_expression(
                sf,
                &undef_expr,
                NoopImportGenerator::new(),
                TranslatorOptions::default()
            )),
            "undefined"
        );

        // Binary, unary, postfix, not, typeof, void, conditional, parenthesized
        let inc_post = Expression::UnaryOperator(UnaryOperatorExpr::new(
            UnaryOperator::Increment,
            var("idx"),
            None,
            None,
            false,
            Vec::new(),
            false,
        ));
        assert_eq!(
            print_node(translate_expression(
                sf,
                &inc_post,
                NoopImportGenerator::new(),
                TranslatorOptions::default()
            )),
            "idx++"
        );

        let complex = Expression::Conditional(ConditionalExpr::new(
            Expression::Not(NotExpr::new(var("ready"), None)).and(
                Expression::Typeof(TypeofExpr::new(var("window"))).identical(lit_str("object")),
            ),
            Expression::Parenthesized(ParenthesizedExpr::new(var("count").plus(lit_int(1))))
                .multiply(lit_int(2)),
            Some(Expression::Void(VoidExpr::new(lit_int(0)))),
            None,
            None,
        ));
        assert_eq!(
            print_node(translate_expression(
                sf,
                &complex,
                NoopImportGenerator::new(),
                TranslatorOptions::default()
            )),
            "!ready && typeof window === \"object\" ? (count + 1) * 2 : void 0"
        );

        // Optional chaining: `ctx?.user?.[0]?.greet(1)`
        let mut opt_prop = ReadPropExpr::new(var("ctx"), "user", None, None);
        opt_prop.is_optional = true;
        let mut opt_key = ReadKeyExpr::new(Expression::ReadProp(opt_prop), lit_int(0), None, None);
        opt_key.is_optional = true;
        let mut opt_greet =
            ReadPropExpr::new(Expression::ReadKey(opt_key), "greet", None, None);
        opt_greet.is_optional = true;
        let chain_call = Expression::InvokeFunction(InvokeFunctionExpr::new(
            Expression::ReadProp(opt_greet),
            vec![lit_int(1)],
            None,
            None,
            false,
        ));
        assert!(is_safe_access(&chain_call));
        assert_eq!(
            print_node(translate_expression(
                sf,
                &chain_call,
                NoopImportGenerator::new(),
                TranslatorOptions::default()
            )),
            "ctx?.user?.[0]?.greet(1)"
        );

        // Regex literal & `new` instantiation & dynamic import with comment
        let regex = Expression::RegularExpressionLiteral(RegularExpressionLiteralExpr::new(
            "^[a-z]+$",
            Some("gi".to_owned()),
            None,
        ));
        assert_eq!(
            print_node(translate_expression(
                sf,
                &regex,
                NoopImportGenerator::new(),
                TranslatorOptions::default()
            )),
            "/^[a-z]+$/gi"
        );

        let new_expr = var("EventEmitter").instantiate(vec![lit_bool(true)]);
        assert_eq!(
            print_node(translate_expression(
                sf,
                &new_expr,
                NoopImportGenerator::new(),
                TranslatorOptions::default()
            )),
            "new EventEmitter(true)"
        );

        let dyn_imp = Expression::DynamicImport(DynamicImportExpr::new(
            "./lazy.chunk",
            None,
            Some("webpackChunkName: \"lazy\"".to_owned()),
        ));
        let dyn_printed = print_node(translate_expression(
            sf,
            &dyn_imp,
            NoopImportGenerator::new(),
            TranslatorOptions::default(),
        ));
        assert_eq!(
            dyn_printed,
            "import(/* webpackChunkName: \"lazy\" */ \"./lazy.chunk\")"
        );
    }

    #[test]
    fn translates_pure_calls_jsdoc_comments_arrays_objects_functions_and_statements() {
        let sf = parse_ts("/app/comp.ts", "export class AppComponent {}");
        let ec = new_emit_context();

        // Pure call with Terser `/*@__PURE__*/` vs Closure `/** @pureOrBreakMyCode */`
        let pure_call = Expression::InvokeFunction(InvokeFunctionExpr::new(
            var("ɵɵpureFunction0"),
            vec![var("fnRef")],
            None,
            None,
            true,
        ));
        let terser_node = translate_expression(
            sf,
            &pure_call,
            NoopImportGenerator::new(),
            TranslatorOptions::new().with_emit_context(ec),
        );
        assert_eq!(
            print_node_with_context(terser_node, None, Some(ec)),
            "/*@__PURE__*/ ɵɵpureFunction0(fnRef)"
        );

        let closure_node = translate_expression(
            sf,
            &pure_call,
            NoopImportGenerator::new(),
            TranslatorOptions::new()
                .with_emit_context(ec)
                .with_closure_annotations(true),
        );
        assert_eq!(
            print_node_with_context(closure_node, None, Some(ec)),
            "/** @pureOrBreakMyCode */ ɵɵpureFunction0(fnRef)"
        );

        // Object literal with quoted keys, comments, spread, array spread, arrow & function exprs
        let map_expr = Expression::LiteralMap(LiteralMapExpr::new(
            vec![
                LiteralMapEntry::Property(
                    ngrs_compiler::output::output_ast::LiteralMapPropertyAssignment::with_comments(
                        "type",
                        var("AppComponent"),
                        false,
                        vec![LeadingComment::new("component class", true, false)],
                    ),
                ),
                LiteralMapEntry::property("ng-host", lit_str("app-root"), true),
                LiteralMapEntry::spread(var("extraMeta")),
            ],
            None,
            None,
        ));
        let map_printed = print_node_with_context(
            translate_expression(
                sf,
                &map_expr,
                NoopImportGenerator::new(),
                TranslatorOptions::new().with_emit_context(ec),
            ),
            None,
            Some(ec),
        );
        assert!(map_printed.contains("/* component class */ type: AppComponent"));
        assert!(map_printed.contains("\"ng-host\": \"app-root\""));
        assert!(map_printed.contains("...extraMeta"));

        // Concise arrow returning object literal -> printer parenthesizes `() => ({ ok: true })`
        let concise_arrow = Expression::ArrowFunction(ArrowFunctionExpr::new(
            vec![FnParam::new("rf", Some(NUMBER_TYPE))],
            Expression::LiteralMap(LiteralMapExpr::new(
                vec![LiteralMapEntry::property("ok", lit_bool(true), false)],
                None,
                None,
            )),
            None,
            None,
        ));
        let arrow_printed = print_node_with_context(
            translate_expression(
                sf,
                &concise_arrow,
                NoopImportGenerator::new(),
                TranslatorOptions::new().with_emit_context(ec),
            ),
            None,
            Some(ec),
        );
        assert_eq!(arrow_printed, "(rf: number) => ({ ok: true })");

        // Statements: DeclareVar (`const` / `let` / `var`), DeclareFunction, IfStmt, ReturnStmt,
        // WriteVarExpr in statement vs expression mode, FixupExpr, JSDoc LeadingComment
        let shared_fixup = FixupExpr::new(Expression::LiteralArray(LiteralArrayExpr::new(
            vec![
                lit_int(1),
                Expression::SpreadElement(SpreadElementExpr::new(var("rest"), None)),
            ],
            None,
            None,
        )));
        let mut const_stmt = Statement::DeclareVar(DeclareVarStmt::new(
            "_c0",
            Some(Expression::Fixup(shared_fixup)),
            Some(INFERRED_TYPE),
            StmtModifier::Final,
            None,
            Vec::new(),
        ));
        const_stmt.add_leading_comment(JSDocComment::new(vec![JSDocTag::with_tag(
            JSDocTagName::Desc,
            None::<String>,
        )]));

        let const_printed = print_node_with_context(
            translate_statement(
                sf,
                &const_stmt,
                NoopImportGenerator::new(),
                TranslatorOptions::new().with_emit_context(ec),
            ),
            None,
            Some(ec),
        );
        assert_eq!(const_printed, "/** @desc */\nconst _c0 = [1, ...rest];");

        // Downleveled `var`
        let var_printed = print_node_with_context(
            translate_statement(
                sf,
                &const_stmt,
                NoopImportGenerator::new(),
                TranslatorOptions::new()
                    .with_emit_context(ec)
                    .with_downlevel_variable_declarations(true),
            ),
            None,
            Some(ec),
        );
        assert_eq!(var_printed, "/** @desc */\nvar _c0 = [1, ...rest];");

        // Function declaration with IfStmt, WriteProp, WriteKey, WriteVar, ReturnStmt
        let tpl_fn = Statement::DeclareFunction(DeclareFunctionStmt::new(
            "AppComponent_Template",
            vec![FnParam::new("rf", None), FnParam::new("ctx", None)],
            vec![
                Statement::If(IfStmt::new(
                    var("rf"). bitwise_and(lit_int(1)),
                    vec![
                        Expression::WriteVar(WriteVarExpr::new("x", lit_int(10), None, None))
                            .to_stmt(),
                        Expression::WriteProp(WritePropExpr::new(
                            var("ctx"),
                            "count",
                            Expression::WriteVar(WriteVarExpr::new("x", lit_int(20), None, None)),
                            None,
                            None,
                        ))
                        .to_stmt(),
                    ],
                    vec![
                        Expression::WriteKey(WriteKeyExpr::new(
                            var("ctx"),
                            lit_int(0),
                            lit_bool(false),
                            None,
                            None,
                        ))
                        .to_stmt(),
                    ],
                    None,
                    Vec::new(),
                )),
                Statement::Return(ReturnStmt::new(
                    Expression::Function(FunctionExpr::new(
                        vec![],
                        vec![Statement::Return(ReturnStmt::new(
                            var("ctx"),
                            None,
                            Vec::new(),
                        ))],
                        None,
                        None,
                        Some("inner".to_owned()),
                        Vec::new(),
                    )),
                    None,
                    Vec::new(),
                )),
            ],
            None,
            StmtModifier::None,
            None,
            Vec::new(),
        ));
        let fn_printed = print_node_with_context(
            translate_statement(
                sf,
                &tpl_fn,
                NoopImportGenerator::new(),
                TranslatorOptions::new().with_emit_context(ec),
            ),
            None,
            Some(ec),
        );
        assert!(fn_printed.contains("function AppComponent_Template(rf, ctx)"));
        assert!(fn_printed.contains("if (rf & 1)"));
        assert!(fn_printed.contains("x = 10;"));
        // Nested WriteVar inside WriteProp is in expression mode -> parenthesized `(x = 20)`!
        assert!(fn_printed.contains("ctx.count = (x = 20);"));
        assert!(fn_printed.contains("ctx[0] = false;"));
        assert!(fn_printed.contains("return function inner()"));
    }

    #[test]
    fn translates_localized_strings_template_literals_and_es5_downlevel_tagged_templates() {
        let sf = parse_ts("/app/i18n.ts", "export class Greeter {}");
        let mut imports = ImportManager::new(ImportManagerConfig::default().with_single_quotes(true));

        let file = Arc::new(ParseSourceFile::new("<h1>Hello {{ name }}!</h1>", "/app/i18n.html"));
        let span = ParseSourceSpan::new(
            ParseLocation::new(Arc::clone(&file), 4, 0, 4),
            ParseLocation::new(file, 21, 0, 21),
        );

        let localized = Expression::Localized(LocalizedString::new(
            I18nMetaBlock {
                meaning: Some("header".to_owned()),
                description: Some("Greeting title".to_owned()),
                custom_id: Some("welcomeId".to_owned()),
                ..Default::default()
            },
            vec![
                LiteralPiece::new("Hello ", Some(span.clone())),
                LiteralPiece::new("!", None),
            ],
            vec![PlaceholderPiece::new("INTERPOLATION", None, None)],
            vec![var("ctx").prop("name")],
            Some(span),
        ));

        // Modern ES2015+ `$localize` tagged template
        let es2015_node = translate_expression(
            sf,
            &localized,
            &mut imports,
            TranslatorOptions::default(),
        );
        assert_eq!(
            print_node(es2015_node),
            "$localize `:header|Greeting title@@welcomeId:Hello ${ctx.name}:INTERPOLATION:!`"
        );

        // ES5 downleveled `$localize(__makeTemplateObject(...), ...)` importing `tslib`
        let es5_node = translate_expression(
            sf,
            &localized,
            &mut imports,
            TranslatorOptions::new().with_downlevel_tagged_templates(true),
        );
        assert_eq!(
            print_node(es5_node),
            "$localize(__makeTemplateObject([\
\":header|Greeting title@@welcomeId:Hello \", \":INTERPOLATION:!\"], [\
\":header|Greeting title@@welcomeId:Hello \", \":INTERPOLATION:!\"]), ctx.name)"
        );

        // Untagged & custom tagged template literals
        let untagged = Expression::TemplateLiteral(TemplateLiteralExpr::new(
            vec![
                TemplateLiteralElementExpr::new("count=", None, None),
                TemplateLiteralElementExpr::new("", None, None),
            ],
            vec![lit_int(3)],
        ));
        let tagged = Expression::TaggedTemplateLiteral(TaggedTemplateLiteralExpr::new(
            var("html"),
            TemplateLiteralExpr::new(
                vec![TemplateLiteralElementExpr::new("plain", None, None)],
                vec![],
            ),
            None,
            None,
        ));
        assert_eq!(
            print_node(translate_expression(
                sf,
                &untagged,
                &mut imports,
                TranslatorOptions::default()
            )),
            "`count=${3}`"
        );
        assert_eq!(
            print_node(translate_expression(
                sf,
                &tagged,
                &mut imports,
                TranslatorOptions::default()
            )),
            "html `plain`"
        );

        // Verify `ImportManager` transform added `import { __makeTemplateObject } from 'tslib';`
        let transformed_sf = import_typescript_transform(&imports, sf, &[], None);
        let full_output = print_source_file(transformed_sf, None);
        assert!(full_output.contains("import { __makeTemplateObject } from 'tslib';"));
    }

    #[test]
    fn translates_wrapped_ts_nodes_external_expr_ivy_component_def_and_transforms_source_file() {
        let sf = parse_ts(
            "/app/app.component.ts",
            "import { Input } from '@angular/core';\nexport class AppComponent {\n    title = 'hi';\n}\n",
        );
        let ec = new_emit_context();

        // Extract original `AppComponent` class identifier from the parsed SourceFile
        let class_stmt = sf.statements().nodes()[1];
        assert!(is_class_declaration(class_stmt));
        let app_comp_ident = class_stmt.name().unwrap();

        // Force namespace imports (`import * as i0 from '@angular/core'`) like Ivy JS emission!
        let mut imports = ImportManager::new(
            preset_import_manager_force_namespace_imports().with_single_quotes(true),
        );

        let mut recorded_count = 0usize;

        // Build `AppComponent.ɵcmp = /*@__PURE__*/ i0.ɵɵdefineComponent({ type: AppComponent, selectors: [["app-root"]], decls: 1, vars: 0 });`
        let define_comp_ext = Expression::External(ExternalExpr::new(
            ExternalReference::new(Some("@angular/core"), Some("ɵɵdefineComponent")),
            None,
            None,
            None,
        ));
        let wrapped_comp = Expression::WrappedNode(WrappedNodeExpr::new(app_comp_ident));
        let cmp_def = BinaryOperatorExpr::new(
            BinaryOperator::Assign,
            wrapped_comp.clone().prop("ɵcmp"),
            define_comp_ext.call_fn_with_options(
                vec![Expression::LiteralMap(LiteralMapExpr::new(
                    vec![
                        LiteralMapEntry::property("type", wrapped_comp, false),
                        LiteralMapEntry::property(
                            "selectors",
                            Expression::LiteralArray(LiteralArrayExpr::new(
                                vec![Expression::LiteralArray(LiteralArrayExpr::new(
                                    vec![lit_str("app-root")],
                                    None,
                                    None,
                                ))],
                                None,
                                None,
                            )),
                            false,
                        ),
                        LiteralMapEntry::property("decls", lit_int(1), false),
                        LiteralMapEntry::property("vars", lit_int(0), false),
                    ],
                    None,
                    None,
                ))],
                None,
                true,
                Vec::new(),
            ),
            None,
            None,
            Vec::new(),
        );
        let cmp_stmt = Statement::Expression(
            ngrs_compiler::output::output_ast::ExpressionStmt::new(
                Expression::BinaryOperator(cmp_def),
                None,
                Vec::new(),
            ),
        );

        let ts_cmp_stmt = translate_statement(
            sf,
            &cmp_stmt,
            &mut imports,
            TranslatorOptions::new()
                .with_emit_context(ec)
                .with_record_wrapped_node(|_| {
                    recorded_count += 1;
                }),
        );
        assert_eq!(recorded_count, 2);

        let stmt_text = print_node_with_context(ts_cmp_stmt, Some(sf), Some(ec));
        assert!(stmt_text.starts_with(
            "AppComponent.ɵcmp = /*@__PURE__*/ i0.ɵɵdefineComponent({"
        ));
        assert!(stmt_text.contains("type: AppComponent"));
        assert!(stmt_text.contains("selectors: [[\"app-root\"]]"));

        // Transform the SourceFile via `create_ts_transform_for_import_manager`
        let mut extra = IndexMap::new();
        extra.insert(sf.file_name().to_owned(), vec![ts_cmp_stmt]);
        let transform = create_ts_transform_for_import_manager(&imports, Some(extra), Some(ec));
        let updated_sf = transform.transform_source_file(sf);
        let emitted_file = print_source_file(updated_sf, Some(ec));

        assert!(emitted_file.contains("import { Input } from '@angular/core';"));
        assert!(emitted_file.contains("import * as i0 from '@angular/core';"));
        assert!(emitted_file.contains("AppComponent.ɵcmp = /*@__PURE__*/ i0.ɵɵdefineComponent("));
        assert!(emitted_file.contains("export class AppComponent"));
    }

    #[test]
    fn import_manager_reuses_and_deletes_existing_named_imports() {
        let sf = parse_ts(
            "/app/widget.ts",
            "import { Component, OnInit } from '@angular/core';\nexport class Widget {}\n",
        );
        let mut imports = ImportManager::new(ImportManagerConfig::default().with_single_quotes(true));

        // Remove `Component` decorator import, reuse `OnInit`, and append ` ChangeDetectionStrategy `
        imports.remove_import(sf, "Component", "@angular/core");
        let on_init_ident = imports.add_named_import(sf, "@angular/core", "OnInit");
        let cds_ident =
            imports.add_named_import(sf, "@angular/core", "ChangeDetectionStrategy");
        assert_eq!(on_init_ident.text(), "OnInit");
        assert_eq!(cds_ident.text(), "ChangeDetectionStrategy");

        let updated = import_typescript_transform(&imports, sf, &[], None);
        let printed = print_source_file(updated, None);
        assert!(printed.contains("import { OnInit, ChangeDetectionStrategy } from '@angular/core';"));
        assert!(!printed.contains("Component"));
    }

    #[test]
    fn translates_dts_component_declaration_types_and_transplanted_generic_types() {
        crate::file_system::testing::init_mock_file_system(
            crate::file_system::testing::MockOsKind::Unix,
            None,
        );
        let program = make_program(&[
            (
                "/node_modules/@angular/core/index.d.ts",
                r"
                export interface NgIterable<T> {}
                export interface ɵɵComponentDeclaration<
                    T,
                    Selector extends string,
                    ExportAs extends string[],
                    InputMap,
                    OutputMap,
                    QueryFields extends string[],
                    NgContentSelectors extends string[],
                    IsStandalone extends boolean,
                    HostDirectives
                > {}
                ",
            ),
            (
                "/app/shared.ts",
                r"
                import { NgIterable } from '@angular/core';
                export interface UserItem {
                    id: number;
                }
                export type ItemList = NgIterable<UserItem>;
                ",
            ),
            (
                "/app/list.component.ts",
                r"
                import { ItemList } from './shared';
                export class ListComponent<T> {
                    items!: ItemList;
                    value!: T;
                }
                ",
            ),
        ]);

        let reflector = TypeScriptReflectionHost::from_program(program);
        let resolver = ModuleResolver::from_program(program);
        let emitter = ReferenceEmitter::new(vec![
            Box::new(LocalIdentifierStrategy::new()),
            Box::new(AbsoluteModuleStrategy::new(
                program,
                resolver,
                TypeScriptReflectionHost::from_program(program),
            )),
            Box::new(RelativePathStrategy::new(
                TypeScriptReflectionHost::from_program(program),
            )),
        ]);

        let list_sf = program.get_source_file("/app/list.component.ts").unwrap();
        let shared_sf = program.get_source_file("/app/shared.ts").unwrap();

        // Locate `ListComponent` class & `ItemList` type alias AST nodes
        let list_cls_node = list_sf
            .statements()
            .nodes()
            .iter()
            .copied()
            .find(|&s| is_class_declaration(s))
            .unwrap();
        let list_ident = list_cls_node.name().unwrap();
        let list_type_param = list_cls_node
            .as_class_declaration()
            .type_parameters()
            .unwrap()
            .nodes()[0];

        let item_list_alias = shared_sf
            .statements()
            .nodes()
            .iter()
            .copied()
            .find(|&s| is_type_alias_declaration(s))
            .unwrap();
        assert!(
            shared_sf
                .statements()
                .nodes()
                .iter()
                .any(|&s| is_interface_declaration(s))
        );
        let item_list_rhs_type_node = item_list_alias
            .as_type_alias_declaration()
            .type_()
            .expect("ItemList must have a RHS TypeNode");
        assert!(can_emit_type(item_list_rhs_type_node, |_| true));

        let mut dts_imports = ImportManager::new(
            preset_import_manager_force_namespace_imports().with_single_quotes(true),
        );

        // Build `i0.ɵɵComponentDeclaration<ListComponent<any>, "app-list", ["appList"], { "items": { "alias": "items"; "required": false; }; "extra": typeof localCfg; }, {}, never, ["*"], true, [i1.NgIterable<i2.UserItem>]>`
        let cmp_decl_type = Type::Expression(ExpressionType::new(
            Expression::External(ExternalExpr::new(
                ExternalReference::new(Some("@angular/core"), Some("ɵɵComponentDeclaration")),
                None,
                None,
                None,
            )),
            TypeModifier::None,
            Some(vec![
                // T: ListComponent<any>
                Type::Expression(ExpressionType::new(
                    Expression::WrappedNode(WrappedNodeExpr::new(list_ident)),
                    TypeModifier::None,
                    Some(vec![DYNAMIC_TYPE]),
                )),
                // Selector: "app-list"
                Type::Expression(ExpressionType::new(
                    lit_str("app-list"),
                    TypeModifier::None,
                    None,
                )),
                // ExportAs: ["appList"]
                Type::Expression(ExpressionType::new(
                    Expression::LiteralArray(LiteralArrayExpr::new(
                        vec![lit_str("appList")],
                        None,
                        None,
                    )),
                    TypeModifier::None,
                    None,
                )),
                // InputMap: { "items": { "alias": "items"; "required": false; }; config: typeof localCfg; }
                Type::Expression(ExpressionType::new(
                    Expression::LiteralMap(LiteralMapExpr::new(
                        vec![
                            LiteralMapEntry::property(
                                "items",
                                Expression::LiteralMap(LiteralMapExpr::new(
                                    vec![
                                        LiteralMapEntry::property(
                                            "alias",
                                            lit_str("items"),
                                            true,
                                        ),
                                        LiteralMapEntry::property(
                                            "required",
                                            lit_bool(false),
                                            true,
                                        ),
                                    ],
                                    None,
                                    None,
                                )),
                                true,
                            ),
                            LiteralMapEntry::property("config", var("localCfg"), false),
                        ],
                        None,
                        None,
                    )),
                    TypeModifier::None,
                    None,
                )),
                // OutputMap: { [key: string]: string[] }
                Type::Map(MapType::new(
                    Some(Type::Array(ArrayType::new(STRING_TYPE, TypeModifier::None))),
                    TypeModifier::None,
                )),
                // QueryFields: never
                NONE_TYPE,
                // NgContentSelectors: [boolean, ...string[]]
                Type::Expression(ExpressionType::new(
                    Expression::LiteralArray(LiteralArrayExpr::new(
                        vec![
                            Expression::WrappedNode(WrappedNodeExpr::new(
                                translate_type(
                                    &BOOL_TYPE,
                                    list_sf,
                                    &reflector,
                                    &emitter,
                                    &mut dts_imports,
                                ),
                            )),
                            Expression::SpreadElement(SpreadElementExpr::new(
                                Expression::WrappedNode(WrappedNodeExpr::new(
                                    translate_type(
                                        &Type::Array(ArrayType::new(
                                            STRING_TYPE,
                                            TypeModifier::None,
                                        )),
                                        list_sf,
                                        &reflector,
                                        &emitter,
                                        &mut dts_imports,
                                    ),
                                )),
                                None,
                            )),
                        ],
                        None,
                        None,
                    )),
                    TypeModifier::None,
                    None,
                )),
                // IsStandalone: true
                Type::Expression(ExpressionType::new(lit_bool(true), TypeModifier::None, None)),
                // TransplantedType from `/app/shared.ts`: `NgIterable<UserItem>` -> `i0.NgIterable<i1.UserItem>`!
                Type::Transplanted(TransplantedType::new(
                    Reference::with_owning_module(
                        item_list_rhs_type_node,
                        None::<OwningModule>,
                    ),
                    TypeModifier::None,
                )),
            ]),
        ));

        let ts_type_node = translate_type(
            &cmp_decl_type,
            list_sf,
            &reflector,
            &emitter,
            &mut dts_imports,
        );

        // Also test WrappedNodeExpr wrapping a TypeParameterDeclaration (`T`)
        let tp_type = Type::Expression(ExpressionType::new(
            Expression::WrappedNode(WrappedNodeExpr::new(list_type_param)),
            TypeModifier::None,
            None,
        ));
        let tp_ts_node = translate_type(
            &tp_type,
            list_sf,
            &reflector,
            &emitter,
            &mut dts_imports,
        );
        assert_eq!(print_node(tp_ts_node), "T");

        // Build `static ɵcmp: <ts_type_node>;` on `ListComponent` in `.d.ts` and emit full `.d.ts`!
        let f = dts_imports.factory();
        let static_mod = f.new_modifier_list(vec![f.new_modifier(Kind::StaticKeyword)]);
        assert!(static_mod.modifier_flags.intersects(ModifierFlags::Static));
        let cmp_prop_decl = f.new_property_declaration(
            Some(static_mod),
            f.new_identifier("ɵcmp"),
            None,
            Some(ts_type_node),
            None,
        );
        let prop_printed = print_node(cmp_prop_decl);
        assert_eq!(
            prop_printed,
            r#"static ɵcmp: i0.ɵɵComponentDeclaration<ListComponent<any>, "app-list", [
    "appList"
], {
    "items": {
        "alias": "items";
        "required": false;
    };
    config: typeof localCfg;
}, {
    [key: string]: string[];
}, never, [
    boolean,
    ...string[]
], true, i0.NgIterable<i1.UserItem>>;"#
        );

        // Verify `.d.ts` imports generated by `ImportManager` include both `@angular/core` (`i0`) and `./shared` (`i1`)!
        let dts_sf = parse_ts("/app/list.component.d.ts", "export declare class ListComponent<T> {}\n");
        // Finalize imports on `list_sf`
        let updated_list_sf = import_typescript_transform(&dts_imports, list_sf, &[], None);
        let full_dts_like = print_source_file(updated_list_sf, None);
        assert!(full_dts_like.contains("import * as i0 from '@angular/core';"));
        assert!(full_dts_like.contains("import * as i1 from './shared';"));
        let _ = dts_sf;
    }
}

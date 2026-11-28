//! Translating Angular Output AST [`Type`]s into TypeScript `.d.ts` `TypeNode`s (`translate_type`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/translator/src/type_translator.ts`.

use std::cell::RefCell;
use std::rc::Rc;

use ngrs_compiler::output::output_ast::{
    ArrayType, ArrowFunctionExpr, BinaryOperatorExpr, BuiltinType, BuiltinTypeName, CommaExpr,
    ConditionalExpr, DynamicImportExpr, Expression, ExpressionType, ExpressionVisitor,
    ExternalExpr, FunctionExpr, InstantiateExpr, InvokeFunctionExpr, LiteralArrayExpr, LiteralExpr,
    LiteralMapEntry, LiteralMapExpr, LiteralValue, LocalizedString, MapType, NotExpr,
    ParenthesizedExpr, ReadKeyExpr, ReadPropExpr, ReadVarExpr, RegularExpressionLiteralExpr,
    SpreadElementExpr, TaggedTemplateLiteralExpr, TemplateLiteralElementExpr, TemplateLiteralExpr,
    TransplantedType, Type, TypeVisitor, TypeofExpr, UnaryOperatorExpr, VoidExpr, WrappedNodeExpr,
    WriteKeyExpr, WritePropExpr, WriteVarExpr,
};
use tsrs_ast::{
    Kind, Node, NodeFactory, NodeVisitor, NodeVisitorHooks, SourceFile, TokenFlags,
    get_source_file_of_node, is_entity_name, is_identifier, is_literal_expression,
    is_property_access_expression, is_qualified_name, is_regular_expression_literal,
    is_type_node, is_type_parameter_declaration, is_type_query_node, is_type_reference_node,
    new_node_visitor,
};
use tsrs_core::P;

use super::context::Context;
use super::import_generator::ImportRequest;
use super::import_manager::ImportManager;
use super::type_emitter::{TypeEmitter, clone_synthesized_literal, detach_entity_name};
use super::typescript_ast_factory::{
    ts_int_expression, ts_numeric_expression, unwrap_node_from_wrapped,
    unwrap_transplanted_type_payload,
};
use crate::diagnostics::FatalDiagnosticError;
use crate::imports::{
    ImportFlags, OwningModule, Reference, ReferenceEmitter, assert_successful_reference_emit,
};
use crate::reflection::{ReflectionHost, ViaModule};

/// Translates an Output AST [`Type`] into a `tsrs_ast` `TypeNode` (`P<Node>`) within `context_file`,
/// registering any required imports in `imports`.
///
/// Panics if reference emission fails (use [`try_translate_type`] to recover a
/// [`FatalDiagnosticError`]).
///
/// Mirrors `translateType` in `@angular/compiler-cli/src/ngtsc/translator/src/type_translator.ts`.
pub fn translate_type(
    r#type: &Type,
    context_file: P<SourceFile>,
    reflector: &dyn ReflectionHost,
    ref_emitter: &ReferenceEmitter<'_>,
    imports: &mut ImportManager,
) -> P<Node> {
    try_translate_type(r#type, context_file, reflector, ref_emitter, imports)
        .unwrap_or_else(|err| panic!("Failed to translate type: {err}"))
}

/// Fallible variant of [`translate_type`] returning [`FatalDiagnosticError`] if a referenced type
/// declaration cannot be imported into `context_file`.
pub fn try_translate_type(
    r#type: &Type,
    context_file: P<SourceFile>,
    reflector: &dyn ReflectionHost,
    ref_emitter: &ReferenceEmitter<'_>,
    imports: &mut ImportManager,
) -> Result<P<Node>, FatalDiagnosticError> {
    let mut visitor = TypeTranslatorVisitor::new(imports, context_file, reflector, ref_emitter);
    let mut ctx = Context::expression();
    let result = r#type.visit_type(&mut visitor, &mut ctx);
    if let Some(err) = visitor.fatal_error.take() {
        return Err(err);
    }
    Ok(result)
}

struct TypeTranslatorVisitor<'a, 'e> {
    imports: &'a mut ImportManager,
    factory: NodeFactory,
    context_file: P<SourceFile>,
    reflector: &'a dyn ReflectionHost,
    ref_emitter: &'a ReferenceEmitter<'e>,
    fatal_error: Option<FatalDiagnosticError>,
}

impl<'a, 'e> TypeTranslatorVisitor<'a, 'e> {
    fn new(
        imports: &'a mut ImportManager,
        context_file: P<SourceFile>,
        reflector: &'a dyn ReflectionHost,
        ref_emitter: &'a ReferenceEmitter<'e>,
    ) -> Self {
        let factory = imports.factory().clone();
        Self {
            imports,
            factory,
            context_file,
            reflector,
            ref_emitter,
            fatal_error: None,
        }
    }

    fn translate_type_inner(&mut self, r#type: &Type, context: &mut Context) -> P<Node> {
        let type_node = r#type.visit_type(self, context);
        assert!(
            is_type_node(type_node),
            "A Type must translate to a TypeNode, but was {:?}",
            type_node.kind()
        );
        type_node
    }

    fn translate_expression_inner(&mut self, expr: &Expression, context: &mut Context) -> P<Node> {
        let type_node = expr.visit_expression(self, context);
        assert!(
            is_type_node(type_node),
            "An Expression in type position must translate to a TypeNode, but was {:?}",
            type_node.kind()
        );
        type_node
    }

    /// If `name`'s leftmost identifier resolves to an import in its source file, replaces it with
    /// a namespaced/imported reference registered via `ImportManager` (`as_type_reference = true`).
    fn route_entity_name_through_import_manager(&mut self, name: P<Node>) -> P<Node> {
        let mut leftmost = name;
        while is_qualified_name(leftmost) {
            leftmost = leftmost.as_qualified_name().left();
        }
        if !is_identifier(leftmost) {
            return detach_entity_name(&self.factory, name);
        }
        // Synthetic identifiers (with no parent) cannot be resolved via `get_import_of_identifier`
        // and shouldn't be rewritten (e.g. global `ReturnType`, `Pick`, etc.).
        if leftmost.parent().is_none() {
            return detach_entity_name(&self.factory, name);
        }
        let Some(imp) = self.reflector.get_import_of_identifier(leftmost) else {
            return detach_entity_name(&self.factory, name);
        };
        let namespaced = self.imports.add_import(
            ImportRequest::named(self.context_file, imp.from, imp.name).as_type_reference(true),
        );
        replace_leftmost_entity_name(&self.factory, name, namespaced)
    }

    fn route_entity_names_in_type_node_through_import_manager(
        &mut self,
        type_node: P<Node>,
    ) -> P<Node> {
        self.visit_routed_node(type_node)
    }

    fn visit_routed_node(&mut self, node: P<Node>) -> P<Node> {
        if is_type_reference_node(node) {
            let tr = node.as_type_reference_node();
            let type_name = self.route_entity_name_through_import_manager(tr.type_name());
            let type_args = tr.type_arguments().map(|args| {
                let visited: Vec<P<Node>> = args
                    .nodes()
                    .iter()
                    .map(|&arg| self.visit_routed_node(arg))
                    .collect();
                self.factory.new_node_list(visited)
            });
            return self.factory.new_type_reference_node(type_name, type_args);
        }

        if is_type_query_node(node) {
            let tq = node.as_type_query_node();
            let expr_name = self.route_entity_name_through_import_manager(tq.expr_name());
            let type_args = tq.type_arguments().map(|args| {
                let visited: Vec<P<Node>> = args
                    .nodes()
                    .iter()
                    .map(|&arg| self.visit_routed_node(arg))
                    .collect();
                self.factory.new_node_list(visited)
            });
            return self.factory.new_type_query_node(expr_name, type_args);
        }

        if is_literal_expression(node) || is_regular_expression_literal(node) {
            return clone_synthesized_literal(&self.factory, node);
        }

        if is_identifier(node) && get_source_file_of_node(node).is_some() {
            return self
                .factory
                .new_identifier(self.factory.alloc_text(node.text()));
        }

        let factory = self.factory.clone();
        let self_addr = std::ptr::from_mut::<Self>(self) as usize;
        let in_call = Rc::new(RefCell::new(()));
        let mut visitor: NodeVisitor = new_node_visitor(
            Some(Rc::new(move |_v, child| {
                let _guard = in_call.borrow_mut();
                // SAFETY: `visitor` executes synchronously inside `node.visit_each_child` below,
                // and `in_call` guarantees exclusive mutable access during each recursive call.
                let this = unsafe { &mut *(self_addr as *mut TypeTranslatorVisitor<'static, 'static>) };
                Some(this.visit_routed_node(child))
            })),
            Some(factory),
            NodeVisitorHooks::default(),
        );
        node.visit_each_child(&mut visitor)
    }

    fn translate_type_reference(
        &mut self,
        type_ref: P<Node>,
        context: &mut Context,
        via_module: Option<&OwningModule>,
    ) -> Option<P<Node>> {
        let type_name = type_ref.as_type_reference_node().type_name();
        let target = if is_identifier(type_name) {
            type_name
        } else if is_qualified_name(type_name) {
            type_name.as_qualified_name().right()
        } else {
            return None;
        };

        // Type parameter references (`T` in `class Foo<T> { x: T }`) resolve to a
        // `TypeParameterDeclaration`, which can be emitted directly by name without importing!
        let declaration = self
            .reflector
            .get_declaration_of_identifier(target)
            .unwrap_or_else(|| {
                panic!(
                    "Unable to statically determine the declaration file of type node {}",
                    target.text()
                )
            });

        if is_type_parameter_declaration(declaration.node) {
            let ident = self
                .factory
                .new_identifier(self.factory.alloc_text(target.text()));
            return Some(self.factory.new_type_reference_node(ident, None));
        }

        let reference = match &declaration.via_module {
            Some(ViaModule::Ambient) => Reference::ambient(declaration.node),
            Some(ViaModule::Module(specifier)) => {
                let resolution_ctx = get_source_file_of_node(type_ref)
                    .map_or_else(|| self.context_file.file_name().to_owned(), |sf| {
                        sf.file_name().to_owned()
                    });
                Reference::with_owning_module(
                    declaration.node,
                    Some(OwningModule::new(specifier.clone(), resolution_ctx)),
                )
            }
            None => Reference::with_owning_module(declaration.node, via_module.cloned()),
        };

        let emitted = self.ref_emitter.emit(
            &reference,
            self.context_file,
            ImportFlags::NoAliasing
                | ImportFlags::AllowTypeImports
                | ImportFlags::AllowAmbientReferences,
        );

        let emitted_ref = match assert_successful_reference_emit(emitted, target, "type") {
            Ok(ok) => ok,
            Err(fatal) => {
                self.fatal_error = Some(fatal);
                // Return a dummy `any`-like TypeReferenceNode so `TypeEmitter` finishes unwinding
                // cleanly and `try_translate_type` surfaces `self.fatal_error`.
                let placeholder = self
                    .factory
                    .new_identifier(self.factory.alloc_text(target.text()));
                return Some(self.factory.new_type_reference_node(placeholder, None));
            }
        };

        let type_node = self.translate_expression_inner(&emitted_ref.expression, context);
        assert!(
            is_type_reference_node(type_node),
            "Expected TypeReferenceNode for emitted reference, got {:?}.",
            type_node.kind()
        );
        Some(type_node)
    }
}

impl TypeVisitor for TypeTranslatorVisitor<'_, '_> {
    type Context = Context;
    type Result = P<Node>;

    fn visit_builtin_type(
        &mut self,
        r#type: &BuiltinType,
        _context: &mut Self::Context,
    ) -> Self::Result {
        match r#type.name {
            BuiltinTypeName::Bool => self.factory.new_keyword_type_node(Kind::BooleanKeyword),
            BuiltinTypeName::Dynamic => self.factory.new_keyword_type_node(Kind::AnyKeyword),
            BuiltinTypeName::Int | BuiltinTypeName::Number => {
                self.factory.new_keyword_type_node(Kind::NumberKeyword)
            }
            BuiltinTypeName::String => self.factory.new_keyword_type_node(Kind::StringKeyword),
            BuiltinTypeName::None => self.factory.new_keyword_type_node(Kind::NeverKeyword),
            BuiltinTypeName::Function => self
                .factory
                .new_type_reference_node(self.factory.new_identifier("Function"), None),
            BuiltinTypeName::Inferred => {
                panic!("Unsupported builtin type in TypeTranslatorVisitor: Inferred")
            }
        }
    }

    fn visit_expression_type(
        &mut self,
        r#type: &ExpressionType,
        context: &mut Self::Context,
    ) -> Self::Result {
        let type_node = self.translate_expression_inner(&r#type.value, context);
        let Some(type_params) = &r#type.type_params else {
            return type_node;
        };

        assert!(
            is_type_reference_node(type_node),
            "An ExpressionType with type arguments must translate into a TypeReferenceNode, got {:?}",
            type_node.kind()
        );
        assert!(
            type_node.as_type_reference_node().type_arguments().is_none(),
            "An ExpressionType with type arguments cannot have multiple levels of type arguments"
        );

        let type_args: Vec<P<Node>> = type_params
            .iter()
            .map(|param| self.translate_type_inner(param, context))
            .collect();
        let arg_list = (!type_args.is_empty()).then(|| self.factory.new_node_list(type_args));
        self.factory.new_type_reference_node(
            type_node.as_type_reference_node().type_name(),
            arg_list,
        )
    }

    fn visit_array_type(
        &mut self,
        r#type: &ArrayType,
        context: &mut Self::Context,
    ) -> Self::Result {
        let elem = self.translate_type_inner(&r#type.of, context);
        self.factory.new_array_type_node(elem)
    }

    fn visit_map_type(&mut self, r#type: &MapType, context: &mut Self::Context) -> Self::Result {
        let parameter = self.factory.new_parameter_declaration(
            None,
            None,
            self.factory.new_identifier("key"),
            None,
            Some(self.factory.new_keyword_type_node(Kind::StringKeyword)),
            None,
        );
        let value_type = match &r#type.value_type {
            Some(vt) => self.translate_type_inner(vt, context),
            None => self.factory.new_keyword_type_node(Kind::UnknownKeyword),
        };
        let index_sig = self.factory.new_index_signature_declaration(
            None,
            Some(self.factory.new_node_list(vec![parameter])),
            Some(value_type),
        );
        self.factory
            .new_type_literal_node(self.factory.new_node_list(vec![index_sig]))
    }

    fn visit_transplanted_type(
        &mut self,
        ast: &TransplantedType,
        context: &mut Self::Context,
    ) -> Self::Result {
        let (node, via_module) = unwrap_transplanted_type_payload(&ast.r#type).unwrap_or_else(|| {
            panic!(
                "A TransplantedType must wrap a TypeNode or Reference<TypeNode>, got {:?}",
                ast.r#type
            )
        });

        assert!(
            is_type_node(node),
            "A TransplantedType must wrap a TypeNode, got {:?}",
            node.kind()
        );

        let factory = self.factory.clone();
        let mut emitter = TypeEmitter::with_factory(
            |type_ref| self.translate_type_reference(type_ref, context, via_module.as_ref()),
            factory,
        );
        emitter.emit_type(node)
    }
}

impl ExpressionVisitor for TypeTranslatorVisitor<'_, '_> {
    type Context = Context;
    type Result = P<Node>;

    fn visit_read_var_expr(
        &mut self,
        ast: &ReadVarExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        assert!(
            !ast.name.is_empty(),
            "ReadVarExpr with empty variable name in type"
        );
        let ident = self
            .factory
            .new_identifier(self.factory.alloc_text(&ast.name));
        self.factory.new_type_query_node(ident, None)
    }

    fn visit_write_var_expr(
        &mut self,
        _ast: &WriteVarExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        panic!("WriteVarExpr is not supported in TypeTranslatorVisitor");
    }

    fn visit_write_key_expr(
        &mut self,
        _ast: &WriteKeyExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        panic!("WriteKeyExpr is not supported in TypeTranslatorVisitor");
    }

    fn visit_write_prop_expr(
        &mut self,
        _ast: &WritePropExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        panic!("WritePropExpr is not supported in TypeTranslatorVisitor");
    }

    fn visit_invoke_function_expr(
        &mut self,
        _ast: &InvokeFunctionExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        panic!("InvokeFunctionExpr is not supported in TypeTranslatorVisitor");
    }

    fn visit_tagged_template_literal_expr(
        &mut self,
        _ast: &TaggedTemplateLiteralExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        panic!("TaggedTemplateLiteralExpr is not supported in TypeTranslatorVisitor");
    }

    fn visit_template_literal_expr(
        &mut self,
        _ast: &TemplateLiteralExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        panic!("TemplateLiteralExpr is not supported in TypeTranslatorVisitor");
    }

    fn visit_template_literal_element_expr(
        &mut self,
        _ast: &TemplateLiteralElementExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        panic!("TemplateLiteralElementExpr is not supported in TypeTranslatorVisitor");
    }

    fn visit_instantiate_expr(
        &mut self,
        _ast: &InstantiateExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        panic!("InstantiateExpr is not supported in TypeTranslatorVisitor");
    }

    fn visit_literal_expr(
        &mut self,
        ast: &LiteralExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        match &ast.value {
            LiteralValue::Null => self
                .factory
                .new_literal_type_node(self.factory.new_keyword_expression(Kind::NullKeyword)),
            LiteralValue::Undefined => self.factory.new_keyword_type_node(Kind::UndefinedKeyword),
            LiteralValue::Bool(b) => self.factory.new_literal_type_node(
                self.factory.new_keyword_expression(if *b {
                    Kind::TrueKeyword
                } else {
                    Kind::FalseKeyword
                }),
            ),
            LiteralValue::Int(i) => self
                .factory
                .new_literal_type_node(ts_int_expression(&self.factory, *i)),
            LiteralValue::Number(n) => self
                .factory
                .new_literal_type_node(ts_numeric_expression(&self.factory, *n)),
            LiteralValue::String(s) => self.factory.new_literal_type_node(
                self.factory
                    .new_string_literal(self.factory.alloc_text(s), TokenFlags::None),
            ),
        }
    }

    fn visit_localized_string(
        &mut self,
        _ast: &LocalizedString,
        _context: &mut Self::Context,
    ) -> Self::Result {
        panic!("LocalizedString is not supported in TypeTranslatorVisitor");
    }

    fn visit_external_expr(
        &mut self,
        ast: &ExternalExpr,
        context: &mut Self::Context,
    ) -> Self::Result {
        let (Some(module_name), Some(symbol_name)) = (&ast.value.module_name, &ast.value.name)
        else {
            panic!("Import unknown module or symbol in ExternalExpr type");
        };
        let type_name = self.imports.add_import(
            ImportRequest::named(self.context_file, module_name.clone(), symbol_name.clone())
                .as_type_reference(true),
        );
        let type_arguments = ast.type_params.as_ref().and_then(|params| {
            if params.is_empty() {
                None
            } else {
                let args: Vec<P<Node>> = params
                    .iter()
                    .map(|ty| self.translate_type_inner(ty, context))
                    .collect();
                Some(self.factory.new_node_list(args))
            }
        });
        self.factory.new_type_reference_node(type_name, type_arguments)
    }

    fn visit_conditional_expr(
        &mut self,
        _ast: &ConditionalExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        panic!("ConditionalExpr is not supported in TypeTranslatorVisitor");
    }

    fn visit_dynamic_import_expr(
        &mut self,
        _ast: &DynamicImportExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        panic!("DynamicImportExpr is not supported in TypeTranslatorVisitor");
    }

    fn visit_regular_expression_literal(
        &mut self,
        _ast: &RegularExpressionLiteralExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        panic!("RegularExpressionLiteralExpr is not supported in TypeTranslatorVisitor");
    }

    fn visit_not_expr(&mut self, _ast: &NotExpr, _context: &mut Self::Context) -> Self::Result {
        panic!("NotExpr is not supported in TypeTranslatorVisitor");
    }

    fn visit_function_expr(
        &mut self,
        _ast: &FunctionExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        panic!("FunctionExpr is not supported in TypeTranslatorVisitor");
    }

    fn visit_arrow_function_expr(
        &mut self,
        _ast: &ArrowFunctionExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        panic!("ArrowFunctionExpr is not supported in TypeTranslatorVisitor");
    }

    fn visit_unary_operator_expr(
        &mut self,
        _ast: &UnaryOperatorExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        panic!("UnaryOperatorExpr is not supported in TypeTranslatorVisitor");
    }

    fn visit_binary_operator_expr(
        &mut self,
        _ast: &BinaryOperatorExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        panic!("BinaryOperatorExpr is not supported in TypeTranslatorVisitor");
    }

    fn visit_read_prop_expr(
        &mut self,
        _ast: &ReadPropExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        panic!("ReadPropExpr is not supported in TypeTranslatorVisitor");
    }

    fn visit_read_key_expr(
        &mut self,
        _ast: &ReadKeyExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        panic!("ReadKeyExpr is not supported in TypeTranslatorVisitor");
    }

    fn visit_literal_array_expr(
        &mut self,
        ast: &LiteralArrayExpr,
        context: &mut Self::Context,
    ) -> Self::Result {
        let values: Vec<P<Node>> = ast
            .entries
            .iter()
            .map(|expr| self.translate_expression_inner(expr, context))
            .collect();
        self.factory
            .new_tuple_type_node(self.factory.new_node_list(values))
    }

    fn visit_literal_map_expr(
        &mut self,
        ast: &LiteralMapExpr,
        context: &mut Self::Context,
    ) -> Self::Result {
        let mut entries = Vec::with_capacity(ast.entries.len());
        for entry in &ast.entries {
            match entry {
                LiteralMapEntry::Spread(_) => {
                    panic!("Spread is not supported in TypeTranslatorVisitor LiteralMapExpr");
                }
                LiteralMapEntry::Property(prop) => {
                    let prop_type = self.translate_expression_inner(&prop.value, context);
                    let name = if prop.quoted {
                        self.factory
                            .new_string_literal(self.factory.alloc_text(&prop.key), TokenFlags::None)
                    } else {
                        self.factory
                            .new_identifier(self.factory.alloc_text(&prop.key))
                    };
                    entries.push(self.factory.new_property_signature_declaration(
                        None,
                        name,
                        None,
                        Some(prop_type),
                        None,
                    ));
                }
            }
        }
        self.factory
            .new_type_literal_node(self.factory.new_node_list(entries))
    }

    fn visit_comma_expr(
        &mut self,
        _ast: &CommaExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        panic!("CommaExpr is not supported in TypeTranslatorVisitor");
    }

    fn visit_wrapped_node_expr(
        &mut self,
        ast: &WrappedNodeExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        let node = unwrap_node_from_wrapped(&ast.node).unwrap_or_else(|| {
            panic!(
                "Unsupported WrappedNodeExpr payload in TypeTranslatorVisitor: {:?}",
                ast.node
            )
        });

        if is_entity_name(node) {
            let routed = self.route_entity_name_through_import_manager(node);
            self.factory.new_type_reference_node(routed, None)
        } else if is_property_access_expression(node) {
            let entity_name = expression_to_entity_name(&self.factory, node).unwrap_or_else(|| {
                panic!(
                    "Unsupported PropertyAccessExpression in TypeTranslatorVisitor: {:?}",
                    node.kind()
                )
            });
            let routed = self.route_entity_name_through_import_manager(entity_name);
            self.factory.new_type_reference_node(routed, None)
        } else if is_type_node(node) {
            self.route_entity_names_in_type_node_through_import_manager(node)
        } else if is_literal_expression(node) {
            self.factory
                .new_literal_type_node(clone_synthesized_literal(&self.factory, node))
        } else if is_type_parameter_declaration(node) {
            let ident = node.name().expect("TypeParameter must have a name");
            let synth = self
                .factory
                .new_identifier(self.factory.alloc_text(ident.text()));
            self.factory.new_type_reference_node(synth, None)
        } else {
            panic!(
                "Unsupported WrappedNodeExpr in TypeTranslatorVisitor: {:?}",
                node.kind()
            );
        }
    }

    fn visit_typeof_expr(
        &mut self,
        ast: &TypeofExpr,
        context: &mut Self::Context,
    ) -> Self::Result {
        let type_node = self.translate_expression_inner(&ast.expr, context);
        assert!(
            is_type_reference_node(type_node),
            "The target of a typeof expression must be a type reference, but it was {:?}",
            type_node.kind()
        );
        self.factory
            .new_type_query_node(type_node.as_type_reference_node().type_name(), None)
    }

    fn visit_void_expr(&mut self, _ast: &VoidExpr, _context: &mut Self::Context) -> Self::Result {
        panic!("VoidExpr is not supported in TypeTranslatorVisitor");
    }

    fn visit_parenthesized_expr(
        &mut self,
        _ast: &ParenthesizedExpr,
        _context: &mut Self::Context,
    ) -> Self::Result {
        panic!("ParenthesizedExpr is not supported in TypeTranslatorVisitor");
    }

    fn visit_spread_element_expr(
        &mut self,
        ast: &SpreadElementExpr,
        context: &mut Self::Context,
    ) -> Self::Result {
        let type_node = self.translate_expression_inner(&ast.expression, context);
        self.factory.new_rest_type_node(type_node)
    }
}

fn replace_leftmost_entity_name(
    factory: &NodeFactory,
    name: P<Node>,
    new_leftmost: P<Node>,
) -> P<Node> {
    if is_identifier(name) {
        return detach_entity_name(factory, new_leftmost);
    }
    let qn = name.as_qualified_name();
    let right = detach_entity_name(factory, qn.right());
    factory.new_qualified_name(
        replace_leftmost_entity_name(factory, qn.left(), new_leftmost),
        right,
    )
}

fn expression_to_entity_name(factory: &NodeFactory, expr: P<Node>) -> Option<P<Node>> {
    if is_identifier(expr) {
        return Some(expr);
    }
    if is_property_access_expression(expr) {
        let pa = expr.as_property_access_expression();
        if is_identifier(pa.name()) {
            let left = expression_to_entity_name(factory, pa.expression())?;
            let right = detach_entity_name(factory, pa.name());
            return Some(factory.new_qualified_name(left, right));
        }
    }
    None
}

fn can_translate_wrapped_type_node_parallel(node: P<Node>) -> bool {
    if is_type_reference_node(node) {
        let tr = node.as_type_reference_node();
        let name = tr.type_name();
        if !is_identifier(name)
            || !crate::reflection::typescript::can_resolve_bound_identifier_parallel(name)
        {
            return false;
        }
        return tr.type_arguments().is_none_or(|args| {
            args.nodes()
                .iter()
                .all(|&arg| can_translate_wrapped_type_node_parallel(arg))
        });
    }
    if is_type_query_node(node) {
        let tq = node.as_type_query_node();
        let expr_name = tq.expr_name();
        if !is_identifier(expr_name)
            || !crate::reflection::typescript::can_resolve_bound_identifier_parallel(expr_name)
        {
            return false;
        }
        return tq.type_arguments().is_none_or(|args| {
            args.nodes()
                .iter()
                .all(|&arg| can_translate_wrapped_type_node_parallel(arg))
        });
    }
    if tsrs_ast::is_literal_type_node(node) {
        let lit = node.as_literal_type_node().literal();
        return is_literal_expression(lit) || matches!(lit.kind(), Kind::NullKeyword | Kind::TrueKeyword | Kind::FalseKeyword);
    }
    matches!(
        node.kind(),
        Kind::AnyKeyword
            | Kind::UnknownKeyword
            | Kind::StringKeyword
            | Kind::NumberKeyword
            | Kind::BooleanKeyword
            | Kind::NeverKeyword
            | Kind::VoidKeyword
            | Kind::UndefinedKeyword
            | Kind::NullKeyword
            | Kind::ObjectKeyword
    )
}

fn can_translate_type_expr_parallel(expr: &Expression) -> bool {
    match expr {
        Expression::ReadVar(_) | Expression::Literal(_) => true,
        Expression::External(ext) => ext
            .type_params
            .as_deref()
            .is_none_or(|ps| ps.iter().all(can_translate_output_type_parallel)),
        Expression::LiteralArray(arr) => arr.entries.iter().all(can_translate_type_expr_parallel),
        Expression::LiteralMap(map) => map.entries.iter().all(|entry| match entry {
            LiteralMapEntry::Property(prop) => can_translate_type_expr_parallel(&prop.value),
            LiteralMapEntry::Spread(_) => false,
        }),
        Expression::Typeof(t) => can_translate_type_expr_parallel(&t.expr),
        Expression::SpreadElement(s) => can_translate_type_expr_parallel(&s.expression),
        Expression::WrappedNode(w) => {
            let Some(node) = unwrap_node_from_wrapped(&w.node) else {
                return false;
            };
            if is_identifier(node) {
                crate::reflection::typescript::can_resolve_bound_identifier_parallel(node)
            } else if is_type_node(node) {
                can_translate_wrapped_type_node_parallel(node)
            } else {
                is_literal_expression(node) || is_type_parameter_declaration(node)
            }
        }
        _ => false,
    }
}

/// Returns `true` if `r#type` can be translated to a `.d.ts` `TypeNode` on any Rayon worker thread
/// via [`translate_type_parallel`] without touching `ReflectionHost` or `ReferenceEmitter`.
pub fn can_translate_output_type_parallel(r#type: &Type) -> bool {
    match r#type {
        Type::Builtin(b) => b.name != BuiltinTypeName::Inferred,
        Type::Array(a) => can_translate_output_type_parallel(&a.of),
        Type::Map(m) => m
            .value_type
            .as_deref()
            .is_none_or(can_translate_output_type_parallel),
        Type::Expression(e) => {
            can_translate_type_expr_parallel(&e.value)
                && e.type_params
                    .as_deref()
                    .is_none_or(|ps| ps.iter().all(can_translate_output_type_parallel))
        }
        Type::Transplanted(_) => false,
    }
}

struct ParallelBoundReflectionHost;

impl ReflectionHost for ParallelBoundReflectionHost {
    fn get_decorators_of_declaration(&self, _decl: P<Node>) -> Option<Vec<crate::reflection::Decorator>> {
        None
    }
    fn get_members_of_class(
        &self,
        _clazz: &crate::reflection::ClassDeclaration,
    ) -> Vec<crate::reflection::ClassMember> {
        Vec::new()
    }
    fn get_constructor_parameters(
        &self,
        _clazz: &crate::reflection::ClassDeclaration,
    ) -> Option<Vec<crate::reflection::CtorParameter>> {
        None
    }
    fn get_definition_of_function(&self, _fn_node: P<Node>) -> Option<crate::reflection::FunctionDefinition> {
        None
    }
    fn get_import_of_identifier(&self, id: P<Node>) -> Option<crate::reflection::Import> {
        crate::reflection::typescript::try_bound_direct_import_lookup(id, false).flatten()
    }
    fn get_declaration_of_identifier(&self, _id: P<Node>) -> Option<crate::reflection::Declaration> {
        unreachable!("TransplantedType excluded by can_translate_output_type_parallel")
    }
    fn get_exports_of_module(
        &self,
        _module: P<Node>,
    ) -> Option<indexmap::IndexMap<String, crate::reflection::Declaration>> {
        None
    }
    fn is_class(&self, node: P<Node>) -> bool {
        tsrs_ast::is_class_declaration(node)
    }
    fn has_base_class(&self, _clazz: &crate::reflection::ClassDeclaration) -> bool {
        false
    }
    fn get_base_class_expression(&self, _clazz: &crate::reflection::ClassDeclaration) -> Option<P<Node>> {
        None
    }
    fn get_generic_arity_of_class(&self, _clazz: &crate::reflection::ClassDeclaration) -> Option<usize> {
        None
    }
    fn get_variable_value(&self, _declaration: P<Node>) -> Option<P<Node>> {
        None
    }
    fn is_statically_exported(&self, _decl: P<Node>) -> bool {
        false
    }
    fn get_adjacent_name_of_class(&self, clazz: &crate::reflection::ClassDeclaration) -> P<Node> {
        clazz.name_node
    }
}

/// Thread-safe parallel counterpart of [`translate_type`] for Output AST [`Type`]s verified by
/// [`can_translate_output_type_parallel`].
pub fn translate_type_parallel(
    r#type: &Type,
    context_file: P<SourceFile>,
    imports: &mut ImportManager,
) -> P<Node> {
    let host = ParallelBoundReflectionHost;
    let empty_emitter = ReferenceEmitter::new(Vec::new());
    translate_type(r#type, context_file, &host, &empty_emitter, imports)
}

//! Port of `@angular/compiler/src/output/`
//!
//! Reference: `_submodules/angular/packages/compiler/src/output/`

pub mod abstract_emitter;
pub mod abstract_js_emitter;
pub mod js_emitter;
pub mod map_util;
pub mod output_ast;
pub mod output_jit;
pub mod source_map;

pub use abstract_emitter::{
    AbstractEmitter, AbstractEmitterState, AbstractEmitterVisitor, EmitterVisitorContext,
    escape_identifier, single_quote_escape,
};
pub use abstract_js_emitter::{AbstractJsEmitterVisitor, MAKE_TEMPLATE_OBJECT_POLYFILL};
pub use js_emitter::{JsEmitter, JsEmitterOptions};
pub use map_util::{MapEntry, MapLiteral, map_entry, map_literal, map_literal_from_entries};
pub use output_jit::{
    ExternalReferenceResolver, JitCompiledFunction, JitEmitterVisitor, JitEvalError, JitEvaluator,
    JitExternalValue, R3JitError, R3JitReflector, identifier_name_for_jit, is_use_strict_statement,
};
pub use output_ast::{
    ArrayType, ArrowFunctionBody, ArrowFunctionExpr, AstTransformer, BOOL_TYPE, BinaryOperator,
    BinaryOperatorExpr, BuiltinType, BuiltinTypeName, CommaExpr, ConditionalExpr, CookedRawString,
    DYNAMIC_TYPE, DeclareFunctionStmt, DeclareVarStmt, DynamicImportExpr, DynamicImportUrl,
    Equivalent, Expression, ExpressionStatement, ExpressionStmt, ExpressionType, ExpressionVisitor,
    ExternalExpr, ExternalReference, FUNCTION_TYPE, FixupExpr, FnParam, FunctionExpr,
    I18nMetaBlock, INFERRED_TYPE, INT_TYPE, IfStmt, InstantiateExpr, InvokeFunctionExpr,
    JSDocComment, JSDocTag, JSDocTagName, LeadingComment, LiteralArrayExpr, LiteralExpr,
    LiteralMapEntry, LiteralMapExpr, LiteralMapPropertyAssignment, LiteralMapSpreadAssignment,
    LiteralPiece, LiteralValue, LocalizedString, MapType, MessagePiece, NONE_TYPE, NULL_EXPR,
    NUMBER_TYPE, NotExpr, ParenthesizedExpr, PlaceholderPiece, ReadKeyExpr, ReadPropExpr,
    ReadVarExpr, RecursiveAstVisitor, RegularExpressionLiteralExpr, ReturnStatement, ReturnStmt,
    STRING_TYPE, SpreadElementExpr, Statement, StatementVisitor, StmtModifier, TYPED_NULL_EXPR,
    TaggedTemplateLiteralExpr, TemplateLiteralElementExpr, TemplateLiteralExpr, TransplantedType,
    Type, TypeModifier, TypeVisitor, TypeofExpr, UnaryOperator, UnaryOperatorExpr, VoidExpr,
    WrappedNode, WrappedNodeExpr, WriteKeyExpr, WritePropExpr, WriteVarExpr, are_all_equivalent,
    are_all_equivalent_predicate, arrow_fn, expression_type, fn_expr, fn_expr_full, if_stmt,
    import_expr, import_expr_with_params, import_type, is_null, js_doc_comment, leading_comment,
    literal, literal_arr, literal_arr_with_type, literal_map, literal_map_with_type,
    literal_with_type, localized_string, not, null_safe_is_equivalent, tagged_template,
    transplanted_type, typeof_expr, unary, variable, variable_with_type, void_expr,
};
pub use source_map::{
    SourceMap, SourceMapError, SourceMapGenerator, to_base64_string, to_base64_vlq,
};

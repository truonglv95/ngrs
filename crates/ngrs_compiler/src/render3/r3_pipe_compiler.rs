//! Port of `@angular/compiler/src/render3/r3_pipe_compiler.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/r3_pipe_compiler.ts`

use crate::output::output_ast::{
    Expression, NULL_EXPR, Type, TypeModifier, expression_type, import_expr,
    import_expr_with_params, literal, literal_map,
};
use crate::render3::r3_factory::R3DependencyMetadata;
use crate::render3::r3_identifiers::Identifiers;
use crate::render3::util::{R3CompiledExpression, R3Reference, type_with_parameters};

/// Metadata required to compile an Angular `@Pipe` definition (`ɵpipe`).
#[derive(Debug, Clone, PartialEq)]
pub struct R3PipeMetadata {
    /// Name of the pipe class type.
    pub name: String,

    /// An expression representing a reference to the pipe itself.
    pub r#type: R3Reference,

    /// Number of generic type parameters of the pipe type itself.
    pub type_argument_count: usize,

    /// Name of the pipe as used in templates, or `None` to fall back to `name`.
    pub pipe_name: Option<String>,

    /// Dependencies of the pipe's constructor.
    pub deps: Option<Vec<R3DependencyMetadata>>,

    /// Whether the pipe is marked as pure.
    pub pure: bool,

    /// Whether the pipe is standalone.
    pub is_standalone: bool,
}

/// Compiles a `ɵɵdefinePipe({...})` expression from [`R3PipeMetadata`].
pub fn compile_pipe_from_metadata(metadata: &R3PipeMetadata) -> R3CompiledExpression {
    let mut definition_map_values: Vec<(String, Expression, bool)> = vec![
        (
            "name".to_string(),
            literal(metadata.pipe_name.as_deref().unwrap_or(&metadata.name)),
            false,
        ),
        ("type".to_string(), metadata.r#type.value.clone(), false),
        ("pure".to_string(), literal(metadata.pure), false),
    ];

    if !metadata.is_standalone {
        definition_map_values.push(("standalone".to_string(), literal(false), false));
    }

    let expression = import_expr(Identifiers::define_pipe()).call_fn_with_options(
        vec![literal_map(definition_map_values)],
        None,
        true,
        Vec::new(),
    );
    let r#type = create_pipe_type(metadata);

    R3CompiledExpression {
        expression,
        r#type,
        statements: Vec::new(),
    }
}

/// Creates the `ɵɵPipeDeclaration<...>` output [`Type`] for [`R3PipeMetadata`].
pub fn create_pipe_type(metadata: &R3PipeMetadata) -> Type {
    let pipe_name_expr = metadata
        .pipe_name
        .as_deref()
        .map_or(NULL_EXPR, literal);
    expression_type(
        import_expr_with_params(
            Identifiers::pipe_declaration(),
            Some(vec![
                type_with_parameters(metadata.r#type.r#type.clone(), metadata.type_argument_count),
                expression_type(pipe_name_expr, TypeModifier::None, None),
                expression_type(literal(metadata.is_standalone), TypeModifier::None, None),
            ]),
            None,
        ),
        TypeModifier::None,
        None,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::JsEmitter;
    use crate::output::output_ast::variable;

    fn make_ref(name: &str) -> R3Reference {
        R3Reference {
            value: variable(name),
            r#type: variable(name),
        }
    }

    #[test]
    fn compiles_standalone_pure_pipe() {
        let meta = R3PipeMetadata {
            name: "CurrencyPipe".to_string(),
            r#type: make_ref("CurrencyPipe"),
            type_argument_count: 0,
            pipe_name: Some("currency".to_string()),
            deps: None,
            pure: true,
            is_standalone: true,
        };
        let compiled = compile_pipe_from_metadata(&meta);
        assert!(compiled.statements.is_empty());
        assert_eq!(
            JsEmitter::new().emit_expression(&compiled.expression),
            "i0.ɵɵdefinePipe({name: 'currency', type: CurrencyPipe, pure: true})"
        );
    }

    #[test]
    fn compiles_non_standalone_impure_pipe_with_fallback_name() {
        let meta = R3PipeMetadata {
            name: "AsyncPipe".to_string(),
            r#type: make_ref("AsyncPipe"),
            type_argument_count: 1,
            pipe_name: None,
            deps: Some(Vec::new()),
            pure: false,
            is_standalone: false,
        };
        let compiled = compile_pipe_from_metadata(&meta);
        assert_eq!(
            JsEmitter::new().emit_expression(&compiled.expression),
            "i0.ɵɵdefinePipe({name: 'AsyncPipe', type: AsyncPipe, pure: false, standalone: false})"
        );
    }
}

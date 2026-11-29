//! Port of `@angular/compiler/src/render3/r3_jit.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/r3_jit.ts`

use indexmap::IndexMap;

use crate::output::output_ast::{ExternalReference, WrappedNode};

/// Error returned when [`R3JitReflector`] fails to resolve an [`ExternalReference`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum R3JitError {
    #[error(
        "Cannot resolve external reference to {module_name}, only references to @angular/core are supported."
    )]
    UnsupportedModule { module_name: String },

    #[error("No value provided for @angular/core symbol '{name}'.")]
    MissingSymbol { name: String },
}

/// Resolves [`ExternalReference`] symbols at JIT evaluation time (`output_jit.ts`).
pub trait ExternalReferenceResolver<T = WrappedNode> {
    fn resolve_external_reference(&self, reference: &ExternalReference) -> Result<T, R3JitError>;
}

/// Implementation of [`ExternalReferenceResolver`] that resolves references to `@angular/core`
/// symbols at runtime according to a consumer-provided mapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct R3JitReflector<T = WrappedNode> {
    context: IndexMap<String, T>,
}

impl<T> Default for R3JitReflector<T> {
    fn default() -> Self {
        Self {
            context: IndexMap::new(),
        }
    }
}

impl<T> R3JitReflector<T> {
    /// Creates a new [`R3JitReflector`] from a symbol map.
    pub fn new(context: IndexMap<String, T>) -> Self {
        Self { context }
    }

    /// Resolves `reference` to a borrowed value in `self.context`.
    pub fn resolve_external_reference_ref(
        &self,
        reference: &ExternalReference,
    ) -> Result<&T, R3JitError> {
        if reference.module_name.as_deref() != Some("@angular/core") {
            return Err(R3JitError::UnsupportedModule {
                module_name: reference
                    .module_name
                    .as_deref()
                    .unwrap_or("null")
                    .to_string(),
            });
        }
        let symbol_name = reference.name.as_deref().unwrap_or("");
        self.context
            .get(symbol_name)
            .ok_or_else(|| R3JitError::MissingSymbol {
                name: symbol_name.to_string(),
            })
    }
}

impl<T> FromIterator<(String, T)> for R3JitReflector<T> {
    fn from_iter<I: IntoIterator<Item = (String, T)>>(iter: I) -> Self {
        Self {
            context: iter.into_iter().collect(),
        }
    }
}

impl<T: Clone> ExternalReferenceResolver<T> for R3JitReflector<T> {
    fn resolve_external_reference(&self, reference: &ExternalReference) -> Result<T, R3JitError> {
        self.resolve_external_reference_ref(reference).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::JsEmitter;
    use crate::output::output_ast::import_expr;

    #[test]
    fn resolves_angular_core_symbols_and_errors_on_unknown_module_or_symbol() {
        let mut ctx = IndexMap::new();
        ctx.insert("ɵɵdefinePipe".to_string(), "fn_definePipe".to_string());
        let reflector = R3JitReflector::new(ctx);

        let core_ref = ExternalReference::new(Some("@angular/core"), Some("ɵɵdefinePipe"));
        assert_eq!(
            JsEmitter::new().emit_expression(&import_expr(core_ref.clone())),
            "i0.ɵɵdefinePipe"
        );
        assert_eq!(
            reflector.resolve_external_reference(&core_ref).unwrap(),
            "fn_definePipe"
        );

        let missing_ref = ExternalReference::new(Some("@angular/core"), Some("ɵɵunknown"));
        assert_eq!(
            reflector
                .resolve_external_reference(&missing_ref)
                .unwrap_err()
                .to_string(),
            "No value provided for @angular/core symbol 'ɵɵunknown'."
        );

        let other_mod_ref = ExternalReference::new(Some("@angular/common"), Some("NgIf"));
        assert_eq!(
            reflector
                .resolve_external_reference(&other_mod_ref)
                .unwrap_err()
                .to_string(),
            "Cannot resolve external reference to @angular/common, only references to @angular/core are supported."
        );
    }
}

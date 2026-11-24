//! Synthetic values produced by foreign function resolvers.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/partial_evaluator/src/synthetic.ts`.

use std::any::{Any, type_name};
use std::fmt;
use std::sync::Arc;

/// A value produced by a [`super::ForeignFunctionResolver`] that does not originate directly from
/// a template or static TypeScript value expression.
///
/// Synthetic values cannot be evaluated further by [`super::StaticInterpreter`]; attempts to
/// access properties or call methods on them yield a [`super::DynamicValue`] with reason
/// [`super::DynamicValueReason::SyntheticInput`].
///
/// Mirrors `SyntheticValue<T>` in `@angular/compiler-cli/src/ngtsc/partial_evaluator/src/synthetic.ts`.
#[derive(Clone)]
pub struct SyntheticValue {
    value: Arc<dyn Any + Send + Sync>,
    type_name: &'static str,
}

impl SyntheticValue {
    /// Wraps `value` in a type-erased [`SyntheticValue`].
    pub fn new<T: Any + Send + Sync>(value: T) -> Self {
        Self {
            value: Arc::new(value),
            type_name: type_name::<T>(),
        }
    }

    /// Attempts to downcast the inner synthetic payload to `T`.
    #[inline]
    pub fn downcast_ref<T: Any>(&self) -> Option<&T> {
        self.value.downcast_ref::<T>()
    }

    /// Returns `true` if the inner synthetic payload is of type `T`.
    #[inline]
    pub fn is<T: Any>(&self) -> bool {
        self.value.is::<T>()
    }

    /// Returns a reference to the raw [`Any`] payload.
    #[inline]
    pub fn as_any(&self) -> &(dyn Any + Send + Sync) {
        &*self.value
    }

    /// Returns the Rust type name of the wrapped payload for debugging.
    #[inline]
    pub fn type_name(&self) -> &'static str {
        self.type_name
    }
}

impl fmt::Debug for SyntheticValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("SyntheticValue")
            .field(&self.type_name)
            .finish()
    }
}

impl PartialEq for SyntheticValue {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.value, &other.value)
    }
}

impl Eq for SyntheticValue {}

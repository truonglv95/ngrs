//! Port of `@angular/compiler/src/template/pipeline/ir/src/variable.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/ir/src/variable.ts`

use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

use crate::output::output_ast as o;

use super::enums::SemanticVariableKind;
use super::handle::XrefId;

/// Marker indicating a reference to the entire context object rather than a specific property.
pub const CTX_REF: &str = "CTX_REF_MARKER";

/// Shared mutable variable name cell matching JavaScript object reference semantics across
/// `VariableOp`s created from the same lexical `Scope` entry in `generate_variables` / `naming`.
#[derive(Clone, Default)]
pub struct SharedVarName(Arc<Mutex<Option<String>>>);

impl SharedVarName {
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(None)))
    }

    pub fn get(&self) -> Option<String> {
        self.0.lock().unwrap().clone()
    }

    pub fn set(&self, name: Option<String>) {
        *self.0.lock().unwrap() = name;
    }
}

impl std::fmt::Debug for SharedVarName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(&*self.0.lock().unwrap(), f)
    }
}

impl PartialEq for SharedVarName {
    fn eq(&self, other: &Self) -> bool {
        *self.0.lock().unwrap() == *other.0.lock().unwrap()
    }
}

impl Eq for SharedVarName {}

impl Hash for SharedVarName {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.lock().unwrap().hash(state);
    }
}

/// A variable representing the context of a particular view.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ContextVariable {
    pub name: SharedVarName,
    pub view: XrefId,
}

impl ContextVariable {
    pub fn new(view: XrefId) -> Self {
        Self {
            name: SharedVarName::new(),
            view,
        }
    }
}

/// A variable representing a specific identifier within a template's lexical scope.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IdentifierVariable {
    pub name: SharedVarName,
    pub identifier: String,
    pub local: bool,
}

impl IdentifierVariable {
    pub fn new(identifier: impl Into<String>, local: bool) -> Self {
        Self {
            name: SharedVarName::new(),
            identifier: identifier.into(),
            local,
        }
    }
}

/// A variable representing a saved view context for restoration inside listener handlers.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SavedViewVariable {
    pub name: SharedVarName,
    pub view: XrefId,
}

impl SavedViewVariable {
    pub fn new(view: XrefId) -> Self {
        Self {
            name: SharedVarName::new(),
            view,
        }
    }
}

/// A variable whose expression is inlined at every usage site (e.g. computed `@for` variables).
#[derive(Debug, Clone, PartialEq)]
pub struct AliasVariable {
    pub name: SharedVarName,
    pub identifier: String,
    pub expression: o::Expression,
}

impl AliasVariable {
    pub fn new(identifier: impl Into<String>, expression: o::Expression) -> Self {
        Self {
            name: SharedVarName::new(),
            identifier: identifier.into(),
            expression,
        }
    }
}

/// A variable holding the runtime state (`LBoundary`) of an error boundary.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BoundaryStateVariable {
    pub name: SharedVarName,
    pub boundary_xref: XrefId,
}

impl BoundaryStateVariable {
    pub fn new(boundary_xref: XrefId) -> Self {
        Self {
            name: SharedVarName::new(),
            boundary_xref,
        }
    }
}

/// Union type for all semantic variable kinds in the template IR.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum SemanticVariable {
    Context(ContextVariable),
    Identifier(IdentifierVariable),
    SavedView(SavedViewVariable),
    Alias(AliasVariable),
    BoundaryState(BoundaryStateVariable),
}

impl SemanticVariable {
    pub const fn kind(&self) -> SemanticVariableKind {
        match self {
            Self::Context(_) => SemanticVariableKind::Context,
            Self::Identifier(_) => SemanticVariableKind::Identifier,
            Self::SavedView(_) => SemanticVariableKind::SavedView,
            Self::Alias(_) => SemanticVariableKind::Alias,
            Self::BoundaryState(_) => SemanticVariableKind::BoundaryState,
        }
    }

    pub fn name(&self) -> Option<String> {
        match self {
            Self::Context(v) => v.name.get(),
            Self::Identifier(v) => v.name.get(),
            Self::SavedView(v) => v.name.get(),
            Self::Alias(v) => v.name.get(),
            Self::BoundaryState(v) => v.name.get(),
        }
    }

    pub fn set_name(&mut self, name: Option<String>) {
        match self {
            Self::Context(v) => v.name.set(name),
            Self::Identifier(v) => v.name.set(name),
            Self::SavedView(v) => v.name.set(name),
            Self::Alias(v) => v.name.set(name),
            Self::BoundaryState(v) => v.name.set(name),
        }
    }
}

impl From<ContextVariable> for SemanticVariable {
    fn from(v: ContextVariable) -> Self {
        Self::Context(v)
    }
}

impl From<IdentifierVariable> for SemanticVariable {
    fn from(v: IdentifierVariable) -> Self {
        Self::Identifier(v)
    }
}

impl From<SavedViewVariable> for SemanticVariable {
    fn from(v: SavedViewVariable) -> Self {
        Self::SavedView(v)
    }
}

impl From<AliasVariable> for SemanticVariable {
    fn from(v: AliasVariable) -> Self {
        Self::Alias(v)
    }
}

impl From<BoundaryStateVariable> for SemanticVariable {
    fn from(v: BoundaryStateVariable) -> Self {
        Self::BoundaryState(v)
    }
}

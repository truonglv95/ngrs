//! Port of `@angular/compiler/src/template/pipeline/ir/src/variable.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/ir/src/variable.ts`

use crate::output::output_ast as o;

use super::enums::SemanticVariableKind;
use super::handle::XrefId;

/// Marker indicating a reference to the entire context object rather than a specific property.
pub const CTX_REF: &str = "CTX_REF_MARKER";

/// A variable representing the context of a particular view.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ContextVariable {
    pub name: Option<String>,
    pub view: XrefId,
}

impl ContextVariable {
    pub fn new(view: XrefId) -> Self {
        Self { name: None, view }
    }
}

/// A variable representing a specific identifier within a template's lexical scope.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IdentifierVariable {
    pub name: Option<String>,
    pub identifier: String,
    pub local: bool,
}

impl IdentifierVariable {
    pub fn new(identifier: impl Into<String>, local: bool) -> Self {
        Self {
            name: None,
            identifier: identifier.into(),
            local,
        }
    }
}

/// A variable representing a saved view context for restoration inside listener handlers.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SavedViewVariable {
    pub name: Option<String>,
    pub view: XrefId,
}

impl SavedViewVariable {
    pub fn new(view: XrefId) -> Self {
        Self { name: None, view }
    }
}

/// A variable whose expression is inlined at every usage site (e.g. computed `@for` variables).
#[derive(Debug, Clone, PartialEq)]
pub struct AliasVariable {
    pub name: Option<String>,
    pub identifier: String,
    pub expression: o::Expression,
}

impl AliasVariable {
    pub fn new(identifier: impl Into<String>, expression: o::Expression) -> Self {
        Self {
            name: None,
            identifier: identifier.into(),
            expression,
        }
    }
}

/// A variable holding the runtime state (`LBoundary`) of an error boundary.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct BoundaryStateVariable {
    pub name: Option<String>,
    pub boundary_xref: XrefId,
}

impl BoundaryStateVariable {
    pub fn new(boundary_xref: XrefId) -> Self {
        Self {
            name: None,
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

    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Context(v) => v.name.as_deref(),
            Self::Identifier(v) => v.name.as_deref(),
            Self::SavedView(v) => v.name.as_deref(),
            Self::Alias(v) => v.name.as_deref(),
            Self::BoundaryState(v) => v.name.as_deref(),
        }
    }

    pub fn set_name(&mut self, name: Option<String>) {
        match self {
            Self::Context(v) => v.name = name,
            Self::Identifier(v) => v.name = name,
            Self::SavedView(v) => v.name = name,
            Self::Alias(v) => v.name = name,
            Self::BoundaryState(v) => v.name = name,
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

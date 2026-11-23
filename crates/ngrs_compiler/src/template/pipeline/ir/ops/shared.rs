//! Port of `@angular/compiler/src/template/pipeline/ir/src/ops/shared.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/ir/src/ops/shared.ts`

use crate::output::output_ast as o;

use super::super::enums::VariableFlags;
use super::super::handle::XrefId;
use super::super::variable::SemanticVariable;

/// Special `Op` used internally in [`OpList`](super::super::OpList) to represent head/tail sentinels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ListEndOp;

/// An `Op` that directly wraps an Output AST [`o::Statement`].
#[derive(Debug, Clone, PartialEq)]
pub struct StatementOp {
    pub statement: o::Statement,
}

impl StatementOp {
    pub fn new(statement: o::Statement) -> Self {
        Self { statement }
    }
}

/// Creates a [`StatementOp`].
pub fn create_statement_op(statement: o::Statement) -> StatementOp {
    StatementOp::new(statement)
}

/// Operation which declares and initializes a [`SemanticVariable`], valid in either create or update IR.
#[derive(Debug, Clone, PartialEq)]
pub struct VariableOp {
    pub xref: XrefId,
    pub variable: SemanticVariable,
    pub initializer: o::Expression,
    pub flags: VariableFlags,
}

impl VariableOp {
    pub fn new(
        xref: XrefId,
        variable: SemanticVariable,
        initializer: o::Expression,
        flags: VariableFlags,
    ) -> Self {
        Self {
            xref,
            variable,
            initializer,
            flags,
        }
    }
}

/// Creates a [`VariableOp`].
pub fn create_variable_op(
    xref: XrefId,
    variable: SemanticVariable,
    initializer: o::Expression,
    flags: VariableFlags,
) -> VariableOp {
    VariableOp::new(xref, variable, initializer, flags)
}

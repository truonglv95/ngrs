//! Port of `@angular/compiler/src/template/pipeline/ir/src/ops/host.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/ir/src/ops/host.ts`

use crate::output::output_ast as o;
use crate::util::ParseSourceSpan;

use super::super::enums::BindingKind;
use super::super::handle::XrefId;
use super::super::traits::ConsumesVarsTrait;
use super::create::SecurityContextValue;
use super::update::BindingExpression;

/// Logical operation representing a binding to a native DOM property (used in host bindings and
/// DOM-only mode).
#[derive(Debug, Clone, PartialEq)]
pub struct DomPropertyOp {
    pub name: String,
    pub expression: BindingExpression,
    pub binding_kind: BindingKind,
    pub i18n_context: Option<XrefId>,
    pub security_context: SecurityContextValue,
    pub sanitizer: Option<o::Expression>,
    pub source_span: ParseSourceSpan,
}

impl ConsumesVarsTrait for DomPropertyOp {}

/// Creates a [`DomPropertyOp`].
pub fn create_dom_property_op(
    name: impl Into<String>,
    expression: impl Into<BindingExpression>,
    binding_kind: BindingKind,
    i18n_context: Option<XrefId>,
    security_context: impl Into<SecurityContextValue>,
    source_span: ParseSourceSpan,
) -> DomPropertyOp {
    DomPropertyOp {
        name: name.into(),
        expression: expression.into(),
        binding_kind,
        i18n_context,
        security_context: security_context.into(),
        sanitizer: None,
        source_span,
    }
}

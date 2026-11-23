//! Port of `@angular/compiler/src/typecheck/ops/references.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/references.ts`

use crate::render3::r3_ast::{
    Element, HostElement, LetDeclaration, Reference, Template, Variable,
};
use crate::render3::view::t2_api::{DirectiveOwner, TemplateEntity};

use crate::typecheck::api::TcbDirectiveMetadata;
use crate::typecheck::oob::ElementOrTemplate;

use super::base::TcbOp;
use super::codegen::TcbExpr;
use super::context::Context;
use super::scope::Scope;

/// Types that can be referenced locally in a template [`Scope`].
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum LocalSymbol {
    Element(Element),
    Template(Template),
    Variable(Variable),
    LetDeclaration(LetDeclaration),
    Reference(Reference),
    HostElement(HostElement),
}

impl From<Element> for LocalSymbol {
    fn from(v: Element) -> Self {
        Self::Element(v)
    }
}

impl From<Template> for LocalSymbol {
    fn from(v: Template) -> Self {
        Self::Template(v)
    }
}

impl From<Variable> for LocalSymbol {
    fn from(v: Variable) -> Self {
        Self::Variable(v)
    }
}

impl From<LetDeclaration> for LocalSymbol {
    fn from(v: LetDeclaration) -> Self {
        Self::LetDeclaration(v)
    }
}

impl From<Reference> for LocalSymbol {
    fn from(v: Reference) -> Self {
        Self::Reference(v)
    }
}

impl From<HostElement> for LocalSymbol {
    fn from(v: HostElement) -> Self {
        Self::HostElement(v)
    }
}

impl From<&TemplateEntity> for LocalSymbol {
    fn from(entity: &TemplateEntity) -> Self {
        match entity {
            TemplateEntity::Reference(r) => Self::Reference(r.clone()),
            TemplateEntity::Variable(v) => Self::Variable(v.clone()),
            TemplateEntity::LetDeclaration(l) => Self::LetDeclaration(l.clone()),
        }
    }
}

impl From<&ElementOrTemplate> for LocalSymbol {
    fn from(node: &ElementOrTemplate) -> Self {
        match node {
            ElementOrTemplate::Element(e) => Self::Element(e.clone()),
            ElementOrTemplate::Template(t) => Self::Template(t.clone()),
        }
    }
}

/// Target node or directive for a [`TcbReferenceOp`].
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum TcbReferenceTarget {
    Directive(TcbDirectiveMetadata),
    Template(Template),
    Element(Element),
}

/// A [`TcbOp`] which creates a variable for a local `#ref` in a template.
pub struct TcbReferenceOp {
    scope: Scope,
    node: Reference,
    host: ElementOrTemplate,
    target: TcbReferenceTarget,
}

impl TcbReferenceOp {
    pub fn new(
        scope: Scope,
        node: Reference,
        host: ElementOrTemplate,
        target: TcbReferenceTarget,
    ) -> Self {
        Self {
            scope,
            node,
            host,
            target,
        }
    }
}

impl TcbOp for TcbReferenceOp {
    fn optional(&self) -> bool {
        true
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let mut id = TcbExpr::new(tcb.allocate_id());
        let mut initializer = match &self.target {
            TcbReferenceTarget::Template(tpl) => {
                self.scope.resolve(tcb, &LocalSymbol::Template(tpl.clone()))
            }
            TcbReferenceTarget::Element(el) => {
                self.scope.resolve(tcb, &LocalSymbol::Element(el.clone()))
            }
            TcbReferenceTarget::Directive(dir) => {
                let owner = match &self.host {
                    ElementOrTemplate::Element(el) => DirectiveOwner::Element(el.clone()),
                    ElementOrTemplate::Template(tpl) => DirectiveOwner::Template(tpl.clone()),
                };
                self.scope.resolve_directive(tcb, &owner, dir)
            }
        };

        let is_element = matches!(self.target, TcbReferenceTarget::Element(_));
        if (is_element && !tcb.env.config().check_type_of_dom_references)
            || (!is_element && !tcb.env.config().check_type_of_non_dom_references)
        {
            initializer = TcbExpr::new(format!("{} as any", initializer.print()));
        } else if matches!(self.target, TcbReferenceTarget::Template(_)) {
            let template_ref = tcb
                .env
                .reference_external_symbol("@angular/core", "TemplateRef");
            initializer = TcbExpr::new(format!(
                "({} as any as {}<any>)",
                initializer.print(),
                template_ref.print()
            ));
        }

        initializer.add_parse_span_info(&self.node.source_span);
        id.add_parse_span_info(&self.node.key_span);

        self.scope.add_statement(
            tcb,
            TcbExpr::new(format!("var {} = {}", id.print(), initializer.print())),
        );
        Some(id)
    }
}

/// A [`TcbOp`] used when the target of a `#ref="missing"` reference is missing.
pub struct TcbInvalidReferenceOp {
    scope: Scope,
}

impl TcbInvalidReferenceOp {
    pub fn new(scope: Scope) -> Self {
        Self { scope }
    }
}

impl TcbOp for TcbInvalidReferenceOp {
    fn optional(&self) -> bool {
        true
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let id = TcbExpr::new(tcb.allocate_id());
        self.scope
            .add_statement(tcb, TcbExpr::new(format!("var {} = null! as any", id.print())));
        Some(id)
    }
}

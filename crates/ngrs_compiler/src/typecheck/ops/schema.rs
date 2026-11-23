//! Port of `@angular/compiler/src/typecheck/ops/schema.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/typecheck/ops/schema.ts`

use indexmap::IndexSet;

use crate::expression_parser::ast::BindingType;
use crate::ml_parser::tags::split_ns_name;
use crate::render3::view::t2_api::DirectiveOwner;
use crate::schema::{DomElementSchemaRegistry, ElementSchemaRegistry};

use super::base::TcbOp;
use super::codegen::TcbExpr;
use super::context::Context;

/// A [`TcbOp`] which feeds elements and unclaimed property bindings to the [`DomSchemaChecker`](crate::typecheck::schema::DomSchemaChecker).
pub struct TcbDomSchemaCheckerOp {
    element: DirectiveOwner,
    check_element: bool,
    claimed_inputs: Option<IndexSet<String>>,
}

impl TcbDomSchemaCheckerOp {
    pub fn new(
        element: DirectiveOwner,
        check_element: bool,
        claimed_inputs: Option<IndexSet<String>>,
    ) -> Self {
        Self {
            element,
            check_element,
            claimed_inputs,
        }
    }
}

impl TcbOp for TcbDomSchemaCheckerOp {
    fn optional(&self) -> bool {
        false
    }

    fn execute(&mut self, tcb: &mut Context<'_>) -> Option<TcbExpr> {
        let registry = DomElementSchemaRegistry;

        match &self.element {
            DirectiveOwner::Element(el) => {
                if self.check_element {
                    tcb.dom_schema_checker.check_element(
                        &tcb.id,
                        &el.name,
                        &el.start_source_span,
                        tcb.schemas,
                        tcb.host_is_standalone,
                    );
                }
                for binding in &el.inputs {
                    let is_prop = binding.r#type == BindingType::Property
                        || binding.r#type == BindingType::TwoWay;
                    if is_prop
                        && self
                            .claimed_inputs
                            .as_ref()
                            .is_some_and(|c| c.contains(&binding.name))
                    {
                        continue;
                    }
                    if is_prop && binding.name != "style" && binding.name != "class" {
                        let property_name = registry.get_mapped_prop_name(&binding.name);
                        tcb.dom_schema_checker.check_template_element_property(
                            &tcb.id,
                            &el.name,
                            property_name,
                            &binding.source_span,
                            tcb.schemas,
                            tcb.host_is_standalone,
                        );
                    }
                }
            }
            DirectiveOwner::Template(tpl) => {
                let tag_name = tpl
                    .tag_name
                    .as_deref()
                    .map_or("ng-template", |t| split_ns_name(t, false).1);
                if self.check_element {
                    tcb.dom_schema_checker.check_element(
                        &tcb.id,
                        tag_name,
                        &tpl.start_source_span,
                        tcb.schemas,
                        tcb.host_is_standalone,
                    );
                }
                for binding in &tpl.inputs {
                    let is_prop = binding.r#type == BindingType::Property
                        || binding.r#type == BindingType::TwoWay;
                    if is_prop
                        && self
                            .claimed_inputs
                            .as_ref()
                            .is_some_and(|c| c.contains(&binding.name))
                    {
                        continue;
                    }
                    if is_prop && binding.name != "style" && binding.name != "class" {
                        let property_name = registry.get_mapped_prop_name(&binding.name);
                        tcb.dom_schema_checker.check_template_element_property(
                            &tcb.id,
                            tag_name,
                            property_name,
                            &binding.source_span,
                            tcb.schemas,
                            tcb.host_is_standalone,
                        );
                    }
                }
            }
            DirectiveOwner::HostElement(host) => {
                for binding in &host.bindings {
                    let is_prop = binding.r#type == BindingType::Property
                        || binding.r#type == BindingType::TwoWay;
                    if is_prop
                        && self
                            .claimed_inputs
                            .as_ref()
                            .is_some_and(|c| c.contains(&binding.name))
                    {
                        continue;
                    }
                    if is_prop && binding.name != "style" && binding.name != "class" {
                        let property_name = registry.get_mapped_prop_name(&binding.name);
                        tcb.dom_schema_checker.check_host_element_property(
                            &tcb.id,
                            host,
                            property_name,
                            &binding.key_span,
                            tcb.schemas,
                        );
                    }
                }
            }
        }

        None
    }
}

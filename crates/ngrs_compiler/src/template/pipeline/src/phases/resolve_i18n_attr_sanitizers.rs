//! Port of `@angular/compiler/src/template/pipeline/src/phases/resolve_i18n_attr_sanitizers.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/resolve_i18n_attr_sanitizers.ts`

use std::collections::HashMap;

use crate::core::SecurityContext;
use crate::output::output_ast as o;
use crate::render3::r3_identifiers::Identifiers;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::{AnyOpRef, CompilationJob};
use crate::template::pipeline::src::namespaces::{MATH_ML_NAMESPACE, SVG_NAMESPACE};

/// Wraps static i18n extracted attributes in their corresponding sanitizers/validators.
pub fn resolve_i18n_attr_sanitizers(job: &mut (impl CompilationJob + ?Sized)) {
    let mut tag_names_by_element: HashMap<ir::XrefId, String> = HashMap::new();

    for unit in job.units() {
        for op in unit.iter_ops() {
            let (xref, raw_tag, namespace) = match op {
                AnyOpRef::Create(ir::CreateOp::ElementStart(el)) => {
                    (el.xref, el.tag.as_deref().unwrap_or(""), el.namespace)
                }
                AnyOpRef::Create(ir::CreateOp::Template(tpl)) => {
                    (tpl.xref, tpl.tag.as_deref().unwrap_or(""), tpl.namespace)
                }
                _ => continue,
            };

            let tag = match namespace {
                ir::Namespace::SVG => format!(":{SVG_NAMESPACE}:{raw_tag}"),
                ir::Namespace::Math => format!(":{MATH_ML_NAMESPACE}:{raw_tag}"),
                ir::Namespace::HTML => raw_tag.to_string(),
            };

            tag_names_by_element.insert(xref, tag);
        }
    }

    for unit in job.units_mut() {
        unit.create_mut().for_each_mut(|op| {
            if let ir::CreateOp::ExtractedAttribute(attr) = op
                && attr.i18n_context.is_some()
                && let Some(expr) = attr.expression.take()
            {
                let tag_name = tag_names_by_element
                    .get(&attr.target)
                    .map_or("", String::as_str);
                let wrapped = match &attr.security_context {
                    ir::SecurityContextValue::Single(SecurityContext::Html) => {
                        o::import_expr(Identifiers::sanitize_html()).call_fn(vec![expr])
                    }
                    ir::SecurityContextValue::Single(SecurityContext::Style) => {
                        o::import_expr(Identifiers::sanitize_style()).call_fn(vec![expr])
                    }
                    ir::SecurityContextValue::Single(SecurityContext::Script) => {
                        o::import_expr(Identifiers::sanitize_script()).call_fn(vec![expr])
                    }
                    ir::SecurityContextValue::Single(SecurityContext::Url) => {
                        o::import_expr(Identifiers::sanitize_url()).call_fn(vec![expr])
                    }
                    ir::SecurityContextValue::Single(SecurityContext::ResourceUrl) => {
                        o::import_expr(Identifiers::sanitize_resource_url()).call_fn(vec![expr])
                    }
                    ir::SecurityContextValue::Single(SecurityContext::AttributeNoBinding) => {
                        o::import_expr(Identifiers::validate_attribute()).call_fn(vec![
                            expr,
                            o::literal(tag_name),
                            o::literal(attr.name.as_str()),
                        ])
                    }
                    _ => expr,
                };
                attr.expression = Some(wrapped);
            }
        });
    }
}

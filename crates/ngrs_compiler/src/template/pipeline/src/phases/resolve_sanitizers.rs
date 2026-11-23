//! Port of `@angular/compiler/src/template/pipeline/src/phases/resolve_sanitizers.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/resolve_sanitizers.ts`

use crate::core::SecurityContext;
use crate::output::output_ast as o;
use crate::render3::r3_identifiers::Identifiers;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::{CompilationJob, CompilationJobKind};

fn sanitizer_fn_for(security_context: SecurityContext) -> Option<o::ExternalReference> {
    match security_context {
        SecurityContext::Html => Some(Identifiers::sanitize_html()),
        SecurityContext::ResourceUrl => Some(Identifiers::sanitize_resource_url()),
        SecurityContext::Script => Some(Identifiers::sanitize_script()),
        SecurityContext::Style => Some(Identifiers::sanitize_style()),
        SecurityContext::Url => Some(Identifiers::sanitize_url()),
        SecurityContext::AttributeNoBinding => Some(Identifiers::validate_attribute()),
        SecurityContext::None => None,
    }
}

fn trusted_value_fn_for(security_context: SecurityContext) -> Option<o::ExternalReference> {
    match security_context {
        SecurityContext::Html => Some(Identifiers::trust_constant_html()),
        SecurityContext::ResourceUrl => Some(Identifiers::trust_constant_resource_url()),
        _ => None,
    }
}

/// Resolves sanitization and trusted-value functions for operations that require them.
pub fn resolve_sanitizers(job: &mut (impl CompilationJob + ?Sized)) {
    let is_host = job.kind() == CompilationJobKind::Host;

    for unit in job.units_mut() {
        if !is_host {
            unit.create_mut().for_each_mut(|op| {
                if let ir::CreateOp::ExtractedAttribute(attr) = op {
                    let ctx = get_only_security_context(&attr.security_context);
                    attr.trusted_value_fn = trusted_value_fn_for(ctx).map(o::import_expr);
                }
            });
        }

        unit.update_mut().for_each_mut(|op| {
            let (security_context, sanitizer_slot) = match op {
                ir::UpdateOp::Property(p) => (&p.security_context, &mut p.sanitizer),
                ir::UpdateOp::Attribute(a) => (&a.security_context, &mut a.sanitizer),
                ir::UpdateOp::DomProperty(p) => (&p.security_context, &mut p.sanitizer),
                ir::UpdateOp::TwoWayProperty(p) => (&p.security_context, &mut p.sanitizer),
                _ => return,
            };

            let sanitizer_fn = match security_context {
                ir::SecurityContextValue::Many(ctxs)
                    if has_composite_url_security_context(ctxs) =>
                {
                    Some(Identifiers::sanitize_url_or_resource_url())
                }
                other => sanitizer_fn_for(get_only_security_context(other)),
            };

            *sanitizer_slot = sanitizer_fn.map(o::import_expr);
        });
    }
}

fn has_composite_url_security_context(security_contexts: &[SecurityContext]) -> bool {
    let mut has_url_context = false;
    let mut has_resource_url_context = false;
    let mut has_none_context = false;

    for &context in security_contexts {
        match context {
            SecurityContext::Url => has_url_context = true,
            SecurityContext::ResourceUrl => has_resource_url_context = true,
            SecurityContext::None => has_none_context = true,
            _ => return false,
        }
    }

    ((has_url_context || has_resource_url_context) && has_none_context)
        || (has_url_context && has_resource_url_context)
}

fn get_only_security_context(security_context: &ir::SecurityContextValue) -> SecurityContext {
    match security_context {
        ir::SecurityContextValue::Single(ctx) => *ctx,
        ir::SecurityContextValue::Many(ctxs) => {
            if ctxs.len() < 2 {
                return ctxs.first().copied().unwrap_or(SecurityContext::None);
            }
            let non_none: Vec<SecurityContext> = ctxs
                .iter()
                .copied()
                .filter(|&ctx| ctx != SecurityContext::None)
                .collect();
            assert!(
                non_none.len() <= 1,
                "AssertionError: Ambiguous security context"
            );
            non_none.first().copied().unwrap_or(SecurityContext::None)
        }
    }
}

//! `deferTriggerMisconfiguration` (`NG8021`): detects unreachable, redundant, or misordered
//! `@defer` main and `prefetch` triggers.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/checks/defer_trigger_misconfiguration/index.ts`.

use indexmap::IndexMap;
use ngrs_compiler::expression_parser::ast::{
    AST, LiteralMap, LiteralMapKey, LiteralPrimitiveValue, format_js_number,
};
use ngrs_compiler::render3::r3_ast::{self, DeferredTrigger};

use crate::core::NgCompilerOptions;
use crate::diagnostics::{ErrorCode, ExtendedTemplateDiagnosticName};
use crate::reflection::ClassDeclaration;
use crate::typecheck::api::TemplateDiagnostic;
use crate::typecheck::extended::api::{
    TemplateCheck, TemplateCheckFactory, TemplateCheckNode, TemplateCheckWithVisitor,
    TemplateContext, format_extended_error,
};

/// Checks `@defer` blocks for redundant or unreachable trigger combinations (`immediate` dominance,
/// `prefetch` without an explicit main trigger, `prefetch timer`/`idle` scheduled after main, and
/// identical `hover`/`interaction`/`viewport` prefetch triggers).
#[derive(Debug, Default)]
pub struct DeferTriggerMisconfigurationCheck;

impl TemplateCheckWithVisitor for DeferTriggerMisconfigurationCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::DeferTriggerMisconfiguration
    }

    fn visit_node(
        &mut self,
        ctx: &mut TemplateContext<'_>,
        _component: &ClassDeclaration,
        node: TemplateCheckNode<'_>,
    ) -> Vec<TemplateDiagnostic> {
        let TemplateCheckNode::DeferredBlock(block) = node else {
            return Vec::new();
        };

        let mains = block.triggers.ordered_triggers();
        let prefetches = block.prefetch_triggers.ordered_triggers();
        let mut diags = Vec::new();

        // 1. `on immediate` dominance
        let has_immediate_main = mains
            .iter()
            .any(|t| matches!(t, DeferredTrigger::Immediate(_)));
        if has_immediate_main {
            if mains.len() > 1
                && let Some(diag) = ctx.make_template_diagnostic(
                    &block.source_span,
                    format_extended_error(
                        ErrorCode::DeferTriggerMisconfiguration,
                        Some("The 'immediate' trigger makes additional triggers redundant."),
                    ),
                )
            {
                diags.push(diag);
            }
            if !prefetches.is_empty()
                && let Some(diag) = ctx.make_template_diagnostic(
                    &block.source_span,
                    format_extended_error(
                        ErrorCode::DeferTriggerMisconfiguration,
                        Some("Prefetch triggers have no effect because 'immediate' executes earlier."),
                    ),
                )
            {
                diags.push(diag);
            }
        }

        // 2. `prefetch` without an explicit main trigger
        if mains.is_empty()
            && !prefetches.is_empty()
            && let Some(diag) = ctx.make_template_diagnostic(
                &block.source_span,
                format_extended_error(
                    ErrorCode::DeferTriggerMisconfiguration,
                    Some(
                        "Define a main trigger when using 'prefetch' triggers. \
                         Without an explicit main trigger, @defer defaults to 'idle' and prefetch may have no effect.",
                    ),
                ),
            )
        {
            diags.push(diag);
        }

        // 3. Single main trigger compared against each prefetch trigger
        if mains.len() == 1 && !prefetches.is_empty() {
            let main = &mains[0];

            for pre in &prefetches {
                match (main, pre) {
                    (DeferredTrigger::Timer(m), DeferredTrigger::Timer(p)) => {
                        if p.delay >= m.delay {
                            let msg = format!(
                                "The Prefetch 'timer({}ms)' is not scheduled before the main 'timer({}ms)', \
                                 so it won't run prior to rendering. Lower the prefetch timing or remove it.",
                                format_js_number(p.delay),
                                format_js_number(m.delay),
                            );
                            if let Some(diag) = ctx.make_template_diagnostic(
                                pre.source_span(),
                                format_extended_error(
                                    ErrorCode::DeferTriggerMisconfiguration,
                                    Some(&msg),
                                ),
                            ) {
                                diags.push(diag);
                            }
                        }
                    }
                    (DeferredTrigger::Idle(m), DeferredTrigger::Idle(p)) => {
                        let same_untimed = m.timeout.is_none() && p.timeout.is_none();
                        let comparable_timed = matches!(
                            (m.timeout, p.timeout),
                            (Some(mv), Some(pv)) if pv >= mv
                        );
                        if same_untimed || comparable_timed {
                            let msg = format!(
                                "The Prefetch '{}' is not scheduled before the main '{}', \
                                 so it won't run prior to rendering. Lower the prefetch timing or remove it.",
                                format_idle_trigger(p.timeout),
                                format_idle_trigger(m.timeout),
                            );
                            if let Some(diag) = ctx.make_template_diagnostic(
                                pre.source_span(),
                                format_extended_error(
                                    ErrorCode::DeferTriggerMisconfiguration,
                                    Some(&msg),
                                ),
                            ) {
                                diags.push(diag);
                            }
                        }
                    }
                    (DeferredTrigger::Hover(m), DeferredTrigger::Hover(p)) => {
                        if m.reference == p.reference {
                            push_matching_prefetch_diag(ctx, pre, "hover", &mut diags);
                        }
                    }
                    (DeferredTrigger::Interaction(m), DeferredTrigger::Interaction(p)) => {
                        if m.reference == p.reference {
                            push_matching_prefetch_diag(ctx, pre, "interaction", &mut diags);
                        }
                    }
                    (DeferredTrigger::Viewport(m), DeferredTrigger::Viewport(p)) => {
                        if m.reference == p.reference
                            && are_literal_maps_equal(m.options.as_ref(), p.options.as_ref())
                        {
                            push_matching_prefetch_diag(ctx, pre, "viewport", &mut diags);
                        }
                    }
                    (DeferredTrigger::Bound(m), DeferredTrigger::Bound(p)) => {
                        let main_src = m.value.source.as_deref().map(str::trim);
                        let pre_src = p.value.source.as_deref().map(str::trim);
                        if let Some(ms) = main_src
                            && Some(ms) == pre_src
                        {
                            push_matching_prefetch_diag(ctx, pre, "when", &mut diags);
                        }
                    }
                    (DeferredTrigger::Immediate(_), DeferredTrigger::Immediate(_)) => {
                        push_matching_prefetch_diag(ctx, pre, "immediate", &mut diags);
                    }
                    (DeferredTrigger::Never(_), DeferredTrigger::Never(_)) => {
                        push_matching_prefetch_diag(ctx, pre, "never", &mut diags);
                    }
                    _ => {}
                }
            }
        }

        diags
    }
}

impl TemplateCheck for DeferTriggerMisconfigurationCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::DeferTriggerMisconfiguration
    }

    fn run(
        &mut self,
        ctx: &mut TemplateContext<'_>,
        component: &ClassDeclaration,
        template: &[r3_ast::Node],
    ) -> Vec<TemplateDiagnostic> {
        self.run_with_visitor(ctx, component, template)
    }
}

fn format_idle_trigger(timeout: Option<f64>) -> String {
    match timeout {
        None => "idle".to_owned(),
        Some(ms) => format!("idle({}ms)", format_js_number(ms)),
    }
}

fn push_matching_prefetch_diag(
    ctx: &TemplateContext<'_>,
    pre: &DeferredTrigger,
    kind_name: &str,
    diags: &mut Vec<TemplateDiagnostic>,
) {
    let msg = format!(
        "Prefetch '{kind_name}' matches the main trigger and provides no benefit. Remove the prefetch modifier."
    );
    if let Some(diag) = ctx.make_template_diagnostic(
        pre.source_span(),
        format_extended_error(ErrorCode::DeferTriggerMisconfiguration, Some(&msg)),
    ) {
        diags.push(diag);
    }
}

fn are_literal_maps_equal(a: Option<&LiteralMap>, b: Option<&LiteralMap>) -> bool {
    let a_empty = a.is_none_or(|m| m.keys.is_empty());
    let b_empty = b.is_none_or(|m| m.keys.is_empty());
    if a_empty && b_empty {
        return true;
    }
    let (Some(a), Some(b)) = (a, b) else {
        return false;
    };
    if a.keys.len() != b.keys.len() {
        return false;
    }

    let mut b_map: IndexMap<&str, Option<&LiteralPrimitiveValue>> = IndexMap::new();
    for (idx, b_key) in b.keys.iter().enumerate() {
        let LiteralMapKey::Property(prop_key) = b_key else {
            continue;
        };
        let val = b.values.get(idx).and_then(|v| match v {
            AST::LiteralPrimitive(lp) => Some(&lp.value),
            _ => None,
        });
        b_map.insert(prop_key.key.as_str(), val);
    }

    for (idx, a_key) in a.keys.iter().enumerate() {
        let LiteralMapKey::Property(prop_key) = a_key else {
            continue;
        };
        let a_val = a.values.get(idx).and_then(|v| match v {
            AST::LiteralPrimitive(lp) => Some(&lp.value),
            _ => None,
        });
        let Some(b_val) = b_map.get(prop_key.key.as_str()) else {
            return false;
        };
        if &a_val != b_val {
            return false;
        }
    }

    true
}

#[allow(clippy::unnecessary_wraps)]
fn create(_options: &NgCompilerOptions) -> Option<Box<dyn TemplateCheck>> {
    Some(Box::new(DeferTriggerMisconfigurationCheck))
}

/// Factory for [`DeferTriggerMisconfigurationCheck`] (`NG8021`).
pub const FACTORY: TemplateCheckFactory = TemplateCheckFactory::new(
    ErrorCode::DeferTriggerMisconfiguration,
    ExtendedTemplateDiagnosticName::DeferTriggerMisconfiguration,
    create,
);

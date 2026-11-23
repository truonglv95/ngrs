//! Port of `@angular/compiler/src/template/pipeline/src/phases/resolve_foreign_content.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/resolve_foreign_content.ts`

use std::collections::{HashMap, HashSet, VecDeque};

use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Resolves `ContentOp`s by replacing them with a `TemplateOp` and adding a corresponding property
/// to the target `ForeignComponentOp`.
pub fn resolve_foreign_content(job: &mut (impl CompilationJob + ?Sized)) {
    let mut content_count = 0usize;
    for unit in job.units() {
        let mut foreign_targets = HashSet::new();
        for op in unit.create() {
            if let ir::CreateOp::ForeignComponent(fc) = op {
                foreign_targets.insert(fc.xref);
            }
        }
        for op in unit.create() {
            if let ir::CreateOp::Content(content_op) = op {
                assert!(
                    foreign_targets.contains(&content_op.target),
                    "AssertionError: ContentOp target not found"
                );
                content_count += 1;
            }
        }
    }

    if content_count == 0 {
        return;
    }

    let mut allocated_xrefs: VecDeque<ir::XrefId> = (0..content_count)
        .map(|_| job.allocate_xref_id())
        .collect();

    for unit in job.units_mut() {
        let mut foreign_components: HashMap<ir::XrefId, (ir::OpId, ir::ConstIndex)> = HashMap::new();
        for (op_id, op) in unit.create().iter_with_ids() {
            if let ir::CreateOp::ForeignComponent(fc) = op {
                foreign_components.insert(fc.xref, (op_id, fc.const_index));
            }
        }

        let ids = unit.create().ids();
        for op_id in ids {
            let content_op = match &unit.create()[op_id] {
                ir::CreateOp::Content(c) => c.clone(),
                _ => continue,
            };

            let &(target_op_id, target_const_index) = foreign_components
                .get(&content_op.target)
                .expect("AssertionError: ContentOp target not found");

            let template_name = capitalize_first(&content_op.property_name);
            let template_op = ir::create_template_op(
                content_op.view,
                ir::TemplateKind::NgTemplate,
                None,
                template_name,
                ir::Namespace::HTML,
                None,
                content_op.start_source_span,
                content_op.source_span,
            );

            let foreign_content = ir::ForeignContentExpr::new(
                template_op.xref,
                template_op.handle.clone(),
                target_const_index,
            )
            .into_expr();

            unit.create_mut()
                .replace(op_id, ir::CreateOp::from(template_op));

            let var_xref = allocated_xrefs
                .pop_front()
                .expect("pre-allocated XrefId must exist");
            let variable = ir::SemanticVariable::Identifier(ir::IdentifierVariable::new(
                content_op.property_name.clone(),
                true,
            ));
            let var_op = ir::create_variable_op(
                var_xref,
                variable,
                foreign_content,
                ir::VariableFlags::None,
            );
            unit.create_mut()
                .insert_before(target_op_id, ir::CreateOp::from(var_op));

            if let ir::CreateOp::ForeignComponent(target) = &mut unit.create_mut()[target_op_id] {
                target.props.insert(
                    content_op.property_name,
                    ir::ReadVariableExpr::new(var_xref).into_expr(),
                );
            }
        }
    }
}

fn capitalize_first(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

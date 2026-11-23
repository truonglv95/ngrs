//! Port of `@angular/compiler/src/template/pipeline/src/phases/local_refs.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/local_refs.ts`

use crate::output::output_ast as o;

use super::super::super::ir;
use super::super::compilation::ComponentCompilationJob;

/// Lifts local reference declarations on element-like structures within each view into an entry in
/// the component's `consts` array.
pub fn lift_local_refs(job: &mut ComponentCompilationJob<'_>) {
    let mut views = std::mem::take(&mut job.views);

    for unit in views.values_mut() {
        unit.create.for_each_mut(|op| match op {
            ir::CreateOp::ElementStart(el) => {
                lift_op_local_refs(job, &mut el.num_slots_used, &mut el.local_refs);
            }
            ir::CreateOp::ConditionalCreate(c) => {
                lift_op_local_refs(job, &mut c.num_slots_used, &mut c.local_refs);
            }
            ir::CreateOp::ConditionalBranchCreate(c) => {
                lift_op_local_refs(job, &mut c.num_slots_used, &mut c.local_refs);
            }
            ir::CreateOp::Template(t) => {
                lift_op_local_refs(job, &mut t.num_slots_used, &mut t.local_refs);
            }
            _ => {}
        });
    }

    job.views = views;
}

fn lift_op_local_refs(
    job: &mut ComponentCompilationJob<'_>,
    num_slots_used: &mut usize,
    local_refs: &mut ir::LocalRefs,
) {
    let Some(refs) = local_refs.as_refs() else {
        panic!("AssertionError: expected localRefs to be an array still");
    };
    *num_slots_used += refs.len();

    if !refs.is_empty() {
        let serialized = serialize_local_refs(refs);
        *local_refs = ir::LocalRefs::ConstIndex(job.add_const(serialized, None));
    } else {
        *local_refs = ir::LocalRefs::None;
    }
}

fn serialize_local_refs(refs: &[ir::LocalRef]) -> o::Expression {
    let mut const_refs = Vec::with_capacity(refs.len() * 2);
    for local_ref in refs {
        const_refs.push(o::literal(local_ref.name.as_str()));
        const_refs.push(o::literal(local_ref.target.as_str()));
    }
    o::literal_arr(const_refs)
}

//! Port of `@angular/compiler/src/template/pipeline/src/phases/resolve_boundaries.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/resolve_boundaries.ts`

use std::collections::HashMap;

use crate::output::output_ast as o;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::{AnyOpRef, CompilationJob, CompilationUnit};

/// Resolves `BoundaryStateExpr` to `ReadVariableExpr` by mapping the boundary `XrefId` to the
/// `XrefId` of the `VariableOp` that retrieves the boundary state.
pub fn resolve_boundaries(job: &mut (impl CompilationJob + ?Sized)) {
    for unit in job.units_mut() {
        process_unit(unit);
    }
}

fn process_unit(unit: &mut dyn CompilationUnit) {
    let mut boundary_to_variable_map: HashMap<ir::XrefId, ir::XrefId> = HashMap::new();

    for op in unit.iter_ops() {
        let var_op = match op {
            AnyOpRef::Create(ir::CreateOp::Variable(v))
            | AnyOpRef::Update(ir::UpdateOp::Variable(v)) => Some(v),
            _ => None,
        };
        if let Some(var_op) = var_op
            && let ir::SemanticVariable::BoundaryState(variable) = &var_op.variable
        {
            boundary_to_variable_map.insert(variable.boundary_xref, var_op.xref);
        }
    }

    let mut replace_boundary = |expr: o::Expression, _flags: ir::VisitorContextFlag| {
        if let Some(ir::IrExpression::BoundaryState(bs)) = ir::as_ir_expression(&expr) {
            let variable_xref = *boundary_to_variable_map
                .get(&bs.xref)
                .unwrap_or_else(|| panic!("Could not find variable for boundary {}", bs.xref));
            return ir::ReadVariableExpr::new(variable_xref).into_expr();
        }
        expr
    };

    for func in unit.functions_mut() {
        func.ops.for_each_mut(|op| {
            ir::transform_expressions_in_update_op(
                op,
                &mut replace_boundary,
                ir::VisitorContextFlag::None,
            );
        });
    }

    unit.create_mut().for_each_mut(|op| {
        ir::transform_expressions_in_create_op(
            op,
            &mut replace_boundary,
            ir::VisitorContextFlag::None,
        );
    });

    unit.update_mut().for_each_mut(|op| {
        ir::transform_expressions_in_update_op(
            op,
            &mut replace_boundary,
            ir::VisitorContextFlag::None,
        );
    });
}

//! Port of `@angular/compiler/src/template/pipeline/src/phases/regular_expression_optimization.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/regular_expression_optimization.ts`

use crate::constant_pool::{ConstantPool, ExpressionKeyFn, GenericKeyFn, SharedConstantDefinition};
use crate::output::output_ast as o;

use super::super::super::ir;
use super::super::compilation::CompilationJob;

/// Hoists stateless [`o::RegularExpressionLiteralExpr`]s into shared module-level constants in the
/// [`ConstantPool`].
pub fn optimize_regular_expressions(job: &mut (impl CompilationJob + ?Sized)) {
    let unit_xrefs: Vec<ir::XrefId> = job
        .units()
        .map(super::super::compilation::CompilationUnit::xref)
        .collect();

    for unit_xref in unit_xrefs {
        let (mut functions, mut create, mut update) = {
            let unit = job
                .units_mut()
                .find(|u| u.xref() == unit_xref)
                .expect("unit must exist");
            (
                std::mem::take(unit.functions_mut()),
                std::mem::take(unit.create_mut()),
                std::mem::take(unit.update_mut()),
            )
        };

        let pool = job.pool_mut();

        for func in &mut functions {
            func.ops.for_each_mut(|op| {
                ir::transform_expressions_in_update_op(
                    op,
                    &mut |expr, _| optimize_regex_expr(pool, expr),
                    ir::VisitorContextFlag::None,
                );
            });
        }

        create.for_each_mut(|op| {
            ir::transform_expressions_in_create_op(
                op,
                &mut |expr, _| optimize_regex_expr(pool, expr),
                ir::VisitorContextFlag::None,
            );
        });

        update.for_each_mut(|op| {
            ir::transform_expressions_in_update_op(
                op,
                &mut |expr, _| optimize_regex_expr(pool, expr),
                ir::VisitorContextFlag::None,
            );
        });

        let unit = job
            .units_mut()
            .find(|u| u.xref() == unit_xref)
            .expect("unit must exist");
        *unit.functions_mut() = functions;
        *unit.create_mut() = create;
        *unit.update_mut() = update;
    }
}

fn optimize_regex_expr(pool: &mut ConstantPool, expr: o::Expression) -> o::Expression {
    if let o::Expression::RegularExpressionLiteral(ref regex) = expr
        && can_optimize_regex(regex)
    {
        return pool.get_shared_constant(&RegularExpressionConstant, &expr);
    }
    expr
}

fn can_optimize_regex(expr: &o::RegularExpressionLiteralExpr) -> bool {
    let Some(flags) = &expr.flags else {
        return true;
    };
    flags
        .chars()
        .all(|c| matches!(c, 'd' | 'i' | 'm' | 's' | 'u' | 'v'))
}

struct RegularExpressionConstant;

impl ExpressionKeyFn for RegularExpressionConstant {
    fn key_of(&self, expr: &o::Expression) -> String {
        GenericKeyFn::INSTANCE.key_of(expr)
    }
}

impl SharedConstantDefinition for RegularExpressionConstant {
    fn to_shared_constant_declaration(
        &self,
        decl_name: &str,
        key_expr: &o::Expression,
    ) -> o::Statement {
        o::Statement::DeclareVar(o::DeclareVarStmt::new(
            decl_name,
            Some(key_expr.clone()),
            None,
            o::StmtModifier::Final,
            None,
            Vec::new(),
        ))
    }
}

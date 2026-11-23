//! Port of `@angular/compiler/src/template/pipeline/src/phases/collapse_singleton_interpolations.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/collapse_singleton_interpolations.ts`

use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Attribute or style interpolations of the form `[attr.foo]="{{foo}}"` should be "collapsed"
/// into a plain instruction, instead of an interpolated one.
///
/// (We cannot do this for singleton property interpolations, because they need to stringify their
/// expressions.)
pub fn collapse_singleton_interpolations(job: &mut dyn CompilationJob) {
    for unit in job.units_mut() {
        unit.update_mut().for_each_mut(|op| {
            let binding_expr = match op {
                ir::UpdateOp::Attribute(a) => &mut a.expression,
                ir::UpdateOp::StyleProp(s) => &mut s.expression,
                ir::UpdateOp::StyleMap(s) => &mut s.expression,
                ir::UpdateOp::ClassMap(c) => &mut c.expression,
                _ => return,
            };

            if let ir::BindingExpression::Interpolation(interp) = binding_expr
                && interp.strings.len() == 2
                && interp.strings.iter().all(String::is_empty)
            {
                let expr = interp.expressions[0].clone();
                *binding_expr = ir::BindingExpression::Expression(expr);
            }
        });
    }
}

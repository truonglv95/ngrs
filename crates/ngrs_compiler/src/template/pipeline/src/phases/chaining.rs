//! Port of `@angular/compiler/src/template/pipeline/src/phases/chaining.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/chaining.ts`

use crate::output::output_ast as o;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Maximum number of chained instructions to prevent deep AST receiver recursion.
const MAX_CHAIN_LENGTH: usize = 256;

/// Returns the compatible follower instruction name in `@angular/core` if `instruction` is chainable.
#[inline]
fn chain_compatibility(instruction: &o::ExternalReference) -> Option<&'static str> {
    if instruction.module_name.as_deref() != Some("@angular/core") {
        return None;
    }
    match instruction.name.as_deref()? {
        "ɵɵariaProperty" => Some("ɵɵariaProperty"),
        "ɵɵattribute" => Some("ɵɵattribute"),
        "ɵɵclassProp" => Some("ɵɵclassProp"),
        "ɵɵelement" => Some("ɵɵelement"),
        "ɵɵelementContainer" => Some("ɵɵelementContainer"),
        "ɵɵelementContainerEnd" => Some("ɵɵelementContainerEnd"),
        "ɵɵelementContainerStart" => Some("ɵɵelementContainerStart"),
        "ɵɵelementEnd" => Some("ɵɵelementEnd"),
        "ɵɵelementStart" => Some("ɵɵelementStart"),
        "ɵɵdomProperty" => Some("ɵɵdomProperty"),
        "ɵɵi18nExp" => Some("ɵɵi18nExp"),
        "ɵɵlistener" => Some("ɵɵlistener"),
        "ɵɵproperty" => Some("ɵɵproperty"),
        "ɵɵstyleProp" => Some("ɵɵstyleProp"),
        "ɵɵsyntheticHostListener" => Some("ɵɵsyntheticHostListener"),
        "ɵɵsyntheticHostProperty" => Some("ɵɵsyntheticHostProperty"),
        "ɵɵtemplate" => Some("ɵɵtemplate"),
        "ɵɵtwoWayProperty" => Some("ɵɵtwoWayProperty"),
        "ɵɵtwoWayListener" => Some("ɵɵtwoWayListener"),
        "ɵɵdeclareLet" => Some("ɵɵdeclareLet"),
        "ɵɵconditionalCreate" | "ɵɵconditionalBranchCreate" => Some("ɵɵconditionalBranchCreate"),
        "ɵɵdomElement" => Some("ɵɵdomElement"),
        "ɵɵdomElementStart" => Some("ɵɵdomElementStart"),
        "ɵɵdomElementEnd" => Some("ɵɵdomElementEnd"),
        "ɵɵdomElementContainer" => Some("ɵɵdomElementContainer"),
        "ɵɵdomElementContainerStart" => Some("ɵɵdomElementContainerStart"),
        "ɵɵdomElementContainerEnd" => Some("ɵɵdomElementContainerEnd"),
        "ɵɵdomListener" => Some("ɵɵdomListener"),
        "ɵɵdomTemplate" => Some("ɵɵdomTemplate"),
        "ɵɵanimateEnter" => Some("ɵɵanimateEnter"),
        "ɵɵanimateLeave" => Some("ɵɵanimateLeave"),
        "ɵɵanimateEnterListener" => Some("ɵɵanimateEnterListener"),
        "ɵɵanimateLeaveListener" => Some("ɵɵanimateLeaveListener"),
        _ => None,
    }
}

trait StatementOpAccess: ir::Op + Sized {
    fn as_statement_op(&self) -> Option<&ir::StatementOp>;
    fn as_statement_op_mut(&mut self) -> Option<&mut ir::StatementOp>;
    fn into_statement_op(self) -> Option<ir::StatementOp>;
}

impl StatementOpAccess for ir::CreateOp {
    fn as_statement_op(&self) -> Option<&ir::StatementOp> {
        match self {
            Self::Statement(s) => Some(s),
            _ => None,
        }
    }

    fn as_statement_op_mut(&mut self) -> Option<&mut ir::StatementOp> {
        match self {
            Self::Statement(s) => Some(s),
            _ => None,
        }
    }

    fn into_statement_op(self) -> Option<ir::StatementOp> {
        match self {
            Self::Statement(s) => Some(s),
            _ => None,
        }
    }
}

impl StatementOpAccess for ir::UpdateOp {
    fn as_statement_op(&self) -> Option<&ir::StatementOp> {
        match self {
            Self::Statement(s) => Some(s),
            _ => None,
        }
    }

    fn as_statement_op_mut(&mut self) -> Option<&mut ir::StatementOp> {
        match self {
            Self::Statement(s) => Some(s),
            _ => None,
        }
    }

    fn into_statement_op(self) -> Option<ir::StatementOp> {
        match self {
            Self::Statement(s) => Some(s),
            _ => None,
        }
    }
}

struct Chain {
    op_id: ir::OpId,
    /// Populated lazily on the first chained follower (`length >= 2`), avoiding any clone/write
    /// for standalone instructions (`length == 1`).
    expression: Option<o::Expression>,
    compatible_follower: &'static str,
    length: usize,
}

/// Post-process a reified view compilation and convert sequential calls to chainable instructions
/// into chain calls.
pub fn chain(job: &mut dyn CompilationJob) {
    for unit in job.units_mut() {
        chain_operations_in_list(unit.create_mut());
        chain_operations_in_list(unit.update_mut());
    }
}

#[inline]
fn flush_chain<T: StatementOpAccess>(op_list: &mut ir::OpList<T>, chain: Option<Chain>) {
    if let Some(c) = chain
        && let Some(expr) = c.expression
        && let Some(head_stmt_op) = op_list[c.op_id].as_statement_op_mut()
    {
        head_stmt_op.statement = expr.to_stmt();
    }
}

fn chain_operations_in_list<T: StatementOpAccess>(op_list: &mut ir::OpList<T>) {
    let mut active_chain: Option<Chain> = None;
    let ids = op_list.ids();

    for op_id in ids {
        let info = (|| {
            let stmt_op = op_list[op_id].as_statement_op()?;
            let o::Statement::Expression(expr_stmt) = &stmt_op.statement else {
                return None;
            };
            let o::Expression::InvokeFunction(call) = &expr_stmt.expr else {
                return None;
            };
            let o::Expression::External(ext) = call.fn_expr.as_ref() else {
                return None;
            };
            let compatible_follower = chain_compatibility(&ext.value)?;
            let name = ext.value.name.as_deref()?;
            let matches_active = active_chain
                .as_ref()
                .is_some_and(|c| c.compatible_follower == name && c.length < MAX_CHAIN_LENGTH);
            Some((compatible_follower, matches_active))
        })();

        let Some((compatible_follower, matches_active)) = info else {
            flush_chain(op_list, active_chain.take());
            continue;
        };

        if matches_active {
            let removed = op_list.remove(op_id);
            let Some(stmt_op) = removed.into_statement_op() else {
                unreachable!()
            };
            let o::Statement::Expression(expr_stmt) = stmt_op.statement else {
                unreachable!()
            };
            let o::Expression::InvokeFunction(call) = expr_stmt.expr else {
                unreachable!()
            };

            let current_chain = active_chain.as_mut().unwrap();
            let base_expr = match current_chain.expression.take() {
                Some(existing) => existing,
                None => {
                    let head_stmt = op_list[current_chain.op_id].as_statement_op_mut().unwrap();
                    let o::Statement::Expression(head_expr_stmt) = &mut head_stmt.statement else {
                        unreachable!()
                    };
                    std::mem::replace(&mut head_expr_stmt.expr, o::NULL_EXPR)
                }
            };
            current_chain.expression = Some(base_expr.call_fn_with_options(
                call.args,
                call.source_span,
                call.pure,
                Vec::new(),
            ));
            current_chain.compatible_follower = compatible_follower;
            current_chain.length += 1;
        } else {
            flush_chain(op_list, active_chain.take());
            active_chain = Some(Chain {
                op_id,
                expression: None,
                compatible_follower,
                length: 1,
            });
        }
    }
    flush_chain(op_list, active_chain.take());
}

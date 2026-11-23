//! Port of `@angular/compiler/src/template/pipeline/src/phases/chaining.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/chaining.ts`

use crate::output::output_ast as o;
use crate::render3::r3_identifiers::Identifiers as R3;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::CompilationJob;

/// Maximum number of chained instructions to prevent deep AST receiver recursion.
const MAX_CHAIN_LENGTH: usize = 256;

/// Returns the compatible follower instruction for `instruction` if `instruction` is chainable.
fn chain_compatibility(instruction: &o::ExternalReference) -> Option<o::ExternalReference> {
    if instruction.module_name.as_deref() != Some("@angular/core") {
        return None;
    }
    match instruction.name.as_deref()? {
        "ɵɵariaProperty" => Some(R3::aria_property()),
        "ɵɵattribute" => Some(R3::attribute()),
        "ɵɵclassProp" => Some(R3::class_prop()),
        "ɵɵelement" => Some(R3::element()),
        "ɵɵelementContainer" => Some(R3::element_container()),
        "ɵɵelementContainerEnd" => Some(R3::element_container_end()),
        "ɵɵelementContainerStart" => Some(R3::element_container_start()),
        "ɵɵelementEnd" => Some(R3::element_end()),
        "ɵɵelementStart" => Some(R3::element_start()),
        "ɵɵdomProperty" => Some(R3::dom_property()),
        "ɵɵi18nExp" => Some(R3::i18n_exp()),
        "ɵɵlistener" => Some(R3::listener()),
        "ɵɵproperty" => Some(R3::property()),
        "ɵɵstyleProp" => Some(R3::style_prop()),
        "ɵɵsyntheticHostListener" => Some(R3::synthetic_host_listener()),
        "ɵɵsyntheticHostProperty" => Some(R3::synthetic_host_property()),
        "ɵɵtemplate" => Some(R3::template_create()),
        "ɵɵtwoWayProperty" => Some(R3::two_way_property()),
        "ɵɵtwoWayListener" => Some(R3::two_way_listener()),
        "ɵɵdeclareLet" => Some(R3::declare_let()),
        "ɵɵconditionalCreate" | "ɵɵconditionalBranchCreate" => {
            Some(R3::conditional_branch_create())
        }
        "ɵɵdomElement" => Some(R3::dom_element()),
        "ɵɵdomElementStart" => Some(R3::dom_element_start()),
        "ɵɵdomElementEnd" => Some(R3::dom_element_end()),
        "ɵɵdomElementContainer" => Some(R3::dom_element_container()),
        "ɵɵdomElementContainerStart" => Some(R3::dom_element_container_start()),
        "ɵɵdomElementContainerEnd" => Some(R3::dom_element_container_end()),
        "ɵɵdomListener" => Some(R3::dom_listener()),
        "ɵɵdomTemplate" => Some(R3::dom_template()),
        "ɵɵanimateEnter" => Some(R3::animation_enter()),
        "ɵɵanimateLeave" => Some(R3::animation_leave()),
        "ɵɵanimateEnterListener" => Some(R3::animation_enter_listener()),
        "ɵɵanimateLeaveListener" => Some(R3::animation_leave_listener()),
        _ => None,
    }
}

trait StatementOpAccess: ir::Op {
    fn as_statement_op(&self) -> Option<&ir::StatementOp>;
    fn as_statement_op_mut(&mut self) -> Option<&mut ir::StatementOp>;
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
}

struct Chain {
    op_id: ir::OpId,
    expression: o::Expression,
    instruction: o::ExternalReference,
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

fn chain_operations_in_list<T: StatementOpAccess>(op_list: &mut ir::OpList<T>) {
    let mut active_chain: Option<Chain> = None;
    let ids = op_list.ids();

    for op_id in ids {
        let extracted = {
            let Some(stmt_op) = op_list[op_id].as_statement_op() else {
                active_chain = None;
                continue;
            };
            let o::Statement::Expression(expr_stmt) = &stmt_op.statement else {
                active_chain = None;
                continue;
            };
            let o::Expression::InvokeFunction(call) = &expr_stmt.expr else {
                active_chain = None;
                continue;
            };
            let o::Expression::External(ext) = call.fn_expr.as_ref() else {
                active_chain = None;
                continue;
            };
            if chain_compatibility(&ext.value).is_none() {
                active_chain = None;
                continue;
            }
            (
                ext.value.clone(),
                expr_stmt.expr.clone(),
                call.args.clone(),
                call.source_span.clone(),
                call.pure,
            )
        };

        let (instruction, full_expr, args, source_span, pure) = extracted;

        if let Some(ref mut current_chain) = active_chain
            && chain_compatibility(&current_chain.instruction).as_ref() == Some(&instruction)
            && current_chain.length < MAX_CHAIN_LENGTH
        {
            let chained_expr = current_chain.expression.clone().call_fn_with_options(
                args,
                source_span,
                pure,
                Vec::new(),
            );
            current_chain.expression = chained_expr.clone();
            if let Some(head_stmt_op) = op_list[current_chain.op_id].as_statement_op_mut() {
                head_stmt_op.statement = chained_expr.to_stmt();
            }
            current_chain.length += 1;
            op_list.remove(op_id);
        } else {
            active_chain = Some(Chain {
                op_id,
                expression: full_expr,
                instruction,
                length: 1,
            });
        }
    }
}

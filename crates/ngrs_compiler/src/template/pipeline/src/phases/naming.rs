//! Port of `@angular/compiler/src/template/pipeline/src/phases/naming.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/naming.ts`

use rustc_hash::FxHashMap;

use crate::output::output_ast as o;
use crate::render3::view::util::CONTEXT_NAME;
use crate::util::sanitize_identifier;

use super::super::super::ir;
use super::super::compilation::{CompilationJob, CompilationJobKind, CompilationUnit};
use super::parse_extracted_styles::hyphenate;

struct NamingState {
    index: usize,
}

/// Generates names for functions and variables across all views, propagating variable names into
/// all [`ir::ReadVariableExpr`]s.
pub fn name_functions_and_variables(job: &mut (impl CompilationJob + ?Sized)) {
    let root_xref = job.root_xref();
    let base_name = job.component_name().to_string();
    let mut state = NamingState { index: 0 };
    add_names_to_view(job, root_xref, &base_name, &mut state);
}

fn find_unit(
    job: &(impl CompilationJob + ?Sized),
    xref: ir::XrefId,
) -> &dyn CompilationUnit {
    job.unit(xref)
        .unwrap_or_else(|| panic!("AssertionError: compilation unit {xref} not found"))
}

fn find_unit_mut(
    job: &mut (impl CompilationJob + ?Sized),
    xref: ir::XrefId,
) -> &mut dyn CompilationUnit {
    job.unit_mut(xref)
        .unwrap_or_else(|| panic!("AssertionError: compilation unit {xref} not found"))
}

#[derive(Clone, Copy)]
enum OpCursor {
    FuncUpdate { fn_idx: usize, op_id: ir::OpId },
    Create(ir::OpId),
    CreateNestedUpdate { create_id: ir::OpId, op_id: ir::OpId },
    Update(ir::OpId),
}

enum ChildDescent {
    None,
    Single {
        xref: ir::XrefId,
        base_name: String,
    },
    Repeater {
        empty: Option<(ir::XrefId, String)>,
        primary: (ir::XrefId, String),
    },
}

fn collect_op_cursors(unit: &dyn CompilationUnit) -> Vec<OpCursor> {
    let mut out = Vec::new();
    for (fn_idx, func) in unit.functions().iter().enumerate() {
        for op_id in func.ops.ids() {
            out.push(OpCursor::FuncUpdate { fn_idx, op_id });
        }
    }
    for (create_id, op) in unit.create().iter_with_ids() {
        out.push(OpCursor::Create(create_id));
        match op {
            ir::CreateOp::Listener(l) => {
                for op_id in l.handler_ops.ids() {
                    out.push(OpCursor::CreateNestedUpdate { create_id, op_id });
                }
            }
            ir::CreateOp::Animation(a) => {
                for op_id in a.handler_ops.ids() {
                    out.push(OpCursor::CreateNestedUpdate { create_id, op_id });
                }
            }
            ir::CreateOp::AnimationListener(l) => {
                for op_id in l.handler_ops.ids() {
                    out.push(OpCursor::CreateNestedUpdate { create_id, op_id });
                }
            }
            ir::CreateOp::TwoWayListener(l) => {
                for op_id in l.handler_ops.ids() {
                    out.push(OpCursor::CreateNestedUpdate { create_id, op_id });
                }
            }
            ir::CreateOp::RepeaterCreate(r) => {
                if let Some(track_ops) = &r.track_by_ops {
                    for op_id in track_ops.ids() {
                        out.push(OpCursor::CreateNestedUpdate { create_id, op_id });
                    }
                }
            }
            _ => {}
        }
    }
    for op_id in unit.update().ids() {
        out.push(OpCursor::Update(op_id));
    }
    out
}

fn add_names_to_view(
    job: &mut (impl CompilationJob + ?Sized),
    unit_xref: ir::XrefId,
    base_name: &str,
    state: &mut NamingState,
) {
    let unit_fn_name = if let Some(existing) = find_unit(job, unit_xref).fn_name() { existing.to_string() } else {
        let candidate = sanitize_identifier(&format!("{base_name}_{}", job.fn_suffix()));
        let unique = job.pool_mut().unique_name(&candidate, false);
        find_unit_mut(job, unit_xref).set_fn_name(Some(unique.clone()));
        unique
    };

    let is_component = job.kind() == CompilationJobKind::Tmpl;
    let cursors = collect_op_cursors(find_unit(job, unit_xref));
    let mut var_names: FxHashMap<ir::XrefId, String> = FxHashMap::default();

    for cursor in cursors {
        let mut descent = ChildDescent::None;

        {
            let unit = find_unit_mut(job, unit_xref);
            match cursor {
                OpCursor::FuncUpdate { fn_idx, op_id } => {
                    name_update_op(
                        &mut unit.functions_mut()[fn_idx].ops[op_id],
                        state,
                        &mut var_names,
                    );
                }
                OpCursor::Create(create_id) => {
                    descent = name_create_op(
                        &mut unit.create_mut()[create_id],
                        &unit_fn_name,
                        base_name,
                        is_component,
                        state,
                        &mut var_names,
                    );
                }
                OpCursor::CreateNestedUpdate { create_id, op_id } => {
                    match &mut unit.create_mut()[create_id] {
                        ir::CreateOp::Listener(l) => {
                            name_update_op(&mut l.handler_ops[op_id], state, &mut var_names);
                        }
                        ir::CreateOp::Animation(a) => {
                            name_update_op(&mut a.handler_ops[op_id], state, &mut var_names);
                        }
                        ir::CreateOp::AnimationListener(l) => {
                            name_update_op(&mut l.handler_ops[op_id], state, &mut var_names);
                        }
                        ir::CreateOp::TwoWayListener(l) => {
                            name_update_op(&mut l.handler_ops[op_id], state, &mut var_names);
                        }
                        ir::CreateOp::RepeaterCreate(r) => {
                            if let Some(track_ops) = &mut r.track_by_ops {
                                name_update_op(&mut track_ops[op_id], state, &mut var_names);
                            }
                        }
                        _ => unreachable!(),
                    }
                }
                OpCursor::Update(op_id) => {
                    name_update_op(&mut unit.update_mut()[op_id], state, &mut var_names);
                }
            }
        }

        match descent {
            ChildDescent::None => {}
            ChildDescent::Single {
                xref,
                base_name: child_base,
            } => {
                add_names_to_view(job, xref, &child_base, state);
            }
            ChildDescent::Repeater { empty, primary } => {
                if let Some((empty_xref, empty_base)) = empty {
                    add_names_to_view(job, empty_xref, &empty_base, state);
                }
                add_names_to_view(job, primary.0, &primary.1, state);
            }
        }
    }

    // Propagate variable names into ReadVariableExprs across all ops in this unit.
    if !var_names.is_empty() {
        let unit = find_unit_mut(job, unit_xref);
        let mut propagate =
            |mut expr: o::Expression, _flags: ir::VisitorContextFlag| -> o::Expression {
                let Some(ir::IrExpression::ReadVariable(read_var)) =
                    ir::as_ir_expression_mut(&mut expr)
                else {
                    return expr;
                };
                if read_var.name.is_some() {
                    return expr;
                }
                let Some(assigned_name) = var_names.get(&read_var.xref) else {
                    panic!("Variable {} not yet named", read_var.xref);
                };
                read_var.name = Some(assigned_name.clone());
                expr
            };

        for func in unit.functions_mut() {
            func.ops.for_each_mut(|op| {
                ir::transform_expressions_in_update_op(
                    op,
                    &mut propagate,
                    ir::VisitorContextFlag::None,
                );
            });
        }
        unit.create_mut().for_each_mut(|op| {
            if !matches!(
                op,
                ir::CreateOp::Text(_)
                    | ir::CreateOp::ElementStart(_)
                    | ir::CreateOp::Element(_)
                    | ir::CreateOp::ElementEnd(_)
                    | ir::CreateOp::ContainerStart(_)
                    | ir::CreateOp::Container(_)
                    | ir::CreateOp::ContainerEnd(_)
                    | ir::CreateOp::Template(_)
                    | ir::CreateOp::ConditionalCreate(_)
                    | ir::CreateOp::ConditionalBranchCreate(_)
                    | ir::CreateOp::Pipe(_)
                    | ir::CreateOp::DeclareLet(_)
                    | ir::CreateOp::Namespace(_)
                    | ir::CreateOp::DisableBindings(_)
                    | ir::CreateOp::EnableBindings(_)
            ) {
                ir::transform_expressions_in_create_op(
                    op,
                    &mut propagate,
                    ir::VisitorContextFlag::None,
                );
            }
        });
        unit.update_mut().for_each_mut(|op| {
            ir::transform_expressions_in_update_op(
                op,
                &mut propagate,
                ir::VisitorContextFlag::None,
            );
        });
    }
}

fn name_create_op(
    op: &mut ir::CreateOp,
    unit_fn_name: &str,
    base_name: &str,
    is_component: bool,
    state: &mut NamingState,
    var_names: &mut FxHashMap<ir::XrefId, String>,
) -> ChildDescent {
    match op {
        ir::CreateOp::Animation(a) => {
            if a.handler_fn_name.is_none() {
                let animation_kind = a.name.replacen('.', "", 1);
                let raw = format!("{unit_fn_name}_{animation_kind}_cb");
                a.handler_fn_name = Some(sanitize_identifier(&raw));
            }
        }
        ir::CreateOp::AnimationListener(l) => {
            if l.handler_fn_name.is_none() {
                let slot = if !l.host_listener {
                    Some(l.target_slot.get().expect("Expected a slot to be assigned"))
                } else {
                    None
                };
                let animation_kind = l.name.replacen('.', "", 1);
                let raw = if l.host_listener {
                    format!("{base_name}_{animation_kind}_HostBindingHandler")
                } else {
                    let tag = l
                        .tag
                        .as_deref()
                        .expect("Expected tag on non-host listener")
                        .replacen('-', "_", 1);
                    format!(
                        "{unit_fn_name}_{tag}_{animation_kind}_{}_listener",
                        slot.unwrap()
                    )
                };
                l.handler_fn_name = Some(sanitize_identifier(&raw));
            }
        }
        ir::CreateOp::Listener(l) => {
            if l.handler_fn_name.is_none() {
                let slot = if !l.host_listener {
                    Some(l.target_slot.get().expect("Expected a slot to be assigned"))
                } else {
                    None
                };
                let mut animation = "";
                if l.is_legacy_animation_listener {
                    let phase = l.legacy_animation_phase.as_deref().unwrap_or("");
                    l.name = format!("@{}.{phase}", l.name);
                    animation = "animation";
                }
                let raw = if l.host_listener {
                    format!("{base_name}_{animation}{}_HostBindingHandler", l.name)
                } else {
                    let tag = l
                        .tag
                        .as_deref()
                        .expect("Expected tag on non-host listener")
                        .replacen('-', "_", 1);
                    format!(
                        "{unit_fn_name}_{tag}_{animation}{}_{}_listener",
                        l.name,
                        slot.unwrap()
                    )
                };
                l.handler_fn_name = Some(sanitize_identifier(&raw));
            }
        }
        ir::CreateOp::TwoWayListener(l) => {
            if l.handler_fn_name.is_none() {
                let slot = l.target_slot.get().expect("Expected a slot to be assigned");
                let tag = l
                    .tag
                    .as_deref()
                    .expect("Expected tag on two-way listener")
                    .replacen('-', "_", 1);
                let raw = format!("{unit_fn_name}_{tag}_{}_{slot}_listener", l.name);
                l.handler_fn_name = Some(sanitize_identifier(&raw));
            }
        }
        ir::CreateOp::Variable(v) => {
            let name = get_variable_name(&mut v.variable, state);
            var_names.insert(v.xref, name);
        }
        ir::CreateOp::RepeaterCreate(r) => {
            assert!(is_component, "AssertionError: must be compiling a component");
            let slot = r.handle.get().expect("Expected slot to be assigned");
            let empty = r.empty_view.map(|empty_xref| {
                (
                    empty_xref,
                    format!("{base_name}_{}Empty_{}", r.function_name_suffix, slot + 2),
                )
            });
            let primary = (
                r.xref,
                format!("{base_name}_{}_{}", r.function_name_suffix, slot + 1),
            );
            return ChildDescent::Repeater { empty, primary };
        }
        ir::CreateOp::Projection(p) => {
            assert!(is_component, "AssertionError: must be compiling a component");
            let slot = p.handle.get().expect("Expected slot to be assigned");
            if let Some(fallback_xref) = p.fallback_view {
                return ChildDescent::Single {
                    xref: fallback_xref,
                    base_name: format!("{base_name}_ProjectionFallback_{slot}"),
                };
            }
        }
        ir::CreateOp::ConditionalCreate(c) => {
            assert!(is_component, "AssertionError: must be compiling a component");
            let slot = c.handle.get().expect("Expected slot to be assigned");
            let suffix = if c.function_name_suffix.is_empty() {
                String::new()
            } else {
                format!("_{}", c.function_name_suffix)
            };
            return ChildDescent::Single {
                xref: c.xref,
                base_name: format!("{base_name}{suffix}_{slot}"),
            };
        }
        ir::CreateOp::ConditionalBranchCreate(c) => {
            assert!(is_component, "AssertionError: must be compiling a component");
            let slot = c.handle.get().expect("Expected slot to be assigned");
            let suffix = if c.function_name_suffix.is_empty() {
                String::new()
            } else {
                format!("_{}", c.function_name_suffix)
            };
            return ChildDescent::Single {
                xref: c.xref,
                base_name: format!("{base_name}{suffix}_{slot}"),
            };
        }
        ir::CreateOp::BoundaryErrorCreate(b) => {
            assert!(is_component, "AssertionError: must be compiling a component");
            let slot = b.handle.get().expect("Expected slot to be assigned");
            let suffix = if b.function_name_suffix.is_empty() {
                String::new()
            } else {
                format!("_{}", b.function_name_suffix)
            };
            return ChildDescent::Single {
                xref: b.xref,
                base_name: format!("{base_name}{suffix}_{slot}"),
            };
        }
        ir::CreateOp::Template(t) => {
            assert!(is_component, "AssertionError: must be compiling a component");
            let slot = t.handle.get().expect("Expected slot to be assigned");
            let suffix = if t.function_name_suffix.is_empty() {
                String::new()
            } else {
                format!("_{}", t.function_name_suffix)
            };
            return ChildDescent::Single {
                xref: t.xref,
                base_name: format!("{base_name}{suffix}_{slot}"),
            };
        }
        _ => {}
    }

    ChildDescent::None
}

fn name_update_op(
    op: &mut ir::UpdateOp,
    state: &mut NamingState,
    var_names: &mut FxHashMap<ir::XrefId, String>,
) {
    match op {
        ir::UpdateOp::Property(p) => {
            if p.binding_kind == ir::BindingKind::LegacyAnimation {
                p.name = format!("@{}", p.name);
            }
        }
        ir::UpdateOp::DomProperty(p) => {
            if p.binding_kind == ir::BindingKind::LegacyAnimation {
                p.name = format!("@{}", p.name);
            }
        }
        ir::UpdateOp::Variable(v) => {
            let name = get_variable_name(&mut v.variable, state);
            var_names.insert(v.xref, name);
        }
        ir::UpdateOp::StyleProp(s) => {
            s.name = strip_important(&normalize_style_prop_name(&s.name));
        }
        ir::UpdateOp::ClassProp(c) => {
            c.name = strip_important(&c.name);
        }
        _ => {}
    }
}

fn get_variable_name(variable: &mut ir::SemanticVariable, state: &mut NamingState) -> String {
    if let Some(existing) = variable.name() {
        return existing;
    }

    let generated = match variable {
        ir::SemanticVariable::Context(_) => {
            let idx = state.index;
            state.index += 1;
            format!("ctx_r{idx}")
        }
        ir::SemanticVariable::Identifier(id_var) => {
            let compat_prefix = if id_var.identifier == CONTEXT_NAME {
                "i"
            } else {
                ""
            };
            state.index += 1;
            format!("{}_{compat_prefix}r{}", id_var.identifier, state.index)
        }
        ir::SemanticVariable::BoundaryState(_) => {
            state.index += 1;
            format!("bnd_r{}", state.index)
        }
        ir::SemanticVariable::SavedView(_) | ir::SemanticVariable::Alias(_) => {
            state.index += 1;
            format!("_r{}", state.index)
        }
    };

    variable.set_name(Some(generated.clone()));
    generated
}

fn normalize_style_prop_name(name: &str) -> String {
    if name.starts_with("--") {
        name.to_string()
    } else {
        hyphenate(name)
    }
}

fn strip_important(name: &str) -> String {
    match name.find("!important") {
        Some(idx) => name[..idx].to_string(),
        None => name.to_string(),
    }
}

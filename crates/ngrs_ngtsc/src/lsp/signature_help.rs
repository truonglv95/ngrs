//! 1:1 Rust port of `@angular/language-service/src/signature_help.ts`.
//!
//! Resolves `textDocument/signatureHelp` inside template & host-binding call expressions (`foo(a, |)`,
//! `obj?.bar(|)`, overloaded methods, generic methods, and callable signals) by querying
//! `TemplateTypeChecker` + `tsrs_checker::Checker` on the generated `.ngtypecheck.ts` call node.

use ngrs_compiler::expression_parser::ast::{AST, AbsoluteSourceSpan};
use serde_json::{Value, json};
use tsrs_ast::is_call_expression;

use crate::typecheck::api::{Symbol, SymbolNode};

use super::overlay_fs::{lsp_position_to_offset, uri_to_fs_path};
use super::session::LspWorkspaceSession;
use super::template_target::{TargetContext, get_target_at_position};
use super::utils::{
    get_call_signatures_of_type, get_type_check_info_at_position, resolve_tcb_node,
    with_program_checker,
};

pub fn handle_signature_help(session: &LspWorkspaceSession, params: &Value) -> Value {
    let Some((abs_path, line, col)) = extract_pos(params) else {
        return Value::Null;
    };
    let Some(doc_text) = session.fs.get_text(&abs_path) else {
        return Value::Null;
    };
    let offset = lsp_position_to_offset(&doc_text, line, col);

    session
        .with_compiler_for_file(&abs_path, |compiler| {
            let info = get_type_check_info_at_position(compiler, &abs_path, offset)?;
            let target = get_target_at_position(&info.nodes, offset)?;

            // Locate the enclosing `AST::Call` or `AST::SafeCall` in the template expression path!
            let call_ast = match &target.context {
                TargetContext::CallExpressionInArgContext { node } => Some(node.clone()),
                TargetContext::RawExpression { node, parents } => {
                    if matches!(node, AST::Call(_) | AST::SafeCall(_)) {
                        Some(node.clone())
                    } else {
                        parents
                            .iter()
                            .rev()
                            .find(|p| matches!(p, AST::Call(_) | AST::SafeCall(_)))
                            .cloned()
                    }
                }
                _ => None,
            }?;

            let (receiver_ast, arg_span, call_args) = match &call_ast {
                AST::Call(c) => (&*c.receiver, c.argument_span, c.args.as_slice()),
                AST::SafeCall(c) => (&*c.receiver, c.argument_span, c.args.as_slice()),
                _ => return None,
            };

            if offset < arg_span.start || offset > arg_span.end {
                return None;
            }

            let active_param = compute_active_parameter(&doc_text, arg_span, call_args, offset);

            // Resolve the call/callee symbol in `.ngtypecheck.ts`
            let sym = compiler
                .get_template_type_checker()
                .get_symbol_of_node(SymbolNode::from(call_ast.clone()), &info.declaration)
                .or_else(|| {
                    compiler
                        .get_template_type_checker()
                        .get_symbol_of_node(SymbolNode::from(receiver_ast.clone()), &info.declaration)
                })?;

            let tcb_loc = match &sym {
                Symbol::Expression(e) => &e.tcb_location,
                other => other.primary_tcb_location()?,
            };

            let tc_prog = compiler.get_current_program();
            let mut tcb_node = resolve_tcb_node(tc_prog, tcb_loc)?;
            while !is_call_expression(tcb_node) {
                let Some(p) = tcb_node.parent() else {
                    break;
                };
                tcb_node = p;
            }

            let callee_expr = if is_call_expression(tcb_node) {
                tcb_node.as_call_expression().expression
            } else {
                tcb_node
            };

            let callee_name = match receiver_ast {
                AST::PropertyRead(p) => p.name.clone(),
                AST::SafePropertyRead(p) => p.name.clone(),
                _ => callee_expr.text().to_owned(),
            };

            let callee_type = with_program_checker(
                tc_prog,
                Some(tcb_loc.tcb_path.as_str()),
                |checker| checker.get_type_at_location(callee_expr),
            );

            let sig_tuples = get_call_signatures_of_type(
                tc_prog,
                Some(tcb_loc.tcb_path.as_str()),
                callee_type,
            );
            if sig_tuples.is_empty() {
                return None;
            }

            // Pick best overload matching argument count (`activeSignature`)
            let arg_count = call_args.len().max((active_param as usize) + 1);
            let active_sig = sig_tuples
                .iter()
                .position(|(params, _, _)| params.len() >= arg_count)
                .unwrap_or(0) as u32;

            let signatures: Vec<Value> = sig_tuples
                .into_iter()
                .map(|(params, ret, doc)| {
                    let p_labels: Vec<&str> = params.iter().map(|(l, _)| l.as_str()).collect();
                    let label = format!("{callee_name}({}): {ret}", p_labels.join(", "));
                    let param_infos: Vec<Value> = params
                        .iter()
                        .map(|(p_lbl, p_doc)| {
                            let mut obj = json!({ "label": p_lbl });
                            if let Some(d) = p_doc {
                                obj["documentation"] = json!({ "kind": "markdown", "value": d });
                            }
                            obj
                        })
                        .collect();
                    let mut sig_json = json!({
                        "label": label,
                        "parameters": param_infos
                    });
                    if let Some(d) = doc {
                        sig_json["documentation"] = json!({ "kind": "markdown", "value": d });
                    }
                    sig_json
                })
                .collect();

            let clamped_param = signatures
                .get(active_sig as usize)
                .and_then(|s| s["parameters"].as_array())
                .map(|p| {
                    if p.is_empty() {
                        0
                    } else {
                        active_param.min((p.len() - 1) as u32)
                    }
                })
                .unwrap_or(0);

            Some(json!({
                "signatures": signatures,
                "activeSignature": active_sig,
                "activeParameter": clamped_param
            }))
        })
        .flatten()
        .unwrap_or(Value::Null)
}

fn compute_active_parameter(
    doc_text: &str,
    arg_span: AbsoluteSourceSpan,
    _args: &[AST],
    cursor_offset: usize,
) -> u32 {
    let start = arg_span.start.min(doc_text.len());
    let end = cursor_offset.min(arg_span.end).min(doc_text.len());
    if end <= start {
        return 0;
    }
    let slice = &doc_text[start..end];
    let mut depth = 0i32;
    let mut in_quote: Option<char> = None;
    let mut commas = 0u32;

    for ch in slice.chars() {
        if let Some(q) = in_quote {
            if ch == q {
                in_quote = None;
            }
            continue;
        }
        match ch {
            '\'' | '"' | '`' => in_quote = Some(ch),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = (depth - 1).max(0),
            ',' if depth == 0 => commas += 1,
            _ => {}
        }
    }
    commas
}

fn extract_pos(params: &Value) -> Option<(String, u32, u32)> {
    let uri = params.get("textDocument")?.get("uri")?.as_str()?;
    let abs = uri_to_fs_path(uri)?;
    let pos = params.get("position")?;
    let line = pos.get("line")?.as_u64()? as u32;
    let col = pos.get("character")?.as_u64()? as u32;
    Some((abs, line, col))
}

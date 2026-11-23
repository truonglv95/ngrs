//! Port of `@angular/compiler/src/template/pipeline/src/phases/pure_function_extraction.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/pure_function_extraction.ts`

use crate::constant_pool::{ConstantPool, ExpressionKeyFn, GenericKeyFn, SharedConstantDefinition};
use crate::output::output_ast as o;

use super::super::super::ir;
use super::super::compilation::CompilationJob;

/// Extracts [`ir::PureFunctionExpr`] bodies into shared helper functions in the [`ConstantPool`].
pub fn extract_pure_functions(job: &mut (impl CompilationJob + ?Sized)) {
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
                    &mut |expr, _| extract_pure_fn_in_expr(pool, expr),
                    ir::VisitorContextFlag::None,
                );
            });
        }

        create.for_each_mut(|op| {
            ir::transform_expressions_in_create_op(
                op,
                &mut |expr, _| extract_pure_fn_in_expr(pool, expr),
                ir::VisitorContextFlag::None,
            );
        });

        update.for_each_mut(|op| {
            ir::transform_expressions_in_update_op(
                op,
                &mut |expr, _| extract_pure_fn_in_expr(pool, expr),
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

fn extract_pure_fn_in_expr(pool: &mut ConstantPool, expr: o::Expression) -> o::Expression {
    let Some(ir::IrExpression::PureFunction(pf)) = ir::as_ir_expression(&expr) else {
        return expr;
    };
    let Some(body) = &pf.body else {
        return expr;
    };

    let constant_def = PureFunctionConstant {
        num_args: pf.args.len(),
    };
    let fn_ref = pool.get_shared_constant(&constant_def, body);

    let mut updated = pf.clone();
    updated.fn_ref = Some(Box::new(fn_ref));
    updated.body = None;
    updated.into_expr()
}

struct PureFunctionConstant {
    num_args: usize,
}

impl ExpressionKeyFn for PureFunctionConstant {
    fn key_of(&self, expr: &o::Expression) -> String {
        if let Some(ir::IrExpression::PureFunctionParameter(param)) = ir::as_ir_expression(expr) {
            return format!("param({})", param.index);
        }

        match expr {
            o::Expression::Fixup(fixup) => self.key_of(&fixup.original()),
            o::Expression::LiteralArray(arr) => {
                let entries: Vec<String> = arr.entries.iter().map(|e| self.key_of(e)).collect();
                format!("[{}]", entries.join(","))
            }
            o::Expression::LiteralMap(map) => {
                let entries: Vec<String> = map
                    .entries
                    .iter()
                    .map(|entry| match entry {
                        o::LiteralMapEntry::Spread(spread) => {
                            format!("...{}", self.key_of(&spread.expression))
                        }
                        o::LiteralMapEntry::Property(prop) => {
                            let key = if prop.quoted {
                                let utf16_len = prop.key.encode_utf16().count();
                                format!("\"{utf16_len}:{}\"", prop.key)
                            } else {
                                prop.key.clone()
                            };
                            format!("{key}:{}", self.key_of(&prop.value))
                        }
                    })
                    .collect();
                format!("{{{}}}", entries.join(","))
            }
            o::Expression::Typeof(t) => format!("typeof({})", self.key_of(&t.expr)),
            o::Expression::Void(v) => format!("void({})", self.key_of(&v.expr)),
            o::Expression::SpreadElement(s) => format!("...{}", self.key_of(&s.expression)),
            o::Expression::InvokeFunction(call) => {
                let args: Vec<String> = call.args.iter().map(|a| self.key_of(a)).collect();
                let pure_tag = if call.pure { ":pure" } else { "" };
                let opt_tag = if call.is_optional { "?" } else { "" };
                format!(
                    "call({}{pure_tag}{opt_tag},[{}])",
                    self.key_of(&call.fn_expr),
                    args.join(",")
                )
            }
            o::Expression::Instantiate(inst) => {
                let args: Vec<String> = inst.args.iter().map(|a| self.key_of(a)).collect();
                format!(
                    "new({},[{}])",
                    self.key_of(&inst.class_expr),
                    args.join(",")
                )
            }
            o::Expression::ReadProp(prop) => {
                let opt = if prop.is_optional { "?." } else { "." };
                format!("prop({}{opt}{})", self.key_of(&prop.receiver), prop.name)
            }
            o::Expression::ReadKey(key) => {
                let opt = if key.is_optional { "?." } else { "" };
                format!(
                    "key({}{opt}[{}])",
                    self.key_of(&key.receiver),
                    self.key_of(&key.index)
                )
            }
            o::Expression::UnaryOperator(u) => format!(
                "unary({},{},{})",
                u.operator.as_str(),
                u.is_prefix,
                self.key_of(&u.expr)
            ),
            o::Expression::BinaryOperator(b) => format!(
                "binary({},{},{})",
                b.operator.as_str(),
                self.key_of(&b.lhs),
                self.key_of(&b.rhs)
            ),
            o::Expression::Not(n) => format!("not({})", self.key_of(&n.condition)),
            o::Expression::Conditional(c) => {
                let fc = c
                    .false_case
                    .as_deref()
                    .map_or_else(|| "null".to_string(), |e| self.key_of(e));
                format!(
                    "cond({},{},{fc})",
                    self.key_of(&c.condition),
                    self.key_of(&c.true_case)
                )
            }
            o::Expression::Parenthesized(p) => format!("paren({})", self.key_of(&p.expr)),
            other => GenericKeyFn::INSTANCE.key_of(other),
        }
    }
}

impl SharedConstantDefinition for PureFunctionConstant {
    fn to_shared_constant_declaration(
        &self,
        decl_name: &str,
        key_expr: &o::Expression,
    ) -> o::Statement {
        let fn_params: Vec<o::FnParam> = (0..self.num_args)
            .map(|idx| o::FnParam::new(format!("a{idx}"), Some(o::DYNAMIC_TYPE)))
            .collect();

        let return_expr = ir::transform_expressions_in_expression(
            key_expr.clone(),
            &mut |expr, _| {
                if let Some(ir::IrExpression::PureFunctionParameter(param)) =
                    ir::as_ir_expression(&expr)
                {
                    o::variable(format!("a{}", param.index))
                } else {
                    expr
                }
            },
            ir::VisitorContextFlag::None,
        );

        o::Statement::DeclareVar(o::DeclareVarStmt::new(
            decl_name,
            Some(o::Expression::ArrowFunction(o::ArrowFunctionExpr::new(
                fn_params,
                return_expr,
                Some(o::DYNAMIC_TYPE),
                None,
            ))),
            None,
            o::StmtModifier::Final,
            None,
            Vec::new(),
        ))
    }
}

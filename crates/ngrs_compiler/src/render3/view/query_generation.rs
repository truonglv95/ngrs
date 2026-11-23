//! Port of `@angular/compiler/src/render3/view/query_generation.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/view/query_generation.ts`

use crate::constant_pool::ConstantPool;
use crate::core::RenderFlags;
use crate::output::output_ast::{
    BinaryOperator, BinaryOperatorExpr, DYNAMIC_TYPE, DeclareVarStmt, Expression, ExpressionStmt,
    FnParam, NUMBER_TYPE, ReadPropExpr, ReadVarExpr, Statement, StmtModifier, fn_expr_full,
    if_stmt, import_expr, literal, literal_arr, variable,
};
use crate::render3::r3_identifiers::Identifiers as R3;
use crate::render3::util::ForwardRefHandling;
use crate::render3::view::api::{R3QueryMetadata, R3QueryPredicate};
use crate::render3::view::util::{CONTEXT_NAME, RENDER_FLAGS, TEMPORARY_NAME};

/// Flags used with Render3 queries (`TQueryFlags` in `@angular/core`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum QueryFlags {
    None = 0b0000,
    Descendants = 0b0001,
    IsStatic = 0b0010,
    EmitDistinctChangesOnly = 0b0100,
}

impl QueryFlags {
    pub const fn bits(self) -> u8 {
        self as u8
    }
}

fn render_flag_check_if_stmt(flags: RenderFlags, statements: Vec<Statement>) -> Statement {
    let cond = Expression::BinaryOperator(BinaryOperatorExpr::new(
        BinaryOperator::BitwiseAnd,
        variable(RENDER_FLAGS),
        literal(i64::from(flags.bits())),
        None,
        None,
        Vec::new(),
    ));
    if_stmt(cond, statements, Vec::new())
}

fn to_query_flags(query: &R3QueryMetadata) -> i64 {
    let mut flags = QueryFlags::None.bits();
    if query.descendants {
        flags |= QueryFlags::Descendants.bits();
    }
    if query.r#static {
        flags |= QueryFlags::IsStatic.bits();
    }
    if query.emit_distinct_changes_only {
        flags |= QueryFlags::EmitDistinctChangesOnly.bits();
    }
    i64::from(flags)
}

fn get_query_predicate(query: &R3QueryMetadata, constant_pool: &mut ConstantPool) -> Expression {
    match &query.predicate {
        R3QueryPredicate::Selectors(selectors) => {
            let mut predicate = Vec::new();
            for selector in selectors {
                for token in selector.split(',') {
                    predicate.push(literal(token.trim()));
                }
            }
            constant_pool.get_const_literal(literal_arr(predicate), true)
        }
        R3QueryPredicate::Expression(maybe_forward) => match maybe_forward.forward_ref {
            ForwardRefHandling::None | ForwardRefHandling::Unwrapped => {
                maybe_forward.expression.clone()
            }
            ForwardRefHandling::Wrapped => {
                import_expr(R3::resolve_forward_ref()).call_fn(vec![maybe_forward.expression.clone()])
            }
        },
    }
}

fn get_query_create_parameters(
    query: &R3QueryMetadata,
    constant_pool: &mut ConstantPool,
    prepend_params: Option<Vec<Expression>>,
) -> Vec<Expression> {
    let mut parameters = prepend_params.unwrap_or_default();
    if query.is_signal {
        parameters.push(Expression::ReadProp(ReadPropExpr::new(
            variable(CONTEXT_NAME),
            query.property_name.clone(),
            None,
            None,
        )));
    }
    parameters.push(get_query_predicate(query, constant_pool));
    parameters.push(literal(to_query_flags(query)));
    if let Some(read) = &query.read {
        parameters.push(read.clone());
    }
    parameters
}

#[allow(clippy::large_enum_variant)]
enum UpdateEntry {
    Stmt(Statement),
    QueryAdvancePlaceholder,
}

fn collapse_advance_statements(statements: Vec<UpdateEntry>) -> Vec<Statement> {
    let mut reversed_out: Vec<Statement> = Vec::with_capacity(statements.len());
    let mut advance_collapse_count: i64 = 0;

    let flush = |count: &mut i64, out: &mut Vec<Statement>| {
        if *count > 0 {
            let args = if *count == 1 {
                Vec::new()
            } else {
                vec![literal(*count)]
            };
            out.push(import_expr(R3::query_advance()).call_fn(args).to_stmt());
            *count = 0;
        }
    };

    for entry in statements.into_iter().rev() {
        match entry {
            UpdateEntry::QueryAdvancePlaceholder => {
                advance_collapse_count += 1;
            }
            UpdateEntry::Stmt(st) => {
                flush(&mut advance_collapse_count, &mut reversed_out);
                reversed_out.push(st);
            }
        }
    }
    flush(&mut advance_collapse_count, &mut reversed_out);
    reversed_out.reverse();
    reversed_out
}

/// Generates the view-queries function (`<name>_Query(rf, ctx)`) for `view_queries`.
pub fn create_view_queries_function(
    view_queries: &[R3QueryMetadata],
    constant_pool: &mut ConstantPool,
    name: Option<&str>,
) -> Expression {
    let mut create_statements: Vec<Statement> = Vec::new();
    let mut update_statements: Vec<UpdateEntry> = Vec::new();
    let mut temp_var: Option<ReadVarExpr> = None;
    let mut view_query_signal_call: Option<Expression> = None;
    let mut view_query_call: Option<Expression> = None;

    for query in view_queries {
        let params = get_query_create_parameters(query, constant_pool, None);

        if query.is_signal {
            let fn_target = view_query_signal_call
                .take()
                .unwrap_or_else(|| import_expr(R3::view_query_signal()));
            view_query_signal_call = Some(fn_target.call_fn(params));
            update_statements.push(UpdateEntry::QueryAdvancePlaceholder);
            continue;
        }

        let fn_target = view_query_call
            .take()
            .unwrap_or_else(|| import_expr(R3::view_query()));
        view_query_call = Some(fn_target.call_fn(params));

        let temporary = temp_var
            .get_or_insert_with(|| {
                update_statements.push(UpdateEntry::Stmt(Statement::DeclareVar(
                    DeclareVarStmt::new(
                        TEMPORARY_NAME,
                        None,
                        Some(DYNAMIC_TYPE),
                        StmtModifier::None,
                        None,
                        Vec::new(),
                    ),
                )));
                ReadVarExpr::new(TEMPORARY_NAME)
            })
            .clone();

        let get_query_list = import_expr(R3::load_query()).call_fn(Vec::new());
        let assign_temp = Expression::BinaryOperator(temporary.set(get_query_list));
        let refresh = import_expr(R3::query_refresh()).call_fn(vec![assign_temp]);

        let temp_expr = Expression::ReadVar(temporary);
        let rhs = if query.first {
            temp_expr.prop("first")
        } else {
            temp_expr
        };
        let ctx_prop = ReadPropExpr::new(
            variable(CONTEXT_NAME),
            query.property_name.clone(),
            None,
            None,
        );
        let update_directive = Expression::BinaryOperator(ctx_prop.set(rhs));
        update_statements.push(UpdateEntry::Stmt(refresh.and(update_directive).to_stmt()));
    }

    if let Some(call) = view_query_signal_call {
        create_statements.push(Statement::Expression(ExpressionStmt::new(
            call,
            None,
            Vec::new(),
        )));
    }
    if let Some(call) = view_query_call {
        create_statements.push(Statement::Expression(ExpressionStmt::new(
            call,
            None,
            Vec::new(),
        )));
    }

    let view_query_fn_name = name.map(|n| format!("{n}_Query"));
    fn_expr_full(
        vec![
            FnParam::new(RENDER_FLAGS, Some(NUMBER_TYPE)),
            FnParam::new(CONTEXT_NAME, Some(DYNAMIC_TYPE)),
        ],
        vec![
            render_flag_check_if_stmt(RenderFlags::Create, create_statements),
            render_flag_check_if_stmt(
                RenderFlags::Update,
                collapse_advance_statements(update_statements),
            ),
        ],
        Some(DYNAMIC_TYPE),
        None,
        view_query_fn_name,
    )
}

/// Generates the content-queries function (`<name>_ContentQueries(rf, ctx, dirIndex)`) for `queries`.
pub fn create_content_queries_function(
    queries: &[R3QueryMetadata],
    constant_pool: &mut ConstantPool,
    name: Option<&str>,
) -> Expression {
    let mut create_statements: Vec<Statement> = Vec::new();
    let mut update_statements: Vec<UpdateEntry> = Vec::new();
    let mut temp_var: Option<ReadVarExpr> = None;
    let mut content_query_signal_call: Option<Expression> = None;
    let mut content_query_call: Option<Expression> = None;

    for query in queries {
        let params =
            get_query_create_parameters(query, constant_pool, Some(vec![variable("dirIndex")]));

        if query.is_signal {
            let fn_target = content_query_signal_call
                .take()
                .unwrap_or_else(|| import_expr(R3::content_query_signal()));
            content_query_signal_call = Some(fn_target.call_fn(params));
            update_statements.push(UpdateEntry::QueryAdvancePlaceholder);
            continue;
        }

        let fn_target = content_query_call
            .take()
            .unwrap_or_else(|| import_expr(R3::content_query()));
        content_query_call = Some(fn_target.call_fn(params));

        let temporary = temp_var
            .get_or_insert_with(|| {
                update_statements.push(UpdateEntry::Stmt(Statement::DeclareVar(
                    DeclareVarStmt::new(
                        TEMPORARY_NAME,
                        None,
                        Some(DYNAMIC_TYPE),
                        StmtModifier::None,
                        None,
                        Vec::new(),
                    ),
                )));
                ReadVarExpr::new(TEMPORARY_NAME)
            })
            .clone();

        let get_query_list = import_expr(R3::load_query()).call_fn(Vec::new());
        let assign_temp = Expression::BinaryOperator(temporary.set(get_query_list));
        let refresh = import_expr(R3::query_refresh()).call_fn(vec![assign_temp]);

        let temp_expr = Expression::ReadVar(temporary);
        let rhs = if query.first {
            temp_expr.prop("first")
        } else {
            temp_expr
        };
        let ctx_prop = ReadPropExpr::new(
            variable(CONTEXT_NAME),
            query.property_name.clone(),
            None,
            None,
        );
        let update_directive = Expression::BinaryOperator(ctx_prop.set(rhs));
        update_statements.push(UpdateEntry::Stmt(refresh.and(update_directive).to_stmt()));
    }

    if let Some(call) = content_query_signal_call {
        create_statements.push(Statement::Expression(ExpressionStmt::new(
            call,
            None,
            Vec::new(),
        )));
    }
    if let Some(call) = content_query_call {
        create_statements.push(Statement::Expression(ExpressionStmt::new(
            call,
            None,
            Vec::new(),
        )));
    }

    let content_queries_fn_name = name.map(|n| format!("{n}_ContentQueries"));
    fn_expr_full(
        vec![
            FnParam::new(RENDER_FLAGS, Some(NUMBER_TYPE)),
            FnParam::new(CONTEXT_NAME, Some(DYNAMIC_TYPE)),
            FnParam::new("dirIndex", Some(NUMBER_TYPE)),
        ],
        vec![
            render_flag_check_if_stmt(RenderFlags::Create, create_statements),
            render_flag_check_if_stmt(
                RenderFlags::Update,
                collapse_advance_statements(update_statements),
            ),
        ],
        Some(DYNAMIC_TYPE),
        None,
        content_queries_fn_name,
    )
}

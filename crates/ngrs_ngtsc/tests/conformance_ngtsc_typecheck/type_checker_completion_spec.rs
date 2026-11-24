// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/test/type_checker__completion_spec.ts`.

use std::collections::BTreeSet;

use ngrs_compiler::render3::r3_ast;
use ngrs_compiler::render3::view::template::ParseTemplateOptions;
use ngrs_ngtsc::file_system::absolute_from;
use ngrs_ngtsc::program_driver::ProgramDriver;
use ngrs_ngtsc::typecheck::api::{CompletionKind, GlobalCompletion, OptimizeFor};
use ngrs_ngtsc::util::get_token_at_position;
use pretty_assertions::assert_eq;
use tsrs_ast::is_expression_statement;
use tsrs_compiler::Program;

use crate::test_support::{
    SetupOverrides, TypeCheckingTarget, all_enabled_config, get_class, init_fs, setup,
};

fn setup_completions(
    template: &str,
    component_members: &str,
    in_child_template_at_index: Option<usize>,
    parse_options: Option<ParseTemplateOptions>,
) -> (GlobalCompletion, &'static Program) {
    init_fs();
    let main_ts = absolute_from("/main.ts");
    let mut cfg = all_enabled_config();
    cfg.enable_template_type_checker = true;

    let mut res = setup(
        vec![
            TypeCheckingTarget::new(main_ts.clone())
                .with_template("SomeCmp", template)
                .with_source(format!("export class SomeCmp {{ {component_members} }}")),
        ],
        SetupOverrides {
            inlining: Some(false),
            config: Some(cfg),
            parse_options,
            ..SetupOverrides::default()
        },
    );

    let sf = res
        .program_strategy
        .lock()
        .unwrap()
        .get_program()
        .get_source_file(main_ts.as_str())
        .unwrap();
    let some_cmp = get_class(sf, "SomeCmp");

    let context_tpl = in_child_template_at_index.map(|idx| {
        let nodes = res
            .template_type_checker
            .get_template(&some_cmp, OptimizeFor::WholeProgram)
            .expect("expected template");
        match &nodes[idx] {
            r3_ast::Node::Template(tpl) => tpl.clone(),
            other => panic!("expected Template at index {idx}, got {other:?}"),
        }
    });

    let completions = res
        .template_type_checker
        .get_global_completions(context_tpl.as_ref(), &some_cmp, None)
        .expect("expected GlobalCompletion");
    let tc_program = res.program_strategy.lock().unwrap().get_program();
    (completions, tc_program)
}

#[test]
fn should_return_a_completion_point_in_the_tcb_for_the_component_context() {
    let (completions, program) = setup_completions("No special template needed", "", None, None);
    assert_eq!(completions.template_context.len(), 0);

    let tcb_sf = program
        .get_source_file(completions.component_context.tcb_path.as_str())
        .expect("tcb SourceFile");
    let pos = completions.component_context.position_in_file;
    let tok = get_token_at_position(tcb_sf, pos);
    let stmt = if is_expression_statement(tok) {
        tok
    } else {
        tok.parent().expect("parent")
    };
    assert!(
        is_expression_statement(stmt),
        "Expected ExpressionStatement, got {:?}",
        stmt.kind()
    );
    let expr = stmt.as_expression_statement().expression();
    let expr_start = ngrs_ngtsc::util::node_start(expr, Some(tcb_sf)).unwrap() as usize;
    let expr_end = expr.end().source_offset().unwrap() as usize;
    assert_eq!(&tcb_sf.text()[expr_start..expr_end], "this.");
    let p = pos as usize;
    assert_eq!(&tcb_sf.text()[(p - 1)..=p], ". ");
}

#[test]
fn should_return_additional_completions_for_references_and_variables_when_available() {
    let template = r#"
        <div *ngFor="let user of users">
          <div #innerRef></div>
          <div *ngIf="user">
            <div #notInScope></div>
          </div>
        </div>
        <div #topLevelRef></div>
      "#;
    let (completions, _) = setup_completions(template, "users: string[];", Some(0), None);
    let keys: BTreeSet<String> = completions.template_context.keys().cloned().collect();
    let expected: BTreeSet<String> = ["innerRef", "user", "topLevelRef"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    assert_eq!(keys, expected);
}

#[test]
fn should_support_shadowing_between_outer_and_inner_templates() {
    let template = r#"
        <div *ngFor="let user of users">
          Within this template, 'user' should be a variable, not a reference.
        </div>
        <div #user>Out here, 'user' is the reference.</div>
      "#;
    let (top_level, _) = setup_completions(template, "users: string[];", None, None);
    let (in_ng_for, _) = setup_completions(template, "users: string[];", Some(0), None);

    let user_top = top_level.template_context.get("user").expect("top user");
    let user_inner = in_ng_for.template_context.get("user").expect("inner user");

    assert_eq!(user_top.kind(), CompletionKind::Reference);
    assert_eq!(user_inner.kind(), CompletionKind::Variable);
}

#[test]
fn should_return_completions_for_let_declarations() {
    let template = r"
        @let one = 1;

        <ng-template>
          @let two = 1 + one;
          {{two}}
        </ng-template>

        @let three = one + 2;
      ";
    let (outer, _) = setup_completions(template, "", None, None);
    let outer_keys: Vec<&str> = outer.template_context.keys().map(String::as_str).collect();
    assert_eq!(outer_keys, vec!["one", "three"]);
    assert_eq!(
        outer.template_context.get("one").unwrap().kind(),
        CompletionKind::LetDeclaration
    );
    assert_eq!(
        outer.template_context.get("three").unwrap().kind(),
        CompletionKind::LetDeclaration
    );

    let (inner, _) = setup_completions(template, "", Some(1), None);
    let inner_keys: Vec<&str> = inner.template_context.keys().map(String::as_str).collect();
    assert_eq!(inner_keys, vec!["one", "three", "two"]);
    assert_eq!(
        inner.template_context.get("one").unwrap().kind(),
        CompletionKind::LetDeclaration
    );
    assert_eq!(
        inner.template_context.get("three").unwrap().kind(),
        CompletionKind::LetDeclaration
    );
    assert_eq!(
        inner.template_context.get("two").unwrap().kind(),
        CompletionKind::LetDeclaration
    );
}

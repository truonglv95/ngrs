// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/test/type_checker__get_symbol_of_template_node_spec.ts` (Part 2: tests 41–80).

use std::collections::BTreeSet;

use ngrs_compiler::expression_parser::ast::{AST, BindingPipe};
use ngrs_compiler::render3::r3_ast;
use ngrs_compiler::render3::view::t2_api::MatchSource;
use ngrs_compiler::render3::view::template::ParseTemplateOptions;
use ngrs_compiler::typecheck::api::TypeCheckingConfig;
use ngrs_ngtsc::file_system::{AbsoluteFsPath, absolute_from as raw_absolute_from};
use ngrs_ngtsc::reflection::ClassDeclaration;
use ngrs_ngtsc::typecheck::api::{
    BindingSymbol, DomBindingHostSymbol, OptimizeFor, Symbol, SymbolKind, SymbolNode,
    TemplateTypeChecker,
};
use ngrs_ngtsc::typecheck::find_node_in_file;
use pretty_assertions::assert_eq;
use tsrs_ast::is_class_declaration;
use tsrs_compiler::Context as TsCompilerContext;

use crate::test_support::{
    SetupOverrides, SetupResult, TestDeclaration, TestDirective, TestHostDirective, TestPipe,
    TypeCheckingTarget, all_enabled_config, create_ng_compiler_for_file, get_class, init_fs,
    ng_for_declaration, ng_for_type_check_target, setup as base_test_setup,
};

thread_local! {
    static FS_READY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn absolute_from(path: &str) -> AbsoluteFsPath {
    FS_READY.with(|ready| {
        if !ready.get() {
            init_fs();
            ready.set(true);
        }
    });
    raw_absolute_from(path)
}

fn setup_symbol_test(
    targets: Vec<TypeCheckingTarget>,
    config_fn: Option<fn(&mut TypeCheckingConfig)>,
    parse_options: Option<ParseTemplateOptions>,
) -> SetupResult {
    init_fs();
    let mut cfg = all_enabled_config();
    if let Some(f) = config_fn {
        f(&mut cfg);
    }
    cfg.enable_template_type_checker = true;
    cfg.use_inline_type_constructors = false;
    base_test_setup(
        targets,
        SetupOverrides {
            inlining: Some(false),
            config: Some(cfg),
            parse_options,
            ..SetupOverrides::default()
        },
    )
}

fn only_ast_elements(nodes: &[r3_ast::Node]) -> Vec<r3_ast::Element> {
    nodes
        .iter()
        .filter_map(|n| match n {
            r3_ast::Node::Element(el) => Some(el.clone()),
            _ => None,
        })
        .collect()
}

fn get_ast_elements(
    ttc: &mut dyn TemplateTypeChecker,
    cmp: &ClassDeclaration,
) -> Vec<r3_ast::Element> {
    let nodes = ttc
        .get_template(cmp, OptimizeFor::SingleFile)
        .expect("template nodes");
    only_ast_elements(&nodes)
}

fn type_str(ttc: &mut dyn TemplateTypeChecker, sym: &Symbol) -> String {
    let ty = ttc.get_type_of_symbol(sym).expect("expected TsType");
    let program = ttc.get_type_check_program();
    let ctx = TsCompilerContext::default();
    let mut checker = program.get_type_checker(&ctx);
    checker.type_to_string_exported(ty)
}

fn binding_type_str(ttc: &mut dyn TemplateTypeChecker, b: &BindingSymbol) -> String {
    let ty = ttc.get_type_of_binding(b).expect("expected TsType");
    let program = ttc.get_type_check_program();
    let ctx = TsCompilerContext::default();
    let mut checker = program.get_type_checker(&ctx);
    checker.type_to_string_exported(ty)
}

fn ts_sym_name(ttc: &mut dyn TemplateTypeChecker, sym: &Symbol) -> String {
    ttc.get_ts_symbol_of_symbol(sym)
        .expect("expected TsSymbol")
        .name()
        .to_owned()
}

fn binding_decl_prop_and_parent(
    ttc: &mut dyn TemplateTypeChecker,
    b: &BindingSymbol,
) -> (String, Option<String>) {
    let ts_sym = ttc
        .get_ts_symbol_of_binding(b)
        .expect("expected TsSymbol for BindingSymbol");
    let decl = ts_sym.declarations()[0];
    let prop_name = decl.name().unwrap().text().to_owned();
    let parent_name = decl
        .parent()
        .and_then(|p| p.name())
        .map(|n| n.text().to_owned());
    (prop_name, parent_name)
}

// ============================================================================
// pipes
// ============================================================================

fn setup_pipes_test(check_type_of_pipes: bool) -> (SetupResult, ClassDeclaration, BindingPipe) {
    let file_name = absolute_from("/main.ts");
    let source = r#"
            export class Cmp { a: string; b: number; c: boolean }
            export class TestPipe {
              transform(value: string, repeat: number, commaSeparate: boolean): string[] {
              }
            }
            "#;
    let cfg_fn: fn(&mut TypeCheckingConfig) = if check_type_of_pipes {
        |c| c.check_type_of_pipes = true
    } else {
        |c| c.check_type_of_pipes = false
    };
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", r#"<div [inputA]="a | test:b:c"></div>"#)
                .with_source(source)
                .with_declarations(vec![TestDeclaration::Pipe(TestPipe::new(
                    "TestPipe", "test",
                ))]),
        ],
        Some(cfg_fn),
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let elements = get_ast_elements(&mut *res.template_type_checker, &cmp);
    let AST::BindingPipe(pipe) = elements[0].inputs[0].value.ast.clone() else {
        panic!("expected BindingPipe");
    };
    (res, cmp, pipe)
}

fn assert_pipe_symbol_case(check_type_of_pipes: bool) {
    let (mut res, cmp, pipe) = setup_pipes_test(check_type_of_pipes);
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&pipe), &cmp)
        .unwrap();
    let Symbol::Pipe(pipe_sym) = sym.clone() else {
        panic!("expected PipeSymbol");
    };
    assert_eq!(
        ts_sym_name(&mut *res.template_type_checker, &sym),
        "transform"
    );
    let cls_ts_sym = res
        .template_type_checker
        .get_ts_symbol_of_class_symbol(&pipe_sym.class_symbol)
        .unwrap();
    assert_eq!(cls_ts_sym.name(), "TestPipe");
    assert_eq!(
        type_str(&mut *res.template_type_checker, &sym),
        "(value: string, repeat: number, commaSeparate: boolean) => string[]"
    );
}

fn assert_pipe_exp_and_args_case(check_type_of_pipes: bool) {
    let (mut res, cmp, pipe) = setup_pipes_test(check_type_of_pipes);
    let a_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&*pipe.exp), &cmp)
        .unwrap();
    assert_eq!(a_sym.kind(), SymbolKind::Expression);
    assert_eq!(ts_sym_name(&mut *res.template_type_checker, &a_sym), "a");
    assert_eq!(type_str(&mut *res.template_type_checker, &a_sym), "string");

    let b_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&pipe.args[0]), &cmp)
        .unwrap();
    assert_eq!(b_sym.kind(), SymbolKind::Expression);
    assert_eq!(ts_sym_name(&mut *res.template_type_checker, &b_sym), "b");
    assert_eq!(type_str(&mut *res.template_type_checker, &b_sym), "number");

    let c_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&pipe.args[1]), &cmp)
        .unwrap();
    assert_eq!(c_sym.kind(), SymbolKind::Expression);
    assert_eq!(ts_sym_name(&mut *res.template_type_checker, &c_sym), "c");
    assert_eq!(type_str(&mut *res.template_type_checker, &c_sym), "boolean");
}

#[test]
fn pipes_should_get_symbol_for_pipe_check_type_of_pipes_true() {
    assert_pipe_symbol_case(true);
}

#[test]
fn pipes_should_get_symbol_for_pipe_check_type_of_pipes_false() {
    assert_pipe_symbol_case(false);
}

#[test]
fn pipes_should_get_symbols_for_pipe_expression_and_args() {
    assert_pipe_exp_and_args_case(false);
}

#[test]
fn pipes_check_type_of_pipes_true_should_get_symbols_for_pipe_expression_and_args() {
    assert_pipe_exp_and_args_case(true);
}

#[test]
fn pipes_check_type_of_pipes_false_should_get_symbols_for_pipe_expression_and_args() {
    assert_pipe_exp_and_args_case(false);
}

// ============================================================================
// PropertyWrite, update, Call, SafeCall
// ============================================================================

#[test]
fn should_get_a_symbol_for_property_write_expressions() {
    let file_name = absolute_from("/main.ts");
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", r#"<div (output)="lastEvent = $event"></div>"#)
                .with_source("export class Cmp { lastEvent: any; }"),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let el = &get_ast_elements(&mut *res.template_type_checker, &cmp)[0];
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&el.outputs[0].handler), &cmp)
        .unwrap();
    assert_eq!(sym.kind(), SymbolKind::Expression);
    assert_eq!(
        ts_sym_name(&mut *res.template_type_checker, &sym),
        "lastEvent"
    );
    assert_eq!(type_str(&mut *res.template_type_checker, &sym), "any");
}

#[test]
fn should_get_a_symbol_for_update_expressions() {
    let file_name = absolute_from("/main.ts");
    let template_str = r#"
                <div (a)="counter++"></div>
                <div (b)="--counter"></div>
                <div (c)="(counter)++"></div>
                <div (d)="counter!++"></div>
              "#;
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", template_str)
                .with_source("export class Cmp { counter = 0; }"),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let elements = get_ast_elements(&mut *res.template_type_checker, &cmp);
    assert_eq!(elements.len(), 4);
    for el in &elements {
        let output = &el.outputs[0];
        let sym = res
            .template_type_checker
            .get_symbol_of_node(SymbolNode::from(&output.handler), &cmp)
            .unwrap();
        assert_eq!(sym.kind(), SymbolKind::Expression);
        assert_eq!(
            ts_sym_name(&mut *res.template_type_checker, &sym),
            "counter",
            "symbol for ({})",
            output.name
        );
        assert_eq!(
            type_str(&mut *res.template_type_checker, &sym),
            "number",
            "type for ({})",
            output.name
        );
    }
}

#[test]
fn should_get_a_symbol_for_call_expressions() {
    let file_name = absolute_from("/main.ts");
    let source = r#"
              export class Cmp {
                toString(v: any): string { return String(v); }
                nested = { toString(v: any): string { return String(v); } };
              }
            "#;
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template(
                    "Cmp",
                    r#"<div [input]="toString(123)" [nestedFunction]="nested.toString(123)"></div>"#,
                )
                .with_source(source),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let el = &get_ast_elements(&mut *res.template_type_checker, &cmp)[0];

    for idx in [0usize, 1usize] {
        let sym = res
            .template_type_checker
            .get_symbol_of_node(SymbolNode::from(&el.inputs[idx].value), &cmp)
            .unwrap();
        assert_eq!(sym.kind(), SymbolKind::Expression);
        assert_eq!(
            ts_sym_name(&mut *res.template_type_checker, &sym),
            "toString"
        );
        assert_eq!(type_str(&mut *res.template_type_checker, &sym), "string");
    }
}

#[test]
fn should_get_a_symbol_for_safe_call_expressions() {
    let file_name = absolute_from("/main.ts");
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", r#"<div [input]="toString?.(123)"></div>"#)
                .with_source("export class Cmp { toString?: (value: number) => string; }"),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let el = &get_ast_elements(&mut *res.template_type_checker, &cmp)[0];
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&el.inputs[0].value), &cmp)
        .unwrap();
    assert_eq!(sym.kind(), SymbolKind::Expression);
    assert!(
        res.template_type_checker
            .get_ts_symbol_of_symbol(&sym)
            .is_none()
    );
    assert_eq!(
        type_str(&mut *res.template_type_checker, &sym),
        "string | undefined"
    );
}

// ============================================================================
// input bindings
// ============================================================================

#[test]
fn input_bindings_can_get_a_symbol_for_empty_binding() {
    let file_name = absolute_from("/main.ts");
    let dir_file = absolute_from("/dir.ts");
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", r#"<div dir [inputA]=""></div>"#)
                .with_declarations(vec![TestDeclaration::Directive(
                    TestDirective::new("TestDir", Some("[dir]"))
                        .in_file(dir_file.clone())
                        .with_input("inputA", "inputA"),
                )]),
            TypeCheckingTarget::new(dir_file).with_source("export class TestDir {inputA?: string; }"),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let el = &get_ast_elements(&mut *res.template_type_checker, &cmp)[0];
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&el.inputs[0]), &cmp)
        .unwrap();
    let Symbol::InputBinding(inp) = sym else {
        panic!("expected InputBindingSymbol");
    };
    let (prop, _) = binding_decl_prop_and_parent(&mut *res.template_type_checker, &inp.bindings[0]);
    assert_eq!(prop, "inputA");
}

#[test]
fn input_bindings_can_retrieve_a_symbol_for_an_input_binding() {
    let file_name = absolute_from("/main.ts");
    let dir_file = absolute_from("/dir.ts");
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template(
                    "Cmp",
                    r#"<div dir [inputA]="'my input A'" [inputBRenamed]="'my inputB'"></div>"#,
                )
                .with_declarations(vec![TestDeclaration::Directive(
                    TestDirective::new("TestDir", Some("[dir]"))
                        .in_file(dir_file.clone())
                        .with_input("inputA", "inputA")
                        .with_input("inputB", "inputBRenamed"),
                )]),
            TypeCheckingTarget::new(dir_file)
                .with_source("export class TestDir {inputA!: string; inputB!: string}"),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let el = &get_ast_elements(&mut *res.template_type_checker, &cmp)[0];

    for (idx, expected) in [(0usize, "inputA"), (1usize, "inputB")] {
        let sym = res
            .template_type_checker
            .get_symbol_of_node(SymbolNode::from(&el.inputs[idx]), &cmp)
            .unwrap();
        let Symbol::InputBinding(inp) = sym else {
            panic!("expected InputBindingSymbol");
        };
        let (prop, _) =
            binding_decl_prop_and_parent(&mut *res.template_type_checker, &inp.bindings[0]);
        assert_eq!(prop, expected);
    }
}

#[test]
fn input_bindings_can_retrieve_a_symbol_for_a_signal_input_binding() {
    let file_name = absolute_from("/main.ts");
    let dir_file = absolute_from("/dir.ts");
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template(
                    "Cmp",
                    r#"<div dir [inputA]="'my input A'" [aliased]="'my inputB'"></div>"#,
                )
                .with_declarations(vec![TestDeclaration::Directive(
                    TestDirective::new("TestDir", Some("[dir]"))
                        .in_file(dir_file.clone())
                        .with_full_input("inputA", "inputA", true, false, None)
                        .with_full_input("inputB", "aliased", true, true, None),
                )]),
            TypeCheckingTarget::new(dir_file).with_source(
                r#"
              import {InputSignal} from '@angular/core';

              export class TestDir {
                inputA: InputSignal<string> = null!;
                inputB: InputSignal<string> = null!;
              }"#,
            ),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let el = &get_ast_elements(&mut *res.template_type_checker, &cmp)[0];

    for (idx, expected) in [(0usize, "inputA"), (1usize, "inputB")] {
        let sym = res
            .template_type_checker
            .get_symbol_of_node(SymbolNode::from(&el.inputs[idx]), &cmp)
            .unwrap();
        let Symbol::InputBinding(inp) = sym else {
            panic!("expected InputBindingSymbol");
        };
        let (prop, _) =
            binding_decl_prop_and_parent(&mut *res.template_type_checker, &inp.bindings[0]);
        assert_eq!(prop, expected);
    }
}

#[test]
fn input_bindings_can_retrieve_a_symbol_for_a_signal_input_with_restricted_access() {
    let file_name = absolute_from("/main.ts");
    let dir_file = absolute_from("/dir.ts");
    let mut dir = TestDirective::new("TestDir", Some("[dir]"))
        .in_file(dir_file.clone())
        .with_full_input("inputA", "inputA", true, false, None);
    dir.restricted_input_fields = vec!["inputA".to_owned()];

    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template(
                    "Cmp",
                    r#"
          @if (true) {
            <div dir [inputA]="'ok'"></div>
          }
        "#,
                )
                .with_declarations(vec![TestDeclaration::Directive(dir)]),
            TypeCheckingTarget::new(dir_file).with_source(
                r#"
                import {InputSignal} from '@angular/core';

                export class TestDir {
                  protected inputA: InputSignal<string> = null!;
                }
              "#,
            ),
        ],
        Some(|c| c.honor_access_modifiers_for_input_bindings = false),
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let nodes = res
        .template_type_checker
        .get_template(&cmp, OptimizeFor::SingleFile)
        .unwrap();
    let r3_ast::Node::IfBlock(if_node) = &nodes[0] else {
        panic!("expected IfBlock");
    };
    let r3_ast::Node::Element(test_el) = &if_node.branches[0].children[0] else {
        panic!("expected Element");
    };
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&test_el.inputs[0]), &cmp)
        .unwrap();
    let Symbol::InputBinding(inp) = sym else {
        panic!("expected InputBindingSymbol");
    };
    let (prop, _) = binding_decl_prop_and_parent(&mut *res.template_type_checker, &inp.bindings[0]);
    assert_eq!(prop, "inputA");
}

#[test]
fn input_bindings_can_retrieve_a_symbol_for_a_readonly_decorator_input_with_restricted_access() {
    let file_name = absolute_from("/main.ts");
    let dir_file = absolute_from("/dir.ts");
    let mut dir = TestDirective::new("TestDir", Some("[dir]"))
        .in_file(dir_file.clone())
        .with_input("inputA", "inputA");
    dir.restricted_input_fields = vec!["inputA".to_owned()];

    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", r#"<div dir [inputA]="'ok'"></div>"#)
                .with_declarations(vec![TestDeclaration::Directive(dir)]),
            TypeCheckingTarget::new(dir_file).with_source(
                r#"
                export class TestDir {
                  // Inferred as the literal type 'static'; the binding must widen it to string.
                  readonly inputA = 'static';
                }
              "#,
            ),
        ],
        Some(|c| c.honor_access_modifiers_for_input_bindings = false),
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let el = &get_ast_elements(&mut *res.template_type_checker, &cmp)[0];
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&el.inputs[0]), &cmp)
        .unwrap();
    let Symbol::InputBinding(inp) = sym else {
        panic!("expected InputBindingSymbol");
    };
    let (prop, _) = binding_decl_prop_and_parent(&mut *res.template_type_checker, &inp.bindings[0]);
    assert_eq!(prop, "inputA");
    assert_eq!(
        binding_type_str(&mut *res.template_type_checker, &inp.bindings[0]),
        "string"
    );
}

#[test]
fn input_bindings_does_not_retrieve_a_symbol_for_an_input_when_undeclared() {
    let file_name = absolute_from("/main.ts");
    let dir_file = absolute_from("/dir.ts");
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", r#"<div dir [inputA]="'my input A'"></div>"#)
                .with_declarations(vec![TestDeclaration::Directive(
                    TestDirective::new("TestDir", Some("[dir]"))
                        .in_file(dir_file.clone())
                        .with_input("inputA", "inputA"),
                )]),
            TypeCheckingTarget::new(dir_file).with_source("export class TestDir {}"),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let el = &get_ast_elements(&mut *res.template_type_checker, &cmp)[0];
    if let Some(Symbol::InputBinding(inp)) = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&el.inputs[0]), &cmp)
    {
        assert!(
            res.template_type_checker
                .get_ts_symbol_of_binding(&inp.bindings[0])
                .is_none()
        );
    }
}

#[test]
fn input_bindings_can_retrieve_a_symbol_for_an_input_of_structural_directive() {
    let file_name = absolute_from("/main.ts");
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", r#"<div *ngFor="let user of users"></div>"#)
                .with_declarations(vec![ng_for_declaration()]),
            ng_for_type_check_target(),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let nodes = res
        .template_type_checker
        .get_template(&cmp, OptimizeFor::SingleFile)
        .unwrap();
    let r3_ast::Node::Template(tpl) = &nodes[0] else {
        panic!("expected Template");
    };
    let ng_for_of = tpl
        .template_attrs
        .iter()
        .find_map(|a| match a {
            r3_ast::TemplateAttr::Bound(b) if b.name == "ngForOf" => Some(b),
            _ => None,
        })
        .unwrap();
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(ng_for_of), &cmp)
        .unwrap();
    let Symbol::InputBinding(inp) = sym else {
        panic!("expected InputBindingSymbol");
    };
    let (prop, _) = binding_decl_prop_and_parent(&mut *res.template_type_checker, &inp.bindings[0]);
    assert_eq!(prop, "ngForOf");
}

#[test]
fn input_bindings_returns_dom_binding_input_binds_only_to_the_dom_element() {
    let file_name = absolute_from("/main.ts");
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", r#"<div [name]="'my input'"></div>"#),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let el = &get_ast_elements(&mut *res.template_type_checker, &cmp)[0];
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&el.inputs[0]), &cmp)
        .unwrap();
    let Symbol::DomBinding(dom_sym) = sym else {
        panic!("expected DomBindingSymbol");
    };
    assert!(matches!(dom_sym.host, DomBindingHostSymbol::Element(_)));
}

#[test]
fn input_bindings_returns_dom_binding_when_directive_members_do_not_match_the_input() {
    let file_name = absolute_from("/main.ts");
    let dir_file = absolute_from("/dir.ts");
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", r#"<div dir [inputA]="'my input A'"></div>"#)
                .with_declarations(vec![TestDeclaration::Directive(
                    TestDirective::new("TestDir", Some("[dir]")).in_file(dir_file.clone()),
                )]),
            TypeCheckingTarget::new(dir_file).with_source("export class TestDir {}"),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let el = &get_ast_elements(&mut *res.template_type_checker, &cmp)[0];
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&el.inputs[0]), &cmp)
        .unwrap();
    let Symbol::DomBinding(dom_sym) = sym else {
        panic!("expected DomBindingSymbol");
    };
    assert!(matches!(dom_sym.host, DomBindingHostSymbol::Element(_)));
}

#[test]
fn input_bindings_can_match_binding_when_there_are_two_directives() {
    let file_name = absolute_from("/main.ts");
    let dir_file = absolute_from("/dir.ts");
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template(
                    "Cmp",
                    r#"<div dir otherDir [inputA]="'my input A'"></div>"#,
                )
                .with_declarations(vec![
                    TestDeclaration::Directive(
                        TestDirective::new("TestDir", Some("[dir]"))
                            .in_file(dir_file.clone())
                            .with_input("inputA", "inputA"),
                    ),
                    TestDeclaration::Directive(
                        TestDirective::new("OtherDir", Some("[otherDir]"))
                            .in_file(dir_file.clone()),
                    ),
                ]),
            TypeCheckingTarget::new(dir_file).with_source(
                r#"
              export class TestDir {inputA!: string;}
              export class OtherDir {}
              "#,
            ),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let el = &get_ast_elements(&mut *res.template_type_checker, &cmp)[0];
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&el.inputs[0]), &cmp)
        .unwrap();
    let Symbol::InputBinding(inp) = sym else {
        panic!("expected InputBindingSymbol");
    };
    let (prop, parent) =
        binding_decl_prop_and_parent(&mut *res.template_type_checker, &inp.bindings[0]);
    assert_eq!(prop, "inputA");
    assert_eq!(parent.as_deref(), Some("TestDir"));
}

#[test]
fn input_bindings_returns_the_first_field_match_when_directive_maps_same_input_to_two_fields() {
    let file_name = absolute_from("/main.ts");
    let dir_file = absolute_from("/dir.ts");
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", r#"<div dir [inputA]="'my input A'"></div>"#)
                .with_declarations(vec![TestDeclaration::Directive(
                    TestDirective::new("TestDir", Some("[dir]"))
                        .in_file(dir_file.clone())
                        .with_input("inputA", "inputA")
                        .with_input("otherInputA", "inputA"),
                )]),
            TypeCheckingTarget::new(dir_file)
                .with_source("export class TestDir {inputA!: string; otherInputA!: string;}"),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let el = &get_ast_elements(&mut *res.template_type_checker, &cmp)[0];
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&el.inputs[0]), &cmp)
        .unwrap();
    let Symbol::InputBinding(inp) = sym else {
        panic!("expected InputBindingSymbol");
    };
    let (prop, parent) =
        binding_decl_prop_and_parent(&mut *res.template_type_checker, &inp.bindings[0]);
    assert_eq!(prop, "otherInputA");
    assert_eq!(parent.as_deref(), Some("TestDir"));
}

#[test]
fn input_bindings_returns_the_all_inputs_when_two_directives_have_the_same_input() {
    let file_name = absolute_from("/main.ts");
    let dir_file = absolute_from("/dir.ts");
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template(
                    "Cmp",
                    r#"<div dir otherDir [inputA]="'my input A'"></div>"#,
                )
                .with_declarations(vec![
                    TestDeclaration::Directive(
                        TestDirective::new("TestDir", Some("[dir]"))
                            .in_file(dir_file.clone())
                            .with_input("inputA", "inputA"),
                    ),
                    TestDeclaration::Directive(
                        TestDirective::new("OtherDir", Some("[otherDir]"))
                            .in_file(dir_file.clone())
                            .with_input("otherDirInputA", "inputA"),
                    ),
                ]),
            TypeCheckingTarget::new(dir_file).with_source(
                r#"
              export class TestDir {inputA!: string;}
              export class OtherDir {otherDirInputA!: string;}
              "#,
            ),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let el = &get_ast_elements(&mut *res.template_type_checker, &cmp)[0];
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&el.inputs[0]), &cmp)
        .unwrap();
    let Symbol::InputBinding(inp) = sym else {
        panic!("expected InputBindingSymbol");
    };
    let mut props = BTreeSet::new();
    let mut parents = BTreeSet::new();
    for b in &inp.bindings {
        let (p, par) = binding_decl_prop_and_parent(&mut *res.template_type_checker, b);
        props.insert(p);
        parents.insert(par.unwrap());
    }
    assert_eq!(
        props,
        BTreeSet::from(["inputA".to_owned(), "otherDirInputA".to_owned()])
    );
    assert_eq!(
        parents,
        BTreeSet::from(["TestDir".to_owned(), "OtherDir".to_owned()])
    );
}

// ============================================================================
// output bindings
// ============================================================================

#[test]
fn output_bindings_should_find_symbol_for_output_binding() {
    let file_name = absolute_from("/main.ts");
    let dir_file = absolute_from("/dir.ts");
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template(
                    "Cmp",
                    r#"<div dir (outputA)="handle($event)" (renamedOutputB)="handle($event)"></div>"#,
                )
                .with_declarations(vec![TestDeclaration::Directive(
                    TestDirective::new("TestDir", Some("[dir]"))
                        .in_file(dir_file.clone())
                        .with_output("outputA", "outputA")
                        .with_output("outputB", "renamedOutputB"),
                )]),
            TypeCheckingTarget::new(dir_file).with_source(
                "import {EventEmitter} from '@angular/core'; export class TestDir {outputA!: EventEmitter<string>; outputB!: EventEmitter<string>}",
            ),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let el = &get_ast_elements(&mut *res.template_type_checker, &cmp)[0];

    for (idx, expected) in [(0usize, "outputA"), (1usize, "outputB")] {
        let sym = res
            .template_type_checker
            .get_symbol_of_node(SymbolNode::from(&el.outputs[idx]), &cmp)
            .unwrap();
        let Symbol::OutputBinding(out) = sym else {
            panic!("expected OutputBindingSymbol");
        };
        let (prop, _) =
            binding_decl_prop_and_parent(&mut *res.template_type_checker, &out.bindings[0]);
        assert_eq!(prop, expected);
    }
}

#[test]
fn output_bindings_should_find_symbol_for_output_binding_when_there_are_multiple_directives() {
    let file_name = absolute_from("/main.ts");
    let dir_file = absolute_from("/dir.ts");
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template(
                    "Cmp",
                    r#"<div dir otherdir (outputA)="handle($event)"></div>"#,
                )
                .with_declarations(vec![
                    TestDeclaration::Directive(
                        TestDirective::new("TestDir", Some("[dir]"))
                            .in_file(dir_file.clone())
                            .with_output("outputA", "outputA"),
                    ),
                    TestDeclaration::Directive(
                        TestDirective::new("OtherDir", Some("[otherdir]"))
                            .in_file(dir_file.clone())
                            .with_output("unusedOutput", "unusedOutput"),
                    ),
                ]),
            TypeCheckingTarget::new(dir_file).with_source(
                r#"
              import {EventEmitter} from '@angular/core';
              export class TestDir {outputA!: EventEmitter<string>;}
              export class OtherDir {unusedOutput!: EventEmitter<string>;}
              "#,
            ),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let el = &get_ast_elements(&mut *res.template_type_checker, &cmp)[0];
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&el.outputs[0]), &cmp)
        .unwrap();
    let Symbol::OutputBinding(out) = sym else {
        panic!("expected OutputBindingSymbol");
    };
    let (prop, parent) =
        binding_decl_prop_and_parent(&mut *res.template_type_checker, &out.bindings[0]);
    assert_eq!(prop, "outputA");
    assert_eq!(parent.as_deref(), Some("TestDir"));
}

#[test]
fn output_bindings_returns_add_event_listener_binding_to_native_element_when_no_match_to_any_directive_output()
{
    let file_name = absolute_from("/main.ts");
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", r#"<div (click)="handle($event)"></div>"#),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let el = &get_ast_elements(&mut *res.template_type_checker, &cmp)[0];
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&el.outputs[0]), &cmp)
        .unwrap();
    let Symbol::OutputBinding(out) = sym else {
        panic!("expected OutputBindingSymbol");
    };
    let ts_sym = res
        .template_type_checker
        .get_ts_symbol_of_binding(&out.bindings[0])
        .unwrap();
    assert_eq!(ts_sym.name(), "addEventListener");

    let ev_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&el.outputs[0].handler), &cmp)
        .unwrap();
    assert_eq!(ev_sym.kind(), SymbolKind::Expression);
}

#[test]
fn output_bindings_still_returns_binding_when_check_type_of_output_events_is_false() {
    let file_name = absolute_from("/main.ts");
    let dir_file = absolute_from("/dir.ts");
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", r#"<div dir (outputA)="handle($event)"></div>"#)
                .with_declarations(vec![TestDeclaration::Directive(
                    TestDirective::new("TestDir", Some("[dir]"))
                        .in_file(dir_file.clone())
                        .with_output("outputA", "outputA"),
                )]),
            TypeCheckingTarget::new(dir_file).with_source(
                "import {EventEmitter} from '@angular/core'; export class TestDir {outputA!: EventEmitter<string>;}",
            ),
        ],
        Some(|c| c.check_type_of_output_events = false),
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let el = &get_ast_elements(&mut *res.template_type_checker, &cmp)[0];
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&el.outputs[0]), &cmp)
        .unwrap();
    let Symbol::OutputBinding(out) = sym else {
        panic!("expected OutputBindingSymbol");
    };
    let (prop, parent) =
        binding_decl_prop_and_parent(&mut *res.template_type_checker, &out.bindings[0]);
    assert_eq!(prop, "outputA");
    assert_eq!(parent.as_deref(), Some("TestDir"));
}

#[test]
fn output_bindings_returns_output_symbol_for_two_way_binding() {
    let file_name = absolute_from("/main.ts");
    let dir_file = absolute_from("/dir.ts");
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", r#"<div dir [(ngModel)]="value"></div>"#)
                .with_source("export class Cmp { value = ''; }")
                .with_declarations(vec![TestDeclaration::Directive(
                    TestDirective::new("TestDir", Some("[dir]"))
                        .in_file(dir_file.clone())
                        .with_input("ngModel", "ngModel")
                        .with_output("ngModelChange", "ngModelChange"),
                )]),
            TypeCheckingTarget::new(dir_file).with_source(
                r#"
                import {EventEmitter} from '@angular/core';
                export class TestDir {
                  ngModel!: string;
                  ngModelChange!: EventEmitter<string>;
                }"#,
            ),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let el = &get_ast_elements(&mut *res.template_type_checker, &cmp)[0];
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&el.outputs[0]), &cmp)
        .unwrap();
    let Symbol::OutputBinding(out) = sym else {
        panic!("expected OutputBindingSymbol");
    };
    let (prop, parent) =
        binding_decl_prop_and_parent(&mut *res.template_type_checker, &out.bindings[0]);
    assert_eq!(prop, "ngModelChange");
    assert_eq!(parent.as_deref(), Some("TestDir"));
}

// ============================================================================
// for elements
// ============================================================================

#[test]
fn for_elements_that_are_components_with_no_inputs() {
    let file_name = absolute_from("/main.ts");
    let dir_file = absolute_from("/dir.ts");
    let mut child_dir =
        TestDirective::new("ChildComponent", Some("child-component")).in_file(dir_file.clone());
    child_dir.is_component = true;

    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", "<child-component></child-component>")
                .with_declarations(vec![TestDeclaration::Directive(child_dir)]),
            TypeCheckingTarget::new(dir_file)
                .with_source("export class ChildComponent {}")
                .with_template("ChildComponent", ""),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let el = &get_ast_elements(&mut *res.template_type_checker, &cmp)[0];
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(el), &cmp)
        .unwrap();
    let Symbol::Element(el_sym) = sym else {
        panic!("expected ElementSymbol");
    };
    assert_eq!(el_sym.directives.len(), 1);
    assert!(el_sym.directives[0].is_component);
    assert_eq!(
        type_str(
            &mut *res.template_type_checker,
            &Symbol::Directive(el_sym.directives[0].clone())
        ),
        "ChildComponent"
    );
}

#[test]
fn for_elements_element_with_directive_matches() {
    let file_name = absolute_from("/main.ts");
    let dir_file = absolute_from("/dir.ts");
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", "<div dir dir2></div>")
                .with_declarations(vec![
                    TestDeclaration::Directive(
                        TestDirective::new("TestDir", Some("[dir]")).in_file(dir_file.clone()),
                    ),
                    TestDeclaration::Directive(
                        TestDirective::new("TestDir2", Some("[dir2]")).in_file(dir_file.clone()),
                    ),
                    TestDeclaration::Directive(
                        TestDirective::new("TestDirAllDivs", Some("div"))
                            .in_file(dir_file.clone()),
                    ),
                ]),
            TypeCheckingTarget::new(dir_file).with_source(
                r#"
              export class TestDir {}
              export class TestDirModule {}
              export class TestDir2 {}
              export class TestDir2Module {}
              export class TestDirAllDivs {}
            "#,
            ),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let el = &get_ast_elements(&mut *res.template_type_checker, &cmp)[0];
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(el), &cmp)
        .unwrap();
    let Symbol::Element(el_sym) = sym else {
        panic!("expected ElementSymbol");
    };
    assert_eq!(el_sym.directives.len(), 3);

    let mut actual_dirs: Vec<String> = el_sym
        .directives
        .iter()
        .map(|d| {
            type_str(
                &mut *res.template_type_checker,
                &Symbol::Directive(d.clone()),
            )
        })
        .collect();
    actual_dirs.sort();
    assert_eq!(actual_dirs, vec!["TestDir", "TestDir2", "TestDirAllDivs"]);

    let mut actual_selectors: Vec<Option<String>> =
        el_sym.directives.iter().map(|d| d.selector.clone()).collect();
    actual_selectors.sort();
    let mut expected_selectors = vec![
        Some("[dir]".to_owned()),
        Some("[dir2]".to_owned()),
        Some("div".to_owned()),
    ];
    expected_selectors.sort();
    assert_eq!(actual_selectors, expected_selectors);

    let actual_modules: BTreeSet<Option<String>> = el_sym
        .directives
        .iter()
        .map(|d| d.ng_module.as_ref().map(|m| m.name.clone()))
        .collect();
    let expected_modules: BTreeSet<Option<String>> = BTreeSet::from([
        None,
        Some("TestDirModule".to_owned()),
        Some("TestDir2Module".to_owned()),
    ]);
    assert_eq!(actual_modules, expected_modules);
}

// ============================================================================
// let declarations
// ============================================================================

fn setup_let_declarations() -> (SetupResult, ClassDeclaration, Vec<r3_ast::Node>) {
    let file_name = absolute_from("/main.ts");
    let dir_file = absolute_from("/dir.ts");
    let template_str = r#"
          @let message = 'The value is ' + value;
          <div [dir]="message"></div>
        "#;
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", template_str)
                .with_source("export class Cmp { value = 1; }")
                .with_declarations(vec![TestDeclaration::Directive(
                    TestDirective::new("TestDir", Some("[dir]"))
                        .in_file(dir_file.clone())
                        .export_as(vec!["dir"])
                        .with_input("dir", "dir"),
                )]),
            TypeCheckingTarget::new(dir_file).with_source("export class TestDir {dir: any;}"),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let ast = res
        .template_type_checker
        .get_template(&cmp, OptimizeFor::SingleFile)
        .unwrap();
    (res, cmp, ast)
}

#[test]
fn let_declarations_should_get_symbol_of_a_let_declaration_at_the_declaration_location() {
    let (mut res, cmp, ast) = setup_let_declarations();
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&ast[0]), &cmp)
        .unwrap();
    assert_eq!(sym.kind(), SymbolKind::LetDeclaration);
    assert_eq!(type_str(&mut *res.template_type_checker, &sym), "string");
    let Symbol::LetDeclaration(l) = sym else {
        unreachable!()
    };
    assert_eq!(l.declaration.name, "message");
}

#[test]
fn let_declarations_should_get_symbol_of_a_let_declaration_at_a_usage_site() {
    let (mut res, cmp, ast) = setup_let_declarations();
    let r3_ast::Node::Element(el) = &ast[1] else {
        panic!("expected Element");
    };
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&el.inputs[0].value), &cmp)
        .unwrap();
    assert_eq!(sym.kind(), SymbolKind::LetDeclaration);
    assert_eq!(type_str(&mut *res.template_type_checker, &sym), "string");
    let Symbol::LetDeclaration(l) = sym else {
        unreachable!()
    };
    assert_eq!(l.declaration.name, "message");
    let mapping = res
        .template_type_checker
        .get_source_mapping_at_tcb_location(&l.local_var_location)
        .unwrap();
    assert_eq!(mapping.span.to_string(), "message");
}

// ============================================================================
// Misc, Inline TCBs, Nested Classes & Host Directives
// ============================================================================

#[test]
fn should_get_symbol_for_a_selector_attribute_when_there_are_multiple_directives() {
    let file_name = absolute_from("/main.ts");
    let list_file = absolute_from("/list.ts");
    let router_file = absolute_from("/router.ts");
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", r#"<a mat-list-item routerLink="path"></a>"#)
                .with_declarations(vec![
                    TestDeclaration::Directive(
                        TestDirective::new("MatListItem", Some("[mat-list-item]"))
                            .in_file(list_file.clone()),
                    ),
                    TestDeclaration::Directive(
                        TestDirective::new("RouterLink", Some("[routerLink]"))
                            .in_file(router_file.clone())
                            .with_input("routerLink", "routerLink"),
                    ),
                ]),
            TypeCheckingTarget::new(list_file).with_source("export class MatListItem {}"),
            TypeCheckingTarget::new(router_file)
                .with_source("export class RouterLink { routerLink!: string; }"),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let el = &get_ast_elements(&mut *res.template_type_checker, &cmp)[0];
    let attr = el
        .attributes
        .iter()
        .find(|a| a.name == "mat-list-item")
        .unwrap();
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(attr), &cmp)
        .unwrap();
    let Symbol::DomBinding(dom_sym) = sym else {
        panic!("expected DomBindingSymbol");
    };
    let DomBindingHostSymbol::Element(el_sym) = dom_sym.host else {
        panic!("expected Element host");
    };
    assert!(el_sym.directives.iter().any(|d| d.r#ref.name == "MatListItem"));
}

#[test]
fn elements_with_generic_directives() {
    let file_name = absolute_from("/main.ts");
    let dir_file = absolute_from("/dir.ts");
    let mut generic_dir =
        TestDirective::new("GenericDir", Some("[genericDir]")).in_file(dir_file.clone());
    generic_dir.is_generic = true;

    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", "<div genericDir></div>")
                .with_declarations(vec![TestDeclaration::Directive(generic_dir)]),
            TypeCheckingTarget::new(dir_file).with_source("export class GenericDir<T>{}"),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let el = &get_ast_elements(&mut *res.template_type_checker, &cmp)[0];
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(el), &cmp)
        .unwrap();
    let Symbol::Element(el_sym) = sym else {
        panic!("expected ElementSymbol");
    };
    assert_eq!(el_sym.directives.len(), 1);
    let actual: Vec<String> = el_sym
        .directives
        .iter()
        .map(|d| {
            type_str(
                &mut *res.template_type_checker,
                &Symbol::Directive(d.clone()),
            )
        })
        .collect();
    assert_eq!(actual, vec!["GenericDir<any>"]);
}

#[test]
fn has_correct_tcb_location_for_components_with_inline_tcbs() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let mut cfg = all_enabled_config();
    cfg.enable_template_type_checker = true;
    let mut res = base_test_setup(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", "<div></div>")
                .with_source("class Cmp {}"),
        ],
        SetupOverrides {
            inlining: Some(true),
            config: Some(cfg),
            ..SetupOverrides::default()
        },
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let nodes = res
        .template_type_checker
        .get_template(&cmp, OptimizeFor::SingleFile)
        .unwrap();
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&nodes[0]), &cmp)
        .unwrap();
    let Symbol::Element(el_sym) = sym else {
        panic!("expected ElementSymbol");
    };
    assert_eq!(el_sym.tcb_location.tcb_path.as_str(), sf.file_name());
    assert!(!el_sym.tcb_location.is_shim_file);
}

#[test]
fn finds_the_directive_when_relying_on_inline_tcb() {
    init_fs();
    let file_name = absolute_from("/main.ts");
    let mut res = base_test_setup(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("TestCmp", r#"<div *foo="exp"></div>"#)
                .with_template("BarCmp", "")
                .with_source(
                    r#"
          /* Declare a non-exported component to force using an inline TCB */
          class BarCmp{}

          export class TestCmp {}
          export class Foo {}
        "#,
                )
                .with_declarations(vec![
                    TestDeclaration::Directive(TestDirective::new("Foo", Some("[foo]"))),
                    TestDeclaration::Directive(TestDirective::new("TestCmp", Some("[test-cmp]"))),
                    TestDeclaration::Directive(TestDirective::new("BarCmp", Some("[bar-cmp]"))),
                ]),
        ],
        SetupOverrides::default(),
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let test_cmp = get_class(sf, "TestCmp");
    let nodes = res
        .template_type_checker
        .get_template(&test_cmp, OptimizeFor::SingleFile)
        .unwrap();
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&nodes[0]), &test_cmp)
        .unwrap();
    let Symbol::Template(tpl_sym) = sym else {
        panic!("expected TemplateSymbol");
    };
    assert_eq!(tpl_sym.directives.len(), 1);
    assert_eq!(tpl_sym.directives[0].selector.as_deref(), Some("[foo]"));
}

#[test]
fn finds_the_right_directive_when_relying_on_inline_tcb_and_having_multiple_classes_with_the_same_name_in_the_scope()
{
    init_fs();
    let file_name = absolute_from("/main.ts");
    let mut res = base_test_setup(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("TestCmp", r#"<div *foo="exp"></div>"#)
                .with_template("BarCmp", "")
                .with_source(
                    r#"
          class BarCmp{}

          export class Foo {}
          export class TestCmp {
            foo() {
              // The test should not match this class
              class Foo {
                ThisIsNotTheClassYoureLookingFor = true;
              }
              return Foo;
            }
          }
        "#,
                )
                .with_declarations(vec![
                    TestDeclaration::Directive(TestDirective::new("Foo", Some("[foo]"))),
                    TestDeclaration::Directive(TestDirective::new("TestCmp", Some("[test-cmp]"))),
                    TestDeclaration::Directive(TestDirective::new("BarCmp", Some("[bar-cmp]"))),
                ]),
        ],
        SetupOverrides::default(),
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let test_cmp = get_class(sf, "TestCmp");
    let nodes = res
        .template_type_checker
        .get_template(&test_cmp, OptimizeFor::SingleFile)
        .unwrap();
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&nodes[0]), &test_cmp)
        .unwrap();
    let Symbol::Template(tpl_sym) = sym else {
        panic!("expected TemplateSymbol");
    };
    assert_eq!(tpl_sym.directives.len(), 1);
    assert_eq!(tpl_sym.directives[0].selector.as_deref(), Some("[foo]"));
}

#[test]
fn has_correct_tcb_location_for_components_with_tcbs_in_a_type_checking_shim_file() {
    let file_name = absolute_from("/main.ts");
    let mut res = setup_symbol_test(
        vec![TypeCheckingTarget::new(file_name.clone()).with_template("Cmp", "<div></div>")],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let nodes = res
        .template_type_checker
        .get_template(&cmp, OptimizeFor::SingleFile)
        .unwrap();
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&nodes[0]), &cmp)
        .unwrap();
    let Symbol::Element(el_sym) = sym else {
        panic!("expected ElementSymbol");
    };
    assert_ne!(el_sym.tcb_location.tcb_path.as_str(), sf.file_name());
    assert!(el_sym.tcb_location.is_shim_file);
}

#[test]
fn find_the_directive_when_the_class_is_nested_in_a_function() {
    let (mut compiler, sf) = create_ng_compiler_for_file(
        r#"
        import {Component, Directive} from '@angular/core';

        @Directive({ selector: '[foo]' })
        export class FooDir {}

        export function foo() {
          @Component({
            imports: [FooDir],
            template: '<div *foo></div>',
          })
          class MyCmp {}
        }
      "#,
    );
    let my_cmp_node = find_node_in_file(sf, |node| {
        is_class_declaration(node) && node.name().is_some_and(|n| n.text() == "MyCmp")
    })
    .unwrap();
    let my_cmp = ClassDeclaration::try_from_node(my_cmp_node).unwrap();

    let ttc = compiler.get_template_type_checker();
    let nodes = ttc.get_template(&my_cmp, OptimizeFor::SingleFile).unwrap();
    let sym = ttc
        .get_symbol_of_node(SymbolNode::from(&nodes[0]), &my_cmp)
        .unwrap();
    let Symbol::Template(tpl_sym) = sym else {
        panic!("expected TemplateSymbol");
    };
    assert_eq!(tpl_sym.directives.len(), 1);
    assert_eq!(tpl_sym.directives[0].selector.as_deref(), Some("[foo]"));
}

#[test]
fn find_the_directive_when_the_class_is_nested_in_a_function_and_has_other_potential_candidates() {
    let (mut compiler, sf) = create_ng_compiler_for_file(
        r#"
        import {Component, Directive} from '@angular/core';

        if(true) {
          @Directive({ selector: '[foo]' })
          export class FooDir {}

          export function foo() {
            @Component({
              imports: [FooDir],
              template: '<div *foo></div>',
            })
            class MyCmp {}
          }
        }

        if(true) {
          @Directive({ selector: '[foo]' })
          export class FooDir {
            /* we should not match this directive */
          }
        }
      "#,
    );
    let my_cmp_node = find_node_in_file(sf, |node| {
        is_class_declaration(node) && node.name().is_some_and(|n| n.text() == "MyCmp")
    })
    .unwrap();
    let my_cmp = ClassDeclaration::try_from_node(my_cmp_node).unwrap();

    let ttc = compiler.get_template_type_checker();
    let nodes = ttc.get_template(&my_cmp, OptimizeFor::SingleFile).unwrap();
    let sym = ttc
        .get_symbol_of_node(SymbolNode::from(&nodes[0]), &my_cmp)
        .unwrap();
    let Symbol::Template(tpl_sym) = sym else {
        panic!("expected TemplateSymbol");
    };
    assert_eq!(tpl_sym.directives.len(), 1);
    assert_eq!(tpl_sym.directives[0].selector.as_deref(), Some("[foo]"));
}

#[test]
fn find_the_directive_when_it_is_nested_inside_a_class_of_the_same_name() {
    let (mut compiler, sf) = create_ng_compiler_for_file(
        r#"
        import {Component, Directive} from '@angular/core';

        /* We name this class with the same name as the directive */
        class FooDir {
          foo() {
            @Directive({ selector: '[foo]' })
            export class FooDir {}

            @Component({
              imports: [FooDir],
              template: '<div *foo></div>',
            })
            class MyCmp {}
          }
        }
      "#,
    );
    let my_cmp_node = find_node_in_file(sf, |node| {
        is_class_declaration(node) && node.name().is_some_and(|n| n.text() == "MyCmp")
    })
    .unwrap();
    let my_cmp = ClassDeclaration::try_from_node(my_cmp_node).unwrap();

    let ttc = compiler.get_template_type_checker();
    let nodes = ttc.get_template(&my_cmp, OptimizeFor::SingleFile).unwrap();
    let sym = ttc
        .get_symbol_of_node(SymbolNode::from(&nodes[0]), &my_cmp)
        .unwrap();
    let Symbol::Template(tpl_sym) = sym else {
        panic!("expected TemplateSymbol");
    };
    assert_eq!(tpl_sym.directives.len(), 1);
    assert_eq!(tpl_sym.directives[0].selector.as_deref(), Some("[foo]"));
}

#[test]
fn should_return_the_correct_amount_of_directives_when_a_host_directive_with_a_selector_is_applied()
{
    let file_name = absolute_from("/main.ts");
    let dep_file = absolute_from("/dep.ts");
    let dep_host_file = absolute_from("/dep-host.ts");
    let dep_inner_host_file = absolute_from("/dep-inner-host.ts");

    let mut dep_inner_host = TestDirective::new("DepInnerHost", Some("dep-inner-host"))
        .in_file(dep_inner_host_file.clone());
    dep_inner_host.is_standalone = true;

    let mut dep_host =
        TestDirective::new("DepHost", Some("dep-host")).in_file(dep_host_file.clone());
    dep_host.is_standalone = true;
    dep_host.host_directives = Some(vec![TestHostDirective {
        directive: dep_inner_host,
        inputs: Vec::new(),
        outputs: Vec::new(),
    }]);

    let mut dep = TestDirective::new("Dep", Some("dep")).in_file(dep_file.clone());
    dep.is_standalone = true;
    dep.is_component = true;
    dep.host_directives = Some(vec![TestHostDirective {
        directive: dep_host,
        inputs: Vec::new(),
        outputs: Vec::new(),
    }]);

    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", "<dep/>")
                .with_declarations(vec![TestDeclaration::Directive(dep)]),
            TypeCheckingTarget::new(dep_file).with_source("export class Dep {}"),
            TypeCheckingTarget::new(dep_host_file).with_source("export class DepHost {}"),
            TypeCheckingTarget::new(dep_inner_host_file)
                .with_source("export class DepInnerHost {}"),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let el = &get_ast_elements(&mut *res.template_type_checker, &cmp)[0];
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(el), &cmp)
        .unwrap();
    let Symbol::Element(el_sym) = sym else {
        panic!("expected ElementSymbol");
    };
    let mut actual: Vec<(String, MatchSource)> = el_sym
        .directives
        .iter()
        .map(|d| (d.r#ref.name.clone(), d.match_source))
        .collect();
    actual.sort_by(|a, b| a.0.cmp(&b.0));

    let mut expected = vec![
        ("Dep".to_owned(), MatchSource::Selector),
        ("DepHost".to_owned(), MatchSource::HostDirective),
        ("DepInnerHost".to_owned(), MatchSource::HostDirective),
    ];
    expected.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(actual, expected);
}

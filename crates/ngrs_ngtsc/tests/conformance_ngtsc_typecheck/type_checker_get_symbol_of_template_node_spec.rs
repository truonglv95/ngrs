// 1:1 conformance tests for `@angular/compiler-cli/src/ngtsc/typecheck/test/type_checker__get_symbol_of_template_node_spec.ts`.

use std::collections::BTreeSet;

use ngrs_compiler::expression_parser::ast::{AST, BindingPipe};
use ngrs_compiler::render3::r3_ast;
use ngrs_compiler::render3::view::t2_api::MatchSource;
use ngrs_compiler::render3::view::template::ParseTemplateOptions;
use ngrs_compiler::typecheck::api::TypeCheckingConfig;
use ngrs_ngtsc::file_system::{AbsoluteFsPath, absolute_from as raw_absolute_from};
use ngrs_ngtsc::reflection::ClassDeclaration;
use ngrs_ngtsc::typecheck::api::{
    BindingSymbol, DomBindingHostSymbol, OptimizeFor, ReferenceSymbol, ReferenceSymbolTarget,
    Symbol, SymbolKind, SymbolNode, SymbolReference, TemplateTypeChecker,
};
use ngrs_ngtsc::typecheck::find_node_in_file;
use ngrs_ngtsc::util::node_start;
use pretty_assertions::assert_eq;
use tsrs_ast::{Node, get_source_file_of_node, is_class_declaration};
use tsrs_compiler::{Context as TsCompilerContext, Program};
use tsrs_core::P;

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

fn only_ast_templates(nodes: &[r3_ast::Node]) -> Vec<r3_ast::Template> {
    nodes
        .iter()
        .filter_map(|n| match n {
            r3_ast::Node::Template(tpl) => Some(tpl.clone()),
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

fn get_ast_templates(
    ttc: &mut dyn TemplateTypeChecker,
    cmp: &ClassDeclaration,
) -> Vec<r3_ast::Template> {
    let nodes = ttc
        .get_template(cmp, OptimizeFor::SingleFile)
        .expect("template nodes");
    only_ast_templates(&nodes)
}

fn type_str(ttc: &mut dyn TemplateTypeChecker, sym: &Symbol) -> String {
    let ty = ttc.get_type_of_symbol(sym).expect("expected TsType");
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

fn node_full_text(node: P<Node>) -> String {
    let sf = get_source_file_of_node(node).expect("source file of node");
    let start = node_start(node, Some(sf)).expect("node start") as usize;
    let end = node.end().source_offset().expect("node end") as usize;
    sf.text()[start..end].to_owned()
}

fn assert_target_class_name(program: &Program, sym_ref: &SymbolReference, expected_name: &str) {
    let sf = program
        .get_source_file(&sym_ref.file_path)
        .expect("target source file");
    let class_decl = find_node_in_file(sf, |n| {
        let Some(pos) = n.pos().source_offset() else {
            return false;
        };
        let Some(end) = n.end().source_offset() else {
            return false;
        };
        is_class_declaration(n) && pos <= sym_ref.position && sym_ref.position < end
    })
    .expect("expected ClassDeclaration at SymbolReference");
    let actual_name = class_decl.name().expect("class name").text();
    assert_eq!(actual_name, expected_name);
}

#[test]
fn should_get_a_symbol_for_regular_attributes() {
    let file_name = absolute_from("/main.ts");
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", r#"<div id="helloWorld"></div>"#)
                .with_source("export class Cmp {}"),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let elements = get_ast_elements(&mut *res.template_type_checker, &cmp);
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&elements[0].attributes[0]), &cmp)
        .unwrap();
    let Symbol::DomBinding(dom_sym) = sym else {
        panic!("expected DomBindingSymbol, got {sym:?}");
    };
    assert!(matches!(dom_sym.host, DomBindingHostSymbol::Element(_)));
}

fn text_attribute_directive_targets() -> Vec<TypeCheckingTarget> {
    let file_name = absolute_from("/main.ts");
    let dir_file = absolute_from("/dir.ts");
    vec![
        TypeCheckingTarget::new(file_name)
            .with_template("Cmp", r#"<div name="helloWorld"></div>"#)
            .with_declarations(vec![TestDeclaration::Directive(
                TestDirective::new("NameDiv", Some("div[name]"))
                    .in_file(dir_file.clone())
                    .with_input("name", "name"),
            )]),
        TypeCheckingTarget::new(dir_file).with_source("export class NameDiv {name!: string;}"),
    ]
}

#[test]
fn should_get_a_symbol_for_text_attributes_corresponding_with_a_directive_input_check_type_of_attributes_true()
{
    let file_name = absolute_from("/main.ts");
    let mut res = setup_symbol_test(
        text_attribute_directive_targets(),
        Some(|c| c.check_type_of_attributes = true),
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let elements = get_ast_elements(&mut *res.template_type_checker, &cmp);
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&elements[0].attributes[0]), &cmp)
        .unwrap();
    let Symbol::InputBinding(inp_sym) = sym else {
        panic!("expected InputBindingSymbol, got {sym:?}");
    };
    let ts_sym = res
        .template_type_checker
        .get_ts_symbol_of_binding(&inp_sym.bindings[0])
        .unwrap();
    let decl = ts_sym.declarations()[0];
    assert_eq!(decl.name().unwrap().text(), "name");

    let mapping = res
        .template_type_checker
        .get_source_mapping_at_tcb_location(&inp_sym.bindings[0].tcb_location)
        .unwrap();
    assert_eq!(mapping.span.to_string(), "name");
}

#[test]
fn should_get_a_symbol_for_text_attributes_corresponding_with_a_directive_input_check_type_of_attributes_false()
{
    let file_name = absolute_from("/main.ts");
    let mut res = setup_symbol_test(
        text_attribute_directive_targets(),
        Some(|c| c.check_type_of_attributes = false),
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let elements = get_ast_elements(&mut *res.template_type_checker, &cmp);
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&elements[0].attributes[0]), &cmp)
        .unwrap();
    let Symbol::InputBinding(inp_sym) = sym else {
        panic!("expected InputBindingSymbol, got {sym:?}");
    };
    let ts_sym = res
        .template_type_checker
        .get_ts_symbol_of_binding(&inp_sym.bindings[0])
        .unwrap();
    let decl = ts_sym.declarations()[0];
    assert_eq!(decl.name().unwrap().text(), "name");
}

// ============================================================================
// templates -> ng-templates
// ============================================================================

fn setup_ng_templates() -> (SetupResult, ClassDeclaration, r3_ast::Template) {
    let file_name = absolute_from("/main.ts");
    let dir_file = absolute_from("/dir.ts");
    let template_str = r#"
              <ng-template dir #ref0 #ref1="dir" let-contextFoo="bar">
                <div [input0]="contextFoo" [input1]="ref0" [input2]="ref1"></div>
              </ng-template>"#;
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", template_str)
                .with_source("export class Cmp { }")
                .with_declarations(vec![TestDeclaration::Directive(
                    TestDirective::new("TestDir", Some("[dir]"))
                        .in_file(dir_file.clone())
                        .export_as(vec!["dir"]),
                )]),
            TypeCheckingTarget::new(dir_file).with_source("export class TestDir {}"),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let tpl = get_ast_templates(&mut *res.template_type_checker, &cmp)[0].clone();
    (res, cmp, tpl)
}

fn assert_directive_reference(
    res: &mut SetupResult,
    ref_sym: &ReferenceSymbol,
    full_sym: &Symbol,
) {
    assert_eq!(type_str(&mut *res.template_type_checker, full_sym), "TestDir");
    let ReferenceSymbolTarget::Directive(sym_ref) = &ref_sym.target else {
        panic!("expected Directive target");
    };
    assert!(sym_ref.file_path.contains("dir.ts"));
    assert_target_class_name(res.program, sym_ref, "TestDir");
    assert_eq!(ref_sym.declaration.name, "ref1");
}

fn assert_template_reference(
    res: &mut SetupResult,
    ref_sym: &ReferenceSymbol,
    full_sym: &Symbol,
) {
    assert_eq!(
        type_str(&mut *res.template_type_checker, full_sym),
        "TemplateRef<any>"
    );
    let ReferenceSymbolTarget::Template(tpl_target) = &ref_sym.target else {
        panic!("expected Template target");
    };
    assert_eq!(tpl_target.tag_name.as_deref(), Some("ng-template"));
    assert_eq!(ref_sym.declaration.name, "ref0");
}

#[test]
fn ng_templates_should_get_symbol_for_variables_at_the_declaration() {
    let (mut res, cmp, tpl) = setup_ng_templates();
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&tpl.variables[0]), &cmp)
        .unwrap();
    assert_eq!(sym.kind(), SymbolKind::Variable);
    assert_eq!(type_str(&mut *res.template_type_checker, &sym), "any");
    let Symbol::Variable(var_sym) = sym else {
        unreachable!()
    };
    assert_eq!(var_sym.declaration.name, "contextFoo");
}

#[test]
fn ng_templates_should_get_symbol_for_variables_when_used() {
    let (mut res, cmp, tpl) = setup_ng_templates();
    let r3_ast::Node::Element(div_el) = &tpl.children[0] else {
        panic!("expected Element child");
    };
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&div_el.inputs[0].value), &cmp)
        .unwrap();
    assert_eq!(sym.kind(), SymbolKind::Variable);
    assert_eq!(type_str(&mut *res.template_type_checker, &sym), "any");
    let Symbol::Variable(var_sym) = sym else {
        unreachable!()
    };
    assert_eq!(var_sym.declaration.name, "contextFoo");
    let local_var_mapping = res
        .template_type_checker
        .get_source_mapping_at_tcb_location(&var_sym.local_var_location)
        .unwrap();
    assert_eq!(local_var_mapping.span.to_string(), "contextFoo");
}

#[test]
fn ng_templates_should_get_a_symbol_for_local_ref_which_refers_to_a_directive() {
    let (mut res, cmp, tpl) = setup_ng_templates();
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&tpl.references[1]), &cmp)
        .unwrap();
    assert_eq!(sym.kind(), SymbolKind::Reference);
    assert_eq!(ts_sym_name(&mut *res.template_type_checker, &sym), "TestDir");
    let Symbol::Reference(ref_sym) = sym.clone() else {
        unreachable!()
    };
    assert_directive_reference(&mut res, &ref_sym, &sym);
}

#[test]
fn ng_templates_should_get_a_symbol_for_usage_local_ref_which_refers_to_a_directive() {
    let (mut res, cmp, tpl) = setup_ng_templates();
    let r3_ast::Node::Element(div_el) = &tpl.children[0] else {
        panic!("expected Element child");
    };
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&div_el.inputs[2].value), &cmp)
        .unwrap();
    assert_eq!(sym.kind(), SymbolKind::Reference);
    assert_eq!(ts_sym_name(&mut *res.template_type_checker, &sym), "TestDir");
    let Symbol::Reference(ref_sym) = sym.clone() else {
        unreachable!()
    };
    assert_directive_reference(&mut res, &ref_sym, &sym);

    let local_var_mapping = res
        .template_type_checker
        .get_source_mapping_at_tcb_location(&ref_sym.reference_var_location)
        .unwrap();
    assert_eq!(local_var_mapping.span.to_string(), "ref1");
}

#[test]
fn ng_templates_should_get_a_symbol_for_local_ref_which_refers_to_the_template() {
    let (mut res, cmp, tpl) = setup_ng_templates();
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&tpl.references[0]), &cmp)
        .unwrap();
    assert_eq!(sym.kind(), SymbolKind::Reference);
    let Symbol::Reference(ref_sym) = sym.clone() else {
        unreachable!()
    };
    assert_template_reference(&mut res, &ref_sym, &sym);
}

#[test]
fn ng_templates_should_get_a_symbol_for_usage_local_ref_which_refers_to_a_template() {
    let (mut res, cmp, tpl) = setup_ng_templates();
    let r3_ast::Node::Element(div_el) = &tpl.children[0] else {
        panic!("expected Element child");
    };
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&div_el.inputs[1].value), &cmp)
        .unwrap();
    assert_eq!(sym.kind(), SymbolKind::Reference);
    let Symbol::Reference(ref_sym) = sym.clone() else {
        unreachable!()
    };
    assert_template_reference(&mut res, &ref_sym, &sym);
}

#[test]
fn ng_templates_should_get_symbol_for_the_template_itself() {
    let (mut res, cmp, tpl) = setup_ng_templates();
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&tpl), &cmp)
        .unwrap();
    let Symbol::Template(tpl_sym) = sym else {
        panic!("expected TemplateSymbol");
    };
    assert_eq!(tpl_sym.directives.len(), 1);
    let dir_sym = Symbol::Directive(tpl_sym.directives[0].clone());
    assert_eq!(ts_sym_name(&mut *res.template_type_checker, &dir_sym), "TestDir");
}

// ============================================================================
// templates -> structural directives
// ============================================================================

fn setup_structural_directives() -> (SetupResult, ClassDeclaration, r3_ast::Template) {
    let file_name = absolute_from("/main.ts");
    let dir_file = absolute_from("/dir.ts");
    let template_str = r#"
              <div *ngFor="let user of users; let i = index;" dir>
                {{user.name}} {{user.streetNumber}}
                <div [tabIndex]="i"></div>
              </div>"#;
    let source = r#"
            export interface User {
              name: string;
              streetNumber: number;
            }
            export class Cmp { users: User[]; }
            "#;
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", template_str)
                .with_source(source)
                .with_declarations(vec![
                    ng_for_declaration(),
                    TestDeclaration::Directive(
                        TestDirective::new("TestDir", Some("[dir]"))
                            .in_file(dir_file.clone())
                            .with_input("name", "name"),
                    ),
                ]),
            ng_for_type_check_target(),
            TypeCheckingTarget::new(dir_file).with_source("export class TestDir {name:string}"),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let tpl = get_ast_templates(&mut *res.template_type_checker, &cmp)[0].clone();
    (res, cmp, tpl)
}

fn expect_structural_user_symbol(
    res: &mut SetupResult,
    user_sym: &Symbol,
    expected_var: &r3_ast::Variable,
) {
    let Symbol::Variable(v) = user_sym else {
        panic!("expected VariableSymbol, got {user_sym:?}");
    };
    let ts_sym = res
        .template_type_checker
        .get_ts_symbol_of_symbol(user_sym)
        .unwrap();
    assert!(ts_sym.name().contains("$implicit"));
    let parent_text = node_full_text(ts_sym.declarations()[0].parent().unwrap());
    assert!(parent_text.contains("NgForOfContext"));
    assert_eq!(type_str(&mut *res.template_type_checker, user_sym), "User");
    assert_eq!(&v.declaration, expected_var);
}

fn expect_structural_index_symbol(
    res: &mut SetupResult,
    idx_sym: &Symbol,
    expected_var: &r3_ast::Variable,
) {
    let Symbol::Variable(v) = idx_sym else {
        panic!("expected VariableSymbol, got {idx_sym:?}");
    };
    let ts_sym = res
        .template_type_checker
        .get_ts_symbol_of_symbol(idx_sym)
        .unwrap();
    assert!(ts_sym.name().contains("index"));
    let parent_text = node_full_text(ts_sym.declarations()[0].parent().unwrap());
    assert!(parent_text.contains("NgForOfContext"));
    assert_eq!(type_str(&mut *res.template_type_checker, idx_sym), "number");
    assert_eq!(&v.declaration, expected_var);
}

#[test]
fn structural_directives_should_retrieve_a_symbol_for_a_directive_on_a_microsyntax_template() {
    let (mut res, cmp, tpl) = setup_structural_directives();
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&tpl), &cmp)
        .unwrap();
    let Symbol::Template(tpl_sym) = sym else {
        panic!("expected TemplateSymbol");
    };
    let test_dir = tpl_sym
        .directives
        .iter()
        .find(|d| d.selector.as_deref() == Some("[dir]"))
        .expect("expected [dir] directive");
    assert_eq!(
        ts_sym_name(
            &mut *res.template_type_checker,
            &Symbol::Directive(test_dir.clone())
        ),
        "TestDir"
    );
}

#[test]
fn structural_directives_should_retrieve_a_symbol_for_an_expression_inside_structural_binding() {
    let (mut res, cmp, tpl) = setup_structural_directives();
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
        .get_symbol_of_node(SymbolNode::from(&ng_for_of.value), &cmp)
        .unwrap();
    assert_eq!(sym.kind(), SymbolKind::Expression);
    assert_eq!(ts_sym_name(&mut *res.template_type_checker, &sym), "users");
    let ty = type_str(&mut *res.template_type_checker, &sym);
    assert!(ty == "Array<User>" || ty == "User[]", "unexpected type: {ty}");
}

#[test]
fn structural_directives_should_retrieve_a_symbol_for_property_reads_of_implicit_variable_inside_structural_binding()
{
    let (mut res, cmp, tpl) = setup_structural_directives();
    let r3_ast::Node::Element(outer_div) = &tpl.children[0] else {
        panic!("expected Element");
    };
    let r3_ast::Node::BoundText(bound_text) = &outer_div.children[0] else {
        panic!("expected BoundText");
    };
    let AST::Interpolation(interp) = &bound_text.value.ast else {
        panic!("expected Interpolation");
    };
    let AST::PropertyRead(name_prop) = &interp.expressions[0] else {
        panic!("expected PropertyRead");
    };
    let AST::PropertyRead(street_prop) = &interp.expressions[1] else {
        panic!("expected PropertyRead");
    };

    let name_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::Ast(interp.expressions[0].clone()), &cmp)
        .unwrap();
    assert_eq!(name_sym.kind(), SymbolKind::Expression);
    assert_eq!(ts_sym_name(&mut *res.template_type_checker, &name_sym), "name");
    assert_eq!(type_str(&mut *res.template_type_checker, &name_sym), "string");

    let street_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::Ast(interp.expressions[1].clone()), &cmp)
        .unwrap();
    assert_eq!(street_sym.kind(), SymbolKind::Expression);
    assert_eq!(
        ts_sym_name(&mut *res.template_type_checker, &street_sym),
        "streetNumber"
    );
    assert_eq!(type_str(&mut *res.template_type_checker, &street_sym), "number");

    let user_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&*name_prop.receiver), &cmp)
        .unwrap();
    expect_structural_user_symbol(&mut res, &user_sym, &tpl.variables[0]);
    let _ = street_prop;
}

#[test]
fn structural_directives_finds_symbols_for_variables() {
    let (mut res, cmp, tpl) = setup_structural_directives();
    let user_var = tpl.variables.iter().find(|v| v.name == "user").unwrap();
    let user_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(user_var), &cmp)
        .unwrap();
    expect_structural_user_symbol(&mut res, &user_sym, &tpl.variables[0]);

    let i_var = tpl.variables.iter().find(|v| v.name == "i").unwrap();
    let i_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(i_var), &cmp)
        .unwrap();
    expect_structural_index_symbol(&mut res, &i_sym, &tpl.variables[1]);
}

#[test]
fn structural_directives_finds_symbol_when_using_a_template_variable() {
    let (mut res, cmp, tpl) = setup_structural_directives();
    let r3_ast::Node::Element(outer_div) = &tpl.children[0] else {
        panic!("expected Element");
    };
    let inner_elements = only_ast_elements(&outer_div.children);
    let idx_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&inner_elements[0].inputs[0].value), &cmp)
        .unwrap();
    expect_structural_index_symbol(&mut res, &idx_sym, &tpl.variables[1]);
}

// ============================================================================
// templates -> control flow @if block
// ============================================================================

fn setup_if_block() -> (SetupResult, ClassDeclaration, r3_ast::IfBlock) {
    let file_name = absolute_from("/main.ts");
    let template_str = r#"
            @if (user; as userAlias) {
              {{userAlias.name}} {{userAlias.streetNumber}}
            }"#;
    let source = r#"
            export interface User {
              name: string;
              streetNumber: number;
            }
            export class Cmp { user?: User; }
            "#;
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", template_str)
                .with_source(source),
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
    let r3_ast::Node::IfBlock(if_block) = nodes[0].clone() else {
        panic!("expected IfBlock");
    };
    (res, cmp, if_block)
}

#[test]
fn control_flow_if_block_should_retrieve_a_symbol_for_the_loop_expression() {
    let (mut res, cmp, if_block) = setup_if_block();
    let expr = if_block.branches[0].expression.as_ref().unwrap();
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(expr), &cmp)
        .unwrap();
    assert_eq!(sym.kind(), SymbolKind::Expression);
    assert!(ts_sym_name(&mut *res.template_type_checker, &sym).contains("user"));
    assert_eq!(
        type_str(&mut *res.template_type_checker, &sym),
        "User | undefined"
    );
}

#[test]
fn control_flow_if_block_should_retrieve_a_symbol_for_the_track_expression() {
    let (mut res, cmp, if_block) = setup_if_block();
    let alias = if_block.branches[0].expression_alias.as_ref().unwrap();
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(alias), &cmp)
        .unwrap();
    assert_eq!(sym.kind(), SymbolKind::Variable);
    assert!(ts_sym_name(&mut *res.template_type_checker, &sym).contains("user"));
    assert_eq!(
        type_str(&mut *res.template_type_checker, &sym),
        "User | undefined"
    );
}

// ============================================================================
// templates -> control flow @for block
// ============================================================================

fn setup_for_block() -> (SetupResult, ClassDeclaration, r3_ast::ForLoopBlock) {
    let file_name = absolute_from("/main.ts");
    let dir_file = absolute_from("/dir.ts");
    let template_str = r#"
            @for (user of users; let i = $index; track user) {
              <div dir>
                {{user.name}} {{user.streetNumber}}
                <div [tabIndex]="i"></div>
              </div>
            }"#;
    let source = r#"
            export interface User {
              name: string;
              streetNumber: number;
            }
            export class Cmp { users: User[]; }
            "#;
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", template_str)
                .with_source(source),
            TypeCheckingTarget::new(dir_file).with_source("export class TestDir {name:string}"),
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
    let r3_ast::Node::ForLoopBlock(for_block) = nodes[0].clone() else {
        panic!("expected ForLoopBlock");
    };
    (res, cmp, for_block)
}

fn expect_for_user_symbol(
    res: &mut SetupResult,
    user_sym: &Symbol,
    for_block: &r3_ast::ForLoopBlock,
) {
    let Symbol::Variable(v) = user_sym else {
        panic!("expected VariableSymbol");
    };
    assert!(ts_sym_name(&mut *res.template_type_checker, user_sym).contains("User"));
    assert_eq!(type_str(&mut *res.template_type_checker, user_sym), "User");
    assert_eq!(v.declaration, for_block.item);
}

fn expect_for_index_symbol(
    res: &mut SetupResult,
    idx_sym: &Symbol,
    for_block: &r3_ast::ForLoopBlock,
    local_name: &str,
) {
    let index_var = for_block
        .context_variables
        .iter()
        .find(|v| v.value == "$index" && v.name == local_name)
        .expect("expected context variable");
    let Symbol::Variable(v) = idx_sym else {
        panic!("expected VariableSymbol");
    };
    assert!(res.template_type_checker.get_ts_symbol_of_symbol(idx_sym).is_none());
    assert_eq!(type_str(&mut *res.template_type_checker, idx_sym), "number");
    assert_eq!(&v.declaration, index_var);
}

#[test]
fn control_flow_for_block_should_retrieve_a_symbol_for_the_loop_expression() {
    let (mut res, cmp, for_block) = setup_for_block();
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&for_block.expression.ast), &cmp)
        .unwrap();
    assert_eq!(sym.kind(), SymbolKind::Expression);
    assert_eq!(ts_sym_name(&mut *res.template_type_checker, &sym), "users");
    let ty = type_str(&mut *res.template_type_checker, &sym);
    assert!(ty == "Array<User>" || ty == "User[]", "unexpected type: {ty}");
}

#[test]
fn control_flow_for_block_should_retrieve_a_symbol_for_the_track_expression() {
    let (mut res, cmp, for_block) = setup_for_block();
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&for_block.track_by.as_ref().unwrap().ast), &cmp)
        .unwrap();
    expect_for_user_symbol(&mut res, &sym, &for_block);
}

#[test]
fn control_flow_for_block_should_retrieve_a_symbol_for_property_reads_of_the_loop_variable() {
    let (mut res, cmp, for_block) = setup_for_block();
    let r3_ast::Node::Element(outer_div) = &for_block.children[0] else {
        panic!("expected Element");
    };
    let r3_ast::Node::BoundText(bound_text) = &outer_div.children[0] else {
        panic!("expected BoundText");
    };
    let AST::Interpolation(interp) = &bound_text.value.ast else {
        panic!("expected Interpolation");
    };
    let AST::PropertyRead(name_prop) = &interp.expressions[0] else {
        panic!("expected PropertyRead");
    };

    let name_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::Ast(interp.expressions[0].clone()), &cmp)
        .unwrap();
    assert_eq!(name_sym.kind(), SymbolKind::Expression);
    assert_eq!(ts_sym_name(&mut *res.template_type_checker, &name_sym), "name");
    assert_eq!(type_str(&mut *res.template_type_checker, &name_sym), "string");

    let street_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::Ast(interp.expressions[1].clone()), &cmp)
        .unwrap();
    assert_eq!(street_sym.kind(), SymbolKind::Expression);
    assert_eq!(
        ts_sym_name(&mut *res.template_type_checker, &street_sym),
        "streetNumber"
    );
    assert_eq!(type_str(&mut *res.template_type_checker, &street_sym), "number");

    let user_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&*name_prop.receiver), &cmp)
        .unwrap();
    expect_for_user_symbol(&mut res, &user_sym, &for_block);
}

#[test]
fn control_flow_for_block_finds_symbols_for_loop_variable() {
    let (mut res, cmp, for_block) = setup_for_block();
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&for_block.item), &cmp)
        .unwrap();
    expect_for_user_symbol(&mut res, &sym, &for_block);
}

#[test]
fn control_flow_for_block_finds_symbols_for_index_variable() {
    let (mut res, cmp, for_block) = setup_for_block();
    let i_var = for_block
        .context_variables
        .iter()
        .find(|v| v.name == "$index")
        .unwrap();
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(i_var), &cmp)
        .unwrap();
    expect_for_index_symbol(&mut res, &sym, &for_block, "$index");
}

#[test]
fn control_flow_for_block_finds_symbol_when_using_the_index_in_the_body() {
    let (mut res, cmp, for_block) = setup_for_block();
    let r3_ast::Node::Element(outer_div) = &for_block.children[0] else {
        panic!("expected Element");
    };
    let inner_elements = only_ast_elements(&outer_div.children);
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&inner_elements[0].inputs[0].value), &cmp)
        .unwrap();
    expect_for_index_symbol(&mut res, &sym, &for_block, "i");
}

// ============================================================================
// for expressions
// ============================================================================

#[test]
fn should_get_a_symbol_for_a_component_property_used_in_an_input_binding() {
    let file_name = absolute_from("/main.ts");
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", r#"<div [inputA]="helloWorld"></div>"#)
                .with_source("export class Cmp {helloWorld?: boolean;}"),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let elements = get_ast_elements(&mut *res.template_type_checker, &cmp);
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&elements[0].inputs[0].value), &cmp)
        .unwrap();
    assert_eq!(sym.kind(), SymbolKind::Expression);
    assert_eq!(
        ts_sym_name(&mut *res.template_type_checker, &sym),
        "helloWorld"
    );
    let ty = type_str(&mut *res.template_type_checker, &sym);
    assert!(
        ty == "false | true | undefined" || ty == "boolean | undefined",
        "unexpected type: {ty}"
    );
}

#[test]
fn should_get_a_symbol_for_properties_several_levels_deep() {
    let file_name = absolute_from("/main.ts");
    let source = r#"
              interface Address {
                street: string;
              }

              interface Person {
                address: Address;
              }
              export class Cmp {person?: Person;}
            "#;
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", r#"<div [inputA]="person.address.street"></div>"#)
                .with_source(source),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let elements = get_ast_elements(&mut *res.template_type_checker, &cmp);
    let input_node = &elements[0].inputs[0].value;

    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(input_node), &cmp)
        .unwrap();
    assert_eq!(sym.kind(), SymbolKind::Expression);
    assert_eq!(ts_sym_name(&mut *res.template_type_checker, &sym), "street");
    let ts_sym = res.template_type_checker.get_ts_symbol_of_symbol(&sym).unwrap();
    let parent_name = ts_sym.declarations()[0]
        .parent()
        .unwrap()
        .name()
        .unwrap()
        .text();
    assert_eq!(parent_name, "Address");
    assert_eq!(type_str(&mut *res.template_type_checker, &sym), "string");

    let AST::PropertyRead(outer_pr) = &input_node.ast else {
        panic!("expected PropertyRead");
    };
    let AST::PropertyRead(mid_pr) = &*outer_pr.receiver else {
        panic!("expected PropertyRead");
    };
    let person_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&*mid_pr.receiver), &cmp)
        .unwrap();
    assert_eq!(person_sym.kind(), SymbolKind::Expression);
    assert_eq!(
        ts_sym_name(&mut *res.template_type_checker, &person_sym),
        "person"
    );
    assert_eq!(
        type_str(&mut *res.template_type_checker, &person_sym),
        "Person | undefined"
    );
}

fn setup_conditionals() -> (SetupResult, ClassDeclaration) {
    let file_name = absolute_from("/main.ts");
    let template_str = r#"
        <div [inputA]="person?.address?.street"></div>
        <div [inputA]="person ? person.address : noPersonError"></div>
        <div [inputA]="person?.speak()"></div>
        <div [inputA]="person?.cars?.[1].engine"></div>
      "#;
    let source = r#"
              interface Address {
                street: string;
              }

              interface Car {
                engine: string;
              }

              interface Person {
                address: Address;
                speak(): string;
                cars?: Car[];
              }
              export class Cmp {person?: Person; noPersonError = 'no person'}
            "#;
    let res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", template_str)
                .with_source(source),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    (res, cmp)
}

#[test]
fn conditionals_safe_property_reads() {
    let (mut res, cmp) = setup_conditionals();
    let elements = get_ast_elements(&mut *res.template_type_checker, &cmp);
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&elements[0].inputs[0].value), &cmp)
        .unwrap();
    assert_eq!(sym.kind(), SymbolKind::Expression);
    assert_eq!(ts_sym_name(&mut *res.template_type_checker, &sym), "street");
    let ts_sym = res.template_type_checker.get_ts_symbol_of_symbol(&sym).unwrap();
    assert_eq!(
        ts_sym.declarations()[0]
            .parent()
            .unwrap()
            .name()
            .unwrap()
            .text(),
        "Address"
    );
    assert_eq!(
        type_str(&mut *res.template_type_checker, &sym),
        "string | undefined"
    );
}

#[test]
fn conditionals_safe_method_calls() {
    let (mut res, cmp) = setup_conditionals();
    let elements = get_ast_elements(&mut *res.template_type_checker, &cmp);
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&elements[2].inputs[0].value), &cmp)
        .unwrap();
    assert_eq!(sym.kind(), SymbolKind::Expression);
    assert_eq!(
        type_str(&mut *res.template_type_checker, &sym),
        "string | undefined"
    );
}

#[test]
fn conditionals_safe_keyed_reads() {
    let (mut res, cmp) = setup_conditionals();
    let elements = get_ast_elements(&mut *res.template_type_checker, &cmp);
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&elements[3].inputs[0].value), &cmp)
        .unwrap();
    assert_eq!(sym.kind(), SymbolKind::Expression);
    assert_eq!(ts_sym_name(&mut *res.template_type_checker, &sym), "engine");
    let ts_sym = res.template_type_checker.get_ts_symbol_of_symbol(&sym).unwrap();
    assert_eq!(
        ts_sym.declarations()[0]
            .parent()
            .unwrap()
            .name()
            .unwrap()
            .text(),
        "Car"
    );
    assert_eq!(
        type_str(&mut *res.template_type_checker, &sym),
        "string | undefined"
    );
}

#[test]
fn conditionals_safe_property_reads_with_as_any_failure_case() {
    let file_name = absolute_from("/main.ts");
    let source = r#"
                interface Route {
                  data: { icon: string; };
                }
                export class Cmp { route?: Route; }
              "#;
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", r#"<div [inputA]="route?.data?.icon"></div>"#)
                .with_source(source),
        ],
        Some(|c| c.strict_safe_navigation_types = false),
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let elements = get_ast_elements(&mut *res.template_type_checker, &cmp);
    let receiver = match &elements[0].inputs[0].value.ast {
        AST::SafePropertyRead(spr) => &*spr.receiver,
        AST::PropertyRead(pr) => &*pr.receiver,
        other => panic!("expected SafePropertyRead or PropertyRead, got {other:?}"),
    };
    let data_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(receiver), &cmp)
        .unwrap();
    assert_eq!(data_sym.kind(), SymbolKind::Expression);
    assert_eq!(
        ts_sym_name(&mut *res.template_type_checker, &data_sym),
        "data"
    );
}

#[test]
fn conditionals_safe_property_reads_with_optional_chaining() {
    let file_name = absolute_from("/main.ts");
    let source = r#"
                interface Route {
                  data?: { icon: string; };
                }
                export class Cmp { route?: Route; }
              "#;
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", r#"<div [inputA]="route?.data?.['icon']"></div>"#)
                .with_source(source),
        ],
        Some(|c| c.strict_safe_navigation_types = true),
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let elements = get_ast_elements(&mut *res.template_type_checker, &cmp);
    let AST::SafeKeyedRead(skr) = &elements[0].inputs[0].value.ast else {
        panic!("expected SafeKeyedRead");
    };
    let data_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&*skr.receiver), &cmp)
        .unwrap();
    assert_eq!(data_sym.kind(), SymbolKind::Expression);
    assert_eq!(
        ts_sym_name(&mut *res.template_type_checker, &data_sym),
        "data"
    );
}

#[test]
fn conditionals_safe_property_reads_used_in_element_access_argument() {
    let file_name = absolute_from("/main.ts");
    let source = r#"
                interface Route {
                  data: string;
                }
                export class Cmp {
                  route?: Route;
                  arr: Record<string, string> = {};
                }
              "#;
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", r#"<div [inputA]="arr[route?.data]"></div>"#)
                .with_source(source),
        ],
        Some(|c| c.strict_safe_navigation_types = true),
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let elements = get_ast_elements(&mut *res.template_type_checker, &cmp);
    let AST::KeyedRead(kr) = &elements[0].inputs[0].value.ast else {
        panic!("expected KeyedRead");
    };
    let data_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&*kr.key), &cmp)
        .unwrap();
    assert_eq!(data_sym.kind(), SymbolKind::Expression);
    assert_eq!(
        ts_sym_name(&mut *res.template_type_checker, &data_sym),
        "data"
    );
}

#[test]
fn conditionals_ternary_expressions() {
    let (mut res, cmp) = setup_conditionals();
    let elements = get_ast_elements(&mut *res.template_type_checker, &cmp);
    let AST::Conditional(cond) = elements[1].inputs[0].value.ast.clone() else {
        panic!("expected Conditional");
    };
    let ternary_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::Ast(AST::Conditional(cond.clone())), &cmp)
        .unwrap();
    assert_eq!(ternary_sym.kind(), SymbolKind::Expression);
    assert!(
        res.template_type_checker
            .get_ts_symbol_of_symbol(&ternary_sym)
            .is_none()
    );
    assert_eq!(
        type_str(&mut *res.template_type_checker, &ternary_sym),
        "string | Address"
    );

    let addr_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&*cond.true_exp), &cmp)
        .unwrap();
    assert_eq!(addr_sym.kind(), SymbolKind::Expression);
    assert_eq!(
        ts_sym_name(&mut *res.template_type_checker, &addr_sym),
        "address"
    );
    assert_eq!(
        type_str(&mut *res.template_type_checker, &addr_sym),
        "Address"
    );

    let no_person_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&*cond.false_exp), &cmp)
        .unwrap();
    assert_eq!(no_person_sym.kind(), SymbolKind::Expression);
    assert_eq!(
        ts_sym_name(&mut *res.template_type_checker, &no_person_sym),
        "noPersonError"
    );
    assert_eq!(
        type_str(&mut *res.template_type_checker, &no_person_sym),
        "string"
    );
}

#[test]
fn should_get_a_symbol_for_function_on_a_component_used_in_an_input_binding() {
    let file_name = absolute_from("/main.ts");
    let source = r#"
            export class Cmp {
              helloWorld() { return ''; }
              nested = { helloWorld1() { return ''; } };
            }"#;
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template(
                    "Cmp",
                    r#"<div [inputA]="helloWorld" [nestedFunction]="nested.helloWorld1()"></div>"#,
                )
                .with_source(source),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let elements = get_ast_elements(&mut *res.template_type_checker, &cmp);

    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&elements[0].inputs[0].value), &cmp)
        .unwrap();
    assert_eq!(sym.kind(), SymbolKind::Expression);
    assert_eq!(
        ts_sym_name(&mut *res.template_type_checker, &sym),
        "helloWorld"
    );
    assert_eq!(
        type_str(&mut *res.template_type_checker, &sym),
        "() => string"
    );

    let nested_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&elements[0].inputs[1].value), &cmp)
        .unwrap();
    assert_eq!(nested_sym.kind(), SymbolKind::Expression);
    assert_eq!(
        ts_sym_name(&mut *res.template_type_checker, &nested_sym),
        "helloWorld1"
    );
    assert_eq!(
        type_str(&mut *res.template_type_checker, &nested_sym),
        "string"
    );
}

#[test]
fn should_get_a_symbol_for_binary_expressions() {
    let file_name = absolute_from("/main.ts");
    let source = r#"
            export class Cmp {
              a!: string;
              b!: number;
            }"#;
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", r#"<div [inputA]="a + b"></div>"#)
                .with_source(source),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let elements = get_ast_elements(&mut *res.template_type_checker, &cmp);
    let val = &elements[0].inputs[0].value;

    let whole_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(val), &cmp)
        .unwrap();
    assert_eq!(whole_sym.kind(), SymbolKind::Expression);
    assert!(
        res.template_type_checker
            .get_ts_symbol_of_symbol(&whole_sym)
            .is_none()
    );
    assert_eq!(
        type_str(&mut *res.template_type_checker, &whole_sym),
        "string"
    );

    let AST::Binary(bin) = &val.ast else {
        panic!("expected Binary");
    };
    let a_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&*bin.left), &cmp)
        .unwrap();
    assert_eq!(a_sym.kind(), SymbolKind::Expression);
    assert_eq!(ts_sym_name(&mut *res.template_type_checker, &a_sym), "a");
    assert_eq!(type_str(&mut *res.template_type_checker, &a_sym), "string");

    let b_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&*bin.right), &cmp)
        .unwrap();
    assert_eq!(b_sym.kind(), SymbolKind::Expression);
    assert_eq!(ts_sym_name(&mut *res.template_type_checker, &b_sym), "b");
    assert_eq!(type_str(&mut *res.template_type_checker, &b_sym), "number");
}

#[test]
fn local_reference_of_an_element_check_type_of_dom_references_true() {
    let file_name = absolute_from("/main.ts");
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone()).with_template(
                "Cmp",
                r#"
                  <input #myRef>
                  <div [input]="myRef"></div>"#,
            ),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let elements = get_ast_elements(&mut *res.template_type_checker, &cmp);

    let ref_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&elements[0].references[0]), &cmp)
        .unwrap();
    let Symbol::Reference(r1) = ref_sym else {
        panic!("expected ReferenceSymbol");
    };
    let ReferenceSymbolTarget::Element(el1) = r1.target else {
        panic!("expected Element target");
    };
    assert_eq!(el1.name, "input");
    assert_eq!(r1.declaration.name, "myRef");

    let usage_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&elements[1].inputs[0].value), &cmp)
        .unwrap();
    let Symbol::Reference(r2) = usage_sym else {
        panic!("expected ReferenceSymbol");
    };
    let ReferenceSymbolTarget::Element(el2) = r2.target else {
        panic!("expected Element target");
    };
    assert_eq!(el2.name, "input");
    assert_eq!(r2.declaration.name, "myRef");
}

#[test]
fn local_reference_of_an_element_check_type_of_dom_references_false() {
    let file_name = absolute_from("/main.ts");
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone()).with_template(
                "Cmp",
                r#"
                  <input #myRef>
                  <div [input]="myRef"></div>"#,
            ),
        ],
        Some(|c| c.check_type_of_dom_references = false),
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let elements = get_ast_elements(&mut *res.template_type_checker, &cmp);

    let ref_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&elements[0].references[0]), &cmp);
    assert!(ref_sym.is_none());
}

#[test]
fn should_get_symbols_for_references_which_refer_to_directives() {
    let file_name = absolute_from("/main.ts");
    let dir_file = absolute_from("/dir.ts");
    let template_str = r#"
        <div dir #myDir1="dir"></div>
        <div dir #myDir2="dir"></div>
        <div [inputA]="myDir1.dirValue" [inputB]="myDir1"></div>
        <div [inputA]="myDir2.dirValue" [inputB]="myDir2"></div>"#;
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", template_str)
                .with_declarations(vec![TestDeclaration::Directive(
                    TestDirective::new("TestDir", Some("[dir]"))
                        .in_file(dir_file.clone())
                        .export_as(vec!["dir"]),
                )]),
            TypeCheckingTarget::new(dir_file)
                .with_source("export class TestDir { dirValue = 'helloWorld' }"),
        ],
        None,
        None,
    );
    let sf = res.program.get_source_file(file_name.as_str()).unwrap();
    let cmp = get_class(sf, "Cmp");
    let elements = get_ast_elements(&mut *res.template_type_checker, &cmp);

    for (idx, expected_ref_name) in [(0usize, "myDir1"), (1usize, "myDir2")] {
        let sym = res
            .template_type_checker
            .get_symbol_of_node(SymbolNode::from(&elements[idx].references[0]), &cmp)
            .unwrap();
        let Symbol::Reference(r) = sym else {
            panic!("expected ReferenceSymbol");
        };
        let ReferenceSymbolTarget::Directive(sr) = &r.target else {
            panic!("expected Directive target");
        };
        assert!(sr.file_path.contains("dir.ts"));
        assert_target_class_name(res.program, sr, "TestDir");
        assert_eq!(r.declaration.name, expected_ref_name);
    }

    let dir_val_sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::from(&elements[2].inputs[0].value), &cmp)
        .unwrap();
    assert_eq!(dir_val_sym.kind(), SymbolKind::Expression);
    assert_eq!(
        ts_sym_name(&mut *res.template_type_checker, &dir_val_sym),
        "dirValue"
    );
    assert_eq!(
        type_str(&mut *res.template_type_checker, &dir_val_sym),
        "string"
    );

    for (el_idx, expected_ref_name) in [(2usize, "myDir1"), (3usize, "myDir2")] {
        let sym = res
            .template_type_checker
            .get_symbol_of_node(SymbolNode::from(&elements[el_idx].inputs[1].value), &cmp)
            .unwrap();
        let Symbol::Reference(r) = sym else {
            panic!("expected ReferenceSymbol");
        };
        let ReferenceSymbolTarget::Directive(sr) = &r.target else {
            panic!("expected Directive target");
        };
        assert!(sr.file_path.contains("dir.ts"));
        assert_target_class_name(res.program, sr, "TestDir");
        assert_eq!(r.declaration.name, expected_ref_name);
    }
}

// ============================================================================
// literals
// ============================================================================

fn setup_literals() -> (
    SetupResult,
    ClassDeclaration,
    ngrs_compiler::expression_parser::ast::Interpolation,
) {
    let file_name = absolute_from("/main.ts");
    let template_str = r#"
          {{ [1, 2, 3] }}
          {{ { hello: "world" } }}
          {{ { foo } }}"#;
    let source = r#"
                type Foo {name: string;}
                export class Cmp {foo: Foo;}
              "#;
    let mut res = setup_symbol_test(
        vec![
            TypeCheckingTarget::new(file_name.clone())
                .with_template("Cmp", template_str)
                .with_source(source),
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
    let r3_ast::Node::BoundText(bt) = &nodes[0] else {
        panic!("expected BoundText");
    };
    let AST::Interpolation(interp) = bt.value.ast.clone() else {
        panic!("expected Interpolation");
    };
    (res, cmp, interp)
}

#[test]
fn literals_literal_array() {
    let (mut res, cmp, interp) = setup_literals();
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::Ast(interp.expressions[0].clone()), &cmp)
        .unwrap();
    assert_eq!(sym.kind(), SymbolKind::Expression);
    let ty = type_str(&mut *res.template_type_checker, &sym);
    assert!(
        ty == "Array<number>" || ty == "number[]",
        "unexpected type: {ty}"
    );
}

#[test]
fn literals_literal_map() {
    let (mut res, cmp, interp) = setup_literals();
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::Ast(interp.expressions[1].clone()), &cmp)
        .unwrap();
    assert_eq!(sym.kind(), SymbolKind::Expression);
    assert_eq!(
        type_str(&mut *res.template_type_checker, &sym),
        "{ hello: string; }"
    );
}

#[test]
fn literals_literal_map_shorthand_property() {
    let (mut res, cmp, interp) = setup_literals();
    let AST::LiteralMap(lm) = &interp.expressions[2] else {
        panic!("expected LiteralMap");
    };
    let sym = res
        .template_type_checker
        .get_symbol_of_node(SymbolNode::Ast(lm.values[0].clone()), &cmp)
        .unwrap();
    assert_eq!(sym.kind(), SymbolKind::Expression);
    assert_eq!(ts_sym_name(&mut *res.template_type_checker, &sym), "foo");
    assert_eq!(type_str(&mut *res.template_type_checker, &sym), "Foo");
}

fn binding_type_str(ttc: &mut dyn TemplateTypeChecker, b: &BindingSymbol) -> String {
    let ty = ttc.get_type_of_binding(b).expect("expected TsType");
    let program = ttc.get_type_check_program();
    let ctx = TsCompilerContext::default();
    let mut checker = program.get_type_checker(&ctx);
    checker.type_to_string_exported(ty)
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
    (res, cmp, ast.to_vec())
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

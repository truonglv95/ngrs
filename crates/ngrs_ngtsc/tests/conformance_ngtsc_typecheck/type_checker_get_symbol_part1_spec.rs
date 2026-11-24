// 1:1 port of `@angular/compiler-cli/src/ngtsc/typecheck/test/type_checker__get_symbol_of_template_node_spec.ts` (Part 1: tests 1–40).

use ngrs_compiler::expression_parser::ast::AST;
use ngrs_compiler::render3::r3_ast;
use ngrs_compiler::render3::view::template::ParseTemplateOptions;
use ngrs_compiler::typecheck::api::TypeCheckingConfig;
use ngrs_ngtsc::file_system::{AbsoluteFsPath, absolute_from as raw_absolute_from};
use ngrs_ngtsc::reflection::ClassDeclaration;
use ngrs_ngtsc::typecheck::api::{
    DomBindingHostSymbol, OptimizeFor, ReferenceSymbol, ReferenceSymbolTarget, Symbol, SymbolKind,
    SymbolNode, SymbolReference, TemplateTypeChecker,
};
use ngrs_ngtsc::typecheck::find_node_in_file;
use ngrs_ngtsc::util::node_start;
use pretty_assertions::assert_eq;
use tsrs_ast::{Node, get_source_file_of_node, is_class_declaration};
use tsrs_compiler::{Context as TsCompilerContext, Program};
use tsrs_core::P;

use crate::test_support::{
    SetupOverrides, SetupResult, TestDeclaration, TestDirective, TypeCheckingTarget,
    all_enabled_config, get_class, init_fs, ng_for_declaration, ng_for_type_check_target,
    setup as base_test_setup,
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

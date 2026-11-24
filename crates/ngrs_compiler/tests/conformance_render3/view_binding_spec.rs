//! 1:1 port of `@angular/compiler/test/render3/view/binding_spec.ts`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use indexmap::IndexMap;
use pretty_assertions::assert_eq;

use ngrs_compiler::directive_matching::{CssSelector, SelectorMatcher, SelectorlessMatcher};
use ngrs_compiler::expression_parser::{AST, BindingPipe, RecursiveAstVisitor, walk_ast};
use ngrs_compiler::property_mapping::ClassPropertyMapping;
use ngrs_compiler::render3::r3_ast as a;
use ngrs_compiler::render3::view::{
    BindingConsumer, BindingNode, BoundTarget, ConflictingBindingKind, DirectiveOwner,
    ForeignComponentMeta, MatchSource, MatchingDirectivesAndPipes, R3TargetBinder, ReferenceTarget,
    RegularAndDeferCandidates, ScopedNode, SimpleDirectiveMeta, Target, TargetBinder,
    TemplateEntity, find_matching_directives_and_pipes,
};
use ngrs_compiler::{ParseTemplateOptions, parse_template};

use super::util::find_expression;

static KEY_COUNTER: AtomicUsize = AtomicUsize::new(0);

#[derive(Default)]
struct MakeDirectiveConfig<'a> {
    name: &'a str,
    selector: Option<&'a str>,
    inputs: Vec<(&'a str, &'a str)>,
    outputs: Vec<(&'a str, &'a str)>,
    export_as: Option<Vec<&'a str>>,
    is_component: bool,
    is_structural: bool,
    match_source: MatchSource,
}

fn make_directive_meta(config: MakeDirectiveConfig<'_>) -> SimpleDirectiveMeta {
    let idx = KEY_COUNTER.fetch_add(1, Ordering::Relaxed);
    SimpleDirectiveMeta {
        name: config.name.to_string(),
        ref_key: format!("{}#{idx}", config.name),
        export_as: config
            .export_as
            .map(|list| list.into_iter().map(str::to_string).collect()),
        inputs: ClassPropertyMapping::from_mapped_object(config.inputs),
        outputs: ClassPropertyMapping::from_mapped_object(config.outputs),
        is_component: config.is_component,
        is_structural: config.is_structural,
        selector: config.selector.map(str::to_string),
        animation_trigger_names: None,
        ng_content_selectors: None,
        preserve_whitespaces: false,
        match_source: config.match_source,
    }
}

fn make_selector_matcher() -> SelectorMatcher<Vec<SimpleDirectiveMeta>> {
    let mut matcher = SelectorMatcher::new();
    matcher.add_selectables(
        &CssSelector::parse("[ngFor][ngForOf]").unwrap(),
        vec![make_directive_meta(MakeDirectiveConfig {
            name: "NgFor",
            inputs: vec![("ngForOf", "ngForOf")],
            selector: Some("[ngFor][ngForOf]"),
            is_structural: true,
            ..MakeDirectiveConfig::default()
        })],
    );
    matcher.add_selectables(
        &CssSelector::parse("[dir]").unwrap(),
        vec![make_directive_meta(MakeDirectiveConfig {
            name: "Dir",
            export_as: Some(vec!["dir"]),
            selector: Some("[dir]"),
            ..MakeDirectiveConfig::default()
        })],
    );
    matcher.add_selectables(
        &CssSelector::parse("[hasOutput]").unwrap(),
        vec![make_directive_meta(MakeDirectiveConfig {
            name: "HasOutput",
            outputs: vec![("outputBinding", "outputBinding")],
            selector: Some("[hasOutput]"),
            ..MakeDirectiveConfig::default()
        })],
    );
    matcher.add_selectables(
        &CssSelector::parse("[hasInput]").unwrap(),
        vec![make_directive_meta(MakeDirectiveConfig {
            name: "HasInput",
            inputs: vec![("inputBinding", "inputBinding")],
            selector: Some("[hasInput]"),
            ..MakeDirectiveConfig::default()
        })],
    );
    matcher.add_selectables(
        &CssSelector::parse("[sameSelectorAsInput]").unwrap(),
        vec![make_directive_meta(MakeDirectiveConfig {
            name: "SameSelectorAsInput",
            inputs: vec![("sameSelectorAsInput", "sameSelectorAsInput")],
            selector: Some("[sameSelectorAsInput]"),
            ..MakeDirectiveConfig::default()
        })],
    );
    matcher.add_selectables(
        &CssSelector::parse("comp").unwrap(),
        vec![make_directive_meta(MakeDirectiveConfig {
            name: "Comp",
            is_component: true,
            selector: Some("comp"),
            ..MakeDirectiveConfig::default()
        })],
    );

    let simple_directives = ["a", "b", "c", "d", "e", "f"];
    let defer_block_directives = ["loading", "error", "placeholder"];
    for dir in simple_directives.into_iter().chain(defer_block_directives) {
        let mut chars = dir.chars();
        let first = chars.next().unwrap().to_ascii_uppercase();
        let rest = chars.as_str().to_ascii_lowercase();
        let dir_name = format!("Dir{first}{rest}");
        let sel = format!("[{dir}]");
        matcher.add_selectables(
            &CssSelector::parse(&sel).unwrap(),
            vec![make_directive_meta(MakeDirectiveConfig {
                name: &dir_name,
                is_structural: true,
                selector: Some(&sel),
                ..MakeDirectiveConfig::default()
            })],
        );
    }

    matcher
}

fn parse_tpl(html: &str) -> Vec<a::Node> {
    parse_template(html, "", ParseTemplateOptions::default()).nodes
}

fn s_vec(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

// ============================================================================
// describe('findMatchingDirectivesAndPipes')
// ============================================================================

#[test]
fn find_matching_should_match_directives_and_detect_pipes_in_eager_and_deferrable_parts_of_a_template()
{
    let template = "
      <div [title]=\"abc | uppercase\"></div>
      @defer {
        <my-defer-cmp [label]=\"abc | lowercase\" />
      } @placeholder {}
    ";
    let directive_selectors = s_vec(&["[title]", "my-defer-cmp", "not-matching"]);
    let result = find_matching_directives_and_pipes(template, &directive_selectors);
    assert_eq!(
        result,
        MatchingDirectivesAndPipes {
            directives: RegularAndDeferCandidates {
                regular: s_vec(&["[title]"]),
                defer_candidates: s_vec(&["my-defer-cmp"]),
            },
            pipes: RegularAndDeferCandidates {
                regular: s_vec(&["uppercase"]),
                defer_candidates: s_vec(&["lowercase"]),
            },
        }
    );
}

#[test]
fn find_matching_should_return_empty_directive_list_if_no_selectors_are_provided() {
    let template = "
        <div [title]=\"abc | uppercase\"></div>
        @defer {
          <my-defer-cmp [label]=\"abc | lowercase\" />
        } @placeholder {}
      ";
    let directive_selectors: Vec<String> = Vec::new();
    let result = find_matching_directives_and_pipes(template, &directive_selectors);
    assert_eq!(
        result,
        MatchingDirectivesAndPipes {
            directives: RegularAndDeferCandidates {
                regular: Vec::new(),
                defer_candidates: Vec::new(),
            },
            pipes: RegularAndDeferCandidates {
                regular: s_vec(&["uppercase"]),
                defer_candidates: s_vec(&["lowercase"]),
            },
        }
    );
}

#[test]
fn find_matching_should_return_a_directive_and_a_pipe_only_once() {
    let template = "
        <my-defer-cmp [label]=\"abc | lowercase\" [title]=\"abc | uppercase\" />
        @defer {
          <my-defer-cmp [label]=\"abc | lowercase\" [title]=\"abc | uppercase\" />
        } @placeholder {}
      ";
    let directive_selectors = s_vec(&["[title]", "my-defer-cmp", "not-matching"]);
    let result = find_matching_directives_and_pipes(template, &directive_selectors);
    assert_eq!(
        result,
        MatchingDirectivesAndPipes {
            directives: RegularAndDeferCandidates {
                regular: s_vec(&["my-defer-cmp", "[title]"]),
                defer_candidates: Vec::new(),
            },
            pipes: RegularAndDeferCandidates {
                regular: s_vec(&["lowercase", "uppercase"]),
                defer_candidates: Vec::new(),
            },
        }
    );
}

#[test]
fn find_matching_should_handle_directives_on_elements_with_local_refs() {
    let template = "
        <input [(ngModel)]=\"name\" #ctrl=\"ngModel\" required />
        @defer {
          <my-defer-cmp [label]=\"abc | lowercase\" [title]=\"abc | uppercase\" />
          <input [(ngModel)]=\"name\" #ctrl=\"ngModel\" required />
        } @placeholder {}
      ";
    let directive_selectors = s_vec(&[
        "[ngModel]:not([formControlName]):not([formControl])",
        "[title]",
        "my-defer-cmp",
        "not-matching",
    ]);
    let result = find_matching_directives_and_pipes(template, &directive_selectors);
    assert_eq!(
        result,
        MatchingDirectivesAndPipes {
            directives: RegularAndDeferCandidates {
                regular: s_vec(&["[ngModel]:not([formControlName]):not([formControl])"]),
                defer_candidates: s_vec(&["my-defer-cmp", "[title]"]),
            },
            pipes: RegularAndDeferCandidates {
                regular: Vec::new(),
                defer_candidates: s_vec(&["lowercase", "uppercase"]),
            },
        }
    );
}

// ============================================================================
// describe('t2 binding')
// ============================================================================

#[test]
fn should_bind_a_simple_template() {
    let nodes = parse_tpl(r#"<div *ngFor="let item of items">{{item.name}}</div>"#);
    let empty_matcher: SelectorMatcher<Vec<SimpleDirectiveMeta>> = SelectorMatcher::new();
    let binder = R3TargetBinder::new(Some(&empty_matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));

    let AST::Interpolation(interp) = find_expression(&nodes, "{{item.name}}").unwrap() else {
        panic!("expected Interpolation");
    };
    let AST::PropertyRead(item_binding) = &interp.expressions[0] else {
        panic!("expected PropertyRead");
    };
    let item = &item_binding.receiver;
    let item_target = res
        .get_expression_target(item)
        .expect("Expected item to point to an entity");
    let TemplateEntity::Variable(var) = item_target else {
        panic!("Expected item to point to a Variable");
    };
    assert_eq!(var.value, "$implicit");
    let item_template = res
        .get_definition_node_of_symbol(item_target)
        .expect("expected definition node");
    assert_eq!(res.get_nesting_level(item_template), 1);
}

#[test]
fn should_match_directives_when_binding_a_simple_template() {
    let nodes = parse_tpl(r#"<div *ngFor="let item of items">{{item.name}}</div>"#);
    let matcher = make_selector_matcher();
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));
    let a::Node::Template(tmpl) = &nodes[0] else {
        panic!("expected Template");
    };
    let directives = res
        .get_directives_of_node(&DirectiveOwner::Template(tmpl.clone()))
        .expect("expected directives");
    assert_eq!(directives.len(), 1);
    assert_eq!(directives[0].name, "NgFor");
}

#[test]
fn should_match_directives_on_namespaced_elements() {
    let nodes = parse_tpl("<svg><text dir>SVG</text></svg>");
    let mut matcher = SelectorMatcher::new();
    matcher.add_selectables(
        &CssSelector::parse("text[dir]").unwrap(),
        vec![make_directive_meta(MakeDirectiveConfig {
            name: "Dir",
            selector: Some("text[dir]"),
            ..MakeDirectiveConfig::default()
        })],
    );
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));
    let a::Node::Element(svg_node) = &nodes[0] else {
        panic!("expected svg Element");
    };
    let a::Node::Element(text_node) = &svg_node.children[0] else {
        panic!("expected text Element");
    };
    let directives = res
        .get_directives_of_node(&DirectiveOwner::Element(text_node.clone()))
        .expect("expected directives");
    assert_eq!(directives.len(), 1);
    assert_eq!(directives[0].name, "Dir");
}

#[test]
fn should_match_directives_on_ng_template_nested_in_namespaced_elements() {
    let nodes = parse_tpl(r#"<svg><ng-template [hasInput]="true"></ng-template></svg>"#);
    let matcher = make_selector_matcher();
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));
    let a::Node::Element(svg_node) = &nodes[0] else {
        panic!("expected svg Element");
    };
    let a::Node::Template(tmpl_node) = &svg_node.children[0] else {
        panic!("expected Template");
    };
    let directives = res
        .get_directives_of_node(&DirectiveOwner::Template(tmpl_node.clone()))
        .expect("expected directives");
    assert_eq!(directives.len(), 1);
    assert_eq!(directives[0].name, "HasInput");
}

#[test]
fn should_not_match_directives_intended_for_an_element_on_a_microsyntax_template() {
    let nodes = parse_tpl(r#"<div *ngFor="let item of items" dir></div>"#);
    let matcher = make_selector_matcher();
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));
    let a::Node::Template(tmpl) = &nodes[0] else {
        panic!("expected Template");
    };
    let tmpl_directives = res
        .get_directives_of_node(&DirectiveOwner::Template(tmpl.clone()))
        .expect("expected template directives");
    assert_eq!(tmpl_directives.len(), 1);
    assert_eq!(tmpl_directives[0].name, "NgFor");

    let a::Node::Element(el) = &tmpl.children[0] else {
        panic!("expected Element");
    };
    let el_directives = res
        .get_directives_of_node(&DirectiveOwner::Element(el.clone()))
        .expect("expected element directives");
    assert_eq!(el_directives.len(), 1);
    assert_eq!(el_directives[0].name, "Dir");
}

#[test]
fn should_get_let_declarations_when_resolving_entities_at_the_root() {
    let nodes = parse_tpl(
        "
        @let one = 1;
        @let two = 2;
        @let sum = one + two;
      ",
    );
    let empty_matcher: SelectorMatcher<Vec<SimpleDirectiveMeta>> = SelectorMatcher::new();
    let binder = R3TargetBinder::new(Some(&empty_matcher), None);
    let res = binder.bind(Target::from_template(nodes));
    let entities: Vec<&str> = res
        .get_entities_in_scope(None)
        .iter()
        .map(TemplateEntity::name)
        .collect();
    assert_eq!(entities, vec!["one", "two", "sum"]);
}

#[test]
fn should_scope_let_declarations_to_their_current_view() {
    let nodes = parse_tpl(
        "
        @let one = 1;

        @if (true) {
          @let two = 2;
        }

        @if (true) {
          @let three = 3;
        }
      ",
    );
    let empty_matcher: SelectorMatcher<Vec<SimpleDirectiveMeta>> = SelectorMatcher::new();
    let binder = R3TargetBinder::new(Some(&empty_matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));

    let a::Node::IfBlock(if1) = &nodes[1] else {
        panic!("expected first IfBlock");
    };
    let a::Node::IfBlock(if2) = &nodes[2] else {
        panic!("expected second IfBlock");
    };
    let first_scope = ScopedNode::IfBlockBranch(if1.branches[0].clone());
    let second_scope = ScopedNode::IfBlockBranch(if2.branches[0].clone());

    let root_entities: Vec<&str> = res
        .get_entities_in_scope(None)
        .iter()
        .map(TemplateEntity::name)
        .collect();
    let first_branch_entities: Vec<&str> = res
        .get_entities_in_scope(Some(&first_scope))
        .iter()
        .map(TemplateEntity::name)
        .collect();
    let second_branch_entities: Vec<&str> = res
        .get_entities_in_scope(Some(&second_scope))
        .iter()
        .map(TemplateEntity::name)
        .collect();

    assert_eq!(root_entities, vec!["one"]);
    assert_eq!(first_branch_entities, vec!["one", "two"]);
    assert_eq!(second_branch_entities, vec!["one", "three"]);
}

#[test]
fn should_resolve_expressions_to_an_let_declaration() {
    let nodes = parse_tpl(
        "
        @let value = 1;
        {{value}}
      ",
    );
    let empty_matcher: SelectorMatcher<Vec<SimpleDirectiveMeta>> = SelectorMatcher::new();
    let binder = R3TargetBinder::new(Some(&empty_matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));
    let a::Node::BoundText(bt) = &nodes[1] else {
        panic!("expected BoundText");
    };
    let AST::Interpolation(interp) = &bt.value.ast else {
        panic!("expected Interpolation");
    };
    let property_read = &interp.expressions[0];
    let target = res.get_expression_target(property_read);

    assert!(matches!(target, Some(TemplateEntity::LetDeclaration(d)) if d.name == "value"));
}

#[test]
fn should_not_resolve_a_this_access_to_a_template_reference() {
    let nodes = parse_tpl(
        "
        <input #value>
        {{this.value}}
      ",
    );
    let empty_matcher: SelectorMatcher<Vec<SimpleDirectiveMeta>> = SelectorMatcher::new();
    let binder = R3TargetBinder::new(Some(&empty_matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));
    let a::Node::BoundText(bt) = &nodes[1] else {
        panic!("expected BoundText");
    };
    let AST::Interpolation(interp) = &bt.value.ast else {
        panic!("expected Interpolation");
    };
    assert!(res.get_expression_target(&interp.expressions[0]).is_none());
}

#[test]
fn should_not_resolve_a_this_access_to_a_template_variable() {
    let nodes = parse_tpl("<ng-template let-value>{{this.value}}</ng-template>");
    let empty_matcher: SelectorMatcher<Vec<SimpleDirectiveMeta>> = SelectorMatcher::new();
    let binder = R3TargetBinder::new(Some(&empty_matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));
    let a::Node::Template(template_node) = &nodes[0] else {
        panic!("expected Template");
    };
    let a::Node::BoundText(bt) = &template_node.children[0] else {
        panic!("expected BoundText");
    };
    let AST::Interpolation(interp) = &bt.value.ast else {
        panic!("expected Interpolation");
    };
    assert!(res.get_expression_target(&interp.expressions[0]).is_none());
}

#[test]
fn should_not_resolve_a_this_access_to_a_let_declaration() {
    let nodes = parse_tpl(
        "
        @let value = 1;
        {{this.value}}
      ",
    );
    let empty_matcher: SelectorMatcher<Vec<SimpleDirectiveMeta>> = SelectorMatcher::new();
    let binder = R3TargetBinder::new(Some(&empty_matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));
    let a::Node::BoundText(bt) = &nodes[1] else {
        panic!("expected BoundText");
    };
    let AST::Interpolation(interp) = &bt.value.ast else {
        panic!("expected Interpolation");
    };
    assert!(res.get_expression_target(&interp.expressions[0]).is_none());
}

#[test]
fn should_resolve_the_definition_node_of_let_declarations() {
    let nodes = parse_tpl(
        "
        @if (true) {
          @let one = 1;
        }

        @if (true) {
          @let two = 2;
        }
      ",
    );
    let empty_matcher: SelectorMatcher<Vec<SimpleDirectiveMeta>> = SelectorMatcher::new();
    let binder = R3TargetBinder::new(Some(&empty_matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));

    let a::Node::IfBlock(if1) = &nodes[0] else {
        panic!("expected first IfBlock");
    };
    let first_branch = &if1.branches[0];
    let a::Node::LetDeclaration(first_let) = &first_branch.children[0] else {
        panic!("expected first LetDeclaration");
    };

    let a::Node::IfBlock(if2) = &nodes[1] else {
        panic!("expected second IfBlock");
    };
    let second_branch = &if2.branches[0];
    let a::Node::LetDeclaration(second_let) = &second_branch.children[0] else {
        panic!("expected second LetDeclaration");
    };

    assert_eq!(
        res.get_definition_node_of_symbol(&TemplateEntity::LetDeclaration(first_let.clone())),
        Some(&ScopedNode::IfBlockBranch(first_branch.clone()))
    );
    assert_eq!(
        res.get_definition_node_of_symbol(&TemplateEntity::LetDeclaration(second_let.clone())),
        Some(&ScopedNode::IfBlockBranch(second_branch.clone()))
    );
}

#[test]
fn should_resolve_an_element_reference_without_a_directive_matcher() {
    let nodes = parse_tpl("<div #foo></div>");
    let binder: R3TargetBinder<'_, SimpleDirectiveMeta> = R3TargetBinder::new(None, None);
    let res = binder.bind(Target::from_template(nodes.clone()));
    let a::Node::Element(node) = &nodes[0] else {
        panic!("expected Element");
    };
    let reference = &node.references[0];
    let result = res.get_reference_target(reference);
    assert!(matches!(result, Some(ReferenceTarget::Element(el)) if el.name == "div"));
}

// describe('matching inputs to consuming directives')
#[test]
fn matching_inputs_should_work_for_bound_attributes() {
    let nodes = parse_tpl(r#"<div hasInput [inputBinding]="myValue"></div>"#);
    let matcher = make_selector_matcher();
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));
    let a::Node::Element(el) = &nodes[0] else {
        panic!("expected Element");
    };
    let consumer = res
        .get_consumer_of_binding(&BindingNode::BoundAttribute(el.inputs[0].clone()))
        .expect("expected consumer");
    assert!(matches!(consumer, BindingConsumer::Directive(d) if d.name == "HasInput"));
}

#[test]
fn matching_inputs_should_work_for_text_attributes_on_elements() {
    let nodes = parse_tpl(r#"<div hasInput inputBinding="text"></div>"#);
    let matcher = make_selector_matcher();
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));
    let a::Node::Element(el) = &nodes[0] else {
        panic!("expected Element");
    };
    let consumer = res
        .get_consumer_of_binding(&BindingNode::TextAttribute(el.attributes[1].clone()))
        .expect("expected consumer");
    assert!(matches!(consumer, BindingConsumer::Directive(d) if d.name == "HasInput"));
}

#[test]
fn matching_inputs_should_work_for_text_attributes_on_templates() {
    let nodes = parse_tpl(r#"<ng-template hasInput inputBinding="text"></ng-template>"#);
    let matcher = make_selector_matcher();
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));
    let a::Node::Template(tpl) = &nodes[0] else {
        panic!("expected Template");
    };
    let consumer = res
        .get_consumer_of_binding(&BindingNode::TextAttribute(tpl.attributes[1].clone()))
        .expect("expected consumer");
    assert!(matches!(consumer, BindingConsumer::Directive(d) if d.name == "HasInput"));
}

#[test]
fn matching_inputs_should_not_match_directives_on_attribute_bindings_with_the_same_name_as_an_input()
{
    let nodes = parse_tpl(r#"<ng-template [attr.sameSelectorAsInput]="123"></ng-template>"#);
    let matcher = make_selector_matcher();
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));
    let a::Node::Template(tpl) = &nodes[0] else {
        panic!("expected Template");
    };
    let consumer = res
        .get_consumer_of_binding(&BindingNode::BoundAttribute(tpl.inputs[0].clone()))
        .expect("expected consumer");
    assert_eq!(consumer, &BindingConsumer::Template(tpl.clone()));
}

#[test]
fn matching_inputs_should_bind_to_the_encompassing_node_when_no_directive_input_is_matched() {
    let nodes = parse_tpl("<span dir></span>");
    let matcher = make_selector_matcher();
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));
    let a::Node::Element(el) = &nodes[0] else {
        panic!("expected Element");
    };
    let consumer = res
        .get_consumer_of_binding(&BindingNode::TextAttribute(el.attributes[0].clone()))
        .expect("expected consumer");
    assert_eq!(consumer, &BindingConsumer::Element(el.clone()));
}

// describe('matching outputs to consuming directives')
#[test]
fn matching_outputs_should_work_for_bound_events() {
    let nodes = parse_tpl(r#"<div hasOutput (outputBinding)="myHandler($event)"></div>"#);
    let matcher = make_selector_matcher();
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));
    let a::Node::Element(el) = &nodes[0] else {
        panic!("expected Element");
    };
    let consumer = res
        .get_consumer_of_binding(&BindingNode::BoundEvent(el.outputs[0].clone()))
        .expect("expected consumer");
    assert!(matches!(consumer, BindingConsumer::Directive(d) if d.name == "HasOutput"));
}

#[test]
fn matching_outputs_should_bind_to_the_encompassing_node_when_no_directive_output_is_matched() {
    let nodes = parse_tpl(r#"<span dir (fakeOutput)="myHandler($event)"></span>"#);
    let matcher = make_selector_matcher();
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));
    let a::Node::Element(el) = &nodes[0] else {
        panic!("expected Element");
    };
    let consumer = res
        .get_consumer_of_binding(&BindingNode::BoundEvent(el.outputs[0].clone()))
        .expect("expected consumer");
    assert_eq!(consumer, &BindingConsumer::Element(el.clone()));
}

// describe('extracting defer blocks info')
#[test]
fn defer_info_should_extract_top_level_defer_blocks() {
    let nodes = parse_tpl(
        "
            @defer {<cmp-a />}
            @defer {<cmp-b />}
            <cmp-c />
          ",
    );
    let matcher = make_selector_matcher();
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let bound = binder.bind(Target::from_template(nodes));
    assert_eq!(bound.get_defer_blocks().len(), 2);
}

#[test]
fn defer_info_should_extract_nested_defer_blocks_and_associated_pipes() {
    let nodes = parse_tpl(
        "
            @defer {
              {{ name | pipeA }}
              @defer {
                {{ name | pipeB }}
              }
            } @loading {
              @defer {
                {{ name | pipeC }}
              }
              {{ name | loading }}
            } @placeholder {
              @defer {
                {{ name | pipeD }}
              }
              {{ name | placeholder }}
            } @error {
              @defer {
                {{ name | pipeE }}
              }
              {{ name | error }}
            }
            {{ name | pipeF }}
          ",
    );
    let matcher = make_selector_matcher();
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let bound = binder.bind(Target::from_template(nodes));

    assert_eq!(bound.get_defer_blocks().len(), 5);
    assert_eq!(
        bound.get_eagerly_used_pipes(),
        s_vec(&["placeholder", "loading", "error", "pipeF"])
    );
    assert_eq!(
        bound.get_used_pipes(),
        s_vec(&[
            "pipeA",
            "pipeB",
            "pipeD",
            "placeholder",
            "pipeC",
            "loading",
            "pipeE",
            "error",
            "pipeF",
        ])
    );
}

#[test]
fn defer_info_should_identify_pipes_used_after_a_nested_defer_block_as_being_lazy() {
    let nodes = parse_tpl(
        "
          @defer {
            {{ name | pipeA }}
            @defer {
              {{ name | pipeB }}
            }
            {{ name | pipeC }}
          }
          ",
    );
    let matcher = make_selector_matcher();
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let bound = binder.bind(Target::from_template(nodes));

    assert_eq!(bound.get_used_pipes(), s_vec(&["pipeA", "pipeB", "pipeC"]));
    assert!(bound.get_eagerly_used_pipes().is_empty());
}

#[test]
fn defer_info_should_extract_nested_defer_blocks_and_associated_directives() {
    let nodes = parse_tpl(
        "
            @defer {
              <img *a />
              @defer {
                <img *b />
              }
            } @loading {
              @defer {
                <img *c />
              }
              <img *loading />
            } @placeholder {
              @defer {
                <img *d />
              }
              <img *placeholder />
            } @error {
              @defer {
                <img *e />
              }
              <img *error />
            }
            <img *f />
          ",
    );
    let matcher = make_selector_matcher();
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let bound = binder.bind(Target::from_template(nodes));

    assert_eq!(bound.get_defer_blocks().len(), 5);

    let eager_dirs: Vec<String> = bound
        .get_eagerly_used_directives()
        .into_iter()
        .map(|d| d.name)
        .collect();
    assert_eq!(
        eager_dirs,
        s_vec(&["DirPlaceholder", "DirLoading", "DirError", "DirF"])
    );

    let all_dirs: Vec<String> = bound
        .get_used_directives()
        .into_iter()
        .map(|d| d.name)
        .collect();
    assert_eq!(
        all_dirs,
        s_vec(&[
            "DirA",
            "DirB",
            "DirD",
            "DirPlaceholder",
            "DirC",
            "DirLoading",
            "DirE",
            "DirError",
            "DirF",
        ])
    );
}

#[test]
fn defer_info_should_identify_directives_used_after_a_nested_defer_block_as_being_lazy() {
    let nodes = parse_tpl(
        "
          @defer {
            <img *a />
            @defer {<img *b />}
            <img *c />
          }
          ",
    );
    let matcher = make_selector_matcher();
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let bound = binder.bind(Target::from_template(nodes));

    let all_dirs: Vec<String> = bound
        .get_used_directives()
        .into_iter()
        .map(|d| d.name)
        .collect();
    let eager_dirs: Vec<String> = bound
        .get_eagerly_used_directives()
        .into_iter()
        .map(|d| d.name)
        .collect();

    assert_eq!(all_dirs, s_vec(&["DirA", "DirB", "DirC"]));
    assert!(eager_dirs.is_empty());
}

#[test]
fn defer_info_should_track_enclosing_defer_blocks_for_pipes() {
    #[derive(Default)]
    struct PipeCollector {
        pipes: Vec<BindingPipe>,
    }
    impl RecursiveAstVisitor for PipeCollector {
        fn visit_pipe(&mut self, ast: &BindingPipe) {
            self.pipes.push(ast.clone());
            walk_ast(self, &AST::BindingPipe(ast.clone()));
        }
    }
    impl a::RecursiveVisitor for PipeCollector {
        fn visit_bound_text(&mut self, text: &a::BoundText) {
            RecursiveAstVisitor::visit(self, &text.value.ast);
        }
    }

    let nodes = parse_tpl(
        "
          {{ 'outside' | pipeA }}
          @defer (name blockA) {
            {{ 'in A' | pipeB }}
            @defer (name blockB) {
              {{ 'in B' | pipeC }}
            }
          }
        ",
    );
    let matcher = make_selector_matcher();
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let bound = binder.bind(Target::from_template(nodes.clone()));
    let defer_blocks = bound.get_defer_blocks();
    assert_eq!(defer_blocks.len(), 2);

    let mut collector = PipeCollector::default();
    a::walk_nodes(&mut collector, &nodes);

    let pipe_a = collector
        .pipes
        .iter()
        .find(|p| p.name == "pipeA")
        .unwrap();
    let pipe_b = collector
        .pipes
        .iter()
        .find(|p| p.name == "pipeB")
        .unwrap();
    let pipe_c = collector
        .pipes
        .iter()
        .find(|p| p.name == "pipeC")
        .unwrap();

    assert!(bound.get_defer_blocks_of_pipe(pipe_a).is_empty());
    assert_eq!(
        bound.get_defer_blocks_of_pipe(pipe_b),
        vec![defer_blocks[0].clone()]
    );
    assert_eq!(
        bound.get_defer_blocks_of_pipe(pipe_c),
        vec![defer_blocks[0].clone(), defer_blocks[1].clone()]
    );
}

#[test]
fn defer_info_should_track_enclosing_defer_blocks_for_element_and_template_nodes() {
    let nodes = parse_tpl(
        r#"
          <div id="outside"></div>
          @defer (name blockA) {
            <div id="insideA"></div>
            <div *a id="templateInsideA"></div>
            @defer (name blockB) {
              <div id="insideB"></div>
            }
          }
        "#,
    );
    let matcher = make_selector_matcher();
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let bound = binder.bind(Target::from_template(nodes.clone()));
    let defer_blocks = bound.get_defer_blocks();
    assert_eq!(defer_blocks.len(), 2);

    let a::Node::Element(div_outside) = &nodes[0] else {
        panic!("expected divOutside");
    };
    let a::Node::DeferredBlock(block_a) = &nodes[1] else {
        panic!("expected blockA");
    };
    let a::Node::Element(div_inside_a) = &block_a.children[0] else {
        panic!("expected divInsideA");
    };
    let a::Node::Template(template_inside_a) = &block_a.children[1] else {
        panic!("expected templateInsideA");
    };
    let a::Node::DeferredBlock(block_b) = &block_a.children[2] else {
        panic!("expected blockB");
    };
    let a::Node::Element(div_inside_b) = &block_b.children[0] else {
        panic!("expected divInsideB");
    };

    assert!(
        bound
            .get_defer_blocks_of_node(&DirectiveOwner::Element(div_outside.clone()))
            .is_empty()
    );
    assert_eq!(
        bound.get_defer_blocks_of_node(&DirectiveOwner::Element(div_inside_a.clone())),
        vec![defer_blocks[0].clone()]
    );
    assert_eq!(
        bound.get_defer_blocks_of_node(&DirectiveOwner::Template(template_inside_a.clone())),
        vec![defer_blocks[0].clone()]
    );
    assert_eq!(
        bound.get_defer_blocks_of_node(&DirectiveOwner::Element(div_inside_b.clone())),
        vec![defer_blocks[0].clone(), defer_blocks[1].clone()]
    );
}

fn check_viewport_trigger_target(html: &str, expected_tag: Option<&str>) {
    let nodes = parse_tpl(html);
    let matcher = make_selector_matcher();
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let bound = binder.bind(Target::from_template(nodes));
    let block = &bound.get_defer_blocks()[0];
    let vp = block
        .triggers
        .viewport
        .as_ref()
        .expect("expected viewport trigger");
    let trigger_el =
        bound.get_deferred_trigger_target(block, &a::DeferredTrigger::Viewport(vp.clone()));
    assert_eq!(trigger_el.as_ref().map(|el| el.name.as_str()), expected_tag);
}

#[test]
fn defer_info_should_identify_a_trigger_element_that_is_a_parent_of_the_deferred_block() {
    check_viewport_trigger_target(
        "
          <div #trigger>
            @defer (on viewport(trigger)) {}
          </div>
          ",
        Some("div"),
    );
}

#[test]
fn defer_info_should_identify_a_trigger_element_outside_of_the_deferred_block() {
    check_viewport_trigger_target(
        "
            <div>
              @defer (on viewport(trigger)) {}
            </div>

            <div>
              <div>
                <button #trigger></button>
              </div>
            </div>
          ",
        Some("button"),
    );
}

#[test]
fn defer_info_should_identify_a_trigger_element_in_a_parent_embedded_view() {
    check_viewport_trigger_target(
        r#"
            <div *ngFor="let item of items">
              <button #trigger></button>

              <div *ngFor="let child of item.children">
                <div *ngFor="let grandchild of child.children">
                  @defer (on viewport(trigger)) {}
                </div>
              </div>
            </div>
          "#,
        Some("button"),
    );
}

#[test]
fn defer_info_should_identify_a_trigger_element_inside_the_placeholder() {
    check_viewport_trigger_target(
        "
            @defer (on viewport(trigger)) {
              main
            } @placeholder {
              <button #trigger></button>
            }
          ",
        Some("button"),
    );
}

#[test]
fn defer_info_should_not_identify_a_trigger_inside_the_main_content_block() {
    check_viewport_trigger_target(
        "
            @defer (on viewport(trigger)) {<button #trigger></button>}
          ",
        None,
    );
}

#[test]
fn defer_info_should_identify_a_trigger_element_on_a_component() {
    check_viewport_trigger_target(
        "
            @defer (on viewport(trigger)) {}

            <comp #trigger/>
          ",
        Some("comp"),
    );
}

#[test]
fn defer_info_should_identify_a_trigger_element_on_a_directive() {
    check_viewport_trigger_target(
        r#"
            @defer (on viewport(trigger)) {}

            <button dir #trigger="dir"></button>
          "#,
        Some("button"),
    );
}

#[test]
fn defer_info_should_identify_an_implicit_trigger_inside_the_placeholder_block() {
    check_viewport_trigger_target(
        "
          <div #trigger>
            @defer (on viewport) {} @placeholder {<button></button>}
          </div>
          ",
        Some("button"),
    );
}

#[test]
fn defer_info_should_identify_an_implicit_trigger_inside_the_placeholder_block_with_comments() {
    check_viewport_trigger_target(
        "
            @defer (on viewport) {
              main
            } @placeholder {
              <!-- before -->
              <button #trigger></button>
              <!-- after -->
            }
          ",
        Some("button"),
    );
}

#[test]
fn defer_info_should_not_identify_an_implicit_trigger_if_the_placeholder_has_multiple_root_nodes() {
    check_viewport_trigger_target(
        "
            <div #trigger>
              @defer (on viewport) {} @placeholder {<button></button><div></div>}
            </div>
            ",
        None,
    );
}

#[test]
fn defer_info_should_not_identify_an_implicit_trigger_if_there_is_no_placeholder() {
    check_viewport_trigger_target(
        "
          <div #trigger>
            @defer (on viewport) {}
            <button></button>
          </div>
          ",
        None,
    );
}

#[test]
fn defer_info_should_not_identify_an_implicit_trigger_if_the_placeholder_has_a_single_root_text_node()
{
    check_viewport_trigger_target(
        "
              <div #trigger>
                @defer (on viewport) {} @placeholder {hello}
              </div>
              ",
        None,
    );
}

#[test]
fn defer_info_should_not_identify_a_trigger_inside_a_sibling_embedded_view() {
    check_viewport_trigger_target(
        r#"
            <div *ngIf="cond">
              <button #trigger></button>
            </div>

            @defer (on viewport(trigger)) {}
          "#,
        None,
    );
}

#[test]
fn defer_info_should_not_identify_a_trigger_element_in_an_embedded_view_inside_the_placeholder() {
    check_viewport_trigger_target(
        r#"
            @defer (on viewport(trigger)) {
              main
            } @placeholder {
              <div *ngIf="cond"><button #trigger></button></div>
            }
          "#,
        None,
    );
}

#[test]
fn defer_info_should_not_identify_a_trigger_element_inside_a_deferred_block_within_the_placeholder()
{
    check_viewport_trigger_target(
        "
                @defer (on viewport(trigger)) {
                  main
                } @placeholder {
                  @defer {
                    <button #trigger></button>
                  }
                }
              ",
        None,
    );
}

#[test]
fn defer_info_should_not_identify_a_trigger_element_on_a_template() {
    check_viewport_trigger_target(
        "
            @defer (on viewport(trigger)) {}

            <ng-template #trigger></ng-template>
          ",
        None,
    );
}

// describe('used pipes')
#[test]
fn used_pipes_should_record_pipes_used_in_interpolations() {
    let nodes = parse_tpl("{{value|date}}");
    let matcher = make_selector_matcher();
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let res = binder.bind(Target::from_template(nodes));
    assert_eq!(res.get_used_pipes(), s_vec(&["date"]));
}

#[test]
fn used_pipes_should_record_pipes_used_in_bound_attributes() {
    let nodes = parse_tpl(r#"<person [age]="age|number"></person>"#);
    let matcher = make_selector_matcher();
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let res = binder.bind(Target::from_template(nodes));
    assert_eq!(res.get_used_pipes(), s_vec(&["number"]));
}

#[test]
fn used_pipes_should_record_pipes_used_in_bound_template_attributes() {
    let nodes = parse_tpl(r#"<ng-template [ngIf]="obs|async"></ng-template>"#);
    let matcher = make_selector_matcher();
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let res = binder.bind(Target::from_template(nodes));
    assert_eq!(res.get_used_pipes(), s_vec(&["async"]));
}

#[test]
fn used_pipes_should_record_pipes_used_in_icus() {
    let nodes = parse_tpl(
        "<span i18n>{count|number, plural,
            =1 { {{value|date}} }
          }</span>",
    );
    let matcher = make_selector_matcher();
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let res = binder.bind(Target::from_template(nodes));
    assert_eq!(res.get_used_pipes(), s_vec(&["number", "date"]));
}

// describe('directive de-duplication')
fn format_matches(matches: &[SimpleDirectiveMeta]) -> Vec<String> {
    matches
        .iter()
        .map(|dir| {
            let src = match dir.match_source {
                MatchSource::Selector => "Selector",
                MatchSource::HostDirective => "HostDirective",
            };
            format!("{}:{src}", dir.name)
        })
        .collect()
}

#[test]
fn dedup_should_give_precedence_to_template_matched_directive_over_host_directive_match() {
    let mut matcher = SelectorMatcher::new();
    let host_dir = make_directive_meta(MakeDirectiveConfig {
        name: "HostDir",
        selector: Some("[dir]"),
        match_source: MatchSource::HostDirective,
        ..MakeDirectiveConfig::default()
    });
    let mut selector_host_dir = host_dir.clone();
    selector_host_dir.match_source = MatchSource::Selector;

    matcher.add_selectables(&CssSelector::parse("[dir]").unwrap(), vec![selector_host_dir]);
    matcher.add_selectables(
        &CssSelector::parse("[dir]").unwrap(),
        vec![
            make_directive_meta(MakeDirectiveConfig {
                name: "Dir",
                selector: Some("[dir]"),
                ..MakeDirectiveConfig::default()
            }),
            host_dir,
        ],
    );

    let nodes = parse_tpl("<div dir></div>");
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));
    let a::Node::Element(element) = &nodes[0] else {
        panic!("expected Element");
    };
    let directives = res
        .get_directives_of_node(&DirectiveOwner::Element(element.clone()))
        .unwrap();

    assert_eq!(
        format_matches(directives),
        s_vec(&["HostDir:Selector", "Dir:Selector"])
    );
}

#[test]
fn dedup_should_deduplicate_directives_that_match_multiple_times_as_host_directives() {
    let mut matcher = SelectorMatcher::new();
    let host_dir = make_directive_meta(MakeDirectiveConfig {
        name: "HostDir",
        selector: None,
        match_source: MatchSource::HostDirective,
        ..MakeDirectiveConfig::default()
    });
    let one_dir = make_directive_meta(MakeDirectiveConfig {
        name: "OneDir",
        selector: Some("[dir]"),
        ..MakeDirectiveConfig::default()
    });
    let two_dir = make_directive_meta(MakeDirectiveConfig {
        name: "TwoDir",
        selector: Some("[dir]"),
        ..MakeDirectiveConfig::default()
    });
    matcher.add_selectables(
        &CssSelector::parse("[dir]").unwrap(),
        vec![one_dir, host_dir.clone()],
    );
    matcher.add_selectables(
        &CssSelector::parse("[dir]").unwrap(),
        vec![two_dir, host_dir],
    );

    let nodes = parse_tpl("<div dir></div>");
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));
    let a::Node::Element(element) = &nodes[0] else {
        panic!("expected Element");
    };
    let directives = res
        .get_directives_of_node(&DirectiveOwner::Element(element.clone()))
        .unwrap();

    assert_eq!(
        format_matches(directives),
        s_vec(&["OneDir:Selector", "HostDir:HostDirective", "TwoDir:Selector"])
    );
}

#[test]
fn dedup_should_merge_the_inputs_of_duplicated_host_directives() {
    let mut matcher = SelectorMatcher::new();
    let host_dir = make_directive_meta(MakeDirectiveConfig {
        name: "HostDir",
        selector: None,
        match_source: MatchSource::HostDirective,
        ..MakeDirectiveConfig::default()
    });
    let one_dir = make_directive_meta(MakeDirectiveConfig {
        name: "OneDir",
        selector: Some("[dir]"),
        ..MakeDirectiveConfig::default()
    });
    let two_dir = make_directive_meta(MakeDirectiveConfig {
        name: "TwoDir",
        selector: Some("[dir]"),
        ..MakeDirectiveConfig::default()
    });
    let mut host1 = host_dir.clone();
    host1.inputs = ClassPropertyMapping::from_mapped_object([("one", "one")]);
    let mut host2 = host_dir;
    host2.inputs = ClassPropertyMapping::from_mapped_object([("two", "twoAlias")]);

    matcher.add_selectables(&CssSelector::parse("[dir]").unwrap(), vec![one_dir, host1]);
    matcher.add_selectables(&CssSelector::parse("[dir]").unwrap(), vec![two_dir, host2]);

    let nodes = parse_tpl("<div dir></div>");
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));
    let a::Node::Element(element) = &nodes[0] else {
        panic!("expected Element");
    };
    let owner = DirectiveOwner::Element(element.clone());
    let merged_host = res
        .get_directives_of_node(&owner)
        .unwrap()
        .iter()
        .find(|d| d.name == "HostDir")
        .unwrap();

    assert_eq!(merged_host.match_source, MatchSource::HostDirective);
    let expected: IndexMap<String, String> = [
        ("one".to_string(), "one".to_string()),
        ("two".to_string(), "twoAlias".to_string()),
    ]
    .into_iter()
    .collect();
    assert_eq!(merged_host.inputs.to_direct_mapped_object(), expected);
    assert!(res.get_conflicting_host_directive_bindings(&owner).is_none());
}

#[test]
fn dedup_should_merge_the_outputs_of_duplicated_host_directives() {
    let mut matcher = SelectorMatcher::new();
    let host_dir = make_directive_meta(MakeDirectiveConfig {
        name: "HostDir",
        selector: None,
        match_source: MatchSource::HostDirective,
        ..MakeDirectiveConfig::default()
    });
    let one_dir = make_directive_meta(MakeDirectiveConfig {
        name: "OneDir",
        selector: Some("[dir]"),
        ..MakeDirectiveConfig::default()
    });
    let two_dir = make_directive_meta(MakeDirectiveConfig {
        name: "TwoDir",
        selector: Some("[dir]"),
        ..MakeDirectiveConfig::default()
    });
    let mut host1 = host_dir.clone();
    host1.outputs = ClassPropertyMapping::from_mapped_object([("one", "one")]);
    let mut host2 = host_dir;
    host2.outputs = ClassPropertyMapping::from_mapped_object([("two", "twoAlias")]);

    matcher.add_selectables(&CssSelector::parse("[dir]").unwrap(), vec![one_dir, host1]);
    matcher.add_selectables(&CssSelector::parse("[dir]").unwrap(), vec![two_dir, host2]);

    let nodes = parse_tpl("<div dir></div>");
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));
    let a::Node::Element(element) = &nodes[0] else {
        panic!("expected Element");
    };
    let owner = DirectiveOwner::Element(element.clone());
    let merged_host = res
        .get_directives_of_node(&owner)
        .unwrap()
        .iter()
        .find(|d| d.name == "HostDir")
        .unwrap();

    assert_eq!(merged_host.match_source, MatchSource::HostDirective);
    let expected: IndexMap<String, String> = [
        ("one".to_string(), "one".to_string()),
        ("two".to_string(), "twoAlias".to_string()),
    ]
    .into_iter()
    .collect();
    assert_eq!(merged_host.outputs.to_direct_mapped_object(), expected);
    assert!(res.get_conflicting_host_directive_bindings(&owner).is_none());
}

#[test]
fn dedup_should_capture_conflicting_input_bindings_in_host_directives() {
    let mut matcher = SelectorMatcher::new();
    let host_dir = make_directive_meta(MakeDirectiveConfig {
        name: "HostDir",
        selector: None,
        match_source: MatchSource::HostDirective,
        ..MakeDirectiveConfig::default()
    });
    let one_dir = make_directive_meta(MakeDirectiveConfig {
        name: "OneDir",
        selector: Some("[dir]"),
        ..MakeDirectiveConfig::default()
    });
    let two_dir = make_directive_meta(MakeDirectiveConfig {
        name: "TwoDir",
        selector: Some("[dir]"),
        ..MakeDirectiveConfig::default()
    });
    let mut host1 = host_dir.clone();
    host1.inputs = ClassPropertyMapping::from_mapped_object([("one", "one")]);
    let mut host2 = host_dir;
    host2.inputs = ClassPropertyMapping::from_mapped_object([("one", "oneAlias")]);

    matcher.add_selectables(&CssSelector::parse("[dir]").unwrap(), vec![one_dir, host1]);
    matcher.add_selectables(&CssSelector::parse("[dir]").unwrap(), vec![two_dir, host2]);

    let nodes = parse_tpl("<div dir></div>");
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));
    let a::Node::Element(element) = &nodes[0] else {
        panic!("expected Element");
    };
    let owner = DirectiveOwner::Element(element.clone());
    let merged_host = res
        .get_directives_of_node(&owner)
        .unwrap()
        .iter()
        .find(|d| d.name == "HostDir")
        .unwrap();
    let conflict = &res.get_conflicting_host_directive_bindings(&owner).unwrap()[0];

    assert_eq!(merged_host.match_source, MatchSource::HostDirective);
    let expected: IndexMap<String, String> = [("one".to_string(), "one".to_string())]
        .into_iter()
        .collect();
    assert_eq!(merged_host.inputs.to_direct_mapped_object(), expected);
    assert_eq!(conflict.kind, ConflictingBindingKind::Input);
    assert_eq!(conflict.class_property_name, "one");
    let aliases: Vec<String> = conflict.conflicting_aliases.iter().cloned().collect();
    assert_eq!(aliases, s_vec(&["one", "oneAlias"]));
}

#[test]
fn dedup_should_not_capture_conflicting_input_bindings_if_they_are_equivalent() {
    let mut matcher = SelectorMatcher::new();
    let host_dir = make_directive_meta(MakeDirectiveConfig {
        name: "HostDir",
        selector: None,
        match_source: MatchSource::HostDirective,
        ..MakeDirectiveConfig::default()
    });
    let one_dir = make_directive_meta(MakeDirectiveConfig {
        name: "OneDir",
        selector: Some("[dir]"),
        ..MakeDirectiveConfig::default()
    });
    let two_dir = make_directive_meta(MakeDirectiveConfig {
        name: "TwoDir",
        selector: Some("[dir]"),
        ..MakeDirectiveConfig::default()
    });
    let mut host1 = host_dir.clone();
    host1.inputs = ClassPropertyMapping::from_mapped_object([("one", "oneAlias")]);
    let mut host2 = host_dir;
    host2.inputs = ClassPropertyMapping::from_mapped_object([("one", "oneAlias")]);

    matcher.add_selectables(&CssSelector::parse("[dir]").unwrap(), vec![one_dir, host1]);
    matcher.add_selectables(&CssSelector::parse("[dir]").unwrap(), vec![two_dir, host2]);

    let nodes = parse_tpl("<div dir></div>");
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));
    let a::Node::Element(element) = &nodes[0] else {
        panic!("expected Element");
    };
    let owner = DirectiveOwner::Element(element.clone());
    let merged_host = res
        .get_directives_of_node(&owner)
        .unwrap()
        .iter()
        .find(|d| d.name == "HostDir")
        .unwrap();

    assert_eq!(merged_host.match_source, MatchSource::HostDirective);
    let expected: IndexMap<String, String> = [("one".to_string(), "oneAlias".to_string())]
        .into_iter()
        .collect();
    assert_eq!(merged_host.inputs.to_direct_mapped_object(), expected);
    assert!(res.get_conflicting_host_directive_bindings(&owner).is_none());
}

#[test]
fn dedup_should_capture_conflicting_output_bindings_in_host_directives() {
    let mut matcher = SelectorMatcher::new();
    let host_dir = make_directive_meta(MakeDirectiveConfig {
        name: "HostDir",
        selector: None,
        match_source: MatchSource::HostDirective,
        ..MakeDirectiveConfig::default()
    });
    let one_dir = make_directive_meta(MakeDirectiveConfig {
        name: "OneDir",
        selector: Some("[dir]"),
        ..MakeDirectiveConfig::default()
    });
    let two_dir = make_directive_meta(MakeDirectiveConfig {
        name: "TwoDir",
        selector: Some("[dir]"),
        ..MakeDirectiveConfig::default()
    });
    let mut host1 = host_dir.clone();
    host1.outputs = ClassPropertyMapping::from_mapped_object([("one", "one")]);
    let mut host2 = host_dir;
    host2.outputs = ClassPropertyMapping::from_mapped_object([("one", "oneAlias")]);

    matcher.add_selectables(&CssSelector::parse("[dir]").unwrap(), vec![one_dir, host1]);
    matcher.add_selectables(&CssSelector::parse("[dir]").unwrap(), vec![two_dir, host2]);

    let nodes = parse_tpl("<div dir></div>");
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));
    let a::Node::Element(element) = &nodes[0] else {
        panic!("expected Element");
    };
    let owner = DirectiveOwner::Element(element.clone());
    let merged_host = res
        .get_directives_of_node(&owner)
        .unwrap()
        .iter()
        .find(|d| d.name == "HostDir")
        .unwrap();
    let conflict = &res.get_conflicting_host_directive_bindings(&owner).unwrap()[0];

    assert_eq!(merged_host.match_source, MatchSource::HostDirective);
    let expected: IndexMap<String, String> = [("one".to_string(), "one".to_string())]
        .into_iter()
        .collect();
    assert_eq!(merged_host.outputs.to_direct_mapped_object(), expected);
    assert_eq!(conflict.kind, ConflictingBindingKind::Output);
    assert_eq!(conflict.class_property_name, "one");
    let aliases: Vec<String> = conflict.conflicting_aliases.iter().cloned().collect();
    assert_eq!(aliases, s_vec(&["one", "oneAlias"]));
}

#[test]
fn dedup_should_not_capture_conflicting_output_bindings_if_they_are_equivalent() {
    let mut matcher = SelectorMatcher::new();
    let host_dir = make_directive_meta(MakeDirectiveConfig {
        name: "HostDir",
        selector: None,
        match_source: MatchSource::HostDirective,
        ..MakeDirectiveConfig::default()
    });
    let one_dir = make_directive_meta(MakeDirectiveConfig {
        name: "OneDir",
        selector: Some("[dir]"),
        ..MakeDirectiveConfig::default()
    });
    let two_dir = make_directive_meta(MakeDirectiveConfig {
        name: "TwoDir",
        selector: Some("[dir]"),
        ..MakeDirectiveConfig::default()
    });
    let mut host1 = host_dir.clone();
    host1.outputs = ClassPropertyMapping::from_mapped_object([("one", "oneAlias")]);
    let mut host2 = host_dir;
    host2.outputs = ClassPropertyMapping::from_mapped_object([("one", "oneAlias")]);

    matcher.add_selectables(&CssSelector::parse("[dir]").unwrap(), vec![one_dir, host1]);
    matcher.add_selectables(&CssSelector::parse("[dir]").unwrap(), vec![two_dir, host2]);

    let nodes = parse_tpl("<div dir></div>");
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let res = binder.bind(Target::from_template(nodes.clone()));
    let a::Node::Element(element) = &nodes[0] else {
        panic!("expected Element");
    };
    let owner = DirectiveOwner::Element(element.clone());
    let merged_host = res
        .get_directives_of_node(&owner)
        .unwrap()
        .iter()
        .find(|d| d.name == "HostDir")
        .unwrap();

    assert_eq!(merged_host.match_source, MatchSource::HostDirective);
    let expected: IndexMap<String, String> = [("one".to_string(), "oneAlias".to_string())]
        .into_iter()
        .collect();
    assert_eq!(merged_host.outputs.to_direct_mapped_object(), expected);
    assert!(res.get_conflicting_host_directive_bindings(&owner).is_none());
}

#[test]
fn dedup_should_match_foreign_components_by_tag_name() {
    let nodes = parse_tpl("<FancyButton></FancyButton>");
    let mut registry = HashMap::new();
    registry.insert(
        "FancyButton".to_string(),
        vec![ForeignComponentMeta::new("FancyButton")],
    );
    let foreign_matcher = SelectorlessMatcher::new(registry);
    let empty_matcher: SelectorMatcher<Vec<SimpleDirectiveMeta>> = SelectorMatcher::new();

    let binder = R3TargetBinder::new(Some(&empty_matcher), Some(&foreign_matcher));
    let res = binder.bind(Target::from_template(nodes.clone()));

    let a::Node::Element(el) = &nodes[0] else {
        panic!("expected Element");
    };
    let foreign_comp = res
        .get_foreign_component(el)
        .expect("expected foreign component");
    assert_eq!(foreign_comp.name, "FancyButton");
}

#[test]
#[should_panic(
    expected = "Conflict: Element 'comp' matches both an Angular directive and a foreign component."
)]
fn dedup_should_throw_an_error_when_tag_matches_both_directive_and_foreign_component() {
    let nodes = parse_tpl("<comp></comp>");
    let mut registry = HashMap::new();
    registry.insert("comp".to_string(), vec![ForeignComponentMeta::new("comp")]);
    let foreign_matcher = SelectorlessMatcher::new(registry);
    let matcher = make_selector_matcher();

    let binder = R3TargetBinder::new(Some(&matcher), Some(&foreign_matcher));
    let _ = binder.bind(Target::from_template(nodes));
}

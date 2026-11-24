//! 1:1 port of `@angular/compiler/test/render3/r3_template_transform_spec.ts`.

use pretty_assertions::assert_eq;

use ngrs_compiler::expression_parser::{AST, BindingType, ParsedEventType};
use ngrs_compiler::render3::r3_ast as t;

use super::util::{
    ParseR3Options, parse_r3 as parse, parse_r3_with_options, try_parse_r3, unparse,
};

#[derive(Debug, Clone, PartialEq)]
enum HVal {
    Str(String),
    Int(i64),
    Null,
}

impl From<&str> for HVal {
    fn from(s: &str) -> Self {
        Self::Str(s.to_string())
    }
}

impl From<String> for HVal {
    fn from(s: String) -> Self {
        Self::Str(s)
    }
}

impl From<Option<String>> for HVal {
    fn from(opt: Option<String>) -> Self {
        opt.map_or(Self::Null, Self::Str)
    }
}

impl From<i64> for HVal {
    fn from(v: i64) -> Self {
        Self::Int(v)
    }
}

impl From<BindingType> for HVal {
    fn from(bt: BindingType) -> Self {
        Self::Int(bt as i64)
    }
}

impl From<ParsedEventType> for HVal {
    fn from(et: ParsedEventType) -> Self {
        Self::Int(et as i64)
    }
}

macro_rules! hrow {
    ($($item:expr),* $(,)?) => {
        vec![$(HVal::from($item)),*]
    };
}

fn f64_to_hval(v: f64) -> HVal {
    #[allow(clippy::cast_possible_truncation)]
    HVal::Int(v as i64)
}

#[derive(Default)]
struct R3AstHumanizer {
    result: Vec<Vec<HVal>>,
}

impl t::Visitor for R3AstHumanizer {
    type Result = ();

    fn visit_element(&mut self, element: &t::Element) {
        let mut res = vec![HVal::from("Element"), HVal::from(element.name.as_str())];
        if element.is_self_closing {
            res.push(HVal::from("#selfClosing"));
        }
        self.result.push(res);
        for attr in &element.attributes {
            attr.visit(self);
        }
        for input in &element.inputs {
            input.visit(self);
        }
        for output in &element.outputs {
            output.visit(self);
        }
        for r in &element.references {
            r.visit(self);
        }
        t::visit_all(self, &element.children);
    }

    fn visit_template(&mut self, template: &t::Template) {
        let mut res = vec![HVal::from("Template")];
        if template.is_self_closing {
            res.push(HVal::from("#selfClosing"));
        }
        self.result.push(res);
        for attr in &template.attributes {
            attr.visit(self);
        }
        for input in &template.inputs {
            input.visit(self);
        }
        for output in &template.outputs {
            output.visit(self);
        }
        for ta in &template.template_attrs {
            ta.visit(self);
        }
        for r in &template.references {
            r.visit(self);
        }
        for v in &template.variables {
            v.visit(self);
        }
        t::visit_all(self, &template.children);
    }

    fn visit_content(&mut self, content: &t::Content) {
        let mut res = vec![
            HVal::from("Content"),
            HVal::from(content.selector.as_str()),
        ];
        if content.is_self_closing {
            res.push(HVal::from("#selfClosing"));
        }
        self.result.push(res);
        for attr in &content.attributes {
            attr.visit(self);
        }
        t::visit_all(self, &content.children);
    }

    fn visit_content_block(&mut self, block: &t::ContentBlock) {
        self.result
            .push(vec![HVal::from("ContentBlock"), HVal::from(block.name.as_str())]);
        for v in &block.variables {
            v.visit(self);
        }
        t::visit_all(self, &block.children);
    }

    fn visit_variable(&mut self, variable: &t::Variable) {
        self.result.push(vec![
            HVal::from("Variable"),
            HVal::from(variable.name.as_str()),
            HVal::from(variable.value.as_str()),
        ]);
    }

    fn visit_reference(&mut self, reference: &t::Reference) {
        self.result.push(vec![
            HVal::from("Reference"),
            HVal::from(reference.name.as_str()),
            HVal::from(reference.value.as_str()),
        ]);
    }

    fn visit_text_attribute(&mut self, attribute: &t::TextAttribute) {
        self.result.push(vec![
            HVal::from("TextAttribute"),
            HVal::from(attribute.name.as_str()),
            HVal::from(attribute.value.as_str()),
        ]);
    }

    fn visit_bound_attribute(&mut self, attribute: &t::BoundAttribute) {
        self.result.push(vec![
            HVal::from("BoundAttribute"),
            HVal::from(attribute.r#type),
            HVal::from(attribute.name.as_str()),
            HVal::from(unparse(&attribute.value.ast)),
        ]);
    }

    fn visit_bound_event(&mut self, event: &t::BoundEvent) {
        self.result.push(vec![
            HVal::from("BoundEvent"),
            HVal::from(event.r#type),
            HVal::from(event.name.as_str()),
            HVal::from(event.target.clone()),
            HVal::from(unparse(&event.handler.ast)),
        ]);
    }

    fn visit_text(&mut self, text: &t::Text) {
        self.result
            .push(vec![HVal::from("Text"), HVal::from(text.value.as_str())]);
    }

    fn visit_bound_text(&mut self, text: &t::BoundText) {
        self.result.push(vec![
            HVal::from("BoundText"),
            HVal::from(unparse(&text.value.ast)),
        ]);
    }

    fn visit_icu(&mut self, _icu: &t::Icu) {}

    fn visit_deferred_block(&mut self, deferred: &t::DeferredBlock) {
        self.result.push(vec![HVal::from("DeferredBlock")]);
        deferred.visit_all(self);
    }

    fn visit_switch_block(&mut self, block: &t::SwitchBlock) {
        self.result.push(vec![
            HVal::from("SwitchBlock"),
            HVal::from(unparse(&block.expression.ast)),
        ]);
        for g in &block.groups {
            g.visit(self);
        }
        if let Some(ex) = &block.exhaustive_check {
            ex.visit(self);
        }
    }

    fn visit_switch_block_case(&mut self, block: &t::SwitchBlockCase) {
        self.result.push(vec![
            HVal::from("SwitchBlockCase"),
            HVal::from(block.expression.as_ref().map(|e| unparse(&e.ast))),
        ]);
    }

    fn visit_switch_block_case_group(&mut self, block: &t::SwitchBlockCaseGroup) {
        self.result.push(vec![HVal::from("SwitchBlockCaseGroup")]);
        for c in &block.cases {
            c.visit(self);
        }
        t::visit_all(self, &block.children);
    }

    fn visit_switch_exhaustive_check(&mut self, _block: &t::SwitchExhaustiveCheck) {
        self.result.push(vec![HVal::from("SwitchExhaustiveCheck")]);
    }

    fn visit_for_loop_block(&mut self, block: &t::ForLoopBlock) {
        let mut res = vec![
            HVal::from("ForLoopBlock"),
            HVal::from(unparse(&block.expression.ast)),
        ];
        if let Some(track_by) = &block.track_by {
            res.push(HVal::from(unparse(&track_by.ast)));
        }
        self.result.push(res);
        block.item.visit(self);
        for v in &block.context_variables {
            v.visit(self);
        }
        t::visit_all(self, &block.children);
        if let Some(empty) = &block.empty {
            empty.visit(self);
        }
    }

    fn visit_for_loop_block_empty(&mut self, block: &t::ForLoopBlockEmpty) {
        self.result.push(vec![HVal::from("ForLoopBlockEmpty")]);
        t::visit_all(self, &block.children);
    }

    fn visit_if_block(&mut self, block: &t::IfBlock) {
        self.result.push(vec![HVal::from("IfBlock")]);
        for b in &block.branches {
            b.visit(self);
        }
    }

    fn visit_if_block_branch(&mut self, block: &t::IfBlockBranch) {
        self.result.push(vec![
            HVal::from("IfBlockBranch"),
            HVal::from(block.expression.as_ref().map(|e| unparse(&e.ast))),
        ]);
        if let Some(alias) = &block.expression_alias {
            alias.visit(self);
        }
        t::visit_all(self, &block.children);
    }

    fn visit_boundary_block(&mut self, block: &t::BoundaryBlock) {
        self.result.push(vec![HVal::from("BoundaryBlock")]);
        t::visit_all(self, &block.children);
        for err in &block.error_blocks {
            err.visit(self);
        }
    }

    fn visit_boundary_error_block(&mut self, block: &t::BoundaryErrorBlock) {
        self.result.push(vec![
            HVal::from("BoundaryErrorBlock"),
            HVal::from(block.expression.as_ref().map(unparse)),
        ]);
        for v in &block.context_variables {
            v.visit(self);
        }
        t::visit_all(self, &block.children);
    }

    fn visit_deferred_trigger(&mut self, trigger: &t::DeferredTrigger) {
        match trigger {
            t::DeferredTrigger::Bound(b) => {
                self.result.push(vec![
                    HVal::from("BoundDeferredTrigger"),
                    HVal::from(unparse(&b.value.ast)),
                ]);
            }
            t::DeferredTrigger::Immediate(_) => {
                self.result
                    .push(vec![HVal::from("ImmediateDeferredTrigger")]);
            }
            t::DeferredTrigger::Hover(h) => {
                self.result.push(vec![
                    HVal::from("HoverDeferredTrigger"),
                    HVal::from(h.reference.clone()),
                ]);
            }
            t::DeferredTrigger::Idle(idle) => {
                if let Some(timeout) = idle.timeout {
                    self.result.push(vec![
                        HVal::from("IdleDeferredTrigger"),
                        f64_to_hval(timeout),
                    ]);
                } else {
                    self.result.push(vec![HVal::from("IdleDeferredTrigger")]);
                }
            }
            t::DeferredTrigger::Timer(timer) => {
                self.result.push(vec![
                    HVal::from("TimerDeferredTrigger"),
                    f64_to_hval(timer.delay),
                ]);
            }
            t::DeferredTrigger::Interaction(inter) => {
                self.result.push(vec![
                    HVal::from("InteractionDeferredTrigger"),
                    HVal::from(inter.reference.clone()),
                ]);
            }
            t::DeferredTrigger::Viewport(vp) => {
                let mut res = vec![
                    HVal::from("ViewportDeferredTrigger"),
                    HVal::from(vp.reference.clone()),
                ];
                if let Some(opts) = &vp.options {
                    res.push(HVal::from(unparse(&AST::LiteralMap(opts.clone()))));
                }
                self.result.push(res);
            }
            t::DeferredTrigger::Never(_) => {
                self.result.push(vec![HVal::from("NeverDeferredTrigger")]);
            }
        }
    }

    fn visit_deferred_block_placeholder(&mut self, block: &t::DeferredBlockPlaceholder) {
        let mut res = vec![HVal::from("DeferredBlockPlaceholder")];
        if let Some(min) = block.minimum_time {
            res.push(HVal::from(format!("minimum {min}ms")));
        }
        self.result.push(res);
        t::visit_all(self, &block.children);
    }

    fn visit_deferred_block_loading(&mut self, block: &t::DeferredBlockLoading) {
        let mut res = vec![HVal::from("DeferredBlockLoading")];
        if let Some(after) = block.after_time {
            res.push(HVal::from(format!("after {after}ms")));
        }
        if let Some(min) = block.minimum_time {
            res.push(HVal::from(format!("minimum {min}ms")));
        }
        self.result.push(res);
        t::visit_all(self, &block.children);
    }

    fn visit_deferred_block_error(&mut self, block: &t::DeferredBlockError) {
        self.result.push(vec![HVal::from("DeferredBlockError")]);
        t::visit_all(self, &block.children);
    }

    fn visit_unknown_block(&mut self, block: &t::UnknownBlock) {
        self.result.push(vec![
            HVal::from("UnknownBlock"),
            HVal::from(block.name.as_str()),
        ]);
    }

    fn visit_let_declaration(&mut self, decl: &t::LetDeclaration) {
        self.result.push(vec![
            HVal::from("LetDeclaration"),
            HVal::from(decl.name.as_str()),
            HVal::from(unparse(&decl.value.ast)),
        ]);
    }
}

fn humanize_nodes(nodes: &[t::Node]) -> Vec<Vec<HVal>> {
    let mut humanizer = R3AstHumanizer::default();
    t::visit_all(&mut humanizer, nodes);
    humanizer.result
}

fn expect_from_html(html: &str, expected: impl AsRef<[Vec<HVal>]>) {
    let res = parse_r3_with_options(html, ParseR3Options::default());
    assert_eq!(humanize_nodes(&res.nodes).as_slice(), expected.as_ref());
}

fn expect_from_html_ignore_error(html: &str, expected: impl AsRef<[Vec<HVal>]>) {
    let res = parse_r3_with_options(
        html,
        ParseR3Options {
            ignore_error: true,
            ..ParseR3Options::default()
        },
    );
    assert_eq!(humanize_nodes(&res.nodes).as_slice(), expected.as_ref());
}

fn expect_error(html: &str, expected_substring: &str) {
    let err = try_parse_r3(html, ParseR3Options::default())
        .expect_err(&format!("Expected parseR3({html:?}) to fail"));
    assert!(
        err.contains(expected_substring),
        "Expected error for {html:?} to contain {expected_substring:?}, got:\n{err}"
    );
}

// ============================================================================
// ParseSpan on nodes toString
// ============================================================================

#[test]
fn should_create_valid_text_span_on_element_with_adjacent_start_and_end_tags() {
    let nodes = parse("<div></div>").nodes;
    assert_eq!(nodes[0].source_span().to_string(), "<div></div>");
}

// ============================================================================
// Boundary blocks
// ============================================================================

#[test]
fn should_parse_boundary_blocks_with_multiple_error_blocks() {
    expect_from_html(
        "
        @boundary {
          <div>Content</div>
        } @error (when err instanceof SpecificError) {
          <div>Specific Error</div>
        } @error (let err) {
          <div>General Error {{ err }}</div>
        }
      ",
        vec![
            hrow!["BoundaryBlock"],
            hrow!["Element", "div"],
            hrow!["Text", "Content"],
            hrow!["BoundaryErrorBlock", "err instanceof SpecificError"],
            hrow!["Variable", "$error", "$error"],
            hrow!["Variable", "$reset", "$reset"],
            hrow!["Element", "div"],
            hrow!["Text", "Specific Error"],
            hrow!["BoundaryErrorBlock", HVal::Null],
            hrow!["Variable", "$error", "$error"],
            hrow!["Variable", "$reset", "$reset"],
            hrow!["Variable", "err", "$error"],
            hrow!["Element", "div"],
            hrow!["BoundText", "General Error {{ err }}"],
        ],
    );
}

// ============================================================================
// Nodes without binding
// ============================================================================

#[test]
fn should_parse_incomplete_tags_terminated_by_eof() {
    expect_from_html_ignore_error("<a", vec![hrow!["Element", "a"]]);
}

#[test]
fn should_parse_incomplete_tags_terminated_by_another_tag() {
    expect_from_html_ignore_error(
        "<a <span></span>",
        vec![hrow!["Element", "a"], hrow!["Element", "span"]],
    );
}

#[test]
fn should_parse_text_nodes() {
    expect_from_html("a", vec![hrow!["Text", "a"]]);
}

#[test]
fn should_parse_elements_with_attributes() {
    expect_from_html(
        "<div a=b></div>",
        vec![hrow!["Element", "div"], hrow!["TextAttribute", "a", "b"]],
    );
}

#[test]
fn should_parse_ng_content() {
    let res = parse(r#"<ng-content select="a"></ng-content>"#);
    assert_eq!(
        humanize_nodes(&res.nodes),
        vec![
            hrow!["Content", "a"],
            hrow!["TextAttribute", "select", "a"],
        ]
    );
}

#[test]
fn should_parse_ng_content_when_it_contains_ws_only() {
    expect_from_html(
        "<ng-content select=\"a\">    \n   </ng-content>",
        vec![
            hrow!["Content", "a"],
            hrow!["TextAttribute", "select", "a"],
        ],
    );
}

#[test]
fn should_parse_ng_content_regardless_the_namespace() {
    expect_from_html(
        r#"<svg><ng-content select="a"></ng-content></svg>"#,
        vec![
            hrow!["Element", ":svg:svg"],
            hrow!["Content", "a"],
            hrow!["TextAttribute", "select", "a"],
        ],
    );
}

#[test]
fn should_indicate_whether_an_element_is_void() {
    let nodes = parse("<input><div></div>").nodes;
    let t::Node::Element(el0) = &nodes[0] else {
        panic!("expected Element");
    };
    let t::Node::Element(el1) = &nodes[1] else {
        panic!("expected Element");
    };
    assert_eq!(el0.name, "input");
    assert!(el0.is_void);
    assert_eq!(el1.name, "div");
    assert!(!el1.is_void);
}

// ============================================================================
// Bound text nodes
// ============================================================================

#[test]
fn should_parse_bound_text_nodes() {
    expect_from_html("{{a}}", vec![hrow!["BoundText", "{{ a }}"]]);
}

// ============================================================================
// Bound attributes
// ============================================================================

#[test]
fn should_parse_mixed_case_bound_properties() {
    expect_from_html(
        r#"<div [someProp]="v"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow!["BoundAttribute", BindingType::Property, "someProp", "v"],
        ],
    );
}

#[test]
fn should_parse_bound_properties_via_bind() {
    expect_from_html(
        r#"<div bind-prop="v"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow!["BoundAttribute", BindingType::Property, "prop", "v"],
        ],
    );
}

#[test]
fn should_report_missing_property_names_in_bind_syntax() {
    expect_error("<div bind-></div>", "Property name is missing in binding");
}

#[test]
fn should_parse_bound_properties_via_interpolation() {
    expect_from_html(
        r#"<div prop="{{v}}"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow!["BoundAttribute", BindingType::Property, "prop", "{{ v }}"],
        ],
    );
}

#[test]
fn should_parse_dash_case_bound_properties() {
    expect_from_html(
        r#"<div [some-prop]="v"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow!["BoundAttribute", BindingType::Property, "some-prop", "v"],
        ],
    );
}

#[test]
fn should_parse_dotted_name_bound_properties() {
    expect_from_html(
        r#"<div [d.ot]="v"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow!["BoundAttribute", BindingType::Property, "d.ot", "v"],
        ],
    );
}

#[test]
fn should_not_normalize_property_names_via_the_element_schema() {
    expect_from_html(
        r#"<div [mappedAttr]="v"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow!["BoundAttribute", BindingType::Property, "mappedAttr", "v"],
        ],
    );
}

#[test]
fn should_parse_mixed_case_bound_attributes() {
    expect_from_html(
        r#"<div [attr.someAttr]="v"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow!["BoundAttribute", BindingType::Attribute, "someAttr", "v"],
        ],
    );
}

#[test]
fn should_parse_and_dash_case_bound_classes() {
    expect_from_html(
        r#"<div [class.some-class]="v"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow!["BoundAttribute", BindingType::Class, "some-class", "v"],
        ],
    );
}

#[test]
fn should_parse_mixed_case_bound_classes() {
    expect_from_html(
        r#"<div [class.someClass]="v"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow!["BoundAttribute", BindingType::Class, "someClass", "v"],
        ],
    );
}

#[test]
fn should_parse_bound_classes_with_dots_in_the_name() {
    expect_from_html(
        r#"<div [class.px-3.5]="v" [class.a.b.c]="w"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow!["BoundAttribute", BindingType::Class, "px-3.5", "v"],
            hrow!["BoundAttribute", BindingType::Class, "a.b.c", "w"],
        ],
    );
}

#[test]
fn should_parse_mixed_case_bound_styles() {
    expect_from_html(
        r#"<div [style.someStyle]="v"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow!["BoundAttribute", BindingType::Style, "someStyle", "v"],
        ],
    );
}

#[test]
fn should_parse_class_bindings_with_various_characters() {
    expect_from_html(
        concat!(
            r#"<foo [class.text-primary/80]="expr" "#,
            r#"[class.data-active:text-green-300/80]="expr2" "#,
            r#"[class.data-[size='large']:p-8] = "expr3" some-attr/>"#
        ),
        vec![
            hrow!["Element", "foo", "#selfClosing"],
            hrow!["TextAttribute", "some-attr", ""],
            hrow!["BoundAttribute", BindingType::Class, "text-primary/80", "expr"],
            hrow![
                "BoundAttribute",
                BindingType::Class,
                "data-active:text-green-300/80",
                "expr2"
            ],
            hrow![
                "BoundAttribute",
                BindingType::Class,
                "data-[size='large']:p-8",
                "expr3"
            ],
        ],
    );
}

#[test]
fn should_parse_interpolated_namespaced_attributes_without_error() {
    expect_from_html(
        r#"<svg><a xlink:href="{{v}}"></a></svg>"#,
        vec![
            hrow!["Element", ":svg:svg"],
            hrow!["Element", ":svg:a"],
            hrow![
                "BoundAttribute",
                BindingType::Attribute,
                ":xlink:href",
                "{{ v }}"
            ],
        ],
    );
}

#[test]
fn should_reject_interpolated_namespaced_event_attributes() {
    expect_error(
        r#"<svg><a svg:onclick="{{v}}"></a></svg>"#,
        "Binding to event attribute 'svg:onclick' is disallowed for security reasons, please use (click)=...",
    );
}

#[test]
fn should_ignore_raw_attributes_starting_with_a_colon() {
    expect_from_html_ignore_error(
        r#"<div :xlink:href="val" :onclick="handler"></div>"#,
        vec![hrow!["Element", "div"]],
    );
}

#[test]
fn should_not_attach_i18n_metadata_for_bound_properties_named_after_object_prototype_members() {
    let nodes = parse(r#"<div [valueOf]="v" [constructor]="c" *toString="s"></div>"#).nodes;
    let t::Node::Template(template) = &nodes[0] else {
        panic!("expected Template");
    };
    let t::TemplateAttr::Bound(ta) = &template.template_attrs[0] else {
        panic!("expected Bound template attr");
    };
    assert!(ta.i18n.is_none());
    let t::Node::Element(element) = &template.children[0] else {
        panic!("expected Element");
    };
    assert!(element.inputs[0].i18n.is_none());
    assert!(element.inputs[1].i18n.is_none());
}

// ============================================================================
// animation bindings
// ============================================================================

#[test]
fn should_support_animate_enter() {
    expect_from_html(
        r#"<div animate.enter="foo"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow!["TextAttribute", "animate.enter", "foo"],
        ],
    );

    expect_from_html(
        r#"<div [animate.enter]="['foo', 'bar']"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow!["BoundAttribute", 6, "animate.enter", r#"["foo", "bar"]"#],
        ],
    );

    expect_from_html(
        r#"<div (animate.enter)="animateFn($event)"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow![
                "BoundEvent",
                3,
                "animate.enter",
                HVal::Null,
                "animateFn($event)"
            ],
        ],
    );
}

#[test]
fn should_support_animate_leave() {
    expect_from_html(
        r#"<div animate.leave="foo"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow!["TextAttribute", "animate.leave", "foo"],
        ],
    );

    expect_from_html(
        r#"<div [animate.leave]="['foo', 'bar']"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow!["BoundAttribute", 6, "animate.leave", r#"["foo", "bar"]"#],
        ],
    );

    expect_from_html(
        r#"<div (animate.leave)="animateFn($event)"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow![
                "BoundEvent",
                3,
                "animate.leave",
                HVal::Null,
                "animateFn($event)"
            ],
        ],
    );

    expect_from_html(
        r#"<div (animateXYZ)="animateFn()"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow!["BoundEvent", 0, "animateXYZ", HVal::Null, "animateFn()"],
        ],
    );
}

// ============================================================================
// templates
// ============================================================================

#[test]
fn templates_should_support_star_directives() {
    expect_from_html(
        "<div *ngIf></div>",
        vec![
            hrow!["Template"],
            hrow!["TextAttribute", "ngIf", ""],
            hrow!["Element", "div"],
        ],
    );
}

#[test]
fn templates_should_support_ng_template() {
    expect_from_html("<ng-template></ng-template>", vec![hrow!["Template"]]);
}

#[test]
fn templates_should_support_ng_template_regardless_the_namespace() {
    expect_from_html(
        "<svg><ng-template></ng-template></svg>",
        vec![hrow!["Element", ":svg:svg"], hrow!["Template"]],
    );
}

#[test]
fn templates_should_support_ng_template_with_structural_directive() {
    expect_from_html(
        r#"<ng-template *ngIf="true"></ng-template>"#,
        vec![
            hrow!["Template"],
            hrow!["BoundAttribute", 0, "ngIf", "true"],
            hrow!["Template"],
        ],
    );
    let res = parse(r#"<ng-template *ngIf="true"></ng-template>"#);
    let t::Node::Template(outer) = &res.nodes[0] else {
        panic!("expected outer Template");
    };
    assert_eq!(outer.tag_name, None);
    let t::Node::Template(inner) = &outer.children[0] else {
        panic!("expected inner Template");
    };
    assert_eq!(inner.tag_name.as_deref(), Some("ng-template"));
}

#[test]
fn templates_should_support_reference_via_hash() {
    expect_from_html(
        "<ng-template #a></ng-template>",
        vec![hrow!["Template"], hrow!["Reference", "a", ""]],
    );
}

#[test]
fn templates_should_support_reference_via_ref() {
    expect_from_html(
        "<ng-template ref-a></ng-template>",
        vec![hrow!["Template"], hrow!["Reference", "a", ""]],
    );
}

#[test]
fn templates_should_report_an_error_if_a_reference_is_used_multiple_times_on_the_same_template() {
    expect_error(
        "<ng-template #a #a></ng-template>",
        r##"Reference "#a" is defined more than once"##,
    );
}

#[test]
fn templates_should_parse_variables_via_let() {
    expect_from_html(
        r#"<ng-template let-a="b"></ng-template>"#,
        vec![hrow!["Template"], hrow!["Variable", "a", "b"]],
    );
}

#[test]
fn templates_should_parse_attributes() {
    expect_from_html(
        r#"<ng-template k1="v1" k2="v2"></ng-template>"#,
        vec![
            hrow!["Template"],
            hrow!["TextAttribute", "k1", "v1"],
            hrow!["TextAttribute", "k2", "v2"],
        ],
    );
}

#[test]
fn templates_should_parse_bound_attributes() {
    expect_from_html(
        r#"<ng-template [k1]="v1" [k2]="v2"></ng-template>"#,
        vec![
            hrow!["Template"],
            hrow!["BoundAttribute", BindingType::Property, "k1", "v1"],
            hrow!["BoundAttribute", BindingType::Property, "k2", "v2"],
        ],
    );
}

// ============================================================================
// inline templates
// ============================================================================

#[test]
fn inline_templates_should_support_attribute_and_bound_attributes() {
    expect_from_html(
        r#"<div *ngFor="let item of items"></div>"#,
        vec![
            hrow!["Template"],
            hrow!["TextAttribute", "ngFor", ""],
            hrow!["BoundAttribute", BindingType::Property, "ngForOf", "items"],
            hrow!["Variable", "item", "$implicit"],
            hrow!["Element", "div"],
        ],
    );

    expect_from_html(
        r#"<div *ngFor="item of items"></div>"#,
        vec![
            hrow!["Template"],
            hrow!["BoundAttribute", BindingType::Property, "ngFor", "item"],
            hrow!["BoundAttribute", BindingType::Property, "ngForOf", "items"],
            hrow!["Element", "div"],
        ],
    );
}

#[test]
fn inline_templates_should_parse_variables_via_let() {
    expect_from_html(
        r#"<div *ngIf="let a=b"></div>"#,
        vec![
            hrow!["Template"],
            hrow!["TextAttribute", "ngIf", ""],
            hrow!["Variable", "a", "b"],
            hrow!["Element", "div"],
        ],
    );
}

#[test]
fn inline_templates_should_parse_variables_via_as() {
    expect_from_html(
        r#"<div *ngIf="expr as local"></div>"#,
        vec![
            hrow!["Template"],
            hrow!["BoundAttribute", BindingType::Property, "ngIf", "expr"],
            hrow!["Variable", "local", "ngIf"],
            hrow!["Element", "div"],
        ],
    );
}

// ============================================================================
// events
// ============================================================================

#[test]
fn events_should_parse_bound_events_with_a_target() {
    expect_from_html(
        r#"<div (window:event)="v"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow![
                "BoundEvent",
                ParsedEventType::Regular,
                "event",
                "window",
                "v"
            ],
        ],
    );
}

#[test]
fn events_should_parse_event_names_case_sensitive() {
    expect_from_html(
        r#"<div (some-event)="v"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow![
                "BoundEvent",
                ParsedEventType::Regular,
                "some-event",
                HVal::Null,
                "v"
            ],
        ],
    );
    expect_from_html(
        r#"<div (someEvent)="v"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow![
                "BoundEvent",
                ParsedEventType::Regular,
                "someEvent",
                HVal::Null,
                "v"
            ],
        ],
    );
}

#[test]
fn events_should_parse_bound_events_via_on() {
    expect_from_html(
        r#"<div on-event="v"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow![
                "BoundEvent",
                ParsedEventType::Regular,
                "event",
                HVal::Null,
                "v"
            ],
        ],
    );
}

#[test]
fn events_should_report_missing_event_names_in_on_syntax() {
    expect_error("<div on-></div>", "Event name is missing in binding");
}

#[test]
fn events_should_parse_bound_events_and_properties_via_banana_in_a_box() {
    expect_from_html(
        r#"<div [(prop)]="v"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow!["BoundAttribute", BindingType::TwoWay, "prop", "v"],
            hrow![
                "BoundEvent",
                ParsedEventType::TwoWay,
                "propChange",
                HVal::Null,
                "v"
            ],
        ],
    );
}

#[test]
fn events_should_parse_any_in_a_two_way_binding() {
    expect_from_html(
        r#"<div [(prop)]="$any(v)"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow!["BoundAttribute", BindingType::TwoWay, "prop", "$any(v)"],
            hrow![
                "BoundEvent",
                ParsedEventType::TwoWay,
                "propChange",
                HVal::Null,
                "$any(v)"
            ],
        ],
    );
}

#[test]
fn events_should_parse_bound_events_and_properties_via_bindon() {
    expect_from_html(
        r#"<div bindon-prop="v"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow!["BoundAttribute", BindingType::TwoWay, "prop", "v"],
            hrow![
                "BoundEvent",
                ParsedEventType::TwoWay,
                "propChange",
                HVal::Null,
                "v"
            ],
        ],
    );
}

#[test]
fn events_should_parse_bound_events_and_properties_via_banana_with_non_null_operator() {
    expect_from_html(
        r#"<div [(prop)]="v!"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow!["BoundAttribute", BindingType::TwoWay, "prop", "v!"],
            hrow![
                "BoundEvent",
                ParsedEventType::TwoWay,
                "propChange",
                HVal::Null,
                "v!"
            ],
        ],
    );
}

#[test]
fn events_should_parse_property_reads_bound_via_banana() {
    expect_from_html(
        r#"<div [(prop)]="a.b.c"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow!["BoundAttribute", BindingType::TwoWay, "prop", "a.b.c"],
            hrow![
                "BoundEvent",
                ParsedEventType::TwoWay,
                "propChange",
                HVal::Null,
                "a.b.c"
            ],
        ],
    );
}

#[test]
fn events_should_parse_keyed_reads_bound_via_banana() {
    expect_from_html(
        r#"<div [(prop)]="a['b']['c']"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow![
                "BoundAttribute",
                BindingType::TwoWay,
                "prop",
                r#"a["b"]["c"]"#
            ],
            hrow![
                "BoundEvent",
                ParsedEventType::TwoWay,
                "propChange",
                HVal::Null,
                r#"a["b"]["c"]"#
            ],
        ],
    );
}

#[test]
fn events_should_report_assignments_in_two_way_bindings() {
    expect_error(
        r#"<div [(prop)]="v = 1"></div>"#,
        "Bindings cannot contain assignments",
    );
}

#[test]
fn events_should_report_pipes_in_two_way_bindings() {
    expect_error(
        r#"<div [(prop)]="v | pipe"></div>"#,
        "Cannot have a pipe in an action expression",
    );
}

#[test]
fn events_should_report_unsupported_expressions_in_two_way_bindings() {
    let unsupported_expressions = [
        "v + 1",
        "foo.bar?.baz",
        "foo.bar?.['baz']",
        "foo?.bar.baz[0]",
        "foo?.bar.baz[0].boo[0]",
        "foo?.bar.baz()",
        "(foo?.bar).baz",
        "true",
        "123",
        "a.b()",
        "v()",
        "[1, 2, 3]",
        "{a: 1, b: 2, c: 3}",
        "v === 1",
        "a || b",
        "a && b",
        "a ?? b",
        "!a",
        "!!a",
        "a ? b : c",
        "$any(a || b)",
        "this.$any(a)",
        "$any(a, b)",
    ];

    for expression in unsupported_expressions {
        expect_error(
            &format!(r#"<div [(prop)]="{expression}"></div>"#),
            "Unsupported expression in a two-way binding",
        );
    }

    let supported_expressions = ["(foo?.bar ?? bar).baz"];
    for expression in supported_expressions {
        assert!(
            try_parse_r3(
                &format!(r#"<div [(prop)]="{expression}"></div>"#),
                ParseR3Options::default()
            )
            .is_ok(),
            "Expected {expression} to succeed in two-way binding"
        );
    }
}

#[test]
fn events_should_report_an_error_for_assignments_into_non_null_asserted_expressions() {
    expect_error(
        r#"<div (prop)="v! = $event"></div>"#,
        "Unexpected token '=' at column 4",
    );
}

#[test]
fn events_should_report_missing_property_names_in_bindon_syntax() {
    expect_error("<div bindon-></div>", "Property name is missing in binding");
}

#[test]
fn events_should_report_an_error_on_empty_expression() {
    expect_error(r#"<div (event)="">"#, "Empty expressions are not allowed");
    expect_error(r#"<div (event)="   ">"#, "Empty expressions are not allowed");
}

#[test]
fn events_should_parse_bound_animation_events_when_event_name_is_empty() {
    expect_from_html_ignore_error(
        r#"<div (@)="onAnimationEvent($event)"></div>"#,
        vec![
            hrow!["Element", "div"],
            hrow![
                "BoundEvent",
                ParsedEventType::LegacyAnimation,
                "",
                HVal::Null,
                "onAnimationEvent($event)"
            ],
        ],
    );
    expect_error(
        "<div (@)></div>",
        "Animation event name is missing in binding",
    );
}

#[test]
fn events_should_report_invalid_phase_value_of_animation_event() {
    expect_error(
        "<div (@event.invalidPhase)></div>",
        r#"The provided animation output phase value "invalidphase" for "@event" is not supported (use start or done)"#,
    );
    expect_error(
        "<div (@event.)></div>",
        "The animation trigger output event (@event) is missing its phase value name (start or done are currently supported)",
    );
    expect_error(
        "<div (@event)></div>",
        "The animation trigger output event (@event) is missing its phase value name (start or done are currently supported)",
    );
}

// ============================================================================
// variables
// ============================================================================

#[test]
fn variables_should_report_variables_not_on_template_elements() {
    expect_error(
        r#"<div let-a-name="b"></div>"#,
        r#""let-" is only supported on ng-template elements."#,
    );
}

#[test]
fn variables_should_report_missing_variable_names() {
    expect_error(
        "<ng-template let-><ng-template>",
        "Variable does not have a name",
    );
}

// ============================================================================
// references
// ============================================================================

#[test]
fn references_should_parse_references_via_hash() {
    expect_from_html(
        "<div #a></div>",
        vec![hrow!["Element", "div"], hrow!["Reference", "a", ""]],
    );
}

#[test]
fn references_should_parse_references_via_ref() {
    expect_from_html(
        "<div ref-a></div>",
        vec![hrow!["Element", "div"], hrow!["Reference", "a", ""]],
    );
}

#[test]
fn references_should_parse_camel_case_references() {
    expect_from_html(
        "<div #someA></div>",
        vec![hrow!["Element", "div"], hrow!["Reference", "someA", ""]],
    );
}

#[test]
fn references_should_report_invalid_reference_names() {
    expect_error(
        "<div #a-b></div>",
        r#""-" is not allowed in reference names"#,
    );
}

#[test]
fn references_should_report_missing_reference_names() {
    expect_error("<div #></div>", "Reference does not have a name");
}

#[test]
fn references_should_report_an_error_if_a_reference_is_used_multiple_times_on_the_same_element() {
    expect_error(
        "<div #a #a></div>",
        r##"Reference "#a" is defined more than once"##,
    );
}

// ============================================================================
// literal attribute
// ============================================================================

#[test]
fn literal_attribute_should_report_missing_animation_trigger_in_at_syntax() {
    expect_error("<div @></div>", "Animation trigger is missing");
}

// ============================================================================
// ng-content
// ============================================================================

#[test]
fn ng_content_should_parse_without_selector() {
    let res = parse("<ng-content></ng-content>");
    assert_eq!(humanize_nodes(&res.nodes), vec![hrow!["Content", "*"]]);
}

#[test]
fn ng_content_should_parse_with_a_specific_selector() {
    let res = parse(r#"<ng-content select="tag[attribute]"></ng-content>"#);
    assert_eq!(
        humanize_nodes(&res.nodes),
        vec![
            hrow!["Content", "tag[attribute]"],
            hrow!["TextAttribute", "select", "tag[attribute]"],
        ]
    );
}

#[test]
fn ng_content_should_parse_with_a_selector() {
    let res = parse(
        r#"<ng-content select="a"></ng-content><ng-content></ng-content><ng-content select="b"></ng-content>"#,
    );
    assert_eq!(
        humanize_nodes(&res.nodes),
        vec![
            hrow!["Content", "a"],
            hrow!["TextAttribute", "select", "a"],
            hrow!["Content", "*"],
            hrow!["Content", "b"],
            hrow!["TextAttribute", "select", "b"],
        ]
    );
}

#[test]
fn ng_content_should_parse_ng_project_as_as_an_attribute() {
    let res = parse(r#"<ng-content ngProjectAs="a"></ng-content>"#);
    assert_eq!(
        humanize_nodes(&res.nodes),
        vec![
            hrow!["Content", "*"],
            hrow!["TextAttribute", "ngProjectAs", "a"],
        ]
    );
}

#[test]
fn ng_content_should_parse_with_children() {
    let res = parse(
        "<ng-content><section>Root <div>Parent <span>Child</span></div></section></ng-content>",
    );
    assert_eq!(
        humanize_nodes(&res.nodes),
        vec![
            hrow!["Content", "*"],
            hrow!["Element", "section"],
            hrow!["Text", "Root "],
            hrow!["Element", "div"],
            hrow!["Text", "Parent "],
            hrow!["Element", "span"],
            hrow!["Text", "Child"],
        ]
    );
}

// ============================================================================
// parser errors
// ============================================================================

#[test]
fn parser_errors_should_only_report_errors_on_the_node_on_which_the_error_occurred() {
    let errors = parse_r3_with_options(
        r#"
        <input (input)="foo(12#3)">
        <button (click)="bar()"></button>
        <span (mousedown)="baz()"></span>
      "#,
        ParseR3Options {
            ignore_error: true,
            ..ParseR3Options::default()
        },
    )
    .errors;

    assert_eq!(errors.len(), 3);
    assert!(errors[0].msg.contains("Parser Error: Missing expected )"));
    assert!(errors[1].msg.contains("Invalid character [#]"));
    assert!(errors[2].msg.contains("Unexpected token ')'"));
}

#[test]
fn parser_errors_should_report_parsing_errors_on_the_specific_interpolated_expressions() {
    let errors = parse_r3_with_options(
        "
          bunch of text bunch of text bunch of text bunch of text bunch of text bunch of text
          bunch of text bunch of text bunch of text bunch of text

          {{foo[0}} bunch of text bunch of text bunch of text bunch of text {{.bar}}

          bunch of text
          bunch of text
          bunch of text
          bunch of text
          bunch of text {{one + #two + baz}}
        ",
        ParseR3Options {
            ignore_error: true,
            ..ParseR3Options::default()
        },
    )
    .errors;

    let spans: Vec<String> = errors.iter().map(|e| e.span.to_string()).collect();
    assert_eq!(spans, vec!["{{foo[0}}", "{{.bar}}", "{{one + #two + baz}}"]);

    assert!(
        errors[0]
            .msg
            .contains("Missing expected ] at the end of the expression [foo[0]")
    );
    assert!(
        errors[1]
            .msg
            .contains("Unexpected token . at column 1 in [.bar]")
    );
    assert!(errors[2].msg.contains(
        "Private identifiers are not supported. Unexpected private identifier: #two at column 7 in [one + #two + baz]"
    ));
}

// ============================================================================
// <script> and <style> elements
// ============================================================================

#[test]
fn should_ignore_script_elements() {
    expect_from_html("<script></script>a", vec![hrow!["Text", "a"]]);
}

#[test]
fn should_ignore_script_elements_inherited_into_custom_namespaces() {
    expect_from_html(
        r#"<xhtml:div xmlns:xhtml="http://www.w3.org/1999/xhtml"><script [textContent]="evil"></script><span>safe</span></xhtml:div>"#,
        vec![
            hrow!["Element", ":xhtml:div"],
            hrow![
                "TextAttribute",
                ":xmlns:xhtml",
                "http://www.w3.org/1999/xhtml"
            ],
            hrow!["Element", ":xhtml:span"],
            hrow!["Text", "safe"],
        ],
    );
}

#[test]
fn should_ignore_style_elements() {
    expect_from_html("<style></style>a", vec![hrow!["Text", "a"]]);
}

#[test]
fn should_not_ignore_namespaced_svg_style_elements() {
    expect_from_html(
        "<svg><style>.a { fill: none; }</style></svg>",
        vec![
            hrow!["Element", ":svg:svg"],
            hrow!["Element", ":svg:style"],
            hrow!["Text", ".a { fill: none; }"],
        ],
    );
}

// ============================================================================
// <link rel="stylesheet">
// ============================================================================

#[test]
fn should_keep_link_rel_stylesheet_elements_if_they_have_an_absolute_url() {
    expect_from_html(
        r#"<link rel="stylesheet" href="http://someurl">"#,
        vec![
            hrow!["Element", "link"],
            hrow!["TextAttribute", "rel", "stylesheet"],
            hrow!["TextAttribute", "href", "http://someurl"],
        ],
    );
    expect_from_html(
        r#"<link REL="stylesheet" href="http://someurl">"#,
        vec![
            hrow!["Element", "link"],
            hrow!["TextAttribute", "REL", "stylesheet"],
            hrow!["TextAttribute", "href", "http://someurl"],
        ],
    );
}

#[test]
fn should_keep_link_rel_stylesheet_elements_if_they_have_no_uri() {
    expect_from_html(
        r#"<link rel="stylesheet">"#,
        vec![
            hrow!["Element", "link"],
            hrow!["TextAttribute", "rel", "stylesheet"],
        ],
    );
    expect_from_html(
        r#"<link REL="stylesheet">"#,
        vec![
            hrow!["Element", "link"],
            hrow!["TextAttribute", "REL", "stylesheet"],
        ],
    );
}

#[test]
fn should_ignore_link_rel_stylesheet_elements_if_they_have_a_relative_uri() {
    expect_from_html(r#"<link rel="stylesheet" href="./other.css">"#, vec![]);
    expect_from_html(r#"<link REL="stylesheet" HREF="./other.css">"#, vec![]);
}

// ============================================================================
// ngNonBindable
// ============================================================================

#[test]
fn should_ignore_bindings_on_children_of_elements_with_ng_non_bindable() {
    expect_from_html(
        "<div ngNonBindable>{{b}}</div>",
        vec![
            hrow!["Element", "div"],
            hrow!["TextAttribute", "ngNonBindable", ""],
            hrow!["Text", "{{b}}"],
        ],
    );
}

#[test]
fn should_keep_nested_children_of_elements_with_ng_non_bindable() {
    expect_from_html(
        "<div ngNonBindable><span>{{b}}</span></div>",
        vec![
            hrow!["Element", "div"],
            hrow!["TextAttribute", "ngNonBindable", ""],
            hrow!["Element", "span"],
            hrow!["Text", "{{b}}"],
        ],
    );
}

#[test]
fn should_ignore_script_elements_inside_of_elements_with_ng_non_bindable() {
    expect_from_html(
        "<div ngNonBindable><script></script>a</div>",
        vec![
            hrow!["Element", "div"],
            hrow!["TextAttribute", "ngNonBindable", ""],
            hrow!["Text", "a"],
        ],
    );
}

#[test]
fn should_ignore_custom_namespaced_script_elements_inside_of_elements_with_ng_non_bindable() {
    expect_from_html(
        "<foo:div ngNonBindable><script>evil</script><span>safe</span></foo:div>",
        vec![
            hrow!["Element", ":foo:div"],
            hrow!["TextAttribute", "ngNonBindable", ""],
            hrow!["Element", ":foo:span"],
            hrow!["Text", "safe"],
        ],
    );
}

#[test]
fn should_ignore_style_elements_inside_of_elements_with_ng_non_bindable() {
    expect_from_html(
        "<div ngNonBindable><style></style>a</div>",
        vec![
            hrow!["Element", "div"],
            hrow!["TextAttribute", "ngNonBindable", ""],
            hrow!["Text", "a"],
        ],
    );
}

#[test]
fn should_convert_ngsp_to_a_space_inside_elements_with_ng_non_bindable() {
    let nodes = parse_r3_with_options(
        "<pre ngNonBindable>a&ngsp;b</pre>",
        ParseR3Options {
            preserve_whitespaces: true,
            ..ParseR3Options::default()
        },
    )
    .nodes;
    assert_eq!(
        humanize_nodes(&nodes),
        vec![
            hrow!["Element", "pre"],
            hrow!["TextAttribute", "ngNonBindable", ""],
            hrow!["Text", "a b"],
        ]
    );
}

#[test]
fn should_ignore_link_rel_stylesheet_elements_inside_of_elements_with_ng_non_bindable() {
    expect_from_html(
        r#"<div ngNonBindable><link rel="stylesheet">a</div>"#,
        vec![
            hrow!["Element", "div"],
            hrow!["TextAttribute", "ngNonBindable", ""],
            hrow!["Text", "a"],
        ],
    );
}

// ============================================================================
// deferred blocks
// ============================================================================

#[test]
fn defer_should_parse_a_simple_deferred_block() {
    expect_from_html(
        "@defer{hello}",
        vec![hrow!["DeferredBlock"], hrow!["Text", "hello"]],
    );
}

#[test]
fn defer_should_parse_with_a_when_trigger() {
    expect_from_html(
        "@defer (when isVisible() && loaded){hello}",
        vec![
            hrow!["DeferredBlock"],
            hrow!["BoundDeferredTrigger", "isVisible() && loaded"],
            hrow!["Text", "hello"],
        ],
    );
}

#[test]
fn defer_should_parse_with_a_single_on_trigger() {
    expect_from_html(
        "@defer (on idle){hello}",
        vec![
            hrow!["DeferredBlock"],
            hrow!["IdleDeferredTrigger"],
            hrow!["Text", "hello"],
        ],
    );
}

#[test]
fn defer_should_parse_with_multiple_on_triggers() {
    expect_from_html(
        "@defer (on idle, viewport(button)){hello}",
        vec![
            hrow!["DeferredBlock"],
            hrow!["IdleDeferredTrigger"],
            hrow!["ViewportDeferredTrigger", "button"],
            hrow!["Text", "hello"],
        ],
    );
}

#[test]
fn defer_should_parse_with_a_non_parenthesized_trigger_at_the_end() {
    expect_from_html(
        "@defer (on idle, viewport(button), immediate){hello}",
        vec![
            hrow!["DeferredBlock"],
            hrow!["IdleDeferredTrigger"],
            hrow!["ViewportDeferredTrigger", "button"],
            hrow!["ImmediateDeferredTrigger"],
            hrow!["Text", "hello"],
        ],
    );
}

#[test]
fn defer_should_parse_with_when_and_on_triggers() {
    expect_from_html(
        "@defer (when isVisible(); on timer(100ms), idle, viewport(button)){hello}",
        vec![
            hrow!["DeferredBlock"],
            hrow!["BoundDeferredTrigger", "isVisible()"],
            hrow!["TimerDeferredTrigger", 100],
            hrow!["IdleDeferredTrigger"],
            hrow!["ViewportDeferredTrigger", "button"],
            hrow!["Text", "hello"],
        ],
    );
}

#[test]
fn defer_should_allow_new_line_after_trigger_name() {
    expect_from_html(
        "@defer(\nwhen\nisVisible(); on\ntimer(100ms),\nidle, viewport(button)){hello}",
        vec![
            hrow!["DeferredBlock"],
            hrow!["BoundDeferredTrigger", "isVisible()"],
            hrow!["TimerDeferredTrigger", 100],
            hrow!["IdleDeferredTrigger"],
            hrow!["ViewportDeferredTrigger", "button"],
            hrow!["Text", "hello"],
        ],
    );
}

#[test]
fn defer_should_parse_with_a_timer_set_in_seconds() {
    expect_from_html(
        "@defer (on timer(10s)){hello}",
        vec![
            hrow!["DeferredBlock"],
            hrow!["TimerDeferredTrigger", 10000],
            hrow!["Text", "hello"],
        ],
    );
}

#[test]
fn defer_should_parse_with_a_timer_with_a_decimal_point() {
    expect_from_html(
        "@defer (on timer(1.5s)){hello}",
        vec![
            hrow!["DeferredBlock"],
            hrow!["TimerDeferredTrigger", 1500],
            hrow!["Text", "hello"],
        ],
    );
}

#[test]
fn defer_should_parse_with_a_timer_that_has_no_units() {
    expect_from_html(
        "@defer (on timer(100)){hello}",
        vec![
            hrow!["DeferredBlock"],
            hrow!["TimerDeferredTrigger", 100],
            hrow!["Text", "hello"],
        ],
    );
}

#[test]
fn defer_should_parse_with_a_hover_trigger() {
    expect_from_html(
        "@defer (on hover(button)){hello}",
        vec![
            hrow!["DeferredBlock"],
            hrow!["HoverDeferredTrigger", "button"],
            hrow!["Text", "hello"],
        ],
    );
}

#[test]
fn defer_should_parse_with_an_interaction_trigger() {
    expect_from_html(
        "@defer (on interaction(button)){hello}",
        vec![
            hrow!["DeferredBlock"],
            hrow!["InteractionDeferredTrigger", "button"],
            hrow!["Text", "hello"],
        ],
    );
}

#[test]
fn defer_should_parse_with_connected_blocks() {
    expect_from_html(
        concat!(
            r#"@defer {<calendar-cmp [date]="current"/>}"#,
            "@loading {Loading...}",
            "@placeholder {Placeholder content!}",
            "@error {Loading failed :(}"
        ),
        vec![
            hrow!["DeferredBlock"],
            hrow!["Element", "calendar-cmp", "#selfClosing"],
            hrow!["BoundAttribute", 0, "date", "current"],
            hrow!["DeferredBlockPlaceholder"],
            hrow!["Text", "Placeholder content!"],
            hrow!["DeferredBlockLoading"],
            hrow!["Text", "Loading..."],
            hrow!["DeferredBlockError"],
            hrow!["Text", "Loading failed :("],
        ],
    );
}

#[test]
fn defer_should_parse_with_comments_between_the_connected_blocks() {
    expect_from_html(
        concat!(
            r#"@defer {<calendar-cmp [date]="current"/>}"#,
            "<!-- Show this while loading --> @loading {Loading...}",
            "<!-- Show this on the server --> @placeholder {Placeholder content!}",
            "<!-- Show this on error --> @error {Loading failed :(}"
        ),
        vec![
            hrow!["DeferredBlock"],
            hrow!["Element", "calendar-cmp", "#selfClosing"],
            hrow!["BoundAttribute", 0, "date", "current"],
            hrow!["DeferredBlockPlaceholder"],
            hrow!["Text", "Placeholder content!"],
            hrow!["DeferredBlockLoading"],
            hrow!["Text", "Loading..."],
            hrow!["DeferredBlockError"],
            hrow!["Text", "Loading failed :("],
        ],
    );
}

#[test]
fn defer_should_parse_connected_blocks_with_arbitrary_whitespace_when_preserve_whitespaces_is_enabled()
{
    let template = concat!(
        r#"@defer {<calendar-cmp [date]="current"/>}"#,
        "           @loading {Loading...}       ",
        "\n\n @placeholder {Placeholder content!} \n\n",
        "@error {Loading failed :(}"
    );
    let nodes = parse_r3_with_options(
        template,
        ParseR3Options {
            preserve_whitespaces: true,
            ..ParseR3Options::default()
        },
    )
    .nodes;
    assert_eq!(
        humanize_nodes(&nodes),
        vec![
            hrow!["DeferredBlock"],
            hrow!["Element", "calendar-cmp", "#selfClosing"],
            hrow!["BoundAttribute", 0, "date", "current"],
            hrow!["DeferredBlockPlaceholder"],
            hrow!["Text", "Placeholder content!"],
            hrow!["DeferredBlockLoading"],
            hrow!["Text", "Loading..."],
            hrow!["DeferredBlockError"],
            hrow!["Text", "Loading failed :("],
        ]
    );
}

#[test]
fn defer_should_parse_a_loading_block_with_parameters() {
    expect_from_html(
        concat!(
            r#"@defer{<calendar-cmp [date]="current"/>}"#,
            "@loading (after 100ms; minimum 1.5s){Loading...}"
        ),
        vec![
            hrow!["DeferredBlock"],
            hrow!["Element", "calendar-cmp", "#selfClosing"],
            hrow!["BoundAttribute", 0, "date", "current"],
            hrow!["DeferredBlockLoading", "after 100ms", "minimum 1500ms"],
            hrow!["Text", "Loading..."],
        ],
    );
}

#[test]
fn defer_should_parse_a_placeholder_block_with_parameters() {
    expect_from_html(
        concat!(
            r#"@defer {<calendar-cmp [date]="current"/>}"#,
            "@placeholder (minimum 1.5s){Placeholder...}"
        ),
        vec![
            hrow!["DeferredBlock"],
            hrow!["Element", "calendar-cmp", "#selfClosing"],
            hrow!["BoundAttribute", 0, "date", "current"],
            hrow!["DeferredBlockPlaceholder", "minimum 1500ms"],
            hrow!["Text", "Placeholder..."],
        ],
    );
}

#[test]
fn defer_should_parse_with_prefetch_triggers() {
    expect_from_html(
        "@defer (on idle; prefetch on viewport(button), hover(button); prefetch when shouldPrefetch()){hello}",
        vec![
            hrow!["DeferredBlock"],
            hrow!["IdleDeferredTrigger"],
            hrow!["ViewportDeferredTrigger", "button"],
            hrow!["HoverDeferredTrigger", "button"],
            hrow!["BoundDeferredTrigger", "shouldPrefetch()"],
            hrow!["Text", "hello"],
        ],
    );
}

#[test]
fn defer_should_parse_prefetch_on_idle_100_trigger_and_preserve_timeout() {
    expect_from_html(
        "@defer (on idle; prefetch on idle(100)){hello}",
        vec![
            hrow!["DeferredBlock"],
            hrow!["IdleDeferredTrigger"],
            hrow!["IdleDeferredTrigger", 100],
            hrow!["Text", "hello"],
        ],
    );
}

#[test]
fn defer_should_parse_hydrate_on_idle_100_trigger_and_preserve_timeout() {
    expect_from_html(
        "@defer (on idle; hydrate on idle(100)){hello}",
        vec![
            hrow!["DeferredBlock"],
            hrow!["IdleDeferredTrigger", 100],
            hrow!["IdleDeferredTrigger"],
            hrow!["Text", "hello"],
        ],
    );
}

#[test]
fn defer_should_allow_arbitrary_number_of_spaces_after_the_prefetch_keyword() {
    expect_from_html(
        "@defer (on idle; prefetch         on viewport(button), hover(button); prefetch    when shouldPrefetch()){hello}",
        vec![
            hrow!["DeferredBlock"],
            hrow!["IdleDeferredTrigger"],
            hrow!["ViewportDeferredTrigger", "button"],
            hrow!["HoverDeferredTrigger", "button"],
            hrow!["BoundDeferredTrigger", "shouldPrefetch()"],
            hrow!["Text", "hello"],
        ],
    );
}

#[test]
fn defer_should_parse_the_hydrate_specific_never_trigger() {
    expect_from_html(
        "@defer (on idle; hydrate never){hello}",
        vec![
            hrow!["DeferredBlock"],
            hrow!["NeverDeferredTrigger"],
            hrow!["IdleDeferredTrigger"],
            hrow!["Text", "hello"],
        ],
    );
}

#[test]
fn defer_should_parse_with_hydrate_triggers() {
    expect_from_html(
        "@defer (on idle; hydrate on viewport, hover, timer(500); hydrate when shouldHydrate()){hello}",
        vec![
            hrow!["DeferredBlock"],
            hrow!["ViewportDeferredTrigger", HVal::Null],
            hrow!["HoverDeferredTrigger", HVal::Null],
            hrow!["TimerDeferredTrigger", 500],
            hrow!["BoundDeferredTrigger", "shouldHydrate()"],
            hrow!["IdleDeferredTrigger"],
            hrow!["Text", "hello"],
        ],
    );
}

#[test]
fn defer_should_allow_arbitrary_number_of_spaces_after_the_hydrate_keyword() {
    expect_from_html(
        "@defer (on idle; hydrate         on viewport, hover; hydrate    when shouldHydrate()){hello}",
        vec![
            hrow!["DeferredBlock"],
            hrow!["ViewportDeferredTrigger", HVal::Null],
            hrow!["HoverDeferredTrigger", HVal::Null],
            hrow!["BoundDeferredTrigger", "shouldHydrate()"],
            hrow!["IdleDeferredTrigger"],
            hrow!["Text", "hello"],
        ],
    );
}

#[test]
fn defer_should_parse_a_complete_example() {
    expect_from_html(
        concat!(
            "@defer (when isVisible() && foo; on hover(button), timer(10s), idle, immediate, ",
            "interaction(button), viewport(container); prefetch on immediate; ",
            "prefetch when isDataLoaded(); hydrate when shouldHydrate(); hydrate on viewport){",
            r#"<calendar-cmp [date]="current"/>}@loading (minimum 1s; after 100ms){Loading...}"#,
            "@placeholder (minimum 500){Placeholder content!}",
            "@error {Loading failed :(}"
        ),
        vec![
            hrow!["DeferredBlock"],
            hrow!["BoundDeferredTrigger", "shouldHydrate()"],
            hrow!["ViewportDeferredTrigger", HVal::Null],
            hrow!["BoundDeferredTrigger", "isVisible() && foo"],
            hrow!["HoverDeferredTrigger", "button"],
            hrow!["TimerDeferredTrigger", 10000],
            hrow!["IdleDeferredTrigger"],
            hrow!["ImmediateDeferredTrigger"],
            hrow!["InteractionDeferredTrigger", "button"],
            hrow!["ViewportDeferredTrigger", "container"],
            hrow!["ImmediateDeferredTrigger"],
            hrow!["BoundDeferredTrigger", "isDataLoaded()"],
            hrow!["Element", "calendar-cmp", "#selfClosing"],
            hrow!["BoundAttribute", 0, "date", "current"],
            hrow!["DeferredBlockPlaceholder", "minimum 500ms"],
            hrow!["Text", "Placeholder content!"],
            hrow!["DeferredBlockLoading", "after 100ms", "minimum 1000ms"],
            hrow!["Text", "Loading..."],
            hrow!["DeferredBlockError"],
            hrow!["Text", "Loading failed :("],
        ],
    );
}

#[test]
fn defer_should_treat_blocks_as_plain_text_inside_ng_non_bindable() {
    expect_from_html(
        concat!(
            "<div ngNonBindable>",
            "@defer (when isVisible() && foo; on hover(button), timer(10s), idle, immediate, ",
            "interaction(button), viewport(container); prefetch on immediate; ",
            "prefetch when isDataLoaded(); hydrate when shouldHydrate(); hydrate on viewport){",
            r#"<calendar-cmp [date]="current"/>}@loading (minimum 1s; after 100ms){Loading...}"#,
            "@placeholder (minimum 500){Placeholder content!}",
            "@error {Loading failed :(}",
            "</div>"
        ),
        vec![
            hrow!["Element", "div"],
            hrow!["TextAttribute", "ngNonBindable", ""],
            hrow![
                "Text",
                concat!(
                    "@defer (when isVisible() && foo; on hover(button), timer(10s), idle, immediate, ",
                    "interaction(button), viewport(container); prefetch on immediate; ",
                    "prefetch when isDataLoaded(); hydrate when shouldHydrate(); hydrate on viewport){"
                )
            ],
            hrow!["Element", "calendar-cmp", "#selfClosing"],
            hrow!["TextAttribute", "[date]", "current"],
            hrow!["Text", "}"],
            hrow!["Text", "@loading (minimum 1s; after 100ms){"],
            hrow!["Text", "Loading..."],
            hrow!["Text", "}"],
            hrow!["Text", "@placeholder (minimum 500){"],
            hrow!["Text", "Placeholder content!"],
            hrow!["Text", "}"],
            hrow!["Text", "@error {"],
            hrow!["Text", "Loading failed :("],
            hrow!["Text", "}"],
        ],
    );
}

#[test]
fn defer_should_parse_triggers_with_implied_target_elements() {
    expect_from_html(
        concat!(
            "@defer (on hover, interaction, viewport; prefetch on hover, interaction, viewport) {hello}",
            "@placeholder {<implied-trigger/>}"
        ),
        vec![
            hrow!["DeferredBlock"],
            hrow!["HoverDeferredTrigger", HVal::Null],
            hrow!["InteractionDeferredTrigger", HVal::Null],
            hrow!["ViewportDeferredTrigger", HVal::Null],
            hrow!["HoverDeferredTrigger", HVal::Null],
            hrow!["InteractionDeferredTrigger", HVal::Null],
            hrow!["ViewportDeferredTrigger", HVal::Null],
            hrow!["Text", "hello"],
            hrow!["DeferredBlockPlaceholder"],
            hrow!["Element", "implied-trigger", "#selfClosing"],
        ],
    );
}

#[test]
fn defer_should_parse_a_viewport_trigger_with_an_options_parameter() {
    expect_from_html(
        r#"@defer (on viewport({trigger: foo, rootMargin: "123px", scrollMargin: "456px", threshold: [1, 2, 3]})){hello}"#,
        vec![
            hrow!["DeferredBlock"],
            hrow![
                "ViewportDeferredTrigger",
                "foo",
                r#"{rootMargin: "123px", scrollMargin: "456px", threshold: [1, 2, 3]}"#
            ],
            hrow!["Text", "hello"],
        ],
    );
}

#[test]
fn defer_should_parse_a_viewport_trigger_with_an_options_parameter_but_without_a_trigger() {
    expect_from_html(
        r#"@defer (on viewport({rootMargin: "123px"})){hello}"#,
        vec![
            hrow!["DeferredBlock"],
            hrow![
                "ViewportDeferredTrigger",
                HVal::Null,
                r#"{rootMargin: "123px"}"#
            ],
            hrow!["Text", "hello"],
        ],
    );
}

// describe('block validations')
#[test]
fn defer_validation_should_report_syntax_error_in_when_trigger() {
    expect_error(
        "@defer (when isVisible#){hello}",
        "Invalid character [#]",
    );
}

#[test]
fn defer_validation_should_report_unrecognized_trigger() {
    expect_error("@defer (unknown visible()){hello}", "Unrecognized trigger");
}

#[test]
fn defer_validation_should_report_content_before_a_connected_block() {
    expect_error(
        "@defer {hello} <br> @placeholder {placeholder}",
        "@placeholder block can only be used after an @defer block",
    );
}

#[test]
fn defer_validation_should_report_connected_defer_blocks_used_without_a_defer_block() {
    expect_error(
        "@placeholder {placeholder}",
        "@placeholder block can only be used after an @defer block",
    );
    expect_error(
        "@loading {loading}",
        "@loading block can only be used after an @defer block",
    );
    expect_error(
        "@error {error}",
        "@error block can only be used after an @defer or @boundary block",
    );
}

#[test]
fn defer_validation_should_report_multiple_placeholder_blocks() {
    expect_error(
        "@defer {hello} @placeholder {p1} @placeholder {p2}",
        "@defer block can only have one @placeholder block",
    );
}

#[test]
fn defer_validation_should_report_multiple_loading_blocks() {
    expect_error(
        "@defer {hello} @loading {l1} @loading {l2}",
        "@defer block can only have one @loading block",
    );
}

#[test]
fn defer_validation_should_report_multiple_error_blocks() {
    expect_error(
        "@defer {hello} @error {e1} @error {e2}",
        "@defer block can only have one @error block",
    );
}

#[test]
fn defer_validation_should_report_unrecognized_parameter_in_placeholder_block() {
    expect_error(
        "@defer {hello} @placeholder (unknown 100ms) {hi}",
        r#"Unrecognized parameter in @placeholder block: "unknown 100ms""#,
    );
}

#[test]
fn defer_validation_should_report_unrecognized_parameter_in_loading_block() {
    expect_error(
        "@defer {hello} @loading (unknown 100ms) {hi}",
        r#"Unrecognized parameter in @loading block: "unknown 100ms""#,
    );
}

#[test]
fn defer_validation_should_report_any_parameter_usage_in_error_block() {
    expect_error(
        "@defer {hello} @error (foo) {hi}",
        "@error block cannot have parameters",
    );
}

#[test]
fn defer_validation_should_report_if_minimum_placeholder_time_cannot_be_parsed() {
    expect_error(
        "@defer {hello} @placeholder (minimum 123abc) {hi}",
        r#"Could not parse time value of parameter "minimum""#,
    );
}

#[test]
fn defer_validation_should_report_if_minimum_loading_time_cannot_be_parsed() {
    expect_error(
        "@defer {hello} @loading (minimum 123abc) {hi}",
        r#"Could not parse time value of parameter "minimum""#,
    );
}

#[test]
fn defer_validation_should_report_if_after_loading_time_cannot_be_parsed() {
    expect_error(
        "@defer {hello} @loading (after 123abc) {hi}",
        r#"Could not parse time value of parameter "after""#,
    );
}

#[test]
fn defer_validation_should_report_unrecognized_on_trigger() {
    expect_error(
        "@defer (on foo) {hello}",
        r#"Unrecognized trigger type "foo""#,
    );
}

#[test]
fn defer_validation_should_report_missing_comma_after_unparameterized_on_trigger() {
    expect_error("@defer (on hover idle) {hello}", "Unexpected token");
}

#[test]
fn defer_validation_should_report_missing_comma_after_parameterized_on_trigger() {
    expect_error(
        "@defer (on viewport(button) idle) {hello}",
        "Unexpected token",
    );
}

#[test]
fn defer_validation_should_report_multiple_commas_between_on_triggers() {
    expect_error(
        "@defer (on viewport(button), , idle) {hello}",
        "Unexpected token",
    );
}

#[test]
fn defer_validation_should_report_unclosed_parenthesis_in_on_trigger() {
    expect_error(
        "@defer (on viewport(button) {hello}",
        r#"Incomplete block "defer""#,
    );
}

#[test]
fn defer_validation_should_report_incorrect_closing_parenthesis_in_on_trigger() {
    expect_error("@defer (on viewport(but)ton) {hello}", "Unexpected token");
}

#[test]
fn defer_validation_should_report_stray_closing_parenthesis_in_on_trigger() {
    expect_error(
        "@defer (on idle)) {hello}",
        r#"Unexpected character "EOF""#,
    );
}

#[test]
fn defer_validation_should_report_non_identifier_token_usage_in_on_trigger() {
    expect_error("@defer (on 123) {hello}", "Unexpected token");
}

#[test]
fn defer_validation_should_report_if_identifier_is_not_followed_by_an_opening_parenthesis() {
    expect_error("@defer (on viewport[]) {hello}", "Unexpected token");
}

#[test]
fn defer_validation_should_allow_optional_parameter_on_idle_trigger_and_parse_timeout() {
    expect_from_html(
        "@defer (on idle(1)) {hello}",
        vec![
            hrow!["DeferredBlock"],
            hrow!["IdleDeferredTrigger", 1],
            hrow!["Text", "hello"],
        ],
    );
}

#[test]
fn defer_validation_should_report_if_idle_trigger_value_cannot_be_parsed() {
    expect_error(
        "@defer (on idle(123abc)) {hello}",
        r#"Could not parse time value of trigger "idle""#,
    );
}

#[test]
fn defer_validation_should_report_if_idle_trigger_has_more_than_one_parameter() {
    expect_error(
        "@defer (on idle(a, b)) {hello}",
        r#""idle" trigger can only have zero or one parameters"#,
    );
}

#[test]
fn defer_validation_should_report_if_no_parameters_are_passed_into_timer_trigger() {
    expect_error(
        "@defer (on timer) {hello}",
        r#""timer" trigger must have exactly one parameter"#,
    );
}

#[test]
fn defer_validation_should_report_if_timer_trigger_value_cannot_be_parsed() {
    expect_error(
        "@defer (on timer(123abc)) {hello}",
        r#"Could not parse time value of trigger "timer""#,
    );
}

#[test]
fn defer_validation_should_report_if_interaction_trigger_has_more_than_one_parameter() {
    expect_error(
        "@defer (on interaction(a, b)) {hello}",
        r#""interaction" trigger can only have zero or one parameters"#,
    );
}

#[test]
fn defer_validation_should_report_if_parameters_are_passed_to_immediate_trigger() {
    expect_error(
        "@defer (on immediate(1)) {hello}",
        r#""immediate" trigger cannot have parameters"#,
    );
}

#[test]
fn defer_validation_should_report_if_hover_trigger_has_more_than_one_parameter() {
    expect_error(
        "@defer (on hover(a, b)) {hello}",
        r#""hover" trigger can only have zero or one parameters"#,
    );
}

#[test]
fn defer_validation_should_report_if_viewport_trigger_has_more_than_one_parameter() {
    expect_error(
        "@defer (on viewport(a, b)) {hello}",
        r#""viewport" trigger can only have zero or one parameters"#,
    );
}

#[test]
fn defer_validation_should_report_if_viewport_trigger_with_object_literal_has_non_identifier_trigger()
{
    expect_error(
        r#"@defer (on viewport({trigger: "str"})) {hello}"#,
        r#""trigger" option of the "viewport" trigger must be an identifier"#,
    );
}

#[test]
fn defer_validation_should_report_if_viewport_trigger_has_a_variable_options_parameter() {
    expect_error(
        "@defer (on viewport({threshold: [1, someVar, 3]})) {hello}",
        r#"Options of the "viewport" trigger must be an object literal containing only literal values"#,
    );
}

#[test]
fn defer_validation_should_report_if_viewport_trigger_options_parameter_contains_root_property() {
    expect_error(
        "@defer (on viewport({root: foo})) {hello}",
        r#"The "root" option is not supported in the options parameter of the "viewport" trigger"#,
    );
}

#[test]
fn defer_validation_should_report_duplicate_when_triggers() {
    expect_error(
        "@defer (when isVisible(); when somethingElse()) {hello}",
        r#"Duplicate "when" trigger is not allowed"#,
    );
}

#[test]
fn defer_validation_should_report_duplicate_on_triggers() {
    expect_error(
        "@defer (on idle; when isVisible(); on timer(10), idle) {hello}",
        r#"Duplicate "idle" trigger is not allowed"#,
    );
}

#[test]
fn defer_validation_should_report_duplicate_prefetch_when_triggers() {
    expect_error(
        "@defer (prefetch when isVisible(); prefetch when somethingElse()) {hello}",
        r#"Duplicate "when" trigger is not allowed"#,
    );
}

#[test]
fn defer_validation_should_report_duplicate_prefetch_on_triggers() {
    expect_error(
        "@defer (prefetch on idle; prefetch when isVisible(); prefetch on timer(10), idle) {hello}",
        r#"Duplicate "idle" trigger is not allowed"#,
    );
}

#[test]
fn defer_validation_should_report_multiple_minimum_parameters_on_a_placeholder_block() {
    expect_error(
        "@defer {hello} @placeholder (minimum 1s; minimum 500ms) {placeholder}",
        r#"@placeholder block can only have one "minimum" parameter"#,
    );
}

#[test]
fn defer_validation_should_report_multiple_minimum_parameters_on_a_loading_block() {
    expect_error(
        "@defer {hello} @loading (minimum 1s; minimum 500ms) {loading}",
        r#"@loading block can only have one "minimum" parameter"#,
    );
}

#[test]
fn defer_validation_should_report_multiple_after_parameters_on_a_loading_block() {
    expect_error(
        "@defer {hello} @loading (after 1s; after 500ms) {loading}",
        r#"@loading block can only have one "after" parameter"#,
    );
}

#[test]
fn defer_validation_should_report_parameter_passed_to_hydrate_trigger_with_reference_based_equivalent()
{
    expect_error(
        "@defer (on interaction(button); hydrate on interaction(button)) {hello}",
        r#"Hydration trigger "interaction" cannot have parameters"#,
    );
}

#[test]
fn defer_validation_should_not_report_missing_reference_on_hydrate_trigger() {
    assert!(
        try_parse_r3(
            "@defer (on immediate; hydrate on viewport) {hello}",
            ParseR3Options::default()
        )
        .is_ok()
    );
}

#[test]
fn defer_validation_should_report_never_trigger_used_without_hydrate() {
    expect_error("@defer (on immediate; never) {hello}", "Unrecognized trigger");
    expect_error(
        "@defer (on immediate; prefetch never) {hello}",
        "Unrecognized trigger",
    );
}

#[test]
fn defer_validation_should_report_hydrate_never_used_with_additional_characters() {
    expect_error(
        "@defer (hydrate never, and thank you) {hello}",
        "Unrecognized trigger",
    );
}

#[test]
fn defer_validation_should_not_report_an_error_when_hydrate_never_is_used_with_additional_blocks() {
    assert!(
        try_parse_r3(
            "@defer (hydrate never; on idle;) {hello}",
            ParseR3Options::default()
        )
        .is_ok()
    );
}

#[test]
fn defer_validation_should_not_report_an_error_when_hydrate_never_is_used_with_spaces() {
    assert!(
        try_parse_r3(
            "@defer(hydrate never ; on idle ;) {hello}",
            ParseR3Options::default()
        )
        .is_ok()
    );
}

#[test]
fn defer_validation_should_not_report_an_error_when_hydrate_never_is_used_after_another_block() {
    assert!(
        try_parse_r3(
            "@defer(\n        on idle;\n        hydrate never) {hello}",
            ParseR3Options::default()
        )
        .is_ok()
    );
}

#[test]
fn defer_validation_should_report_when_hydrate_never_is_used_together_with_another_hydrate_trigger()
{
    expect_error(
        "@defer (hydrate never; hydrate when shouldHydrate()) {hello}",
        "Cannot specify additional `hydrate` triggers if `hydrate never` is present",
    );
    expect_error(
        "@defer (hydrate when shouldHydrate(); hydrate never) {hello}",
        "Cannot specify additional `hydrate` triggers if `hydrate never` is present",
    );
}

// ============================================================================
// switch blocks
// ============================================================================

#[test]
fn switch_should_parse_a_switch_block() {
    expect_from_html(
        "
          @switch (cond.kind) {
            @case (x()) { X case }
            @case ('hello') {<button>Y case</button>}
            @case (42) { Z case }
            @default { No case matched }
          }
        ",
        vec![
            hrow!["SwitchBlock", "cond.kind"],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", "x()"],
            hrow!["Text", " X case "],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", r#""hello""#],
            hrow!["Element", "button"],
            hrow!["Text", "Y case"],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", "42"],
            hrow!["Text", " Z case "],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", HVal::Null],
            hrow!["Text", " No case matched "],
        ],
    );
}

#[test]
fn switch_should_parse_with_a_default_never_case() {
    expect_from_html(
        "
        @switch (cond.kind) {
          @default never;
        }
      ",
        vec![
            hrow!["SwitchBlock", "cond.kind"],
            hrow!["SwitchExhaustiveCheck"],
        ],
    );

    expect_from_html(
        "
        @switch (cond.kind) {
          @default                              never;
        }
      ",
        vec![
            hrow!["SwitchBlock", "cond.kind"],
            hrow!["SwitchExhaustiveCheck"],
        ],
    );
}

#[test]
fn switch_should_parse_when_preserve_whitespaces_is_enabled() {
    let template = "
        @switch (cond.kind) {
          @case (x()) {
            X case
          }
          @case ('hello') {
            <button>Y case</button>
          }
          @case (42) {
            Z case
          }
          @default {
            No case matched
          }
        }
      ";
    let nodes = parse_r3_with_options(
        template,
        ParseR3Options {
            preserve_whitespaces: true,
            ..ParseR3Options::default()
        },
    )
    .nodes;
    assert_eq!(
        humanize_nodes(&nodes),
        vec![
            hrow!["Text", "\n        "],
            hrow!["SwitchBlock", "cond.kind"],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", "x()"],
            hrow!["Text", "\n            X case\n          "],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", r#""hello""#],
            hrow!["Text", "\n            "],
            hrow!["Element", "button"],
            hrow!["Text", "Y case"],
            hrow!["Text", "\n          "],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", "42"],
            hrow!["Text", "\n            Z case\n          "],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", HVal::Null],
            hrow!["Text", "\n            No case matched\n          "],
            hrow!["Text", "\n      "],
        ]
    );
}

#[test]
fn switch_should_parse_with_optional_parentheses() {
    expect_from_html(
        "
          @switch ((cond.kind)) {
            @case ((x())) { X case }
            @case (('hello')) {<button>Y case</button>}
            @case ((42)) { Z case }
            @default { No case matched }
          }
        ",
        vec![
            hrow!["SwitchBlock", "(cond.kind)"],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", "(x())"],
            hrow!["Text", " X case "],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", r#"("hello")"#],
            hrow!["Element", "button"],
            hrow!["Text", "Y case"],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", "(42)"],
            hrow!["Text", " Z case "],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", HVal::Null],
            hrow!["Text", " No case matched "],
        ],
    );
}

#[test]
fn switch_should_parse_a_nested_switch_block() {
    expect_from_html(
        "
          @switch (cond) {
            @case ('a') {
              @switch (innerCond) {
                @case ('innerA') { Inner A }
                @case ('innerB') { Inner B }
              }
            }
            @case ('b') {<button>Y case</button>}
            @case ('c') { Z case }
            @default {
              @switch (innerCond) {
                @case ('innerC') { Inner C }
                @case ('innerD') { Inner D }
                @default {
                  @switch (innerInnerCond) {
                    @case ('innerInnerA') { Inner inner A }
                    @case ('innerInnerA') { Inner inner B }
                  }
                }
              }
            }
          }
        ",
        vec![
            hrow!["SwitchBlock", "cond"],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", r#""a""#],
            hrow!["SwitchBlock", "innerCond"],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", r#""innerA""#],
            hrow!["Text", " Inner A "],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", r#""innerB""#],
            hrow!["Text", " Inner B "],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", r#""b""#],
            hrow!["Element", "button"],
            hrow!["Text", "Y case"],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", r#""c""#],
            hrow!["Text", " Z case "],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", HVal::Null],
            hrow!["SwitchBlock", "innerCond"],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", r#""innerC""#],
            hrow!["Text", " Inner C "],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", r#""innerD""#],
            hrow!["Text", " Inner D "],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", HVal::Null],
            hrow!["SwitchBlock", "innerInnerCond"],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", r#""innerInnerA""#],
            hrow!["Text", " Inner inner A "],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", r#""innerInnerA""#],
            hrow!["Text", " Inner inner B "],
        ],
    );
}

#[test]
fn switch_should_parse_containing_comments() {
    expect_from_html(
        "
          @switch (cond.kind) {
            <!-- X case -->
            @case (x) { X case }

            <!-- default case -->
            @default { No case matched }
          }
        ",
        vec![
            hrow!["SwitchBlock", "cond.kind"],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", "x"],
            hrow!["Text", " X case "],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", HVal::Null],
            hrow!["Text", " No case matched "],
        ],
    );
}

#[test]
fn switch_should_parse_multiple_case_blocks_in_a_switch_block() {
    expect_from_html(
        "
          @switch (cond) {
            @case ('a') @case('b') @case('c') @case('d') { ABCD case }
            @case ('z') { Z case }
            @default { No case matched }
          }
        ",
        vec![
            hrow!["SwitchBlock", "cond"],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", r#""a""#],
            hrow!["SwitchBlockCase", r#""b""#],
            hrow!["SwitchBlockCase", r#""c""#],
            hrow!["SwitchBlockCase", r#""d""#],
            hrow!["Text", " ABCD case "],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", r#""z""#],
            hrow!["Text", " Z case "],
            hrow!["SwitchBlockCaseGroup"],
            hrow!["SwitchBlockCase", HVal::Null],
            hrow!["Text", " No case matched "],
        ],
    );
}

// switch validations
#[test]
fn switch_validation_should_report_syntax_error_in_switch_expression() {
    expect_error(
        "
          @switch (cond/.kind) {
            @case (x()) {X case}
            @default {No case matched}
          }
        ",
        "Parser Error: Unexpected token .",
    );
}

#[test]
fn switch_validation_should_report_syntax_error_in_case_expression() {
    expect_error(
        "
          @switch (cond) {
            @case (x/.y) {X case}
          }
        ",
        "Parser Error: Unexpected token .",
    );
}

#[test]
fn switch_validation_should_report_if_a_block_different_from_case_and_default_is_used_in_switch() {
    let result = parse_r3_with_options(
        "
              @switch (cond) {
                @case (x()) {X case}
                @if (true) {Foo}
              }
            ",
        ParseR3Options {
            ignore_error: true,
            ..ParseR3Options::default()
        },
    );
    let t::Node::SwitchBlock(switch_node) = &result.nodes[0] else {
        panic!("expected SwitchBlock");
    };
    let msgs: Vec<&str> = result.errors.iter().map(|e| e.msg.as_str()).collect();
    assert_eq!(
        msgs,
        vec!["@switch block can only contain @case and @default blocks"]
    );
    let unknown: Vec<&str> = switch_node
        .unknown_blocks
        .iter()
        .map(|b| b.name.as_str())
        .collect();
    assert_eq!(unknown, vec!["if"]);
}

#[test]
fn switch_validation_should_report_if_case_or_default_is_used_outside_of_a_switch_block() {
    expect_error("@case (foo) {}", "Unrecognized block @case");
    expect_error("@default {}", "Unrecognized block @default");
}

#[test]
fn switch_validation_should_report_if_a_switch_has_no_parameters() {
    expect_error(
        "
          @switch {
            @case (1) {case}
          }
        ",
        "@switch block must have exactly one parameter",
    );
}

#[test]
fn switch_validation_should_report_if_a_switch_has_more_than_one_parameter() {
    expect_error(
        "
          @switch (foo; bar) {
            @case (1) {case}
          }
        ",
        "@switch block must have exactly one parameter",
    );
}

#[test]
fn switch_validation_should_report_if_a_case_has_no_parameters() {
    expect_error(
        "
          @switch (cond) {
            @case {case}
          }
        ",
        "@case block must have exactly one parameter",
    );
    expect_error(
        "
          @switch (cond) {
            @case (            ) {case}
          }
        ",
        "@case block must have exactly one parameter",
    );
}

#[test]
fn switch_validation_should_report_if_a_case_has_more_than_one_parameter() {
    expect_error(
        "
          @switch (cond) {
            @case (foo; bar) {case}
          }
        ",
        "@case block must have exactly one parameter",
    );
}

#[test]
fn switch_validation_should_report_if_a_switch_has_multiple_default_blocks() {
    expect_error(
        "
          @switch (cond) {
            @case (foo) {foo}
            @default {one}
            @default {two}
          }
        ",
        "@switch block can only have one @default block",
    );
}

#[test]
fn switch_validation_should_report_if_a_default_block_has_parameters() {
    expect_error(
        "
          @switch (cond) {
            @case (foo) {foo}
            @default (bar) {bar}
          }
        ",
        "@default block cannot have parameters",
    );
}

#[test]
fn switch_validation_should_report_if_in_switch_a_default_never_block_has_a_body() {
    expect_error(
        "
          @switch (cond) {
            @default never {nope}
          }
        ",
        r#"@default block with "never" parameter cannot have a body"#,
    );
}

#[test]
fn switch_validation_should_report_if_fallthrough_case_is_followed_by_default_never() {
    expect_error(
        "
          @switch (cond) {
            @case (foo)
            @default never;
          }
        ",
        r#"A @case block with no body cannot be followed by a @default block with "never" parameter"#,
    );
}

#[test]
fn switch_validation_should_throw_if_default_never_is_not_the_last_case_in_a_switch_block() {
    expect_error(
        "
          @switch (cond) {
            @default never;
            @case (foo) {foo}
          }
        ",
        r#"@default block with "never" parameter must be the last case in a switch"#,
    );
}

#[test]
fn switch_validation_should_throw_if_a_semicolon_is_missing_after_default_never() {
    expect_error(
        "
          @switch (cond) {
            @default never
          }
        ",
        r#"Incomplete block "default never""#,
    );
}

// ============================================================================
// for loop blocks
// ============================================================================

#[test]
fn for_loop_should_parse_a_for_loop_block() {
    expect_from_html(
        "
        @for (item of items.foo.bar; track item.id) {
          {{ item }}
        } @empty {
          There were no items in the list.
        }
      ",
        vec![
            hrow!["ForLoopBlock", "items.foo.bar", "item.id"],
            hrow!["Variable", "item", "$implicit"],
            hrow!["Variable", "$index", "$index"],
            hrow!["Variable", "$first", "$first"],
            hrow!["Variable", "$last", "$last"],
            hrow!["Variable", "$even", "$even"],
            hrow!["Variable", "$odd", "$odd"],
            hrow!["Variable", "$count", "$count"],
            hrow!["BoundText", " {{ item }} "],
            hrow!["ForLoopBlockEmpty"],
            hrow!["Text", " There were no items in the list. "],
        ],
    );
}

#[test]
fn for_loop_should_parse_with_optional_parentheses() {
    expect_from_html(
        "
        @for ((item of items.foo.bar); track item.id){
          {{ item }}
        }
      ",
        vec![
            hrow!["ForLoopBlock", "items.foo.bar", "item.id"],
            hrow!["Variable", "item", "$implicit"],
            hrow!["Variable", "$index", "$index"],
            hrow!["Variable", "$first", "$first"],
            hrow!["Variable", "$last", "$last"],
            hrow!["Variable", "$even", "$even"],
            hrow!["Variable", "$odd", "$odd"],
            hrow!["Variable", "$count", "$count"],
            hrow!["BoundText", " {{ item }} "],
        ],
    );

    expect_from_html(
        "
        @for ((item of items.foo.bar()); track item.id) {
          {{ item }}
        }
      ",
        vec![
            hrow!["ForLoopBlock", "items.foo.bar()", "item.id"],
            hrow!["Variable", "item", "$implicit"],
            hrow!["Variable", "$index", "$index"],
            hrow!["Variable", "$first", "$first"],
            hrow!["Variable", "$last", "$last"],
            hrow!["Variable", "$even", "$even"],
            hrow!["Variable", "$odd", "$odd"],
            hrow!["Variable", "$count", "$count"],
            hrow!["BoundText", " {{ item }} "],
        ],
    );

    expect_from_html(
        "
        @for ((   ( (item of items.foo.bar()) )   ); track item.id) {
          {{ item }}
        }
      ",
        vec![
            hrow!["ForLoopBlock", "items.foo.bar()", "item.id"],
            hrow!["Variable", "item", "$implicit"],
            hrow!["Variable", "$index", "$index"],
            hrow!["Variable", "$first", "$first"],
            hrow!["Variable", "$last", "$last"],
            hrow!["Variable", "$even", "$even"],
            hrow!["Variable", "$odd", "$odd"],
            hrow!["Variable", "$count", "$count"],
            hrow!["BoundText", " {{ item }} "],
        ],
    );
}

#[test]
fn for_loop_should_parse_with_let_parameters() {
    expect_from_html(
        "
        @for (item of items.foo.bar; track item.id; let idx = $index, f = $first, c = $count; let l = $last, ev = $even, od = $odd) {
          {{ item }}
        }
      ",
        vec![
            hrow!["ForLoopBlock", "items.foo.bar", "item.id"],
            hrow!["Variable", "item", "$implicit"],
            hrow!["Variable", "$index", "$index"],
            hrow!["Variable", "$first", "$first"],
            hrow!["Variable", "$last", "$last"],
            hrow!["Variable", "$even", "$even"],
            hrow!["Variable", "$odd", "$odd"],
            hrow!["Variable", "$count", "$count"],
            hrow!["Variable", "idx", "$index"],
            hrow!["Variable", "f", "$first"],
            hrow!["Variable", "c", "$count"],
            hrow!["Variable", "l", "$last"],
            hrow!["Variable", "ev", "$even"],
            hrow!["Variable", "od", "$odd"],
            hrow!["BoundText", " {{ item }} "],
        ],
    );
}

#[test]
fn for_loop_should_parse_with_newlines_in_its_let_parameters() {
    expect_from_html(
        "
        @for (item of items.foo.bar; track item.id; let\nidx = $index,\nf = $first,\nc = $count,\nl = $last,\nev = $even,\nod = $odd) {
          {{ item }}
        }
      ",
        vec![
            hrow!["ForLoopBlock", "items.foo.bar", "item.id"],
            hrow!["Variable", "item", "$implicit"],
            hrow!["Variable", "$index", "$index"],
            hrow!["Variable", "$first", "$first"],
            hrow!["Variable", "$last", "$last"],
            hrow!["Variable", "$even", "$even"],
            hrow!["Variable", "$odd", "$odd"],
            hrow!["Variable", "$count", "$count"],
            hrow!["Variable", "idx", "$index"],
            hrow!["Variable", "f", "$first"],
            hrow!["Variable", "c", "$count"],
            hrow!["Variable", "l", "$last"],
            hrow!["Variable", "ev", "$even"],
            hrow!["Variable", "od", "$odd"],
            hrow!["BoundText", " {{ item }} "],
        ],
    );
}

#[test]
fn for_loop_should_parse_nested_for_loop_blocks() {
    expect_from_html(
        "
        @for (item of items.foo.bar; track item.id) {
          {{ item }}

          <div>
            @for (subitem of item.items; track subitem.id) {<h1>{{subitem}}</h1>}
          </div>
        } @empty {
          There were no items in the list.
        }
      ",
        vec![
            hrow!["ForLoopBlock", "items.foo.bar", "item.id"],
            hrow!["Variable", "item", "$implicit"],
            hrow!["Variable", "$index", "$index"],
            hrow!["Variable", "$first", "$first"],
            hrow!["Variable", "$last", "$last"],
            hrow!["Variable", "$even", "$even"],
            hrow!["Variable", "$odd", "$odd"],
            hrow!["Variable", "$count", "$count"],
            hrow!["BoundText", " {{ item }} "],
            hrow!["Element", "div"],
            hrow!["ForLoopBlock", "item.items", "subitem.id"],
            hrow!["Variable", "subitem", "$implicit"],
            hrow!["Variable", "$index", "$index"],
            hrow!["Variable", "$first", "$first"],
            hrow!["Variable", "$last", "$last"],
            hrow!["Variable", "$even", "$even"],
            hrow!["Variable", "$odd", "$odd"],
            hrow!["Variable", "$count", "$count"],
            hrow!["Element", "h1"],
            hrow!["BoundText", "{{ subitem }}"],
            hrow!["ForLoopBlockEmpty"],
            hrow!["Text", " There were no items in the list. "],
        ],
    );
}

#[test]
fn for_loop_should_parse_with_a_function_call_in_track_expression() {
    expect_from_html(
        "
        @for (item of items.foo.bar; track trackBy(item.id, 123)) {
          {{ item }}
        }
      ",
        vec![
            hrow!["ForLoopBlock", "items.foo.bar", "trackBy(item.id, 123)"],
            hrow!["Variable", "item", "$implicit"],
            hrow!["Variable", "$index", "$index"],
            hrow!["Variable", "$first", "$first"],
            hrow!["Variable", "$last", "$last"],
            hrow!["Variable", "$even", "$even"],
            hrow!["Variable", "$odd", "$odd"],
            hrow!["Variable", "$count", "$count"],
            hrow!["BoundText", " {{ item }} "],
        ],
    );
}

#[test]
fn for_loop_should_parse_with_newlines_in_its_expression() {
    expect_from_html(
        "\n        @for (item\nof\nitems.foo.bar; track item.id +\nfoo) {{{ item }}}\n      ",
        vec![
            hrow!["ForLoopBlock", "items.foo.bar", "item.id + foo"],
            hrow!["Variable", "item", "$implicit"],
            hrow!["Variable", "$index", "$index"],
            hrow!["Variable", "$first", "$first"],
            hrow!["Variable", "$last", "$last"],
            hrow!["Variable", "$even", "$even"],
            hrow!["Variable", "$odd", "$odd"],
            hrow!["Variable", "$count", "$count"],
            hrow!["BoundText", "{{ item }}"],
        ],
    );
    expect_from_html(
        "\n        @for ((item\nof\nitems.foo.bar); track (item.id +\nfoo)) {{{ item }}}\n      ",
        vec![
            hrow!["ForLoopBlock", "items.foo.bar", "(item.id + foo)"],
            hrow!["Variable", "item", "$implicit"],
            hrow!["Variable", "$index", "$index"],
            hrow!["Variable", "$first", "$first"],
            hrow!["Variable", "$last", "$last"],
            hrow!["Variable", "$even", "$even"],
            hrow!["Variable", "$odd", "$odd"],
            hrow!["Variable", "$count", "$count"],
            hrow!["BoundText", "{{ item }}"],
        ],
    );
}

#[test]
fn for_loop_should_parse_expression_containing_new_lines() {
    expect_from_html(
        "
        @for (item of [
          { id: 1 },
          { id: 2 }
        ]; track item.id) {
          {{ item }}
        }
      ",
        vec![
            hrow!["ForLoopBlock", "[{id: 1}, {id: 2}]", "item.id"],
            hrow!["Variable", "item", "$implicit"],
            hrow!["Variable", "$index", "$index"],
            hrow!["Variable", "$first", "$first"],
            hrow!["Variable", "$last", "$last"],
            hrow!["Variable", "$even", "$even"],
            hrow!["Variable", "$odd", "$odd"],
            hrow!["Variable", "$count", "$count"],
            hrow!["BoundText", " {{ item }} "],
        ],
    );
}

// for loop validations
#[test]
fn for_loop_validation_should_report_if_for_loop_does_not_have_an_expression() {
    expect_error("@for {hello}", "@for loop does not have an expression");
}

#[test]
fn for_loop_validation_should_report_if_for_loop_does_not_have_a_tracking_expression() {
    expect_error(
        "@for (a of b) {hello}",
        r#"@for loop must have a "track" expression"#,
    );
    expect_error(
        "@for (a of b; track      ) {hello}",
        r#"@for loop must have a "track" expression"#,
    );
}

#[test]
fn for_loop_validation_should_report_mismatching_optional_parentheses_around_for_loop_expression() {
    expect_error(
        "@for ((a of b; track c) {hello}",
        "Unclosed parentheses in expression",
    );
    expect_error(
        "@for ((a of b(); track c) {hello}",
        "Unexpected end of expression: b(",
    );
    expect_error(
        "@for (a of b); track c) {hello}",
        r#"Unexpected character "EOF""#,
    );
}

#[test]
fn for_loop_validation_should_report_unrecognized_for_loop_parameters() {
    expect_error(
        "@for (a of b; foo bar) {hello}",
        r#"Unrecognized @for loop parameter "foo bar""#,
    );
}

#[test]
fn for_loop_validation_should_report_multiple_track_parameters() {
    expect_error(
        "@for (a of b; track c; track d) {hello}",
        r#"@for loop can only have one "track" expression"#,
    );
}

#[test]
fn for_loop_validation_should_report_invalid_for_loop_expression() {
    let expected =
        r#"Cannot parse expression. @for loop expression must match the pattern "<identifier> of <expression>""#;
    expect_error("@for (//invalid of items) {hello}", expected);
    expect_error("@for (item) {hello}", expected);
    expect_error("@for (item in items) {hello}", expected);
    expect_error("@for (item of    ) {hello}", expected);
}

#[test]
fn for_loop_validation_should_report_syntax_error_in_for_loop_expression() {
    expect_error(
        "@for (item of items#foo) {hello}",
        "Unexpected token '#foo'",
    );
}

#[test]
fn for_loop_validation_should_report_for_loop_with_multiple_empty_blocks() {
    expect_error(
        "
          @for (a of b; track a) {
            Main
          } @empty {
            Empty one
          } @empty {
            Empty two
          }
        ",
        "@for loop can only have one @empty block",
    );
}

#[test]
fn for_loop_validation_should_report_empty_block_with_parameters() {
    expect_error(
        "
          @for (a of b; track a) {
            main
          } @empty (foo) {
            empty
          }
        ",
        "@empty block cannot have parameters",
    );
}

#[test]
fn for_loop_validation_should_report_content_between_for_and_empty_blocks() {
    expect_error(
        "
          @for (a of b; track a) {
            main
          } <div></div> @empty {
            empty
          }
        ",
        "@empty block can only be used after an @for block",
    );
}

#[test]
fn for_loop_validation_should_report_an_empty_block_used_without_a_for_loop_block() {
    expect_error(
        "@empty {hello}",
        "@empty block can only be used after an @for block",
    );
}

#[test]
fn for_loop_validation_should_report_a_pipe_in_a_track_expression() {
    expect_error(
        "@for (item of items; track item.id | json) {}",
        "Cannot use pipes in track expressions",
    );
}

#[test]
fn for_loop_validation_should_report_an_empty_let_parameter() {
    expect_error(
        "@for (item of items.foo.bar; track item.id; let ) {}",
        r#"Invalid @for loop "let" parameter. Parameter should match the pattern "<name> = <variable name>""#,
    );
}

#[test]
fn for_loop_validation_should_report_an_invalid_let_parameter() {
    expect_error(
        "@for (item of items.foo.bar; track item.id; let i = $index, $odd) {}",
        r#"Invalid @for loop "let" parameter. Parameter should match the pattern "<name> = <variable name>""#,
    );
}

#[test]
fn for_loop_validation_should_report_an_unknown_variable_in_a_let_parameter() {
    expect_error(
        "@for (item of items.foo.bar; track item.id; let foo = $foo) {}",
        r#"Unknown "let" parameter variable "$foo". The allowed variables are:"#,
    );
}

#[test]
fn for_loop_validation_should_report_duplicate_let_parameter_variables() {
    expect_error(
        "@for (item of items.foo.bar; track item.id; let i = $index, f = $first, i = $index) {}",
        r#"Duplicate "let" parameter variable "$index""#,
    );
    expect_error(
        "@for (item of items.foo.bar; track item.id; let $index = $index) {}",
        r#"Duplicate "let" parameter variable "$index""#,
    );
}

#[test]
fn for_loop_validation_should_report_an_item_name_that_conflicts_with_implicit_context_variables() {
    for var_name in ["$index", "$count", "$first", "$last", "$even", "$odd"] {
        expect_error(
            &format!("@for ({var_name} of items; track $index) {{}}"),
            "@for loop item name cannot be one of $index, $first, $last, $even, $odd, $count",
        );
    }
}

#[test]
fn for_loop_validation_should_report_a_context_variable_alias_that_is_same_as_variable_name() {
    expect_error(
        "@for (item of items; let item = $index; track $index) {}",
        r#"Invalid @for loop "let" parameter. Variable cannot be called "item""#,
    );
}

// ============================================================================
// if blocks
// ============================================================================

#[test]
fn if_block_should_parse_an_if_block() {
    expect_from_html(
        "
        @if (cond.expr; as foo) {
          Main case was true!
        } @else if (other.expr) {
          Extra case was true!
        } @else {
          False case!
        }
        ",
        vec![
            hrow!["IfBlock"],
            hrow!["IfBlockBranch", "cond.expr"],
            hrow!["Variable", "foo", "foo"],
            hrow!["Text", " Main case was true! "],
            hrow!["IfBlockBranch", "other.expr"],
            hrow!["Text", " Extra case was true! "],
            hrow!["IfBlockBranch", HVal::Null],
            hrow!["Text", " False case! "],
        ],
    );
}

#[test]
fn if_block_should_parse_with_optional_parentheses() {
    expect_from_html(
        "
        @if ((cond.expr)) {
          Main case was true!
        } @else if ((other.expr)) {
          Extra case was true!
        } @else {
          False case!
        }
        ",
        vec![
            hrow!["IfBlock"],
            hrow!["IfBlockBranch", "(cond.expr)"],
            hrow!["Text", " Main case was true! "],
            hrow!["IfBlockBranch", "(other.expr)"],
            hrow!["Text", " Extra case was true! "],
            hrow!["IfBlockBranch", HVal::Null],
            hrow!["Text", " False case! "],
        ],
    );
}

#[test]
fn if_block_should_parse_nested_if_blocks() {
    expect_from_html(
        "
        @if (a) {
          @if (a1) {
            a1
          } @else {
            b1
          }
        }
        @else if (b) {
          b
        } @else {
          @if (c1) {
            c1
          } @else if (c2) {
            c2
          } @else {
            c3
          }
        }
        ",
        vec![
            hrow!["IfBlock"],
            hrow!["IfBlockBranch", "a"],
            hrow!["IfBlock"],
            hrow!["IfBlockBranch", "a1"],
            hrow!["Text", " a1 "],
            hrow!["IfBlockBranch", HVal::Null],
            hrow!["Text", " b1 "],
            hrow!["IfBlockBranch", "b"],
            hrow!["Text", " b "],
            hrow!["IfBlockBranch", HVal::Null],
            hrow!["IfBlock"],
            hrow!["IfBlockBranch", "c1"],
            hrow!["Text", " c1 "],
            hrow!["IfBlockBranch", "c2"],
            hrow!["Text", " c2 "],
            hrow!["IfBlockBranch", HVal::Null],
            hrow!["Text", " c3 "],
        ],
    );
}

#[test]
fn if_block_should_parse_an_else_if_block_with_multiple_spaces() {
    expect_from_html(
        "
        @if (cond.expr; as foo) {
          Main case was true!
        } @else        if (other.expr) {
          Other case was true!
        }
        ",
        vec![
            hrow!["IfBlock"],
            hrow!["IfBlockBranch", "cond.expr"],
            hrow!["Variable", "foo", "foo"],
            hrow!["Text", " Main case was true! "],
            hrow!["IfBlockBranch", "other.expr"],
            hrow!["Text", " Other case was true! "],
        ],
    );
}

#[test]
fn if_block_should_parse_an_else_if_block_with_a_tab_between_else_and_if() {
    expect_from_html(
        "
        @if (cond.expr; as foo) {
          Main case was true!
        } @else\tif (other.expr) {
          Other case was true!
        }
        ",
        vec![
            hrow!["IfBlock"],
            hrow!["IfBlockBranch", "cond.expr"],
            hrow!["Variable", "foo", "foo"],
            hrow!["Text", " Main case was true! "],
            hrow!["IfBlockBranch", "other.expr"],
            hrow!["Text", " Other case was true! "],
        ],
    );
}

#[test]
fn if_block_should_parse_containing_comments_between_the_branches() {
    expect_from_html(
        "
        @if (cond.expr; as foo) {
          Main case was true!
        }
        <!-- Extra case -->
        @else if (other.expr) {
          Extra case was true!
        }
        <!-- False case -->
        @else {
          False case!
        }
        ",
        vec![
            hrow!["IfBlock"],
            hrow!["IfBlockBranch", "cond.expr"],
            hrow!["Variable", "foo", "foo"],
            hrow!["Text", " Main case was true! "],
            hrow!["IfBlockBranch", "other.expr"],
            hrow!["Text", " Extra case was true! "],
            hrow!["IfBlockBranch", HVal::Null],
            hrow!["Text", " False case! "],
        ],
    );
}

#[test]
fn if_block_should_parse_an_else_if_block_with_an_aliased_expression() {
    expect_from_html(
        "
        @if (cond.expr; as foo) {
          Main case was true!
        } @else if (other.expr; as bar) {
          Other case was true!
        }
        ",
        vec![
            hrow!["IfBlock"],
            hrow!["IfBlockBranch", "cond.expr"],
            hrow!["Variable", "foo", "foo"],
            hrow!["Text", " Main case was true! "],
            hrow!["IfBlockBranch", "other.expr"],
            hrow!["Variable", "bar", "bar"],
            hrow!["Text", " Other case was true! "],
        ],
    );
}

// if validations
#[test]
fn if_validation_should_report_an_if_block_without_a_condition() {
    expect_error("@if {hello}", "Conditional block does not have an expression");
    expect_error(
        "@if (      ) {hello}",
        "Conditional block does not have an expression",
    );
}

#[test]
fn if_validation_should_report_an_unknown_parameter_in_an_if_block() {
    expect_error(
        "@if (foo; bar) {hello}",
        r#"Unrecognized conditional parameter "bar""#,
    );
}

#[test]
fn if_validation_should_report_an_unknown_parameter_in_an_else_if_block() {
    expect_error(
        "@if (foo) {hello} @else if (bar; baz) {goodbye}",
        r#"Unrecognized conditional parameter "baz""#,
    );
}

#[test]
fn if_validation_should_report_an_if_block_that_has_multiple_as_expressions() {
    expect_error(
        "@if (foo; as foo; as bar) {hello}",
        r#"Conditional can only have one "as" expression"#,
    );
}

#[test]
fn if_validation_should_report_an_else_if_block_with_a_newline_in_the_name() {
    expect_error(
        "@if (foo) {hello} @else\nif (bar) {goodbye}",
        "Unrecognized block @else\nif",
    );
}

#[test]
fn if_validation_should_report_an_else_if_block_used_without_an_if_block() {
    expect_error(
        "@else if (foo) {hello}",
        "@else if block can only be used after an @if or @else if block",
    );
}

#[test]
fn if_validation_should_report_an_else_block_used_without_an_if_block() {
    expect_error(
        "@else (foo) {hello}",
        "@else block can only be used after an @if or @else if block",
    );
}

#[test]
fn if_validation_should_report_content_between_an_if_and_else_if_block() {
    expect_error(
        "@if (foo) {hello} <div></div> @else if (bar) {goodbye}",
        "@else if block can only be used after an @if or @else if block",
    );
}

#[test]
fn if_validation_should_report_content_between_an_if_and_else_block() {
    expect_error(
        "@if (foo) {hello} <div></div> @else {goodbye}",
        "@else block can only be used after an @if or @else if block",
    );
}

#[test]
fn if_validation_should_report_an_else_block_with_parameters() {
    expect_error(
        "@if (foo) {hello} @else (bar) {goodbye}",
        "@else block cannot have parameters",
    );
}

#[test]
fn if_validation_should_report_a_conditional_with_multiple_else_blocks() {
    expect_error(
        "@if (foo) {hello} @else {goodbye} @else {goodbye again}",
        "Conditional can only have one @else block",
    );
}

#[test]
fn if_validation_should_report_an_else_if_block_after_an_else_block() {
    expect_error(
        "@if (foo) {hello} @else {goodbye} @else (if bar) {goodbye again}",
        "@else block must be last inside the conditional",
    );
}

#[test]
fn if_validation_should_throw_if_as_expression_is_not_a_valid_identifier() {
    expect_error(
        "@if (foo; as foo && bar) {hello}",
        r#""as" expression must be a valid JavaScript identifier"#,
    );
}

#[test]
fn if_validation_should_report_consecutive_if_statements_without_a_block_in_between() {
    expect_error("@if (foo) @if (bar) {hello}", r#"Incomplete block "if""#);
}

// ============================================================================
// @let declarations
// ============================================================================

#[test]
fn let_declarations_should_parse_a_let_declaration() {
    expect_from_html(
        "@let foo = 123 + 456;",
        vec![hrow!["LetDeclaration", "foo", "123 + 456"]],
    );
}

#[test]
fn let_declarations_should_report_syntax_errors_in_the_let_declaration_value() {
    expect_error(
        "@let foo = {one: 1;",
        "Parser Error: Missing expected } at the end of the expression [{one: 1]",
    );
}

#[test]
fn let_declarations_should_report_a_let_declaration_with_no_value() {
    expect_error("@let foo =  ;", "@let declaration value cannot be empty");
}

#[test]
fn let_declarations_should_produce_a_text_node_when_let_is_used_inside_ng_non_bindable() {
    expect_from_html(
        "<div ngNonBindable>@let foo = 123;</div>",
        vec![
            hrow!["Element", "div"],
            hrow!["TextAttribute", "ngNonBindable", ""],
            hrow!["Text", "@let foo = 123;"],
        ],
    );
}

// ============================================================================
// ng-container bindings
// ============================================================================

#[test]
fn should_report_an_error_for_attribute_bindings_on_ng_container() {
    let errors = parse_r3_with_options(
        r#"<ng-container [attr.title]="'test'"></ng-container>"#,
        ParseR3Options {
            ignore_error: true,
            ..ParseR3Options::default()
        },
    )
    .errors;
    assert_eq!(errors.len(), 1);
    assert_eq!(
        errors[0].msg,
        "Attribute bindings are not supported on ng-container. Use property bindings instead."
    );
}

#[test]
fn should_not_report_an_error_on_non_attr_bindings_on_ng_container() {
    let errors = parse_r3_with_options(
        r#"<ng-container *ngIf"test" [ngTemplateOutlet]="foo"></ng-container>"#,
        ParseR3Options {
            ignore_error: true,
            ..ParseR3Options::default()
        },
    )
    .errors;
    assert!(errors.is_empty());
}

// Pre-v23 behavior (`xit` in Angular's `r3_template_transform_spec.ts` lines 2870, 2878, 2892):
// Class bindings and class interpolation on `ng-container` do not report errors in Angular pre-v23.
#[test]
fn pre_v23_does_not_report_an_error_for_class_bindings_on_ng_container() {
    let errors = parse_r3_with_options(
        r#"<ng-container [class.foo]="true"></ng-container>"#,
        ParseR3Options {
            ignore_error: true,
            ..ParseR3Options::default()
        },
    )
    .errors;
    assert!(errors.is_empty());
}

#[test]
fn pre_v23_does_not_report_an_error_for_class_property_bindings_on_ng_container() {
    let errors = parse_r3_with_options(
        r#"<ng-container [class]="'my-class'"></ng-container>"#,
        ParseR3Options {
            ignore_error: true,
            ..ParseR3Options::default()
        },
    )
    .errors;
    assert!(errors.is_empty());
}

#[test]
fn pre_v23_does_not_report_an_error_for_class_interpolation_on_ng_container() {
    let errors = parse_r3_with_options(
        r#"<ng-container class="{{foo}}"></ng-container>"#,
        ParseR3Options {
            ignore_error: true,
            ..ParseR3Options::default()
        },
    )
    .errors;
    assert!(errors.is_empty());
}

// ============================================================================
// @content blocks
// ============================================================================

#[test]
fn content_blocks_should_parse_a_valid_content_block() {
    expect_from_html(
        "
        @content(icon) {
          <span>Icon content</span>
        }
      ",
        vec![
            hrow!["ContentBlock", "icon"],
            hrow!["Element", "span"],
            hrow!["Text", "Icon content"],
        ],
    );
}

#[test]
fn content_blocks_should_error_on_invalid_name() {
    expect_error(
        "@content(inv-alid) {}",
        "@content name must be a valid JavaScript identifier",
    );
}

#[test]
fn content_blocks_should_error_if_content_block_has_missing_parameter() {
    expect_error(
        "@content {}",
        "@content block must have one or two parameters",
    );
}

#[test]
fn content_blocks_should_error_if_content_block_has_multiple_parameters() {
    expect_error(
        "@content(icon, text) {}",
        "@content block must have exactly one name parameter",
    );
}

#[test]
fn content_blocks_should_parse_a_valid_content_block_with_variables() {
    expect_from_html(
        "
        @content(icon; let a, b) {
          <span>Icon content</span>
        }
      ",
        vec![
            hrow!["ContentBlock", "icon"],
            hrow!["Variable", "a", ""],
            hrow!["Variable", "b", ""],
            hrow!["Element", "span"],
            hrow!["Text", "Icon content"],
        ],
    );
}

#[test]
fn content_blocks_should_error_if_a_variable_is_assigned_a_value() {
    expect_error(
        "@content(icon; let a = 123) {}",
        "@content block variables cannot be assigned a value",
    );
    expect_error(
        "@content(icon; let a, b = something) {}",
        "@content block variables cannot be assigned a value",
    );
}

#[test]
fn content_blocks_should_error_on_invalid_variable_name() {
    expect_error(
        "@content(icon; let inv-alid) {}",
        r#"Variable name "inv-alid" must be a valid JavaScript identifier"#,
    );
    expect_error(
        "@content(icon; let a, inv-alid) {}",
        r#"Variable name "inv-alid" must be a valid JavaScript identifier"#,
    );
}

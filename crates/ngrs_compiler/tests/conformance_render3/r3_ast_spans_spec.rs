//! 1:1 port of `@angular/compiler/test/render3/r3_ast_spans_spec.ts`.

use pretty_assertions::assert_eq;

use ngrs_compiler::render3::r3_ast as t;
use ngrs_compiler::util::ParseSourceSpan;

use super::util::parse_r3 as parse;

#[derive(Default)]
struct R3AstSourceSpans {
    result: Vec<Vec<String>>,
}

fn humanize_span(span: Option<&ParseSourceSpan>) -> String {
    match span {
        Some(s) => s.to_string(),
        None => "<empty>".to_string(),
    }
}

impl t::Visitor for R3AstSourceSpans {
    type Result = ();

    fn visit_element(&mut self, element: &t::Element) {
        self.result.push(vec![
            "Element".to_string(),
            humanize_span(Some(&element.source_span)),
            humanize_span(Some(&element.start_source_span)),
            humanize_span(element.end_source_span.as_ref()),
        ]);
        for attr in &element.attributes {
            attr.visit(self);
        }
        for input in &element.inputs {
            input.visit(self);
        }
        for output in &element.outputs {
            output.visit(self);
        }
        for reference in &element.references {
            reference.visit(self);
        }
        t::visit_all(self, &element.children);
    }

    fn visit_template(&mut self, template: &t::Template) {
        self.result.push(vec![
            "Template".to_string(),
            humanize_span(Some(&template.source_span)),
            humanize_span(Some(&template.start_source_span)),
            humanize_span(template.end_source_span.as_ref()),
        ]);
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
        for reference in &template.references {
            reference.visit(self);
        }
        for var in &template.variables {
            var.visit(self);
        }
        t::visit_all(self, &template.children);
    }

    fn visit_content(&mut self, content: &t::Content) {
        self.result.push(vec![
            "Content".to_string(),
            humanize_span(Some(&content.source_span)),
        ]);
        for attr in &content.attributes {
            attr.visit(self);
        }
        t::visit_all(self, &content.children);
    }

    fn visit_content_block(&mut self, block: &t::ContentBlock) {
        self.result.push(vec![
            "ContentBlock".to_string(),
            humanize_span(Some(&block.source_span)),
            humanize_span(Some(&block.start_source_span)),
            humanize_span(block.end_source_span.as_ref()),
        ]);
        t::visit_all(self, &block.children);
    }

    fn visit_variable(&mut self, variable: &t::Variable) {
        self.result.push(vec![
            "Variable".to_string(),
            humanize_span(Some(&variable.source_span)),
            humanize_span(Some(&variable.key_span)),
            humanize_span(variable.value_span.as_ref()),
        ]);
    }

    fn visit_reference(&mut self, reference: &t::Reference) {
        self.result.push(vec![
            "Reference".to_string(),
            humanize_span(Some(&reference.source_span)),
            humanize_span(Some(&reference.key_span)),
            humanize_span(reference.value_span.as_ref()),
        ]);
    }

    fn visit_text_attribute(&mut self, attribute: &t::TextAttribute) {
        self.result.push(vec![
            "TextAttribute".to_string(),
            humanize_span(Some(&attribute.source_span)),
            humanize_span(attribute.key_span.as_ref()),
            humanize_span(attribute.value_span.as_ref()),
        ]);
    }

    fn visit_bound_attribute(&mut self, attribute: &t::BoundAttribute) {
        self.result.push(vec![
            "BoundAttribute".to_string(),
            humanize_span(Some(&attribute.source_span)),
            humanize_span(Some(&attribute.key_span)),
            humanize_span(attribute.value_span.as_ref()),
        ]);
    }

    fn visit_bound_event(&mut self, event: &t::BoundEvent) {
        self.result.push(vec![
            "BoundEvent".to_string(),
            humanize_span(Some(&event.source_span)),
            humanize_span(Some(&event.key_span)),
            humanize_span(Some(&event.handler_span)),
        ]);
    }

    fn visit_text(&mut self, text: &t::Text) {
        self.result.push(vec![
            "Text".to_string(),
            humanize_span(Some(&text.source_span)),
        ]);
    }

    fn visit_bound_text(&mut self, text: &t::BoundText) {
        self.result.push(vec![
            "BoundText".to_string(),
            humanize_span(Some(&text.source_span)),
        ]);
    }

    fn visit_icu(&mut self, icu: &t::Icu) {
        self.result.push(vec![
            "Icu".to_string(),
            humanize_span(Some(&icu.source_span)),
        ]);
        for var in icu.vars.values() {
            self.result.push(vec![
                "Icu:Var".to_string(),
                humanize_span(Some(&var.source_span)),
            ]);
        }
        for ph in icu.placeholders.values() {
            let span = match ph {
                t::IcuPlaceholderValue::Text(t) => &t.source_span,
                t::IcuPlaceholderValue::BoundText(bt) => &bt.source_span,
            };
            self.result
                .push(vec!["Icu:Placeholder".to_string(), humanize_span(Some(span))]);
        }
    }

    fn visit_deferred_block(&mut self, deferred: &t::DeferredBlock) {
        self.result.push(vec![
            "DeferredBlock".to_string(),
            humanize_span(Some(&deferred.source_span)),
            humanize_span(Some(&deferred.start_source_span)),
            humanize_span(deferred.end_source_span.as_ref()),
        ]);
        deferred.visit_all(self);
    }

    fn visit_switch_block(&mut self, block: &t::SwitchBlock) {
        self.result.push(vec![
            "SwitchBlock".to_string(),
            humanize_span(Some(&block.source_span)),
            humanize_span(Some(&block.start_source_span)),
            humanize_span(block.end_source_span.as_ref()),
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
            "SwitchBlockCase".to_string(),
            humanize_span(Some(&block.source_span)),
            humanize_span(Some(&block.start_source_span)),
        ]);
    }

    fn visit_switch_block_case_group(&mut self, block: &t::SwitchBlockCaseGroup) {
        self.result.push(vec![
            "SwitchBlockCaseGroup".to_string(),
            humanize_span(Some(&block.source_span)),
            humanize_span(Some(&block.start_source_span)),
        ]);
        for c in &block.cases {
            c.visit(self);
        }
        t::visit_all(self, &block.children);
    }

    fn visit_switch_exhaustive_check(&mut self, block: &t::SwitchExhaustiveCheck) {
        self.result.push(vec![
            "SwitchExhaustiveCheck".to_string(),
            humanize_span(Some(&block.source_span)),
            humanize_span(Some(&block.start_source_span)),
        ]);
    }

    fn visit_for_loop_block(&mut self, block: &t::ForLoopBlock) {
        self.result.push(vec![
            "ForLoopBlock".to_string(),
            humanize_span(Some(&block.source_span)),
            humanize_span(Some(&block.start_source_span)),
            humanize_span(block.end_source_span.as_ref()),
        ]);
        self.visit_variable(&block.item);
        for var in &block.context_variables {
            var.visit(self);
        }
        t::visit_all(self, &block.children);
        if let Some(empty) = &block.empty {
            empty.visit(self);
        }
    }

    fn visit_for_loop_block_empty(&mut self, block: &t::ForLoopBlockEmpty) {
        self.result.push(vec![
            "ForLoopBlockEmpty".to_string(),
            humanize_span(Some(&block.source_span)),
            humanize_span(Some(&block.start_source_span)),
        ]);
        t::visit_all(self, &block.children);
    }

    fn visit_if_block(&mut self, block: &t::IfBlock) {
        self.result.push(vec![
            "IfBlock".to_string(),
            humanize_span(Some(&block.source_span)),
            humanize_span(Some(&block.start_source_span)),
            humanize_span(block.end_source_span.as_ref()),
        ]);
        for b in &block.branches {
            b.visit(self);
        }
    }

    fn visit_if_block_branch(&mut self, block: &t::IfBlockBranch) {
        self.result.push(vec![
            "IfBlockBranch".to_string(),
            humanize_span(Some(&block.source_span)),
            humanize_span(Some(&block.start_source_span)),
        ]);
        if let Some(alias) = &block.expression_alias {
            self.visit_variable(alias);
        }
        t::visit_all(self, &block.children);
    }

    fn visit_boundary_block(&mut self, block: &t::BoundaryBlock) {
        self.result.push(vec![
            "BoundaryBlock".to_string(),
            humanize_span(Some(&block.source_span)),
            humanize_span(Some(&block.start_source_span)),
            humanize_span(block.end_source_span.as_ref()),
        ]);
        t::visit_all(self, &block.children);
        for err in &block.error_blocks {
            err.visit(self);
        }
    }

    fn visit_boundary_error_block(&mut self, block: &t::BoundaryErrorBlock) {
        self.result.push(vec![
            "BoundaryErrorBlock".to_string(),
            humanize_span(Some(&block.source_span)),
            humanize_span(Some(&block.start_source_span)),
        ]);
        t::visit_all(self, &block.children);
    }

    fn visit_deferred_trigger(&mut self, trigger: &t::DeferredTrigger) {
        let name = match trigger {
            t::DeferredTrigger::Bound(_) => "BoundDeferredTrigger",
            t::DeferredTrigger::Immediate(_) => "ImmediateDeferredTrigger",
            t::DeferredTrigger::Hover(_) => "HoverDeferredTrigger",
            t::DeferredTrigger::Idle(_) => "IdleDeferredTrigger",
            t::DeferredTrigger::Timer(_) => "TimerDeferredTrigger",
            t::DeferredTrigger::Interaction(_) => "InteractionDeferredTrigger",
            t::DeferredTrigger::Viewport(_) => "ViewportDeferredTrigger",
            t::DeferredTrigger::Never(_) => "NeverDeferredTrigger",
        };
        self.result.push(vec![
            name.to_string(),
            humanize_span(Some(trigger.source_span())),
        ]);
    }

    fn visit_deferred_block_placeholder(&mut self, block: &t::DeferredBlockPlaceholder) {
        self.result.push(vec![
            "DeferredBlockPlaceholder".to_string(),
            humanize_span(Some(&block.source_span)),
            humanize_span(Some(&block.start_source_span)),
            humanize_span(block.end_source_span.as_ref()),
        ]);
        t::visit_all(self, &block.children);
    }

    fn visit_deferred_block_error(&mut self, block: &t::DeferredBlockError) {
        self.result.push(vec![
            "DeferredBlockError".to_string(),
            humanize_span(Some(&block.source_span)),
            humanize_span(Some(&block.start_source_span)),
            humanize_span(block.end_source_span.as_ref()),
        ]);
        t::visit_all(self, &block.children);
    }

    fn visit_deferred_block_loading(&mut self, block: &t::DeferredBlockLoading) {
        self.result.push(vec![
            "DeferredBlockLoading".to_string(),
            humanize_span(Some(&block.source_span)),
            humanize_span(Some(&block.start_source_span)),
            humanize_span(block.end_source_span.as_ref()),
        ]);
        t::visit_all(self, &block.children);
    }

    fn visit_unknown_block(&mut self, block: &t::UnknownBlock) {
        self.result.push(vec![
            "UnknownBlock".to_string(),
            humanize_span(Some(&block.source_span)),
        ]);
    }

    fn visit_let_declaration(&mut self, decl: &t::LetDeclaration) {
        self.result.push(vec![
            "LetDeclaration".to_string(),
            humanize_span(Some(&decl.source_span)),
            humanize_span(Some(&decl.name_span)),
            humanize_span(Some(&decl.value_span)),
        ]);
    }
}

fn spans_from_html(html: &str) -> Vec<Vec<String>> {
    let nodes = parse(html).nodes;
    let mut humanizer = R3AstSourceSpans::default();
    t::visit_all(&mut humanizer, &nodes);
    humanizer.result
}

fn expect_from_html(html: &str, expected: &[&[&str]]) {
    let expected_vec: Vec<Vec<String>> = expected
        .iter()
        .map(|row| row.iter().map(|s| (*s).to_string()).collect())
        .collect();
    assert_eq!(spans_from_html(html), expected_vec);
}

// describe('nodes without binding')
#[test]
fn is_correct_for_text_nodes() {
    expect_from_html("a", &[&["Text", "a"]]);
}

#[test]
fn is_correct_for_elements_with_attributes() {
    expect_from_html(
        r#"<div a="b"></div>"#,
        &[
            &["Element", r#"<div a="b"></div>"#, r#"<div a="b">"#, "</div>"],
            &["TextAttribute", r#"a="b""#, "a", "b"],
        ],
    );
}

#[test]
fn is_correct_for_elements_with_attributes_without_value() {
    expect_from_html(
        "<div a></div>",
        &[
            &["Element", "<div a></div>", "<div a>", "</div>"],
            &["TextAttribute", "a", "a", "<empty>"],
        ],
    );
}

#[test]
fn is_correct_for_self_closing_elements_with_trailing_whitespace() {
    expect_from_html(
        "<input />\n  <span>\n</span>",
        &[
            &["Element", "<input />", "<input />", "<input />"],
            &["Element", "<span>\n</span>", "<span>", "</span>"],
        ],
    );
}

// describe('bound text nodes')
#[test]
fn is_correct_for_bound_text_nodes() {
    expect_from_html("{{a}}", &[&["BoundText", "{{a}}"]]);
}

// describe('bound attributes')
#[test]
fn is_correct_for_bound_properties() {
    expect_from_html(
        r#"<div [someProp]="v"></div>"#,
        &[
            &[
                "Element",
                r#"<div [someProp]="v"></div>"#,
                r#"<div [someProp]="v">"#,
                "</div>",
            ],
            &["BoundAttribute", r#"[someProp]="v""#, "someProp", "v"],
        ],
    );
}

#[test]
fn is_correct_for_bound_properties_without_value() {
    expect_from_html(
        "<div [someProp]></div>",
        &[
            &["Element", "<div [someProp]></div>", "<div [someProp]>", "</div>"],
            &["BoundAttribute", "[someProp]", "someProp", "<empty>"],
        ],
    );
}

#[test]
fn is_correct_for_bound_properties_via_bind() {
    expect_from_html(
        r#"<div bind-prop="v"></div>"#,
        &[
            &[
                "Element",
                r#"<div bind-prop="v"></div>"#,
                r#"<div bind-prop="v">"#,
                "</div>",
            ],
            &["BoundAttribute", r#"bind-prop="v""#, "prop", "v"],
        ],
    );
}

#[test]
fn is_correct_for_bound_properties_via_interpolation() {
    expect_from_html(
        r#"<div prop="{{v}}"></div>"#,
        &[
            &[
                "Element",
                r#"<div prop="{{v}}"></div>"#,
                r#"<div prop="{{v}}">"#,
                "</div>",
            ],
            &["BoundAttribute", r#"prop="{{v}}""#, "prop", "{{v}}"],
        ],
    );
}

#[test]
fn is_correct_for_bound_properties_via_data() {
    expect_from_html(
        r#"<div data-prop="{{v}}"></div>"#,
        &[
            &[
                "Element",
                r#"<div data-prop="{{v}}"></div>"#,
                r#"<div data-prop="{{v}}">"#,
                "</div>",
            ],
            &["BoundAttribute", r#"data-prop="{{v}}""#, "data-prop", "{{v}}"],
        ],
    );
}

#[test]
fn is_correct_for_bound_properties_via_at() {
    expect_from_html(
        r#"<div bind-@animation="v"></div>"#,
        &[
            &[
                "Element",
                r#"<div bind-@animation="v"></div>"#,
                r#"<div bind-@animation="v">"#,
                "</div>",
            ],
            &["BoundAttribute", r#"bind-@animation="v""#, "animation", "v"],
        ],
    );
}

#[test]
fn is_correct_for_bound_properties_via_animation_prefix() {
    expect_from_html(
        r#"<div bind-animate-animationName="v"></div>"#,
        &[
            &[
                "Element",
                r#"<div bind-animate-animationName="v"></div>"#,
                r#"<div bind-animate-animationName="v">"#,
                "</div>",
            ],
            &[
                "BoundAttribute",
                r#"bind-animate-animationName="v""#,
                "animationName",
                "v",
            ],
        ],
    );
}

#[test]
fn is_correct_for_bound_properties_via_at_without_value() {
    expect_from_html(
        "<div @animation></div>",
        &[
            &["Element", "<div @animation></div>", "<div @animation>", "</div>"],
            &["BoundAttribute", "@animation", "animation", "<empty>"],
        ],
    );
}

#[test]
fn should_not_throw_off_span_of_value_in_bound_attribute_when_leading_spaces_are_present() {
    let assert_value_span = |template: &str, start: usize, end: usize| {
        let result = parse(template);
        let t::Node::Element(el) = &result.nodes[0] else {
            panic!("expected Element");
        };
        let span = el.inputs[0].value.ast.source_span();
        assert_eq!(span.start, start);
        assert_eq!(span.end, end);
    };

    assert_value_span(r#"<a [b]="helloWorld"></a>"#, 8, 18);
    assert_value_span(r#"<a [b]=" helloWorld"></a>"#, 9, 19);
    assert_value_span(r#"<a [b]="  helloWorld"></a>"#, 10, 20);
    assert_value_span(r#"<a [b]="   helloWorld"></a>"#, 11, 21);
    assert_value_span(r#"<a [b]="    helloWorld"></a>"#, 12, 22);
    assert_value_span(
        r#"<a [b]="                                          helloWorld"></a>"#,
        50,
        60,
    );
}

#[test]
fn should_not_throw_off_span_of_value_in_template_attribute_when_leading_spaces_are_present() {
    let assert_value_span = |template: &str, start: usize, end: usize| {
        let result = parse(template);
        let t::Node::Template(tpl) = &result.nodes[0] else {
            panic!("expected Template");
        };
        let t::TemplateAttr::Bound(bound_attr) = &tpl.template_attrs[0] else {
            panic!("expected Bound template attr");
        };
        let span = bound_attr.value.ast.source_span();
        assert_eq!(span.start, start);
        assert_eq!(span.end, end);
    };

    assert_value_span(r#"<ng-container *ngTemplateOutlet="helloWorld"/>"#, 33, 43);
    assert_value_span(r#"<ng-container *ngTemplateOutlet=" helloWorld"/>"#, 34, 44);
    assert_value_span(r#"<ng-container *ngTemplateOutlet="  helloWorld"/>"#, 35, 45);
    assert_value_span(r#"<ng-container *ngTemplateOutlet="   helloWorld"/>"#, 36, 46);
    assert_value_span(r#"<ng-container *ngTemplateOutlet="    helloWorld"/>"#, 37, 47);
    assert_value_span(
        r#"<ng-container *ngTemplateOutlet="                    helloWorld"/>"#,
        53,
        63,
    );
}

// describe('templates')
#[test]
fn templates_is_correct_for_star_directives() {
    expect_from_html(
        "<div *ngIf></div>",
        &[
            &["Template", "<div *ngIf></div>", "<div *ngIf>", "</div>"],
            &["TextAttribute", "ngIf", "ngIf", "<empty>"],
            &["Element", "<div *ngIf></div>", "<div *ngIf>", "</div>"],
        ],
    );
}

#[test]
fn templates_is_correct_for_ng_template() {
    expect_from_html(
        "<ng-template></ng-template>",
        &[&[
            "Template",
            "<ng-template></ng-template>",
            "<ng-template>",
            "</ng-template>",
        ]],
    );
}

#[test]
fn templates_is_correct_for_reference_via_hash() {
    expect_from_html(
        "<ng-template #a></ng-template>",
        &[
            &[
                "Template",
                "<ng-template #a></ng-template>",
                "<ng-template #a>",
                "</ng-template>",
            ],
            &["Reference", "#a", "a", "<empty>"],
        ],
    );
}

#[test]
fn templates_is_correct_for_reference_with_name() {
    expect_from_html(
        r#"<ng-template #a="b"></ng-template>"#,
        &[
            &[
                "Template",
                r#"<ng-template #a="b"></ng-template>"#,
                r#"<ng-template #a="b">"#,
                "</ng-template>",
            ],
            &["Reference", r#"#a="b""#, "a", "b"],
        ],
    );
}

#[test]
fn templates_is_correct_for_reference_via_ref() {
    expect_from_html(
        "<ng-template ref-a></ng-template>",
        &[
            &[
                "Template",
                "<ng-template ref-a></ng-template>",
                "<ng-template ref-a>",
                "</ng-template>",
            ],
            &["Reference", "ref-a", "a", "<empty>"],
        ],
    );
}

#[test]
fn templates_is_correct_for_data_ref_attribute() {
    expect_from_html(
        "<ng-template data-ref-a></ng-template>",
        &[
            &[
                "Template",
                "<ng-template data-ref-a></ng-template>",
                "<ng-template data-ref-a>",
                "</ng-template>",
            ],
            &["TextAttribute", "data-ref-a", "data-ref-a", "<empty>"],
        ],
    );
}

#[test]
fn templates_is_correct_for_variables_via_let() {
    expect_from_html(
        r#"<ng-template let-a="b"></ng-template>"#,
        &[
            &[
                "Template",
                r#"<ng-template let-a="b"></ng-template>"#,
                r#"<ng-template let-a="b">"#,
                "</ng-template>",
            ],
            &["Variable", r#"let-a="b""#, "a", "b"],
        ],
    );
}

#[test]
fn templates_is_correct_for_data_let_attribute() {
    expect_from_html(
        r#"<ng-template data-let-a="b"></ng-template>"#,
        &[
            &[
                "Template",
                r#"<ng-template data-let-a="b"></ng-template>"#,
                r#"<ng-template data-let-a="b">"#,
                "</ng-template>",
            ],
            &["TextAttribute", r#"data-let-a="b""#, "data-let-a", "b"],
        ],
    );
}

#[test]
fn templates_is_correct_for_attributes() {
    expect_from_html(
        r#"<ng-template k1="v1"></ng-template>"#,
        &[
            &[
                "Template",
                r#"<ng-template k1="v1"></ng-template>"#,
                r#"<ng-template k1="v1">"#,
                "</ng-template>",
            ],
            &["TextAttribute", r#"k1="v1""#, "k1", "v1"],
        ],
    );
}

#[test]
fn templates_is_correct_for_bound_attributes() {
    expect_from_html(
        r#"<ng-template [k1]="v1"></ng-template>"#,
        &[
            &[
                "Template",
                r#"<ng-template [k1]="v1"></ng-template>"#,
                r#"<ng-template [k1]="v1">"#,
                "</ng-template>",
            ],
            &["BoundAttribute", r#"[k1]="v1""#, "k1", "v1"],
        ],
    );
}

// describe('inline templates')
#[test]
fn inline_templates_is_correct_for_attribute_and_bound_attributes() {
    expect_from_html(
        r#"<div *ngFor="let item of items"></div>"#,
        &[
            &[
                "Template",
                r#"<div *ngFor="let item of items"></div>"#,
                r#"<div *ngFor="let item of items">"#,
                "</div>",
            ],
            &["TextAttribute", "ngFor", "ngFor", "<empty>"],
            &["BoundAttribute", "of items", "of", "items"],
            &["Variable", "let item ", "item", "<empty>"],
            &[
                "Element",
                r#"<div *ngFor="let item of items"></div>"#,
                r#"<div *ngFor="let item of items">"#,
                "</div>",
            ],
        ],
    );

    expect_from_html(
        r#"<div *ngFor="item of items"></div>"#,
        &[
            &[
                "Template",
                r#"<div *ngFor="item of items"></div>"#,
                r#"<div *ngFor="item of items">"#,
                "</div>",
            ],
            &["BoundAttribute", r#"ngFor="item "#, "ngFor", "item"],
            &["BoundAttribute", "of items", "of", "items"],
            &[
                "Element",
                r#"<div *ngFor="item of items"></div>"#,
                r#"<div *ngFor="item of items">"#,
                "</div>",
            ],
        ],
    );

    expect_from_html(
        r#"<div *ngFor="let item of items; trackBy: trackByFn"></div>"#,
        &[
            &[
                "Template",
                r#"<div *ngFor="let item of items; trackBy: trackByFn"></div>"#,
                r#"<div *ngFor="let item of items; trackBy: trackByFn">"#,
                "</div>",
            ],
            &["TextAttribute", "ngFor", "ngFor", "<empty>"],
            &["BoundAttribute", "of items; ", "of", "items"],
            &["BoundAttribute", "trackBy: trackByFn", "trackBy", "trackByFn"],
            &["Variable", "let item ", "item", "<empty>"],
            &[
                "Element",
                r#"<div *ngFor="let item of items; trackBy: trackByFn"></div>"#,
                r#"<div *ngFor="let item of items; trackBy: trackByFn">"#,
                "</div>",
            ],
        ],
    );
}

#[test]
fn inline_templates_is_correct_for_variables_via_let() {
    expect_from_html(
        r#"<div *ngIf="let a=b"></div>"#,
        &[
            &[
                "Template",
                r#"<div *ngIf="let a=b"></div>"#,
                r#"<div *ngIf="let a=b">"#,
                "</div>",
            ],
            &["TextAttribute", "ngIf", "ngIf", "<empty>"],
            &["Variable", "let a=b", "a", "b"],
            &[
                "Element",
                r#"<div *ngIf="let a=b"></div>"#,
                r#"<div *ngIf="let a=b">"#,
                "</div>",
            ],
        ],
    );
}

#[test]
fn inline_templates_is_correct_for_variables_via_as() {
    expect_from_html(
        r#"<div *ngIf="expr as local"></div>"#,
        &[
            &[
                "Template",
                r#"<div *ngIf="expr as local"></div>"#,
                r#"<div *ngIf="expr as local">"#,
                "</div>",
            ],
            &["BoundAttribute", r#"ngIf="expr "#, "ngIf", "expr"],
            &["Variable", r#"ngIf="expr as local"#, "local", "ngIf"],
            &[
                "Element",
                r#"<div *ngIf="expr as local"></div>"#,
                r#"<div *ngIf="expr as local">"#,
                "</div>",
            ],
        ],
    );
}

// describe('events')
#[test]
fn events_is_correct_for_event_names_case_sensitive() {
    expect_from_html(
        r#"<div (someEvent)="v"></div>"#,
        &[
            &[
                "Element",
                r#"<div (someEvent)="v"></div>"#,
                r#"<div (someEvent)="v">"#,
                "</div>",
            ],
            &["BoundEvent", r#"(someEvent)="v""#, "someEvent", "v"],
        ],
    );
}

#[test]
fn events_is_correct_for_bound_events_via_on() {
    expect_from_html(
        r#"<div on-event="v"></div>"#,
        &[
            &[
                "Element",
                r#"<div on-event="v"></div>"#,
                r#"<div on-event="v">"#,
                "</div>",
            ],
            &["BoundEvent", r#"on-event="v""#, "event", "v"],
        ],
    );
}

#[test]
fn events_is_correct_for_text_attribute_via_data_on() {
    expect_from_html(
        r#"<div data-on-event="v"></div>"#,
        &[
            &[
                "Element",
                r#"<div data-on-event="v"></div>"#,
                r#"<div data-on-event="v">"#,
                "</div>",
            ],
            &["TextAttribute", r#"data-on-event="v""#, "data-on-event", "v"],
        ],
    );
}

#[test]
fn events_is_correct_for_bound_events_and_properties_via_banana_in_a_box() {
    expect_from_html(
        r#"<div [(prop)]="v"></div>"#,
        &[
            &[
                "Element",
                r#"<div [(prop)]="v"></div>"#,
                r#"<div [(prop)]="v">"#,
                "</div>",
            ],
            &["BoundAttribute", r#"[(prop)]="v""#, "prop", "v"],
            &["BoundEvent", r#"[(prop)]="v""#, "prop", "v"],
        ],
    );
}

#[test]
fn events_is_correct_for_bound_events_and_properties_via_bindon() {
    expect_from_html(
        r#"<div bindon-prop="v"></div>"#,
        &[
            &[
                "Element",
                r#"<div bindon-prop="v"></div>"#,
                r#"<div bindon-prop="v">"#,
                "</div>",
            ],
            &["BoundAttribute", r#"bindon-prop="v""#, "prop", "v"],
            &["BoundEvent", r#"bindon-prop="v""#, "prop", "v"],
        ],
    );
}

#[test]
fn events_is_correct_for_text_attribute_and_properties_via_data_bindon() {
    expect_from_html(
        r#"<div data-bindon-prop="v"></div>"#,
        &[
            &[
                "Element",
                r#"<div data-bindon-prop="v"></div>"#,
                r#"<div data-bindon-prop="v">"#,
                "</div>",
            ],
            &[
                "TextAttribute",
                r#"data-bindon-prop="v""#,
                "data-bindon-prop",
                "v",
            ],
        ],
    );
}

#[test]
fn events_is_correct_for_bound_events_via_at() {
    expect_from_html(
        r#"<div (@name.done)="v"></div>"#,
        &[
            &[
                "Element",
                r#"<div (@name.done)="v"></div>"#,
                r#"<div (@name.done)="v">"#,
                "</div>",
            ],
            &["BoundEvent", r#"(@name.done)="v""#, "name.done", "v"],
        ],
    );
}

// describe('references')
#[test]
fn references_is_correct_for_references_via_hash() {
    expect_from_html(
        "<div #a></div>",
        &[
            &["Element", "<div #a></div>", "<div #a>", "</div>"],
            &["Reference", "#a", "a", "<empty>"],
        ],
    );
}

#[test]
fn references_is_correct_for_references_with_name() {
    expect_from_html(
        r#"<div #a="b"></div>"#,
        &[
            &["Element", r#"<div #a="b"></div>"#, r#"<div #a="b">"#, "</div>"],
            &["Reference", r#"#a="b""#, "a", "b"],
        ],
    );
}

#[test]
fn references_is_correct_for_references_via_ref() {
    expect_from_html(
        "<div ref-a></div>",
        &[
            &["Element", "<div ref-a></div>", "<div ref-a>", "</div>"],
            &["Reference", "ref-a", "a", "<empty>"],
        ],
    );
}

// describe('ICU expressions')
#[test]
fn icu_expressions_is_correct_for_variables_and_placeholders() {
    expect_from_html(
        "<span i18n>{item.var, plural, other { {{item.placeholder}} items } }</span>",
        &[
            &[
                "Element",
                "<span i18n>{item.var, plural, other { {{item.placeholder}} items } }</span>",
                "<span i18n>",
                "</span>",
            ],
            &["Icu", "{item.var, plural, other { {{item.placeholder}} items } }"],
            &["Icu:Var", "item.var"],
            &["Icu:Placeholder", "{{item.placeholder}}"],
        ],
    );
}

#[test]
fn icu_expressions_is_correct_for_nested_icus() {
    expect_from_html(
        "<span i18n>{item.var, plural, other { {{item.placeholder}} {nestedVar, plural, other { {{nestedPlaceholder}} }}} }</span>",
        &[
            &[
                "Element",
                "<span i18n>{item.var, plural, other { {{item.placeholder}} {nestedVar, plural, other { {{nestedPlaceholder}} }}} }</span>",
                "<span i18n>",
                "</span>",
            ],
            &[
                "Icu",
                "{item.var, plural, other { {{item.placeholder}} {nestedVar, plural, other { {{nestedPlaceholder}} }}} }",
            ],
            &["Icu:Var", "nestedVar"],
            &["Icu:Var", "item.var"],
            &["Icu:Placeholder", "{{item.placeholder}}"],
            &["Icu:Placeholder", "{{nestedPlaceholder}}"],
        ],
    );
}

// describe('deferred blocks')
#[test]
fn deferred_blocks_is_correct_for_deferred_blocks() {
    let html = concat!(
        "@defer (when isVisible() && foo; on hover(button), timer(10s), idle, immediate, ",
        "interaction(button), viewport(container); prefetch on immediate; ",
        "prefetch when isDataLoaded(); hydrate on interaction; hydrate when isVisible(); hydrate on timer(1200)) {<calendar-cmp [date]=\"current\"/>}",
        "@loading (minimum 1s; after 100ms) {Loading...}",
        "@placeholder (minimum 500) {Placeholder content!}",
        "@error {Loading failed :(}"
    );

    expect_from_html(
        html,
        &[
            &[
                "DeferredBlock",
                "@defer (when isVisible() && foo; on hover(button), timer(10s), idle, immediate, interaction(button), viewport(container); prefetch on immediate; prefetch when isDataLoaded(); hydrate on interaction; hydrate when isVisible(); hydrate on timer(1200)) {<calendar-cmp [date]=\"current\"/>}@loading (minimum 1s; after 100ms) {Loading...}@placeholder (minimum 500) {Placeholder content!}@error {Loading failed :(}",
                "@defer (when isVisible() && foo; on hover(button), timer(10s), idle, immediate, interaction(button), viewport(container); prefetch on immediate; prefetch when isDataLoaded(); hydrate on interaction; hydrate when isVisible(); hydrate on timer(1200)) {",
                "}",
            ],
            &["InteractionDeferredTrigger", "hydrate on interaction"],
            &["BoundDeferredTrigger", "hydrate when isVisible()"],
            &["TimerDeferredTrigger", "hydrate on timer(1200)"],
            &["BoundDeferredTrigger", "when isVisible() && foo"],
            &["HoverDeferredTrigger", "on hover(button)"],
            &["TimerDeferredTrigger", "timer(10s)"],
            &["IdleDeferredTrigger", "idle"],
            &["ImmediateDeferredTrigger", "immediate"],
            &["InteractionDeferredTrigger", "interaction(button)"],
            &["ViewportDeferredTrigger", "viewport(container)"],
            &["ImmediateDeferredTrigger", "prefetch on immediate"],
            &["BoundDeferredTrigger", "prefetch when isDataLoaded()"],
            &[
                "Element",
                r#"<calendar-cmp [date]="current"/>"#,
                r#"<calendar-cmp [date]="current"/>"#,
                r#"<calendar-cmp [date]="current"/>"#,
            ],
            &["BoundAttribute", r#"[date]="current""#, "date", "current"],
            &[
                "DeferredBlockPlaceholder",
                "@placeholder (minimum 500) {Placeholder content!}",
                "@placeholder (minimum 500) {",
                "}",
            ],
            &["Text", "Placeholder content!"],
            &[
                "DeferredBlockLoading",
                "@loading (minimum 1s; after 100ms) {Loading...}",
                "@loading (minimum 1s; after 100ms) {",
                "}",
            ],
            &["Text", "Loading..."],
            &["DeferredBlockError", "@error {Loading failed :(}", "@error {", "}"],
            &["Text", "Loading failed :("],
        ],
    );
}

// describe('switch blocks')
#[test]
fn switch_blocks_is_correct_for_switch_blocks() {
    let html = concat!(
        "@switch (cond.kind) {",
        "@case (x()) {X case}",
        "@case ('hello') {Y case}",
        "@case (42) {Z case}",
        "@default {No case matched}",
        "}"
    );

    expect_from_html(
        html,
        &[
            &[
                "SwitchBlock",
                "@switch (cond.kind) {@case (x()) {X case}@case ('hello') {Y case}@case (42) {Z case}@default {No case matched}}",
                "@switch (cond.kind) {",
                "}",
            ],
            &["SwitchBlockCaseGroup", "@case (x()) {X case}", "@case (x()) {"],
            &["SwitchBlockCase", "@case (x()) {X case}", "@case (x()) {"],
            &["Text", "X case"],
            &[
                "SwitchBlockCaseGroup",
                "@case ('hello') {Y case}",
                "@case ('hello') {",
            ],
            &[
                "SwitchBlockCase",
                "@case ('hello') {Y case}",
                "@case ('hello') {",
            ],
            &["Text", "Y case"],
            &["SwitchBlockCaseGroup", "@case (42) {Z case}", "@case (42) {"],
            &["SwitchBlockCase", "@case (42) {Z case}", "@case (42) {"],
            &["Text", "Z case"],
            &["SwitchBlockCaseGroup", "@default {No case matched}", "@default {"],
            &["SwitchBlockCase", "@default {No case matched}", "@default {"],
            &["Text", "No case matched"],
        ],
    );
}

#[test]
fn switch_blocks_is_correct_for_switch_blocks_with_consecutive_cases() {
    let html = concat!(
        "@switch (cond.kind) {",
        "@case (x()) @case ('hello') {X case}",
        "@default {No case matched}",
        "}"
    );

    expect_from_html(
        html,
        &[
            &[
                "SwitchBlock",
                "@switch (cond.kind) {@case (x()) @case ('hello') {X case}@default {No case matched}}",
                "@switch (cond.kind) {",
                "}",
            ],
            &[
                "SwitchBlockCaseGroup",
                "@case (x()) @case ('hello') {X case}",
                "@case (x()) @case ('hello') {",
            ],
            &["SwitchBlockCase", "@case (x()) ", "@case (x()) "],
            &[
                "SwitchBlockCase",
                "@case ('hello') {X case}",
                "@case ('hello') {",
            ],
            &["Text", "X case"],
            &["SwitchBlockCaseGroup", "@default {No case matched}", "@default {"],
            &["SwitchBlockCase", "@default {No case matched}", "@default {"],
            &["Text", "No case matched"],
        ],
    );
}

#[test]
fn switch_blocks_is_correct_for_switch_blocks_with_exhaustive_checking() {
    let html = "@switch (cond.kind) {@case (x()) {X case}@default never;}";

    expect_from_html(
        html,
        &[
            &[
                "SwitchBlock",
                "@switch (cond.kind) {@case (x()) {X case}@default never;}",
                "@switch (cond.kind) {",
                "}",
            ],
            &["SwitchBlockCaseGroup", "@case (x()) {X case}", "@case (x()) {"],
            &["SwitchBlockCase", "@case (x()) {X case}", "@case (x()) {"],
            &["Text", "X case"],
            &["SwitchExhaustiveCheck", "@default never;", "@default never;"],
        ],
    );
}

// describe('for loop blocks')
#[test]
fn for_loop_blocks_is_correct_for_loop_blocks() {
    let html = concat!(
        "@for (item of items.foo.bar; track item.id; let i = $index, _o_d_d_ = $odd) {<h1>{{ item }}</h1>}",
        "@empty {There were no items in the list.}"
    );

    expect_from_html(
        html,
        &[
            &[
                "ForLoopBlock",
                "@for (item of items.foo.bar; track item.id; let i = $index, _o_d_d_ = $odd) {<h1>{{ item }}</h1>}@empty {There were no items in the list.}",
                "@for (item of items.foo.bar; track item.id; let i = $index, _o_d_d_ = $odd) {",
                "}",
            ],
            &["Variable", "item", "item", "<empty>"],
            &["Variable", "", "", "<empty>"],
            &["Variable", "", "", "<empty>"],
            &["Variable", "", "", "<empty>"],
            &["Variable", "", "", "<empty>"],
            &["Variable", "", "", "<empty>"],
            &["Variable", "", "", "<empty>"],
            &["Variable", "i = $index", "i", "$index"],
            &["Variable", "_o_d_d_ = $odd", "_o_d_d_", "$odd"],
            &["Element", "<h1>{{ item }}</h1>", "<h1>", "</h1>"],
            &["BoundText", "{{ item }}"],
            &[
                "ForLoopBlockEmpty",
                "@empty {There were no items in the list.}",
                "@empty {",
            ],
            &["Text", "There were no items in the list."],
        ],
    );
}

// describe('if blocks')
#[test]
fn if_blocks_is_correct_for_if_blocks() {
    let html = concat!(
        "@if (cond.expr; as foo) {Main case was true!}",
        "@else if (other.expr) {Extra case was true!}",
        "@else {False case!}"
    );

    expect_from_html(
        html,
        &[
            &[
                "IfBlock",
                "@if (cond.expr; as foo) {Main case was true!}@else if (other.expr) {Extra case was true!}@else {False case!}",
                "@if (cond.expr; as foo) {",
                "}",
            ],
            &[
                "IfBlockBranch",
                "@if (cond.expr; as foo) {Main case was true!}",
                "@if (cond.expr; as foo) {",
            ],
            &["Variable", "foo", "foo", "<empty>"],
            &["Text", "Main case was true!"],
            &[
                "IfBlockBranch",
                "@else if (other.expr) {Extra case was true!}",
                "@else if (other.expr) {",
            ],
            &["Text", "Extra case was true!"],
            &["IfBlockBranch", "@else {False case!}", "@else {"],
            &["Text", "False case!"],
        ],
    );
}

// describe('@let declaration')
#[test]
fn let_declaration_is_correct_for_a_let_declaration() {
    expect_from_html(
        "@let foo = 123;",
        &[&["LetDeclaration", "@let foo = 123;", "foo", "123"]],
    );
}

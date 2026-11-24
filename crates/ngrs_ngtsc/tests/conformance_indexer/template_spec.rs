//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/indexer/test/template_spec.ts`.

use indexmap::IndexSet;
use ngrs_compiler::indexer::{
    AbsoluteSourceSpan, AbstractBoundTemplate, AttributeIdentifier, BoundAttributeIdentifier,
    DirectiveReference, ElementIdentifier, ElementOrTemplateIdentifier, ExpressionTargetIdentifier,
    IdentifierKind, LetDeclarationIdentifier, PipeIdentifier, PropertyIdentifier,
    ReferenceIdentifier, ReferenceIdentifierTarget, TargetNode, TemplateNodeIdentifier,
    TopLevelIdentifier, VariableIdentifier, get_indexer_template_identifiers,
};
use ngrs_compiler::render3::view::template::ParseTemplateOptions;
use ngrs_ngtsc::file_system::testing::run_in_each_file_system;
use ngrs_ngtsc::reflection::DeclarationNode;
use pretty_assertions::assert_eq;

use crate::util::{
    TestComponentSpec, TestPipeSpec, get_bound_template, get_component_declaration,
};

fn bind(template: &str) -> Box<dyn AbstractBoundTemplate<DeclarationNode>> {
    get_bound_template(
        template,
        ParseTemplateOptions {
            preserve_whitespaces: Some(true),
            leading_trivia_chars: Some(Vec::new()),
            ..ParseTemplateOptions::default()
        },
        &[],
        &[],
    )
}

fn get_template_identifiers(
    bound_template: &dyn AbstractBoundTemplate<DeclarationNode>,
) -> IndexSet<TopLevelIdentifier<DeclarationNode>> {
    get_indexer_template_identifiers(bound_template).identifiers
}

fn assert_contains_all(
    actual: &IndexSet<TopLevelIdentifier<DeclarationNode>>,
    expected: &[TopLevelIdentifier<DeclarationNode>],
) {
    for item in expected {
        assert!(
            actual.contains(item),
            "expected identifiers to contain:\n  {item:#?}\nactual:\n  {actual:#?}"
        );
    }
}

// ============================================================================
// getTemplateIdentifiers
// ============================================================================

#[test]
fn get_template_identifiers_should_handle_svg_elements() {
    run_in_each_file_system(|_os| {
        let template = "<svg></svg>";
        let refs = get_template_identifiers(&*bind(template));

        let r = &refs[0];
        assert_eq!(
            *r,
            TopLevelIdentifier::Element(ElementIdentifier::new(
                "svg",
                AbsoluteSourceSpan::new(1, 4),
                IndexSet::new(),
                IndexSet::new(),
            ))
        );
    });
}

#[test]
fn get_template_identifiers_should_handle_svg_elements_on_templates() {
    run_in_each_file_system(|_os| {
        let template = r#"<svg *ngIf="true"></svg>"#;
        let refs = get_template_identifiers(&*bind(template));

        let r = &refs[0];
        assert_eq!(
            *r,
            TopLevelIdentifier::Template(TemplateNodeIdentifier::new(
                "svg",
                AbsoluteSourceSpan::new(1, 4),
                IndexSet::new(),
                IndexSet::new(),
            ))
        );
    });
}

#[test]
fn get_template_identifiers_should_handle_comments_in_interpolations() {
    run_in_each_file_system(|_os| {
        let template = "{{foo // comment}}";
        let refs = get_template_identifiers(&*bind(template));

        let r = &refs[0];
        assert_eq!(
            *r,
            TopLevelIdentifier::Property(PropertyIdentifier::new(
                "foo",
                AbsoluteSourceSpan::new(2, 5),
                None,
            ))
        );
    });
}

#[test]
fn get_template_identifiers_should_handle_whitespace_and_comments_in_interpolations() {
    run_in_each_file_system(|_os| {
        let template = "{{   foo // comment   }}";
        let refs = get_template_identifiers(&*bind(template));

        let r = &refs[0];
        assert_eq!(
            *r,
            TopLevelIdentifier::Property(PropertyIdentifier::new(
                "foo",
                AbsoluteSourceSpan::new(5, 8),
                None,
            ))
        );
    });
}

#[test]
fn get_template_identifiers_works_when_structural_directives_are_on_templates() {
    run_in_each_file_system(|_os| {
        let template = r#"<ng-template *ngIf="true">"#;
        let refs = get_template_identifiers(&*bind(template));

        let r = &refs[0];
        assert_eq!(
            *r,
            TopLevelIdentifier::Template(TemplateNodeIdentifier::new(
                "ng-template",
                AbsoluteSourceSpan::new(1, 12),
                IndexSet::new(),
                IndexSet::new(),
            ))
        );
    });
}

#[test]
fn get_template_identifiers_should_generate_nothing_in_empty_template() {
    run_in_each_file_system(|_os| {
        let template = "";
        let refs = get_template_identifiers(&*bind(template));

        assert_eq!(refs.len(), 0);
    });
}

#[test]
fn get_template_identifiers_should_ignore_comments() {
    run_in_each_file_system(|_os| {
        let template = "<!-- {{comment}} -->";
        let refs = get_template_identifiers(&*bind(template));

        assert_eq!(refs.len(), 0);
    });
}

#[test]
fn get_template_identifiers_should_handle_arbitrary_whitespace() {
    run_in_each_file_system(|_os| {
        let template = "\n\n   {{foo}}";
        let refs = get_template_identifiers(&*bind(template));

        let r = &refs[0];
        assert_eq!(
            *r,
            TopLevelIdentifier::Property(PropertyIdentifier::new(
                "foo",
                AbsoluteSourceSpan::new(7, 10),
                None,
            ))
        );
    });
}

#[test]
fn get_template_identifiers_should_resist_collisions() {
    run_in_each_file_system(|_os| {
        let template = r#"<div [bar]="bar ? bar : bar"></div>"#;
        let refs = get_template_identifiers(&*bind(template));

        assert_contains_all(
            &refs,
            &[
                TopLevelIdentifier::Property(PropertyIdentifier::new(
                    "bar",
                    AbsoluteSourceSpan::new(12, 15),
                    None,
                )),
                TopLevelIdentifier::Property(PropertyIdentifier::new(
                    "bar",
                    AbsoluteSourceSpan::new(18, 21),
                    None,
                )),
                TopLevelIdentifier::Property(PropertyIdentifier::new(
                    "bar",
                    AbsoluteSourceSpan::new(24, 27),
                    None,
                )),
            ],
        );
    });
}

// ============================================================================
// getTemplateIdentifiers > generates identifiers for PropertyReads
// ============================================================================

#[test]
fn property_reads_should_discover_component_properties() {
    run_in_each_file_system(|_os| {
        let template = "{{foo}}";
        let refs = get_template_identifiers(&*bind(template));
        assert_eq!(refs.len(), 1);

        let r = &refs[0];
        assert_eq!(
            *r,
            TopLevelIdentifier::Property(PropertyIdentifier::new(
                "foo",
                AbsoluteSourceSpan::new(2, 5),
                None,
            ))
        );
    });
}

#[test]
fn property_reads_should_discover_component_properties_read_using_this_as_a_receiver() {
    run_in_each_file_system(|_os| {
        let template = "{{this.foo}}";
        let refs = get_template_identifiers(&*bind(template));
        assert_eq!(refs.len(), 1);

        let r = &refs[0];
        assert_eq!(
            *r,
            TopLevelIdentifier::Property(PropertyIdentifier::new(
                "foo",
                AbsoluteSourceSpan::new(7, 10),
                None,
            ))
        );
    });
}

#[test]
fn property_reads_should_discover_nested_properties() {
    run_in_each_file_system(|_os| {
        let template = "<div><span>{{foo}}</span></div>";
        let refs = get_template_identifiers(&*bind(template));

        assert_contains_all(
            &refs,
            &[TopLevelIdentifier::Property(PropertyIdentifier::new(
                "foo",
                AbsoluteSourceSpan::new(13, 16),
                None,
            ))],
        );
    });
}

#[test]
fn property_reads_should_ignore_identifiers_that_are_not_implicitly_received_by_the_template() {
    run_in_each_file_system(|_os| {
        let template = "{{foo.bar.baz}}";
        let refs = get_template_identifiers(&*bind(template));
        assert_eq!(refs.len(), 1);

        let r = &refs[0];
        assert_eq!(r.name(), "foo");
    });
}

#[test]
fn property_reads_should_discover_properties_in_bound_attributes() {
    run_in_each_file_system(|_os| {
        let template = r#"<div [bar]="bar"></div>"#;
        let refs = get_template_identifiers(&*bind(template));

        assert_contains_all(
            &refs,
            &[TopLevelIdentifier::Property(PropertyIdentifier::new(
                "bar",
                AbsoluteSourceSpan::new(12, 15),
                None,
            ))],
        );
    });
}

#[test]
fn property_reads_should_handle_bound_attributes_with_no_value() {
    run_in_each_file_system(|_os| {
        let template = "<div [bar]></div>";
        let refs = get_template_identifiers(&*bind(template));

        let ref_arr: Vec<_> = refs.into_iter().collect();
        assert_eq!(
            ref_arr,
            vec![TopLevelIdentifier::Element(ElementIdentifier::new(
                "div",
                AbsoluteSourceSpan::new(1, 4),
                IndexSet::new(),
                IndexSet::new(),
            ))]
        );
    });
}

#[test]
fn property_reads_should_discover_variables_in_bound_attributes() {
    run_in_each_file_system(|_os| {
        let template = r#"<div #div [value]="div.innerText"></div>"#;
        let refs = get_template_identifiers(&*bind(template));
        let element_reference = ElementIdentifier::new(
            "div",
            AbsoluteSourceSpan::new(1, 4),
            IndexSet::new(),
            IndexSet::new(),
        );
        let reference = ReferenceIdentifier::new(
            "div",
            AbsoluteSourceSpan::new(6, 9),
            Some(ReferenceIdentifierTarget::new(
                ElementOrTemplateIdentifier::Element(element_reference),
                None,
            )),
        );

        assert_contains_all(
            &refs,
            &[TopLevelIdentifier::Property(PropertyIdentifier::new(
                "div",
                AbsoluteSourceSpan::new(19, 22),
                Some(ExpressionTargetIdentifier::Reference(reference)),
            ))],
        );
    });
}

#[test]
fn property_reads_should_discover_properties_in_template_expressions() {
    run_in_each_file_system(|_os| {
        let template = r#"<div [bar]="bar ? bar1 : bar2"></div>"#;
        let refs = get_template_identifiers(&*bind(template));

        assert_contains_all(
            &refs,
            &[
                TopLevelIdentifier::Property(PropertyIdentifier::new(
                    "bar",
                    AbsoluteSourceSpan::new(12, 15),
                    None,
                )),
                TopLevelIdentifier::Property(PropertyIdentifier::new(
                    "bar1",
                    AbsoluteSourceSpan::new(18, 22),
                    None,
                )),
                TopLevelIdentifier::Property(PropertyIdentifier::new(
                    "bar2",
                    AbsoluteSourceSpan::new(25, 29),
                    None,
                )),
            ],
        );
    });
}

#[test]
fn property_reads_should_discover_properties_in_structural_directive() {
    run_in_each_file_system(|_os| {
        let template = r#"<div *ngFor="let foo of foos"></div>"#;
        let refs = get_template_identifiers(&*bind(template));

        assert_contains_all(
            &refs,
            &[TopLevelIdentifier::Property(PropertyIdentifier::new(
                "foos",
                AbsoluteSourceSpan::new(24, 28),
                None,
            ))],
        );
    });
}

#[test]
fn property_reads_should_discover_properties_in_template_expressions_and_resist_collisions() {
    run_in_each_file_system(|_os| {
        let template = r#"<div *ngFor="let foo of (foos ? foos : foos)"></div>"#;
        let refs = get_template_identifiers(&*bind(template));

        assert_contains_all(
            &refs,
            &[
                TopLevelIdentifier::Property(PropertyIdentifier::new(
                    "foos",
                    AbsoluteSourceSpan::new(25, 29),
                    None,
                )),
                TopLevelIdentifier::Property(PropertyIdentifier::new(
                    "foos",
                    AbsoluteSourceSpan::new(32, 36),
                    None,
                )),
                TopLevelIdentifier::Property(PropertyIdentifier::new(
                    "foos",
                    AbsoluteSourceSpan::new(39, 43),
                    None,
                )),
            ],
        );
    });
}

// ============================================================================
// getTemplateIdentifiers > generates identifiers for property writes
// ============================================================================

#[test]
fn property_writes_should_discover_property_writes_in_bound_events() {
    run_in_each_file_system(|_os| {
        let template = r#"<div (click)="foo=bar"></div>"#;
        let refs = get_template_identifiers(&*bind(template));

        assert_contains_all(
            &refs,
            &[
                TopLevelIdentifier::Property(PropertyIdentifier::new(
                    "foo",
                    AbsoluteSourceSpan::new(14, 17),
                    None,
                )),
                TopLevelIdentifier::Property(PropertyIdentifier::new(
                    "bar",
                    AbsoluteSourceSpan::new(18, 21),
                    None,
                )),
            ],
        );
    });
}

#[test]
fn property_writes_should_discover_nested_property_writes() {
    run_in_each_file_system(|_os| {
        let template = r#"<div><span (click)="foo=bar"></span></div>"#;
        let refs = get_template_identifiers(&*bind(template));

        assert_contains_all(
            &refs,
            &[TopLevelIdentifier::Property(PropertyIdentifier::new(
                "foo",
                AbsoluteSourceSpan::new(20, 23),
                None,
            ))],
        );
    });
}

#[test]
fn property_writes_should_ignore_property_writes_that_are_not_implicitly_received_by_the_template()
{
    run_in_each_file_system(|_os| {
        let template = r#"<div><span (click)="foo.bar=baz"></span></div>"#;
        let refs = get_template_identifiers(&*bind(template));

        let bar = refs.iter().find(|r| r.name().contains("bar"));
        assert_eq!(bar, None);
    });
}

// ============================================================================
// getTemplateIdentifiers > generates identifiers for method calls
// ============================================================================

#[test]
fn method_calls_should_discover_component_method_calls() {
    run_in_each_file_system(|_os| {
        let template = "{{foo()}}";
        let refs = get_template_identifiers(&*bind(template));
        assert_eq!(refs.len(), 1);

        let r = &refs[0];
        assert_eq!(
            *r,
            TopLevelIdentifier::Property(PropertyIdentifier::new(
                "foo",
                AbsoluteSourceSpan::new(2, 5),
                None,
            ))
        );
    });
}

#[test]
fn method_calls_should_discover_nested_properties() {
    run_in_each_file_system(|_os| {
        let template = "<div><span>{{foo()}}</span></div>";
        let refs = get_template_identifiers(&*bind(template));

        assert_contains_all(
            &refs,
            &[TopLevelIdentifier::Property(PropertyIdentifier::new(
                "foo",
                AbsoluteSourceSpan::new(13, 16),
                None,
            ))],
        );
    });
}

#[test]
fn method_calls_should_ignore_identifiers_that_are_not_implicitly_received_by_the_template() {
    run_in_each_file_system(|_os| {
        let template = "{{foo().bar().baz()}}";
        let refs = get_template_identifiers(&*bind(template));
        assert_eq!(refs.len(), 1);

        let r = &refs[0];
        assert_eq!(r.name(), "foo");
    });
}

#[test]
fn method_calls_should_discover_method_calls_in_bound_attributes() {
    run_in_each_file_system(|_os| {
        let template = r#"<div [bar]="bar()"></div>"#;
        let refs = get_template_identifiers(&*bind(template));

        assert_contains_all(
            &refs,
            &[TopLevelIdentifier::Property(PropertyIdentifier::new(
                "bar",
                AbsoluteSourceSpan::new(12, 15),
                None,
            ))],
        );
    });
}

#[test]
fn method_calls_should_discover_method_calls_in_template_expressions() {
    run_in_each_file_system(|_os| {
        let template = r#"<div *ngFor="let foo of foos()"></div>"#;
        let refs = get_template_identifiers(&*bind(template));

        assert_contains_all(
            &refs,
            &[TopLevelIdentifier::Property(PropertyIdentifier::new(
                "foos",
                AbsoluteSourceSpan::new(24, 28),
                None,
            ))],
        );
    });
}

// ============================================================================
// generates identifiers for template reference variables
// ============================================================================

#[test]
fn references_should_discover_references() {
    run_in_each_file_system(|_os| {
        let template = "<div #foo>";
        let refs = get_template_identifiers(&*bind(template));
        let element_reference = ElementIdentifier::new(
            "div",
            AbsoluteSourceSpan::new(1, 4),
            IndexSet::new(),
            IndexSet::new(),
        );

        assert_contains_all(
            &refs,
            &[TopLevelIdentifier::Reference(ReferenceIdentifier::new(
                "foo",
                AbsoluteSourceSpan::new(6, 9),
                Some(ReferenceIdentifierTarget::new(
                    ElementOrTemplateIdentifier::Element(element_reference),
                    None,
                )),
            ))],
        );
    });
}

#[test]
fn references_should_discover_nested_references() {
    run_in_each_file_system(|_os| {
        let template = "<div><span #foo></span></div>";
        let refs = get_template_identifiers(&*bind(template));
        let element_reference = ElementIdentifier::new(
            "span",
            AbsoluteSourceSpan::new(6, 10),
            IndexSet::new(),
            IndexSet::new(),
        );

        assert_contains_all(
            &refs,
            &[TopLevelIdentifier::Reference(ReferenceIdentifier::new(
                "foo",
                AbsoluteSourceSpan::new(12, 15),
                Some(ReferenceIdentifierTarget::new(
                    ElementOrTemplateIdentifier::Element(element_reference),
                    None,
                )),
            ))],
        );
    });
}

#[test]
fn references_should_discover_references_used_in_an_interpolation() {
    run_in_each_file_system(|_os| {
        let template = "<div #foo>{{foo.className}}</div>";
        let refs = get_template_identifiers(&*bind(template));
        let element_identifier = ElementIdentifier::new(
            "div",
            AbsoluteSourceSpan::new(1, 4),
            IndexSet::new(),
            IndexSet::new(),
        );
        let reference_identifier = ReferenceIdentifier::new(
            "foo",
            AbsoluteSourceSpan::new(6, 9),
            Some(ReferenceIdentifierTarget::new(
                ElementOrTemplateIdentifier::Element(element_identifier.clone()),
                None,
            )),
        );

        assert_contains_all(
            &refs,
            &[
                TopLevelIdentifier::Element(element_identifier),
                TopLevelIdentifier::Reference(reference_identifier.clone()),
                TopLevelIdentifier::Property(PropertyIdentifier::new(
                    "foo",
                    AbsoluteSourceSpan::new(12, 15),
                    Some(ExpressionTargetIdentifier::Reference(reference_identifier)),
                )),
            ],
        );
    });
}

#[test]
fn references_should_discover_forward_references() {
    run_in_each_file_system(|_os| {
        let template = "{{foo}}<div #foo></div>";
        let refs = get_template_identifiers(&*bind(template));
        let element_identifier = ElementIdentifier::new(
            "div",
            AbsoluteSourceSpan::new(8, 11),
            IndexSet::new(),
            IndexSet::new(),
        );
        let reference_identifier = ReferenceIdentifier::new(
            "foo",
            AbsoluteSourceSpan::new(13, 16),
            Some(ReferenceIdentifierTarget::new(
                ElementOrTemplateIdentifier::Element(element_identifier.clone()),
                None,
            )),
        );

        assert_contains_all(
            &refs,
            &[
                TopLevelIdentifier::Element(element_identifier),
                TopLevelIdentifier::Reference(reference_identifier.clone()),
                TopLevelIdentifier::Property(PropertyIdentifier::new(
                    "foo",
                    AbsoluteSourceSpan::new(2, 5),
                    Some(ExpressionTargetIdentifier::Reference(reference_identifier)),
                )),
            ],
        );
    });
}

#[test]
fn references_should_generate_information_directive_targets() {
    run_in_each_file_system(|_os| {
        let decl_b = get_component_declaration("class B {}", "B");
        let template = "<div #foo b-selector>";
        let bound_template = get_bound_template(
            template,
            ParseTemplateOptions::default(),
            &[TestComponentSpec {
                selector: Some("[b-selector]"),
                declaration: decl_b.clone(),
                inputs: &[],
                outputs: &[],
            }],
            &[],
        );

        let refs = get_template_identifiers(&*bound_template);
        let foo_ref = refs
            .iter()
            .find(|id| id.name() == "foo")
            .expect("fooRef should be defined");
        assert_eq!(foo_ref.kind(), IdentifierKind::Reference);

        let foo_ref = foo_ref.as_reference().expect("ReferenceIdentifier");
        let target = foo_ref.target.as_ref().expect("target should be defined");
        assert_eq!(
            ngrs_compiler::indexer::TemplateIdentifier::kind(&target.node),
            IdentifierKind::Element
        );
        assert_eq!(
            ngrs_compiler::indexer::TemplateIdentifier::name(&target.node),
            "div"
        );
        assert_eq!(
            ngrs_compiler::indexer::TemplateIdentifier::span(&target.node),
            AbsoluteSourceSpan::new(1, 4)
        );
        assert_eq!(target.directive, Some(decl_b.node));
    });
}

#[test]
fn references_should_discover_references_used_in_an_event_binding() {
    run_in_each_file_system(|_os| {
        let template = r#"<div #foo (ngSubmit)="do(foo)"></div>"#;
        let refs = get_template_identifiers(&*bind(template));
        let element_identifier = ElementIdentifier::new(
            "div",
            AbsoluteSourceSpan::new(1, 4),
            IndexSet::new(),
            IndexSet::new(),
        );
        let reference_identifier = ReferenceIdentifier::new(
            "foo",
            AbsoluteSourceSpan::new(6, 9),
            Some(ReferenceIdentifierTarget::new(
                ElementOrTemplateIdentifier::Element(element_identifier.clone()),
                None,
            )),
        );

        assert_contains_all(
            &refs,
            &[
                TopLevelIdentifier::Element(element_identifier),
                TopLevelIdentifier::Reference(reference_identifier.clone()),
                TopLevelIdentifier::Property(PropertyIdentifier::new(
                    "foo",
                    AbsoluteSourceSpan::new(25, 28),
                    Some(ExpressionTargetIdentifier::Reference(reference_identifier)),
                )),
            ],
        );
    });
}

// ============================================================================
// generates identifiers for template variables
// ============================================================================

#[test]
fn variables_should_discover_variables() {
    run_in_each_file_system(|_os| {
        let template = r#"<div *ngFor="let foo of foos">"#;
        let refs = get_template_identifiers(&*bind(template));

        assert_contains_all(
            &refs,
            &[TopLevelIdentifier::Variable(VariableIdentifier::new(
                "foo",
                AbsoluteSourceSpan::new(17, 20),
            ))],
        );
    });
}

#[test]
fn variables_should_discover_variables_with_let_syntax() {
    run_in_each_file_system(|_os| {
        let template = r#"<ng-template let-var="classVar">"#;
        let refs = get_template_identifiers(&*bind(template));

        assert_contains_all(
            &refs,
            &[TopLevelIdentifier::Variable(VariableIdentifier::new(
                "var",
                AbsoluteSourceSpan::new(17, 20),
            ))],
        );
    });
}

#[test]
fn variables_should_discover_nested_variables() {
    run_in_each_file_system(|_os| {
        let template = r#"<div><span *ngFor="let foo of foos"></span></div>"#;
        let refs = get_template_identifiers(&*bind(template));

        assert_contains_all(
            &refs,
            &[TopLevelIdentifier::Variable(VariableIdentifier::new(
                "foo",
                AbsoluteSourceSpan::new(23, 26),
            ))],
        );
    });
}

#[test]
fn variables_should_discover_references_to_variables() {
    run_in_each_file_system(|_os| {
        let template = r#"<div *ngFor="let foo of foos; let i = index">{{foo + i}}</div>"#;
        let refs = get_template_identifiers(&*bind(template));
        let foo_identifier = VariableIdentifier::new("foo", AbsoluteSourceSpan::new(17, 20));
        let i_identifier = VariableIdentifier::new("i", AbsoluteSourceSpan::new(34, 35));

        assert_contains_all(
            &refs,
            &[
                TopLevelIdentifier::Variable(foo_identifier.clone()),
                TopLevelIdentifier::Property(PropertyIdentifier::new(
                    "foo",
                    AbsoluteSourceSpan::new(47, 50),
                    Some(ExpressionTargetIdentifier::Variable(foo_identifier)),
                )),
                TopLevelIdentifier::Variable(i_identifier.clone()),
                TopLevelIdentifier::Property(PropertyIdentifier::new(
                    "i",
                    AbsoluteSourceSpan::new(53, 54),
                    Some(ExpressionTargetIdentifier::Variable(i_identifier)),
                )),
            ],
        );
    });
}

#[test]
fn variables_should_discover_references_to_variables_used_in_an_event_binding() {
    run_in_each_file_system(|_os| {
        let template = r#"<div *ngFor="let foo of foos" (click)="do(foo)"></div>"#;
        let refs = get_template_identifiers(&*bind(template));
        let variable_identifier = VariableIdentifier::new("foo", AbsoluteSourceSpan::new(17, 20));

        assert_contains_all(
            &refs,
            &[
                TopLevelIdentifier::Variable(variable_identifier.clone()),
                TopLevelIdentifier::Property(PropertyIdentifier::new(
                    "foo",
                    AbsoluteSourceSpan::new(42, 45),
                    Some(ExpressionTargetIdentifier::Variable(variable_identifier)),
                )),
            ],
        );
    });
}

// ============================================================================
// let declarations
// ============================================================================

#[test]
fn let_declarations_should_discover_references_to_let_declaration() {
    run_in_each_file_system(|_os| {
        let template = r#"@let foo = 123; <div [someInput]="foo"></div>"#;
        let refs = get_template_identifiers(&*bind(template));
        let let_identifier = LetDeclarationIdentifier::new("foo", AbsoluteSourceSpan::new(5, 8));

        assert_contains_all(
            &refs,
            &[
                TopLevelIdentifier::LetDeclaration(let_identifier.clone()),
                TopLevelIdentifier::Property(PropertyIdentifier::new(
                    "foo",
                    AbsoluteSourceSpan::new(34, 37),
                    Some(ExpressionTargetIdentifier::LetDeclaration(let_identifier)),
                )),
            ],
        );
    });
}

// ============================================================================
// generates identifiers for elements
// ============================================================================

#[test]
fn elements_should_record_elements_as_element_identifiers() {
    run_in_each_file_system(|_os| {
        let template = "<test-selector>";
        let refs = get_template_identifiers(&*bind(template));
        assert_eq!(refs.len(), 1);

        assert_eq!(refs[0].kind(), IdentifierKind::Element);
    });
}

#[test]
fn elements_should_record_element_names_as_their_selector() {
    run_in_each_file_system(|_os| {
        let template = "<test-selector>";
        let refs = get_template_identifiers(&*bind(template));
        assert_eq!(refs.len(), 1);

        assert_eq!(
            refs[0],
            TopLevelIdentifier::Element(ElementIdentifier::new(
                "test-selector",
                AbsoluteSourceSpan::new(1, 14),
                IndexSet::new(),
                IndexSet::new(),
            ))
        );
    });
}

#[test]
fn elements_should_discover_selectors_in_self_closing_elements() {
    run_in_each_file_system(|_os| {
        let template = "<img />";
        let refs = get_template_identifiers(&*bind(template));
        assert_eq!(refs.len(), 1);

        assert_eq!(
            refs[0],
            TopLevelIdentifier::Element(ElementIdentifier::new(
                "img",
                AbsoluteSourceSpan::new(1, 4),
                IndexSet::new(),
                IndexSet::new(),
            ))
        );
    });
}

#[test]
fn elements_should_discover_selectors_in_elements_with_adjacent_open_and_close_tags() {
    run_in_each_file_system(|_os| {
        let template = "<test-selector></test-selector>";
        let refs = get_template_identifiers(&*bind(template));
        assert_eq!(refs.len(), 1);

        assert_eq!(
            refs[0],
            TopLevelIdentifier::Element(ElementIdentifier::new(
                "test-selector",
                AbsoluteSourceSpan::new(1, 14),
                IndexSet::new(),
                IndexSet::new(),
            ))
        );
    });
}

#[test]
fn elements_should_discover_selectors_in_elements_with_non_adjacent_open_and_close_tags() {
    run_in_each_file_system(|_os| {
        let template = "<test-selector> text </test-selector>";
        let refs = get_template_identifiers(&*bind(template));
        assert_eq!(refs.len(), 1);

        assert_eq!(
            refs[0],
            TopLevelIdentifier::Element(ElementIdentifier::new(
                "test-selector",
                AbsoluteSourceSpan::new(1, 14),
                IndexSet::new(),
                IndexSet::new(),
            ))
        );
    });
}

#[test]
fn elements_should_discover_nested_selectors() {
    run_in_each_file_system(|_os| {
        let template = "<div><span></span></div>";
        let refs = get_template_identifiers(&*bind(template));

        assert_contains_all(
            &refs,
            &[TopLevelIdentifier::Element(ElementIdentifier::new(
                "span",
                AbsoluteSourceSpan::new(6, 10),
                IndexSet::new(),
                IndexSet::new(),
            ))],
        );
    });
}

#[test]
fn elements_should_generate_information_about_attributes() {
    run_in_each_file_system(|_os| {
        let template = r#"<div attrA attrB="val"></div>"#;
        let refs = get_template_identifiers(&*bind(template));

        let attrs = &refs[0].as_element().expect("ElementIdentifier").attributes;
        let expected: IndexSet<AttributeIdentifier> = [
            AttributeIdentifier::new("attrA", AbsoluteSourceSpan::new(5, 10)),
            AttributeIdentifier::new("attrB", AbsoluteSourceSpan::new(11, 22)),
        ]
        .into_iter()
        .collect();
        assert_eq!(*attrs, expected);
    });
}

#[test]
fn elements_should_generate_information_about_used_directives() {
    run_in_each_file_system(|_os| {
        let decl_a = get_component_declaration("class A {}", "A");
        let decl_b = get_component_declaration("class B {}", "B");
        let decl_c = get_component_declaration("class C {}", "C");
        let template = "<a-selector b-selector></a-selector>";
        let bound_template = get_bound_template(
            template,
            ParseTemplateOptions::default(),
            &[
                TestComponentSpec {
                    selector: Some("a-selector"),
                    declaration: decl_a.clone(),
                    inputs: &[],
                    outputs: &[],
                },
                TestComponentSpec {
                    selector: Some("[b-selector]"),
                    declaration: decl_b.clone(),
                    inputs: &[],
                    outputs: &[],
                },
                TestComponentSpec {
                    selector: Some(":not(never-selector)"),
                    declaration: decl_c.clone(),
                    inputs: &[],
                    outputs: &[],
                },
            ],
            &[],
        );

        let refs = get_template_identifiers(&*bound_template);
        let used_directives = &refs[0]
            .as_element()
            .expect("ElementIdentifier")
            .used_directives;
        let expected: IndexSet<DirectiveReference<DeclarationNode>> = [
            DirectiveReference::new(decl_a.node, Some("a-selector".to_owned())),
            DirectiveReference::new(decl_b.node, Some("[b-selector]".to_owned())),
            DirectiveReference::new(decl_c.node, Some(":not(never-selector)".to_owned())),
        ]
        .into_iter()
        .collect();
        assert_eq!(*used_directives, expected);
    });
}

// ============================================================================
// generates identifiers for templates
// ============================================================================

#[test]
fn templates_should_record_templates_as_template_node_identifiers() {
    run_in_each_file_system(|_os| {
        let template = "<ng-template>";
        let refs = get_template_identifiers(&*bind(template));
        assert_eq!(refs.len(), 1);

        assert_eq!(refs[0].kind(), IdentifierKind::Template);
    });
}

#[test]
fn templates_should_record_template_names_as_their_tag_name() {
    run_in_each_file_system(|_os| {
        let template = "<ng-template>";
        let refs = get_template_identifiers(&*bind(template));
        assert_eq!(refs.len(), 1);

        assert_eq!(
            refs[0],
            TopLevelIdentifier::Template(TemplateNodeIdentifier::new(
                "ng-template",
                AbsoluteSourceSpan::new(1, 12),
                IndexSet::new(),
                IndexSet::new(),
            ))
        );
    });
}

#[test]
fn templates_should_discover_nested_templates() {
    run_in_each_file_system(|_os| {
        let template = "<div><ng-template></ng-template></div>";
        let refs = get_template_identifiers(&*bind(template));

        assert_contains_all(
            &refs,
            &[TopLevelIdentifier::Template(TemplateNodeIdentifier::new(
                "ng-template",
                AbsoluteSourceSpan::new(6, 17),
                IndexSet::new(),
                IndexSet::new(),
            ))],
        );
    });
}

#[test]
fn templates_should_generate_information_about_attributes() {
    run_in_each_file_system(|_os| {
        let template = r#"<ng-template attrA attrB="val">"#;
        let refs = get_template_identifiers(&*bind(template));

        let attrs = &refs[0]
            .as_template()
            .expect("TemplateNodeIdentifier")
            .attributes;
        let expected: IndexSet<AttributeIdentifier> = [
            AttributeIdentifier::new("attrA", AbsoluteSourceSpan::new(13, 18)),
            AttributeIdentifier::new("attrB", AbsoluteSourceSpan::new(19, 30)),
        ]
        .into_iter()
        .collect();
        assert_eq!(*attrs, expected);
    });
}

#[test]
fn templates_should_generate_information_about_used_directives() {
    run_in_each_file_system(|_os| {
        let decl_b = get_component_declaration("class B {}", "B");
        let decl_c = get_component_declaration("class C {}", "C");
        let template = "<ng-template b-selector>";
        let bound_template = get_bound_template(
            template,
            ParseTemplateOptions::default(),
            &[
                TestComponentSpec {
                    selector: Some("[b-selector]"),
                    declaration: decl_b.clone(),
                    inputs: &[],
                    outputs: &[],
                },
                TestComponentSpec {
                    selector: Some(":not(never-selector)"),
                    declaration: decl_c.clone(),
                    inputs: &[],
                    outputs: &[],
                },
            ],
            &[],
        );

        let refs = get_template_identifiers(&*bound_template);
        let used_directives = &refs[0]
            .as_template()
            .expect("TemplateNodeIdentifier")
            .used_directives;
        let expected: IndexSet<DirectiveReference<DeclarationNode>> = [
            DirectiveReference::new(decl_b.node, Some("[b-selector]".to_owned())),
            DirectiveReference::new(decl_c.node, Some(":not(never-selector)".to_owned())),
        ]
        .into_iter()
        .collect();
        assert_eq!(*used_directives, expected);
    });
}

#[test]
fn templates_should_handle_interpolations_in_attributes_preceded_by_html_entity() {
    run_in_each_file_system(|_os| {
        let template = r#"<img src="&nbsp;{{foo}}" />"#;
        let refs = get_template_identifiers(&*bind(template));

        let ref_arr: Vec<_> = refs.into_iter().collect();
        assert_eq!(
            ref_arr,
            vec![
                TopLevelIdentifier::Element(ElementIdentifier::new(
                    "img",
                    AbsoluteSourceSpan::new(1, 4),
                    IndexSet::new(),
                    IndexSet::new(),
                )),
                TopLevelIdentifier::Property(PropertyIdentifier::new(
                    "foo",
                    AbsoluteSourceSpan::new(18, 21),
                    None,
                )),
            ]
        );
    });
}

// ============================================================================
// inputs, outputs and pipes
// ============================================================================

#[test]
fn inputs_outputs_pipes_should_discover_bound_attribute_inputs_on_components() {
    run_in_each_file_system(|_os| {
        let comp = r"
        export class MyComp {
          myInput: string;
        }
      ";
        let comp_decl = get_component_declaration(comp, "MyComp");
        let template = r#"<my-comp [myInput]="foo"></my-comp>"#;
        let bound_template = get_bound_template(
            template,
            ParseTemplateOptions::default(),
            &[TestComponentSpec {
                selector: Some("my-comp"),
                declaration: comp_decl.clone(),
                inputs: &[("myInput", "myInput")],
                outputs: &[],
            }],
            &[],
        );
        let refs = get_template_identifiers(&*bound_template);

        assert_contains_all(
            &refs,
            &[TopLevelIdentifier::BoundAttribute(
                BoundAttributeIdentifier::new(
                    "myInput",
                    AbsoluteSourceSpan::new(10, 17),
                    IdentifierKind::Input,
                    Some(TargetNode::new(comp_decl.node)),
                ),
            )],
        );
    });
}

#[test]
fn inputs_outputs_pipes_should_discover_bound_event_outputs_on_components() {
    run_in_each_file_system(|_os| {
        let comp = r"
        export class MyComp {
          myOutput: any;
        }
      ";
        let comp_decl = get_component_declaration(comp, "MyComp");
        let template = r#"<my-comp (myOutput)="handle()"></my-comp>"#;
        let bound_template = get_bound_template(
            template,
            ParseTemplateOptions::default(),
            &[TestComponentSpec {
                selector: Some("my-comp"),
                declaration: comp_decl.clone(),
                inputs: &[],
                outputs: &[("myOutput", "myOutput")],
            }],
            &[],
        );
        let refs = get_template_identifiers(&*bound_template);

        assert_contains_all(
            &refs,
            &[TopLevelIdentifier::BoundAttribute(
                BoundAttributeIdentifier::new(
                    "myOutput",
                    AbsoluteSourceSpan::new(10, 18),
                    IdentifierKind::Output,
                    Some(TargetNode::new(comp_decl.node)),
                ),
            )],
        );
    });
}

#[test]
fn inputs_outputs_pipes_should_discover_static_text_attribute_inputs_on_components() {
    run_in_each_file_system(|_os| {
        let comp = r"
        export class MyComp {
          myInput: string;
        }
      ";
        let comp_decl = get_component_declaration(comp, "MyComp");
        let template = r#"<my-comp myInput="staticVal"></my-comp>"#;
        let bound_template = get_bound_template(
            template,
            ParseTemplateOptions::default(),
            &[TestComponentSpec {
                selector: Some("my-comp"),
                declaration: comp_decl.clone(),
                inputs: &[("myInput", "myInput")],
                outputs: &[],
            }],
            &[],
        );
        let refs = get_template_identifiers(&*bound_template);

        assert_contains_all(
            &refs,
            &[TopLevelIdentifier::BoundAttribute(
                BoundAttributeIdentifier::new(
                    "myInput",
                    AbsoluteSourceSpan::new(9, 16),
                    IdentifierKind::Input,
                    Some(TargetNode::new(comp_decl.node)),
                ),
            )],
        );
    });
}

#[test]
fn inputs_outputs_pipes_should_discover_bound_attribute_inputs_and_event_outputs_on_directives_applied_to_elements()
 {
    run_in_each_file_system(|_os| {
        let dir = r"
        export class MyDir {
          dirInput: string;
          dirOutput: any;
        }
      ";
        let dir_decl = get_component_declaration(dir, "MyDir");
        let template = r#"<div myDir [dirInput]="foo" (dirOutput)="handle()"></div>"#;
        let bound_template = get_bound_template(
            template,
            ParseTemplateOptions::default(),
            &[TestComponentSpec {
                selector: Some("[myDir]"),
                declaration: dir_decl.clone(),
                inputs: &[("dirInput", "dirInput")],
                outputs: &[("dirOutput", "dirOutput")],
            }],
            &[],
        );
        let refs = get_template_identifiers(&*bound_template);

        assert_contains_all(
            &refs,
            &[
                TopLevelIdentifier::BoundAttribute(BoundAttributeIdentifier::new(
                    "dirInput",
                    AbsoluteSourceSpan::new(12, 20),
                    IdentifierKind::Input,
                    Some(TargetNode::new(dir_decl.node)),
                )),
                TopLevelIdentifier::BoundAttribute(BoundAttributeIdentifier::new(
                    "dirOutput",
                    AbsoluteSourceSpan::new(29, 38),
                    IdentifierKind::Output,
                    Some(TargetNode::new(dir_decl.node)),
                )),
            ],
        );
    });
}

#[test]
fn inputs_outputs_pipes_should_not_discover_input_or_output_identifiers_for_native_element_bindings_and_events()
 {
    run_in_each_file_system(|_os| {
        let template = r#"<button [disabled]="isDisabled" (click)="handleClick()" title="nativeTitle"></button>"#;
        let bound_template = get_bound_template(template, ParseTemplateOptions::default(), &[], &[]);
        let refs = get_template_identifiers(&*bound_template);

        let input_or_output_refs: Vec<_> = refs
            .iter()
            .filter(|r| matches!(r.kind(), IdentifierKind::Input | IdentifierKind::Output))
            .collect();
        assert!(input_or_output_refs.is_empty());
    });
}

#[test]
fn inputs_outputs_pipes_should_discover_pipes_in_template_expressions() {
    run_in_each_file_system(|_os| {
        let pipe = r"
        export class MyPipe {
          transform(v: any) { return v; }
        }
      ";
        let pipe_decl = get_component_declaration(pipe, "MyPipe");
        let template = "{{ foo | myPipe }}";
        let bound_template = get_bound_template(
            template,
            ParseTemplateOptions::default(),
            &[],
            &[TestPipeSpec {
                name: "myPipe",
                declaration: pipe_decl.clone(),
            }],
        );
        let refs = get_template_identifiers(&*bound_template);

        assert_contains_all(
            &refs,
            &[TopLevelIdentifier::Pipe(PipeIdentifier::new(
                "myPipe",
                AbsoluteSourceSpan::new(9, 15),
                Some(TargetNode::new(pipe_decl.node)),
            ))],
        );
    });
}

#[test]
fn inputs_outputs_pipes_should_handle_unresolvable_pipes_gracefully() {
    run_in_each_file_system(|_os| {
        let template = "{{ foo | unknownPipe }}";
        let bound_template = get_bound_template(template, ParseTemplateOptions::default(), &[], &[]);
        let refs = get_template_identifiers(&*bound_template);

        assert_contains_all(
            &refs,
            &[TopLevelIdentifier::Pipe(PipeIdentifier::new(
                "unknownPipe",
                AbsoluteSourceSpan::new(9, 20),
                None,
            ))],
        );
    });
}

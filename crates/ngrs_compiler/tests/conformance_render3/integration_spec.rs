//! 1:1 port of `@angular/compiler/test/integration_spec.ts` (compiler-level template parsing,
//! expression binding, pipe, structural directive, i18n, and codegen assertions).

use indexmap::IndexMap;
use pretty_assertions::assert_eq;

use ngrs_compiler::core::ViewEncapsulation;
use ngrs_compiler::directive_matching::{CssSelector, SelectorMatcher};
use ngrs_compiler::expression_parser::{AST, BindingType, LiteralPrimitiveValue};
use ngrs_compiler::output::output_ast as o;
use ngrs_compiler::property_mapping::ClassPropertyMapping;
use ngrs_compiler::render3::r3_ast as t;
use ngrs_compiler::render3::view::{
    BindingConsumer, BindingNode, BoundTarget, DeclarationListEmitMode, DirectiveOwner,
    R3ComponentDeferMetadata, R3ComponentMetadata, R3ComponentTemplateMetadata,
    R3DirectiveDependencyMetadata, R3DirectiveDeps, R3DirectiveMetadata, R3HostMetadata,
    R3InputMetadata, R3LifecycleMetadata, R3PipeDependencyMetadata, R3TargetBinder,
    R3TemplateDependencyMetadata, SimpleDirectiveMeta, Target, TargetBinder,
};
use ngrs_compiler::util::r3_jit_type_source_span;
use ngrs_compiler::{
    ConstantPool, JsEmitter, ParseTemplateOptions, R3Reference, compile_component_from_metadata,
    compile_directive_from_metadata, make_binding_parser, parse_template,
};

fn make_ref(name: &str) -> R3Reference {
    R3Reference {
        value: o::variable(name),
        r#type: o::variable(name),
    }
}

fn base_directive(name: &str, selector: &str) -> R3DirectiveMetadata {
    R3DirectiveMetadata {
        name: name.to_string(),
        r#type: make_ref(name),
        type_argument_count: 0,
        type_source_span: r3_jit_type_source_span("Directive", name, "integration.ts"),
        deps: R3DirectiveDeps::Valid(Vec::new()),
        selector: Some(selector.to_string()),
        queries: Vec::new(),
        view_queries: Vec::new(),
        host: R3HostMetadata::default(),
        lifecycle: R3LifecycleMetadata::default(),
        inputs: IndexMap::new(),
        outputs: IndexMap::new(),
        uses_inheritance: false,
        control_create: None,
        export_as: None,
        providers: None,
        is_standalone: true,
        host_directives: None,
        legacy_optional_chaining: false,
        enable_css_var_namespacing: false,
    }
}

fn compile_component_js(
    name: &str,
    selector: &str,
    template_str: &str,
    declarations: Vec<R3TemplateDependencyMetadata>,
) -> String {
    let parsed = parse_template(template_str, "integration.html", ParseTemplateOptions::default());
    assert!(
        parsed.errors.is_none(),
        "Unexpected template parse errors: {:?}",
        parsed.errors
    );
    let has_directive_dependencies = declarations
        .iter()
        .any(|d| matches!(d, R3TemplateDependencyMetadata::Directive(_)));

    let mut cmp_dir = base_directive(name, selector);
    cmp_dir.type_source_span = r3_jit_type_source_span("Component", name, "integration.ts");

    let meta = R3ComponentMetadata {
        directive: cmp_dir,
        template: R3ComponentTemplateMetadata {
            nodes: parsed.nodes.into(),
            ng_content_selectors: parsed.ng_content_selectors,
            preserve_whitespaces: parsed.preserve_whitespaces,
        },
        declarations,
        defer: R3ComponentDeferMetadata::PerBlock { blocks: Vec::new() },
        declaration_list_emit_mode: DeclarationListEmitMode::Direct,
        styles: parsed.styles,
        external_styles: None,
        encapsulation: ViewEncapsulation::Emulated,
        animations: None,
        view_providers: None,
        relative_context_file_path: "integration.ts".to_string(),
        i18n_use_external_ids: false,
        change_detection: None,
        relative_template_path: Some("integration.html".to_string()),
        has_directive_dependencies,
        raw_imports: None,
        foreign_imports: None,
        enable_template_source_locations: None,
    };

    let mut pool = ConstantPool::default();
    let mut binding_parser = make_binding_parser();
    let compiled = compile_component_from_metadata(&meta, &mut pool, &mut binding_parser);
    assert!(
        binding_parser.errors.is_empty(),
        "Unexpected binding errors: {:?}",
        binding_parser.errors
    );

    let mut stmts = pool.statements;
    stmts.extend(compiled.statements);
    stmts.push(
        o::Expression::BinaryOperator(
            o::ReadPropExpr::new(o::variable(name), "ɵcmp", None, None).set(compiled.expression),
        )
        .to_stmt(),
    );
    JsEmitter::new().emit_statements(&stmts)
}

// ============================================================================
// integration_spec.ts -> describe('directives') -> it('should support dotted selectors')
// ============================================================================

#[test]
fn directives_should_support_dotted_selectors() {
    // 1. Parse template `<div [dot.name]="'foo'"></div>`
    let parsed = parse_template(
        r#"<div [dot.name]="'foo'"></div>"#,
        "integration.html",
        ParseTemplateOptions::default(),
    );
    assert!(parsed.errors.is_none());
    assert_eq!(parsed.nodes.len(), 1);
    let t::Node::Element(div) = &parsed.nodes[0] else {
        panic!("expected Element");
    };
    assert_eq!(div.name, "div");
    assert_eq!(div.inputs.len(), 1);
    assert_eq!(div.inputs[0].name, "dot.name");
    assert_eq!(div.inputs[0].r#type, BindingType::Property);
    assert!(matches!(
        &div.inputs[0].value.ast,
        AST::LiteralPrimitive(p) if p.value == LiteralPrimitiveValue::String("foo".to_string())
    ));

    // 2. Bind against `@Directive({ selector: '[dot.name]', inputs: { value: 'dot.name' } })`
    let mut matcher = SelectorMatcher::new();
    matcher.add_selectables(
        &CssSelector::parse("[dot.name]").unwrap(),
        vec![SimpleDirectiveMeta {
            name: "MyDir".to_string(),
            ref_key: "MyDir#0".to_string(),
            selector: Some("[dot.name]".to_string()),
            inputs: ClassPropertyMapping::from_mapped_object([("value", "dot.name")]),
            ..SimpleDirectiveMeta::default()
        }],
    );
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let bound = binder.bind(Target::from_template(parsed.nodes.clone()));

    let matched = bound
        .get_directives_of_node(&DirectiveOwner::Element(div.clone()))
        .expect("expected MyDir to match [dot.name]");
    assert_eq!(matched.len(), 1);
    assert_eq!(matched[0].name, "MyDir");

    let consumer = bound
        .get_consumer_of_binding(&BindingNode::BoundAttribute(div.inputs[0].clone()))
        .expect("expected consumer");
    assert!(matches!(consumer, BindingConsumer::Directive(d) if d.name == "MyDir"));

    // 3. Full directive + component codegen assertions
    let mut my_dir_meta = base_directive("MyDir", "[dot.name]");
    my_dir_meta.inputs.insert(
        "value".to_string(),
        R3InputMetadata {
            class_property_name: "value".to_string(),
            binding_property_name: "dot.name".to_string(),
            required: false,
            is_signal: false,
            transform_function: None,
        },
    );
    let mut dir_pool = ConstantPool::default();
    let mut dir_bp = make_binding_parser();
    let compiled_dir = compile_directive_from_metadata(&my_dir_meta, &mut dir_pool, &mut dir_bp);
    let dir_js = JsEmitter::new().emit_expression(&compiled_dir.expression);
    assert!(dir_js.contains("i0.ɵɵdefineDirective("), "{dir_js}");
    assert!(dir_js.contains("selectors: [['', 'dot.name', '']]"), "{dir_js}");
    assert!(
        dir_js.contains("inputs: {value: [0, 'dot.name', 'value']}"),
        "{dir_js}"
    );

    let cmp_js = compile_component_js(
        "TestComponent",
        "ng-component",
        r#"<div [dot.name]="'foo'"></div>"#,
        vec![R3TemplateDependencyMetadata::Directive(
            R3DirectiveDependencyMetadata {
                r#type: o::variable("MyDir"),
                selector: "[dot.name]".to_string(),
                inputs: vec!["dot.name".to_string()],
                outputs: Vec::new(),
                export_as: None,
                is_component: false,
            },
        )],
    );
    assert!(cmp_js.contains("TestComponent.ɵcmp = i0.ɵɵdefineComponent("), "{cmp_js}");
    assert!(cmp_js.contains("dependencies: [MyDir]"), "{cmp_js}");
    assert!(
        cmp_js.contains("ɵɵproperty('dot.name', 'foo')")
            || cmp_js.contains("ɵɵproperty('dot.name','foo')"),
        "{cmp_js}"
    );
}

// ============================================================================
// integration_spec.ts -> describe('ng-container') -> it('should work regardless the namespace')
// ============================================================================

#[test]
fn ng_container_should_work_regardless_the_namespace() {
    let tpl = r#"<svg><ng-container *ngIf="1"><rect x="10" y="10" width="30" height="30"></rect></ng-container></svg>"#;

    // 1. Parse template and verify `<ng-container>` inside `<svg>` inherits `:svg:` in R3 AST,
    // which the IR pipeline (`splitNsName` + `ng_container` phase + `namespace` phase) lowers
    // into `ɵɵelementContainer` + `ɵɵnamespaceSVG()` for `<rect>`.
    let parsed = parse_template(tpl, "integration.html", ParseTemplateOptions::default());
    assert!(parsed.errors.is_none());
    let t::Node::Element(svg) = &parsed.nodes[0] else {
        panic!("expected :svg:svg Element");
    };
    assert_eq!(svg.name, ":svg:svg");
    let t::Node::Template(ng_if_tpl) = &svg.children[0] else {
        panic!("expected *ngIf Template");
    };
    assert_eq!(ng_if_tpl.tag_name.as_deref(), Some(":svg:ng-container"));
    let t::Node::Element(ng_container) = &ng_if_tpl.children[0] else {
        panic!("expected :svg:ng-container Element");
    };
    assert_eq!(ng_container.name, ":svg:ng-container");
    let t::Node::Element(rect) = &ng_container.children[0] else {
        panic!("expected :svg:rect Element");
    };
    assert_eq!(rect.name, ":svg:rect");

    // 2. Bind against NgIf structural directive
    let mut matcher = SelectorMatcher::new();
    matcher.add_selectables(
        &CssSelector::parse("[ngIf]").unwrap(),
        vec![SimpleDirectiveMeta {
            name: "NgIf".to_string(),
            ref_key: "NgIf#0".to_string(),
            selector: Some("[ngIf]".to_string()),
            is_structural: true,
            inputs: ClassPropertyMapping::from_mapped_object([("ngIf", "ngIf")]),
            ..SimpleDirectiveMeta::default()
        }],
    );
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let bound = binder.bind(Target::from_template(parsed.nodes.clone()));
    let matched = bound
        .get_directives_of_node(&DirectiveOwner::Template(ng_if_tpl.clone()))
        .expect("expected NgIf to match");
    assert_eq!(matched.len(), 1);
    assert_eq!(matched[0].name, "NgIf");

    // 3. Compile full component and verify SVG namespace + embedded view `<rect>` codegen
    let cmp_js = compile_component_js(
        "MyCmp",
        "ng-component",
        tpl,
        vec![R3TemplateDependencyMetadata::Directive(
            R3DirectiveDependencyMetadata {
                r#type: o::variable("NgIf"),
                selector: "[ngIf]".to_string(),
                inputs: vec!["ngIf".to_string()],
                outputs: Vec::new(),
                export_as: None,
                is_component: false,
            },
        )],
    );
    assert!(cmp_js.contains("ɵɵnamespaceSVG()"), "{cmp_js}");
    assert!(cmp_js.contains("ɵɵtemplate("), "{cmp_js}");
    assert!(cmp_js.contains("ɵɵelementContainer(") || cmp_js.contains("ɵɵelementContainerStart("), "{cmp_js}");
    assert!(cmp_js.contains("'rect'"), "{cmp_js}");
    assert!(cmp_js.contains("dependencies: [NgIf]"), "{cmp_js}");
}

// ============================================================================
// Compiler-level integration: expression binding, pipe, structural directive, i18n, codegen
// ============================================================================

#[test]
fn integration_pipes_structural_directives_i18n_and_codegen() {
    let tpl = r#"<section i18n="card header|Greeting message@@greetingId">Hello {{ user.name | uppercase }}! <span *ngIf="items.length > 0">Count: {{ items.length }}</span></section>"#;
    let js = compile_component_js(
        "GreetingCmp",
        "app-greeting",
        tpl,
        vec![
            R3TemplateDependencyMetadata::Directive(R3DirectiveDependencyMetadata {
                r#type: o::variable("NgIf"),
                selector: "[ngIf]".to_string(),
                inputs: vec!["ngIf".to_string()],
                outputs: Vec::new(),
                export_as: None,
                is_component: false,
            }),
            R3TemplateDependencyMetadata::Pipe(R3PipeDependencyMetadata {
                r#type: o::variable("UpperCasePipe"),
                name: "uppercase".to_string(),
            }),
        ],
    );

    assert!(
        js.contains("$localize `:card header|Greeting message@@greetingId"),
        "{js}"
    );
    assert!(js.contains("ɵɵi18nStart("), "{js}");
    assert!(js.contains("ɵɵi18nExp("), "{js}");
    assert!(js.contains("ɵɵi18nApply("), "{js}");
    assert!(js.contains("ɵɵpipe("), "{js}");
    assert!(js.contains("'uppercase'"), "{js}");
    assert!(js.contains("ɵɵpipeBind1("), "{js}");
    assert!(js.contains("ɵɵtemplate("), "{js}");
    assert!(js.contains("dependencies: [NgIf, UpperCasePipe]"), "{js}");
}

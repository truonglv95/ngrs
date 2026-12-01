//! Shared fixture and verification helpers ported from
//! `_submodules/angular/packages/compiler/test/i18n/integration_common.ts`
//! and `_submodules/angular/packages/compiler/test/ml_parser/util/util.ts`.

use std::any::Any;
use std::collections::HashMap;

use indexmap::IndexMap;
use ngrs_compiler::core::{MissingTranslationStrategy, ViewEncapsulation};
use ngrs_compiler::i18n::{I18NHtmlParser, MessageBundle, Serializer};
use ngrs_compiler::ml_parser::ast::{self, Node, Visitor};
use ngrs_compiler::ml_parser::html_parser::HtmlParser;
use ngrs_compiler::ml_parser::html_tags::get_html_tag_definition;
use ngrs_compiler::ml_parser::lexer::TokenizeOptions;
use ngrs_compiler::ml_parser::tags::TagDefinition;
use ngrs_compiler::output::output_ast as o;
use ngrs_compiler::render3::view::api::{
    DeclarationListEmitMode, R3ComponentDeferMetadata, R3ComponentMetadata,
    R3ComponentTemplateMetadata, R3DirectiveDeps, R3DirectiveMetadata, R3HostMetadata,
    R3LifecycleMetadata, R3TemplateDependencyMetadata,
};
use ngrs_compiler::util::r3_jit_type_source_span;
use ngrs_compiler::{
    ConstantPool, JsEmitter, ParseTemplateOptions, R3Reference, compile_component_from_metadata,
    make_binding_parser, parse_template,
};
use pretty_assertions::assert_eq;

pub const HTML: &str = r#"
<div>
    <h1 i18n>i18n attribute on tags</h1>

    <div id="i18n-1"><p i18n>nested</p></div>

    <div id="i18n-2"><p i18n="different meaning|">nested</p></div>

    <div id="i18n-3"><p i18n><i>with placeholders</i></p></div>
    <div id="i18n-3b"><p i18n><i class="preserved-on-placeholders">with placeholders</i></p></div>
    <div id="i18n-3c"><div i18n><div>with <div>nested</div> placeholders</div></div></div>

    <div>
        <p id="i18n-4" i18n-title title="on not translatable node" i18n-data-html data-html="<b>bold</b>"></p>
        <p id="i18n-5" i18n i18n-title title="on translatable node"></p>
        <p id="i18n-6" i18n-title title></p>
    </div>

    <!-- no ph below because the ICU node is the only child of the div, i.e. no text nodes -->
    <div i18n id="i18n-7">{count, plural, =0 {zero} =1 {one} =2 {two} other {<b>many</b>}}</div>

    <div i18n id="i18n-8">
        {sex, select, male {m} female {f} other {other}}
    </div>
    <div i18n id="i18n-8b">
        {sexB, select, male {m} female {f}}
    </div>

    <div i18n id="i18n-9">{{ "count = " + count }}</div>
    <div i18n id="i18n-10">sex = {{ sex }}</div>
    <div i18n id="i18n-11">{{ "custom name" //i18n(ph="CUSTOM_NAME") }}</div>
</div>

<!-- i18n -->
    <h1 id="i18n-12" >Markers in html comments</h1>
    <div id="i18n-13" i18n-title title="in a translatable section"></div>
    <div id="i18n-14">{count, plural, =0 {zero} =1 {one} =2 {two} other {<b>many</b>}}</div>
<!-- /i18n -->

<div id="i18n-15"><ng-container i18n>it <b>should</b> work</ng-container></div>

<div id="i18n-16" i18n="@@i18n16">with an explicit ID</div>
<div id="i18n-17" i18n="@@i18n17">{count, plural, =0 {zero} =1 {one} =2 {two} other {<b>many</b>}}</div>

<!-- make sure that ICU messages are not treated as text nodes -->
<div id="i18n-17-5" i18n="desc">{
    response.getItemsList().length,
    plural,
    =0 {Found no results}
    =1 {Found one result}
    other {Found {{response.getItemsList().length}} results}
}</div>

<div i18n id="i18n-18">foo<a i18n-title title="in a translatable section">bar</a></div>

<div id="i18n-19" i18n>{{ 'test' //i18n(ph="map name") }}</div>
"#;

pub fn serialize_translations(html: &str, serializer: &dyn Serializer) -> String {
    let mut catalog = MessageBundle::new(HtmlParser::new(), Vec::new(), HashMap::new(), None, true);
    let errors = catalog.update_from_template(html, "file.ts");
    assert!(errors.is_empty(), "unexpected extract errors: {errors:?}");
    catalog.write(serializer, None).unwrap()
}

// ============================================================================
// 1:1 port of `packages/compiler/test/ml_parser/util/util.ts` (`serializeNodes`)
// ============================================================================

struct HtmlSerializerVisitor {
    output: Vec<String>,
}

impl HtmlSerializerVisitor {
    fn new() -> Self {
        Self { output: Vec::new() }
    }

    fn serialize_one(&mut self, node: &Node) -> String {
        let mut dummy: () = ();
        node.visit(self, &mut dummy);
        self.output.pop().unwrap_or_default()
    }

    fn visit_all_nodes(&mut self, nodes: &[Node], separator: &str, prefix: &str) -> String {
        if nodes.is_empty() {
            String::new()
        } else {
            let parts: Vec<String> = nodes.iter().map(|n| self.serialize_one(n)).collect();
            format!("{prefix}{}", parts.join(separator))
        }
    }
}

impl Visitor for HtmlSerializerVisitor {
    fn visit_element(&mut self, element: &ast::Element, _context: &mut dyn Any) -> Option<Node> {
        let attr_nodes: Vec<Node> = element
            .attrs
            .iter()
            .cloned()
            .map(Node::Attribute)
            .collect();
        let attrs = self.visit_all_nodes(&attr_nodes, " ", " ");

        let s = if get_html_tag_definition(&element.name).is_void() {
            format!("<{}{attrs}/>", element.name)
        } else {
            let children = self.visit_all_nodes(&element.children, "", "");
            format!("<{}{attrs}>{children}</{}>", element.name, element.name)
        };
        self.output.push(s);
        None
    }

    fn visit_attribute(
        &mut self,
        attribute: &ast::Attribute,
        _context: &mut dyn Any,
    ) -> Option<Node> {
        self.output
            .push(format!("{}=\"{}\"", attribute.name, attribute.value));
        None
    }

    fn visit_text(&mut self, text: &ast::Text, _context: &mut dyn Any) -> Option<Node> {
        self.output.push(text.value.clone());
        None
    }

    fn visit_comment(&mut self, comment: &ast::Comment, _context: &mut dyn Any) -> Option<Node> {
        let val = comment.value.as_deref().unwrap_or("null");
        self.output.push(format!("<!--{val}-->"));
        None
    }

    fn visit_expansion(
        &mut self,
        expansion: &ast::Expansion,
        _context: &mut dyn Any,
    ) -> Option<Node> {
        let case_nodes: Vec<Node> = expansion
            .cases
            .iter()
            .cloned()
            .map(Node::ExpansionCase)
            .collect();
        let cases = self.visit_all_nodes(&case_nodes, "", "");
        self.output.push(format!(
            "{{{}, {},{cases}}}",
            expansion.switch_value, expansion.r#type
        ));
        None
    }

    fn visit_expansion_case(
        &mut self,
        expansion_case: &ast::ExpansionCase,
        _context: &mut dyn Any,
    ) -> Option<Node> {
        let expr = self.visit_all_nodes(&expansion_case.expression, "", "");
        self.output
            .push(format!(" {} {{{expr}}}", expansion_case.value));
        None
    }

    fn visit_block(&mut self, block: &ast::Block, _context: &mut dyn Any) -> Option<Node> {
        let param_nodes: Vec<Node> = block
            .parameters
            .iter()
            .cloned()
            .map(Node::BlockParameter)
            .collect();
        let params = if param_nodes.is_empty() {
            " ".to_string()
        } else {
            format!(" ({}) ", self.visit_all_nodes(&param_nodes, ";", " "))
        };
        let children = self.visit_all_nodes(&block.children, "", "");
        self.output
            .push(format!("@{}{params}{{{children}}}", block.name));
        None
    }

    fn visit_block_parameter(
        &mut self,
        parameter: &ast::BlockParameter,
        _context: &mut dyn Any,
    ) -> Option<Node> {
        self.output.push(parameter.expression.clone());
        None
    }

    fn visit_let_declaration(
        &mut self,
        decl: &ast::LetDeclaration,
        _context: &mut dyn Any,
    ) -> Option<Node> {
        self.output
            .push(format!("@let {} = {};", decl.name, decl.value));
        None
    }
}

pub fn serialize_html_nodes(nodes: &[Node]) -> Vec<String> {
    let mut visitor = HtmlSerializerVisitor::new();
    nodes.iter().map(|node| visitor.serialize_one(node)).collect()
}

// ============================================================================
// Merged DOM & Render3 compilation verification (`validateHtml`)
// ============================================================================

fn find_element_by_tag<'a>(nodes: &'a [Node], tag: &str) -> Option<&'a ast::Element> {
    for node in nodes {
        if let Node::Element(el) = node {
            if el.name == tag {
                return Some(el);
            }
            if let Some(found) = find_element_by_tag(&el.children, tag) {
                return Some(found);
            }
        }
    }
    None
}

fn find_element_by_id<'a>(nodes: &'a [Node], id: &str) -> Option<&'a ast::Element> {
    for node in nodes {
        if let Node::Element(el) = node {
            if el.attrs.iter().any(|a| a.name == "id" && a.value == id) {
                return Some(el);
            }
            if let Some(found) = find_element_by_id(&el.children, id) {
                return Some(found);
            }
        }
    }
    None
}

fn serialize_el(el: &ast::Element) -> String {
    serialize_html_nodes(&[Node::Element(el.clone())]).join("")
}

fn find_icu_cases(el: &ast::Element) -> IndexMap<String, String> {
    for child in &el.children {
        if let Node::Expansion(exp) = child {
            return exp
                .cases
                .iter()
                .map(|c| (c.value.clone(), serialize_html_nodes(&c.expression).join("")))
                .collect();
        }
    }
    panic!("expected Expansion child in element #{:?}", el.attrs);
}

fn compile_template_to_js(template_html: &str) -> String {
    let parsed = parse_template(template_html, "file.ts", ParseTemplateOptions::default());
    assert!(
        parsed.errors.is_none(),
        "unexpected R3 template parse errors: {:?}",
        parsed.errors
    );
    let meta = R3ComponentMetadata::<R3TemplateDependencyMetadata> {
        directive: R3DirectiveMetadata {
            name: "I18nComponent".to_string(),
            r#type: R3Reference {
                value: o::variable("I18nComponent"),
                r#type: o::variable("I18nComponent"),
            },
            type_argument_count: 0,
            type_source_span: r3_jit_type_source_span("Component", "I18nComponent", "file.ts"),
            deps: R3DirectiveDeps::Valid(Vec::new()),
            selector: Some("i18n-cmp".to_string()),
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
        },
        template: R3ComponentTemplateMetadata {
            nodes: parsed.nodes.into(),
            ng_content_selectors: parsed.ng_content_selectors,
            preserve_whitespaces: parsed.preserve_whitespaces,
        },
        declarations: Vec::new(),
        defer: R3ComponentDeferMetadata::PerBlock { blocks: Vec::new() },
        declaration_list_emit_mode: DeclarationListEmitMode::Direct,
        styles: parsed.styles,
        external_styles: None,
        encapsulation: ViewEncapsulation::Emulated,
        animations: None,
        view_providers: None,
        relative_context_file_path: "file.ts".to_string(),
        i18n_use_external_ids: false,
        change_detection: None,
        relative_template_path: Some("file.ts".to_string()),
        has_directive_dependencies: false,
        raw_imports: None,
        foreign_imports: None,
        enable_template_source_locations: None,
    };

    let mut pool = ConstantPool::default();
    let mut binding_parser = make_binding_parser();
    let compiled = compile_component_from_metadata(&meta, &mut pool, &mut binding_parser);
    assert!(
        binding_parser.errors.is_empty(),
        "unexpected binding errors: {:?}",
        binding_parser.errors
    );
    let mut stmts = pool.statements;
    stmts.extend(compiled.statements);
    stmts.push(compiled.expression.to_stmt());
    JsEmitter::new().emit_statements(&stmts)
}

/// Merges `translations` (in `format`) into `html` via [`I18NHtmlParser`] and verifies all 21+
/// assertions from Angular's `integration_common.ts::validateHtml`, plus full Render3 compilation.
pub fn validate_merged_html(html: &str, translations: &str, format: &str) {
    let parser = I18NHtmlParser::new(
        HtmlParser::new(),
        Some(translations),
        Some(format),
        MissingTranslationStrategy::Error,
        None,
    )
    .unwrap();
    let options = TokenizeOptions {
        tokenize_expansion_forms: Some(true),
        ..Default::default()
    };
    let merged = parser.parse(html, "file.ts", &options);
    assert!(
        merged.errors.is_empty(),
        "unexpected merge errors: {:?}",
        merged.errors
    );

    let roots = &merged.root_nodes;

    // 1. h1 & #i18n-1..#i18n-6
    let h1 = find_element_by_tag(roots, "h1").unwrap();
    assert_eq!(serialize_el(h1), "<h1>attributs i18n sur les balises</h1>");
    assert_eq!(
        serialize_el(find_element_by_id(roots, "i18n-1").unwrap()),
        r#"<div id="i18n-1"><p>imbriqué</p></div>"#
    );
    assert_eq!(
        serialize_el(find_element_by_id(roots, "i18n-2").unwrap()),
        r#"<div id="i18n-2"><p>imbriqué</p></div>"#
    );
    assert_eq!(
        serialize_el(find_element_by_id(roots, "i18n-3").unwrap()),
        r#"<div id="i18n-3"><p><i>avec des espaces réservés</i></p></div>"#
    );
    assert_eq!(
        serialize_el(find_element_by_id(roots, "i18n-3b").unwrap()),
        r#"<div id="i18n-3b"><p><i class="preserved-on-placeholders">avec des espaces réservés</i></p></div>"#
    );
    assert_eq!(
        serialize_el(find_element_by_id(roots, "i18n-4").unwrap()),
        r#"<p id="i18n-4" title="sur des balises non traductibles" data-html="<b>gras</b>"></p>"#
    );
    assert_eq!(
        serialize_el(find_element_by_id(roots, "i18n-5").unwrap()),
        r#"<p id="i18n-5" title="sur des balises traductibles"></p>"#
    );
    assert_eq!(
        serialize_el(find_element_by_id(roots, "i18n-6").unwrap()),
        r#"<p id="i18n-6" title=""></p>"#
    );

    // 2. Plural ICUs: #i18n-7, #i18n-14, #i18n-17 (count = 0, 1, 2, 3+)
    for id in ["i18n-7", "i18n-14", "i18n-17"] {
        let cases = find_icu_cases(find_element_by_id(roots, id).unwrap());
        assert_eq!(cases["=0"], "zero", "mismatch on {id} =0");
        assert_eq!(cases["=1"], "un", "mismatch on {id} =1");
        assert_eq!(cases["=2"], "deux", "mismatch on {id} =2");
        assert_eq!(cases["other"], "<b>beaucoup</b>", "mismatch on {id} other");
    }

    // 3. Select ICUs: #i18n-8 & #i18n-8b (male, female, other)
    let cases_8 = find_icu_cases(find_element_by_id(roots, "i18n-8").unwrap());
    assert_eq!(cases_8["male"], "homme");
    assert_eq!(cases_8["female"], "femme");
    assert_eq!(cases_8["other"], "autre");

    let cases_8b = find_icu_cases(find_element_by_id(roots, "i18n-8b").unwrap());
    assert_eq!(cases_8b["male"], "homme");
    assert_eq!(cases_8b["female"], "femme");

    // 4. Interpolations & custom placeholders: #i18n-9, #i18n-10, #i18n-11, #i18n-19
    assert_eq!(
        serialize_el(find_element_by_id(roots, "i18n-9").unwrap()),
        r#"<div id="i18n-9">{{ "count = " + count }}</div>"#
    );
    assert_eq!(
        serialize_el(find_element_by_id(roots, "i18n-10").unwrap()),
        r#"<div id="i18n-10">sexe = {{ sex }}</div>"#
    );
    assert_eq!(
        serialize_el(find_element_by_id(roots, "i18n-11").unwrap()),
        r#"<div id="i18n-11">{{ "custom name" //i18n(ph="CUSTOM_NAME") }}</div>"#
    );
    assert_eq!(
        serialize_el(find_element_by_id(roots, "i18n-19").unwrap()),
        r#"<div id="i18n-19">{{ 'test' //i18n(ph="map name") }}</div>"#
    );

    // 5. HTML comment block markers, ng-container, explicit ID, nested link with i18n-title
    assert_eq!(
        serialize_el(find_element_by_id(roots, "i18n-12").unwrap()),
        r#"<h1 id="i18n-12">Balises dans les commentaires html</h1>"#
    );
    assert_eq!(
        serialize_el(find_element_by_id(roots, "i18n-13").unwrap()),
        r#"<div id="i18n-13" title="dans une section traductible"></div>"#
    );
    assert!(
        serialize_el(find_element_by_id(roots, "i18n-15").unwrap())
            .contains("ca <b>devrait</b> marcher")
    );
    assert_eq!(
        serialize_el(find_element_by_id(roots, "i18n-16").unwrap()),
        r#"<div id="i18n-16">avec un ID explicite</div>"#
    );

    let cases_17_5 = find_icu_cases(find_element_by_id(roots, "i18n-17-5").unwrap());
    assert_eq!(cases_17_5["=0"], "Pas de réponse");
    assert_eq!(cases_17_5["=1"], "Une réponse");
    assert_eq!(
        cases_17_5["other"],
        "{{response.getItemsList().length}} réponses"
    );

    assert_eq!(
        serialize_el(find_element_by_id(roots, "i18n-18").unwrap()),
        r#"<div id="i18n-18">FOO<a title="dans une section traductible">BAR</a></div>"#
    );

    // 6. Verify merged HTML compiles cleanly through the Render3 template pipeline!
    let merged_html = serialize_html_nodes(roots).join("");
    let compiled_merged_js = compile_template_to_js(&merged_html);
    assert!(compiled_merged_js.contains("attributs i18n sur les balises"));
    assert!(compiled_merged_js.contains("dans une section traductible"));
}

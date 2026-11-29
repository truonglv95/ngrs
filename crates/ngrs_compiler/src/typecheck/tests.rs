//! Unit tests for the Angular Template Type-Check Block (TCB) generator.
//!
//! Ported from `_submodules/angular/packages/compiler/test/typecheck/`.

use std::sync::Arc;

use indexmap::IndexMap;

use crate::directive_matching::{CssSelector, SelectorMatcher};
use crate::expression_parser::ast::{AST, BindingPipe, PropertyRead};
use crate::expression_parser::{Lexer, Parser};
use crate::ml_parser::html_parser::HtmlParser;
use crate::ml_parser::html_whitespaces::remove_whitespaces;
use crate::ml_parser::lexer::TokenizeOptions;
use crate::property_mapping::{ClassPropertyMapping, MappedPropertyValue};
use crate::render3::r3_ast::{
    BoundAttribute, BoundEvent, Element, ForLoopBlock, LetDeclaration, Node, Reference, Variable,
};
use crate::render3::r3_template_transform::{Render3ParseOptions, html_ast_to_render3_ast};
use crate::render3::view::i18n::meta::I18nMetaVisitor;
use crate::render3::view::t2_api::{
    BoundTarget, ConflictingBindingKind, HostTarget, MatchSource, Target, TargetBinder,
};
use crate::render3::view::t2_binder::R3TargetBinder;
use crate::schema::DomElementSchemaRegistry;
use crate::template_parser::binding_parser::BindingParser;
use crate::util::{ParseLocation, ParseSourceFile, ParseSourceSpan};

use crate::typecheck::api::TcbDirectiveMetadataInner;
use super::*;

const SYNTHETIC_MODULE: &str = "./synthetic";
const SYNTHETIC_FILE: &str = "/synthetic.ts";
const COMPONENT_NAME: &str = "Test";

#[derive(Clone)]
#[derive(Default)]
struct TestDirective {
    name: String,
    selector: Option<String>,
    export_as: Option<Vec<String>>,
    inputs: Vec<(String, TcbInputMapping)>,
    outputs: Vec<(String, String)>,
    is_component: bool,
    is_generic: bool,
    is_structural: bool,
    ng_template_guards: Vec<TemplateGuardMeta>,
    has_ng_template_context_guard: bool,
    coerced_input_fields: Vec<String>,
    restricted_input_fields: Vec<String>,
    string_literal_input_fields: Vec<String>,
    type_parameters: Option<Vec<String>>,
    requires_inline_type_ctor: bool,
}


#[derive(Clone)]
struct TestPipe {
    name: String,
    pipe_name: String,
}

#[derive(Clone)]
enum TestDecl {
    Directive(TestDirective),
    Pipe(TestPipe),
}

fn simple_input(field: &str, binding: &str) -> (String, TcbInputMapping) {
    (
        field.to_string(),
        TcbInputMapping::new(field, binding, false, false, None),
    )
}

fn create_reference(name: &str) -> TcbReferenceMetadata {
    TcbReferenceMetadata {
        name: name.to_string(),
        module_name: Some(SYNTHETIC_MODULE.to_string()),
        is_local: false,
        unexported_diagnostic: None,
        key: format!("{SYNTHETIC_FILE}#{name}"),
        node_name_span: None,
        node_file_path: Some(SYNTHETIC_FILE.to_string()),
    }
}

fn to_tcb_type_parameters(representations: &[&str]) -> Vec<TcbTypeParameter> {
    representations
        .iter()
        .map(|&rep| {
            let name = rep.split_whitespace().next().unwrap_or(rep).to_string();
            let with_default = if rep.contains('=') {
                rep.to_string()
            } else {
                format!("{rep} = any")
            };
            TcbTypeParameter::new(name, rep, with_default)
        })
        .collect()
}

fn to_directive_metadata(decl: &TestDirective) -> TcbDirectiveMetadata {
    let type_params_strs: Vec<&str> = match &decl.type_parameters {
        Some(list) => list.iter().map(String::as_str).collect(),
        None => vec!["T extends string"],
    };
    let inputs = ClassPropertyMapping::from_mapped_object(
        decl.inputs
            .iter()
            .map(|(k, v)| (k.clone(), MappedPropertyValue::Entry(v.clone()))),
    );
    let outputs = ClassPropertyMapping::from_mapped_object(
        decl.outputs.iter().map(|(k, v)| (k.clone(), v.as_str())),
    );
    TcbDirectiveMetadata::new(TcbDirectiveMetadataInner {
        r#ref: create_reference(&decl.name),
        name: decl.name.clone(),
        selector: decl.selector.clone(),
        is_component: decl.is_component,
        is_generic: decl.is_generic,
        is_structural: decl.is_structural,
        match_source: MatchSource::Selector,
        export_as: decl.export_as.clone(),
        type_parameters: Some(to_tcb_type_parameters(&type_params_strs)),
        inputs,
        outputs,
        requires_inline_type_ctor: decl.requires_inline_type_ctor,
        ng_template_guards: decl.ng_template_guards.clone(),
        has_ng_template_context_guard: decl.has_ng_template_context_guard,
        coerced_input_fields: decl.coerced_input_fields.iter().cloned().collect(),
        restricted_input_fields: decl.restricted_input_fields.iter().cloned().collect(),
        string_literal_input_fields: decl.string_literal_input_fields.iter().cloned().collect(),
        ..TcbDirectiveMetadataInner::default()
    })
}

struct TestTcbEnvironment {
    config: TypeCheckingConfig,
    imports: IndexMap<String, String>,
    type_ctors: IndexMap<TcbReferenceKey, String>,
    type_ctor_statements: Vec<TcbExpr>,
    pipe_insts: IndexMap<TcbReferenceKey, String>,
    pipe_inst_statements: Vec<TcbExpr>,
    tcb_statements: Vec<String>,
    next_type_ctor_id: usize,
    next_pipe_inst_id: usize,
}

impl TestTcbEnvironment {
    fn new(config: TypeCheckingConfig) -> Self {
        Self {
            config,
            imports: IndexMap::new(),
            type_ctors: IndexMap::new(),
            type_ctor_statements: Vec::new(),
            pipe_insts: IndexMap::new(),
            pipe_inst_statements: Vec::new(),
            tcb_statements: Vec::new(),
            next_type_ctor_id: 1,
            next_pipe_inst_id: 1,
        }
    }

    fn render(&self) -> String {
        use std::fmt::Write as _;
        let mut source = String::new();
        for (module_name, alias) in &self.imports {
            let _ = writeln!(source, "import * as {alias} from '{module_name}';");
        }
        source.push('\n');
        for expr in self
            .pipe_inst_statements
            .iter()
            .chain(self.type_ctor_statements.iter())
        {
            let _ = writeln!(source, "{};", expr.print());
        }
        source.push('\n');
        for stmt in &self.tcb_statements {
            source.push_str(stmt);
            source.push('\n');
        }
        source.push_str("\nexport const IS_A_MODULE = true;\n");
        source
    }
}

impl TcbEnvironment for TestTcbEnvironment {
    fn config(&self) -> &TypeCheckingConfig {
        &self.config
    }

    fn reference_tcb_value(&mut self, r#ref: &TcbReferenceMetadata) -> TcbExpr {
        if let Some(diag) = &r#ref.unexported_diagnostic {
            panic!("Unable to import symbol {}: {diag}", r#ref.name);
        }
        if r#ref.is_local || r#ref.module_name.is_none() {
            return TcbExpr::new(&r#ref.name);
        }
        let module_name = r#ref.module_name.clone().unwrap();
        self.reference_external_symbol(&module_name, &r#ref.name)
    }

    fn reference_external_symbol(&mut self, module_name: &str, name: &str) -> TcbExpr {
        let next_idx = self.imports.len();
        let alias = self
            .imports
            .entry(module_name.to_string())
            .or_insert_with(|| format!("i{next_idx}"))
            .clone();
        TcbExpr::new(format!("{alias}.{name}"))
    }

    fn pipe_inst(&mut self, pipe_meta: &TcbPipeMetadata) -> TcbExpr {
        if let Some(existing) = self.pipe_insts.get(&pipe_meta.r#ref.key) {
            return TcbExpr::new(existing.clone());
        }
        let pipe_type = self.reference_tcb_value(&pipe_meta.r#ref);
        let id = format!("_pipe{}", self.next_pipe_inst_id);
        self.next_pipe_inst_id += 1;
        self.pipe_insts
            .insert(pipe_meta.r#ref.key.clone(), id.clone());
        self.pipe_inst_statements
            .push(TcbExpr::new(format!("var {id} = null! as {}", pipe_type.print())));
        TcbExpr::new(id)
    }

    fn type_ctor_for(&mut self, dir: &TcbDirectiveMetadata) -> TcbExpr {
        if let Some(existing) = self.type_ctors.get(&dir.r#ref.key) {
            return TcbExpr::new(existing.clone());
        }
        if dir.requires_inline_type_ctor {
            let val = self.reference_tcb_value(&dir.r#ref);
            let expr = format!("{}.ngTypeCtor", val.print());
            self.type_ctors.insert(dir.r#ref.key.clone(), expr.clone());
            return TcbExpr::new(expr);
        }

        let fn_name = format!("_ctor{}", self.next_type_ctor_id);
        self.next_type_ctor_id += 1;
        let meta = TypeCtorMetadata {
            fn_name: fn_name.clone(),
            body: true,
            fields: TypeCtorFields {
                inputs: dir.inputs.clone(),
            },
            coerced_input_fields: dir.coerced_input_fields.clone(),
        };
        let node_type_ref = self.reference_tcb_value(&dir.r#ref);
        let decl = generate_type_ctor_declaration_fn(
            self,
            &meta,
            &node_type_ref,
            dir.type_parameters.as_deref(),
        );
        self.type_ctor_statements.push(decl);
        self.type_ctors
            .insert(dir.r#ref.key.clone(), fn_name.clone());
        TcbExpr::new(fn_name)
    }

    fn get_prelude_statements(&mut self) -> Vec<TcbExpr> {
        Vec::new()
    }
}

#[derive(Default)]
struct RecordingOob {
    missing_refs: Vec<String>,
    missing_pipes: Vec<String>,
    duplicate_vars: Vec<String>,
    missing_required: Vec<(String, Vec<String>)>,
    illegal_track_reads: Vec<String>,
    illegal_let_writes: Vec<String>,
    let_before_def: Vec<String>,
    conflicting_lets: Vec<String>,
}

impl OutOfBandDiagnosticRecorder for RecordingOob {
    fn missing_reference_target(&mut self, _id: &str, r#ref: &Reference) {
        self.missing_refs.push(r#ref.name.clone());
    }
    fn missing_pipe(&mut self, _id: &str, ast: &BindingPipe, _is_standalone: bool) {
        self.missing_pipes.push(ast.name.clone());
    }
    fn deferred_pipe_used_eagerly(
        &mut self,
        _id: &str,
        _ast: &BindingPipe,
        _current_block_name: Option<&str>,
        _declared_blocks: Option<&[String]>,
    ) {
    }
    fn deferred_component_used_eagerly(
        &mut self,
        _id: &str,
        _element: &ElementOrTemplate,
        _dir_meta: &TcbDirectiveMetadata,
        _current_block_name: Option<&str>,
        _declared_blocks: Option<&[String]>,
    ) {
    }
    fn duplicate_template_var(&mut self, _id: &str, variable: &Variable, _first_decl: &Variable) {
        self.duplicate_vars.push(variable.name.clone());
    }
    fn suboptimal_type_inference(&mut self, _id: &str, _variables: &[Variable]) {}
    fn split_two_way_binding(
        &mut self,
        _id: &str,
        _input: &BoundAttribute,
        _output: &BoundEvent,
        _input_consumer: &TcbDirectiveSummary,
        _output_consumer: &SplitTwoWayOutputConsumer,
    ) {
    }
    fn missing_required_inputs(
        &mut self,
        _id: &str,
        _element: &ElementOrTemplate,
        directive_name: &str,
        _is_component: bool,
        input_aliases: &[String],
    ) {
        self.missing_required
            .push((directive_name.to_string(), input_aliases.to_vec()));
    }
    fn illegal_for_loop_track_access(
        &mut self,
        _id: &str,
        _block: &ForLoopBlock,
        access: &PropertyRead,
    ) {
        self.illegal_track_reads.push(access.name.clone());
    }
    fn inaccessible_deferred_trigger_element(
        &mut self,
        _id: &str,
        _trigger: &ReferenceDeferredTrigger,
    ) {
    }
    fn control_flow_preventing_content_projection(
        &mut self,
        _id: &str,
        _category: OutOfBandDiagnosticCategory,
        _projection_node: &ElementOrTemplate,
        _component_name: &str,
        _slot_selector: &str,
        _control_flow_node: &ControlFlowProjectionNode,
        _preserves_whitespaces: bool,
    ) {
    }
    fn illegal_write_to_let_declaration(
        &mut self,
        _id: &str,
        _node: &AST,
        target: &LetDeclaration,
    ) {
        self.illegal_let_writes.push(target.name.clone());
    }
    fn let_used_before_definition(
        &mut self,
        _id: &str,
        _node: &PropertyRead,
        target: &LetDeclaration,
    ) {
        self.let_before_def.push(target.name.clone());
    }
    fn conflicting_declaration(&mut self, _id: &str, current: &LetDeclaration) {
        self.conflicting_lets.push(current.name.clone());
    }
    fn defer_implicit_trigger_missing_placeholder(
        &mut self,
        _id: &str,
        _trigger: &ReferenceDeferredTrigger,
    ) {
    }
    fn defer_implicit_trigger_invalid_placeholder(
        &mut self,
        _id: &str,
        _trigger: &ReferenceDeferredTrigger,
    ) {
    }
    fn form_field_unsupported_binding(&mut self, _id: &str, _node: &FormFieldUnsupportedNode) {}
    fn multiple_matching_components(
        &mut self,
        _id: &str,
        _element: &Element,
        _component_names: &[String],
    ) {
    }
    fn conflicting_host_directive_binding(
        &mut self,
        _id: &str,
        _node: &ElementOrTemplate,
        _directive_name: &str,
        _kind: ConflictingBindingKind,
        _class_property_name: &str,
        _aliases: &[String],
    ) {
    }
}

fn parse_template_nodes(template: &str) -> Vec<Node> {
    let html_parser = HtmlParser::new();
    let tokenize_opts = TokenizeOptions {
        tokenize_expansion_forms: Some(true),
        tokenize_blocks: Some(true),
        tokenize_let: Some(true),
        ..TokenizeOptions::default()
    };
    let raw_html = html_parser.parse(template, "synthetic.html", &tokenize_opts);
    assert!(
        raw_html.errors.is_empty(),
        "HTML parse errors: {:?}",
        raw_html.errors
    );
    let trimmed = remove_whitespaces(raw_html, true);
    let mut i18n_visitor = I18nMetaVisitor::new(false, true, true, None);
    let with_i18n = i18n_visitor.visit_all_with_errors(&trimmed.root_nodes);

    let expr_parser = Parser::new(Lexer::new());
    let schema = DomElementSchemaRegistry;
    let mut binding_parser = BindingParser::new(&expr_parser, &schema, Vec::new());
    let parsed = html_ast_to_render3_ast(
        &with_i18n.root_nodes,
        &mut binding_parser,
        Render3ParseOptions::default(),
    );
    assert!(
        binding_parser.errors.is_empty() && parsed.errors.is_empty(),
        "Template transform errors: {:?} {:?}",
        binding_parser.errors,
        parsed.errors
    );
    parsed.nodes
}

fn strip_block_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if i + 2 < bytes.len()
            && bytes[i] == b' '
            && bytes[i + 1] == b'/'
            && bytes[i + 2] == b'*'
            && let Some(end_rel) = input[i + 3..].find("*/")
        {
            i = i + 3 + end_rel + 2;
            continue;
        }
        if i + 1 < bytes.len()
            && bytes[i] == b'/'
            && bytes[i + 1] == b'*'
            && let Some(end_rel) = input[i + 2..].find("*/")
        {
            i = i + 2 + end_rel + 2;
            continue;
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn collapse_ws(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn run_tcb(
    template: &str,
    declarations: &[TestDecl],
    config: TypeCheckingConfig,
    emit_spans: bool,
    oob: &mut RecordingOob,
) -> String {
    let nodes = parse_template_nodes(template);
    let mut matcher: SelectorMatcher<Vec<TcbDirectiveMetadata>> = SelectorMatcher::new();
    let mut pipes: IndexMap<String, TcbPipeMetadata> = IndexMap::new();

    for decl in declarations {
        match decl {
            TestDecl::Directive(d) => {
                let meta = to_directive_metadata(d);
                if let Some(sel_str) = &meta.selector
                    && let Ok(sels) = CssSelector::parse(sel_str)
                {
                    matcher.add_selectables(&sels, vec![meta]);
                }
            }
            TestDecl::Pipe(p) => {
                pipes.insert(
                    p.pipe_name.clone(),
                    TcbPipeMetadata {
                        name: p.pipe_name.clone(),
                        r#ref: create_reference(&p.name),
                        is_explicitly_deferred: false,
                        deferred_blocks: None,
                    },
                );
            }
        }
    }

    let binder = R3TargetBinder::new(Some(&matcher), None);
    let bound_target = binder.bind(Target::from_template(nodes));

    let mut used_pipes: IndexMap<String, TcbPipeMetadata> = IndexMap::new();
    for name in bound_target.get_used_pipes() {
        if let Some(pipe) = pipes.get(&name) {
            used_pipes.insert(name, pipe.clone());
        }
    }

    let meta = TcbTypeCheckBlockMetadata {
        id: "tcb".to_string(),
        bound_target: &bound_target,
        pipes: Some(used_pipes),
        schemas: Vec::new(),
        is_standalone: false,
        preserve_whitespaces: false,
    };

    let type_parameters = to_tcb_type_parameters(&["T extends string"]);
    let type_arguments = if config.use_context_generic_type {
        type_parameters.iter().map(|p| p.name.clone()).collect()
    } else {
        type_parameters.iter().map(|_| "any".to_string()).collect()
    };
    let component = TcbComponentMetadata {
        r#ref: create_reference(COMPONENT_NAME),
        type_parameters: Some(type_parameters),
        type_arguments: Some(type_arguments),
    };

    let mut env = TestTcbEnvironment::new(config);
    let mut schema_checker = NoopDomSchemaChecker;
    let block = generate_type_check_block(
        &mut env,
        &component,
        "_tcb1",
        &meta,
        &mut schema_checker,
        oob,
    );
    env.tcb_statements.push(block);

    let mut rendered = env.render();
    if !emit_spans {
        rendered = strip_block_comments(&rendered);
    }
    collapse_ws(&rendered)
}

fn tcb(template: &str, declarations: &[TestDecl]) -> String {
    let mut oob = RecordingOob::default();
    run_tcb(
        template,
        declarations,
        TypeCheckingConfig::default(),
        false,
        &mut oob,
    )
}

fn tcb_with_config(
    template: &str,
    declarations: &[TestDecl],
    config: TypeCheckingConfig,
) -> String {
    let mut oob = RecordingOob::default();
    run_tcb(template, declarations, config, false, &mut oob)
}

fn tcb_with_spans(template: &str, declarations: &[TestDecl]) -> String {
    let mut oob = RecordingOob::default();
    run_tcb(
        template,
        declarations,
        TypeCheckingConfig::default(),
        true,
        &mut oob,
    )
}

#[test]
fn generates_basic_expressions_and_interpolations() {
    assert!(
        tcb("{{hello}} {{world}}", &[]).contains("\"\" + (((this).hello)) + (((this).world));")
    );
    assert!(
        tcb("{{ method({foo: a, bar: b}) }}", &[])
            .contains("(this).method(({ \"foo\": ((this).a), \"bar\": ((this).b) }))")
    );
    assert!(
        tcb("{{ method([a, b]) }}", &[]).contains("(this).method([((this).a), ((this).b)])")
    );
    assert!(
        tcb("{{a ? b : c ? d : e}}", &[])
            .contains("(((this).a) ? ((this).b) : ((((this).c) ? ((this).d) : (((this).e)))))")
    );
    assert!(tcb("{{ a ?? b }}", &[]).contains("((((this).a)) ?? (((this).b)))"));
    assert!(tcb("{{a ** b}}", &[]).contains("((((this).a)) ** (((this).b)))"));
    assert!(
        tcb("{{ `hello ${name}!!!` }}", &[]).contains("\"\" + (`hello ${((this).name)}!!!`);")
    );
    assert!(tcb("{{ $any(a) }}", &[]).contains("(((this).a) as any)"));
}

#[test]
fn emits_source_span_and_identifier_comments() {
    let with_spans = tcb_with_spans("{{ a + b }}", &[]);
    assert!(
        with_spans.contains("(((this).a /*3,4*/) /*3,4*/) + (((this).b /*7,8*/) /*7,8*/) /*3,8*/"),
        "got: {with_spans}"
    );

    assert_eq!(
        parse_span_comment("/*10,20*/"),
        Some(crate::expression_parser::ast::AbsoluteSourceSpan::new(10, 20))
    );
    assert_eq!(
        parse_span_comment("10,20"),
        Some(crate::expression_parser::ast::AbsoluteSourceSpan::new(10, 20))
    );
    assert_eq!(parse_span_comment("/*D:ignore*/"), None);
    assert!(is_ignore_for_diagnostics_comment("/*D:ignore*/"));
    assert!(has_expression_identifier_comment(
        "/*T:DIR:2*/",
        ExpressionIdentifier::Directive
    ));
    assert_eq!(parse_directive_id_from_comment("/*T:DIR:2*/"), Some(2));
}

#[test]
fn checks_element_property_and_directive_input_bindings() {
    let dir = TestDecl::Directive(TestDirective {
        name: "DirA".to_string(),
        selector: Some("[dir]".to_string()),
        inputs: vec![
            simple_input("inputA", "inputA"),
            (
                "sigInput".to_string(),
                TcbInputMapping::new("sigInput", "sigAlias", true, true, None),
            ),
            (
                "coercedField".to_string(),
                TcbInputMapping::new(
                    "coercedField",
                    "coerced",
                    false,
                    false,
                    Some("number | string".to_string()),
                ),
            ),
        ],
        coerced_input_fields: vec!["coercedField".to_string()],
        ..TestDirective::default()
    });

    let out = tcb(
        r#"<div dir inputA="static" [sigAlias]="foo" [coerced]="bar"></div>"#,
        std::slice::from_ref(&dir),
    );
    assert!(out.contains("var _t1 = null! as i0.DirA;"), "got: {out}");
    assert!(out.contains("_t1.inputA = (\"static\");"), "got: {out}");
    assert!(
        out.contains("_t1.sigInput[i1.ɵINPUT_SIGNAL_BRAND_WRITE_TYPE] = (((this).foo));"),
        "got: {out}"
    );
    assert!(
        out.contains("var _t2 = null! as number | string; _t2 = (((this).bar));"),
        "got: {out}"
    );

    // Check DOM property bindings when check_type_of_dom_bindings = true
    let dom_cfg = TypeCheckingConfig {
        check_type_of_dom_bindings: true,
        ..TypeCheckingConfig::default()
    };
    let dom_out = tcb_with_config(r#"<input [value]="myVal" [tabindex]="1">"#, &[], dom_cfg);
    assert!(
        dom_out.contains("var _t1 = document.createElement(\"input\");"),
        "got: {dom_out}"
    );
    assert!(
        dom_out.contains("_t1[\"value\"] = (((this).myVal));"),
        "got: {dom_out}"
    );
    assert!(
        dom_out.contains("_t1[\"tabIndex\"] = (1);"),
        "got: {dom_out}"
    );

    // Missing required input recorded out-of-band
    let mut oob = RecordingOob::default();
    let _ = run_tcb(
        r#"<div dir [inputA]="1"></div>"#,
        &[dir],
        TypeCheckingConfig::default(),
        false,
        &mut oob,
    );
    assert_eq!(
        oob.missing_required,
        vec![("DirA".to_string(), vec!["sigAlias".to_string()])]
    );
}

#[test]
fn checks_generic_directive_type_constructors_and_circular_refs() {
    let dir = TestDecl::Directive(TestDirective {
        name: "Dir".to_string(),
        selector: Some("[dir]".to_string()),
        export_as: Some(vec!["dir".to_string()]),
        inputs: vec![
            simple_input("fieldA", "inputA"),
            simple_input("fieldB", "inputB"),
        ],
        is_generic: true,
        ..TestDirective::default()
    });

    let out = tcb(
        r#"<div dir [inputA]="foo"></div>"#,
        std::slice::from_ref(&dir),
    );
    assert!(
        out.contains(
            "const _ctor1: <T extends string = any>(init: Pick<i0.Dir<T>, \"fieldA\" | \"fieldB\">) => i0.Dir<T> = null!;"
        ),
        "got: {out}"
    );
    assert!(
        out.contains("var _t1 = _ctor1({ \"fieldA\": (((this).foo)), \"fieldB\": 0 as any });"),
        "got: {out}"
    );

    // Circular directive reference `<div dir #d="dir" [inputA]="d"></div>`
    let circ = tcb(r#"<div dir #d="dir" [inputA]="d"></div>"#, &[dir]);
    assert!(
        circ.contains(
            "var _t2 = _ctor1({ \"fieldA\": (null!), \"fieldB\": 0 as any }); var _t1 = _t2; _t2.fieldA = (_t1);"
        ),
        "got: {circ}"
    );
}

#[test]
fn checks_dom_and_directive_event_listeners_with_dollar_event() {
    let dir = TestDecl::Directive(TestDirective {
        name: "ButtonDir".to_string(),
        selector: Some("[btnDir]".to_string()),
        outputs: vec![("clickedField".to_string(), "btnClick".to_string())],
        ..TestDirective::default()
    });

    let out = tcb(
        r#"<div btnDir (btnClick)="onBtn($event)" (click)="onDom($event)"></div>"#,
        &[dir],
    );
    assert!(
        out.contains("_t1[\"clickedField\"].subscribe(($event): any => { (this).onBtn($event); });"),
        "got: {out}"
    );
    assert!(
        out.contains(
            "_t2.addEventListener(\"click\", ($event): any => { (this).onDom($event); });"
        ),
        "got: {out}"
    );

    // Void element `<input (input)>` emits `ɵassertType`
    let void_out = tcb(r#"<input (input)="handleInput($event.target.value)">"#, &[]);
    assert!(
        void_out.contains("i1.ɵassertType<typeof _t1>($event.target);"),
        "got: {void_out}"
    );
    assert!(
        void_out.contains("(this).handleInput((((($event).target)).value));"),
        "got: {void_out}"
    );
}

#[test]
fn checks_local_references_for_dom_directives_and_ng_template() {
    let cmp = TestDecl::Directive(TestDirective {
        name: "MyComp".to_string(),
        selector: Some("my-comp".to_string()),
        export_as: Some(vec!["myComp".to_string()]),
        is_component: true,
        ..TestDirective::default()
    });

    let out = tcb(
        r#"<input #inp>{{ inp.value }}<my-comp #c="myComp"></my-comp>{{ c.title }}<ng-template #tpl></ng-template>{{ tpl.elementRef }}"#,
        &[cmp],
    );
    assert!(
        out.contains("var _t2 = document.createElement(\"input\"); var _t1 = _t2; \"\" + (((_t1).value));"),
        "got: {out}"
    );
    assert!(
        out.contains("var _t4 = null! as i0.MyComp; var _t3 = _t4; \"\" + (((_t3).title));"),
        "got: {out}"
    );
    assert!(
        out.contains("var _t5 = (_t6 as any as i1.TemplateRef<any>); \"\" + (((_t5).elementRef));"),
        "got: {out}"
    );

    let mut oob = RecordingOob::default();
    let _ = run_tcb(
        r#"<div #bad="nonExistent">{{ bad }}</div>"#,
        &[],
        TypeCheckingConfig::default(),
        false,
        &mut oob,
    );
    assert_eq!(oob.missing_refs, vec!["bad".to_string()]);
}

#[test]
fn checks_structural_directives_ng_if_and_ng_template_variables() {
    let ng_if = TestDecl::Directive(TestDirective {
        name: "NgIf".to_string(),
        selector: Some("[ngIf]".to_string()),
        inputs: vec![simple_input("ngIf", "ngIf")],
        is_generic: true,
        is_structural: true,
        ng_template_guards: vec![TemplateGuardMeta {
            input_name: "ngIf".to_string(),
            r#type: TemplateGuardType::Binding,
        }],
        has_ng_template_context_guard: true,
        ..TestDirective::default()
    });

    let out = tcb(
        r#"<div *ngIf="person as p">{{ p.name }}</div>"#,
        &[ng_if],
    );
    assert!(
        out.contains("if (i0.NgIf.ngTemplateContextGuard(_t1, _t2) && ((this).person)) { var _t3 = (_t2.ngIf); \"\" + (((_t3).name)); }"),
        "got: {out}"
    );

    let tpl_out = tcb(
        r#"<ng-template let-item let-idx="index">{{ item }} {{ idx }}</ng-template>"#,
        &[],
    );
    assert!(
        tpl_out.contains("var _t1 = null! as any; { var _t2 = _t1.$implicit; var _t3 = (_t1.index); \"\" + (_t2) + (_t3); }"),
        "got: {tpl_out}"
    );
}

#[test]
fn checks_if_else_if_else_control_flow_blocks_and_aliases() {
    let out = tcb(
        r#"@if (user; as u) { <button (click)="save(u)">{{ u.name }}</button> } @else if (guest) { <button (click)="greet(guest)">{{ guest }}</button> } @else { {{ fallback }} }"#,
        &[],
    );
    assert!(out.contains("var _t1 = (((this).user));"), "got: {out}");
    assert!(
        out.contains("if ((((this).user)) && _t1)"),
        "got: {out}"
    );
    // Event listener inside `@if` repeats narrowing guard
    assert!(
        out.contains("if ((((this).user)) && _t1) { (this).save(_t1); }"),
        "got: {out}"
    );
    // Event listener inside `@else if` negates prior branch and asserts current branch
    assert!(
        out.contains("else if (((this).guest))"),
        "got: {out}"
    );
    assert!(
        out.contains("if ((!((((this).user)) && _t1)) && (((this).guest))) { (this).greet(((this).guest)); }"),
        "got: {out}"
    );
    assert!(out.contains("else { \"\" + (((this).fallback)); }"), "got: {out}");
}

#[test]
fn checks_for_loop_and_empty_blocks_and_track_validation() {
    let out = tcb(
        r"@for (user of users; track user.id; let i = $index, first = $first) { {{ user.name }} {{ i }} {{ first }} } @empty { {{ noUsers }} }",
        &[],
    );
    assert!(
        out.contains("for (const _t1 of (((this).users))!) {"),
        "got: {out}"
    );
    assert!(out.contains("var _t2 = null! as number;"), "got: {out}");
    assert!(out.contains("var _t3 = null! as boolean;"), "got: {out}");
    assert!(out.contains("((_t1).id);"), "got: {out}");
    assert!(out.contains("\"\" + (((this).noUsers));"), "got: {out}");

    // Accessing `$first` in `track` expression reports an OOB error
    let mut oob = RecordingOob::default();
    let _ = run_tcb(
        r"@for (user of users; track first; let first = $first) { {{ user }} }",
        &[],
        TypeCheckingConfig::default(),
        false,
        &mut oob,
    );
    assert_eq!(oob.illegal_track_reads, vec!["first".to_string()]);
}

#[test]
fn checks_switch_block_cases_default_and_exhaustive_check() {
    let out = tcb(
        r#"@switch (kind) { @case ('a') { {{ valA }} } @case ('b') @case ('c') { <button (click)="act()">BC</button> } @default { {{ other }} } }"#,
        &[],
    );
    assert!(out.contains("switch (((this).kind)) {"), "got: {out}");
    assert!(
        out.contains("case \"a\": \"\" + (((this).valA)); break;"),
        "got: {out}"
    );
    assert!(
        out.contains("case \"b\": case \"c\":"),
        "got: {out}"
    );
    assert!(
        out.contains("if ((((this).kind) === \"b\") || (((this).kind) === \"c\")) { (this).act(); }"),
        "got: {out}"
    );
    assert!(
        out.contains("default: \"\" + (((this).other)); break;"),
        "got: {out}"
    );

    let exhaustive = tcb(
        r"@switch (kind) { @case ('a') { {{ valA }} } @default never; }",
        &[],
    );
    assert!(
        exhaustive.contains("default: const tcbExhaustive_t1: never = ((this).kind);"),
        "got: {exhaustive}"
    );
}

#[test]
fn checks_let_declarations_and_oob_diagnostics() {
    let out = tcb(r"@let doubled = count * 2; {{ doubled + 1 }}", &[]);
    assert!(
        out.contains("const _t1 = ((((this).count)) * (2)); \"\" + ((_t1) + (1));"),
        "got: {out}"
    );

    // Reading `@let` before definition is flagged in template expressions, but allowed in event listeners!
    let mut oob = RecordingOob::default();
    let before_out = run_tcb(
        r#"<button (click)="use(val)">{{ val }}</button>@let val = 42;"#,
        &[],
        TypeCheckingConfig::default(),
        false,
        &mut oob,
    );
    assert_eq!(oob.let_before_def, vec!["val".to_string()]);
    assert!(before_out.contains("(_t2 as any)"), "got: {before_out}");

    // Writing to `@let` is flagged out-of-band
    let mut write_oob = RecordingOob::default();
    let _ = run_tcb(
        r#"@let x = 1; <button (click)="x = 2"></button>"#,
        &[],
        TypeCheckingConfig::default(),
        false,
        &mut write_oob,
    );
    assert_eq!(write_oob.illegal_let_writes, vec!["x".to_string()]);
}

#[test]
fn checks_pipes_and_missing_pipe_diagnostics() {
    let pipe = TestDecl::Pipe(TestPipe {
        name: "CurrencyPipe".to_string(),
        pipe_name: "currency".to_string(),
    });

    let out = tcb(r"{{ amount | currency:'USD':true }}", std::slice::from_ref(&pipe));
    assert!(
        out.contains("var _pipe1 = null! as i0.CurrencyPipe;"),
        "got: {out}"
    );
    assert!(
        out.contains("(_pipe1.transform(((this).amount), \"USD\", true));"),
        "got: {out}"
    );

    // Disabled pipe checking casts `.transform` to `any`
    let unchecked = tcb_with_config(
        r"{{ amount | currency:'USD' }}",
        &[pipe],
        TypeCheckingConfig {
            check_type_of_pipes: false,
            ..TypeCheckingConfig::default()
        },
    );
    assert!(
        unchecked.contains("((_pipe1.transform as any)(((this).amount), \"USD\"));"),
        "got: {unchecked}"
    );

    // Missing pipe records OOB diagnostic and falls back to `(0 as any)`
    let mut oob = RecordingOob::default();
    let missing_out = run_tcb(
        r"{{ amount | unknownPipe }}",
        &[],
        TypeCheckingConfig::default(),
        false,
        &mut oob,
    );
    assert_eq!(oob.missing_pipes, vec!["unknownPipe".to_string()]);
    assert!(
        missing_out.contains("((0 as any).transform(((this).amount)));"),
        "got: {missing_out}"
    );
}

#[test]
fn checks_host_bindings_block_and_guard() {
    let file = Arc::new(ParseSourceFile::new("@Component({}) class Test {}", "test.ts"));
    let span = ParseSourceSpan::new(
        ParseLocation::new(Arc::clone(&file), 0, 0, 0),
        ParseLocation::new(Arc::clone(&file), 10, 0, 10),
    );
    let host_el = create_host_element(
        HostElementOwnerType::Component,
        Some("my-host"),
        span.clone(),
        &[
            HostObjectLiteralBinding {
                key: SourceNode::Static(StaticSourceNode {
                    kind: StaticSourceNodeKind::String,
                    source: "'[title]'".to_string(),
                    text: "[title]".to_string(),
                    source_span: span.clone(),
                }),
                value: SourceNode::Static(StaticSourceNode {
                    kind: StaticSourceNodeKind::String,
                    source: "'myTitle'".to_string(),
                    text: "myTitle".to_string(),
                    source_span: span.clone(),
                }),
                source_span: span.clone(),
            },
            HostObjectLiteralBinding {
                key: SourceNode::Static(StaticSourceNode {
                    kind: StaticSourceNodeKind::String,
                    source: "'(click)'".to_string(),
                    text: "(click)".to_string(),
                    source_span: span.clone(),
                }),
                value: SourceNode::Static(StaticSourceNode {
                    kind: StaticSourceNodeKind::String,
                    source: "'handleClick($event)'".to_string(),
                    text: "handleClick($event)".to_string(),
                    source_span: span.clone(),
                }),
                source_span: span,
            },
        ],
        &[],
        &[],
    )
    .expect("expected HostElement");

    let host_dir = to_directive_metadata(&TestDirective {
        name: "Test".to_string(),
        selector: Some("my-host".to_string()),
        is_component: true,
        ..TestDirective::default()
    });
    let binder = R3TargetBinder::<TcbDirectiveMetadata>::new(None, None);
    let bound = binder.bind(Target {
        template: None,
        host: Some(HostTarget {
            node: host_el,
            directives: vec![host_dir],
        }),
    });

    let meta = TcbTypeCheckBlockMetadata {
        id: "host_tcb".to_string(),
        bound_target: &bound,
        pipes: None,
        schemas: Vec::new(),
        is_standalone: true,
        preserve_whitespaces: false,
    };
    let component = TcbComponentMetadata {
        r#ref: create_reference("Test"),
        type_parameters: None,
        type_arguments: None,
    };
    let mut env = TestTcbEnvironment::new(TypeCheckingConfig {
        check_type_of_dom_bindings: true,
        ..TypeCheckingConfig::default()
    });
    let mut schema = NoopDomSchemaChecker;
    let mut oob = NoopOutOfBandDiagnosticRecorder;

    let code = generate_type_check_block(
        &mut env,
        &component,
        "_tcbHost",
        &meta,
        &mut schema,
        &mut oob,
    );
    let collapsed = collapse_ws(&code);
    assert!(
        collapsed.contains("if ((true /*hostBindingsBlockGuard*/))"),
        "got: {collapsed}"
    );
    assert!(
        collapsed.contains("document.createElement(\"my-host\")"),
        "got: {collapsed}"
    );
    assert!(
        collapsed.contains("_t1[\"title\"] = (((this).myTitle /*0,7*/) /*0,7*/) /*0,10*/;"),
        "got: {collapsed}"
    );
    assert!(
        collapsed.contains("_t1.addEventListener /*0,10*/(\"click\","),
        "got: {collapsed}"
    );
}

#[test]
fn checks_two_way_bindings_with_signal_unwrapping_and_defer_blocks() {
    let dir = TestDecl::Directive(TestDirective {
        name: "TwoWayDir".to_string(),
        selector: Some("[twoWay]".to_string()),
        inputs: vec![simple_input("val", "val")],
        outputs: vec![("valChange".to_string(), "valChange".to_string())],
        ..TestDirective::default()
    });

    let out = tcb(
        r#"@defer (when isReady) { <div twoWay [(val)]="sig"></div> } @placeholder { <span>Loading</span> }"#,
        &[dir],
    );
    assert!(out.contains("if (((this).isReady)) {}"), "got: {out}");
    assert!(
        out.contains("_t1.val = i1.ɵunwrapWritableSignal((((this).sig)));"),
        "got: {out}"
    );
    assert!(
        out.contains("_t1[\"valChange\"].subscribe(($event): any =>"),
        "got: {out}"
    );
}

#[test]
fn checks_boundary_and_error_blocks() {
    let out = tcb(
        r#"@boundary { {{ riskyCall() }} } @error (let e = $error, reset = $reset) { <button (click)="reset()">{{ e.message }}</button> }"#,
        &[],
    );
    assert!(out.contains("try { \"\" + ((this).riskyCall()); } catch (err) {"), "got: {out}");
    assert!(out.contains("var _t3 = ((err as Error));"), "got: {out}");
    assert!(out.contains("var _t4 = ((() => {}));"), "got: {out}");
    assert!(out.contains("_t4();"), "got: {out}");
    assert!(out.contains("(((_t3).message))"), "got: {out}");
}

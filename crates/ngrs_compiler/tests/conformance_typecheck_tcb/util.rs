//! 1:1 port of `_submodules/angular/packages/compiler/test/typecheck/util.ts`.

#![allow(dead_code)]

use std::collections::HashMap;
use std::fmt::Write as _;

use indexmap::IndexMap;
use ngrs_compiler::directive_matching::{CssSelector, SelectorMatcher, SelectorlessMatcher};
use ngrs_compiler::property_mapping::{ClassPropertyMapping, MappedPropertyValue};
use ngrs_compiler::render3::r3_identifiers::Identifiers as R3Identifiers;
use ngrs_compiler::render3::util::is_unsafe_object_key;
use ngrs_compiler::render3::view::t2_api::{
    BoundTarget, ForeignComponentMeta, MatchSource, Target, TargetBinder,
};
use ngrs_compiler::render3::view::t2_binder::R3TargetBinder;
use ngrs_compiler::render3::view::template::{ParseTemplateOptions, parse_template};
use ngrs_compiler::typecheck::{
    NoopDomSchemaChecker, NoopOutOfBandDiagnosticRecorder, TcbComponentMetadata,
    TcbDirectiveMetadata, TcbEnvironment, TcbExpr, TcbInputMapping, TcbPipeMetadata,
    TcbReferenceKey, TcbReferenceMetadata, TcbTypeCheckBlockMetadata, TcbTypeParameter,
    TemplateGuardMeta, TypeCheckingConfig, TypeCtorFields, TypeCtorMetadata,
    generate_type_check_block,
};

/// Module specifier under which all test declarations (and the component under test) are emitted.
pub const SYNTHETIC_MODULE: &str = "./synthetic";
pub const SYNTHETIC_FILE: &str = "/synthetic.ts";

/// Name of the component class that owns the template under test.
pub const COMPONENT_NAME: &str = "Test";

/// Type parameters assigned to the component and to every directive unless overridden.
pub const DEFAULT_TYPE_PARAMETERS: &[&str] = &["T extends string"];

/// An input declared with full metadata, as opposed to the `field: 'bindingName'` shorthand.
#[derive(Debug, Clone)]
pub struct TestInput {
    pub class_property_name: String,
    pub binding_property_name: String,
    pub required: bool,
    pub is_signal: bool,
    pub transform_type: Option<String>,
}

/// Input specification on [`TestDirective`] (`string | TestInput`).
#[derive(Debug, Clone)]
pub enum TestInputSpec {
    Simple(String),
    Full(TestInput),
}

impl TestInputSpec {
    pub fn simple(binding: &str) -> Self {
        Self::Simple(binding.to_owned())
    }
}

/// Host directive entry on [`TestDirective`].
#[derive(Debug, Clone)]
pub struct TestHostDirective {
    pub directive: TestDirective,
    pub inputs: Vec<String>,
    pub outputs: Vec<String>,
}

/// Directive declaration in `tcb(...)` tests, mirroring `TestDirective` in `util.ts`.
#[derive(Debug, Clone, Default)]
pub struct TestDirective {
    pub name: String,
    pub selector: Option<String>,
    pub export_as: Option<Vec<String>>,
    pub inputs: Vec<(String, TestInputSpec)>,
    pub outputs: Vec<(String, String)>,
    pub is_component: bool,
    pub is_standalone: bool,
    pub is_generic: bool,
    pub is_structural: bool,
    pub ng_template_guards: Vec<TemplateGuardMeta>,
    pub has_ng_template_context_guard: bool,
    pub has_ng_field_directive: bool,
    pub coerced_input_fields: Vec<String>,
    pub restricted_input_fields: Vec<String>,
    pub string_literal_input_fields: Vec<String>,
    pub undeclared_input_fields: Vec<String>,
    pub public_methods: Vec<String>,
    pub ng_content_selectors: Option<Vec<String>>,
    pub preserve_whitespaces: bool,
    pub host_directives: Vec<TestHostDirective>,
    pub type_parameters: Option<Vec<String>>,
    pub requires_inline_type_ctor: bool,
}

/// Pipe declaration in `tcb(...)` tests, mirroring `TestPipe` in `util.ts`.
#[derive(Debug, Clone)]
pub struct TestPipe {
    pub name: String,
    pub pipe_name: String,
    pub is_standalone: bool,
    pub is_generic: bool,
}

impl TestPipe {
    pub fn new(name: &str, pipe_name: &str) -> Self {
        Self {
            name: name.to_owned(),
            pipe_name: pipe_name.to_owned(),
            is_standalone: false,
            is_generic: false,
        }
    }
}

/// Declaration passed to `tcb(...)` (`TestDirective | TestPipe`).
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone)]
pub enum TestDeclaration {
    Directive(TestDirective),
    Pipe(TestPipe),
}

/// Rendering options for `tcb_full(...)`.
#[derive(Debug, Clone, Copy, Default)]
pub struct TestOptions {
    pub emit_spans: bool,
}

/// Shorthand constructor for `(field, TestInputSpec::Simple(binding))`.
pub fn input(field: &str, binding: &str) -> (String, TestInputSpec) {
    (field.to_owned(), TestInputSpec::Simple(binding.to_owned()))
}

/// Shorthand constructor for `(field, binding)` output entry.
pub fn output(field: &str, binding: &str) -> (String, String) {
    (field.to_owned(), binding.to_owned())
}

/// Default config used by `tcb`, matching `DEFAULT_CONFIG` in `util.ts`.
pub fn default_config() -> TypeCheckingConfig {
    TypeCheckingConfig::default()
}

/// `ALL_ENABLED_CONFIG` from `util.ts`.
pub fn all_enabled_config() -> TypeCheckingConfig {
    TypeCheckingConfig {
        honor_access_modifiers_for_input_bindings: true,
        ..default_config()
    }
}

/// Generates a type-check block with default config and span comments stripped.
pub fn tcb(template: &str, declarations: &[TestDeclaration]) -> String {
    tcb_full(template, declarations, None, None, None, &[])
}

/// Generates a type-check block with custom `TypeCheckingConfig` and span comments stripped.
pub fn tcb_with_config(
    template: &str,
    declarations: &[TestDeclaration],
    config: TypeCheckingConfig,
) -> String {
    tcb_full(template, declarations, Some(config), None, None, &[])
}

/// Full 1:1 port of `tcb(template, declarations, config, options, templateParserOptions, foreignComponents)`.
pub fn tcb_full(
    template: &str,
    declarations: &[TestDeclaration],
    config: Option<TypeCheckingConfig>,
    options: Option<TestOptions>,
    template_parser_options: Option<ParseTemplateOptions>,
    foreign_components: &[&str],
) -> String {
    let full_config = config.unwrap_or_else(default_config);
    let parsed = parse_template(
        template,
        "synthetic.html",
        template_parser_options.unwrap_or_default(),
    );
    if let Some(errors) = &parsed.errors {
        let joined = errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        panic!("Template parse errors: \n{joined}");
    }

    let (matcher, pipes, foreign_matcher) =
        prepare_declarations(declarations, &full_config, foreign_components);
    let binder = R3TargetBinder::new(Some(&matcher), Some(&foreign_matcher));
    let bound_target = binder.bind(Target::from_template(parsed.nodes));

    // Only pipes that are actually used by the template are passed to the generator.
    let mut used_pipes: IndexMap<String, TcbPipeMetadata> = IndexMap::new();
    for name in bound_target.get_used_pipes() {
        if let Some(pipe) = pipes.get(&name) {
            used_pipes.insert(name, pipe.clone());
        }
    }

    let meta = TcbTypeCheckBlockMetadata {
        id: "tcb".to_owned(),
        bound_target: &bound_target,
        pipes: Some(used_pipes),
        schemas: Vec::new(),
        is_standalone: false,
        preserve_whitespaces: false,
    };

    let type_parameters = to_tcb_type_parameters(DEFAULT_TYPE_PARAMETERS);
    let type_arguments = if full_config.use_context_generic_type {
        type_parameters.iter().map(|p| p.name.clone()).collect()
    } else {
        type_parameters.iter().map(|_| "any".to_owned()).collect()
    };
    let component = TcbComponentMetadata {
        r#ref: create_reference(COMPONENT_NAME),
        type_parameters: Some(type_parameters),
        type_arguments: Some(type_arguments),
    };

    let mut env = TestTcbEnvironment::new(full_config);
    let mut schema_checker = NoopDomSchemaChecker;
    let mut oob_recorder = NoopOutOfBandDiagnosticRecorder;
    let block = generate_type_check_block(
        &mut env,
        &component,
        "_tcb1",
        &meta,
        &mut schema_checker,
        &mut oob_recorder,
    );
    env.add_type_check_block(block);

    let mut rendered = env.render();
    if !options.is_some_and(|o| o.emit_spans) {
        rendered = strip_whitespace_preceded_block_comments(&rendered);
    }
    collapse_whitespace(&rendered)
}

/// Exact port of `rendered.replace(/\s+\/\*[\s\S]*?\*\//g, '')`.
fn strip_whitespace_preceded_block_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    while i < input.len() {
        let rest = &input[i..];
        let ws_len: usize = rest
            .chars()
            .take_while(|c| c.is_whitespace())
            .map(char::len_utf8)
            .sum();
        if ws_len > 0 && rest[ws_len..].starts_with("/*") {
            let after_open = i + ws_len + 2;
            if let Some(close_rel) = input[after_open..].find("*/") {
                i = after_open + close_rel + 2;
                continue;
            }
        }
        let ch = rest.chars().next().expect("non-empty slice");
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Exact port of `rendered.replace(/\s+/g, ' ')`.
fn collapse_whitespace(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_ws = false;
    for ch in input.chars() {
        if ch.is_whitespace() {
            if !in_ws {
                out.push(' ');
                in_ws = true;
            }
        } else {
            out.push(ch);
            in_ws = false;
        }
    }
    out
}

/// Minimal, TypeScript-free `TcbEnvironment` mirroring `TestTcbEnvironment` in `util.ts`.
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

    fn add_type_check_block(&mut self, code: String) {
        self.tcb_statements.push(code);
    }

    fn render(&self) -> String {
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
        let module_name = r#ref.module_name.clone().expect("checked is_some");
        self.reference_external_symbol(&module_name, &r#ref.name)
    }

    fn reference_external_symbol(&mut self, module_name: &str, name: &str) -> TcbExpr {
        let next_idx = self.imports.len();
        let alias = self
            .imports
            .entry(module_name.to_owned())
            .or_insert_with(|| format!("i{next_idx}"))
            .clone();
        TcbExpr::new(format!("{alias}.{name}"))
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
        let decl = generate_type_ctor_declaration(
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

    fn pipe_inst(&mut self, pipe: &TcbPipeMetadata) -> TcbExpr {
        if let Some(existing) = self.pipe_insts.get(&pipe.r#ref.key) {
            return TcbExpr::new(existing.clone());
        }

        let pipe_type = self.reference_tcb_value(&pipe.r#ref);
        let id = format!("_pipe{}", self.next_pipe_inst_id);
        self.next_pipe_inst_id += 1;
        self.pipe_insts.insert(pipe.r#ref.key.clone(), id.clone());
        self.pipe_inst_statements
            .push(TcbExpr::new(format!("var {id} = null! as {}", pipe_type.print())));
        TcbExpr::new(id)
    }

    fn get_prelude_statements(&mut self) -> Vec<TcbExpr> {
        Vec::new()
    }
}

/// Generates a declared (non-inline) type constructor for a directive, mirroring
/// `generateTypeCtorDeclaration` in `util.ts`.
fn generate_type_ctor_declaration(
    env: &mut dyn TcbEnvironment,
    meta: &TypeCtorMetadata,
    node_type_ref: &TcbExpr,
    type_params: Option<&[TcbTypeParameter]>,
) -> TcbExpr {
    let type_ref = node_type_ref.print();
    let type_ref_with_generics = match type_params {
        None | Some([]) => type_ref.clone(),
        Some(params) => {
            let names = params
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            format!("{type_ref}<{names}>")
        }
    };
    let type_params_with_defaults = match type_params {
        None | Some([]) => String::new(),
        Some(params) => {
            let reps = params
                .iter()
                .map(|p| p.representation_with_default.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            format!("<{reps}>")
        }
    };

    let mut plain_keys = Vec::new();
    let mut coerced_keys = Vec::new();
    let mut signal_input_keys = Vec::new();

    for entry in &meta.fields.inputs {
        let class_property_name = &entry.class_property_name;
        if entry.is_signal {
            signal_input_keys.push(TcbExpr::quote_and_escape(class_property_name));
        } else if !meta.coerced_input_fields.contains(class_property_name) {
            plain_keys.push(TcbExpr::quote_and_escape(class_property_name));
        } else {
            let prop_name = format!("ngAcceptInputType_{class_property_name}");
            let is_unsafe = is_unsafe_object_key(class_property_name);
            let access = if is_unsafe {
                format!("[{}]", TcbExpr::quote_and_escape(&prop_name))
            } else {
                format!(".{prop_name}")
            };
            let coercion_type = entry
                .transform_type
                .clone()
                .unwrap_or_else(|| format!("typeof {type_ref}{access}"));
            let key = if is_unsafe {
                TcbExpr::quote_and_escape(class_property_name)
            } else {
                class_property_name.clone()
            };
            coerced_keys.push(format!("{key}: {coercion_type}"));
        }
    }

    let mut init_type: Option<String> = None;
    if !plain_keys.is_empty() {
        init_type = Some(format!(
            "Pick<{type_ref_with_generics}, {}>",
            plain_keys.join(" | ")
        ));
    }
    if !coerced_keys.is_empty() {
        let mut coerced_literal = String::from("{\n");
        for key in &coerced_keys {
            coerced_literal.push_str(key);
            coerced_literal.push_str(";\n");
        }
        coerced_literal.push('}');
        init_type = Some(match init_type {
            Some(prev) => format!("{prev} & {coerced_literal}"),
            None => coerced_literal,
        });
    }
    if !signal_input_keys.is_empty() {
        let unwrap_ext = R3Identifiers::unwrap_directive_signal_inputs();
        let unwrap_ref = env.reference_external_symbol(
            unwrap_ext.module_name.as_deref().unwrap_or("@angular/core"),
            unwrap_ext
                .name
                .as_deref()
                .unwrap_or("ɵUnwrapDirectiveSignalInputs"),
        );
        let unwrap_expr = format!(
            "{}<{type_ref_with_generics}, {}>",
            unwrap_ref.print(),
            signal_input_keys.join(" | ")
        );
        init_type = Some(match init_type {
            Some(prev) => format!("{prev} & {unwrap_expr}"),
            None => unwrap_expr,
        });
    }

    let init_param = format!("init: {}", init_type.as_deref().unwrap_or("{}"));
    let source = if meta.body {
        format!(
            "const {}: {type_params_with_defaults}({init_param}) => {type_ref_with_generics} = null!",
            meta.fn_name
        )
    } else {
        format!(
            "declare function {}{type_params_with_defaults}({init_param}): {type_ref_with_generics}",
            meta.fn_name
        )
    };
    TcbExpr::new(source)
}

fn create_reference(name: &str) -> TcbReferenceMetadata {
    TcbReferenceMetadata {
        name: name.to_owned(),
        module_name: Some(SYNTHETIC_MODULE.to_owned()),
        is_local: false,
        unexported_diagnostic: None,
        key: format!("{SYNTHETIC_FILE}#{name}"),
        node_name_span: None,
        node_file_path: Some(SYNTHETIC_FILE.to_owned()),
    }
}

fn to_tcb_type_parameters(representations: &[&str]) -> Vec<TcbTypeParameter> {
    representations
        .iter()
        .map(|&representation| {
            let name = representation
                .split_whitespace()
                .next()
                .unwrap_or(representation)
                .to_owned();
            let representation_with_default = if representation.contains('=') {
                representation.to_owned()
            } else {
                format!("{representation} = any")
            };
            TcbTypeParameter::new(name, representation, representation_with_default)
        })
        .collect()
}

fn prepare_declarations(
    declarations: &[TestDeclaration],
    _config: &TypeCheckingConfig,
    foreign_component_names: &[&str],
) -> (
    SelectorMatcher<Vec<TcbDirectiveMetadata>>,
    IndexMap<String, TcbPipeMetadata>,
    SelectorlessMatcher<ForeignComponentMeta>,
) {
    let mut directives: Vec<(TcbDirectiveMetadata, Vec<TcbDirectiveMetadata>)> = Vec::new();
    let mut pipes: IndexMap<String, TcbPipeMetadata> = IndexMap::new();

    for decl in declarations {
        match decl {
            TestDeclaration::Directive(d) => {
                let meta = to_directive_metadata(d, MatchSource::Selector);
                let mut host_dirs = Vec::new();
                resolve_host_directives(d, &mut host_dirs);
                directives.push((meta, host_dirs));
            }
            TestDeclaration::Pipe(p) => {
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

    let mut foreign_registry: HashMap<String, Vec<ForeignComponentMeta>> = HashMap::new();
    for &name in foreign_component_names {
        foreign_registry.insert(name.to_owned(), vec![ForeignComponentMeta::new(name)]);
    }
    let foreign_matcher = SelectorlessMatcher::new(foreign_registry);

    let mut matcher: SelectorMatcher<Vec<TcbDirectiveMetadata>> = SelectorMatcher::new();
    for (meta, mut host_dirs) in directives {
        let sel_str = meta.selector.as_deref().unwrap_or("");
        let parsed =
            CssSelector::parse(sel_str).unwrap_or_else(|e| panic!("invalid selector {sel_str}: {e}"));
        host_dirs.push(meta);
        matcher.add_selectables(&parsed, host_dirs);
    }

    (matcher, pipes, foreign_matcher)
}

fn to_directive_metadata(decl: &TestDirective, match_source: MatchSource) -> TcbDirectiveMetadata {
    let mut inputs_entries: Vec<(String, MappedPropertyValue<TcbInputMapping>)> = Vec::new();
    for (field_name, spec) in &decl.inputs {
        let mapping = match spec {
            TestInputSpec::Simple(binding) => {
                TcbInputMapping::new(field_name, binding, false, false, None)
            }
            TestInputSpec::Full(full) => TcbInputMapping::new(
                &full.class_property_name,
                &full.binding_property_name,
                full.is_signal,
                full.required,
                full.transform_type.clone(),
            ),
        };
        inputs_entries.push((field_name.clone(), MappedPropertyValue::Entry(mapping)));
    }

    let type_param_strs: Vec<&str> = match &decl.type_parameters {
        Some(list) => list.iter().map(String::as_str).collect(),
        None => DEFAULT_TYPE_PARAMETERS.to_vec(),
    };

    let selector = decl.selector.as_deref().filter(|s| !s.is_empty()).map(str::to_owned);
    let export_as = decl.export_as.clone().filter(|v| !v.is_empty());
    let ng_content_selectors = decl.ng_content_selectors.clone().filter(|v| !v.is_empty());

    TcbDirectiveMetadata::new(ngrs_compiler::typecheck::api::TcbDirectiveMetadataInner {
        r#ref: create_reference(&decl.name),
        name: decl.name.clone(),
        selector,
        export_as,
        is_component: decl.is_component,
        is_generic: decl.is_generic,
        is_structural: decl.is_structural,
        is_standalone: decl.is_standalone,
        is_explicitly_deferred: false,
        deferred_blocks: None,
        preserve_whitespaces: decl.preserve_whitespaces,
        match_source,
        type_parameters: Some(to_tcb_type_parameters(&type_param_strs)),
        inputs: ClassPropertyMapping::from_mapped_object(inputs_entries),
        outputs: ClassPropertyMapping::from_mapped_object(
            decl.outputs.iter().map(|(k, v)| (k.clone(), v.as_str())),
        ),
        requires_inline_type_ctor: decl.requires_inline_type_ctor,
        ng_template_guards: decl.ng_template_guards.clone(),
        has_ng_template_context_guard: decl.has_ng_template_context_guard,
        has_ng_field_directive: decl.has_ng_field_directive,
        coerced_input_fields: decl.coerced_input_fields.iter().cloned().collect(),
        restricted_input_fields: decl.restricted_input_fields.iter().cloned().collect(),
        string_literal_input_fields: decl.string_literal_input_fields.iter().cloned().collect(),
        undeclared_input_fields: decl.undeclared_input_fields.iter().cloned().collect(),
        public_methods: decl.public_methods.iter().cloned().collect(),
        ng_content_selectors,
        animation_trigger_names: None,
        ..ngrs_compiler::typecheck::api::TcbDirectiveMetadataInner::default()
    })
}

fn resolve_host_directives(decl: &TestDirective, results: &mut Vec<TcbDirectiveMetadata>) {
    for host_dir in &decl.host_directives {
        resolve_host_directives(&host_dir.directive, results);

        let mut meta = to_directive_metadata(&host_dir.directive, MatchSource::HostDirective);
        let exposed_inputs = parse_mapping_array(&host_dir.inputs);
        let exposed_outputs = parse_mapping_array(&host_dir.outputs);

        let mut inputs_map: IndexMap<String, MappedPropertyValue<TcbInputMapping>> =
            IndexMap::new();
        let mut outputs_map: IndexMap<String, String> = IndexMap::new();

        for (public_name, alias) in &exposed_inputs {
            if let Some(entries) = meta.inputs.get_by_binding_property_name(public_name) {
                for entry in entries {
                    let mut updated = entry.clone();
                    updated.binding_property_name.clone_from(alias);
                    inputs_map.insert(
                        entry.class_property_name.clone(),
                        MappedPropertyValue::Entry(updated),
                    );
                }
            }
        }
        for (public_name, alias) in &exposed_outputs {
            if let Some(entries) = meta.outputs.get_by_binding_property_name(public_name) {
                for entry in entries {
                    outputs_map.insert(entry.class_property_name.clone(), alias.clone());
                }
            }
        }

        meta.inputs = ClassPropertyMapping::from_mapped_object(inputs_map);
        meta.outputs = ClassPropertyMapping::from_mapped_object(outputs_map);
        meta.base_inputs_cache = ngrs_compiler::typecheck::BaseInputsCache::new();
        results.push(meta);
    }
}

fn parse_mapping_array(values: &[String]) -> IndexMap<String, String> {
    let mut result = IndexMap::new();
    for value in values {
        let mut parts = value.splitn(2, ':').map(str::trim);
        let field = parts.next().unwrap_or("").to_owned();
        let alias = parts
            .next()
            .filter(|s| !s.is_empty())
            .map_or_else(|| field.clone(), str::to_owned);
        result.insert(field, alias);
    }
    result
}

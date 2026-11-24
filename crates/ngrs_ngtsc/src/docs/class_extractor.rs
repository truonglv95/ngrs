//! Documentation extractor for TypeScript classes and Angular `@Component`, `@Directive`,
//! `@Pipe`, and `@NgModule` classes.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/docs/src/class_extractor.ts`.

use indexmap::IndexMap;
use tsrs_ast::{
    Kind, ModifierFlags, Node, has_syntactic_modifier, is_array_literal_expression,
    is_boolean_literal, is_call_expression, is_identifier, is_method_declaration,
    is_object_literal_expression, is_property_access_expression, is_string_literal_like,
};
use tsrs_checker::Checker;
use tsrs_compiler::Program;
use tsrs_core::P;

use crate::imports::Reference;
use crate::metadata::{DirectiveMeta, MetadataReader, PipeMeta};
use crate::reflection::{
    ClassDeclaration, Decorator, ReflectionHost, TypeScriptReflectionHost, reflect_object_literal,
};

use super::entities::{
    ClassEntry, DirectiveEntry, DocEntry, MemberTags, PipeEntry, PropertyEntry,
};
use super::filters::{declaration_name_text, node_text};
use super::jsdoc_extractor::{extract_jsdoc_description, extract_jsdoc_tags, extract_raw_jsdoc};
use super::properties_extractor::PropertiesExtractor;

/// Resolved Angular class flavor collected BEFORE acquiring any `CheckerHandle` (preserving
/// Mandatory TSRS Safety Rule #2: never hold a `CheckerHandle` across `TypeScriptReflectionHost`!).
pub enum ResolvedAngularClassMeta {
    Directive(Box<DirectiveMeta>),
    SyntacticDirective(SyntacticDirectiveInfo),
    Pipe(Box<PipeMeta>),
    SyntacticPipe(SyntacticPipeInfo),
    NgModule,
    Undecorated,
}

#[derive(Debug, Clone)]
pub struct SyntacticInputInfo {
    pub binding_property_name: String,
    pub required: bool,
}

#[derive(Debug, Clone)]
pub struct SyntacticDirectiveInfo {
    pub is_component: bool,
    pub is_standalone: bool,
    pub selector: String,
    pub export_as: Vec<String>,
    pub inputs: IndexMap<String, SyntacticInputInfo>,
    pub outputs: IndexMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct SyntacticPipeInfo {
    pub name: Option<String>,
    pub is_standalone: bool,
    pub is_pure: bool,
}

/// Resolves Angular metadata for `class_declaration` using `metadata_reader` (and falling back to
/// `TypeScriptReflectionHost` decorator + signal initializer inspection when `metadata_reader` has
/// not pre-analyzed local `.ts` classes).
///
/// **Safety**: Callers MUST invoke this function while NO `CheckerHandle` is held!
pub fn resolve_angular_class_meta(
    class_declaration: P<Node>,
    program: &'static Program,
    metadata_reader: Option<&dyn MetadataReader>,
) -> ResolvedAngularClassMeta {
    let Some(cls_decl) = ClassDeclaration::try_from_node(class_declaration) else {
        return ResolvedAngularClassMeta::Undecorated;
    };
    let ref_ = Reference::new(cls_decl.clone());

    if let Some(reader) = metadata_reader {
        if let Some(dir_meta) = reader.get_directive_metadata(&ref_) {
            return ResolvedAngularClassMeta::Directive(Box::new(dir_meta));
        }
        if let Some(pipe_meta) = reader.get_pipe_metadata(&ref_) {
            return ResolvedAngularClassMeta::Pipe(Box::new(pipe_meta));
        }
        if reader.get_ng_module_metadata(&ref_).is_some() {
            return ResolvedAngularClassMeta::NgModule;
        }
    }

    // Fallback: inspect `.d.ts` via `DtsMetadataReader` or `.ts` decorators + signal initializers
    // via `TypeScriptReflectionHost::from_program` (still with NO `CheckerHandle` held!).
    let dts_host = TypeScriptReflectionHost::from_program(program);
    let dts_reader = crate::metadata::DtsMetadataReader::new(dts_host);
    if let Some(dir_meta) = dts_reader.get_directive_metadata(&ref_) {
        return ResolvedAngularClassMeta::Directive(Box::new(dir_meta));
    }
    if let Some(pipe_meta) = dts_reader.get_pipe_metadata(&ref_) {
        return ResolvedAngularClassMeta::Pipe(Box::new(pipe_meta));
    }
    if dts_reader.get_ng_module_metadata(&ref_).is_some() {
        return ResolvedAngularClassMeta::NgModule;
    }

    let host = TypeScriptReflectionHost::from_program(program);
    inspect_class_decorators_fallback(&host, &cls_decl)
}

/// Extracts documentation for `class_declaration` given pre-resolved [`ResolvedAngularClassMeta`]
/// and an active [`Checker`].
pub fn extract_class_with_resolved_meta(
    class_declaration: P<Node>,
    meta: ResolvedAngularClassMeta,
    checker: &mut Checker,
) -> DocEntry {
    match meta {
        ResolvedAngularClassMeta::Directive(dir_meta) => {
            extract_directive_entry(class_declaration, &dir_meta, checker)
        }
        ResolvedAngularClassMeta::SyntacticDirective(syn_dir) => {
            extract_syntactic_directive_entry(class_declaration, &syn_dir, checker)
        }
        ResolvedAngularClassMeta::Pipe(pipe_meta) => {
            let base = extract_base_class_entry(class_declaration, checker);
            let usage = extract_pipe_syntax(pipe_meta.name.as_deref(), class_declaration);
            DocEntry::Pipe(PipeEntry {
                name: base.name,
                is_abstract: base.is_abstract,
                members: base.members,
                generics: base.generics,
                extends: base.extends,
                implements: base.implements,
                pipe_name: pipe_meta.name,
                is_standalone: pipe_meta.is_standalone,
                usage,
                is_pure: pipe_meta.is_pure,
                description: base.description,
                raw_comment: base.raw_comment,
                jsdoc_tags: base.jsdoc_tags,
                aliases: base.aliases,
                source: base.source,
            })
        }
        ResolvedAngularClassMeta::SyntacticPipe(syn_pipe) => {
            let base = extract_base_class_entry(class_declaration, checker);
            let usage = extract_pipe_syntax(syn_pipe.name.as_deref(), class_declaration);
            DocEntry::Pipe(PipeEntry {
                name: base.name,
                is_abstract: base.is_abstract,
                members: base.members,
                generics: base.generics,
                extends: base.extends,
                implements: base.implements,
                pipe_name: syn_pipe.name,
                is_standalone: syn_pipe.is_standalone,
                usage,
                is_pure: syn_pipe.is_pure,
                description: base.description,
                raw_comment: base.raw_comment,
                jsdoc_tags: base.jsdoc_tags,
                aliases: base.aliases,
                source: base.source,
            })
        }
        ResolvedAngularClassMeta::NgModule => {
            DocEntry::NgModule(extract_base_class_entry(class_declaration, checker))
        }
        ResolvedAngularClassMeta::Undecorated => {
            DocEntry::UndecoratedClass(extract_base_class_entry(class_declaration, checker))
        }
    }
}

fn extract_base_class_entry(class_declaration: P<Node>, checker: &mut Checker) -> ClassEntry {
    let mut prop_extractor = PropertiesExtractor::new(class_declaration, checker);
    let extracted = prop_extractor.extract();
    build_class_entry(class_declaration, extracted.members, extracted.generics)
}

fn extract_directive_entry(
    class_declaration: P<Node>,
    metadata: &DirectiveMeta,
    checker: &mut Checker,
) -> DocEntry {
    let mut prop_extractor = PropertiesExtractor::new(class_declaration, checker);
    let extracted = prop_extractor.extract_with(|prop_decl, entry: &mut PropertyEntry| {
        let prop_name = declaration_name_text(prop_decl).unwrap_or_default();
        if let Some(input_meta) = metadata.inputs.get_by_class_property_name(&prop_name) {
            entry.member_tags.push(MemberTags::Input);
            entry.input_alias = Some(input_meta.binding_property_name.clone());
            entry.is_required_input = Some(input_meta.required);
        }
        if let Some(output_meta) = metadata.outputs.get_by_class_property_name(&prop_name) {
            entry.member_tags.push(MemberTags::Output);
            entry.output_alias = Some(output_meta.binding_property_name.clone());
        }
    });

    let base = build_class_entry(class_declaration, extracted.members, extracted.generics);
    let selector = metadata.selector.clone().unwrap_or_default();
    let aliases = extract_aliases_from_selector(&selector);
    let dir_entry = DirectiveEntry {
        name: base.name,
        is_abstract: base.is_abstract,
        members: base.members,
        generics: base.generics,
        extends: base.extends,
        implements: base.implements,
        selector,
        export_as: metadata.export_as.clone().unwrap_or_default(),
        is_standalone: metadata.is_standalone,
        description: base.description,
        raw_comment: base.raw_comment,
        jsdoc_tags: base.jsdoc_tags,
        aliases: (!aliases.is_empty()).then_some(aliases),
        source: base.source,
    };

    if metadata.is_component {
        DocEntry::Component(dir_entry)
    } else {
        DocEntry::Directive(dir_entry)
    }
}

fn extract_syntactic_directive_entry(
    class_declaration: P<Node>,
    metadata: &SyntacticDirectiveInfo,
    checker: &mut Checker,
) -> DocEntry {
    let mut prop_extractor = PropertiesExtractor::new(class_declaration, checker);
    let extracted = prop_extractor.extract_with(|prop_decl, entry: &mut PropertyEntry| {
        let prop_name = declaration_name_text(prop_decl).unwrap_or_default();
        if let Some(input_meta) = metadata.inputs.get(&prop_name) {
            entry.member_tags.push(MemberTags::Input);
            entry.input_alias = Some(input_meta.binding_property_name.clone());
            entry.is_required_input = Some(input_meta.required);
        }
        if let Some(output_alias) = metadata.outputs.get(&prop_name) {
            entry.member_tags.push(MemberTags::Output);
            entry.output_alias = Some(output_alias.clone());
        }
    });

    let base = build_class_entry(class_declaration, extracted.members, extracted.generics);
    let aliases = extract_aliases_from_selector(&metadata.selector);
    let dir_entry = DirectiveEntry {
        name: base.name,
        is_abstract: base.is_abstract,
        members: base.members,
        generics: base.generics,
        extends: base.extends,
        implements: base.implements,
        selector: metadata.selector.clone(),
        export_as: metadata.export_as.clone(),
        is_standalone: metadata.is_standalone,
        description: base.description,
        raw_comment: base.raw_comment,
        jsdoc_tags: base.jsdoc_tags,
        aliases: (!aliases.is_empty()).then_some(aliases),
        source: base.source,
    };

    if metadata.is_component {
        DocEntry::Component(dir_entry)
    } else {
        DocEntry::Directive(dir_entry)
    }
}

fn build_class_entry(
    class_declaration: P<Node>,
    members: Vec<super::entities::MemberEntry>,
    generics: Vec<super::entities::GenericEntry>,
) -> ClassEntry {
    ClassEntry {
        name: declaration_name_text(class_declaration).unwrap_or_default(),
        is_abstract: has_syntactic_modifier(class_declaration, ModifierFlags::Abstract),
        members,
        generics,
        extends: extract_class_inheritance(class_declaration),
        implements: PropertiesExtractor::extract_interface_conformance(class_declaration),
        description: extract_jsdoc_description(class_declaration),
        jsdoc_tags: extract_jsdoc_tags(class_declaration),
        raw_comment: extract_raw_jsdoc(class_declaration),
        aliases: None,
        source: None,
    }
}

fn extract_class_inheritance(declaration: P<Node>) -> Option<String> {
    let clauses = match declaration.kind() {
        Kind::ClassDeclaration => declaration.as_class_declaration().heritage_clauses(),
        Kind::ClassExpression => declaration.as_class_expression().heritage_clauses(),
        _ => None,
    }?;

    for &clause in clauses.nodes() {
        let hc = clause.as_heritage_clause();
        if hc.token() == Kind::ExtendsKeyword
            && let Some(&base_class) = hc.types().nodes().first()
        {
            return Some(node_text(base_class));
        }
    }
    None
}

/// Formats pipe template usage syntax `{{ value_expression | pipeName[:arg1[:arg2]] }}`.
pub fn extract_pipe_syntax(pipe_name: Option<&str>, class_declaration: P<Node>) -> String {
    let name = pipe_name.unwrap_or("");
    let transform_method = class_declaration
        .members()
        .iter()
        .copied()
        .find(|&m| {
            is_method_declaration(m)
                && m.name()
                    .is_some_and(|n| is_identifier(n) && n.text() == "transform")
        });

    let param_names: Vec<String> = transform_method.map_or_else(Vec::new, |m| {
        m.parameters()
            .iter()
            .skip(1)
            .map(|&p| node_text(p.as_parameter_declaration().name()))
            .collect()
    });

    let suffix = if param_names.is_empty() {
        String::new()
    } else {
        format!(":{}", param_names.join(":"))
    };
    format!("{{{{ value_expression | {name}{suffix} }}}}")
}

/// Extracts attribute selector names from a directive/component CSS selector string.
///
/// Examples:
/// - `"[ngTabs]"` => `["ngTabs"]`
/// - `"input[ngComboboxInput]"` => `["ngComboboxInput"]`
/// - `"[attr1],[attr2]"` => `["attr1", "attr2"]`
/// - `".my-class"` / `"app-root"` => `[]`
pub fn extract_aliases_from_selector(selector: &str) -> Vec<String> {
    if selector.is_empty() {
        return Vec::new();
    }

    let mut aliases = Vec::new();
    let bytes = selector.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        if bytes[i] == b'[' {
            let start = i + 1;
            let mut close = start;
            while close < bytes.len() && bytes[close] != b']' {
                close += 1;
            }
            if close < bytes.len() {
                let inside = &selector[start..close];
                let attr_part = inside.split('=').next().unwrap_or("").trim();
                if !attr_part.is_empty() {
                    aliases.push(attr_part.to_owned());
                }
                i = close + 1;
                continue;
            }
        }
        i += 1;
    }

    aliases
}

// ============================================================================
// Reflection Fallback for Unanalyzed `.ts` Angular Classes
// ============================================================================

fn is_angular_core_decorator(dec: &Decorator, expected: &str) -> bool {
    if let Some(imp) = &dec.import {
        imp.from == "@angular/core" && imp.name == expected
    } else {
        false
    }
}

fn inspect_class_decorators_fallback(
    host: &TypeScriptReflectionHost<'_>,
    cls_decl: &ClassDeclaration,
) -> ResolvedAngularClassMeta {
    let Some(decs) = host.get_decorators_of_declaration(cls_decl.node) else {
        return ResolvedAngularClassMeta::Undecorated;
    };

    for dec in &decs {
        if is_angular_core_decorator(dec, "Component")
            || is_angular_core_decorator(dec, "Directive")
        {
            let is_component = is_angular_core_decorator(dec, "Component");
            return ResolvedAngularClassMeta::SyntacticDirective(extract_syntactic_directive_info(
                host,
                cls_decl,
                dec,
                is_component,
            ));
        }
        if is_angular_core_decorator(dec, "Pipe") {
            return ResolvedAngularClassMeta::SyntacticPipe(extract_syntactic_pipe_info(dec));
        }
        if is_angular_core_decorator(dec, "NgModule") {
            return ResolvedAngularClassMeta::NgModule;
        }
    }

    ResolvedAngularClassMeta::Undecorated
}

fn extract_syntactic_pipe_info(dec: &Decorator) -> SyntacticPipeInfo {
    let mut name = None;
    let mut is_standalone = true;
    let mut is_pure = true;

    if let Some(args) = &dec.args
        && let Some(&first_arg) = args.first()
        && is_object_literal_expression(first_arg)
    {
        let props = reflect_object_literal(first_arg);
        if let Some(&n) = props.get("name")
            && is_string_literal_like(n)
        {
            name = Some(n.text().to_owned());
        }
        if let Some(&st) = props.get("standalone")
            && is_boolean_literal(st)
        {
            is_standalone = st.kind() == Kind::TrueKeyword;
        }
        if let Some(&p) = props.get("pure")
            && is_boolean_literal(p)
        {
            is_pure = p.kind() == Kind::TrueKeyword;
        }
    }

    SyntacticPipeInfo {
        name,
        is_standalone,
        is_pure,
    }
}

fn extract_syntactic_directive_info(
    host: &TypeScriptReflectionHost<'_>,
    cls_decl: &ClassDeclaration,
    dec: &Decorator,
    is_component: bool,
) -> SyntacticDirectiveInfo {
    let mut selector = String::new();
    let mut is_standalone = true;
    let mut export_as = Vec::new();
    let mut inputs: IndexMap<String, SyntacticInputInfo> = IndexMap::new();
    let mut outputs: IndexMap<String, String> = IndexMap::new();

    if let Some(args) = &dec.args
        && let Some(&first_arg) = args.first()
        && is_object_literal_expression(first_arg)
    {
        let props = reflect_object_literal(first_arg);
        if let Some(&sel) = props.get("selector")
            && is_string_literal_like(sel)
        {
            sel.text().clone_into(&mut selector);
        }
        if let Some(&st) = props.get("standalone")
            && is_boolean_literal(st)
        {
            is_standalone = st.kind() == Kind::TrueKeyword;
        }
        if let Some(&ea) = props.get("exportAs")
            && is_string_literal_like(ea)
        {
            export_as = ea
                .text()
                .split(',')
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect();
        }
        if let Some(&in_arr) = props.get("inputs")
            && is_array_literal_expression(in_arr)
        {
            for &el in in_arr.as_array_literal_expression().elements.nodes() {
                if is_string_literal_like(el) {
                    let (prop, alias) = parse_colon_mapping(el.text());
                    inputs.insert(
                        prop,
                        SyntacticInputInfo {
                            binding_property_name: alias,
                            required: false,
                        },
                    );
                } else if is_object_literal_expression(el) {
                    let obj = reflect_object_literal(el);
                    if let Some(&name_node) = obj.get("name")
                        && is_string_literal_like(name_node)
                    {
                        let prop = name_node.text().to_owned();
                        let alias = obj
                            .get("alias")
                            .filter(|&&n| is_string_literal_like(n))
                            .map_or_else(|| prop.clone(), |n| n.text().to_owned());
                        let required = obj
                            .get("required")
                            .is_some_and(|&n| n.kind() == Kind::TrueKeyword);
                        inputs.insert(
                            prop,
                            SyntacticInputInfo {
                                binding_property_name: alias,
                                required,
                            },
                        );
                    }
                }
            }
        }
        if let Some(&out_arr) = props.get("outputs")
            && is_array_literal_expression(out_arr)
        {
            for &el in out_arr.as_array_literal_expression().elements.nodes() {
                if is_string_literal_like(el) {
                    let (prop, alias) = parse_colon_mapping(el.text());
                    outputs.insert(prop, alias);
                }
            }
        }
    }

    // Member `@Input()` / `@Output()` decorators and signal `input()` / `output()` / `model()` initializers!
    for member in host.get_members_of_class(cls_decl) {
        if member.is_static {
            continue;
        }
        if let Some(m_decs) = &member.decorators {
            for m_dec in m_decs {
                if is_angular_core_decorator(m_dec, "Input") {
                    let mut alias = member.name.clone();
                    let mut required = false;
                    if let Some(args) = &m_dec.args
                        && let Some(&arg0) = args.first()
                    {
                        if is_string_literal_like(arg0) {
                            arg0.text().clone_into(&mut alias);
                        } else if is_object_literal_expression(arg0) {
                            let obj = reflect_object_literal(arg0);
                            if let Some(&al) = obj.get("alias")
                                && is_string_literal_like(al)
                            {
                                al.text().clone_into(&mut alias);
                            }
                            if let Some(&req) = obj.get("required")
                                && is_boolean_literal(req)
                            {
                                required = req.kind() == Kind::TrueKeyword;
                            }
                        }
                    }
                    inputs.insert(
                        member.name.clone(),
                        SyntacticInputInfo {
                            binding_property_name: alias,
                            required,
                        },
                    );
                } else if is_angular_core_decorator(m_dec, "Output") {
                    let mut alias = member.name.clone();
                    if let Some(args) = &m_dec.args
                        && let Some(&arg0) = args.first()
                        && is_string_literal_like(arg0)
                    {
                        arg0.text().clone_into(&mut alias);
                    }
                    outputs.insert(member.name.clone(), alias);
                }
            }
        }

        // Signal initializers: `input(...)`, `input.required(...)`, `output(...)`, `model(...)`, `model.required(...)`
        if let Some(val) = member.value
            && is_call_expression(val)
            && let Some((api_name, is_required)) = resolve_signal_initializer_call(host, val)
        {
            let opts_alias = extract_signal_options_alias(val.arguments(), is_required, &api_name);
            let alias = opts_alias.unwrap_or_else(|| member.name.clone());
            match api_name.as_str() {
                "input" => {
                    inputs.insert(
                        member.name.clone(),
                        SyntacticInputInfo {
                            binding_property_name: alias,
                            required: is_required,
                        },
                    );
                }
                "output" | "outputFromObservable" => {
                    outputs.insert(member.name.clone(), alias);
                }
                "model" => {
                    inputs.insert(
                        member.name.clone(),
                        SyntacticInputInfo {
                            binding_property_name: alias.clone(),
                            required: is_required,
                        },
                    );
                    outputs.insert(member.name.clone(), format!("{alias}Change"));
                }
                _ => {}
            }
        }
    }

    SyntacticDirectiveInfo {
        is_component,
        is_standalone,
        selector,
        export_as,
        inputs,
        outputs,
    }
}

fn resolve_signal_initializer_call(
    host: &TypeScriptReflectionHost<'_>,
    call: P<Node>,
) -> Option<(String, bool)> {
    let callee = call.expression()?;
    if is_identifier(callee) {
        let imp = host.get_import_of_identifier(callee)?;
        if (imp.from == "@angular/core" || imp.from == "@angular/core/rxjs-interop")
            && matches!(
                imp.name.as_str(),
                "input" | "output" | "model" | "outputFromObservable"
            )
        {
            return Some((imp.name, false));
        }
    } else if is_property_access_expression(callee) {
        let pa = callee.as_property_access_expression();
        let right = pa.name();
        let left = pa.expression();
        if right.text() == "required" && is_identifier(left) {
            let imp = host.get_import_of_identifier(left)?;
            if imp.from == "@angular/core" && matches!(imp.name.as_str(), "input" | "model") {
                return Some((imp.name, true));
            }
        } else if is_identifier(right)
            && let Some(imp) = host.get_import_of_identifier(right)
            && (imp.from == "@angular/core" || imp.from == "@angular/core/rxjs-interop")
            && matches!(
                imp.name.as_str(),
                "input" | "output" | "model" | "outputFromObservable"
            )
        {
            return Some((imp.name, false));
        }
    }
    None
}

fn extract_signal_options_alias(
    args: &[P<Node>],
    is_required: bool,
    api_name: &str,
) -> Option<String> {
    let opts_node = match (api_name, is_required) {
        ("output", _) | (_, true) => args.first().copied(),
        _ => args.get(1).copied(),
    }?;
    if !is_object_literal_expression(opts_node) {
        return None;
    }
    let obj = reflect_object_literal(opts_node);
    let &alias_node = obj.get("alias")?;
    is_string_literal_like(alias_node).then(|| alias_node.text().to_owned())
}

fn parse_colon_mapping(raw: &str) -> (String, String) {
    if let Some((left, right)) = raw.split_once(':') {
        (left.trim().to_owned(), right.trim().to_owned())
    } else {
        let trimmed = raw.trim().to_owned();
        (trimmed.clone(), trimmed)
    }
}

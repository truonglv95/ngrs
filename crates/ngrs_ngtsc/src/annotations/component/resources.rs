//! Component template & stylesheet extraction, resolution, preloading, and parsing.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/component/src/resources.ts`.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use indexmap::{IndexMap, IndexSet};
use ngrs_compiler::ml_parser::lexer::LexerRange;
use ngrs_compiler::render3::r3_ast as t;
use ngrs_compiler::render3::view::api::R3ComponentTemplateMetadata;
use ngrs_compiler::render3::view::template::{
    ParseTemplateOptions, ParsedTemplate, parse_template,
};
use ngrs_compiler::resource_loader::ResourceLoader as CompilerResourceLoader;
use ngrs_compiler::util::{ParseError, ParseErrorLevel, ParseSourceFile, ParseSourceSpan};
use tsrs_ast::{
    Node, NodeFactory, SourceFileParseOptions, TokenFlags, get_source_file_of_node,
    is_array_literal_expression, is_no_substitution_template_literal, is_spread_element,
    is_string_literal, is_string_literal_like,
};
use tsrs_core::tspath::{get_directory_path, normalize_slashes, resolve_path};
use tsrs_core::{P, ScriptKind, TextRange};
use tsrs_parser::parse_source_file;

use super::super::ng_module::handler::{CompilationMode, create_value_has_wrong_type_error};
use crate::diagnostics::{
    ErrorCode, FatalDiagnosticError, NgDiagnostic, NgDiagnosticCategory, NgDiagnosticMessageText,
    NgRelatedInformation,
};
use crate::file_system::{AbsoluteFsPath, absolute_from};
use crate::metadata::{DirectiveResources, Resource, ResourceRegistry};
use crate::partial_evaluator::{
    DependencyTracker, PartialEvaluator, ResolvedValue, unwrap_expression,
};
use crate::reflection::{ClassDeclaration, DeclarationNode, Decorator, ReflectionHost};
use crate::resource::{
    AdapterResourceLoader, ComponentResourceType, ResourceHost, ResourceLoaderContext,
};
use crate::util::typescript::{
    get_source_file, line_and_character_of_position, node_start, node_start_and_width,
};

/// Abstraction over resource resolution, preloading, preprocessing, and synchronous loading for
/// component templates and stylesheets.
///
/// Mirrors `ResourceLoader` in `@angular/compiler-cli/src/ngtsc/annotations/common/src/api.ts` and
/// bridges seamlessly to both [`AdapterResourceLoader`] and
/// [`ngrs_compiler::resource_loader::ResourceLoader`].
pub trait ComponentResourceLoader {
    fn can_preload(&self) -> bool {
        false
    }

    fn can_preprocess(&self) -> bool {
        false
    }

    fn resolve(&self, file: &str, base_path: &str) -> Result<String, String>;

    fn preload(
        &self,
        _resolved_url: &str,
        _context: &ResourceLoaderContext,
    ) -> Result<bool, String> {
        Ok(false)
    }

    fn preprocess_inline(
        &self,
        data: &str,
        _context: &ResourceLoaderContext,
    ) -> Result<String, String> {
        Ok(data.to_owned())
    }

    fn load(&self, resolved_url: &str) -> Result<String, String>;

    fn load_ephemeral(&self, resolved_url: &str) -> Result<String, String> {
        self.load(resolved_url)
    }

    fn resolve_and_load(&self, file: &str, base_path: &str) -> Result<(String, String), String> {
        let resolved = self.resolve(file, base_path)?;
        let content = self.load(&resolved)?;
        Ok((resolved, content))
    }

    fn resolve_and_load_ephemeral(
        &self,
        file: &str,
        base_path: &str,
    ) -> Result<(String, String), String> {
        self.resolve_and_load(file, base_path)
    }

    fn invalidate(&self) {}
}

/// Wrapper routing [`ComponentResourceLoader::load`] and [`ComponentResourceLoader::resolve_and_load`]
/// through [`ComponentResourceLoader::load_ephemeral`] and
/// [`ComponentResourceLoader::resolve_and_load_ephemeral`] for lock-free parallel one-shot loads.
pub struct EphemeralResourceLoader<L>(pub L);

impl<L: ComponentResourceLoader> ComponentResourceLoader for EphemeralResourceLoader<L> {
    fn can_preload(&self) -> bool {
        self.0.can_preload()
    }
    fn can_preprocess(&self) -> bool {
        self.0.can_preprocess()
    }
    fn resolve(&self, file: &str, base_path: &str) -> Result<String, String> {
        self.0.resolve(file, base_path)
    }
    fn preload(&self, resolved_url: &str, context: &ResourceLoaderContext) -> Result<bool, String> {
        self.0.preload(resolved_url, context)
    }
    fn preprocess_inline(
        &self,
        data: &str,
        context: &ResourceLoaderContext,
    ) -> Result<String, String> {
        self.0.preprocess_inline(data, context)
    }
    fn load(&self, resolved_url: &str) -> Result<String, String> {
        self.0.load_ephemeral(resolved_url)
    }
    fn load_ephemeral(&self, resolved_url: &str) -> Result<String, String> {
        self.0.load_ephemeral(resolved_url)
    }
    fn resolve_and_load(&self, file: &str, base_path: &str) -> Result<(String, String), String> {
        self.0.resolve_and_load_ephemeral(file, base_path)
    }
    fn resolve_and_load_ephemeral(
        &self,
        file: &str,
        base_path: &str,
    ) -> Result<(String, String), String> {
        self.0.resolve_and_load_ephemeral(file, base_path)
    }
    fn invalidate(&self) {
        self.0.invalidate();
    }
}

impl<T: ComponentResourceLoader + ?Sized> ComponentResourceLoader for &T {
    fn can_preload(&self) -> bool {
        (**self).can_preload()
    }
    fn can_preprocess(&self) -> bool {
        (**self).can_preprocess()
    }
    fn resolve(&self, file: &str, base_path: &str) -> Result<String, String> {
        (**self).resolve(file, base_path)
    }
    fn preload(&self, resolved_url: &str, context: &ResourceLoaderContext) -> Result<bool, String> {
        (**self).preload(resolved_url, context)
    }
    fn preprocess_inline(
        &self,
        data: &str,
        context: &ResourceLoaderContext,
    ) -> Result<String, String> {
        (**self).preprocess_inline(data, context)
    }
    fn load(&self, resolved_url: &str) -> Result<String, String> {
        (**self).load(resolved_url)
    }
    fn load_ephemeral(&self, resolved_url: &str) -> Result<String, String> {
        (**self).load_ephemeral(resolved_url)
    }
    fn resolve_and_load(&self, file: &str, base_path: &str) -> Result<(String, String), String> {
        (**self).resolve_and_load(file, base_path)
    }
    fn resolve_and_load_ephemeral(
        &self,
        file: &str,
        base_path: &str,
    ) -> Result<(String, String), String> {
        (**self).resolve_and_load_ephemeral(file, base_path)
    }
    fn invalidate(&self) {
        (**self).invalidate();
    }
}

impl<T: ComponentResourceLoader + ?Sized> ComponentResourceLoader for Box<T> {
    fn can_preload(&self) -> bool {
        (**self).can_preload()
    }
    fn can_preprocess(&self) -> bool {
        (**self).can_preprocess()
    }
    fn resolve(&self, file: &str, base_path: &str) -> Result<String, String> {
        (**self).resolve(file, base_path)
    }
    fn preload(&self, resolved_url: &str, context: &ResourceLoaderContext) -> Result<bool, String> {
        (**self).preload(resolved_url, context)
    }
    fn preprocess_inline(
        &self,
        data: &str,
        context: &ResourceLoaderContext,
    ) -> Result<String, String> {
        (**self).preprocess_inline(data, context)
    }
    fn load(&self, resolved_url: &str) -> Result<String, String> {
        (**self).load(resolved_url)
    }
    fn load_ephemeral(&self, resolved_url: &str) -> Result<String, String> {
        (**self).load_ephemeral(resolved_url)
    }
    fn resolve_and_load(&self, file: &str, base_path: &str) -> Result<(String, String), String> {
        (**self).resolve_and_load(file, base_path)
    }
    fn resolve_and_load_ephemeral(
        &self,
        file: &str,
        base_path: &str,
    ) -> Result<(String, String), String> {
        (**self).resolve_and_load_ephemeral(file, base_path)
    }
    fn invalidate(&self) {
        (**self).invalidate();
    }
}

impl<T: ComponentResourceLoader + ?Sized> ComponentResourceLoader for Rc<T> {
    fn can_preload(&self) -> bool {
        (**self).can_preload()
    }
    fn can_preprocess(&self) -> bool {
        (**self).can_preprocess()
    }
    fn resolve(&self, file: &str, base_path: &str) -> Result<String, String> {
        (**self).resolve(file, base_path)
    }
    fn preload(&self, resolved_url: &str, context: &ResourceLoaderContext) -> Result<bool, String> {
        (**self).preload(resolved_url, context)
    }
    fn preprocess_inline(
        &self,
        data: &str,
        context: &ResourceLoaderContext,
    ) -> Result<String, String> {
        (**self).preprocess_inline(data, context)
    }
    fn load(&self, resolved_url: &str) -> Result<String, String> {
        (**self).load(resolved_url)
    }
    fn load_ephemeral(&self, resolved_url: &str) -> Result<String, String> {
        (**self).load_ephemeral(resolved_url)
    }
    fn resolve_and_load(&self, file: &str, base_path: &str) -> Result<(String, String), String> {
        (**self).resolve_and_load(file, base_path)
    }
    fn resolve_and_load_ephemeral(
        &self,
        file: &str,
        base_path: &str,
    ) -> Result<(String, String), String> {
        (**self).resolve_and_load_ephemeral(file, base_path)
    }
    fn invalidate(&self) {
        (**self).invalidate();
    }
}

impl<T: ComponentResourceLoader + ?Sized> ComponentResourceLoader for Arc<T> {
    fn can_preload(&self) -> bool {
        (**self).can_preload()
    }
    fn can_preprocess(&self) -> bool {
        (**self).can_preprocess()
    }
    fn resolve(&self, file: &str, base_path: &str) -> Result<String, String> {
        (**self).resolve(file, base_path)
    }
    fn preload(&self, resolved_url: &str, context: &ResourceLoaderContext) -> Result<bool, String> {
        (**self).preload(resolved_url, context)
    }
    fn preprocess_inline(
        &self,
        data: &str,
        context: &ResourceLoaderContext,
    ) -> Result<String, String> {
        (**self).preprocess_inline(data, context)
    }
    fn load(&self, resolved_url: &str) -> Result<String, String> {
        (**self).load(resolved_url)
    }
    fn load_ephemeral(&self, resolved_url: &str) -> Result<String, String> {
        (**self).load_ephemeral(resolved_url)
    }
    fn resolve_and_load(&self, file: &str, base_path: &str) -> Result<(String, String), String> {
        (**self).resolve_and_load(file, base_path)
    }
    fn resolve_and_load_ephemeral(
        &self,
        file: &str,
        base_path: &str,
    ) -> Result<(String, String), String> {
        (**self).resolve_and_load_ephemeral(file, base_path)
    }
    fn invalidate(&self) {
        (**self).invalidate();
    }
}

impl<H: ResourceHost> ComponentResourceLoader for AdapterResourceLoader<H> {
    fn can_preload(&self) -> bool {
        Self::can_preload(self)
    }

    fn can_preprocess(&self) -> bool {
        Self::can_preprocess(self)
    }

    fn resolve(&self, file: &str, base_path: &str) -> Result<String, String> {
        Self::resolve(self, file, base_path).map_err(|e| e.to_string())
    }

    fn resolve_and_load(&self, file: &str, base_path: &str) -> Result<(String, String), String> {
        Self::resolve_and_load(self, file, base_path).map_err(|e| e.to_string())
    }

    fn resolve_and_load_ephemeral(
        &self,
        file: &str,
        base_path: &str,
    ) -> Result<(String, String), String> {
        Self::resolve_and_load_ephemeral(self, file, base_path).map_err(|e| e.to_string())
    }

    fn preload(&self, resolved_url: &str, context: &ResourceLoaderContext) -> Result<bool, String> {
        Self::preload(self, resolved_url, context).map_err(|e| e.to_string())
    }

    fn preprocess_inline(
        &self,
        data: &str,
        context: &ResourceLoaderContext,
    ) -> Result<String, String> {
        Self::preprocess_inline(self, data, context).map_err(|e| e.to_string())
    }

    fn load(&self, resolved_url: &str) -> Result<String, String> {
        Self::load(self, resolved_url).map_err(|e| e.to_string())
    }

    fn load_ephemeral(&self, resolved_url: &str) -> Result<String, String> {
        Self::load_ephemeral(self, resolved_url).map_err(|e| e.to_string())
    }

    fn invalidate(&self) {
        Self::invalidate(self);
    }
}

/// Adapter wrapping any [`ngrs_compiler::resource_loader::ResourceLoader`] as a
/// [`ComponentResourceLoader`] using POSIX relative URL resolution.
#[derive(Debug, Clone)]
pub struct CompilerResourceLoaderAdapter<L>(pub L);

impl<L: CompilerResourceLoader> ComponentResourceLoader for CompilerResourceLoaderAdapter<L> {
    fn resolve(&self, file: &str, base_path: &str) -> Result<String, String> {
        let normalized = normalize_slashes(file);
        if normalized.starts_with('/') {
            return Ok(normalized);
        }
        let dir = get_directory_path(&normalize_slashes(base_path));
        Ok(resolve_path(&dir, &[&normalized]))
    }

    fn load(&self, resolved_url: &str) -> Result<String, String> {
        self.0.get(resolved_url).map_err(|e| e.to_string())
    }
}

/// Origin of a component resource for diagnostic reporting.
///
/// Mirrors `ResourceTypeForDiagnostics` in `resources.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResourceTypeForDiagnostics {
    Template,
    StylesheetFromTemplate,
    StylesheetFromDecorator,
}

/// Extracted `styleUrl` / `styleUrls` entry paired with its AST expression and diagnostic origin.
///
/// Mirrors `StyleUrlMeta` in `resources.ts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StyleUrlMeta {
    pub url: String,
    pub expression: P<Node>,
    pub source: ResourceTypeForDiagnostics,
}

/// Source mapping linking a parsed template back to its TypeScript expression or external HTML file.
///
/// Mirrors `SourceMapping` in `@angular/compiler-cli/src/ngtsc/typecheck/api/api.ts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceMapping {
    Direct {
        node: P<Node>,
    },
    Indirect {
        component_class: ClassDeclaration,
        node: P<Node>,
        template: Arc<str>,
    },
    External {
        component_class: ClassDeclaration,
        node: P<Node>,
        template: Arc<str>,
        template_url: String,
    },
}

impl SourceMapping {
    /// Returns the AST expression node associated with this mapping (`template` or `templateUrl`).
    pub const fn node(&self) -> P<Node> {
        match self {
            Self::Direct { node } | Self::Indirect { node, .. } | Self::External { node, .. } => {
                *node
            }
        }
    }
}

/// Secondary span entry passed to [`make_template_diagnostic`].
#[derive(Debug, Clone)]
pub struct TemplateRelatedMessage {
    pub text: String,
    pub start: u32,
    pub end: u32,
    pub source_file: Option<P<tsrs_ast::SourceFile>>,
}

/// Constructs an [`NgDiagnostic`] for a [`ParseSourceSpan`] inside a component template.
///
/// Mirrors `makeTemplateDiagnostic` in
/// `@angular/compiler-cli/src/ngtsc/typecheck/diagnostics/src/diagnostic.ts`.
pub fn make_template_diagnostic(
    mapping: &SourceMapping,
    span: &ParseSourceSpan,
    category: NgDiagnosticCategory,
    code: i32,
    message_text: impl Into<NgDiagnosticMessageText>,
    related_messages: &[TemplateRelatedMessage],
) -> NgDiagnostic {
    match mapping {
        SourceMapping::Direct { node } => {
            let sf = get_source_file(*node);
            let related_information: Vec<NgRelatedInformation> = related_messages
                .iter()
                .map(|rm| {
                    let file = rm.source_file.or(sf);
                    NgRelatedInformation {
                        category: NgDiagnosticCategory::Message,
                        code: 0,
                        file,
                        file_name: file.map(|f| f.file_name().to_owned()),
                        start: rm.start,
                        length: rm.end.saturating_sub(rm.start),
                        message_text: rm.text.clone(),
                    }
                })
                .collect();

            NgDiagnostic {
                category,
                code,
                file: sf,
                file_name: sf.map(|f| f.file_name().to_owned()),
                start: Some(span.start.offset as u32),
                length: Some((span.end.offset.saturating_sub(span.start.offset)) as u32),
                message_text: message_text.into(),
                related_information,
                source: "ngtsc",
                reports_unnecessary: false,
                reports_deprecated: false,
            }
        }
        SourceMapping::Indirect {
            component_class,
            node,
            template,
        } => {
            let comp_sf = get_source_file(component_class.node);
            let comp_file_name = comp_sf.as_ref().map_or("", |f| f.file_name());
            let synthetic_name = format!(
                "{comp_file_name} ({} template)",
                component_class.name
            );
            build_external_or_indirect_template_diagnostic(
                &synthetic_name,
                template,
                comp_sf,
                *node,
                span,
                category,
                code,
                message_text.into(),
                related_messages,
            )
        }
        SourceMapping::External {
            component_class,
            node,
            template,
            template_url,
        } => {
            let comp_sf = get_source_file(component_class.node);
            build_external_or_indirect_template_diagnostic(
                template_url,
                template,
                comp_sf,
                *node,
                span,
                category,
                code,
                message_text.into(),
                related_messages,
            )
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_external_or_indirect_template_diagnostic(
    file_name: &str,
    template_text: &str,
    component_sf: Option<P<tsrs_ast::SourceFile>>,
    mapping_node: P<Node>,
    span: &ParseSourceSpan,
    category: NgDiagnosticCategory,
    code: i32,
    message_text: NgDiagnosticMessageText,
    related_messages: &[TemplateRelatedMessage],
) -> NgDiagnostic {
    let parsed_sf = parse_source_file(
        SourceFileParseOptions {
            file_name: file_name.to_owned(),
            path: tsrs_core::tspath::Path::new(file_name),
            ..Default::default()
        },
        template_text,
        ScriptKind::JS,
    );

    let mut related_information: Vec<NgRelatedInformation> = related_messages
        .iter()
        .map(|rm| {
            let file = rm.source_file.unwrap_or(parsed_sf);
            NgRelatedInformation {
                category: NgDiagnosticCategory::Message,
                code: 0,
                file: Some(file),
                file_name: Some(file.file_name().to_owned()),
                start: rm.start,
                length: rm.end.saturating_sub(rm.start),
                message_text: rm.text.clone(),
            }
        })
        .collect();

    if let Some(comp_sf) = component_sf
        && let Some((start, width)) = node_start_and_width(mapping_node, Some(comp_sf))
    {
        related_information.push(NgRelatedInformation {
            category: NgDiagnosticCategory::Message,
            code: 0,
            file: Some(comp_sf),
            file_name: Some(comp_sf.file_name().to_owned()),
            start,
            length: width,
            message_text: "Error occurs in the template of component.".to_owned(),
        });
    }

    NgDiagnostic {
        category,
        code,
        file: Some(parsed_sf),
        file_name: Some(file_name.to_owned()),
        start: Some(span.start.offset as u32),
        length: Some((span.end.offset.saturating_sub(span.start.offset)) as u32),
        message_text,
        related_information,
        source: "ngtsc",
        reports_unnecessary: false,
        reports_deprecated: false,
    }
}

/// Converts template [`ParseError`]s into [`NgDiagnostic`]s (`ErrorCode::TemplateParseError`).
pub fn get_template_diagnostics(
    errors: &[ParseError],
    source_mapping: &SourceMapping,
) -> Vec<NgDiagnostic> {
    let code = crate::diagnostics::ng_error_code(ErrorCode::TemplateParseError);
    errors
        .iter()
        .map(|err| {
            let category = match err.level {
                ParseErrorLevel::Error => NgDiagnosticCategory::Error,
                ParseErrorLevel::Warning => NgDiagnosticCategory::Warning,
            };
            make_template_diagnostic(source_mapping, &err.span, category, code, err.msg.clone(), &[])
        })
        .collect()
}

/// Common fields shared by [`InlineTemplateDeclaration`] and [`ExternalTemplateDeclaration`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommonTemplateDeclaration {
    pub preserve_whitespaces: bool,
    pub template_url: String,
    pub resolved_template_url: String,
}

/// Inline `@Component({ template: ... })` declaration metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InlineTemplateDeclaration {
    pub common: CommonTemplateDeclaration,
    pub expression: P<Node>,
}

/// External `@Component({ templateUrl: ... })` declaration metadata.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalTemplateDeclaration {
    pub common: CommonTemplateDeclaration,
    pub template_url_expression: P<Node>,
}

/// Template declaration extracted from `@Component`.
///
/// Mirrors `TemplateDeclaration` in `resources.ts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TemplateDeclaration {
    Inline(InlineTemplateDeclaration),
    External(ExternalTemplateDeclaration),
}

impl TemplateDeclaration {
    #[inline]
    pub const fn is_inline(&self) -> bool {
        matches!(self, Self::Inline(_))
    }

    #[inline]
    pub const fn common(&self) -> &CommonTemplateDeclaration {
        match self {
            Self::Inline(i) => &i.common,
            Self::External(e) => &e.common,
        }
    }

    #[inline]
    pub const fn preserve_whitespaces(&self) -> bool {
        self.common().preserve_whitespaces
    }

    #[inline]
    pub fn resolved_template_url(&self) -> &str {
        &self.common().resolved_template_url
    }
}

/// Returns the AST expression node to anchor diagnostics for `declaration`.
///
/// Mirrors `getTemplateDeclarationNodeForError` in `resources.ts`.
#[inline]
pub const fn get_template_declaration_node_for_error(declaration: &TemplateDeclaration) -> P<Node> {
    match declaration {
        TemplateDeclaration::Inline(i) => i.expression,
        TemplateDeclaration::External(e) => e.template_url_expression,
    }
}

/// Options controlling [`extract_template`] and [`parse_extracted_template`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExtractTemplateOptions {
    pub use_poisoned_data: bool,
    pub enable_i18n_legacy_message_id_format: bool,
    pub i18n_normalize_line_endings_in_icus: bool,
    pub enable_block_syntax: bool,
    pub enable_let_syntax: bool,
    pub preserve_significant_whitespace: Option<bool>,
    pub enable_css_var_namespacing: bool,
}

impl Default for ExtractTemplateOptions {
    fn default() -> Self {
        Self {
            use_poisoned_data: false,
            enable_i18n_legacy_message_id_format: true,
            i18n_normalize_line_endings_in_icus: false,
            enable_block_syntax: true,
            enable_let_syntax: true,
            preserve_significant_whitespace: Some(true),
            enable_css_var_namespacing: false,
        }
    }
}

/// Parsed component template paired with diagnostic-preserving `diag_nodes` and [`ParseSourceFile`].
///
/// Mirrors `ParsedComponentTemplate` in `resources.ts`.
#[derive(Debug, Clone)]
pub struct ParsedComponentTemplate {
    pub parsed: ParsedTemplate,
    pub nodes_arc: Arc<[t::Node]>,
    pub diag_nodes: Arc<[t::Node]>,
    pub file: Arc<ParseSourceFile>,
}

/// Full parsed template including raw `content`, [`SourceMapping`], and [`TemplateDeclaration`].
///
/// Mirrors `ParsedTemplateWithSource` in `resources.ts`.
#[derive(Debug, Clone)]
pub struct ParsedTemplateWithSource {
    pub parsed: ParsedTemplate,
    pub nodes_arc: Arc<[t::Node]>,
    pub diag_nodes: Arc<[t::Node]>,
    pub file: Arc<ParseSourceFile>,
    pub content: Arc<str>,
    pub source_mapping: SourceMapping,
    pub declaration: TemplateDeclaration,
}

impl ParsedTemplateWithSource {
    #[inline]
    pub fn nodes(&self) -> &[t::Node] {
        &self.nodes_arc
    }

    #[inline]
    pub fn errors(&self) -> Option<&[ParseError]> {
        self.parsed.errors.as_deref()
    }

    #[inline]
    pub fn styles(&self) -> &[String] {
        &self.parsed.styles
    }

    #[inline]
    pub fn style_urls(&self) -> &[String] {
        &self.parsed.style_urls
    }

    #[inline]
    pub fn ng_content_selectors(&self) -> &[String] {
        &self.parsed.ng_content_selectors
    }

    #[inline]
    pub fn preserve_whitespaces(&self) -> Option<bool> {
        self.parsed.preserve_whitespaces
    }

    /// Projects this parsed template into [`R3ComponentTemplateMetadata`].
    pub fn to_r3_template_metadata(&self) -> R3ComponentTemplateMetadata {
        R3ComponentTemplateMetadata {
            nodes: Arc::clone(&self.nodes_arc),
            ng_content_selectors: self.parsed.ng_content_selectors.clone(),
            preserve_whitespaces: self.parsed.preserve_whitespaces,
        }
    }
}

fn untrim_span_start(span: &ngrs_compiler::util::ParseSourceSpan) -> Option<ngrs_compiler::util::ParseSourceSpan> {
    if span.start != span.full_start {
        Some(ngrs_compiler::util::ParseSourceSpan::with_full_start(
            span.full_start.clone(),
            span.end.clone(),
            span.full_start.clone(),
            span.details.clone(),
        ))
    } else {
        None
    }
}

fn untrim_r3_slice(
    nodes: &[t::Node],
    source_str: &str,
    binding_parser: &mut Option<ngrs_compiler::template_parser::binding_parser::BindingParser<'static>>,
) -> Option<Vec<t::Node>> {
    let mut out: Option<Vec<t::Node>> = None;
    for (idx, node) in nodes.iter().enumerate() {
        if let Some(replaced) = untrim_r3_node(node, source_str, binding_parser) {
            let vec = out.get_or_insert_with(|| {
                let mut v = Vec::with_capacity(nodes.len());
                v.extend_from_slice(&nodes[..idx]);
                v
            });
            vec.push(replaced);
        } else if let Some(vec) = &mut out {
            vec.push(node.clone());
        }
    }
    out
}

fn untrim_r3_node(
    node: &t::Node,
    source_str: &str,
    binding_parser: &mut Option<ngrs_compiler::template_parser::binding_parser::BindingParser<'static>>,
) -> Option<t::Node> {
    match node {
        t::Node::Text(_) => None,
        t::Node::BoundText(bt) => {
            let new_span_opt = untrim_span_start(&bt.source_span);
            let full_span_ref = new_span_opt.as_ref().unwrap_or(&bt.source_span);
            let start_off = full_span_ref.full_start.offset;
            let trimmed_start = bt.source_span.start.offset.clamp(start_off, full_span_ref.end.offset);
            let end_off = full_span_ref.end.offset;
            if start_off <= end_off
                && end_off <= source_str.len()
                && source_str.is_char_boundary(start_off)
                && source_str.is_char_boundary(trimmed_start)
                && source_str.is_char_boundary(end_off)
            {
                let trimmed_slice = &source_str[trimmed_start..end_off];
                let exprs_unchanged = match (trimmed_slice.rfind("}}"), bt.value.source.as_deref())
                {
                    (Some(last_close), Some(existing_src)) => {
                        existing_src.starts_with(&trimmed_slice[..last_close + 2])
                    }
                    (_, Some(existing_src)) => existing_src == trimmed_slice,
                    _ => false,
                };
                if !exprs_unchanged {
                    let raw_slice = &source_str[start_off..end_off];
                    let bp = binding_parser.get_or_insert_with(
                        ngrs_compiler::render3::view::template::make_binding_parser,
                    );
                    if let Some(val) = bp.parse_interpolation(raw_slice, full_span_ref, None) {
                        let mut cloned = bt.clone();
                        if let Some(sp) = new_span_opt {
                            cloned.source_span = sp;
                        }
                        cloned.value = val;
                        return Some(t::Node::BoundText(cloned));
                    }
                }
            }
            None
        }
        t::Node::Element(el) => {
            untrim_r3_slice(&el.children, source_str, binding_parser).map(|new_children| {
                let mut cloned = el.clone();
                cloned.children = new_children;
                t::Node::Element(cloned)
            })
        }
        t::Node::Template(tpl) => {
            untrim_r3_slice(&tpl.children, source_str, binding_parser).map(|new_children| {
                let mut cloned = tpl.clone();
                cloned.children = new_children;
                t::Node::Template(cloned)
            })
        }
        t::Node::Content(c) => {
            untrim_r3_slice(&c.children, source_str, binding_parser).map(|new_children| {
                let mut cloned = c.clone();
                cloned.children = new_children;
                t::Node::Content(cloned)
            })
        }
        t::Node::ContentBlock(cb) => {
            untrim_r3_slice(&cb.children, source_str, binding_parser).map(|new_children| {
                let mut cloned = cb.clone();
                cloned.children = new_children;
                t::Node::ContentBlock(cloned)
            })
        }
        t::Node::IfBlock(ib) => {
            let mut new_branches: Option<Vec<t::IfBlockBranch>> = None;
            for (idx, br) in ib.branches.iter().enumerate() {
                if let Some(ch) = untrim_r3_slice(&br.children, source_str, binding_parser) {
                    let mut b = br.clone();
                    b.children = ch;
                    let vec = new_branches.get_or_insert_with(|| ib.branches[..idx].to_vec());
                    vec.push(b);
                } else if let Some(vec) = &mut new_branches {
                    vec.push(br.clone());
                }
            }
            new_branches.map(|branches| {
                let mut cloned = ib.clone();
                cloned.branches = branches;
                t::Node::IfBlock(cloned)
            })
        }
        t::Node::ForLoopBlock(fl) => {
            let new_ch = untrim_r3_slice(&fl.children, source_str, binding_parser);
            let new_empty = fl.empty.as_ref().and_then(|e| {
                untrim_r3_slice(&e.children, source_str, binding_parser).map(|ch| {
                    let mut ec = e.clone();
                    ec.children = ch;
                    ec
                })
            });
            if new_ch.is_some() || new_empty.is_some() {
                let mut cloned = fl.clone();
                if let Some(ch) = new_ch {
                    cloned.children = ch;
                }
                if let Some(emp) = new_empty {
                    cloned.empty = Some(emp);
                }
                Some(t::Node::ForLoopBlock(cloned))
            } else {
                None
            }
        }
        t::Node::SwitchBlock(sw) => {
            let mut new_groups: Option<Vec<t::SwitchBlockCaseGroup>> = None;
            for (idx, g) in sw.groups.iter().enumerate() {
                if let Some(ch) = untrim_r3_slice(&g.children, source_str, binding_parser) {
                    let mut gc = g.clone();
                    gc.children = ch;
                    let vec = new_groups.get_or_insert_with(|| sw.groups[..idx].to_vec());
                    vec.push(gc);
                } else if let Some(vec) = &mut new_groups {
                    vec.push(g.clone());
                }
            }
            new_groups.map(|groups| {
                let mut cloned = sw.clone();
                cloned.groups = groups;
                t::Node::SwitchBlock(cloned)
            })
        }
        t::Node::DeferredBlock(db) => {
            let new_ch = untrim_r3_slice(&db.children, source_str, binding_parser);
            let new_ph = db.placeholder.as_ref().and_then(|p| {
                untrim_r3_slice(&p.children, source_str, binding_parser).map(|ch| {
                    let mut pc = p.clone();
                    pc.children = ch;
                    pc
                })
            });
            let new_ld = db.loading.as_ref().and_then(|l| {
                untrim_r3_slice(&l.children, source_str, binding_parser).map(|ch| {
                    let mut lc = l.clone();
                    lc.children = ch;
                    lc
                })
            });
            let new_er = db.error.as_ref().and_then(|e| {
                untrim_r3_slice(&e.children, source_str, binding_parser).map(|ch| {
                    let mut ec = e.clone();
                    ec.children = ch;
                    ec
                })
            });
            if new_ch.is_some() || new_ph.is_some() || new_ld.is_some() || new_er.is_some() {
                let mut cloned = db.clone();
                if let Some(ch) = new_ch {
                    cloned.children = ch;
                }
                if let Some(ph) = new_ph {
                    cloned.placeholder = Some(ph);
                }
                if let Some(ld) = new_ld {
                    cloned.loading = Some(ld);
                }
                if let Some(er) = new_er {
                    cloned.error = Some(er);
                }
                Some(t::Node::DeferredBlock(cloned))
            } else {
                None
            }
        }
        t::Node::BoundaryBlock(bb) => {
            let new_ch = untrim_r3_slice(&bb.children, source_str, binding_parser);
            let mut new_ebs: Option<Vec<t::BoundaryErrorBlock>> = None;
            for (idx, eb) in bb.error_blocks.iter().enumerate() {
                if let Some(ch) = untrim_r3_slice(&eb.children, source_str, binding_parser) {
                    let mut ec = eb.clone();
                    ec.children = ch;
                    let vec = new_ebs.get_or_insert_with(|| bb.error_blocks[..idx].to_vec());
                    vec.push(ec);
                } else if let Some(vec) = &mut new_ebs {
                    vec.push(eb.clone());
                }
            }
            if new_ch.is_some() || new_ebs.is_some() {
                let mut cloned = bb.clone();
                if let Some(ch) = new_ch {
                    cloned.children = ch;
                }
                if let Some(ebs) = new_ebs {
                    cloned.error_blocks = ebs;
                }
                Some(t::Node::BoundaryBlock(cloned))
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Parses an extracted template for Render3 code emission and constructs untrimmed `diag_nodes`
/// for diagnostics (deriving `diag_nodes` directly from `parsed.nodes` in a single pass whenever
/// there are no escape sequences, `\r` line endings, `i18n` attributes, or parse errors).
///
/// Mirrors `parseExtractedTemplate` in `resources.ts`.
pub fn parse_extracted_template(
    template: &TemplateDeclaration,
    source_str: &str,
    source_parse_range: Option<LexerRange>,
    escaped_string: bool,
    source_map_url: Option<&str>,
    options: ExtractTemplateOptions,
) -> ParsedComponentTemplate {
    let i18n_normalize = escaped_string || options.i18n_normalize_line_endings_in_icus;
    let url = source_map_url.unwrap_or("");

    let primary_options = ParseTemplateOptions {
        preserve_whitespaces: Some(template.preserve_whitespaces()),
        preserve_line_endings: None,
        preserve_significant_whitespace: options.preserve_significant_whitespace,
        range: source_parse_range,
        source_file: None,
        escaped_string: Some(escaped_string),
        leading_trivia_chars: None,
        enable_i18n_legacy_message_id_format: Some(options.enable_i18n_legacy_message_id_format),
        i18n_normalize_line_endings_in_icus: Some(i18n_normalize),
        always_attempt_html_to_r3_ast_conversion: Some(options.use_poisoned_data),
        collect_comment_nodes: None,
        enable_block_syntax: Some(options.enable_block_syntax),
        enable_let_syntax: Some(options.enable_let_syntax),
        enable_css_var_namespacing: Some(options.enable_css_var_namespacing),
    };
    let mut parsed = parse_template(source_str, url, primary_options);
    let nodes_arc: Arc<[t::Node]> = Arc::from(std::mem::take(&mut parsed.nodes));

    let has_string_escapes = escaped_string && {
        let slice = match source_parse_range {
            Some(r) => source_str.get(r.start_pos..r.end_pos).unwrap_or(source_str),
            None => source_str,
        };
        slice.contains('\\')
    };

    let can_derive_diag_nodes = !has_string_escapes
        && !source_str.contains('\r')
        && !source_str.contains("i18n")
        && parsed.errors.is_none();

    let diag_nodes: Arc<[t::Node]> = if can_derive_diag_nodes {
        let mut bp = None;
        match untrim_r3_slice(&nodes_arc, source_str, &mut bp) {
            Some(untrimmed) => Arc::from(untrimmed),
            None => Arc::clone(&nodes_arc),
        }
    } else {
        let diag_options = ParseTemplateOptions {
            preserve_whitespaces: Some(true),
            preserve_line_endings: Some(true),
            preserve_significant_whitespace: Some(true),
            range: source_parse_range,
            source_file: None,
            escaped_string: Some(escaped_string),
            leading_trivia_chars: Some(Vec::new()),
            enable_i18n_legacy_message_id_format: Some(options.enable_i18n_legacy_message_id_format),
            i18n_normalize_line_endings_in_icus: Some(i18n_normalize),
            always_attempt_html_to_r3_ast_conversion: Some(options.use_poisoned_data),
            collect_comment_nodes: None,
            enable_block_syntax: Some(options.enable_block_syntax),
            enable_let_syntax: Some(options.enable_let_syntax),
            enable_css_var_namespacing: Some(options.enable_css_var_namespacing),
        };
        Arc::from(parse_template(source_str, url, diag_options).nodes)
    };

    let file = nodes_arc
        .first()
        .map(|n| Arc::clone(&n.source_span().start.file))
        .unwrap_or_else(|| Arc::new(ParseSourceFile::new(source_str, url)));

    ParsedComponentTemplate {
        parsed,
        nodes_arc,
        diag_nodes,
        file,
    }
}

/// Extracts and parses a component's inline or external template into [`ParsedTemplateWithSource`].
///
/// Mirrors `extractTemplate` in `resources.ts`.
pub fn extract_template<H: ReflectionHost + ?Sized>(
    node: &ClassDeclaration,
    template: TemplateDeclaration,
    evaluator: &PartialEvaluator<'_, H>,
    dep_tracker: Option<&dyn DependencyTracker>,
    resource_loader: &dyn ComponentResourceLoader,
    options: ExtractTemplateOptions,
    compilation_mode: CompilationMode,
) -> Result<ParsedTemplateWithSource, FatalDiagnosticError> {
    match &template {
        TemplateDeclaration::Inline(inline) => {
            let expr = inline.expression;
            let (source_str, source_parse_range, template_content, source_mapping, escaped_string, source_map_url): (
                String,
                Option<LexerRange>,
                Arc<str>,
                SourceMapping,
                bool,
                Option<String>,
            ) =
                if is_string_literal(expr) || is_no_substitution_template_literal(expr) {
                    let sf = get_source_file_of_node(expr)
                        .expect("Inline template literal must belong to a SourceFile");
                    let range = get_template_range(expr, sf);
                    let src_text = sf.text().to_owned();
                    let content: Arc<str> = Arc::from(expr.text());
                    let mapping = SourceMapping::Direct { node: expr };
                    let url = Some(inline.common.resolved_template_url.clone());
                    (src_text, range, content, mapping, true, url)
                } else {
                    let resolved_template = evaluator.evaluate(expr);
                    assert_local_compilation_unresolved_const(
                        compilation_mode,
                        &resolved_template,
                        Some(expr),
                        "Unresolved identifier found for @Component.template field! \
                         Did you import this identifier from a file outside of the compilation unit? \
                         This is not allowed when Angular compiler runs in local mode. \
                         Possible solutions: 1) Move the declaration into a file within the \
                         compilation unit, 2) Inline the template, 3) Move the template into \
                         a separate .html file and include it using @Component.templateUrl",
                    )?;

                    let Some(s) = resolved_template.as_string() else {
                        return Err(create_value_has_wrong_type_error(
                            expr,
                            &resolved_template,
                            "template must be a string",
                        ));
                    };
                    let content_arc: Arc<str> = Arc::from(s);
                    let mapping = SourceMapping::Indirect {
                        node: expr,
                        component_class: node.clone(),
                        template: Arc::clone(&content_arc),
                    };
                    (s.to_owned(), None, content_arc, mapping, false, None)
                };

            let parsed_cmp = parse_extracted_template(
                &template,
                &source_str,
                source_parse_range,
                escaped_string,
                source_map_url.as_deref(),
                options,
            );

            Ok(ParsedTemplateWithSource {
                parsed: parsed_cmp.parsed,
                nodes_arc: parsed_cmp.nodes_arc,
                diag_nodes: parsed_cmp.diag_nodes,
                file: parsed_cmp.file,
                content: template_content,
                source_mapping,
                declaration: template,
            })
        }
        TemplateDeclaration::External(ext) => {
            let template_content = resource_loader
                .load(&ext.common.resolved_template_url)
                .map_err(|_| {
                    if let (Some(tracker), Some(sf)) = (dep_tracker, get_source_file(node.node)) {
                        tracker.record_dependency_analysis_failure(sf);
                    }
                    make_resource_not_found_error(
                        &ext.common.template_url,
                        ext.template_url_expression,
                        ResourceTypeForDiagnostics::Template,
                    )
                })?;

            if let (Some(tracker), Some(sf)) = (dep_tracker, get_source_file(node.node)) {
                tracker.add_resource_dependency(sf, &safe_abs_path(&ext.common.resolved_template_url));
            }

            let parsed_cmp = parse_extracted_template(
                &template,
                &template_content,
                None,
                false,
                Some(&ext.common.resolved_template_url),
                options,
            );

            let resolved_url = ext.common.resolved_template_url.clone();
            let url_expr = ext.template_url_expression;
            let content_arc: Arc<str> = template_content.into();
            Ok(ParsedTemplateWithSource {
                parsed: parsed_cmp.parsed,
                nodes_arc: parsed_cmp.nodes_arc,
                diag_nodes: parsed_cmp.diag_nodes,
                file: parsed_cmp.file,
                content: Arc::clone(&content_arc),
                source_mapping: SourceMapping::External {
                    component_class: node.clone(),
                    node: url_expr,
                    template: content_arc,
                    template_url: resolved_url,
                },
                declaration: template,
            })
        }
    }
}

/// Parses `@Component`'s `preserveWhitespaces`, `interpolation`, and `template` / `templateUrl`
/// properties into a [`TemplateDeclaration`].
///
/// Mirrors `parseTemplateDeclaration` in `resources.ts`.
#[allow(clippy::too_many_arguments)]
pub fn parse_template_declaration<H: ReflectionHost + ?Sized>(
    node: &ClassDeclaration,
    decorator: &Decorator,
    component: &IndexMap<String, P<Node>>,
    containing_file: &str,
    evaluator: &PartialEvaluator<'_, H>,
    dep_tracker: Option<&dyn DependencyTracker>,
    resource_loader: &dyn ComponentResourceLoader,
    default_preserve_whitespaces: bool,
) -> Result<TemplateDeclaration, FatalDiagnosticError> {
    let mut preserve_whitespaces = default_preserve_whitespaces;
    if let Some(&expr) = component.get("preserveWhitespaces") {
        let value = evaluator.evaluate(expr);
        let Some(b) = value.as_bool() else {
            return Err(create_value_has_wrong_type_error(
                expr,
                &value,
                "preserveWhitespaces must be a boolean",
            ));
        };
        preserve_whitespaces = b;
    }

    if let Some(&expr) = component.get("interpolation") {
        let value = evaluator.evaluate(expr);
        let is_valid = matches!(
            &value,
            ResolvedValue::Array(arr)
                if arr.len() == 2 && arr.iter().all(|el| el.as_string().is_some())
        );
        if !is_valid {
            return Err(create_value_has_wrong_type_error(
                expr,
                &value,
                "interpolation must be an array with 2 elements of string type",
            ));
        }
    }

    if let Some(&template_url_expr) = component.get("templateUrl") {
        let evaluated = evaluator.evaluate(template_url_expr);
        let Some(template_url) = evaluated.as_string() else {
            return Err(create_value_has_wrong_type_error(
                template_url_expr,
                &evaluated,
                "templateUrl must be a string",
            ));
        };

        if let Ok(resource_url) = resource_loader.resolve(template_url, containing_file) {
            Ok(TemplateDeclaration::External(ExternalTemplateDeclaration {
                common: CommonTemplateDeclaration {
                    preserve_whitespaces,
                    template_url: template_url.to_owned(),
                    resolved_template_url: resource_url,
                },
                template_url_expression: template_url_expr,
            }))
        } else {
            if let (Some(tracker), Some(sf)) = (dep_tracker, get_source_file(node.node)) {
                tracker.record_dependency_analysis_failure(sf);
            }
            Err(make_resource_not_found_error(
                template_url,
                template_url_expr,
                ResourceTypeForDiagnostics::Template,
            ))
        }
    } else if let Some(&template_expr) = component.get("template") {
        Ok(TemplateDeclaration::Inline(InlineTemplateDeclaration {
            common: CommonTemplateDeclaration {
                preserve_whitespaces,
                template_url: containing_file.to_owned(),
                resolved_template_url: containing_file.to_owned(),
            },
            expression: template_expr,
        }))
    } else {
        Err(FatalDiagnosticError::new(
            ErrorCode::ComponentMissingTemplate,
            decorator.node,
            "@Component is missing a template. Add either a `template` or `templateUrl`",
        ))
    }
}

/// Preloads and parses a component's template into `preanalyze_template_cache`.
///
/// Mirrors `preloadAndParseTemplate` in `resources.ts`.
#[allow(clippy::too_many_arguments)]
pub fn preload_and_parse_template<H: ReflectionHost + ?Sized, S: std::hash::BuildHasher>(
    evaluator: &PartialEvaluator<'_, H>,
    resource_loader: &dyn ComponentResourceLoader,
    dep_tracker: Option<&dyn DependencyTracker>,
    preanalyze_template_cache: &mut HashMap<DeclarationNode, ParsedTemplateWithSource, S>,
    node: &ClassDeclaration,
    decorator: &Decorator,
    component: &IndexMap<String, P<Node>>,
    containing_file: &str,
    default_preserve_whitespaces: bool,
    options: ExtractTemplateOptions,
    compilation_mode: CompilationMode,
) -> Result<Option<ParsedTemplateWithSource>, FatalDiagnosticError> {
    if let Some(cached) = preanalyze_template_cache.get(&node.node) {
        return Ok(Some(cached.clone()));
    }
    if let Some(&template_url_expr) = component.get("templateUrl") {
        let evaluated = evaluator.evaluate(template_url_expr);
        let Some(template_url) = evaluated.as_string() else {
            return Err(create_value_has_wrong_type_error(
                template_url_expr,
                &evaluated,
                "templateUrl must be a string",
            ));
        };

        let Ok(resource_url) = resource_loader.resolve(template_url, containing_file) else {
            if let (Some(tracker), Some(sf)) = (dep_tracker, get_source_file(node.node)) {
                tracker.record_dependency_analysis_failure(sf);
            }
            return Err(make_resource_not_found_error(
                template_url,
                template_url_expr,
                ResourceTypeForDiagnostics::Template,
            ));
        };

        let ctx = ResourceLoaderContext::new(
            ComponentResourceType::Template,
            containing_file,
            node.name.clone(),
        );
        let preloaded = resource_loader.preload(&resource_url, &ctx).map_err(|_| {
            if let (Some(tracker), Some(sf)) = (dep_tracker, get_source_file(node.node)) {
                tracker.record_dependency_analysis_failure(sf);
            }
            make_resource_not_found_error(
                template_url,
                template_url_expr,
                ResourceTypeForDiagnostics::Template,
            )
        })?;

        if preloaded || resource_loader.can_preload() {
            let decl = parse_template_declaration(
                node,
                decorator,
                component,
                containing_file,
                evaluator,
                dep_tracker,
                resource_loader,
                default_preserve_whitespaces,
            )?;
            let tpl = extract_template(
                node,
                decl,
                evaluator,
                dep_tracker,
                resource_loader,
                options,
                compilation_mode,
            )?;
            preanalyze_template_cache.insert(node.node, tpl.clone());
            Ok(Some(tpl))
        } else {
            Ok(None)
        }
    } else {
        let decl = parse_template_declaration(
            node,
            decorator,
            component,
            containing_file,
            evaluator,
            dep_tracker,
            resource_loader,
            default_preserve_whitespaces,
        )?;
        let tpl = extract_template(
            node,
            decl,
            evaluator,
            dep_tracker,
            resource_loader,
            options,
            compilation_mode,
        )?;
        preanalyze_template_cache.insert(node.node, tpl.clone());
        Ok(Some(tpl))
    }
}

/// Creates a fallback empty [`ParsedTemplateWithSource`] when template resolution fails so the
/// poisoned component can still be registered without cascading missing-component errors.
///
/// Mirrors `createEmptyTemplate` in `resources.ts`.
pub fn create_empty_template(
    component_class: &ClassDeclaration,
    component: &IndexMap<String, P<Node>>,
    containing_file: &str,
) -> ParsedTemplateWithSource {
    let template_url = component.get("templateUrl").copied();
    let template = component.get("template").copied();
    let fallback_node = template_url.or(template).unwrap_or(component_class.node);

    let (source_mapping, declaration) = if let Some(tpl_url_node) = template_url {
        (
            SourceMapping::External {
                component_class: component_class.clone(),
                node: tpl_url_node,
                template: Arc::from(""),
                template_url: "missing.ng.html".to_owned(),
            },
            TemplateDeclaration::External(ExternalTemplateDeclaration {
                common: CommonTemplateDeclaration {
                    preserve_whitespaces: false,
                    template_url: "missing.ng.html".to_owned(),
                    resolved_template_url: "/missing.ng.html".to_owned(),
                },
                template_url_expression: tpl_url_node,
            }),
        )
    } else {
        (
            SourceMapping::Direct {
                node: fallback_node,
            },
            TemplateDeclaration::Inline(InlineTemplateDeclaration {
                common: CommonTemplateDeclaration {
                    preserve_whitespaces: false,
                    template_url: containing_file.to_owned(),
                    resolved_template_url: containing_file.to_owned(),
                },
                expression: fallback_node,
            }),
        )
    };

    let empty_arc: Arc<[t::Node]> = Arc::from([]);
    ParsedTemplateWithSource {
        parsed: ParsedTemplate {
            preserve_whitespaces: Some(false),
            errors: None,
            nodes: Vec::new(),
            style_urls: Vec::new(),
            styles: Vec::new(),
            ng_content_selectors: Vec::new(),
            comment_nodes: None,
        },
        nodes_arc: Arc::clone(&empty_arc),
        diag_nodes: empty_arc,
        file: Arc::new(ParseSourceFile::new("", "")),
        content: Arc::from(""),
        source_mapping,
        declaration,
    }
}

/// Produces [`ErrorCode::ComponentResourceNotFound`] (`NG2008`) for a missing template or stylesheet.
///
/// Mirrors `makeResourceNotFoundError` in `resources.ts`.
pub fn make_resource_not_found_error(
    file: &str,
    node_for_error: P<Node>,
    resource_type: ResourceTypeForDiagnostics,
) -> FatalDiagnosticError {
    let error_text = match resource_type {
        ResourceTypeForDiagnostics::Template => format!("Could not find template file '{file}'."),
        ResourceTypeForDiagnostics::StylesheetFromTemplate => {
            format!("Could not find stylesheet file '{file}' linked from the template.")
        }
        ResourceTypeForDiagnostics::StylesheetFromDecorator => {
            format!("Could not find stylesheet file '{file}'.")
        }
    };
    FatalDiagnosticError::new(ErrorCode::ComponentResourceNotFound, node_for_error, error_text)
}

/// Rewrites a `@Component` decorator to inline external `templateUrl` and `styleUrl` / `styleUrls`
/// into `template` and `styles` for `ɵsetClassMetadata` / `ɵɵngDeclareClassMetadata` serialization.
///
/// Mirrors `transformDecoratorResources` in `resources.ts`.
pub fn transform_decorator_resources(
    dec: &Decorator,
    component: &IndexMap<String, P<Node>>,
    styles: &[String],
    template: &ParsedTemplateWithSource,
) -> Decorator {
    let is_component_dec = dec.name == "Component"
        || dec
            .import
            .as_ref()
            .is_some_and(|imp| imp.name == "Component");
    if !is_component_dec {
        return dec.clone();
    }

    let has_template_url = component.contains_key("templateUrl");
    let has_style_field = component.contains_key("styleUrls")
        || component.contains_key("styleUrl")
        || component.contains_key("styles");
    if !has_template_url && !has_style_field {
        return dec.clone();
    }

    let factory = NodeFactory::default();
    let mut new_fields: Vec<P<Node>> = Vec::with_capacity(component.len() + 1);
    let mut wrote_template = false;

    for (k, &v) in component {
        match k.as_str() {
            "templateUrl" | "styles" | "styleUrls" | "styleUrl" => continue,
            "template" if has_template_url => continue,
            "template" => wrote_template = true,
            _ => {}
        }
        let key_node = factory.new_identifier(factory.alloc_text(k));
        key_node.set_loc(TextRange::synthetic());
        let prop = factory.new_property_assignment(None, key_node, None, None, v);
        prop.set_loc(TextRange::synthetic());
        new_fields.push(prop);
    }

    if has_template_url && !wrote_template {
        let tpl_lit = factory.new_string_literal(
            factory.alloc_text(&template.content),
            TokenFlags::None,
        );
        tpl_lit.set_loc(TextRange::synthetic());
        let key_node = factory.new_identifier("template");
        key_node.set_loc(TextRange::synthetic());
        let prop = factory.new_property_assignment(None, key_node, None, None, tpl_lit);
        prop.set_loc(TextRange::synthetic());
        new_fields.push(prop);
    }

    if has_style_field {
        let mut style_nodes: Vec<P<Node>> = Vec::with_capacity(styles.len());
        for s in styles {
            if !s.trim().is_empty() {
                let lit = factory.new_string_literal(factory.alloc_text(s), TokenFlags::None);
                lit.set_loc(TextRange::synthetic());
                style_nodes.push(lit);
            }
        }
        if !style_nodes.is_empty() {
            let arr =
                factory.new_array_literal_expression(factory.new_node_list(style_nodes), false);
            arr.set_loc(TextRange::synthetic());
            let key_node = factory.new_identifier("styles");
            key_node.set_loc(TextRange::synthetic());
            let prop = factory.new_property_assignment(None, key_node, None, None, arr);
            prop.set_loc(TextRange::synthetic());
            new_fields.push(prop);
        }
    }

    let obj = factory.new_object_literal_expression(factory.new_node_list(new_fields), false);
    obj.set_loc(TextRange::synthetic());

    let mut cloned = dec.clone();
    cloned.args = Some(vec![obj]);
    cloned
}

/// Extracts `styleUrl` / `styleUrls` from `@Component`, rejecting simultaneous usage (`NG2021`).
///
/// Mirrors `extractComponentStyleUrls` in `resources.ts`.
pub fn extract_component_style_urls<H: ReflectionHost + ?Sized>(
    evaluator: &PartialEvaluator<'_, H>,
    component: &IndexMap<String, P<Node>>,
) -> Result<Vec<StyleUrlMeta>, FatalDiagnosticError> {
    let style_urls_expr = component.get("styleUrls").copied();
    let style_url_expr = component.get("styleUrl").copied();

    if let (Some(_), Some(single_expr)) = (style_urls_expr, style_url_expr) {
        return Err(FatalDiagnosticError::new(
            ErrorCode::ComponentInvalidStyleUrls,
            single_expr,
            "@Component cannot define both `styleUrl` and `styleUrls`. \
             Use `styleUrl` if the component has one stylesheet, or `styleUrls` if it has multiple",
        ));
    }

    if let Some(urls_expr) = style_urls_expr {
        return extract_style_urls_from_expression(evaluator, urls_expr);
    }

    if let Some(single_expr) = style_url_expr {
        let evaluated = evaluator.evaluate(single_expr);
        let Some(url) = evaluated.as_string() else {
            return Err(create_value_has_wrong_type_error(
                single_expr,
                &evaluated,
                "styleUrl must be a string",
            ));
        };
        return Ok(vec![StyleUrlMeta {
            url: url.to_owned(),
            expression: single_expr,
            source: ResourceTypeForDiagnostics::StylesheetFromDecorator,
        }]);
    }

    Ok(Vec::new())
}

fn extract_style_urls_from_expression<H: ReflectionHost + ?Sized>(
    evaluator: &PartialEvaluator<'_, H>,
    style_urls_expr: P<Node>,
) -> Result<Vec<StyleUrlMeta>, FatalDiagnosticError> {
    let mut style_urls = Vec::new();
    if is_array_literal_expression(style_urls_expr) {
        for &elem in style_urls_expr
            .as_array_literal_expression()
            .elements()
            .nodes()
        {
            if is_spread_element(elem) {
                let inner = elem.expression().unwrap_or(elem);
                style_urls.extend(extract_style_urls_from_expression(evaluator, inner)?);
            } else {
                let evaluated = evaluator.evaluate(elem);
                let Some(url) = evaluated.as_string() else {
                    return Err(create_value_has_wrong_type_error(
                        elem,
                        &evaluated,
                        "styleUrl must be a string",
                    ));
                };
                style_urls.push(StyleUrlMeta {
                    url: url.to_owned(),
                    expression: elem,
                    source: ResourceTypeForDiagnostics::StylesheetFromDecorator,
                });
            }
        }
    } else {
        let evaluated = evaluator.evaluate(style_urls_expr);
        let Some(urls) = as_string_array(&evaluated) else {
            return Err(create_value_has_wrong_type_error(
                style_urls_expr,
                &evaluated,
                "styleUrls must be an array of strings",
            ));
        };
        for url in urls {
            style_urls.push(StyleUrlMeta {
                url,
                expression: style_urls_expr,
                source: ResourceTypeForDiagnostics::StylesheetFromDecorator,
            });
        }
    }

    Ok(style_urls)
}

/// Extracts inline string-literal `styles` AST nodes into [`Resource`] entries for [`ResourceRegistry`].
///
/// Mirrors `extractInlineStyleResources` in `resources.ts`.
pub fn extract_inline_style_resources(component: &IndexMap<String, P<Node>>) -> IndexSet<Resource> {
    let mut styles = IndexSet::new();
    if let Some(&styles_expr) = component.get("styles") {
        if is_array_literal_expression(styles_expr) {
            for &elem in styles_expr.as_array_literal_expression().elements().nodes() {
                if is_string_literal_like(elem) {
                    styles.insert(Resource::inline(elem));
                }
            }
        } else if is_string_literal_like(styles_expr) {
            styles.insert(Resource::inline(styles_expr));
        }
    }
    styles
}

/// Extracts `<link rel="stylesheet">` URLs discovered in `template` as [`StyleUrlMeta`]s.
///
/// Mirrors `_extractTemplateStyleUrls` in `resources.ts`.
pub fn extract_template_style_urls(template: &ParsedTemplateWithSource) -> Vec<StyleUrlMeta> {
    let expression = get_template_declaration_node_for_error(&template.declaration);
    template
        .parsed
        .style_urls
        .iter()
        .map(|url| StyleUrlMeta {
            url: url.clone(),
            source: ResourceTypeForDiagnostics::StylesheetFromTemplate,
            expression,
        })
        .collect()
}

/// Parses `@Component({ styles: ... })` (supporting both `string` and `string[]`).
///
/// Mirrors `parseDirectiveStyles` in `annotations/directive/src/shared.ts`.
pub fn parse_directive_styles<H: ReflectionHost + ?Sized>(
    directive: &IndexMap<String, P<Node>>,
    evaluator: &PartialEvaluator<'_, H>,
    compilation_mode: CompilationMode,
) -> Result<Option<Vec<String>>, FatalDiagnosticError> {
    let Some(&expr) = directive.get("styles") else {
        return Ok(None);
    };
    let evaluated = evaluator.evaluate(expr);
    let error_msg = "Unresolved identifier found for @Component.styles field! \
                     Did you import this identifier from a file outside of the compilation unit? \
                     This is not allowed when Angular compiler runs in local mode. \
                     Possible solutions: 1) Move the declarations into a file within the compilation \
                     unit, 2) Inline the styles, 3) Move the styles into separate files and include \
                     it using @Component.styleUrls";

    if let ResolvedValue::String(s) = &evaluated {
        return Ok(Some(vec![s.clone()]));
    }

    assert_local_compilation_unresolved_const(compilation_mode, &evaluated, None, error_msg)?;

    let ResolvedValue::Array(items) = &evaluated else {
        return Err(create_value_has_wrong_type_error(
            expr,
            &evaluated,
            "styles must be a string or an array of strings",
        ));
    };

    let mut out = Vec::with_capacity(items.len());
    for (idx, item) in items.iter().enumerate() {
        let mut entry_expr = expr;
        let unwrapped_arr = unwrap_expression(expr);
        if is_array_literal_expression(unwrapped_arr) {
            let elems = unwrapped_arr
                .as_array_literal_expression()
                .elements()
                .nodes();
            if idx < elems.len() {
                entry_expr = elems[idx];
            }
        }
        assert_local_compilation_unresolved_const(compilation_mode, item, Some(entry_expr), error_msg)?;
        let Some(s) = item.as_string() else {
            return Err(create_value_has_wrong_type_error(
                entry_expr,
                item,
                "styles must be a string or an array of strings",
            ));
        };
        out.push(s.to_owned());
    }

    Ok(Some(out))
}

/// Complete extracted template & style bundle produced by [`extract_component_resources`].
#[derive(Debug, Clone)]
pub struct ExtractedComponentResources {
    pub template: ParsedTemplateWithSource,
    pub styles: Vec<String>,
    pub external_styles: Vec<String>,
    pub inline_styles: Option<Vec<String>>,
    pub style_urls: Vec<StyleUrlMeta>,
    pub resources: DirectiveResources,
    pub diagnostics: Vec<NgDiagnostic>,
    pub is_poisoned: bool,
}

/// High-level helper resolving a component's inline `template` vs external `templateUrl`,
/// inline `styles` vs `styleUrl` / `styleUrls`, template `<style>` / `<link>` stylesheets,
/// running [`parse_template`], and optionally registering [`DirectiveResources`] in
/// [`ResourceRegistry`].
#[allow(clippy::too_many_arguments)]
pub fn extract_component_resources<H: ReflectionHost + ?Sized>(
    node: &ClassDeclaration,
    decorator: &Decorator,
    component: &IndexMap<String, P<Node>>,
    containing_file: &str,
    evaluator: &PartialEvaluator<'_, H>,
    dep_tracker: Option<&dyn DependencyTracker>,
    resource_loader: &dyn ComponentResourceLoader,
    resource_registry: Option<&ResourceRegistry>,
    host_binding_resources: Option<IndexSet<Resource>>,
    default_preserve_whitespaces: bool,
    options: ExtractTemplateOptions,
    compilation_mode: CompilationMode,
    external_runtime_styles: bool,
    strip_styles: bool,
    preanalyzed_template: Option<ParsedTemplateWithSource>,
    preanalyzed_styles: Option<Option<Vec<String>>>,
) -> Result<ExtractedComponentResources, FatalDiagnosticError> {
    let mut diagnostics: Vec<NgDiagnostic> = Vec::new();
    let mut is_poisoned = false;

    let template = if let Some(cached) = preanalyzed_template {
        cached
    } else {
        match parse_template_declaration(
            node,
            decorator,
            component,
            containing_file,
            evaluator,
            dep_tracker,
            resource_loader,
            default_preserve_whitespaces,
        )
        .and_then(|decl| {
            extract_template(
                node,
                decl,
                evaluator,
                dep_tracker,
                resource_loader,
                options,
                compilation_mode,
            )
        }) {
            Ok(tpl) => {
                if compilation_mode == CompilationMode::Local
                    && let Some(errs) = tpl.errors()
                    && !errs.is_empty()
                {
                    diagnostics.extend(get_template_diagnostics(errs, &tpl.source_mapping));
                }
                tpl
            }
            Err(fatal) => {
                diagnostics.push(fatal.to_diagnostic());
                is_poisoned = true;
                create_empty_template(node, component, containing_file)
            }
        }
    };

    let template_resource = if template.declaration.is_inline() {
        Resource::inline(
            component
                .get("template")
                .copied()
                .unwrap_or(template.source_mapping.node()),
        )
    } else {
        Resource::external(
            safe_abs_path(template.declaration.resolved_template_url()),
            template.source_mapping.node(),
        )
    };

    let mut styles: Vec<String> = Vec::new();
    let mut external_styles: Vec<String> = Vec::new();
    let mut style_resources = IndexSet::new();
    let mut style_urls = Vec::new();
    let mut inline_styles: Option<Vec<String>> = None;

    if !strip_styles {
        style_resources = extract_inline_style_resources(component);

        style_urls = extract_component_style_urls(evaluator, component)?;
        style_urls.extend(extract_template_style_urls(&template));

        for style_url in &style_urls {
            if let Ok(resource_url) = resource_loader.resolve(&style_url.url, containing_file) {
                if external_runtime_styles {
                    external_styles.push(resource_url);
                    continue;
                }
                if style_url.source == ResourceTypeForDiagnostics::StylesheetFromDecorator
                    && is_string_literal_like(style_url.expression)
                {
                    style_resources.insert(Resource::external(
                        safe_abs_path(&resource_url),
                        style_url.expression,
                    ));
                }
                if let Ok(resource_str) = resource_loader.load(&resource_url) {
                    styles.push(resource_str);
                    if let (Some(tracker), Some(sf)) = (dep_tracker, get_source_file(node.node)) {
                        tracker.add_resource_dependency(sf, &safe_abs_path(&resource_url));
                    }
                } else {
                    if let (Some(tracker), Some(sf)) = (dep_tracker, get_source_file(node.node)) {
                        tracker.record_dependency_analysis_failure(sf);
                    }
                    diagnostics.push(
                        make_resource_not_found_error(
                            &style_url.url,
                            style_url.expression,
                            style_url.source,
                        )
                        .to_diagnostic(),
                    );
                }
            } else {
                if let (Some(tracker), Some(sf)) = (dep_tracker, get_source_file(node.node)) {
                    tracker.record_dependency_analysis_failure(sf);
                }
                diagnostics.push(
                    make_resource_not_found_error(
                        &style_url.url,
                        style_url.expression,
                        style_url.source,
                    )
                    .to_diagnostic(),
                );
            }
        }

        inline_styles = if let Some(cached_inline) = preanalyzed_styles {
            if let Some(inlines) = &cached_inline
                && !inlines.is_empty()
            {
                if external_runtime_styles && resource_loader.can_preprocess() {
                    external_styles.extend(inlines.iter().cloned());
                } else {
                    styles.extend(inlines.iter().cloned());
                }
            }
            cached_inline
        } else {
            assert!(
                !resource_loader.can_preprocess(),
                "Inline resource processing requires asynchronous preanalyze."
            );
            let mut collected_inline: Option<Vec<String>> = None;
            if component.contains_key("styles")
                && let Some(lit_styles) = parse_directive_styles(component, evaluator, compilation_mode)?
            {
                styles.extend(lit_styles.iter().cloned());
                collected_inline = Some(lit_styles);
            }
            if !template.parsed.styles.is_empty() {
                styles.extend(template.parsed.styles.iter().cloned());
            }
            collected_inline
        };
    }

    let resources = DirectiveResources {
        template: Some(template_resource),
        styles: Some(style_resources),
        host_bindings: host_binding_resources,
    };

    if let Some(reg) = resource_registry {
        reg.register_resources(resources.clone(), node.clone());
    }

    Ok(ExtractedComponentResources {
        template,
        styles,
        external_styles,
        inline_styles,
        style_urls,
        resources,
        diagnostics,
        is_poisoned,
    })
}

pub(crate) fn assert_local_compilation_unresolved_const(
    compilation_mode: CompilationMode,
    resolved: &ResolvedValue,
    expr: Option<P<Node>>,
    message: &str,
) -> Result<(), FatalDiagnosticError> {
    if compilation_mode != CompilationMode::Local {
        return Ok(());
    }
    if let ResolvedValue::Dynamic(dyn_val) = resolved
        && is_unresolved_const_dynamic(dyn_val)
    {
        return Err(FatalDiagnosticError::new(
            ErrorCode::LocalCompilationUnresolvedConst,
            expr.unwrap_or(dyn_val.node),
            message,
        ));
    }
    Ok(())
}

fn is_unresolved_const_dynamic(mut dyn_val: &crate::partial_evaluator::DynamicValue) -> bool {
    loop {
        if dyn_val.is_from_unknown_identifier() || dyn_val.is_from_external_reference() {
            return true;
        }
        match &dyn_val.inner {
            Some(inner) => dyn_val = inner,
            None => return false,
        }
    }
}

pub(crate) fn safe_abs_path(path: &str) -> AbsoluteFsPath {
    if path.starts_with('/') {
        AbsoluteFsPath::new_unchecked(normalize_slashes(path))
    } else {
        absolute_from(path)
    }
}

pub(crate) fn get_template_range(
    template_expr: P<Node>,
    sf: P<tsrs_ast::SourceFile>,
) -> Option<LexerRange> {
    let start_quote = node_start(template_expr, Some(sf))?;
    let end_quote = template_expr.end().source_offset()?;
    if end_quote < start_quote + 2 {
        return None;
    }
    let start_pos = start_quote + 1;
    let end_pos = end_quote - 1;
    let (line, col) = line_and_character_of_position(&sf, start_pos);
    Some(LexerRange {
        start_pos: start_pos as usize,
        start_line: line,
        start_col: col as usize,
        end_pos: end_pos as usize,
    })
}

fn as_string_array(val: &ResolvedValue) -> Option<Vec<String>> {
    let ResolvedValue::Array(items) = val else {
        return None;
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        out.push(item.as_string()?.to_owned());
    }
    Some(out)
}

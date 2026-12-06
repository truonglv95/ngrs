//! `PartialComponentLinkerVersion1` for `ɵɵngDeclareComponent()`.
//!
//! 1:1 port of
//! `@angular/compiler-cli/linker/src/file_linker/partial_linkers/partial_component_linker_1.ts`.

use std::sync::Arc;

use ngrs_compiler::ConstantPool;
use ngrs_compiler::util::ParseSourceFile;
use ngrs_compiler::core::{ChangeDetectionStrategy, ViewEncapsulation};
use ngrs_compiler::ml_parser::lexer::LexerRange;
use ngrs_compiler::output::output_ast::Expression;
use ngrs_compiler::render3::util::ForwardRefHandling;
use ngrs_compiler::render3::view::{
    BoundTarget as _, DeclarationListEmitMode, ParseTemplateOptions, ParsedTemplate,
    R3ChangeDetectionMetadata, R3ComponentDeferMetadata, R3ComponentMetadata,
    R3ComponentTemplateMetadata, R3DirectiveDependencyMetadata, R3NgModuleDependencyMetadata,
    R3PipeDependencyMetadata, R3TargetBinder, R3TemplateDependencyMetadata, SimpleDirectiveMeta,
    Target, TargetBinder as _, compile_component_from_metadata, make_binding_parser,
    parse_template,
};
use tsrs_ast::Node;
use tsrs_core::P;

use super::super::super::ast::{AstObject, AstValue, Range};
use super::super::super::fatal_linker_error::FatalLinkerError;
use super::super::get_source_file::GetSourceFileFn;
use super::partial_directive_linker_1::to_r3_directive_meta;
use super::partial_linker::{LinkedDefinition, PartialLinker};
use super::util::{LinkerEnum, PLACEHOLDER_VERSION, SemVer, extract_forward_ref};
use crate::file_system::AbsoluteFsPath;
use crate::sourcemaps::SourceFile;

struct TemplateInfo {
    source_file: Arc<ParseSourceFile>,
    range: Range,
    is_escaped: bool,
}

fn make_directive_metadata(
    directive_expr: &AstObject<'_, P<Node>>,
    type_expr: Expression,
    is_component_by_default: bool,
) -> Result<R3DirectiveDependencyMetadata, FatalLinkerError> {
    let is_component = if is_component_by_default {
        true
    } else if directive_expr.has("kind") {
        directive_expr.get_string("kind")? == "component"
    } else {
        false
    };

    let inputs = if directive_expr.has("inputs") {
        directive_expr
            .get_array("inputs")?
            .into_iter()
            .map(|input| input.get_string())
            .collect::<Result<Vec<_>, _>>()?
    } else {
        Vec::new()
    };

    let outputs = if directive_expr.has("outputs") {
        directive_expr
            .get_array("outputs")?
            .into_iter()
            .map(|output| output.get_string())
            .collect::<Result<Vec<_>, _>>()?
    } else {
        Vec::new()
    };

    let export_as = if directive_expr.has("exportAs") {
        Some(
            directive_expr
                .get_array("exportAs")?
                .into_iter()
                .map(|e| e.get_string())
                .collect::<Result<Vec<_>, _>>()?,
        )
    } else {
        None
    };

    Ok(R3DirectiveDependencyMetadata {
        is_component,
        r#type: type_expr,
        selector: directive_expr.get_string("selector")?,
        inputs,
        outputs,
        export_as,
    })
}

/// Processes `ɵɵngDeclareComponent()` call expressions.
///
/// Mirrors `PartialComponentLinkerVersion1` in `partial_component_linker_1.ts`.
#[derive(Clone)]
pub struct PartialComponentLinkerVersion1 {
    get_source_file: GetSourceFileFn,
    source_url: AbsoluteFsPath,
    source_file: Arc<ParseSourceFile>,
    enable_css_var_namespacing: bool,
    enable_dom_only: bool,
}

impl PartialComponentLinkerVersion1 {
    pub fn new(
        get_source_file: GetSourceFileFn,
        source_url: AbsoluteFsPath,
        code: impl Into<String>,
    ) -> Self {
        let code_str = code.into();
        let source_file = Arc::new(ParseSourceFile::new(code_str, source_url.as_str().to_owned()));
        Self {
            get_source_file,
            source_url,
            source_file,
            enable_css_var_namespacing: false,
            enable_dom_only: true,
        }
    }

    #[must_use]
    pub const fn with_css_var_namespacing(mut self, enable: bool) -> Self {
        self.enable_css_var_namespacing = enable;
        self
    }

    #[must_use]
    pub const fn with_dom_only(mut self, enable: bool) -> Self {
        self.enable_dom_only = enable;
        self
    }

    fn to_r3_component_meta(
        &self,
        meta_obj: &AstObject<'_, P<Node>>,
        version: &str,
    ) -> Result<R3ComponentMetadata<R3TemplateDependencyMetadata>, FatalLinkerError> {
        let template_source = meta_obj.get_value("template")?;
        let is_inline = if meta_obj.has("isInline") {
            meta_obj.get_boolean("isInline")?
        } else {
            false
        };
        let template_info = self.get_template_info(&template_source, is_inline)?;

        let parsed_ver = SemVer::parse(version)
            .map_err(|msg| FatalLinkerError::with_node(meta_obj.expression, msg))?;
        let major = parsed_ver.major;
        let minor = parsed_ver.minor;

        let enable_block_syntax = major >= 17 || version == PLACEHOLDER_VERSION;
        let enable_let_syntax =
            major > 18 || (major == 18 && minor >= 1) || version == PLACEHOLDER_VERSION;
        let has_on_push_by_default = major >= 22 || version == PLACEHOLDER_VERSION;

        let preserve_whitespaces = if meta_obj.has("preserveWhitespaces") {
            meta_obj.get_boolean("preserveWhitespaces")?
        } else {
            false
        };

        let template = parse_template(
            &template_info.source_file.content,
            &template_info.source_file.url,
            ParseTemplateOptions {
                escaped_string: Some(template_info.is_escaped),
                range: Some(LexerRange {
                    start_pos: template_info.range.start_pos,
                    start_line: template_info.range.start_line,
                    start_col: template_info.range.start_col,
                    end_pos: template_info.range.end_pos,
                }),
                source_file: Some(Arc::clone(&template_info.source_file)),
                enable_i18n_legacy_message_id_format: Some(false),
                preserve_whitespaces: Some(preserve_whitespaces),
                i18n_normalize_line_endings_in_icus: Some(is_inline),
                enable_block_syntax: Some(enable_block_syntax),
                enable_let_syntax: Some(enable_let_syntax),
                enable_css_var_namespacing: Some(self.enable_css_var_namespacing),
                ..ParseTemplateOptions::default()
            },
        );

        if let Some(errors) = &template.errors {
            let formatted = errors
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n");
            return Err(FatalLinkerError::with_node(
                template_source.expression,
                format!("Errors found in the template:\n{formatted}"),
            ));
        }

        let mut declaration_list_emit_mode = DeclarationListEmitMode::Direct;
        let mut extract_declaration_type_expr =
            |type_val: &AstValue<'_, P<Node>>| -> Result<Expression, FatalLinkerError> {
                let extracted = extract_forward_ref(type_val)?;
                if extracted.forward_ref == ForwardRefHandling::Unwrapped {
                    declaration_list_emit_mode = DeclarationListEmitMode::Closure;
                }
                Ok(extracted.expression)
            };

        let mut declarations: Vec<R3TemplateDependencyMetadata> = Vec::new();

        // Old-style fields (`components`, `directives`, `pipes`):
        if meta_obj.has("components") {
            for dir in meta_obj.get_array("components")? {
                let dir_obj = dir.get_object()?;
                let type_expr = extract_declaration_type_expr(&dir_obj.get_value("type")?)?;
                declarations.push(R3TemplateDependencyMetadata::Directive(
                    make_directive_metadata(&dir_obj, type_expr, true)?,
                ));
            }
        }
        if meta_obj.has("directives") {
            for dir in meta_obj.get_array("directives")? {
                let dir_obj = dir.get_object()?;
                let type_expr = extract_declaration_type_expr(&dir_obj.get_value("type")?)?;
                declarations.push(R3TemplateDependencyMetadata::Directive(
                    make_directive_metadata(&dir_obj, type_expr, false)?,
                ));
            }
        }
        if meta_obj.has("pipes") {
            let pipes = meta_obj.get_object("pipes")?.to_map(Ok)?;
            for (name, type_val) in pipes {
                let type_expr = extract_declaration_type_expr(&type_val)?;
                declarations.push(R3TemplateDependencyMetadata::Pipe(
                    R3PipeDependencyMetadata {
                        name,
                        r#type: type_expr,
                    },
                ));
            }
        }

        let mut base_meta =
            to_r3_directive_meta(meta_obj, &self.source_file.content, &self.source_url, version)?;
        base_meta.legacy_optional_chaining = major < 22 && version != PLACEHOLDER_VERSION;
        base_meta.enable_css_var_namespacing = self.enable_css_var_namespacing;

        let defer_block_dependencies = Self::create_r3_component_defer_metadata(meta_obj, &template)?;
        let mut has_directive_dependencies = false;

        if let R3ComponentDeferMetadata::PerBlock { blocks } = &defer_block_dependencies {
            for (_, dep_fn) in blocks {
                if dep_fn.is_some() {
                    has_directive_dependencies = true;
                }
            }
        }

        // New-style unified `dependencies` field:
        if meta_obj.has("dependencies") {
            for dep in meta_obj.get_array("dependencies")? {
                let dep_obj = dep.get_object()?;
                let type_expr = extract_declaration_type_expr(&dep_obj.get_value("type")?)?;
                match dep_obj.get_string("kind")?.as_str() {
                    "directive" | "component" => {
                        has_directive_dependencies = true;
                        declarations.push(R3TemplateDependencyMetadata::Directive(
                            make_directive_metadata(&dep_obj, type_expr, false)?,
                        ));
                    }
                    "pipe" => {
                        declarations.push(R3TemplateDependencyMetadata::Pipe(
                            R3PipeDependencyMetadata {
                                name: dep_obj.get_string("name")?,
                                r#type: type_expr,
                            },
                        ));
                    }
                    "ngmodule" => {
                        has_directive_dependencies = true;
                        declarations.push(R3TemplateDependencyMetadata::NgModule(
                            R3NgModuleDependencyMetadata { r#type: type_expr },
                        ));
                    }
                    _ => {}
                }
            }
        }

        let styles = if meta_obj.has("styles") {
            meta_obj
                .get_array("styles")?
                .into_iter()
                .map(|entry| entry.get_string())
                .collect::<Result<Vec<_>, _>>()?
        } else {
            Vec::new()
        };

        let encapsulation = if meta_obj.has("encapsulation") {
            parse_encapsulation(&meta_obj.get_value("encapsulation")?)?
        } else {
            ViewEncapsulation::Emulated
        };

        let change_detection_strategy = if meta_obj.has("changeDetection") {
            parse_change_detection_strategy(&meta_obj.get_value("changeDetection")?)?
        } else if has_on_push_by_default {
            ChangeDetectionStrategy::OnPush
        } else {
            ChangeDetectionStrategy::EAGER
        };

        let view_providers = if meta_obj.has("viewProviders") {
            Some(meta_obj.get_opaque("viewProviders")?)
        } else {
            None
        };

        let animations = if meta_obj.has("animations") {
            Some(meta_obj.get_opaque("animations")?)
        } else {
            None
        };

        let is_standalone = base_meta.is_standalone;

        Ok(R3ComponentMetadata {
            directive: base_meta,
            view_providers,
            template: R3ComponentTemplateMetadata {
                nodes: template.nodes.into(),
                ng_content_selectors: template.ng_content_selectors,
                preserve_whitespaces: None,
            },
            declaration_list_emit_mode,
            styles,
            external_styles: None,
            defer: defer_block_dependencies,
            encapsulation,
            change_detection: Some(R3ChangeDetectionMetadata::Strategy(
                change_detection_strategy,
            )),
            animations,
            relative_context_file_path: self.source_url.as_str().to_owned(),
            relative_template_path: None,
            i18n_use_external_ids: false,
            declarations,
            has_directive_dependencies: !self.enable_dom_only
                || !is_standalone
                || has_directive_dependencies,
            raw_imports: None,
            foreign_imports: None,
            enable_template_source_locations: Some(false),
        })
    }

    fn get_template_info(
        &self,
        template_node: &AstValue<'_, P<Node>>,
        is_inline: bool,
    ) -> Result<TemplateInfo, FatalLinkerError> {
        let range = template_node.get_range()?;

        if !is_inline
            && let Some(external) = self.try_external_template(range)
        {
            return Ok(external);
        }

        self.template_from_partial_code(template_node, range)
    }

    fn try_external_template(&self, range: Range) -> Option<TemplateInfo> {
        let source_file = (self.get_source_file)()?;
        let pos = source_file.get_original_location(range.start_line, range.start_col)?;

        // Only use an external template if:
        // * the file differs from `self.source_url`
        // * the file does not end in `.js` or `.ts`
        // * the range starts at `(0, 0)` of the template file
        let file_str = pos.file.as_str();
        let is_js_or_ts = std::path::Path::new(file_str)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("js") || ext.eq_ignore_ascii_case("ts"));
        if pos.file == self.source_url || is_js_or_ts || pos.line != 0 || pos.column != 0 {
            return None;
        }

        let template_contents = find_source_contents(&source_file, &pos.file)?;
        let end_pos = template_contents.len();

        Some(TemplateInfo {
            source_file: Arc::new(ParseSourceFile::new(template_contents, pos.file.into_string())),
            range: Range {
                start_pos: 0,
                start_line: 0,
                start_col: 0,
                end_pos,
            },
            is_escaped: false,
        })
    }

    fn template_from_partial_code(
        &self,
        template_node: &AstValue<'_, P<Node>>,
        range: Range,
    ) -> Result<TemplateInfo, FatalLinkerError> {
        let Range {
            start_pos,
            end_pos,
            start_line,
            start_col,
        } = range;
        let code = self.source_file.content.as_str();
        let bytes = code.as_bytes();
        let valid_quotes = start_pos < bytes.len()
            && end_pos > start_pos
            && end_pos <= bytes.len()
            && matches!(bytes[start_pos], b'"' | b'\'' | b'`')
            && bytes[start_pos] == bytes[end_pos - 1];

        if !valid_quotes {
            let clamped_end = end_pos.min(code.len());
            let clamped_start = start_pos.min(clamped_end);
            let snippet = &code[clamped_start..clamped_end];
            return Err(FatalLinkerError::with_node(
                template_node.expression,
                format!("Expected the template string to be wrapped in quotes but got: {snippet}"),
            ));
        }

        Ok(TemplateInfo {
            source_file: Arc::clone(&self.source_file),
            range: Range {
                start_pos: start_pos + 1,
                end_pos: end_pos - 1,
                start_line,
                start_col: start_col + 1,
            },
            is_escaped: true,
        })
    }

    fn create_r3_component_defer_metadata(
        meta_obj: &AstObject<'_, P<Node>>,
        template: &ParsedTemplate,
    ) -> Result<R3ComponentDeferMetadata, FatalLinkerError> {
        if template.nodes.is_empty() {
            return Ok(R3ComponentDeferMetadata::PerBlock { blocks: Vec::new() });
        }

        let binder = R3TargetBinder::<SimpleDirectiveMeta>::new(None, None);
        let bound_target = binder.bind(Target {
            template: Some(template.nodes.as_slice().into()),
            host: None,
        });
        let deferred_blocks = bound_target.get_defer_blocks();
        let dependencies = if meta_obj.has("deferBlockDependencies") {
            Some(meta_obj.get_array("deferBlockDependencies")?)
        } else {
            None
        };

        let mut blocks = Vec::with_capacity(deferred_blocks.len());
        for (i, block) in deferred_blocks.iter().enumerate() {
            let dep_expr = match dependencies.as_ref().and_then(|deps| deps.get(i)) {
                None => None,
                Some(dep_fn) if dep_fn.is_null() => None,
                Some(dep_fn) => Some(dep_fn.get_opaque()),
            };
            blocks.push((block.clone(), dep_expr));
        }

        Ok(R3ComponentDeferMetadata::PerBlock { blocks })
    }
}

impl PartialLinker<P<Node>> for PartialComponentLinkerVersion1 {
    fn link_partial_declaration(
        &self,
        constant_pool: &mut ConstantPool,
        meta_obj: &AstObject<'_, P<Node>>,
        version: &str,
    ) -> Result<LinkedDefinition, FatalLinkerError> {
        let meta = self.to_r3_component_meta(meta_obj, version)?;
        let mut binding_parser =
            make_binding_parser().with_css_var_namespacing(self.enable_css_var_namespacing);
        let compiled = compile_component_from_metadata(&meta, constant_pool, &mut binding_parser);
        Ok(compiled.into())
    }
}

fn find_source_contents(sf: &SourceFile, target_path: &AbsoluteFsPath) -> Option<String> {
    for src in sf.sources.iter().flatten() {
        if &src.source_path == target_path {
            return Some(src.contents.clone());
        }
    }
    for src in sf.sources.iter().flatten() {
        if let Some(found) = find_source_contents(src, target_path) {
            return Some(found);
        }
    }
    None
}

fn parse_encapsulation(
    encapsulation: &AstValue<'_, P<Node>>,
) -> Result<ViewEncapsulation, FatalLinkerError> {
    let symbol_name = encapsulation.get_symbol_name().ok_or_else(|| {
        FatalLinkerError::with_node(
            encapsulation.expression,
            "Expected encapsulation to have a symbol name",
        )
    })?;
    ViewEncapsulation::from_symbol_name(&symbol_name)
        .ok_or_else(|| FatalLinkerError::with_node(encapsulation.expression, "Unsupported encapsulation"))
}

fn parse_change_detection_strategy(
    change_detection: &AstValue<'_, P<Node>>,
) -> Result<ChangeDetectionStrategy, FatalLinkerError> {
    let symbol_name = change_detection.get_symbol_name().ok_or_else(|| {
        FatalLinkerError::with_node(
            change_detection.expression,
            "Expected change detection strategy to have a symbol name",
        )
    })?;
    ChangeDetectionStrategy::from_symbol_name(&symbol_name).ok_or_else(|| {
        FatalLinkerError::with_node(
            change_detection.expression,
            "Unsupported change detection strategy",
        )
    })
}

//! Partial component declaration compiler (`ɵɵngDeclareComponent`).
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/partial/component.ts`

use std::sync::Arc;

use crate::core::{ChangeDetectionStrategy, ViewEncapsulation};
use crate::output::output_ast as o;
use crate::render3::r3_ast::{
    DeferredBlock, DeferredBlockError, DeferredBlockLoading, DeferredBlockPlaceholder,
    ForLoopBlock, ForLoopBlockEmpty, IfBlock, IfBlockBranch, RecursiveVisitor, SwitchBlock,
    SwitchBlockCase, SwitchBlockCaseGroup, walk_deferred_block, walk_nodes,
};
use crate::render3::r3_identifiers::Identifiers as R3;
use crate::render3::util::{R3CompiledExpression, generate_forward_ref};
use crate::render3::view::api::{
    DeclarationListEmitMode, R3ChangeDetectionMetadata, R3ComponentDeferMetadata,
    R3ComponentMetadata, R3TemplateDependencyMetadata,
};
use crate::render3::view::compiler::create_component_type;
use crate::render3::view::template::ParsedTemplate;
use crate::render3::view::util::DefinitionMap;
use crate::util::{ParseLocation, ParseSourceFile, ParseSourceSpan};

use super::directive::create_directive_definition_map;
use super::util::to_optional_literal_array;

/// Source template details passed to [`compile_declare_component_from_metadata`].
#[derive(Debug, Clone, PartialEq)]
pub struct DeclareComponentTemplateInfo {
    /// Logical template string contents.
    pub content: String,
    /// Full path to the file containing the template (`.ts` if inline, `.html` if external).
    pub source_url: String,
    /// Whether the template was defined inline (`template`) rather than externally (`templateUrl`).
    pub is_inline: bool,
    /// Original literal expression when the inline template was written as a direct string literal.
    pub inline_template_literal_expression: Option<o::Expression>,
}

/// Compiles `ɵɵngDeclareComponent({...})` from [`R3ComponentMetadata`], [`ParsedTemplate`], and
/// [`DeclareComponentTemplateInfo`].
pub fn compile_declare_component_from_metadata(
    meta: &R3ComponentMetadata<R3TemplateDependencyMetadata>,
    template: &ParsedTemplate,
    additional_template_info: &DeclareComponentTemplateInfo,
) -> R3CompiledExpression {
    let definition_map =
        create_component_definition_map(meta, template, additional_template_info);

    let expression =
        o::import_expr(R3::declare_component()).call_fn(vec![definition_map.to_literal_map_expr()]);
    let r#type = create_component_type(meta);

    R3CompiledExpression {
        expression,
        r#type,
        statements: Vec::new(),
    }
}

fn create_component_definition_map(
    meta: &R3ComponentMetadata<R3TemplateDependencyMetadata>,
    template: &ParsedTemplate,
    template_info: &DeclareComponentTemplateInfo,
) -> DefinitionMap {
    let mut definition_map = create_directive_definition_map(&meta.directive);
    let mut block_visitor = BlockPresenceVisitor::default();
    let nodes_to_walk: &[crate::render3::r3_ast::Node] = if template.nodes.is_empty() {
        &meta.template.nodes
    } else {
        &template.nodes
    };
    walk_nodes(&mut block_visitor, nodes_to_walk);

    definition_map.set("template", Some(get_template_expression(template_info)));

    if template_info.is_inline {
        definition_map.set("isInline", Some(o::literal(true)));
    }

    if block_visitor.has_blocks {
        definition_map.set("minVersion", Some(o::literal("17.0.0")));
    }

    definition_map.set(
        "styles",
        to_optional_literal_array(Some(&meta.styles), |s| o::literal(s.as_str()))
            .map(o::Expression::LiteralArray),
    );
    definition_map.set(
        "dependencies",
        compile_used_dependencies_metadata(meta).map(o::Expression::LiteralArray),
    );
    definition_map.set("viewProviders", meta.view_providers.clone());
    definition_map.set("animations", meta.animations.clone());

    if let Some(cd) = &meta.change_detection {
        match cd {
            R3ChangeDetectionMetadata::Strategy(strategy) => {
                let name = match strategy {
                    ChangeDetectionStrategy::OnPush => "OnPush",
                    ChangeDetectionStrategy::Default => "Default",
                };
                definition_map.set(
                    "changeDetection",
                    Some(o::import_expr(R3::change_detection_strategy()).prop(name)),
                );
            }
            R3ChangeDetectionMetadata::Expression(_) => {
                panic!("Impossible state! Change detection flag is not resolved!");
            }
        }
    }

    if meta.encapsulation != ViewEncapsulation::Emulated {
        let encap_name = match meta.encapsulation {
            ViewEncapsulation::Emulated => "Emulated",
            ViewEncapsulation::None => "None",
            ViewEncapsulation::ShadowDom => "ShadowDom",
            ViewEncapsulation::ExperimentalIsolatedShadowDom => "ExperimentalIsolatedShadowDom",
        };
        definition_map.set(
            "encapsulation",
            Some(o::import_expr(R3::view_encapsulation()).prop(encap_name)),
        );
    }

    if template.preserve_whitespaces == Some(true) {
        definition_map.set("preserveWhitespaces", Some(o::literal(true)));
    }

    match &meta.defer {
        R3ComponentDeferMetadata::PerBlock { blocks } => {
            let mut resolvers: Vec<o::Expression> = Vec::with_capacity(blocks.len());
            let mut has_resolvers = false;

            for (_, deps) in blocks {
                match deps {
                    None => resolvers.push(o::NULL_EXPR),
                    Some(expr) => {
                        resolvers.push(expr.clone());
                        has_resolvers = true;
                    }
                }
            }

            if has_resolvers {
                definition_map.set(
                    "deferBlockDependencies",
                    Some(o::literal_arr(resolvers)),
                );
            }
        }
        R3ComponentDeferMetadata::PerComponent { .. } => {
            panic!("Unsupported defer function emit mode in partial compilation");
        }
    }

    definition_map
}

fn get_template_expression(template_info: &DeclareComponentTemplateInfo) -> o::Expression {
    if let Some(inline_expr) = &template_info.inline_template_literal_expression {
        return inline_expr.clone();
    }

    if template_info.is_inline {
        return o::literal_with_type(template_info.content.as_str(), None, None);
    }

    let contents = &template_info.content;
    let file = Arc::new(ParseSourceFile::new(
        contents.clone(),
        template_info.source_url.clone(),
    ));
    let start = ParseLocation::new(Arc::clone(&file), 0, 0, 0);
    let end = compute_end_location(file, contents);
    let span = ParseSourceSpan::new(start, end);
    o::literal_with_type(contents.as_str(), None, Some(span))
}

fn compute_end_location(file: Arc<ParseSourceFile>, contents: &str) -> ParseLocation {
    let length = contents.len();
    let mut last_line_start = 0usize;
    let mut line = 0usize;
    while let Some(rel) = contents[last_line_start..].find('\n') {
        last_line_start += rel + 1;
        line += 1;
    }
    ParseLocation::new(file, length, line, length - last_line_start)
}

fn compile_used_dependencies_metadata(
    meta: &R3ComponentMetadata<R3TemplateDependencyMetadata>,
) -> Option<o::LiteralArrayExpr> {
    assert!(meta.declaration_list_emit_mode != DeclarationListEmitMode::RuntimeResolved, "Unsupported emit mode");

    let wrap_forward = meta.declaration_list_emit_mode != DeclarationListEmitMode::Direct;

    to_optional_literal_array(Some(&meta.declarations), |decl| {
        let wrap_type = |expr: &o::Expression| {
            if wrap_forward {
                generate_forward_ref(expr.clone())
            } else {
                expr.clone()
            }
        };

        match decl {
            R3TemplateDependencyMetadata::Directive(dir) => {
                let mut dir_meta = DefinitionMap::new();
                dir_meta.set(
                    "kind",
                    Some(o::literal(if dir.is_component {
                        "component"
                    } else {
                        "directive"
                    })),
                );
                dir_meta.set("type", Some(wrap_type(&dir.r#type)));
                dir_meta.set("selector", Some(o::literal(dir.selector.as_str())));
                dir_meta.set(
                    "inputs",
                    to_optional_literal_array(Some(&dir.inputs), |s| o::literal(s.as_str()))
                        .map(o::Expression::LiteralArray),
                );
                dir_meta.set(
                    "outputs",
                    to_optional_literal_array(Some(&dir.outputs), |s| o::literal(s.as_str()))
                        .map(o::Expression::LiteralArray),
                );
                dir_meta.set(
                    "exportAs",
                    to_optional_literal_array(dir.export_as.as_deref(), |s| {
                        o::literal(s.as_str())
                    })
                    .map(o::Expression::LiteralArray),
                );
                dir_meta.to_literal_map_expr()
            }
            R3TemplateDependencyMetadata::Pipe(pipe) => {
                let mut pipe_meta = DefinitionMap::new();
                pipe_meta.set("kind", Some(o::literal("pipe")));
                pipe_meta.set("type", Some(wrap_type(&pipe.r#type)));
                pipe_meta.set("name", Some(o::literal(pipe.name.as_str())));
                pipe_meta.to_literal_map_expr()
            }
            R3TemplateDependencyMetadata::NgModule(ng_module) => {
                let mut mod_meta = DefinitionMap::new();
                mod_meta.set("kind", Some(o::literal("ngmodule")));
                mod_meta.set("type", Some(wrap_type(&ng_module.r#type)));
                mod_meta.to_literal_map_expr()
            }
        }
    })
}

#[derive(Default)]
struct BlockPresenceVisitor {
    has_blocks: bool,
}

impl RecursiveVisitor for BlockPresenceVisitor {
    fn visit_deferred_block(&mut self, deferred: &DeferredBlock) {
        self.has_blocks = true;
        walk_deferred_block(self, deferred);
    }

    fn visit_deferred_block_placeholder(&mut self, _block: &DeferredBlockPlaceholder) {
        self.has_blocks = true;
    }

    fn visit_deferred_block_loading(&mut self, _block: &DeferredBlockLoading) {
        self.has_blocks = true;
    }

    fn visit_deferred_block_error(&mut self, _block: &DeferredBlockError) {
        self.has_blocks = true;
    }

    fn visit_if_block(&mut self, _block: &IfBlock) {
        self.has_blocks = true;
    }

    fn visit_if_block_branch(&mut self, _block: &IfBlockBranch) {
        self.has_blocks = true;
    }

    fn visit_for_loop_block(&mut self, _block: &ForLoopBlock) {
        self.has_blocks = true;
    }

    fn visit_for_loop_block_empty(&mut self, _block: &ForLoopBlockEmpty) {
        self.has_blocks = true;
    }

    fn visit_switch_block(&mut self, _block: &SwitchBlock) {
        self.has_blocks = true;
    }

    fn visit_switch_block_case(&mut self, _block: &SwitchBlockCase) {
        self.has_blocks = true;
    }

    fn visit_switch_block_case_group(&mut self, _block: &SwitchBlockCaseGroup) {
        self.has_blocks = true;
    }
}

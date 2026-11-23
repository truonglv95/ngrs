//! Port of `@angular/compiler/src/template/pipeline/src/phases/generate_projection_def.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/generate_projection_def.ts`

use crate::core::SelectorFlags;
use crate::directive_matching::CssSelector;
use crate::output::output_ast as o;

use super::super::super::ir;
use super::super::compilation::ComponentCompilationJob;
use super::super::conversion::{LiteralType, literal_or_array_literal};

/// Locates projection slots, populates the component's `content_selectors` literal field, populates
/// `project` slot indices, and prepends the `ProjectionDef` instruction to the root view.
pub fn generate_projection_defs(job: &mut ComponentCompilationJob<'_>) {
    // Share the constant in the pool, matching TemplateDefinitionBuilder behavior.
    let share = true;

    let mut selectors: Vec<String> = Vec::new();
    let mut projection_slot_index = 0usize;

    for unit in job.views.values_mut() {
        unit.create.for_each_mut(|op| {
            if let ir::CreateOp::Projection(proj) = op {
                selectors.push(proj.selector.clone());
                proj.projection_slot_index = projection_slot_index;
                projection_slot_index += 1;
            }
        });
    }

    if !selectors.is_empty() {
        let mut def_expr: Option<o::Expression> = None;
        if selectors.len() > 1 || selectors[0] != "*" {
            let def: Vec<LiteralType> = selectors
                .iter()
                .map(|s| {
                    if s == "*" {
                        LiteralType::String("*".to_string())
                    } else {
                        LiteralType::Array(parse_selector_to_r3_selector(s))
                    }
                })
                .collect();
            def_expr = Some(
                job.pool
                    .get_const_literal(literal_or_array_literal(LiteralType::Array(def)), share),
            );
        }

        let selectors_lit = LiteralType::Array(
            selectors
                .into_iter()
                .map(LiteralType::String)
                .collect(),
        );
        job.content_selectors = Some(
            job.pool
                .get_const_literal(literal_or_array_literal(selectors_lit), share),
        );

        job.root_mut()
            .create
            .prepend([ir::CreateOp::from(ir::create_projection_def_op(def_expr))]);
    }
}

fn parser_selector_to_simple_selector(selector: &CssSelector) -> Vec<LiteralType> {
    let element_name = match selector.element.as_deref() {
        Some(el) if !el.is_empty() && el != "*" => el.to_string(),
        _ => String::new(),
    };
    let mut out = Vec::new();
    out.push(LiteralType::String(element_name));
    for attr in &selector.attrs {
        out.push(LiteralType::String(attr.clone()));
    }
    if !selector.class_names.is_empty() {
        out.push(LiteralType::Int(i64::from(SelectorFlags::CLASS.bits())));
        for cls in &selector.class_names {
            out.push(LiteralType::String(cls.clone()));
        }
    }
    out
}

fn parser_selector_to_negative_selector(selector: &CssSelector) -> Vec<LiteralType> {
    let mut classes = Vec::new();
    if !selector.class_names.is_empty() {
        classes.push(LiteralType::Int(i64::from(SelectorFlags::CLASS.bits())));
        for cls in &selector.class_names {
            classes.push(LiteralType::String(cls.clone()));
        }
    }

    if let Some(el) = selector.element.as_deref()
        && !el.is_empty()
    {
        let mut out = Vec::new();
        out.push(LiteralType::Int(i64::from(
            SelectorFlags::NOT | SelectorFlags::ELEMENT,
        )));
        out.push(LiteralType::String(el.to_string()));
        for attr in &selector.attrs {
            out.push(LiteralType::String(attr.clone()));
        }
        out.extend(classes);
        out
    } else if !selector.attrs.is_empty() {
        let mut out = Vec::new();
        out.push(LiteralType::Int(i64::from(
            SelectorFlags::NOT | SelectorFlags::ATTRIBUTE,
        )));
        for attr in &selector.attrs {
            out.push(LiteralType::String(attr.clone()));
        }
        out.extend(classes);
        out
    } else if !selector.class_names.is_empty() {
        let mut out = Vec::new();
        out.push(LiteralType::Int(i64::from(
            SelectorFlags::NOT | SelectorFlags::CLASS,
        )));
        for cls in &selector.class_names {
            out.push(LiteralType::String(cls.clone()));
        }
        out
    } else {
        Vec::new()
    }
}

fn parser_selector_to_r3_selector(selector: &CssSelector) -> LiteralType {
    let mut positive = parser_selector_to_simple_selector(selector);
    for not_selector in &selector.not_selectors {
        positive.extend(parser_selector_to_negative_selector(not_selector));
    }
    LiteralType::Array(positive)
}

fn parse_selector_to_r3_selector(selector: &str) -> Vec<LiteralType> {
    if selector.is_empty() {
        return Vec::new();
    }
    match CssSelector::parse(selector) {
        Ok(parsed) => parsed
            .iter()
            .map(parser_selector_to_r3_selector)
            .collect(),
        Err(_) => Vec::new(),
    }
}

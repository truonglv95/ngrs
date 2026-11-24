//! Port of `@angular/compiler/src/template/pipeline/src/phases/parse_extracted_styles.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/parse_extracted_styles.ts`

use std::collections::HashMap;

use crate::core::SecurityContext;
use crate::output::output_ast as o;

use super::super::super::ir;
use super::super::compilation::CompilationJob;

const CHAR_OPEN_PAREN: u16 = 40;
const CHAR_CLOSE_PAREN: u16 = 41;
const CHAR_COLON: u16 = 58;
const CHAR_SEMICOLON: u16 = 59;
const CHAR_BACK_SLASH: u16 = 92;
const CHAR_QUOTE_NONE: u16 = 0;
const CHAR_QUOTE_DOUBLE: u16 = 34;
const CHAR_QUOTE_SINGLE: u16 = 39;

/// Parses a static HTML `style` attribute value into alternating `[key, value, key, value, ...]`
/// entries.
pub fn parse(value: &str) -> Vec<String> {
    let mut styles: Vec<String> = Vec::new();
    let utf16: Vec<u16> = value.encode_utf16().collect();

    let mut i = 0usize;
    let mut paren_depth = 0isize;
    let mut quote = CHAR_QUOTE_NONE;
    let mut value_start = 0usize;
    let mut prop_start = 0usize;
    let mut current_prop: Option<String> = None;

    while i < utf16.len() {
        let token = utf16[i];
        i += 1;
        match token {
            CHAR_OPEN_PAREN => paren_depth += 1,
            CHAR_CLOSE_PAREN => paren_depth -= 1,
            CHAR_QUOTE_SINGLE => {
                if quote == CHAR_QUOTE_NONE {
                    quote = CHAR_QUOTE_SINGLE;
                } else if quote == CHAR_QUOTE_SINGLE && utf16[i - 1] != CHAR_BACK_SLASH {
                    quote = CHAR_QUOTE_NONE;
                }
            }
            CHAR_QUOTE_DOUBLE => {
                if quote == CHAR_QUOTE_NONE {
                    quote = CHAR_QUOTE_DOUBLE;
                } else if quote == CHAR_QUOTE_DOUBLE && utf16[i - 1] != CHAR_BACK_SLASH {
                    quote = CHAR_QUOTE_NONE;
                }
            }
            CHAR_COLON => {
                if current_prop.as_deref().is_none_or(str::is_empty)
                    && paren_depth == 0
                    && quote == CHAR_QUOTE_NONE
                {
                    let raw = String::from_utf16_lossy(&utf16[prop_start..i - 1]);
                    current_prop = Some(hyphenate(raw.trim()));
                    value_start = i;
                }
            }
            CHAR_SEMICOLON => {
                if let Some(prop) = current_prop.as_deref().filter(|p| !p.is_empty())
                    && value_start > 0
                    && paren_depth == 0
                    && quote == CHAR_QUOTE_NONE
                {
                    let style_val = String::from_utf16_lossy(&utf16[value_start..i - 1])
                        .trim()
                        .to_string();
                    styles.push(prop.to_string());
                    styles.push(style_val);
                    prop_start = i;
                    value_start = 0;
                    current_prop = None;
                }
            }
            _ => {}
        }
    }

    if let Some(prop) = current_prop.filter(|p| !p.is_empty())
        && value_start > 0
    {
        let style_val = String::from_utf16_lossy(&utf16[value_start..])
            .trim()
            .to_string();
        styles.push(prop);
        styles.push(style_val);
    }

    styles
}

/// Converts camelCase segments (`/[a-z][A-Z]/g`) to kebab-case and lowercases the result.
pub fn hyphenate(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 4);
    let mut prev: Option<char> = None;
    for ch in value.chars() {
        if let Some(p) = prev
            && p.is_ascii_lowercase()
            && ch.is_ascii_uppercase()
        {
            out.push('-');
        }
        out.extend(ch.to_lowercase());
        prev = Some(ch);
    }
    out
}

fn is_structural_template_target(op: &ir::CreateOp) -> bool {
    match op {
        ir::CreateOp::Template(t) => t.template_kind == ir::TemplateKind::Structural,
        ir::CreateOp::ConditionalCreate(c) => c.template_kind == ir::TemplateKind::Structural,
        ir::CreateOp::ConditionalBranchCreate(c) => c.template_kind == ir::TemplateKind::Structural,
        _ => false,
    }
}

/// Parses extracted static `style` and `class` attributes into individual `StyleProperty` and
/// `ClassName` `ExtractedAttributeOp`s.
pub fn parse_extracted_styles(job: &mut (impl CompilationJob + ?Sized)) {
    let mut structural_targets: HashMap<ir::XrefId, bool> = HashMap::new();

    for unit in job.units() {
        for op in unit.create() {
            if ir::is_element_or_container_op(op)
                && let Some(slot_op) = op.as_consumes_slot()
            {
                structural_targets.insert(slot_op.xref(), is_structural_template_target(op));
            }
        }
    }

    for unit in job.units_mut() {
        let create_ids = unit.create().ids();
        for op_id in create_ids {
            let extracted_info = match &unit.create()[op_id] {
                ir::CreateOp::ExtractedAttribute(attr)
                    if attr.binding_kind == ir::BindingKind::Attribute =>
                {
                    if let Some(o::Expression::Literal(lit)) = &attr.expression
                        && let o::LiteralValue::String(val) = &lit.value
                    {
                        Some((attr.target, attr.name.clone(), val.clone()))
                    } else {
                        None
                    }
                }
                _ => None,
            };

            let Some((target, name, str_val)) = extracted_info else {
                continue;
            };

            if structural_targets.get(&target).copied().unwrap_or(false) {
                continue;
            }

            if name == "style" {
                let parsed_styles = parse(&str_val);
                let mut i = 0;
                while i + 1 < parsed_styles.len() {
                    unit.create_mut().insert_before(
                        op_id,
                        ir::create_extracted_attribute_op(
                            target,
                            ir::BindingKind::StyleProperty,
                            None,
                            parsed_styles[i].clone(),
                            Some(o::literal(parsed_styles[i + 1].clone())),
                            None,
                            None,
                            SecurityContext::Style,
                        ),
                    );
                    i += 2;
                }
                unit.create_mut().remove(op_id);
            } else if name == "class" {
                let trimmed = str_val.trim();
                let parsed_classes: Vec<&str> = if trimmed.is_empty() {
                    vec![""]
                } else {
                    trimmed.split_whitespace().collect()
                };
                for parsed_class in parsed_classes {
                    unit.create_mut().insert_before(
                        op_id,
                        ir::create_extracted_attribute_op(
                            target,
                            ir::BindingKind::ClassName,
                            None,
                            parsed_class,
                            None,
                            None,
                            None,
                            SecurityContext::None,
                        ),
                    );
                }
                unit.create_mut().remove(op_id);
            }
        }
    }
}

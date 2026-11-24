//! `numericCssPropertyRequiresUnit` (`NG8119`): detects non-zero numeric literals bound to
//! dimensional CSS properties (`[style.width]="100"`) without a unit suffix (`[style.width.px]="100"`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/typecheck/extended/checks/numeric_css_property_requires_unit/index.ts`.

use ngrs_compiler::expression_parser::ast::{
    AST, BindingType, LiteralPrimitiveValue, format_js_number,
};
use ngrs_compiler::render3::r3_ast;

use crate::core::NgCompilerOptions;
use crate::diagnostics::{ErrorCode, ExtendedTemplateDiagnosticName};
use crate::reflection::ClassDeclaration;
use crate::typecheck::api::TemplateDiagnostic;
use crate::typecheck::extended::api::{
    TemplateCheck, TemplateCheckFactory, TemplateCheckNode, TemplateCheckWithVisitor,
    TemplateContext, format_extended_error,
};

/// Dimensional CSS properties that require length units for non-zero numeric values.
const CSS_LENGTH_PROPERTIES: &[&str] = &[
    // Box model & spacing
    "width",
    "height",
    "min-width",
    "min-height",
    "max-width",
    "max-height",
    "margin",
    "margin-top",
    "margin-right",
    "margin-bottom",
    "margin-left",
    "padding",
    "padding-top",
    "padding-right",
    "padding-bottom",
    "padding-left",
    // Dimensions
    "block-size",
    "inline-size",
    "min-block-size",
    "min-inline-size",
    "max-block-size",
    "max-inline-size",
    // Logical margin & padding
    "margin-block",
    "margin-block-start",
    "margin-block-end",
    "margin-inline",
    "margin-inline-start",
    "margin-inline-end",
    "padding-block",
    "padding-block-start",
    "padding-block-end",
    "padding-inline",
    "padding-inline-start",
    "padding-inline-end",
    // Borders
    "border-width",
    "border-top-width",
    "border-right-width",
    "border-bottom-width",
    "border-left-width",
    "border-radius",
    "border-top-left-radius",
    "border-top-right-radius",
    "border-bottom-right-radius",
    "border-bottom-left-radius",
    "border-start-start-radius",
    "border-start-end-radius",
    "border-end-start-radius",
    "border-end-end-radius",
    "border-block-start-width",
    "border-block-end-width",
    "border-block-width",
    "border-inline-start-width",
    "border-inline-end-width",
    "border-inline-width",
    "border-spacing",
    "outline-width",
    "outline-offset",
    // Positioning
    "top",
    "right",
    "bottom",
    "left",
    "inset",
    "inset-block-start",
    "inset-block-end",
    "inset-inline-start",
    "inset-inline-end",
    // Typography & text spacing
    "font-size",
    "letter-spacing",
    "word-spacing",
    "text-indent",
    "text-decoration-thickness",
    "text-underline-offset",
    "vertical-align",
    // Gaps & columns
    "gap",
    "row-gap",
    "column-gap",
    "column-width",
    "column-rule-width",
    // Flex layout
    "flex-basis",
    // Grid layout
    "grid-template-columns",
    "grid-template-rows",
    "grid-auto-columns",
    "grid-auto-rows",
    "grid-gap",
    // Background & positioning
    "background-size",
    "background-position",
    "background-position-x",
    "background-position-y",
    "object-position",
    // Transform & visual
    "transform-origin",
    "perspective",
    "perspective-origin",
    "translate",
    // Scroll margin & padding
    "scroll-margin",
    "scroll-margin-top",
    "scroll-margin-right",
    "scroll-margin-bottom",
    "scroll-margin-left",
    "scroll-margin-block",
    "scroll-margin-block-start",
    "scroll-margin-block-end",
    "scroll-margin-inline",
    "scroll-margin-inline-start",
    "scroll-margin-inline-end",
    "scroll-padding",
    "scroll-padding-top",
    "scroll-padding-right",
    "scroll-padding-bottom",
    "scroll-padding-left",
    "scroll-padding-block",
    "scroll-padding-block-start",
    "scroll-padding-block-end",
    "scroll-padding-inline",
    "scroll-padding-inline-start",
    "scroll-padding-inline-end",
    // Motion path & scroll animations
    "offset-anchor",
    "offset-distance",
    "offset-position",
    "view-timeline-inset",
    // Other layout helpers
    "shape-margin",
];

/// Detects non-zero numeric values bound to dimensional CSS style properties without a unit suffix.
#[derive(Debug, Default)]
pub struct NumericCssPropertyRequiresUnitCheck;

impl TemplateCheckWithVisitor for NumericCssPropertyRequiresUnitCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::NumericCssPropertyRequiresUnit
    }

    fn visit_node(
        &mut self,
        ctx: &mut TemplateContext<'_>,
        _component: &ClassDeclaration,
        node: TemplateCheckNode<'_>,
    ) -> Vec<TemplateDiagnostic> {
        let TemplateCheckNode::BoundAttribute(bound) = node else {
            return Vec::new();
        };

        if bound.r#type != BindingType::Style || bound.unit.is_some() {
            return Vec::new();
        }

        let hyphenated = hyphenate(&bound.name);
        if !CSS_LENGTH_PROPERTIES.contains(&hyphenated.as_str()) {
            return Vec::new();
        }

        let Some(value) = get_numeric_value(&bound.value.ast) else {
            return Vec::new();
        };
        if value == 0.0 {
            return Vec::new();
        }

        let val_str = format_js_number(value);
        let prop = &bound.name;
        let message = format_extended_error(
            ErrorCode::NumericCssPropertyRequiresUnit,
            Some(&format!(
                "Binding a number to the CSS property '{prop}' will have no effect. \
                 CSS requires units for length values. \
                 For example, use [style.{prop}.px]=\"{val_str}\" or \
                 [style.{prop}]=\"'{val_str}px'\" instead."
            )),
        );

        ctx.make_template_diagnostic(&bound.key_span, message)
            .into_iter()
            .collect()
    }
}

impl TemplateCheck for NumericCssPropertyRequiresUnitCheck {
    fn code(&self) -> ErrorCode {
        ErrorCode::NumericCssPropertyRequiresUnit
    }

    fn run(
        &mut self,
        ctx: &mut TemplateContext<'_>,
        component: &ClassDeclaration,
        template: &[r3_ast::Node],
    ) -> Vec<TemplateDiagnostic> {
        self.run_with_visitor(ctx, component, template)
    }
}

/// Converts a camelCase style property name to kebab-case (`fontSize` -> `font-size`), matching
/// Angular's `name.replace(/[a-z][A-Z]/g, v => v.charAt(0) + '-' + v.charAt(1)).toLowerCase()`.
fn hyphenate(name: &str) -> String {
    let bytes = name.as_bytes();
    let mut out = String::with_capacity(name.len() + 4);
    let mut i = 0usize;
    while i < bytes.len() {
        if i + 1 < bytes.len()
            && bytes[i].is_ascii_lowercase()
            && bytes[i + 1].is_ascii_uppercase()
        {
            out.push(bytes[i] as char);
            out.push('-');
            out.push((bytes[i + 1] as char).to_ascii_lowercase());
            i += 2;
        } else {
            let ch = name[i..].chars().next().unwrap();
            for lower in ch.to_lowercase() {
                out.push(lower);
            }
            i += ch.len_utf8();
        }
    }
    out
}

fn get_numeric_value(ast: &AST) -> Option<f64> {
    match ast {
        AST::Unary(u) if u.operator == "-" || u.operator == "+" => {
            let inner = get_numeric_value(&u.expr)?;
            Some(if u.operator == "-" { -inner } else { inner })
        }
        AST::LiteralPrimitive(lp) => match &lp.value {
            LiteralPrimitiveValue::Number(n) => (!n.is_nan()).then_some(*n),
            LiteralPrimitiveValue::String(s) => {
                let trimmed = s.trim();
                if trimmed.is_empty() {
                    return None;
                }
                let parsed: f64 = trimmed.parse().ok()?;
                (!parsed.is_nan()).then_some(parsed)
            }
            _ => None,
        },
        _ => None,
    }
}

#[allow(clippy::unnecessary_wraps)]
fn create(_options: &NgCompilerOptions) -> Option<Box<dyn TemplateCheck>> {
    Some(Box::new(NumericCssPropertyRequiresUnitCheck))
}

/// Factory for [`NumericCssPropertyRequiresUnitCheck`] (`NG8119`).
pub const FACTORY: TemplateCheckFactory = TemplateCheckFactory::new(
    ErrorCode::NumericCssPropertyRequiresUnit,
    ExtendedTemplateDiagnosticName::NumericCssPropertyRequiresUnit,
    create,
);

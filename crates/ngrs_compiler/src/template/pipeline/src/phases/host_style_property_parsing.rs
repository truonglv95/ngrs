//! Port of `@angular/compiler/src/template/pipeline/src/phases/host_style_property_parsing.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/host_style_property_parsing.ts`

use crate::util::namespace_css_variable;

use super::super::super::ir;
use super::super::compilation::CompilationJob;

const STYLE_DOT: &str = "style.";
const CLASS_DOT: &str = "class.";
const STYLE_BANG: &str = "style!";
const CLASS_BANG: &str = "class!";
const BANG_IMPORTANT: &str = "!important";

/// Parses host style and class property bindings (`style.foo`, `style.foo.px`, `class.bar`, etc.)
/// into their normalized [`ir::BindingKind`] and unit components.
pub fn parse_host_style_properties(job: &mut (impl CompilationJob + ?Sized)) {
    let enable_css_var_namespacing = job.enable_css_var_namespacing();
    job.root_unit_mut().update_mut().for_each_mut(|op| {
        let ir::UpdateOp::Binding(binding) = op else {
            return;
        };
        if binding.binding_kind != ir::BindingKind::Property {
            return;
        }

        if let Some(stripped) = binding.name.strip_suffix(BANG_IMPORTANT) {
            binding.name = stripped.to_string();
        }

        if let Some(after_style) = binding.name.strip_prefix(STYLE_DOT) {
            binding.binding_kind = ir::BindingKind::StyleProperty;
            let normalized = if !is_css_custom_property(after_style) {
                hyphenate(after_style)
            } else if enable_css_var_namespacing {
                namespace_css_variable(after_style)
            } else {
                after_style.to_string()
            };
            let (property, suffix) = parse_property(&normalized);
            binding.name = property;
            binding.unit = suffix;
        } else if binding.name.starts_with(STYLE_BANG) {
            binding.binding_kind = ir::BindingKind::StyleProperty;
            binding.name = "style".to_string();
        } else if let Some(after_class) = binding.name.strip_prefix(CLASS_DOT) {
            binding.binding_kind = ir::BindingKind::ClassName;
            binding.name = strip_important(after_class);
        } else if let Some(after_class) = binding.name.strip_prefix(CLASS_BANG) {
            binding.binding_kind = ir::BindingKind::ClassName;
            binding.name = strip_important(after_class);
        }
    });
}

fn is_css_custom_property(name: &str) -> bool {
    name.starts_with("--")
}

fn hyphenate(value: &str) -> String {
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

fn strip_important(name: &str) -> String {
    match name.find(BANG_IMPORTANT) {
        Some(idx) if idx > 0 => name[..idx].to_string(),
        Some(_) => String::new(),
        None => name.to_string(),
    }
}

fn parse_property(name: &str) -> (String, Option<String>) {
    let stripped = strip_important(name);
    if let Some(unit_index) = stripped.rfind('.')
        && unit_index > 0
    {
        let suffix = stripped[unit_index + 1..].to_string();
        let property = stripped[..unit_index].to_string();
        (property, Some(suffix))
    } else {
        (stripped, None)
    }
}

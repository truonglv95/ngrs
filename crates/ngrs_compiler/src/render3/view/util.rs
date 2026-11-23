//! Port of `@angular/compiler/src/render3/view/util.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/view/util.ts`

use indexmap::IndexMap;

use crate::core::InputFlags;
use crate::directive_matching::CssSelector;
use crate::expression_parser::ast::BindingType;
use crate::ml_parser::tags::{is_ng_template, split_ns_name};
use crate::output::output_ast::{
    DYNAMIC_TYPE, DeclareVarStmt, Expression, INFERRED_TYPE, LiteralMapEntry, LiteralMapExpr,
    LiteralValue, ReadVarExpr, Statement, StmtModifier, literal, literal_arr, literal_with_type,
};
use crate::render3::r3_ast::{Element, Template};
use crate::render3::util::is_unsafe_object_key;
use crate::render3::view::api::R3InputMetadata;
use crate::render3::view::i18n::util::is_i18n_attribute;

/// Name of the temporary variable used during data binding.
pub const TEMPORARY_NAME: &str = "_t";

/// Name of the context parameter passed into a template function.
pub const CONTEXT_NAME: &str = "ctx";

/// Name of the `RenderFlags` parameter passed into a template function.
pub const RENDER_FLAGS: &str = "rf";

/// Lazy allocator for a temporary variable `_t`, declaring `let _t;` on first use.
pub struct TemporaryAllocator<F> {
    push_statement: F,
    name: String,
    temp: Option<ReadVarExpr>,
}

impl<F: FnMut(Statement)> TemporaryAllocator<F> {
    pub fn new(push_statement: F, name: impl Into<String>) -> Self {
        Self {
            push_statement,
            name: name.into(),
            temp: None,
        }
    }

    pub fn allocate(&mut self) -> ReadVarExpr {
        if let Some(existing) = &self.temp {
            return existing.clone();
        }
        (self.push_statement)(Statement::DeclareVar(DeclareVarStmt::new(
            TEMPORARY_NAME,
            None,
            Some(DYNAMIC_TYPE),
            StmtModifier::None,
            None,
            Vec::new(),
        )));
        let var = ReadVarExpr::new(self.name.clone());
        self.temp = Some(var.clone());
        var
    }
}

/// Creates a [`TemporaryAllocator`].
pub fn temporary_allocator<F: FnMut(Statement)>(
    push_statement: F,
    name: impl Into<String>,
) -> TemporaryAllocator<F> {
    TemporaryAllocator::new(push_statement, name)
}

/// Value convertible into an Output AST literal via [`as_literal`].
#[derive(Debug, Clone, PartialEq)]
pub enum LiteralOrArray {
    Scalar(LiteralValue),
    Array(Vec<LiteralOrArray>),
}

impl<T: Into<LiteralValue>> From<T> for LiteralOrArray {
    fn from(value: T) -> Self {
        Self::Scalar(value.into())
    }
}

impl From<crate::core::R3CssSelectorPart> for LiteralOrArray {
    fn from(part: crate::core::R3CssSelectorPart) -> Self {
        match part {
            crate::core::R3CssSelectorPart::Str(s) => Self::Scalar(LiteralValue::String(s)),
            crate::core::R3CssSelectorPart::Flags(f) => Self::Scalar(LiteralValue::Int(i64::from(f))),
        }
    }
}

impl<T: Into<LiteralOrArray>> From<Vec<T>> for LiteralOrArray {
    fn from(items: Vec<T>) -> Self {
        Self::Array(items.into_iter().map(Into::into).collect())
    }
}

/// Converts a primitive or nested array value into an Output AST literal [`Expression`].
pub fn as_literal(value: impl Into<LiteralOrArray>) -> Expression {
    match value.into() {
        LiteralOrArray::Scalar(v) => literal_with_type(v, Some(INFERRED_TYPE), None),
        LiteralOrArray::Array(items) => {
            literal_arr(items.into_iter().map(as_literal).collect())
        }
    }
}

/// Entry accepted by [`conditionally_create_directive_binding_literal`].
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum DirectiveBindingEntry {
    PublicName(String),
    Input(R3InputMetadata),
}

impl From<String> for DirectiveBindingEntry {
    fn from(s: String) -> Self {
        Self::PublicName(s)
    }
}

impl From<&str> for DirectiveBindingEntry {
    fn from(s: &str) -> Self {
        Self::PublicName(s.to_owned())
    }
}

impl From<R3InputMetadata> for DirectiveBindingEntry {
    fn from(meta: R3InputMetadata) -> Self {
        Self::Input(meta)
    }
}

/// Serializes inputs or outputs for `defineDirective` and `defineComponent`.
pub fn conditionally_create_directive_binding_literal(
    map: &IndexMap<String, DirectiveBindingEntry>,
    for_inputs: bool,
) -> Option<Expression> {
    if map.is_empty() {
        return None;
    }

    let entries: Vec<LiteralMapEntry> = map
        .iter()
        .map(|(minified_name, value)| {
            let expression_value = match value {
                DirectiveBindingEntry::PublicName(public_name) => as_literal(public_name.as_str()),
                DirectiveBindingEntry::Input(input_meta) => {
                    let declared_name = &input_meta.class_property_name;
                    let public_name = &input_meta.binding_property_name;
                    let different_declaring_name = public_name != declared_name;
                    let has_decorator_input_transform = input_meta.transform_function.is_some();

                    let mut flags: u8 = InputFlags::None.bits();
                    if input_meta.is_signal {
                        flags = flags | InputFlags::SignalBased;
                    }
                    if has_decorator_input_transform {
                        flags = flags | InputFlags::HasDecoratorInputTransform;
                    }

                    if for_inputs
                        && (different_declaring_name
                            || has_decorator_input_transform
                            || flags != InputFlags::None.bits())
                    {
                        let mut result = vec![literal(i64::from(flags)), as_literal(public_name.as_str())];
                        if different_declaring_name || has_decorator_input_transform {
                            result.push(as_literal(declared_name.as_str()));
                            if let Some(transform_fn) = &input_meta.transform_function {
                                result.push(transform_fn.clone());
                            }
                        }
                        literal_arr(result)
                    } else {
                        as_literal(public_name.as_str())
                    }
                }
            };

            LiteralMapEntry::property(
                minified_name.clone(),
                expression_value,
                is_unsafe_object_key(minified_name),
            )
        })
        .collect();

    Some(Expression::LiteralMap(LiteralMapExpr::new(
        entries, None, None,
    )))
}

/// Object-literal builder used during codegen of Render3 definition objects (`DefinitionMap`).
#[derive(Debug, Clone, Default)]
pub struct DefinitionMap {
    pub values: Vec<(String, Expression, bool)>,
}

impl DefinitionMap {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&mut self, key: impl Into<String>, value: Option<Expression>) {
        let Some(value) = value else {
            return;
        };
        let key = key.into();
        if let Some(existing) = self.values.iter_mut().find(|(k, _, _)| *k == key) {
            existing.1 = value;
        } else {
            self.values.push((key, value, false));
        }
    }

    pub fn to_literal_map(&self) -> LiteralMapExpr {
        let entries = self
            .values
            .iter()
            .map(|(k, v, quoted)| LiteralMapEntry::property(k.clone(), v.clone(), *quoted))
            .collect();
        LiteralMapExpr::new(entries, None, None)
    }

    pub fn to_literal_map_expr(&self) -> Expression {
        Expression::LiteralMap(self.to_literal_map())
    }
}

/// Borrowed reference to either an [`Element`] or [`Template`] for directive matching.
#[derive(Debug, Clone, Copy)]
pub enum ElementOrTemplateRef<'a> {
    Element(&'a Element),
    Template(&'a Template),
}

impl<'a> From<&'a Element> for ElementOrTemplateRef<'a> {
    fn from(el: &'a Element) -> Self {
        Self::Element(el)
    }
}

impl<'a> From<&'a Template> for ElementOrTemplateRef<'a> {
    fn from(tpl: &'a Template) -> Self {
        Self::Template(tpl)
    }
}

/// Creates a [`CssSelector`] from an [`Element`] or [`Template`] AST node.
pub fn create_css_selector_from_node<'a>(
    node: impl Into<ElementOrTemplateRef<'a>>,
) -> CssSelector {
    let node = node.into();
    let element_name = match node {
        ElementOrTemplateRef::Element(el) => el.name.as_str(),
        ElementOrTemplateRef::Template(_) => "ng-template",
    };
    let attributes = get_attrs_for_directive_matching(node);
    let mut css_selector = CssSelector::new();
    let element_name_no_ns = split_ns_name(element_name, true).1;

    css_selector.set_element(Some(element_name_no_ns));

    for (name, value) in attributes {
        let name_no_ns = split_ns_name(&name, true).1;
        css_selector.add_attribute(name_no_ns, &value);
        if name.eq_ignore_ascii_case("class") {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                css_selector.add_class_name("");
            } else {
                for class_name in trimmed.split_whitespace() {
                    css_selector.add_class_name(class_name);
                }
            }
        }
    }

    css_selector
}

fn get_attrs_for_directive_matching(el_or_tpl: ElementOrTemplateRef<'_>) -> IndexMap<String, String> {
    let mut attributes_map: IndexMap<String, String> = IndexMap::new();

    match el_or_tpl {
        ElementOrTemplateRef::Template(tpl)
            if tpl.tag_name.as_deref().is_none_or(|t| !is_ng_template(t)) =>
        {
            for attr in &tpl.template_attrs {
                attributes_map.insert(attr.name().to_string(), String::new());
            }
        }
        ElementOrTemplateRef::Template(tpl) => {
            for a in &tpl.attributes {
                if !is_i18n_attribute(&a.name) {
                    attributes_map.insert(a.name.clone(), a.value.clone());
                }
            }
            for i in &tpl.inputs {
                if i.r#type == BindingType::Property || i.r#type == BindingType::TwoWay {
                    attributes_map.insert(i.name.clone(), String::new());
                }
            }
            for o in &tpl.outputs {
                attributes_map.insert(o.name.clone(), String::new());
            }
        }
        ElementOrTemplateRef::Element(el) => {
            for a in &el.attributes {
                if !is_i18n_attribute(&a.name) {
                    attributes_map.insert(a.name.clone(), a.value.clone());
                }
            }
            for i in &el.inputs {
                if i.r#type == BindingType::Property || i.r#type == BindingType::TwoWay {
                    attributes_map.insert(i.name.clone(), String::new());
                }
            }
            for o in &el.outputs {
                attributes_map.insert(o.name.clone(), String::new());
            }
        }
    }

    attributes_map
}

//! Port of `@angular/compiler/src/template/pipeline/src/phases/const_collection.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/phases/const_collection.ts`

use indexmap::IndexMap;
use rustc_hash::FxBuildHasher;
use smallvec::SmallVec;

use crate::core::{AttributeMarker, SelectorFlags};
use crate::directive_matching::CssSelector;
use crate::output::output_ast as o;
use crate::template::pipeline::ir;
use crate::template::pipeline::src::compilation::{
    CompilationJob, ComponentCompilationJob, HostBindingCompilationJob,
};
use crate::template::pipeline::src::conversion::{LiteralType, literal_or_array_literal};

type ElementAttrMap = IndexMap<ir::XrefId, ElementAttributes, FxBuildHasher>;

/// Trait enabling [`collect_element_consts`] to dispatch to either [`ComponentCompilationJob`] or
/// [`HostBindingCompilationJob`] (matching `job instanceof ComponentCompilationJob` vs
/// `job instanceof HostBindingCompilationJob` in TypeScript).
pub trait ConstCollectionJob: CompilationJob {
    fn serialize_element_consts(&mut self, all_element_attributes: &ElementAttrMap);
}

fn add_const_to_vec(
    consts: &mut Vec<o::Expression>,
    new_const: o::Expression,
) -> ir::ConstIndex {
    for (idx, existing) in consts.iter().enumerate() {
        if ir::ir_expr_is_equivalent(existing, &new_const) {
            return ir::ConstIndex::from(idx);
        }
    }
    let idx = consts.len();
    consts.push(new_const);
    ir::ConstIndex::from(idx)
}

#[inline]
fn get_const_index_in_vec(
    consts: &mut Vec<o::Expression>,
    all_element_attributes: &ElementAttrMap,
    xref: ir::XrefId,
) -> Option<ir::ConstIndex> {
    let attributes = all_element_attributes.get(&xref)?;
    let attr_array = serialize_attributes(attributes);
    if !attr_array.entries.is_empty() {
        Some(add_const_to_vec(consts, o::Expression::LiteralArray(attr_array)))
    } else {
        None
    }
}

impl ConstCollectionJob for ComponentCompilationJob<'_> {
    fn serialize_element_consts(&mut self, all_element_attributes: &ElementAttrMap) {
        if all_element_attributes.is_empty() {
            return;
        }
        let ComponentCompilationJob {
            views,
            pool,
            consts,
            ..
        } = self;
        for view in views.values_mut() {
            view.create.for_each_mut(|op| match op {
                ir::CreateOp::Projection(proj) => {
                    if let Some(attributes) = all_element_attributes.get(&proj.xref) {
                        let attr_array = serialize_attributes(attributes);
                        if !attr_array.entries.is_empty() {
                            proj.attributes = Some(
                                pool.get_const_literal(o::Expression::LiteralArray(attr_array), true),
                            );
                        }
                    }
                }
                ir::CreateOp::Element(el) => {
                    el.attributes = get_const_index_in_vec(consts, all_element_attributes, el.xref);
                }
                ir::CreateOp::ElementStart(el) => {
                    el.attributes = get_const_index_in_vec(consts, all_element_attributes, el.xref);
                }
                ir::CreateOp::Container(c) => {
                    c.attributes = get_const_index_in_vec(consts, all_element_attributes, c.xref);
                }
                ir::CreateOp::ContainerStart(c) => {
                    c.attributes = get_const_index_in_vec(consts, all_element_attributes, c.xref);
                }
                ir::CreateOp::Template(t) => {
                    t.attributes = get_const_index_in_vec(consts, all_element_attributes, t.xref);
                }
                ir::CreateOp::ConditionalCreate(c) => {
                    c.attributes = get_const_index_in_vec(consts, all_element_attributes, c.xref);
                }
                ir::CreateOp::ConditionalBranchCreate(c) => {
                    c.attributes = get_const_index_in_vec(consts, all_element_attributes, c.xref);
                }
                ir::CreateOp::BoundaryCreate(b) => {
                    b.attributes = get_const_index_in_vec(consts, all_element_attributes, b.xref);
                }
                ir::CreateOp::RepeaterCreate(rep) => {
                    rep.attributes =
                        get_const_index_in_vec(consts, all_element_attributes, rep.xref);
                    if let Some(empty_view) = rep.empty_view {
                        rep.empty_attributes =
                            get_const_index_in_vec(consts, all_element_attributes, empty_view);
                    }
                }
                _ => {}
            });
        }
    }
}

impl ConstCollectionJob for HostBindingCompilationJob<'_> {
    fn serialize_element_consts(&mut self, all_element_attributes: &ElementAttrMap) {
        for (&xref, attributes) in all_element_attributes {
            assert_eq!(
                xref, self.root.xref,
                "An attribute would be const collected into the host binding's template function, but is not associated with the root xref."
            );
            let attr_array = serialize_attributes(attributes);
            if !attr_array.entries.is_empty() {
                self.root.attributes = Some(attr_array);
            }
        }
    }
}

/// Converts the semantic attributes of element-like operations (elements, templates) into constant
/// array expressions, and lifts them into the overall component `consts`.
pub fn collect_element_consts<J: ConstCollectionJob + ?Sized>(job: &mut J) {
    let all_element_attributes = extract_all_element_attributes(job);
    job.serialize_element_consts(&all_element_attributes);
}

/// Convenience entry point specialized for [`ComponentCompilationJob`].
pub fn collect_element_consts_for_component(job: &mut ComponentCompilationJob<'_>) {
    let mut all_element_attributes: ElementAttrMap = IndexMap::with_hasher(FxBuildHasher);
    for view in job.views.values_mut() {
        let has_extracted = view
            .create
            .iter()
            .any(|op| matches!(op, ir::CreateOp::ExtractedAttribute(_)));
        if !has_extracted {
            continue;
        }
        let ids = view.create.ids();
        for op_id in ids {
            if matches!(&view.create[op_id], ir::CreateOp::ExtractedAttribute(_)) {
                let ir::CreateOp::ExtractedAttribute(op) = view.create.remove(op_id) else {
                    unreachable!()
                };
                let attributes = all_element_attributes.entry(op.target).or_default();
                attributes.add(
                    op.binding_kind,
                    &op.name,
                    op.expression,
                    op.namespace.as_deref(),
                    op.trusted_value_fn,
                );
            }
        }
    }
    job.serialize_element_consts(&all_element_attributes);
}

/// Convenience entry point specialized for [`HostBindingCompilationJob`].
pub fn collect_element_consts_for_host(job: &mut HostBindingCompilationJob<'_>) {
    collect_element_consts(job);
}

fn extract_all_element_attributes<J: CompilationJob + ?Sized>(job: &mut J) -> ElementAttrMap {
    let mut all_element_attributes: ElementAttrMap = IndexMap::with_hasher(FxBuildHasher);
    for unit in job.units_mut() {
        let ids = unit.create().ids();
        for op_id in ids {
            if matches!(&unit.create()[op_id], ir::CreateOp::ExtractedAttribute(_)) {
                let ir::CreateOp::ExtractedAttribute(op) = unit.create_mut().remove(op_id) else {
                    unreachable!()
                };
                let attributes = all_element_attributes.entry(op.target).or_default();
                attributes.add(
                    op.binding_kind,
                    &op.name,
                    op.expression,
                    op.namespace.as_deref(),
                    op.trusted_value_fn,
                );
            }
        }
    }
    all_element_attributes
}

/// Container for all of the various kinds of attributes which are applied on an element.
#[derive(Debug, Default)]
pub struct ElementAttributes {
    known: SmallVec<[(ir::BindingKind, String); 4]>,
    attributes: Vec<o::Expression>,
    classes: Vec<o::Expression>,
    styles: Vec<o::Expression>,
    property_bindings: Vec<o::Expression>,
    template: Vec<o::Expression>,
    i18n: Vec<o::Expression>,
    other_bindings: Vec<o::Expression>,
    project_as: Option<String>,
}

impl ElementAttributes {
    fn attributes(&self) -> &[o::Expression] {
        &self.attributes
    }

    fn classes(&self) -> &[o::Expression] {
        &self.classes
    }

    fn styles(&self) -> &[o::Expression] {
        &self.styles
    }

    fn bindings(&self) -> &[o::Expression] {
        &self.property_bindings
    }

    fn template(&self) -> &[o::Expression] {
        &self.template
    }

    fn i18n(&self) -> &[o::Expression] {
        &self.i18n
    }

    fn is_known(&mut self, kind: ir::BindingKind, name: &str) -> bool {
        if self.known.iter().any(|(k, n)| *k == kind && n == name) {
            return true;
        }
        self.known.push((kind, name.to_string()));
        false
    }

    fn add(
        &mut self,
        kind: ir::BindingKind,
        name: &str,
        value: Option<o::Expression>,
        namespace: Option<&str>,
        trusted_value_fn: Option<o::Expression>,
    ) {
        let allow_duplicates = matches!(
            kind,
            ir::BindingKind::Attribute
                | ir::BindingKind::ClassName
                | ir::BindingKind::StyleProperty
        );
        if !allow_duplicates && self.is_known(kind, name) {
            return;
        }

        if name == "ngProjectAs" {
            let Some(o::Expression::Literal(ref lit)) = value else {
                panic!("ngProjectAs must have a string literal value");
            };
            if matches!(lit.value, o::LiteralValue::Null | o::LiteralValue::Undefined) {
                panic!("ngProjectAs must have a string literal value");
            }
            self.project_as = Some(lit.value.to_string());
        }

        let name_literals = get_attribute_name_literals(namespace, name);
        let array = self.array_for(kind);
        array.extend(name_literals);

        if kind == ir::BindingKind::Attribute || kind == ir::BindingKind::StyleProperty {
            let value = value
                .expect("Attribute, i18n attribute, & style element attributes must have a value");
            if let Some(trusted_fn) = trusted_value_fn
                && let o::Expression::Literal(ref lit) = value
                && let o::LiteralValue::String(ref s) = lit.value
            {
                array.push(o::Expression::TaggedTemplateLiteral(
                    o::TaggedTemplateLiteralExpr::new(
                        trusted_fn,
                        o::TemplateLiteralExpr::new(
                            vec![o::TemplateLiteralElementExpr::new(s.clone(), None, None)],
                            Vec::new(),
                        ),
                        None,
                        lit.source_span.clone(),
                    ),
                ));
            } else {
                array.push(value);
            }
        }
    }

    fn array_for(&mut self, kind: ir::BindingKind) -> &mut Vec<o::Expression> {
        match kind {
            ir::BindingKind::Attribute => &mut self.attributes,
            ir::BindingKind::ClassName => &mut self.classes,
            ir::BindingKind::StyleProperty => &mut self.styles,
            ir::BindingKind::Property | ir::BindingKind::TwoWayProperty => {
                &mut self.property_bindings
            }
            ir::BindingKind::Template => &mut self.template,
            ir::BindingKind::I18n => &mut self.i18n,
            _ => &mut self.other_bindings,
        }
    }
}

/// Gets an array of literal expressions representing the attribute's namespaced name.
fn get_attribute_name_literals(namespace: Option<&str>, name: &str) -> Vec<o::Expression> {
    let name_literal = o::literal(name);
    if let Some(ns) = namespace
        && !ns.is_empty()
    {
        vec![
            o::literal(i64::from(AttributeMarker::NamespaceURI as u8)),
            o::literal(ns),
            name_literal,
        ]
    } else {
        vec![name_literal]
    }
}

/// Serializes an [`ElementAttributes`] object into an [`o::LiteralArrayExpr`].
fn serialize_attributes(attrs: &ElementAttributes) -> o::LiteralArrayExpr {
    let mut attr_array: Vec<o::Expression> = attrs.attributes().to_vec();

    if let Some(ref project_as) = attrs.project_as {
        let parsed = parse_selector_to_r3_selector(project_as);
        let selector_expr = match parsed.into_iter().next() {
            Some(first_selector) => literal_or_array_literal(LiteralType::Array(first_selector)),
            None => o::literal(o::LiteralValue::Undefined),
        };
        attr_array.push(o::literal(i64::from(AttributeMarker::ProjectAs as u8)));
        attr_array.push(selector_expr);
    }
    if !attrs.classes().is_empty() {
        attr_array.push(o::literal(i64::from(AttributeMarker::Classes as u8)));
        attr_array.extend_from_slice(attrs.classes());
    }
    if !attrs.styles().is_empty() {
        attr_array.push(o::literal(i64::from(AttributeMarker::Styles as u8)));
        attr_array.extend_from_slice(attrs.styles());
    }
    if !attrs.bindings().is_empty() {
        attr_array.push(o::literal(i64::from(AttributeMarker::Bindings as u8)));
        attr_array.extend_from_slice(attrs.bindings());
    }
    if !attrs.template().is_empty() {
        attr_array.push(o::literal(i64::from(AttributeMarker::Template as u8)));
        attr_array.extend_from_slice(attrs.template());
    }
    if !attrs.i18n().is_empty() {
        attr_array.push(o::literal(i64::from(AttributeMarker::I18n as u8)));
        attr_array.extend_from_slice(attrs.i18n());
    }

    o::LiteralArrayExpr::new(attr_array, None, None)
}

fn selector_to_simple_selector(selector: &CssSelector) -> Vec<LiteralType> {
    let element_name = match selector.element.as_deref() {
        Some(el) if !el.is_empty() && el != "*" => el,
        _ => "",
    };
    let mut out: Vec<LiteralType> = Vec::new();
    out.push(LiteralType::String(element_name.to_string()));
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

fn selector_to_negative_selector(selector: &CssSelector) -> Vec<LiteralType> {
    let mut classes: Vec<LiteralType> = Vec::new();
    if !selector.class_names.is_empty() {
        classes.push(LiteralType::Int(i64::from(SelectorFlags::CLASS.bits())));
        for cls in &selector.class_names {
            classes.push(LiteralType::String(cls.clone()));
        }
    }

    if let Some(ref el) = selector.element
        && !el.is_empty()
    {
        let mut out = vec![
            LiteralType::Int(i64::from(SelectorFlags::NOT | SelectorFlags::ELEMENT)),
            LiteralType::String(el.clone()),
        ];
        for attr in &selector.attrs {
            out.push(LiteralType::String(attr.clone()));
        }
        out.extend(classes);
        out
    } else if !selector.attrs.is_empty() {
        let mut out = vec![LiteralType::Int(i64::from(
            SelectorFlags::NOT | SelectorFlags::ATTRIBUTE,
        ))];
        for attr in &selector.attrs {
            out.push(LiteralType::String(attr.clone()));
        }
        out.extend(classes);
        out
    } else if !selector.class_names.is_empty() {
        let mut out = vec![LiteralType::Int(i64::from(
            SelectorFlags::NOT | SelectorFlags::CLASS,
        ))];
        for cls in &selector.class_names {
            out.push(LiteralType::String(cls.clone()));
        }
        out
    } else {
        Vec::new()
    }
}

fn parse_selector_to_r3_selector(selector: &str) -> Vec<Vec<LiteralType>> {
    if selector.is_empty() {
        return Vec::new();
    }
    let Ok(parsed) = CssSelector::parse(selector) else {
        return Vec::new();
    };
    parsed
        .into_iter()
        .map(|sel| {
            let mut r3_sel = selector_to_simple_selector(&sel);
            for not_sel in &sel.not_selectors {
                r3_sel.extend(selector_to_negative_selector(not_sel));
            }
            r3_sel
        })
        .collect()
}

//! Port of `@angular/compiler/src/template/pipeline/src/compilation.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/compilation.ts`

use std::collections::HashMap;

use indexmap::IndexMap;

use crate::constant_pool::ConstantPool;
use crate::directive_matching::SelectorlessMatcher;
use crate::output::output_ast as o;
use crate::render3::r3_ast as t;
use crate::render3::view::api::{R3ComponentDeferMetadata, R3ForeignComponentMetadata};

use super::super::ir;

/// Distinguishes template vs host-binding compilation jobs (or phases running on both).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompilationJobKind {
    Tmpl,
    Host,
    Both,
}

/// Possible modes in which a component's template can be compiled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TemplateCompilationMode {
    /// Supports the full instruction set, including directives.
    #[default]
    Full,
    /// Uses a narrower instruction set that doesn't support directives and allows optimizations.
    DomOnly,
}

/// Borrowed reference to any [`ir::CreateOp`] or [`ir::UpdateOp`] yielded by [`CompilationUnit::iter_ops`].
#[derive(Debug, Clone, Copy)]
pub enum AnyOpRef<'a> {
    Create(&'a ir::CreateOp),
    Update(&'a ir::UpdateOp),
}

/// Value stored in [`ViewCompilationUnit::context_variables`] (`string | number` in TypeScript).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ContextVariableValue {
    Property(String),
    Index(usize),
}

impl From<&str> for ContextVariableValue {
    fn from(s: &str) -> Self {
        Self::Property(s.to_string())
    }
}

impl From<String> for ContextVariableValue {
    fn from(s: String) -> Self {
        Self::Property(s)
    }
}

impl From<usize> for ContextVariableValue {
    fn from(idx: usize) -> Self {
        Self::Index(idx)
    }
}

/// Trait shared by [`ViewCompilationUnit`] and [`HostBindingCompilationUnit`].
pub trait CompilationUnit {
    fn xref(&self) -> ir::XrefId;
    fn create(&self) -> &ir::OpList<ir::CreateOp>;
    fn create_mut(&mut self) -> &mut ir::OpList<ir::CreateOp>;
    fn update(&self) -> &ir::OpList<ir::UpdateOp>;
    fn update_mut(&mut self) -> &mut ir::OpList<ir::UpdateOp>;
    fn functions(&self) -> &[ir::ArrowFunctionExpr];
    fn functions_mut(&mut self) -> &mut Vec<ir::ArrowFunctionExpr>;
    fn fn_name(&self) -> Option<&str>;
    fn set_fn_name(&mut self, name: Option<String>);
    fn vars(&self) -> Option<usize>;
    fn set_vars(&mut self, vars: Option<usize>);

    /// Iterates over all operations in this unit, including nested arrow function ops, listener
    /// handler ops, and repeater trackBy ops (matching `CompilationUnit.ops()` in TypeScript).
    fn iter_ops(&self) -> Vec<AnyOpRef<'_>> {
        let mut out = Vec::new();
        for func in self.functions() {
            for op in &func.ops {
                out.push(AnyOpRef::Update(op));
            }
        }
        for op in self.create() {
            out.push(AnyOpRef::Create(op));
            match op {
                ir::CreateOp::Listener(l) => {
                    for handler_op in &l.handler_ops {
                        out.push(AnyOpRef::Update(handler_op));
                    }
                }
                ir::CreateOp::Animation(a) => {
                    for handler_op in &a.handler_ops {
                        out.push(AnyOpRef::Update(handler_op));
                    }
                }
                ir::CreateOp::AnimationListener(l) => {
                    for handler_op in &l.handler_ops {
                        out.push(AnyOpRef::Update(handler_op));
                    }
                }
                ir::CreateOp::TwoWayListener(l) => {
                    for handler_op in &l.handler_ops {
                        out.push(AnyOpRef::Update(handler_op));
                    }
                }
                ir::CreateOp::RepeaterCreate(r) => {
                    if let Some(track_ops) = &r.track_by_ops {
                        for track_op in track_ops {
                            out.push(AnyOpRef::Update(track_op));
                        }
                    }
                }
                _ => {}
            }
        }
        for op in self.update() {
            out.push(AnyOpRef::Update(op));
        }
        out
    }
}

/// Feature presence flags recorded during template/host ingestion so [`super::emit::TransformJob`]
/// can skip provably no-op IR phases without scanning empty/irrelevant op lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::struct_excessive_bools)]
pub struct TemplateJobFeatures {
    pub has_i18n: bool,
    pub has_defer: bool,
    pub has_let: bool,
    pub has_boundary: bool,
    pub has_foreign_component: bool,
    pub has_ng_content: bool,
    pub has_non_html_namespace: bool,
    pub has_animations: bool,
    pub has_non_bindable: bool,
    pub has_two_way: bool,
    pub has_pipes: bool,
    pub has_variadic_pipes: bool,
    pub has_regex: bool,
    pub has_arrow_fn: bool,
    pub has_any_cast: bool,
    pub has_safe_nav_migration: bool,
    pub has_safe_reads: bool,
}

impl TemplateJobFeatures {
    /// Conservative default enabling all pipeline phases (for synthetic unit tests that construct
    /// `ComponentCompilationJob` / `HostBindingCompilationJob` directly without `ingest`).
    #[inline]
    pub const fn all_enabled() -> Self {
        Self {
            has_i18n: true,
            has_defer: true,
            has_let: true,
            has_boundary: true,
            has_foreign_component: true,
            has_ng_content: true,
            has_non_html_namespace: true,
            has_animations: true,
            has_non_bindable: true,
            has_two_way: true,
            has_pipes: true,
            has_variadic_pipes: true,
            has_regex: true,
            has_arrow_fn: true,
            has_any_cast: true,
            has_safe_nav_migration: true,
            has_safe_reads: true,
        }
    }

    /// Empty feature set initialized at the start of `ingest_component` / `ingest_host_binding`.
    #[inline]
    pub const fn none() -> Self {
        Self {
            has_i18n: false,
            has_defer: false,
            has_let: false,
            has_boundary: false,
            has_foreign_component: false,
            has_ng_content: false,
            has_non_html_namespace: false,
            has_animations: false,
            has_non_bindable: false,
            has_two_way: false,
            has_pipes: false,
            has_variadic_pipes: false,
            has_regex: false,
            has_arrow_fn: false,
            has_any_cast: false,
            has_safe_nav_migration: false,
            has_safe_reads: false,
        }
    }
}

impl Default for TemplateJobFeatures {
    fn default() -> Self {
        Self::all_enabled()
    }
}

/// Trait shared by [`ComponentCompilationJob`] and [`HostBindingCompilationJob`].
pub trait CompilationJob {
    fn component_name(&self) -> &str;
    fn pool(&self) -> &ConstantPool;
    fn pool_mut(&mut self) -> &mut ConstantPool;
    fn mode(&self) -> TemplateCompilationMode;
    fn legacy_optional_chaining(&self) -> bool;
    fn enable_css_var_namespacing(&self) -> bool {
        false
    }
    fn kind(&self) -> CompilationJobKind;
    fn fn_suffix(&self) -> &str;
    fn root_xref(&self) -> ir::XrefId;
    fn root_unit(&self) -> &dyn CompilationUnit;
    fn root_unit_mut(&mut self) -> &mut dyn CompilationUnit;
    fn unit(&self, xref: ir::XrefId) -> Option<&dyn CompilationUnit>;
    fn unit_mut(&mut self, xref: ir::XrefId) -> Option<&mut dyn CompilationUnit>;
    fn allocate_xref_id(&mut self) -> ir::XrefId;
    fn units(&self) -> Box<dyn Iterator<Item = &dyn CompilationUnit> + '_>;
    fn units_mut(&mut self) -> Box<dyn Iterator<Item = &mut dyn CompilationUnit> + '_>;
    fn features(&self) -> &TemplateJobFeatures;
    fn features_mut(&mut self) -> &mut TemplateJobFeatures;
}

/// Compilation-in-progress of an individual view (root or embedded) within a component template.
#[derive(Debug, Clone)]
pub struct ViewCompilationUnit {
    pub xref: ir::XrefId,
    pub parent: Option<ir::XrefId>,
    pub create: ir::OpList<ir::CreateOp>,
    pub update: ir::OpList<ir::UpdateOp>,
    pub functions: Vec<ir::ArrowFunctionExpr>,
    pub fn_name: Option<String>,
    pub vars: Option<usize>,
    pub decls: Option<usize>,
    pub context_variables: IndexMap<String, ContextVariableValue>,
    pub aliases: Vec<ir::AliasVariable>,
}

impl ViewCompilationUnit {
    pub fn new(xref: ir::XrefId, parent: Option<ir::XrefId>) -> Self {
        Self {
            xref,
            parent,
            create: ir::OpList::new(),
            update: ir::OpList::new(),
            functions: Vec::new(),
            fn_name: None,
            vars: None,
            decls: None,
            context_variables: IndexMap::new(),
            aliases: Vec::new(),
        }
    }
}

impl CompilationUnit for ViewCompilationUnit {
    fn xref(&self) -> ir::XrefId {
        self.xref
    }
    fn create(&self) -> &ir::OpList<ir::CreateOp> {
        &self.create
    }
    fn create_mut(&mut self) -> &mut ir::OpList<ir::CreateOp> {
        &mut self.create
    }
    fn update(&self) -> &ir::OpList<ir::UpdateOp> {
        &self.update
    }
    fn update_mut(&mut self) -> &mut ir::OpList<ir::UpdateOp> {
        &mut self.update
    }
    fn functions(&self) -> &[ir::ArrowFunctionExpr] {
        &self.functions
    }
    fn functions_mut(&mut self) -> &mut Vec<ir::ArrowFunctionExpr> {
        &mut self.functions
    }
    fn fn_name(&self) -> Option<&str> {
        self.fn_name.as_deref()
    }
    fn set_fn_name(&mut self, name: Option<String>) {
        self.fn_name = name;
    }
    fn vars(&self) -> Option<usize> {
        self.vars
    }
    fn set_vars(&mut self, vars: Option<usize>) {
        self.vars = vars;
    }
}

/// Compilation-in-progress of a whole component's template, including the main view and all
/// embedded views.
#[derive(Debug)]
pub struct ComponentCompilationJob<'a> {
    pub component_name: String,
    pub pool: &'a mut ConstantPool,
    pub mode: TemplateCompilationMode,
    pub relative_context_file_path: String,
    pub i18n_use_external_ids: bool,
    pub defer_meta: R3ComponentDeferMetadata,
    pub all_deferrable_deps_fn: Option<o::ReadVarExpr>,
    pub relative_template_path: Option<String>,
    pub enable_debug_locations: bool,
    pub legacy_optional_chaining: bool,
    pub foreign_imports: Option<Vec<R3ForeignComponentMetadata>>,
    foreign_matcher: Option<SelectorlessMatcher<R3ForeignComponentMetadata>>,
    next_xref_id: u32,
    pub root_xref: ir::XrefId,
    pub views: IndexMap<ir::XrefId, ViewCompilationUnit>,
    pub content_selectors: Option<o::Expression>,
    pub consts: Vec<o::Expression>,
    pub consts_initializers: Vec<o::Statement>,
    pub features: TemplateJobFeatures,
}

impl<'a> ComponentCompilationJob<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        component_name: impl Into<String>,
        pool: &'a mut ConstantPool,
        mode: TemplateCompilationMode,
        relative_context_file_path: impl Into<String>,
        i18n_use_external_ids: bool,
        defer_meta: R3ComponentDeferMetadata,
        all_deferrable_deps_fn: Option<o::ReadVarExpr>,
        relative_template_path: Option<String>,
        enable_debug_locations: bool,
        legacy_optional_chaining: bool,
        foreign_imports: Option<Vec<R3ForeignComponentMetadata>>,
    ) -> Self {
        let root_xref = ir::XrefId::new(0);
        let next_xref_id = 1;
        let mut views = IndexMap::new();
        views.insert(root_xref, ViewCompilationUnit::new(root_xref, None));

        let foreign_matcher = match &foreign_imports {
            Some(imports) if !imports.is_empty() => {
                let mut registry: HashMap<String, Vec<R3ForeignComponentMetadata>> = HashMap::new();
                for meta in imports {
                    registry.insert(meta.name.clone(), vec![meta.clone()]);
                }
                Some(SelectorlessMatcher::new(registry))
            }
            _ => None,
        };

        Self {
            component_name: component_name.into(),
            pool,
            mode,
            relative_context_file_path: relative_context_file_path.into(),
            i18n_use_external_ids,
            defer_meta,
            all_deferrable_deps_fn,
            relative_template_path,
            enable_debug_locations,
            legacy_optional_chaining,
            foreign_imports,
            foreign_matcher,
            next_xref_id,
            root_xref,
            views,
            content_selectors: None,
            consts: Vec::new(),
            consts_initializers: Vec::new(),
            features: TemplateJobFeatures::all_enabled(),
        }
    }

    /// Borrows the root [`ViewCompilationUnit`].
    pub fn root(&self) -> &ViewCompilationUnit {
        self.views
            .get(&self.root_xref)
            .expect("root view must always exist")
    }

    /// Mutably borrows the root [`ViewCompilationUnit`].
    pub fn root_mut(&mut self) -> &mut ViewCompilationUnit {
        self.views
            .get_mut(&self.root_xref)
            .expect("root view must always exist")
    }

    /// Borrows a [`ViewCompilationUnit`] by [`ir::XrefId`].
    pub fn view(&self, xref: ir::XrefId) -> Option<&ViewCompilationUnit> {
        self.views.get(&xref)
    }

    /// Mutably borrows a [`ViewCompilationUnit`] by [`ir::XrefId`].
    pub fn view_mut(&mut self, xref: ir::XrefId) -> Option<&mut ViewCompilationUnit> {
        self.views.get_mut(&xref)
    }

    /// Allocates a new unique [`ir::XrefId`].
    pub fn allocate_xref_id(&mut self) -> ir::XrefId {
        let id = ir::XrefId::new(self.next_xref_id);
        self.next_xref_id += 1;
        id
    }

    /// Allocates a new embedded [`ViewCompilationUnit`] with `parent` and returns its [`ir::XrefId`].
    pub fn allocate_view(&mut self, parent: ir::XrefId) -> ir::XrefId {
        let xref = self.allocate_xref_id();
        let view = ViewCompilationUnit::new(xref, Some(parent));
        self.views.insert(xref, view);
        xref
    }

    /// Looks up foreign component metadata matching `element`, if any.
    pub fn get_foreign_component(&self, element: &t::Element) -> Option<&R3ForeignComponentMetadata> {
        let matcher = self.foreign_matcher.as_ref()?;
        matcher.match_name(&element.name).first()
    }

    /// Adds a constant [`o::Expression`] to `self.consts` (deduplicating via equivalence) and
    /// returns its [`ir::ConstIndex`].
    pub fn add_const(
        &mut self,
        new_const: o::Expression,
        initializers: Option<Vec<o::Statement>>,
    ) -> ir::ConstIndex {
        for (idx, existing) in self.consts.iter().enumerate() {
            if ir::ir_expr_is_equivalent(existing, &new_const) {
                return ir::ConstIndex::from(idx);
            }
        }
        let idx = self.consts.len();
        self.consts.push(new_const);
        if let Some(inits) = initializers {
            self.consts_initializers.extend(inits);
        }
        ir::ConstIndex::from(idx)
    }
}

impl CompilationJob for ComponentCompilationJob<'_> {
    fn component_name(&self) -> &str {
        &self.component_name
    }
    fn pool(&self) -> &ConstantPool {
        self.pool
    }
    fn pool_mut(&mut self) -> &mut ConstantPool {
        self.pool
    }
    fn mode(&self) -> TemplateCompilationMode {
        self.mode
    }
    fn legacy_optional_chaining(&self) -> bool {
        self.legacy_optional_chaining
    }
    fn kind(&self) -> CompilationJobKind {
        CompilationJobKind::Tmpl
    }
    fn fn_suffix(&self) -> &'static str {
        "Template"
    }
    fn root_xref(&self) -> ir::XrefId {
        self.root_xref
    }
    fn root_unit(&self) -> &dyn CompilationUnit {
        self.root()
    }
    fn root_unit_mut(&mut self) -> &mut dyn CompilationUnit {
        self.root_mut()
    }
    fn unit(&self, xref: ir::XrefId) -> Option<&dyn CompilationUnit> {
        self.views.get(&xref).map(|v| v as &dyn CompilationUnit)
    }
    fn unit_mut(&mut self, xref: ir::XrefId) -> Option<&mut dyn CompilationUnit> {
        self.views
            .get_mut(&xref)
            .map(|v| v as &mut dyn CompilationUnit)
    }
    fn allocate_xref_id(&mut self) -> ir::XrefId {
        Self::allocate_xref_id(self)
    }
    fn units(&self) -> Box<dyn Iterator<Item = &dyn CompilationUnit> + '_> {
        Box::new(self.views.values().map(|v| v as &dyn CompilationUnit))
    }
    fn units_mut(&mut self) -> Box<dyn Iterator<Item = &mut dyn CompilationUnit> + '_> {
        Box::new(
            self.views
                .values_mut()
                .map(|v| v as &mut dyn CompilationUnit),
        )
    }
    fn features(&self) -> &TemplateJobFeatures {
        &self.features
    }
    fn features_mut(&mut self) -> &mut TemplateJobFeatures {
        &mut self.features
    }
}

/// Compilation unit for a directive or component's host bindings.
#[derive(Debug, Clone)]
pub struct HostBindingCompilationUnit {
    pub xref: ir::XrefId,
    pub create: ir::OpList<ir::CreateOp>,
    pub update: ir::OpList<ir::UpdateOp>,
    pub functions: Vec<ir::ArrowFunctionExpr>,
    pub fn_name: Option<String>,
    pub vars: Option<usize>,
    pub attributes: Option<o::LiteralArrayExpr>,
}

impl Default for HostBindingCompilationUnit {
    fn default() -> Self {
        Self::new()
    }
}

impl HostBindingCompilationUnit {
    pub fn new() -> Self {
        Self {
            xref: ir::XrefId::new(0),
            create: ir::OpList::new(),
            update: ir::OpList::new(),
            functions: Vec::new(),
            fn_name: None,
            vars: None,
            attributes: None,
        }
    }
}

impl CompilationUnit for HostBindingCompilationUnit {
    fn xref(&self) -> ir::XrefId {
        self.xref
    }
    fn create(&self) -> &ir::OpList<ir::CreateOp> {
        &self.create
    }
    fn create_mut(&mut self) -> &mut ir::OpList<ir::CreateOp> {
        &mut self.create
    }
    fn update(&self) -> &ir::OpList<ir::UpdateOp> {
        &self.update
    }
    fn update_mut(&mut self) -> &mut ir::OpList<ir::UpdateOp> {
        &mut self.update
    }
    fn functions(&self) -> &[ir::ArrowFunctionExpr] {
        &self.functions
    }
    fn functions_mut(&mut self) -> &mut Vec<ir::ArrowFunctionExpr> {
        &mut self.functions
    }
    fn fn_name(&self) -> Option<&str> {
        self.fn_name.as_deref()
    }
    fn set_fn_name(&mut self, name: Option<String>) {
        self.fn_name = name;
    }
    fn vars(&self) -> Option<usize> {
        self.vars
    }
    fn set_vars(&mut self, vars: Option<usize>) {
        self.vars = vars;
    }
}

/// Compilation-in-progress of a host binding function.
#[derive(Debug)]
pub struct HostBindingCompilationJob<'a> {
    pub component_name: String,
    pub pool: &'a mut ConstantPool,
    pub mode: TemplateCompilationMode,
    pub legacy_optional_chaining: bool,
    pub enable_css_var_namespacing: bool,
    next_xref_id: u32,
    pub root: HostBindingCompilationUnit,
    pub features: TemplateJobFeatures,
}

impl<'a> HostBindingCompilationJob<'a> {
    pub fn new(
        component_name: impl Into<String>,
        pool: &'a mut ConstantPool,
        mode: TemplateCompilationMode,
        legacy_optional_chaining: bool,
    ) -> Self {
        Self {
            component_name: component_name.into(),
            pool,
            mode,
            legacy_optional_chaining,
            enable_css_var_namespacing: false,
            next_xref_id: 0,
            root: HostBindingCompilationUnit::new(),
            features: TemplateJobFeatures::all_enabled(),
        }
    }

    pub fn allocate_xref_id(&mut self) -> ir::XrefId {
        let id = ir::XrefId::new(self.next_xref_id);
        self.next_xref_id += 1;
        id
    }
}

impl CompilationJob for HostBindingCompilationJob<'_> {
    fn component_name(&self) -> &str {
        &self.component_name
    }
    fn pool(&self) -> &ConstantPool {
        self.pool
    }
    fn pool_mut(&mut self) -> &mut ConstantPool {
        self.pool
    }
    fn mode(&self) -> TemplateCompilationMode {
        self.mode
    }
    fn legacy_optional_chaining(&self) -> bool {
        self.legacy_optional_chaining
    }
    fn enable_css_var_namespacing(&self) -> bool {
        self.enable_css_var_namespacing
    }
    fn kind(&self) -> CompilationJobKind {
        CompilationJobKind::Host
    }
    fn fn_suffix(&self) -> &'static str {
        "HostBindings"
    }
    fn root_xref(&self) -> ir::XrefId {
        self.root.xref
    }
    fn root_unit(&self) -> &dyn CompilationUnit {
        &self.root
    }
    fn root_unit_mut(&mut self) -> &mut dyn CompilationUnit {
        &mut self.root
    }
    fn unit(&self, xref: ir::XrefId) -> Option<&dyn CompilationUnit> {
        (self.root.xref == xref).then_some(&self.root as &dyn CompilationUnit)
    }
    fn unit_mut(&mut self, xref: ir::XrefId) -> Option<&mut dyn CompilationUnit> {
        (self.root.xref == xref).then_some(&mut self.root as &mut dyn CompilationUnit)
    }
    fn allocate_xref_id(&mut self) -> ir::XrefId {
        Self::allocate_xref_id(self)
    }
    fn units(&self) -> Box<dyn Iterator<Item = &dyn CompilationUnit> + '_> {
        Box::new(std::iter::once(&self.root as &dyn CompilationUnit))
    }
    fn units_mut(&mut self) -> Box<dyn Iterator<Item = &mut dyn CompilationUnit> + '_> {
        Box::new(std::iter::once(&mut self.root as &mut dyn CompilationUnit))
    }
    fn features(&self) -> &TemplateJobFeatures {
        &self.features
    }
    fn features_mut(&mut self) -> &mut TemplateJobFeatures {
        &mut self.features
    }
}

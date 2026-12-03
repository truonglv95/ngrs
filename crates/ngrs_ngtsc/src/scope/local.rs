//! Local `NgModule` scope registry (`LocalNgModuleData`, `DeclarationData`, and
//! `LocalModuleScopeRegistry`).
//!
//! Computes compilation & export scopes of `NgModule`s, handling `declarations`, `imports`,
//! `exports`, cycle/poisoning detection, duplicate declaration diagnostics, re-exports, and remote
//! scoping.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/scope/src/local.ts`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use indexmap::{IndexMap, IndexSet};
use ngrs_compiler::output::output_ast::Expression;
use rustc_hash::FxHashMap;
use tsrs_ast::{Node, is_class_declaration};
use tsrs_core::P;

use crate::diagnostics::{
    ErrorCode, NgDiagnostic, make_diagnostic, make_related_information,
};
use crate::imports::{
    AliasingHost, Reexport, Reference, ReferenceEmitter, assert_successful_reference_emit,
};
use crate::metadata::{
    DirectiveMeta, MetadataReader, MetadataRegistry, NgModuleMeta, PipeMeta,
};
use crate::reflection::{ClassDeclaration, DeclarationNode};
use crate::util::typescript::{
    get_source_file, identifier_of_node, is_dts_path, is_from_dts_file, node_name_for_error,
};

use super::api::{
    ComponentScope, ComponentScopeKind, ComponentScopeReader, ExportScope, LocalModuleScope,
    RemoteScope, ScopeData, ScopeDependency,
};
use super::dependency::DtsModuleScopeResolver;
use super::util::{NotStandaloneKind, get_diagnostic_node, make_not_standalone_diagnostic};

/// Collected references from an `@NgModule` decorator (`declarations`, `imports`, `exports`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LocalNgModuleData {
    pub declarations: Vec<Reference<ClassDeclaration>>,
    pub imports: Vec<Reference<ClassDeclaration>>,
    pub exports: Vec<Reference<ClassDeclaration>>,
}

/// Information linking a declared directive/component/pipe to its declaring `NgModule`.
#[derive(Debug, Clone, PartialEq)]
pub struct DeclarationData {
    pub ng_module: ClassDeclaration,
    pub r#ref: Reference<ClassDeclaration>,
    pub raw_declarations: Option<P<Node>>,
}

#[derive(Debug, Clone)]
enum CachedModuleScope {
    InProgress,
    Resolved(Option<Arc<LocalModuleScope>>),
}

#[derive(Debug, Clone)]
enum ExportScopeLookup {
    Found(ExportScope),
    NotAModule,
    Invalid,
    Cycle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ScopeRefKind {
    Import,
    Export,
}

impl ScopeRefKind {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Import => "import",
            Self::Export => "export",
        }
    }

    const fn invalid_code(self) -> ErrorCode {
        match self {
            Self::Import => ErrorCode::NgModuleInvalidImport,
            Self::Export => ErrorCode::NgModuleInvalidExport,
        }
    }
}

/// Shared or owned handle to a [`ReferenceEmitter`].
pub enum RefEmitterHandle<'a> {
    Owned(ReferenceEmitter<'a>),
    Borrowed(&'a ReferenceEmitter<'a>),
    Shared(Rc<ReferenceEmitter<'a>>),
}

impl<'a> RefEmitterHandle<'a> {
    fn as_emitter(&self) -> &ReferenceEmitter<'a> {
        match self {
            Self::Owned(e) => e,
            Self::Borrowed(e) => e,
            Self::Shared(e) => e,
        }
    }
}

impl<'a> From<ReferenceEmitter<'a>> for RefEmitterHandle<'a> {
    fn from(value: ReferenceEmitter<'a>) -> Self {
        Self::Owned(value)
    }
}

impl<'a> From<&'a ReferenceEmitter<'a>> for RefEmitterHandle<'a> {
    fn from(value: &'a ReferenceEmitter<'a>) -> Self {
        Self::Borrowed(value)
    }
}

impl<'a> From<Rc<ReferenceEmitter<'a>>> for RefEmitterHandle<'a> {
    fn from(value: Rc<ReferenceEmitter<'a>>) -> Self {
        Self::Shared(value)
    }
}

#[derive(Default)]
struct LocalModuleScopeState {
    sealed: bool,
    declaration_to_module: IndexMap<ClassDeclaration, DeclarationData>,
    duplicate_declarations: IndexMap<ClassDeclaration, IndexMap<ClassDeclaration, DeclarationData>>,
    module_to_ref: IndexMap<ClassDeclaration, Reference<ClassDeclaration>>,
    cache: IndexMap<ClassDeclaration, CachedModuleScope>,
    remote_scoping: IndexMap<ClassDeclaration, RemoteScope>,
    scope_errors: IndexMap<ClassDeclaration, Vec<NgDiagnostic>>,
    modules_with_structural_errors: IndexSet<ClassDeclaration>,
}

/// Collects local `NgModule`s, directives, components, and pipes and computes full compilation &
/// export scopes (`LocalModuleScope`) along with Angular `NgModule` diagnostics.
///
/// Mirrors `LocalModuleScopeRegistry` in `@angular/compiler-cli/src/ngtsc/scope/src/local.ts`.
pub struct LocalModuleScopeRegistry<'a> {
    local_reader: Box<dyn MetadataReader + 'a>,
    full_reader: Box<dyn MetadataReader + 'a>,
    dependency_scope_reader: Box<dyn DtsModuleScopeResolver + 'a>,
    ref_emitter: RefEmitterHandle<'a>,
    aliasing_host: Option<Box<dyn AliasingHost + 'a>>,
    state: RefCell<LocalModuleScopeState>,
}

impl<'a> LocalModuleScopeRegistry<'a> {
    /// Creates a new [`LocalModuleScopeRegistry`].
    pub fn new(
        local_reader: impl MetadataReader + 'a,
        full_reader: impl MetadataReader + 'a,
        dependency_scope_reader: impl DtsModuleScopeResolver + 'a,
        ref_emitter: impl Into<RefEmitterHandle<'a>>,
        aliasing_host: Option<Box<dyn AliasingHost + 'a>>,
    ) -> Self {
        Self {
            local_reader: Box::new(local_reader),
            full_reader: Box::new(full_reader),
            dependency_scope_reader: Box::new(dependency_scope_reader),
            ref_emitter: ref_emitter.into(),
            aliasing_host,
            state: RefCell::new(LocalModuleScopeState::default()),
        }
    }

    /// If `node` is declared in more than one `NgModule`, returns the [`DeclarationData`] for each
    /// offending declaration; otherwise `None`.
    pub fn get_duplicate_declarations(
        &self,
        node: &ClassDeclaration,
    ) -> Option<Vec<DeclarationData>> {
        self.state
            .borrow()
            .duplicate_declarations
            .get(node)
            .map(|map| map.values().cloned().collect())
    }

    /// Produces [`ErrorCode::NgModuleDeclarationNotUnique`] diagnostics for every class declared
    /// in multiple `NgModule`s.
    pub fn get_duplicate_declaration_diagnostics(&self) -> Vec<NgDiagnostic> {
        let state = self.state.borrow();
        let mut diagnostics = Vec::new();
        for (decl_cls, mod_map) in &state.duplicate_declarations {
            if mod_map.len() < 2 {
                continue;
            }
            let related: Vec<_> = mod_map
                .values()
                .map(|d| {
                    let diag_node = get_diagnostic_node(&d.r#ref, d.raw_declarations);
                    make_related_information(
                        diag_node,
                        format!(
                            "'{}' is listed in the declarations of the NgModule '{}'.",
                            decl_cls.name, d.ng_module.name
                        ),
                    )
                })
                .collect();
            diagnostics.push(make_diagnostic(
                ErrorCode::NgModuleDeclarationNotUnique,
                decl_cls.name_node,
                format!(
                    "The Type '{}' is declared by more than one NgModule.",
                    decl_cls.name
                ),
                Some(related),
            ));
        }
        diagnostics
    }

    /// Computes and returns the [`LocalModuleScope`] of `clazz`, or `None` if `clazz` is not a
    /// registered local `NgModule` (or is caught in a cycle).
    pub fn get_scope_of_module(&self, clazz: &ClassDeclaration) -> Option<Arc<LocalModuleScope>> {
        let mod_ref = self.state.borrow().module_to_ref.get(clazz).cloned()?;
        match self.get_scope_of_module_reference(&mod_ref) {
            ModuleScopeOutcome::Resolved(scope) => scope,
            ModuleScopeOutcome::Cycle => None,
        }
    }

    /// Returns any [`NgDiagnostic`]s accumulated while computing the scope of `clazz`, or `None`
    /// if the module had no scope errors.
    pub fn get_diagnostics_of_module(&self, clazz: &ClassDeclaration) -> Option<Vec<NgDiagnostic>> {
        let _ = self.get_scope_of_module(clazz);
        self.state.borrow().scope_errors.get(clazz).cloned()
    }

    /// Marks a component as requiring remote scoping in its `NgModule` file.
    pub fn set_component_remote_scope(
        &self,
        node: ClassDeclaration,
        directives: Vec<Reference>,
        pipes: Vec<Reference>,
    ) {
        self.state
            .borrow_mut()
            .remote_scoping
            .insert(node, RemoteScope { directives, pipes });
    }

    fn register_declaration_of_module(
        state: &mut LocalModuleScopeState,
        ng_module: &ClassDeclaration,
        decl: &Reference<ClassDeclaration>,
        raw_declarations: Option<P<Node>>,
    ) {
        let decl_data = DeclarationData {
            ng_module: ng_module.clone(),
            r#ref: decl.clone(),
            raw_declarations,
        };

        if let Some(dup_map) = state.duplicate_declarations.get_mut(&decl.node) {
            state
                .modules_with_structural_errors
                .insert(ng_module.clone());
            dup_map.insert(ng_module.clone(), decl_data);
        } else if let Some(existing) = state.declaration_to_module.get(&decl.node)
            && existing.ng_module != *ng_module
        {
            let first_decl_data = state
                .declaration_to_module
                .swap_remove(&decl.node)
                .expect("checked contains_key");
            state
                .modules_with_structural_errors
                .insert(first_decl_data.ng_module.clone());
            state
                .modules_with_structural_errors
                .insert(ng_module.clone());

            let mut dup_map = IndexMap::new();
            dup_map.insert(first_decl_data.ng_module.clone(), first_decl_data);
            dup_map.insert(ng_module.clone(), decl_data);
            state
                .duplicate_declarations
                .insert(decl.node.clone(), dup_map);
        } else {
            state
                .declaration_to_module
                .insert(decl.node.clone(), decl_data);
        }
    }

    fn get_scope_of_module_reference(
        &self,
        ref_: &Reference<ClassDeclaration>,
    ) -> ModuleScopeOutcome {
        if let Some(cached) = self.state.borrow().cache.get(&ref_.node).cloned() {
            return match cached {
                CachedModuleScope::InProgress => ModuleScopeOutcome::Cycle,
                CachedModuleScope::Resolved(scope) => ModuleScopeOutcome::Resolved(scope),
            };
        }

        {
            let mut state = self.state.borrow_mut();
            state.sealed = true;
            state
                .cache
                .insert(ref_.node.clone(), CachedModuleScope::InProgress);
        }

        let Some(ng_module) = self.local_reader.get_ng_module_metadata(ref_) else {
            self.state
                .borrow_mut()
                .cache
                .insert(ref_.node.clone(), CachedModuleScope::Resolved(None));
            return ModuleScopeOutcome::Resolved(None);
        };

        let mut diagnostics: Vec<NgDiagnostic> = Vec::new();
        let mut compilation_directives: IndexMap<ClassDeclaration, Arc<DirectiveMeta>> =
            IndexMap::new();
        let mut compilation_pipes: IndexMap<ClassDeclaration, Arc<PipeMeta>> = IndexMap::new();
        let mut declared: IndexSet<ClassDeclaration> = IndexSet::new();
        let mut export_directives: IndexMap<ClassDeclaration, Arc<DirectiveMeta>> = IndexMap::new();
        let mut export_pipes: IndexMap<ClassDeclaration, Arc<PipeMeta>> = IndexMap::new();

        let mut is_poisoned = ng_module.is_poisoned
            || self
                .state
                .borrow()
                .modules_with_structural_errors
                .contains(&ng_module.r#ref.node);

        // 1) Process `imports`
        for decl in &ng_module.imports {
            match self.get_exported_scope(
                decl,
                &mut diagnostics,
                ref_.node.node,
                ScopeRefKind::Import,
            ) {
                ExportScopeLookup::Invalid => {
                    is_poisoned = true;
                    diagnostics.push(invalid_transitive_ng_module_ref(
                        decl,
                        ng_module.raw_imports,
                        ScopeRefKind::Import,
                    ));
                    continue;
                }
                ExportScopeLookup::Cycle => {
                    is_poisoned = true;
                    continue;
                }
                ExportScopeLookup::Found(import_scope) => {
                    if import_scope.exported.is_poisoned {
                        is_poisoned = true;
                        diagnostics.push(invalid_transitive_ng_module_ref(
                            decl,
                            ng_module.raw_imports,
                            ScopeRefKind::Import,
                        ));
                    }
                    for dep in import_scope.exported.dependencies {
                        match dep {
                            ScopeDependency::Directive(d) => {
                                compilation_directives.insert(d.r#ref.node.clone(), d);
                            }
                            ScopeDependency::Pipe(p) => {
                                compilation_pipes.insert(p.r#ref.node.clone(), p);
                            }
                        }
                    }
                    continue;
                }
                ExportScopeLookup::NotAModule => {}
            }

            if let Some(directive) = self.full_reader.get_directive_metadata(decl) {
                if directive.is_standalone {
                    compilation_directives.insert(decl.node.clone(), Arc::new(directive));
                } else {
                    let kind = if directive.is_component {
                        NotStandaloneKind::Component
                    } else {
                        NotStandaloneKind::Directive
                    };
                    diagnostics.push(make_not_standalone_diagnostic(
                        self,
                        decl,
                        ng_module.raw_imports,
                        kind,
                    ));
                    is_poisoned = true;
                }
                continue;
            }

            if let Some(pipe) = self.full_reader.get_pipe_metadata(decl) {
                if pipe.is_standalone {
                    compilation_pipes.insert(decl.node.clone(), Arc::new(pipe));
                } else {
                    diagnostics.push(make_not_standalone_diagnostic(
                        self,
                        decl,
                        ng_module.raw_imports,
                        NotStandaloneKind::Pipe,
                    ));
                    is_poisoned = true;
                }
                continue;
            }

            diagnostics.push(invalid_ref(decl, ng_module.raw_imports, ScopeRefKind::Import));
            is_poisoned = true;
        }

        // 2) Process `declarations`
        for decl in &ng_module.declarations {
            let directive = self.local_reader.get_directive_metadata(decl);
            let pipe = self.local_reader.get_pipe_metadata(decl);

            if let Some(mut directive) = directive {
                if directive.is_standalone {
                    let ref_type = if directive.is_component {
                        "Component"
                    } else {
                        "Directive"
                    };
                    diagnostics.push(make_diagnostic(
                        ErrorCode::NgModuleDeclarationIsStandalone,
                        get_diagnostic_node(decl, ng_module.raw_declarations),
                        format!(
                            "{ref_type} {} is standalone, and cannot be declared in an NgModule. Did you mean to import it instead?",
                            decl.node.name
                        ),
                        None,
                    ));
                    is_poisoned = true;
                    continue;
                }

                if directive.is_poisoned {
                    is_poisoned = true;
                }
                directive.r#ref = decl.clone();
                compilation_directives.insert(decl.node.clone(), Arc::new(directive));
            } else if let Some(mut pipe) = pipe {
                if pipe.is_standalone {
                    diagnostics.push(make_diagnostic(
                        ErrorCode::NgModuleDeclarationIsStandalone,
                        get_diagnostic_node(decl, ng_module.raw_declarations),
                        format!(
                            "Pipe {} is standalone, and cannot be declared in an NgModule. Did you mean to import it instead?",
                            decl.node.name
                        ),
                        None,
                    ));
                    is_poisoned = true;
                    continue;
                }

                pipe.r#ref = decl.clone();
                compilation_pipes.insert(decl.node.clone(), Arc::new(pipe));
            } else {
                let error_node = get_diagnostic_node(decl, ng_module.raw_declarations);
                diagnostics.push(make_diagnostic(
                    ErrorCode::NgModuleInvalidDeclaration,
                    error_node,
                    format!(
                        "The class '{}' is listed in the declarations of the NgModule '{}', but is not a directive, a component, or a pipe. Either remove it from the NgModule's declarations, or add an appropriate Angular decorator.",
                        decl.node.name, ng_module.r#ref.node.name
                    ),
                    Some(vec![make_related_information(
                        decl.node.name_node,
                        format!("'{}' is declared here.", decl.node.name),
                    )]),
                ));
                is_poisoned = true;
                continue;
            }

            declared.insert(decl.node.clone());
        }

        // 3) Process `exports`
        for decl in &ng_module.exports {
            match self.get_exported_scope(
                decl,
                &mut diagnostics,
                ref_.node.node,
                ScopeRefKind::Export,
            ) {
                ExportScopeLookup::Invalid => {
                    is_poisoned = true;
                    diagnostics.push(invalid_transitive_ng_module_ref(
                        decl,
                        ng_module.raw_exports,
                        ScopeRefKind::Export,
                    ));
                }
                ExportScopeLookup::Cycle => {
                    is_poisoned = true;
                }
                ExportScopeLookup::Found(export_scope) => {
                    if export_scope.exported.is_poisoned {
                        is_poisoned = true;
                        diagnostics.push(invalid_transitive_ng_module_ref(
                            decl,
                            ng_module.raw_exports,
                            ScopeRefKind::Export,
                        ));
                    }
                    for dep in export_scope.exported.dependencies {
                        match dep {
                            ScopeDependency::Directive(d) => {
                                export_directives.insert(d.r#ref.node.clone(), d);
                            }
                            ScopeDependency::Pipe(p) => {
                                export_pipes.insert(p.r#ref.node.clone(), p);
                            }
                        }
                    }
                }
                ExportScopeLookup::NotAModule => {
                    if let Some(directive) = compilation_directives.get(&decl.node) {
                        export_directives.insert(decl.node.clone(), directive.clone());
                    } else if let Some(pipe) = compilation_pipes.get(&decl.node) {
                        export_pipes.insert(decl.node.clone(), pipe.clone());
                    } else {
                        let dir_meta = self.full_reader.get_directive_metadata(decl);
                        let pipe_meta = self.full_reader.get_pipe_metadata(decl);
                        if let Some(d) = dir_meta {
                            diagnostics.push(invalid_reexport(
                                decl,
                                ng_module.raw_exports,
                                d.is_standalone,
                            ));
                        } else if let Some(p) = pipe_meta {
                            diagnostics.push(invalid_reexport(
                                decl,
                                ng_module.raw_exports,
                                p.is_standalone,
                            ));
                        } else {
                            diagnostics.push(invalid_ref(
                                decl,
                                ng_module.raw_exports,
                                ScopeRefKind::Export,
                            ));
                        }
                        is_poisoned = true;
                    }
                }
            }
        }

        let mut exported_deps: Vec<ScopeDependency> = export_directives
            .into_values()
            .map(ScopeDependency::Directive)
            .collect();
        exported_deps.extend(export_pipes.into_values().map(ScopeDependency::Pipe));

        let mut exported = ScopeData {
            dependencies: exported_deps,
            is_poisoned,
        };

        let reexports = self.get_reexports(
            &ng_module,
            ref_,
            &declared,
            &exported.dependencies,
            &mut diagnostics,
        );

        if !diagnostics.is_empty() {
            is_poisoned = true;
            exported.is_poisoned = true;
        }

        let mut compilation_deps: Vec<ScopeDependency> = compilation_directives
            .into_values()
            .map(ScopeDependency::Directive)
            .collect();
        compilation_deps.extend(compilation_pipes.into_values().map(ScopeDependency::Pipe));

        let scope = Arc::new(LocalModuleScope {
            kind: ComponentScopeKind::NgModule,
            ng_module: ng_module.r#ref.node.clone(),
            compilation: ScopeData {
                dependencies: compilation_deps,
                is_poisoned,
            },
            exported,
            reexports,
            schemas: ng_module.schemas,
        });

        let mut state = self.state.borrow_mut();
        if !diagnostics.is_empty() {
            state.scope_errors.insert(ref_.node.clone(), diagnostics);
            state
                .modules_with_structural_errors
                .insert(ref_.node.clone());
        }
        state
            .cache
            .insert(ref_.node.clone(), CachedModuleScope::Resolved(Some(Arc::clone(&scope))));

        ModuleScopeOutcome::Resolved(Some(scope))
    }

    fn get_exported_scope(
        &self,
        ref_: &Reference<ClassDeclaration>,
        diagnostics: &mut Vec<NgDiagnostic>,
        owner_for_errors: DeclarationNode,
        kind: ScopeRefKind,
    ) -> ExportScopeLookup {
        let is_dts = is_from_dts_file(ref_.node.node) || is_dts_path(&ref_.node.source_file_path);
        if is_dts {
            if !is_class_declaration(ref_.node.node) {
                let anchor = identifier_of_node(ref_.node.node).unwrap_or(ref_.node.node);
                diagnostics.push(make_diagnostic(
                    kind.invalid_code(),
                    anchor,
                    format!(
                        "Appears in the NgModule.{}s of {}, but could not be resolved to an NgModule",
                        kind.as_str(),
                        node_name_for_error(owner_for_errors)
                    ),
                    None,
                ));
                return ExportScopeLookup::Invalid;
            }
            match self.dependency_scope_reader.resolve(ref_) {
                Some(scope) => ExportScopeLookup::Found(scope),
                None => ExportScopeLookup::NotAModule,
            }
        } else {
            match self.get_scope_of_module_reference(ref_) {
                ModuleScopeOutcome::Cycle => {
                    let anchor = identifier_of_node(ref_.node.node).unwrap_or(ref_.node.node);
                    diagnostics.push(make_diagnostic(
                        kind.invalid_code(),
                        anchor,
                        format!("NgModule \"{}\" field contains a cycle", kind.as_str()),
                        None,
                    ));
                    ExportScopeLookup::Cycle
                }
                ModuleScopeOutcome::Resolved(Some(scope)) => {
                    ExportScopeLookup::Found(scope.to_export_scope())
                }
                ModuleScopeOutcome::Resolved(None) => ExportScopeLookup::NotAModule,
            }
        }
    }

    fn get_reexports(
        &self,
        ng_module: &NgModuleMeta,
        ng_module_ref: &Reference<ClassDeclaration>,
        declared: &IndexSet<ClassDeclaration>,
        exported: &[ScopeDependency],
        diagnostics: &mut Vec<NgDiagnostic>,
    ) -> Option<Vec<Reexport>> {
        let aliasing_host = self.aliasing_host.as_ref()?;
        let source_file = get_source_file(ng_module_ref.node.node)?;

        let mut reexports = Vec::new();
        let mut reexport_map: IndexMap<String, Reference<ClassDeclaration>> = IndexMap::new();

        for dep in exported {
            let export_ref = dep.ref_();
            if get_source_file(export_ref.node.node) == Some(source_file) {
                continue;
            }
            let is_re_export = !declared.contains(&export_ref.node);
            let Some(export_name) = aliasing_host.maybe_alias_symbol_as(
                export_ref,
                source_file,
                &ng_module.r#ref.node.name,
                is_re_export,
            ) else {
                continue;
            };

            if let Some(prev_ref) = reexport_map.get(&export_name) {
                diagnostics.push(reexport_collision(&ng_module_ref.node, prev_ref, export_ref));
                continue;
            }

            if let Some(Expression::External(ext)) = export_ref.alias()
                && let (Some(module_name), Some(symbol_name)) =
                    (&ext.value.module_name, &ext.value.name)
            {
                reexports.push(Reexport::new(
                    symbol_name.clone(),
                    export_name.clone(),
                    module_name.clone(),
                ));
                reexport_map.insert(export_name, export_ref.clone());
                continue;
            }

            let erased = export_ref.to_erased().clone_with_no_identifiers();
            let emit_res = self.ref_emitter.as_emitter().emit_default(&erased, source_file);
            match assert_successful_reference_emit(emit_res, ng_module_ref.node.name_node, "class")
            {
                Ok(emitted) => {
                    if let Expression::External(ext) = emitted.expression
                        && let (Some(module_name), Some(symbol_name)) =
                            (ext.value.module_name, ext.value.name)
                    {
                        reexports.push(Reexport::new(
                            symbol_name,
                            export_name.clone(),
                            module_name,
                        ));
                        reexport_map.insert(export_name, export_ref.clone());
                    }
                }
                Err(fatal) => {
                    diagnostics.push(fatal.to_diagnostic());
                }
            }
        }

        Some(reexports)
    }

    fn assert_collecting(&self) {
        assert!(
            !self.state.borrow().sealed,
            "Assertion: LocalModuleScopeRegistry is sealed and no longer collecting metadata"
        );
    }
}

enum ModuleScopeOutcome {
    Resolved(Option<Arc<LocalModuleScope>>),
    Cycle,
}

impl MetadataRegistry for LocalModuleScopeRegistry<'_> {
    fn register_ng_module_metadata(&self, data: NgModuleMeta) {
        self.assert_collecting();
        let mut state = self.state.borrow_mut();
        let ng_module = data.r#ref.node.clone();
        state
            .module_to_ref
            .insert(ng_module.clone(), data.r#ref.clone());
        for decl in &data.declarations {
            Self::register_declaration_of_module(
                &mut state,
                &ng_module,
                decl,
                data.raw_declarations,
            );
        }
    }

    fn register_directive_metadata(&self, _meta: DirectiveMeta) {}

    fn register_pipe_metadata(&self, _meta: PipeMeta) {}
}

impl ComponentScopeReader for LocalModuleScopeRegistry<'_> {
    fn get_scope_for_component(&self, clazz: &ClassDeclaration) -> Option<ComponentScope> {
        let module = self
            .state
            .borrow()
            .declaration_to_module
            .get(clazz)
            .map(|d| d.ng_module.clone())?;
        self.get_scope_of_module(&module).map(ComponentScope::NgModule)
    }

    fn get_remote_scope(&self, clazz: &ClassDeclaration) -> Option<RemoteScope> {
        self.state.borrow().remote_scoping.get(clazz).cloned()
    }
}

/// Read-only lookup trait abstracting [`LocalModuleScopeRegistry`] and thread-safe snapshots for
/// [`super::standalone::StandaloneComponentScopeReader`].
pub trait LocalModuleScopeLookup: ComponentScopeReader {
    fn get_scope_of_module(&self, clazz: &ClassDeclaration) -> Option<Arc<LocalModuleScope>>;
}

impl<T: LocalModuleScopeLookup + ?Sized> LocalModuleScopeLookup for &T {
    fn get_scope_of_module(&self, clazz: &ClassDeclaration) -> Option<Arc<LocalModuleScope>> {
        (**self).get_scope_of_module(clazz)
    }
}

impl<T: LocalModuleScopeLookup + ?Sized> LocalModuleScopeLookup for Rc<T> {
    fn get_scope_of_module(&self, clazz: &ClassDeclaration) -> Option<Arc<LocalModuleScope>> {
        (**self).get_scope_of_module(clazz)
    }
}

impl<T: LocalModuleScopeLookup + ?Sized> LocalModuleScopeLookup for Arc<T> {
    fn get_scope_of_module(&self, clazz: &ClassDeclaration) -> Option<Arc<LocalModuleScope>> {
        (**self).get_scope_of_module(clazz)
    }
}

impl LocalModuleScopeLookup for LocalModuleScopeRegistry<'_> {
    fn get_scope_of_module(&self, clazz: &ClassDeclaration) -> Option<Arc<LocalModuleScope>> {
        LocalModuleScopeRegistry::get_scope_of_module(self, clazz)
    }
}

/// Immutable `Send + Sync` snapshot of all local `NgModule` scopes after trait registration,
/// allowing Rayon worker threads to resolve standalone & `NgModule` component scopes in parallel.
#[derive(Clone, Default)]
pub struct FrozenLocalModuleScopeSnapshot {
    declaration_to_module: FxHashMap<ClassDeclaration, ClassDeclaration>,
    module_scopes: FxHashMap<ClassDeclaration, Option<Arc<LocalModuleScope>>>,
    remote_scoping: FxHashMap<ClassDeclaration, RemoteScope>,
}

impl LocalModuleScopeRegistry<'_> {
    /// Pre-computes all registered local `NgModule` scopes and returns an immutable `Send + Sync`
    /// [`FrozenLocalModuleScopeSnapshot`] suitable for parallel worker threads.
    pub fn snapshot_for_parallel(&self) -> FrozenLocalModuleScopeSnapshot {
        let mod_classes: Vec<ClassDeclaration> =
            self.state.borrow().module_to_ref.keys().cloned().collect();
        let mut module_scopes =
            FxHashMap::with_capacity_and_hasher(mod_classes.len(), Default::default());
        for mod_cls in mod_classes {
            let scope = self.get_scope_of_module(&mod_cls);
            module_scopes.insert(mod_cls, scope);
        }
        let state = self.state.borrow();
        let declaration_to_module = state
            .declaration_to_module
            .iter()
            .map(|(k, v)| (k.clone(), v.ng_module.clone()))
            .collect();
        let remote_scoping = state
            .remote_scoping
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        FrozenLocalModuleScopeSnapshot {
            declaration_to_module,
            module_scopes,
            remote_scoping,
        }
    }
}

impl ComponentScopeReader for FrozenLocalModuleScopeSnapshot {
    fn get_scope_for_component(&self, clazz: &ClassDeclaration) -> Option<ComponentScope> {
        let module = self.declaration_to_module.get(clazz)?;
        self.get_scope_of_module(module).map(ComponentScope::NgModule)
    }

    fn get_remote_scope(&self, clazz: &ClassDeclaration) -> Option<RemoteScope> {
        self.remote_scoping.get(clazz).cloned()
    }
}

impl LocalModuleScopeLookup for FrozenLocalModuleScopeSnapshot {
    fn get_scope_of_module(&self, clazz: &ClassDeclaration) -> Option<Arc<LocalModuleScope>> {
        self.module_scopes.get(clazz).and_then(Clone::clone)
    }
}

fn invalid_ref(
    decl: &Reference<ClassDeclaration>,
    raw_expr: Option<P<Node>>,
    kind: ScopeRefKind,
) -> NgDiagnostic {
    let code = kind.invalid_code();
    let resolve_target = match kind {
        ScopeRefKind::Import => "NgModule",
        ScopeRefKind::Export => "NgModule, Component, Directive, or Pipe",
    };
    let message = format!(
        "'{}' does not appear to be an {resolve_target} class.",
        decl.node.name
    );
    let library = decl
        .owned_by_module_guess()
        .map_or_else(String::new, |lib| format!(" ({lib})"));

    let is_dts = is_from_dts_file(decl.node.node) || is_dts_path(&decl.node.source_file_path);
    let debug_name = decl.debug_name().unwrap_or(decl.node.name.as_str());

    let related_message = if !is_dts {
        let annotation_type = match kind {
            ScopeRefKind::Import => "@NgModule",
            ScopeRefKind::Export => "Angular",
        };
        format!("Is it missing an {annotation_type} annotation?")
    } else if decl.node.source_file_path.contains("node_modules") {
        format!(
            "This likely means that the library{library} which declares {debug_name} is not compatible with Angular Ivy. Check if a newer version of the library is available, and update if so. Also consider checking with the library's authors to see if the library is expected to be compatible with Ivy."
        )
    } else {
        format!(
            "This likely means that the dependency{library} which declares {debug_name} is not compatible with Angular Ivy."
        )
    };

    make_diagnostic(
        code,
        get_diagnostic_node(decl, raw_expr),
        message,
        Some(vec![make_related_information(
            decl.node.name_node,
            related_message,
        )]),
    )
}

fn invalid_transitive_ng_module_ref(
    decl: &Reference<ClassDeclaration>,
    raw_expr: Option<P<Node>>,
    kind: ScopeRefKind,
) -> NgDiagnostic {
    make_diagnostic(
        kind.invalid_code(),
        get_diagnostic_node(decl, raw_expr),
        format!(
            "This {} contains errors, which may affect components that depend on this NgModule.",
            kind.as_str()
        ),
        None,
    )
}

fn invalid_reexport(
    decl: &Reference<ClassDeclaration>,
    raw_expr: Option<P<Node>>,
    is_standalone: bool,
) -> NgDiagnostic {
    let is_dts = is_from_dts_file(decl.node.node) || is_dts_path(&decl.node.source_file_path);
    let suffix = if is_standalone {
        "it must be imported first"
    } else if is_dts {
        "it must be imported via its NgModule first"
    } else {
        "it must be either declared by this NgModule, or imported here via its NgModule first"
    };
    make_diagnostic(
        ErrorCode::NgModuleInvalidReexport,
        get_diagnostic_node(decl, raw_expr),
        format!("Can't be exported from this NgModule, as {suffix}"),
        None,
    )
}

fn reexport_collision(
    module: &ClassDeclaration,
    ref_a: &Reference<ClassDeclaration>,
    ref_b: &Reference<ClassDeclaration>,
) -> NgDiagnostic {
    let child_message_text = format!(
        "This directive/pipe is part of the exports of '{}' and shares the same name as another exported directive/pipe.",
        module.name
    );
    let message = format!(
        "There was a name collision between two classes named '{}', which are both part of the exports of '{}'.\n\n    Angular generates re-exports of an NgModule's exported directives/pipes from the module's source file in certain cases, using the declared name of the class. If two classes of the same name are exported, this automatic naming does not work.\n\n    To fix this problem please re-export one or both classes directly from this file.",
        ref_a.node.name, module.name
    );
    make_diagnostic(
        ErrorCode::NgModuleReexportNameCollision,
        module.name_node,
        message,
        Some(vec![
            make_related_information(ref_a.node.name_node, child_message_text.clone()),
            make_related_information(ref_b.node.name_node, child_message_text),
        ]),
    )
}

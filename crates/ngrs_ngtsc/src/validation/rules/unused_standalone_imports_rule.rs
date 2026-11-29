//! Validation rule flagging unused standalone directives, components, and pipes inside
//! `@Component.imports` (`UnusedStandaloneImportsRule`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/validation/src/rules/unused_standalone_imports_rule.ts`.

use std::rc::Rc;
use std::sync::{Arc, RwLock};

use ngrs_compiler::typecheck::api::{TcbDiagnosticBehavior, TypeCheckingConfig};
use rustc_hash::{FxHashMap, FxHashSet};
use tsrs_ast::{
    Node, SourceFile, is_class_declaration, is_property_assignment, is_variable_statement,
};
use tsrs_core::P;

use crate::diagnostics::{
    ErrorCode, NgDiagnostic, NgDiagnosticCategory, make_diagnostic_with_category,
};
use crate::imports::{ImportedSymbolsTracker, Reference};
use crate::metadata::{DirectiveMeta, MetadataReader, PipeMeta};
use crate::reflection::ClassDeclaration;
use crate::util::typescript::{get_source_file, has_export_modifier};

use super::api::{RuleNodeFilter, SourceFileValidationRule};

/// Provides metadata and bound template usage queries required by [`UnusedStandaloneImportsRule`]
/// (matching the subset of `TemplateTypeChecker` used by Angular's rule).
pub trait StandaloneImportUsageTracker {
    fn get_directive_metadata(&self, decl: &ClassDeclaration) -> Option<DirectiveMeta>;
    fn get_pipe_metadata(&self, decl: &ClassDeclaration) -> Option<PipeMeta>;
    fn get_used_directives(&self, component: &ClassDeclaration) -> Option<Vec<DirectiveMeta>>;
    fn get_used_pipes(&self, component: &ClassDeclaration) -> Option<Vec<String>>;

    fn get_used_directive_decls(
        &self,
        component: &ClassDeclaration,
    ) -> Option<FxHashSet<ClassDeclaration>> {
        self.get_used_directives(component)
            .map(|list| list.into_iter().map(|d| d.r#ref.node).collect())
    }
}

impl<T: StandaloneImportUsageTracker + ?Sized> StandaloneImportUsageTracker for &T {
    fn get_directive_metadata(&self, decl: &ClassDeclaration) -> Option<DirectiveMeta> {
        (**self).get_directive_metadata(decl)
    }

    fn get_pipe_metadata(&self, decl: &ClassDeclaration) -> Option<PipeMeta> {
        (**self).get_pipe_metadata(decl)
    }

    fn get_used_directives(&self, component: &ClassDeclaration) -> Option<Vec<DirectiveMeta>> {
        (**self).get_used_directives(component)
    }

    fn get_used_pipes(&self, component: &ClassDeclaration) -> Option<Vec<String>> {
        (**self).get_used_pipes(component)
    }

    fn get_used_directive_decls(
        &self,
        component: &ClassDeclaration,
    ) -> Option<FxHashSet<ClassDeclaration>> {
        (**self).get_used_directive_decls(component)
    }
}

impl<T: StandaloneImportUsageTracker + ?Sized> StandaloneImportUsageTracker for Box<T> {
    fn get_directive_metadata(&self, decl: &ClassDeclaration) -> Option<DirectiveMeta> {
        (**self).get_directive_metadata(decl)
    }

    fn get_pipe_metadata(&self, decl: &ClassDeclaration) -> Option<PipeMeta> {
        (**self).get_pipe_metadata(decl)
    }

    fn get_used_directives(&self, component: &ClassDeclaration) -> Option<Vec<DirectiveMeta>> {
        (**self).get_used_directives(component)
    }

    fn get_used_pipes(&self, component: &ClassDeclaration) -> Option<Vec<String>> {
        (**self).get_used_pipes(component)
    }

    fn get_used_directive_decls(
        &self,
        component: &ClassDeclaration,
    ) -> Option<FxHashSet<ClassDeclaration>> {
        (**self).get_used_directive_decls(component)
    }
}

impl<T: StandaloneImportUsageTracker + ?Sized> StandaloneImportUsageTracker for Rc<T> {
    fn get_directive_metadata(&self, decl: &ClassDeclaration) -> Option<DirectiveMeta> {
        (**self).get_directive_metadata(decl)
    }

    fn get_pipe_metadata(&self, decl: &ClassDeclaration) -> Option<PipeMeta> {
        (**self).get_pipe_metadata(decl)
    }

    fn get_used_directives(&self, component: &ClassDeclaration) -> Option<Vec<DirectiveMeta>> {
        (**self).get_used_directives(component)
    }

    fn get_used_pipes(&self, component: &ClassDeclaration) -> Option<Vec<String>> {
        (**self).get_used_pipes(component)
    }

    fn get_used_directive_decls(
        &self,
        component: &ClassDeclaration,
    ) -> Option<FxHashSet<ClassDeclaration>> {
        (**self).get_used_directive_decls(component)
    }
}

impl<T: StandaloneImportUsageTracker + ?Sized> StandaloneImportUsageTracker for Arc<T> {
    fn get_directive_metadata(&self, decl: &ClassDeclaration) -> Option<DirectiveMeta> {
        (**self).get_directive_metadata(decl)
    }

    fn get_pipe_metadata(&self, decl: &ClassDeclaration) -> Option<PipeMeta> {
        (**self).get_pipe_metadata(decl)
    }

    fn get_used_directives(&self, component: &ClassDeclaration) -> Option<Vec<DirectiveMeta>> {
        (**self).get_used_directives(component)
    }

    fn get_used_pipes(&self, component: &ClassDeclaration) -> Option<Vec<String>> {
        (**self).get_used_pipes(component)
    }

    fn get_used_directive_decls(
        &self,
        component: &ClassDeclaration,
    ) -> Option<FxHashSet<ClassDeclaration>> {
        (**self).get_used_directive_decls(component)
    }
}

/// Ready-to-use [`StandaloneImportUsageTracker`] backed by a [`MetadataReader`] and recorded
/// template usage sets per component.
pub struct SimpleTemplateUsageTracker<R> {
    meta_reader: R,
    used_directive_decls: Arc<RwLock<FxHashMap<ClassDeclaration, FxHashSet<ClassDeclaration>>>>,
    used_pipes: Arc<RwLock<FxHashMap<ClassDeclaration, Vec<String>>>>,
}

impl<R> SimpleTemplateUsageTracker<R> {
    /// Creates a sibling [`SimpleTemplateUsageTracker`] sharing `self`'s recorded usage maps
    /// (`Arc<RwLock<...>>`) with a thread-safe `meta_reader`.
    pub fn with_shared_usage<R2>(&self, meta_reader: R2) -> SimpleTemplateUsageTracker<R2> {
        SimpleTemplateUsageTracker {
            meta_reader,
            used_directive_decls: Arc::clone(&self.used_directive_decls),
            used_pipes: Arc::clone(&self.used_pipes),
        }
    }

    /// Returns the recorded used directive declaration set for `component`, if present.
    #[inline]
    pub fn used_directive_decls_for(
        &self,
        component: &ClassDeclaration,
    ) -> Option<FxHashSet<ClassDeclaration>> {
        self.used_directive_decls
            .read()
            .unwrap()
            .get(component)
            .cloned()
    }

    /// Returns the recorded used pipe names for `component`, if present.
    #[inline]
    pub fn used_pipes_for(&self, component: &ClassDeclaration) -> Option<Vec<String>> {
        self.used_pipes.read().unwrap().get(component).cloned()
    }
}

impl<R: MetadataReader> SimpleTemplateUsageTracker<R> {
    /// Creates a new [`SimpleTemplateUsageTracker`] wrapping `meta_reader`.
    pub fn new(meta_reader: R) -> Self {
        Self {
            meta_reader,
            used_directive_decls: Arc::new(RwLock::new(FxHashMap::default())),
            used_pipes: Arc::new(RwLock::new(FxHashMap::default())),
        }
    }

    /// Records the bound directives and pipe names used in `component`'s template.
    pub fn record_component_usage(
        &self,
        component: ClassDeclaration,
        directives: Vec<DirectiveMeta>,
        pipes: Vec<String>,
    ) {
        let decls = directives.into_iter().map(|d| d.r#ref.node).collect();
        self.record_component_usage_decls(component, decls, pipes);
    }

    /// Records the bound directive declarations and pipe names used in `component`'s template
    /// directly without cloning [`DirectiveMeta`] payloads.
    pub fn record_component_usage_decls(
        &self,
        component: ClassDeclaration,
        directive_decls: FxHashSet<ClassDeclaration>,
        pipes: Vec<String>,
    ) {
        self.used_directive_decls
            .write()
            .unwrap()
            .insert(component.clone(), directive_decls);
        self.used_pipes.write().unwrap().insert(component, pipes);
    }
}

impl<R: MetadataReader> StandaloneImportUsageTracker for SimpleTemplateUsageTracker<R> {
    fn get_directive_metadata(&self, decl: &ClassDeclaration) -> Option<DirectiveMeta> {
        self.meta_reader
            .get_directive_metadata(&Reference::new(decl.clone()))
    }

    fn get_pipe_metadata(&self, decl: &ClassDeclaration) -> Option<PipeMeta> {
        self.meta_reader
            .get_pipe_metadata(&Reference::new(decl.clone()))
    }

    fn get_used_directives(&self, component: &ClassDeclaration) -> Option<Vec<DirectiveMeta>> {
        let decls = self.used_directive_decls_for(component)?;
        Some(
            decls
                .into_iter()
                .filter_map(|decl| {
                    self.meta_reader
                        .get_directive_metadata(&Reference::new(decl))
                })
                .collect(),
        )
    }

    fn get_used_pipes(&self, component: &ClassDeclaration) -> Option<Vec<String>> {
        self.used_pipes_for(component)
    }

    fn get_used_directive_decls(
        &self,
        component: &ClassDeclaration,
    ) -> Option<FxHashSet<ClassDeclaration>> {
        self.used_directive_decls_for(component)
    }
}

/// Flags unused standalone components, directives, and pipes inside `@Component.imports`.
///
/// Mirrors `UnusedStandaloneImportsRule` in
/// `@angular/compiler-cli/src/ngtsc/validation/src/rules/unused_standalone_imports_rule.ts`.
pub struct UnusedStandaloneImportsRule<'a, T> {
    template_type_checker: T,
    type_checking_config: TypeCheckingConfig,
    imported_symbols_tracker: &'a ImportedSymbolsTracker,
}

impl<'a, T: StandaloneImportUsageTracker> UnusedStandaloneImportsRule<'a, T> {
    /// Creates a new [`UnusedStandaloneImportsRule`].
    pub fn new(
        template_type_checker: T,
        type_checking_config: TypeCheckingConfig,
        imported_symbols_tracker: &'a ImportedSymbolsTracker,
    ) -> Self {
        Self {
            template_type_checker,
            type_checking_config,
            imported_symbols_tracker,
        }
    }

    fn get_unused_symbols(
        &self,
        metadata: &DirectiveMeta,
        used_directives: &FxHashSet<ClassDeclaration>,
        used_pipes: &FxHashSet<String>,
    ) -> Option<Vec<Reference<ClassDeclaration>>> {
        let imports = metadata.imports.as_ref()?;
        let raw_imports = metadata.raw_imports?;

        let mut unused: Vec<Reference<ClassDeclaration>> = Vec::new();

        for current in imports {
            if used_directives.contains(&current.node) {
                continue;
            }

            if let Some(dir_meta) = self.template_type_checker.get_directive_metadata(&current.node)
            {
                if dir_meta.is_standalone
                    && !is_potential_shared_reference(current, raw_imports)
                {
                    unused.push(current.clone());
                }
                continue;
            }

            if let Some(pipe_meta) = self.template_type_checker.get_pipe_metadata(&current.node)
                && pipe_meta.is_standalone
                && let Some(pipe_name) = &pipe_meta.name
                && !used_pipes.contains(pipe_name)
                && !is_potential_shared_reference(current, raw_imports)
            {
                unused.push(current.clone());
            }
        }

        (!unused.is_empty()).then_some(unused)
    }
}

impl<T: StandaloneImportUsageTracker> SourceFileValidationRule
    for UnusedStandaloneImportsRule<'_, T>
{
    fn should_check(&self, source_file: P<SourceFile>) -> bool {
        self.type_checking_config.unused_standalone_imports != TcbDiagnosticBehavior::Suppress
            && (self.imported_symbols_tracker.has_named_import(
                source_file,
                "Component",
                "@angular/core",
            ) || self
                .imported_symbols_tracker
                .has_namespace_import(source_file, "@angular/core"))
    }

    #[inline]
    fn node_filter(&self) -> RuleNodeFilter {
        RuleNodeFilter::ClassDeclarationOnly
    }

    fn check_node(&self, node: P<Node>) -> Vec<NgDiagnostic> {
        if !is_class_declaration(node) {
            return Vec::new();
        }
        let Some(cls) = ClassDeclaration::try_from_node(node) else {
            return Vec::new();
        };
        let Some(metadata) = self.template_type_checker.get_directive_metadata(&cls) else {
            return Vec::new();
        };

        let Some(raw_imports) = metadata.raw_imports else {
            return Vec::new();
        };
        let Some(imports) = metadata.imports.as_ref().filter(|i| !i.is_empty()) else {
            return Vec::new();
        };
        if !metadata.is_standalone {
            return Vec::new();
        }

        let Some(used_directives) = self.template_type_checker.get_used_directive_decls(&cls)
        else {
            return Vec::new();
        };
        let Some(used_pipes_list) = self.template_type_checker.get_used_pipes(&cls) else {
            return Vec::new();
        };

        let used_pipes: FxHashSet<String> = used_pipes_list.into_iter().collect();

        let Some(unused) = self.get_unused_symbols(&metadata, &used_directives, &used_pipes) else {
            return Vec::new();
        };

        let category =
            if self.type_checking_config.unused_standalone_imports == TcbDiagnosticBehavior::Error {
                NgDiagnosticCategory::Error
            } else {
                NgDiagnosticCategory::Warning
            };

        if unused.len() == imports.len()
            && let Some(prop_assign) = closest_node(raw_imports, is_property_assignment)
        {
            return vec![make_diagnostic_with_category(
                ErrorCode::UnusedStandaloneImports,
                prop_assign.as_property_assignment().name(),
                "All imports are unused",
                None,
                category,
            )];
        }

        let node_sf = get_source_file(node);
        unused
            .into_iter()
            .map(|ref_| {
                let diagnostic_node = ref_
                    .get_identity_in_expression(raw_imports)
                    .or_else(|| node_sf.and_then(|sf| ref_.get_identity_in(sf)))
                    .unwrap_or(raw_imports);
                make_diagnostic_with_category(
                    ErrorCode::UnusedStandaloneImports,
                    diagnostic_node,
                    format!(
                        "{} is not used within the template of {}",
                        ref_.node.name, metadata.name
                    ),
                    None,
                    category,
                )
            })
            .collect()
    }
}

fn is_potential_shared_reference(
    reference: &Reference<ClassDeclaration>,
    raw_imports: P<Node>,
) -> bool {
    if reference.get_identity_in_expression(raw_imports).is_some() {
        return false;
    }

    let Some(sf) = get_source_file(raw_imports) else {
        return true;
    };

    let mut current = reference.get_identity_in(sf);
    while let Some(cur) = current {
        if is_variable_statement(cur) {
            return has_export_modifier(cur);
        }
        current = cur.parent();
    }

    true
}

fn closest_node(start: P<Node>, predicate: fn(P<Node>) -> bool) -> Option<P<Node>> {
    let mut current = start.parent();
    while let Some(cur) = current {
        if predicate(cur) {
            return Some(cur);
        }
        current = cur.parent();
    }
    None
}

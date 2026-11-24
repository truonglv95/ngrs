//! Public evaluator traits (`ForeignFunctionResolver`, `ForeignTypeResolver`, `DependencyTracker`)
//! and [`PartialEvaluator`] entry point.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/partial_evaluator/src/interface.ts`.

use std::sync::Arc;

use tsrs_ast::{Node, SourceFile};
use tsrs_core::P;

use super::dynamic::DynamicValue;
use super::interpreter::{EvalContext, StaticInterpreter};
use super::result::ResolvedValue;
use crate::file_system::AbsoluteFsPath;
use crate::imports::{OwningModule, Reference};
use crate::reflection::ReflectionHost;

/// Tracks cross-file and resource dependencies discovered during static evaluation.
///
/// Mirrors `DependencyTracker` in `@angular/compiler-cli/src/ngtsc/incremental/api.ts`.
pub trait DependencyTracker {
    /// Records that `from` depends on TypeScript/d.ts source file `on`.
    fn add_dependency(&self, from: P<SourceFile>, on: P<SourceFile>);

    /// Records that `from` depends on external resource file `on` (e.g. template or stylesheet).
    fn add_resource_dependency(&self, from: P<SourceFile>, on: &AbsoluteFsPath) {
        let _ = (from, on);
    }

    /// Records that `file` contains a broken/unresolvable import dependency.
    fn record_dependency_analysis_failure(&self, file: P<SourceFile>);
}

impl<T: DependencyTracker + ?Sized> DependencyTracker for &T {
    fn add_dependency(&self, from: P<SourceFile>, on: P<SourceFile>) {
        (**self).add_dependency(from, on);
    }

    fn add_resource_dependency(&self, from: P<SourceFile>, on: &AbsoluteFsPath) {
        (**self).add_resource_dependency(from, on);
    }

    fn record_dependency_analysis_failure(&self, file: P<SourceFile>) {
        (**self).record_dependency_analysis_failure(file);
    }
}

impl<T: DependencyTracker + ?Sized> DependencyTracker for Box<T> {
    fn add_dependency(&self, from: P<SourceFile>, on: P<SourceFile>) {
        (**self).add_dependency(from, on);
    }

    fn add_resource_dependency(&self, from: P<SourceFile>, on: &AbsoluteFsPath) {
        (**self).add_resource_dependency(from, on);
    }

    fn record_dependency_analysis_failure(&self, file: P<SourceFile>) {
        (**self).record_dependency_analysis_failure(file);
    }
}

impl<T: DependencyTracker + ?Sized> DependencyTracker for Arc<T> {
    fn add_dependency(&self, from: P<SourceFile>, on: P<SourceFile>) {
        (**self).add_dependency(from, on);
    }

    fn add_resource_dependency(&self, from: P<SourceFile>, on: &AbsoluteFsPath) {
        (**self).add_resource_dependency(from, on);
    }

    fn record_dependency_analysis_failure(&self, file: P<SourceFile>) {
        (**self).record_dependency_analysis_failure(file);
    }
}

/// Resolves calls to foreign or complex functions (such as `forwardRef`, `ModuleWithProviders`
/// factories, or animation helpers) during static evaluation.
///
/// Mirrors `ForeignFunctionResolver` in `@angular/compiler-cli/src/ngtsc/partial_evaluator/src/interface.ts`.
pub trait ForeignFunctionResolver {
    /// Attempts to statically resolve `call_expr` invoking `fn_ref`.
    ///
    /// Implementations should call `resolve_expr` to evaluate extracted AST sub-expressions in the
    /// appropriate module context, or return `ResolvedValue::Dynamic(Box::new(unresolvable))` when
    /// `fn_ref` is not handled by this resolver.
    fn resolve(
        &self,
        fn_ref: &Reference,
        call_expr: P<Node>,
        resolve_expr: &mut dyn FnMut(P<Node>) -> ResolvedValue,
        unresolvable: DynamicValue,
    ) -> ResolvedValue;
}

impl<F> ForeignFunctionResolver for F
where
    F: Fn(&Reference, P<Node>, &mut dyn FnMut(P<Node>) -> ResolvedValue, DynamicValue) -> ResolvedValue,
{
    fn resolve(
        &self,
        fn_ref: &Reference,
        call_expr: P<Node>,
        resolve_expr: &mut dyn FnMut(P<Node>) -> ResolvedValue,
        unresolvable: DynamicValue,
    ) -> ResolvedValue {
        (self)(fn_ref, call_expr, resolve_expr, unresolvable)
    }
}

/// Extracts an inner `TypeNode` from domain-specific wrapper types (such as `ModuleWithProviders<T>`)
/// during [`PartialEvaluator::evaluate_type`].
///
/// Mirrors `ForeignTypeResolver` in `@angular/compiler-cli/src/ngtsc/partial_evaluator/src/interface.ts`.
pub trait ForeignTypeResolver {
    fn resolve_type(&self, type_node: P<Node>) -> Option<P<Node>>;
}

impl<F> ForeignTypeResolver for F
where
    F: Fn(P<Node>) -> Option<P<Node>>,
{
    fn resolve_type(&self, type_node: P<Node>) -> Option<P<Node>> {
        (self)(type_node)
    }
}

/// Evaluates TypeScript expressions and `.d.ts` type annotations statically to [`ResolvedValue`]s.
///
/// Note on `tsrs` deadlock safety: [`PartialEvaluator`] never holds a `CheckerHandle` across calls
/// into [`ReflectionHost`]; all semantic symbol/declaration queries flow through `host` directly.
///
/// Mirrors `PartialEvaluator` in `@angular/compiler-cli/src/ngtsc/partial_evaluator/src/interface.ts`.
pub struct PartialEvaluator<'a, H: ReflectionHost + ?Sized = dyn ReflectionHost> {
    host: &'a H,
    dependency_tracker: Option<&'a dyn DependencyTracker>,
}

impl<'a, H: ReflectionHost + ?Sized> PartialEvaluator<'a, H> {
    /// Creates a new [`PartialEvaluator`] backed by `host` and an optional [`DependencyTracker`].
    pub fn new(host: &'a H, dependency_tracker: Option<&'a dyn DependencyTracker>) -> Self {
        Self {
            host,
            dependency_tracker,
        }
    }

    /// Returns a reference to the underlying [`ReflectionHost`].
    #[inline]
    pub fn host(&self) -> &'a H {
        self.host
    }

    /// Returns the attached [`DependencyTracker`], if any.
    #[inline]
    pub fn dependency_tracker(&self) -> Option<&'a dyn DependencyTracker> {
        self.dependency_tracker
    }

    /// Statically evaluates `expr` without a custom [`ForeignFunctionResolver`].
    #[inline]
    pub fn evaluate(&self, expr: P<Node>) -> ResolvedValue {
        self.evaluate_with_resolver(expr, None)
    }

    /// Statically evaluates `expr` with an optional [`ForeignFunctionResolver`].
    pub fn evaluate_with_resolver(
        &self,
        expr: P<Node>,
        foreign_function_resolver: Option<&dyn ForeignFunctionResolver>,
    ) -> ResolvedValue {
        let interpreter = StaticInterpreter::new(self.host, self.dependency_tracker);
        let originating_file = tsrs_ast::get_source_file_of_node(expr);
        let resolution_context = originating_file
            .map_or_else(String::new, |sf| sf.file_name().to_owned());
        let ctx = EvalContext {
            originating_file,
            absolute_module_name: None,
            resolution_context,
            is_ambient: false,
            scope: rustc_hash::FxHashMap::default(),
            foreign_function_resolver,
            foreign_type_resolver: None,
        };
        interpreter.visit(expr, &ctx)
    }

    /// Statically evaluates a `ts.TypeNode` (e.g. `.d.ts` `ɵmod` metadata tuples, `typeof X`,
    /// `ReturnType<typeof X.forRoot>`) to a [`ResolvedValue`].
    pub fn evaluate_type(
        &self,
        type_node: P<Node>,
        owning_module: Option<&OwningModule>,
        foreign_function_resolver: Option<&dyn ForeignFunctionResolver>,
        foreign_type_resolver: Option<&dyn ForeignTypeResolver>,
    ) -> ResolvedValue {
        let interpreter = StaticInterpreter::new(self.host, self.dependency_tracker);
        let originating_file = tsrs_ast::get_source_file_of_node(type_node);
        let (absolute_module_name, resolution_context) = match owning_module {
            Some(om) => (Some(om.specifier.clone()), om.resolution_context.clone()),
            None => (
                None,
                originating_file.map_or_else(String::new, |sf| sf.file_name().to_owned()),
            ),
        };
        let ctx = EvalContext {
            originating_file,
            absolute_module_name,
            resolution_context,
            is_ambient: false,
            scope: rustc_hash::FxHashMap::default(),
            foreign_function_resolver,
            foreign_type_resolver,
        };
        interpreter.visit_type(type_node, &ctx)
    }
}

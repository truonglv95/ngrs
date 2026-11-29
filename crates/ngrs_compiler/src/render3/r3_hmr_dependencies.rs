//! Port of `@angular/compiler/src/render3/r3_hmr_dependencies.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/r3_hmr_dependencies.ts`

use std::collections::HashSet;
use std::hash::BuildHasher;

use indexmap::IndexSet;
use rustc_hash::FxHashSet;

use crate::output::output_ast::{
    Expression, ExternalExpr, ReadVarExpr, RecursiveAstVisitor, Statement, WrappedNode,
    WrappedNodeExpr,
};
use crate::render3::r3_hmr_compiler::{R3HmrLocalDependency, R3HmrNamespaceDependency};
use crate::render3::util::R3CompiledExpression;
use crate::render3::view::api::R3ComponentDeferMetadata;

/// Factory output inspected by [`extract_hmr_dependencies_from_output`].
#[derive(Debug, Clone, PartialEq)]
pub struct HmrFactoryOutput {
    pub initializer: Option<Expression>,
    pub statements: Vec<Statement>,
}

/// Compiled output of a class that HMR inspects for file-level dependencies to capture.
#[derive(Debug, Clone, PartialEq)]
pub struct HmrCompiledOutput {
    /// Compiled component definition.
    pub definition: R3CompiledExpression,
    /// Compiled component factory.
    pub factory: HmrFactoryOutput,
    /// Metadata about the defer blocks in the component.
    pub defer_block_metadata: R3ComponentDeferMetadata,
    /// Compiled `setClassMetadata` statement, if any.
    pub class_metadata: Option<Statement>,
    /// Compiled `setClassDebugInfo` statement, if any.
    pub debug_info: Option<Statement>,
}

/// Candidate read item discovered by [`PotentialTopLevelReadsVisitor`].
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq)]
pub enum HmrReadItem<T> {
    ReadVar(ReadVarExpr),
    Wrapped(T),
}

/// Resolves candidate reads discovered by [`PotentialTopLevelReadsVisitor`] to top-level bindings.
pub trait HmrReadResolver<T> {
    /// Name of the top-level binding a read refers to.
    fn get_name(&self, read: &HmrReadItem<T>) -> String;

    /// Expression standing in for the read in the HMR initializer's capture list, or `None` when
    /// it has no runtime representation (disabling HMR for the class).
    fn get_runtime_representation(&self, read: &HmrReadItem<T>) -> Option<Expression>;
}

/// Extracts reads from host [`WrappedNode`]s inside [`WrappedNodeExpr`].
pub trait WrappedNodeReadsExtractor<T> {
    fn add_wrapped_node_reads(&mut self, node: &WrappedNode, all_reads: &mut Vec<HmrReadItem<T>>);
}

/// No-op [`WrappedNodeReadsExtractor`] used when AST nodes contain no host [`WrappedNodeExpr`]s.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopWrappedNodeReadsExtractor;

impl<T> WrappedNodeReadsExtractor<T> for NoopWrappedNodeReadsExtractor {
    fn add_wrapped_node_reads(
        &mut self,
        _node: &WrappedNode,
        _all_reads: &mut Vec<HmrReadItem<T>>,
    ) {
    }
}

impl<T, F> WrappedNodeReadsExtractor<T> for F
where
    F: FnMut(&WrappedNode, &mut Vec<HmrReadItem<T>>),
{
    fn add_wrapped_node_reads(&mut self, node: &WrappedNode, all_reads: &mut Vec<HmrReadItem<T>>) {
        self(node, all_reads);
    }
}

/// Read-only membership lookup over top-level identifier names (`ReadonlySet<string>` in TS).
pub trait TopLevelSymbolSet {
    fn contains_symbol(&self, name: &str) -> bool;
}

impl<S: BuildHasher> TopLevelSymbolSet for HashSet<String, S> {
    fn contains_symbol(&self, name: &str) -> bool {
        self.contains(name)
    }
}

impl<S: BuildHasher> TopLevelSymbolSet for IndexSet<String, S> {
    fn contains_symbol(&self, name: &str) -> bool {
        self.contains(name)
    }
}

impl TopLevelSymbolSet for [String] {
    fn contains_symbol(&self, name: &str) -> bool {
        self.iter().any(|s| s == name)
    }
}

/// File-level dependencies that the HMR initializer needs to capture and forward.
#[derive(Debug, Clone, PartialEq)]
pub struct HmrDependencies {
    pub local: Vec<R3HmrLocalDependency>,
    pub external: Vec<R3HmrNamespaceDependency>,
}

/// Visitor that traverses an Output AST collecting potential top-level variable reads and external
/// module namespace reads.
#[derive(Debug, Clone)]
pub struct PotentialTopLevelReadsVisitor<T = (), E = NoopWrappedNodeReadsExtractor> {
    pub all_reads: Vec<HmrReadItem<T>>,
    pub namespace_reads: IndexSet<String>,
    pub extractor: E,
}

impl<T> Default for PotentialTopLevelReadsVisitor<T, NoopWrappedNodeReadsExtractor> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> PotentialTopLevelReadsVisitor<T, NoopWrappedNodeReadsExtractor> {
    pub fn new() -> Self {
        Self {
            all_reads: Vec::new(),
            namespace_reads: IndexSet::new(),
            extractor: NoopWrappedNodeReadsExtractor,
        }
    }
}

impl<T, E: WrappedNodeReadsExtractor<T>> PotentialTopLevelReadsVisitor<T, E> {
    pub fn with_extractor(extractor: E) -> Self {
        Self {
            all_reads: Vec::new(),
            namespace_reads: IndexSet::new(),
            extractor,
        }
    }
}

impl<T, E: WrappedNodeReadsExtractor<T>> RecursiveAstVisitor
    for PotentialTopLevelReadsVisitor<T, E>
{
    type Context = ();

    fn visit_external_expr(&mut self, ast: &ExternalExpr, context: &mut Self::Context) {
        if let Some(module_name) = &ast.value.module_name {
            self.namespace_reads.insert(module_name.to_string());
        }
        if let Some(params) = &ast.type_params {
            for param in params {
                self.visit_type(param, context);
            }
        }
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_read_var_expr(&mut self, ast: &ReadVarExpr, context: &mut Self::Context) {
        self.all_reads.push(HmrReadItem::ReadVar(ast.clone()));
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }

    fn visit_wrapped_node_expr(&mut self, ast: &WrappedNodeExpr, context: &mut Self::Context) {
        self.extractor
            .add_wrapped_node_reads(&ast.node, &mut self.all_reads);
        if let Some(ty) = &ast.r#type {
            self.visit_type(ty, context);
        }
    }
}

/// Extracts file-level dependencies that the HMR initializer needs to capture and forward.
pub fn extract_hmr_dependencies_from_output<T, E, S, R>(
    class_name: Option<&str>,
    output: &HmrCompiledOutput,
    visitor: &mut PotentialTopLevelReadsVisitor<T, E>,
    available_top_level: &S,
    resolver: &R,
) -> Option<HmrDependencies>
where
    E: WrappedNodeReadsExtractor<T>,
    S: TopLevelSymbolSet + ?Sized,
    R: HmrReadResolver<T> + ?Sized,
{
    let mut ctx = ();

    visitor.visit_expr(&output.definition.expression, &mut ctx);
    visitor.visit_all_statements(&output.definition.statements, &mut ctx);
    if let Some(initializer) = &output.factory.initializer {
        visitor.visit_expr(initializer, &mut ctx);
    }
    visitor.visit_all_statements(&output.factory.statements, &mut ctx);
    if let Some(class_metadata) = &output.class_metadata {
        visitor.visit_stmt(class_metadata, &mut ctx);
    }
    if let Some(debug_info) = &output.debug_info {
        visitor.visit_stmt(debug_info, &mut ctx);
    }

    match &output.defer_block_metadata {
        R3ComponentDeferMetadata::PerBlock { blocks } => {
            for (_, loader) in blocks {
                if let Some(loader) = loader {
                    visitor.visit_expr(loader, &mut ctx);
                }
            }
        }
        R3ComponentDeferMetadata::PerComponent { dependencies_fn } => {
            if let Some(dep_fn) = dependencies_fn {
                visitor.visit_expr(dep_fn, &mut ctx);
            }
        }
    }

    let mut local: Vec<R3HmrLocalDependency> = Vec::new();
    let mut seen_locals: FxHashSet<String> = FxHashSet::default();

    for read_node in &visitor.all_reads {
        let read_name = resolver.get_name(read_node);
        if class_name != Some(read_name.as_str())
            && !seen_locals.contains(&read_name)
            && available_top_level.contains_symbol(&read_name)
        {
            let runtime_representation = resolver.get_runtime_representation(read_node)?;
            seen_locals.insert(read_name.clone());
            local.push(R3HmrLocalDependency {
                name: read_name,
                runtime_representation,
            });
        }
    }

    let external: Vec<R3HmrNamespaceDependency> = visitor
        .namespace_reads
        .iter()
        .enumerate()
        .map(|(index, name)| R3HmrNamespaceDependency {
            module_name: name.clone(),
            assigned_name: format!("ɵhmr{index}"),
        })
        .collect();

    Some(HmrDependencies { local, external })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::output::JsEmitter;
    use crate::output::output_ast::{DYNAMIC_TYPE, ExternalReference, import_expr, variable};
    use crate::render3::r3_hmr_compiler::{R3HmrMetadata, compile_hmr_initializer};

    struct SimpleResolver {
        disallow: Option<String>,
    }

    impl HmrReadResolver<String> for SimpleResolver {
        fn get_name(&self, read: &HmrReadItem<String>) -> String {
            match read {
                HmrReadItem::ReadVar(rv) => rv.name.clone(),
                HmrReadItem::Wrapped(name) => name.clone(),
            }
        }

        fn get_runtime_representation(&self, read: &HmrReadItem<String>) -> Option<Expression> {
            let name = self.get_name(read);
            if self.disallow.as_deref() == Some(name.as_str()) {
                None
            } else {
                Some(variable(name))
            }
        }
    }

    #[test]
    fn extracts_local_and_external_hmr_dependencies_and_emits_initializer() {
        let def_expr = import_expr(ExternalReference::new(
            Some("@angular/core"),
            Some("ɵɵdefineComponent"),
        ))
        .call_fn(vec![
            variable("MyComp"),
            variable("HelperDir"),
            variable("localFnVar"),
            import_expr(ExternalReference::new(Some("@angular/common"), Some("NgIf"))),
        ]);

        let output = HmrCompiledOutput {
            definition: R3CompiledExpression {
                expression: def_expr,
                r#type: DYNAMIC_TYPE,
                statements: vec![variable("HelperPipe").to_stmt()],
            },
            factory: HmrFactoryOutput {
                initializer: Some(variable("InjectedSvc")),
                statements: Vec::new(),
            },
            defer_block_metadata: R3ComponentDeferMetadata::PerComponent {
                dependencies_fn: Some(variable("DeferDep")),
            },
            class_metadata: None,
            debug_info: None,
        };

        let mut top_level: IndexSet<String> = IndexSet::new();
        for sym in ["MyComp", "HelperDir", "HelperPipe", "InjectedSvc", "DeferDep"] {
            top_level.insert(sym.to_string());
        }

        let mut visitor = PotentialTopLevelReadsVisitor::<String, _>::new();
        let deps = extract_hmr_dependencies_from_output(
            Some("MyComp"),
            &output,
            &mut visitor,
            &top_level,
            &SimpleResolver { disallow: None },
        )
        .expect("dependencies should resolve");

        let local_names: Vec<&str> = deps.local.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(
            local_names,
            vec!["HelperDir", "HelperPipe", "InjectedSvc", "DeferDep"]
        );
        assert_eq!(
            deps.external,
            vec![
                R3HmrNamespaceDependency {
                    module_name: "@angular/core".to_string(),
                    assigned_name: "ɵhmr0".to_string(),
                },
                R3HmrNamespaceDependency {
                    module_name: "@angular/common".to_string(),
                    assigned_name: "ɵhmr1".to_string(),
                },
            ]
        );

        let hmr_meta = R3HmrMetadata {
            r#type: variable("MyComp"),
            class_name: "MyComp".to_string(),
            file_path: "app.ts".to_string(),
            namespace_dependencies: deps.external,
            local_dependencies: deps.local,
        };
        let init_js = JsEmitter::new().emit_statements(&[compile_hmr_initializer(&hmr_meta).to_stmt()]);
        assert!(init_js.contains("[i0, i1],[HelperDir, HelperPipe, InjectedSvc, DeferDep]"));

        // Returns None when a top-level dependency lacks a runtime representation
        let mut visitor2 = PotentialTopLevelReadsVisitor::<String, _>::new();
        let none_res = extract_hmr_dependencies_from_output(
            Some("MyComp"),
            &output,
            &mut visitor2,
            &top_level,
            &SimpleResolver {
                disallow: Some("HelperDir".to_string()),
            },
        );
        assert!(none_res.is_none());
    }
}

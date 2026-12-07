//! Angular `ngtsc` template indexer (`@angular/compiler-cli/src/ngtsc/indexer/`).
//!
//! Re-exports core indexer types from `ngrs_compiler::indexer` and provides [`NgtscIndexingContext`],
//! [`DeclarationNodeAdapter`], [`NgtscBoundTemplate`], and [`generate_analysis`] bridging `ngrs_ngtsc`
//! component [`Reference`]s, [`ClassDeclaration`]s, [`DeclarationNode`]s, external/inline
//! [`ParseSourceFile`]s, [`BoundTarget`]s, and [`TypeCheckScope`]s into [`IndexedComponent`] maps.
//!
//! Reference:
//! - `_submodules/angular/packages/compiler-cli/src/ngtsc/indexer/index.ts`
//! - `_submodules/angular/packages/compiler-cli/src/ngtsc/annotations/component/src/handler.ts`
//! - `_submodules/angular/packages/compiler-cli/src/ngtsc/core/src/compiler.ts`

use std::ops::{Deref, DerefMut};

use indexmap::IndexMap;
pub use ngrs_compiler::indexer::{
    AbsoluteSourceSpan, AbstractBoundTemplate, AttributeIdentifier, BoundAttributeIdentifier,
    BoundBindingConsumer, BoundReferenceTarget, BoundTargetAdapter, ComponentInfo,
    DirectiveHostIdentifier, DirectiveReference, ElementIdentifier, ElementOrTemplateIdentifier,
    ExpressionTargetIdentifier, IdentifierKind, IndexedComponent, IndexedComponentTemplate,
    IndexerComponentInfo, IndexerError, IndexerVisitor, IndexingContext, LetDeclarationIdentifier,
    MethodIdentifier, NodeAdapter, PipeIdentifier, PropertyIdentifier, ReferenceIdentifier,
    ReferenceIdentifierTarget, TargetNode, TemplateIdentifier, TemplateIdentifiersResult,
    TemplateMeta, TemplateNodeIdentifier, TopLevelIdentifier, UsedDirective, VariableIdentifier,
    generate_indexer_analysis, get_indexer_template_identifiers, get_template_identifiers,
};
use ngrs_compiler::render3::view::t2_api::{BoundTarget, Target, TargetBinder};
use ngrs_compiler::util::ParseSourceFile;
use tsrs_ast::{get_source_file_of_node, is_class_declaration};

use crate::annotations::component::ComponentAnalysisData;
use crate::imports::Reference;
use crate::metadata::{DirectiveMeta, MetadataReader, PipeMeta};
use crate::reflection::{ClassDeclaration, DeclarationNode};
use crate::scope::{
    ComponentScope, ComponentScopeReader, HostDirectivesLookup, TypeCheckScope,
    TypeCheckScopeLookup, TypeCheckScopeRegistry,
};
use crate::util::typescript::identifier_of_node;

/// [`NodeAdapter`] extracting component class names and containing `SourceFile` paths from
/// TypeScript [`DeclarationNode`]s (`P<tsrs_ast::Node>`).
///
/// Mirrors the `adapter: NodeAdapter<DeclarationNode>` constructed in `NgCompiler.getIndexedComponents()`.
#[derive(Debug, Clone, Copy, Default)]
pub struct DeclarationNodeAdapter;

impl NodeAdapter<DeclarationNode> for DeclarationNodeAdapter {
    fn get_name(&self, node: &DeclarationNode) -> String {
        if is_class_declaration(*node) {
            return node
                .name()
                .map_or_else(String::new, |name_node| name_node.text().to_owned());
        }
        identifier_of_node(*node)
            .map_or_else(String::new, |id_node| id_node.text().to_owned())
    }

    fn get_file_name(&self, node: &DeclarationNode) -> String {
        get_source_file_of_node(*node)
            .map_or_else(String::new, |sf| sf.file_name().to_owned())
    }
}

/// [`NodeAdapter`] operating directly on [`ClassDeclaration`] handles.
#[derive(Debug, Clone, Copy, Default)]
pub struct ClassDeclarationNodeAdapter;

impl NodeAdapter<ClassDeclaration> for ClassDeclarationNodeAdapter {
    fn get_name(&self, node: &ClassDeclaration) -> String {
        node.name.clone()
    }

    fn get_file_name(&self, node: &ClassDeclaration) -> String {
        node.source_file_path.clone()
    }
}

/// Bridges an `ngrs_compiler` [`BoundTarget<DirectiveMeta>`] and resolved pipe map into an
/// [`AbstractBoundTemplate<DeclarationNode>`] suitable for `ngrs_compiler::indexer`.
///
/// Mirrors `abstractBoundTemplate` in `ComponentDecoratorHandler.index()`.
pub struct NgtscBoundTemplate<B> {
    bound_target: B,
    pipes: IndexMap<String, DeclarationNode>,
}

impl<B: BoundTarget<DirectiveMeta>> NgtscBoundTemplate<B> {
    /// Creates a new [`NgtscBoundTemplate`] from `bound_target` and a map of `pipe_name -> DeclarationNode`.
    pub fn new(bound_target: B, pipes: IndexMap<String, DeclarationNode>) -> Self {
        Self {
            bound_target,
            pipes,
        }
    }

    /// Creates a new [`NgtscBoundTemplate`] from `bound_target` and [`PipeMeta`] entries (such as
    /// `TypeCheckScope::pipes`).
    pub fn from_pipe_metas(bound_target: B, pipes: &IndexMap<String, PipeMeta>) -> Self {
        let mapped = pipes
            .iter()
            .map(|(name, meta)| (name.clone(), meta.r#ref.node.node))
            .collect();
        Self::new(bound_target, mapped)
    }

    /// Creates a new [`NgtscBoundTemplate`] from `bound_target` and pipe [`Reference`] entries.
    pub fn from_pipe_references(
        bound_target: B,
        pipes: &IndexMap<String, Reference<ClassDeclaration>>,
    ) -> Self {
        let mapped = pipes
            .iter()
            .map(|(name, r)| (name.clone(), r.node.node))
            .collect();
        Self::new(bound_target, mapped)
    }

    #[inline]
    pub fn bound_target(&self) -> &B {
        &self.bound_target
    }
}

impl<B: BoundTarget<DirectiveMeta>> AbstractBoundTemplate<DeclarationNode> for NgtscBoundTemplate<B> {
    fn get_directives_of_node(
        &self,
        node: &ngrs_compiler::render3::view::t2_api::DirectiveOwnerNode,
    ) -> Option<Vec<DirectiveReference<DeclarationNode>>> {
        let owner = match node {
            ngrs_compiler::render3::view::t2_api::DirectiveOwnerNode::Element(el) => {
                ngrs_compiler::render3::view::t2_api::DirectiveOwner::Element(el.clone())
            }
            ngrs_compiler::render3::view::t2_api::DirectiveOwnerNode::Template(tpl) => {
                ngrs_compiler::render3::view::t2_api::DirectiveOwner::Template(tpl.clone())
            }
        };
        let dirs = self.bound_target.get_directives_of_node(&owner)?;
        Some(
            dirs.iter()
                .map(|dir| DirectiveReference::new(dir.r#ref.node.node, dir.selector.clone()))
                .collect(),
        )
    }

    fn get_reference_target(
        &self,
        reference: &ngrs_compiler::render3::r3_ast::Reference,
    ) -> Option<BoundReferenceTarget<DeclarationNode>> {
        use ngrs_compiler::render3::view::t2_api::ReferenceTarget;
        match self.bound_target.get_reference_target(reference)? {
            ReferenceTarget::Element(el) => Some(BoundReferenceTarget::Element(el.clone())),
            ReferenceTarget::Template(tpl) => Some(BoundReferenceTarget::Template(tpl.clone())),
            ReferenceTarget::Directive { directive, node } => {
                Some(BoundReferenceTarget::Directive {
                    node: node.clone(),
                    directive: directive.r#ref.node.node,
                })
            }
        }
    }

    fn get_consumer_of_binding(
        &self,
        binding: &ngrs_compiler::render3::view::t2_api::BindingNode,
    ) -> Option<BoundBindingConsumer<DeclarationNode>> {
        use ngrs_compiler::render3::view::t2_api::BindingConsumer;
        match self.bound_target.get_consumer_of_binding(binding)? {
            BindingConsumer::Directive(dir) => {
                Some(BoundBindingConsumer::Directive(dir.r#ref.node.node))
            }
            BindingConsumer::Element(_) | BindingConsumer::Template(_) => None,
        }
    }

    fn get_expression_target(
        &self,
        ast: &ngrs_compiler::expression_parser::ast::AST,
    ) -> Option<ngrs_compiler::render3::view::t2_api::TemplateEntity> {
        self.bound_target.get_expression_target(ast).cloned()
    }

    fn get_used_directives(&self) -> Vec<UsedDirective<DeclarationNode>> {
        self.bound_target
            .get_used_directives()
            .into_iter()
            .map(|dir| UsedDirective {
                node: dir.r#ref.node.node,
                is_component: dir.is_component,
            })
            .collect()
    }

    fn get_template_ast(&self) -> Option<&[ngrs_compiler::render3::r3_ast::Node]> {
        self.bound_target.target().template.as_deref()
    }

    fn get_pipe(&self, name: &str) -> Option<DeclarationNode> {
        self.pipes.get(name).copied()
    }
}

/// `ngtsc`-specialized indexing context collecting component declarations (`DeclarationNode` /
/// `Reference<ClassDeclaration>`), [`BoundTarget<DirectiveMeta>`]s, and inline/external
/// [`ParseSourceFile`] metadata.
#[derive(Debug, Default)]
pub struct NgtscIndexingContext {
    inner: IndexingContext<DeclarationNode>,
}

impl NgtscIndexingContext {
    /// Creates an empty [`NgtscIndexingContext`].
    pub const fn new() -> Self {
        Self {
            inner: IndexingContext::new(),
        }
    }

    /// Borrows the underlying [`IndexingContext<DeclarationNode>`].
    #[inline]
    pub const fn as_inner(&self) -> &IndexingContext<DeclarationNode> {
        &self.inner
    }

    /// Mutably borrows the underlying [`IndexingContext<DeclarationNode>`].
    #[inline]
    pub fn as_inner_mut(&mut self) -> &mut IndexingContext<DeclarationNode> {
        &mut self.inner
    }

    /// Unwraps the underlying [`IndexingContext<DeclarationNode>`].
    #[inline]
    pub fn into_inner(self) -> IndexingContext<DeclarationNode> {
        self.inner
    }

    /// Registers a component from its [`Reference<ClassDeclaration>`], `selector`, `bound_target`,
    /// resolved `pipes`, and inline/external template [`ParseSourceFile`].
    pub fn add_component_from_bound_target<B>(
        &mut self,
        component_ref: &Reference<ClassDeclaration>,
        selector: Option<String>,
        bound_target: B,
        pipes: IndexMap<String, DeclarationNode>,
        is_inline: bool,
        file: ParseSourceFile,
    ) where
        B: BoundTarget<DirectiveMeta> + 'static,
    {
        self.inner.add_component(IndexerComponentInfo::new(
            component_ref.node.node,
            selector,
            Box::new(NgtscBoundTemplate::new(bound_target, pipes)),
            TemplateMeta::new(is_inline, file),
        ));
    }

    /// Registers a component analyzed by `ComponentDecoratorHandler` using its [`TypeCheckScope`]
    /// and [`ComponentScopeReader`] (mirroring `ComponentDecoratorHandler.index()` in Angular).
    ///
    /// Returns `true` if the component was added, or `false` if skipped due to poisoned analysis/scope
    /// when `use_poisoned_data` is `false`.
    pub fn index_analyzed_component<S, M, H>(
        &mut self,
        node: &ClassDeclaration,
        analysis: &ComponentAnalysisData,
        scope_reader: &dyn ComponentScopeReader,
        type_check_scope_registry: &TypeCheckScopeRegistry<S, M, H>,
        use_poisoned_data: bool,
    ) -> bool
    where
        S: ComponentScopeReader,
        M: MetadataReader,
        H: HostDirectivesLookup,
    {
        self.index_analyzed_component_with_lookup(
            node,
            analysis,
            scope_reader,
            type_check_scope_registry,
            use_poisoned_data,
        )
    }

    /// Object-safe variant of [`Self::index_analyzed_component`] accepting `&dyn TypeCheckScopeLookup`.
    pub fn index_analyzed_component_with_lookup(
        &mut self,
        node: &ClassDeclaration,
        analysis: &ComponentAnalysisData,
        scope_reader: &dyn ComponentScopeReader,
        type_check_scope_registry: &dyn TypeCheckScopeLookup,
        use_poisoned_data: bool,
    ) -> bool {
        if analysis.is_poisoned && !use_poisoned_data {
            return false;
        }

        if let Some(scope) = scope_reader.get_scope_for_component(node) {
            let scope_poisoned = match &scope {
                ComponentScope::NgModule(mod_scope) => {
                    mod_scope.compilation.is_poisoned || mod_scope.exported.is_poisoned
                }
                ComponentScope::Standalone(st_scope) => st_scope.is_poisoned,
            };
            if scope_poisoned && !use_poisoned_data {
                return false;
            }
        }

        let tc_scope: TypeCheckScope =
            type_check_scope_registry.get_type_check_scope(&Reference::new(node.clone()));
        let binder = tc_scope.create_target_binder();
        let bound_target = binder.bind(Target::from_template(analysis.template.diag_nodes.clone()));
        let bound_template = NgtscBoundTemplate::from_pipe_metas(bound_target, &tc_scope.pipes);

        self.inner.add_component(IndexerComponentInfo::new(
            node.node,
            analysis.meta.directive.selector.clone(),
            Box::new(bound_template),
            TemplateMeta::new(
                analysis.template.declaration.is_inline(),
                (*analysis.template.file).clone(),
            ),
        ));
        true
    }

    /// Generates the [`IndexedComponent`] map for all components registered in this context.
    pub fn generate_analysis(&self) -> IndexMap<DeclarationNode, IndexedComponent<DeclarationNode>> {
        generate_analysis(&self.inner)
    }
}

impl Deref for NgtscIndexingContext {
    type Target = IndexingContext<DeclarationNode>;

    fn deref(&self) -> &Self::Target {
        &self.inner
    }
}

impl DerefMut for NgtscIndexingContext {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.inner
    }
}

/// Generates [`IndexedComponent`] analysis entries from an [`IndexingContext<DeclarationNode>`]
/// using [`DeclarationNodeAdapter`].
///
/// Mirrors `generateAnalysis` / `NgCompiler.getIndexedComponents()` in `@angular/compiler-cli/src/ngtsc`.
pub fn generate_analysis(
    context: &IndexingContext<DeclarationNode>,
) -> IndexMap<DeclarationNode, IndexedComponent<DeclarationNode>> {
    generate_indexer_analysis(context, DeclarationNodeAdapter)
}

/// Generic variant of [`generate_analysis`] accepting any custom [`NodeAdapter<T>`].
pub fn generate_analysis_with_adapter<T, A>(
    context: &IndexingContext<T>,
    adapter: A,
) -> IndexMap<T, IndexedComponent<T>>
where
    T: Clone + Eq + std::hash::Hash,
    A: NodeAdapter<T>,
{
    generate_indexer_analysis(context, adapter)
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;
    use std::sync::Arc;

    use indexmap::IndexMap;
    use ngrs_compiler::directive_matching::{CssSelector, SelectorMatcher};
    use ngrs_compiler::property_mapping::{ClassPropertyMapping, InputOrOutput};
    use ngrs_compiler::render3::view::t2_api::{Target, TargetBinder};
    use ngrs_compiler::render3::view::t2_binder::R3TargetBinder;
    use ngrs_compiler::render3::view::template::{ParseTemplateOptions, parse_template};
    use ngrs_compiler::util::ParseSourceFile;
    use pretty_assertions::assert_eq;
    use tsrs_compiler::{Program, ProgramOptions, new_compiler_host, new_program};
    use tsrs_core::{
        CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
        tspath::ComparePathsOptions,
    };
    use tsrs_tsoptions::new_parsed_command_line;
    use tsrs_vfs::{FS, bundled, vfstest};

    use crate::file_system::testing::run_in_each_file_system;
    use crate::file_system::{NgtscCompilerHost, absolute_from, get_file_system};
    use crate::imports::Reference;
    use crate::metadata::{
        CompoundMetadataReader, CompoundMetadataRegistry, DirectiveMeta, DtsMetadataReader,
        HostDirectivesResolver, InputMapping, LocalMetadataRegistry, MetadataReader,
        MetadataRegistry, PipeMeta, ResourceRegistry,
    };
    use crate::partial_evaluator::PartialEvaluator;
    use crate::reflection::{ClassDeclaration, ReflectionHost, TypeScriptReflectionHost};
    use crate::resource::{AdapterResourceLoader, ResourceHost};
    use crate::scope::{
        CompoundComponentScopeReader, LocalModuleScopeRegistry, MetadataDtsModuleScopeResolver,
        StandaloneComponentScopeReader, TypeCheckScopeRegistry,
    };

    use super::*;

    fn make_program(files: &[(&str, &str)]) -> &'static Program {
        let root_files: Vec<String> = files
            .iter()
            .filter(|(p, _)| !p.starts_with("/node_modules/"))
            .map(|(p, _)| (*p).to_owned())
            .collect();
        let vfs = vfstest::from_map(files.iter().map(|&(k, v)| (k, v)), true);
        let fs: Arc<dyn FS> = Arc::new(bundled::wrap_fs(vfs));

        let opts = P::new(CompilerOptions {
            target: ScriptTarget::ES2022,
            module: ModuleKind::ES_NEXT,
            module_resolution: ModuleResolutionKind::BUNDLER,
            experimental_decorators: Tristate::True,
            strict: Tristate::True,
            no_lib: Tristate::True,
            single_threaded: Tristate::True,
            ..CompilerOptions::default()
        });
        let cmd = P::new(new_parsed_command_line(
            opts,
            root_files,
            Vec::new(),
            ComparePathsOptions {
                use_case_sensitive_file_names: true,
                current_directory: "/".to_owned(),
            },
        ));
        let host = new_compiler_host("/", fs, &bundled::default_lib_path(), None, None, None);
        let mut prog_opts = ProgramOptions::new(cmd, host);
        prog_opts.single_threaded = Tristate::True;
        new_program(&tsrs_core::Context::background(), prog_opts).expect("background Context cannot be canceled")
    }

    fn make_fs_program(files: &[(&str, &str)]) -> (&'static Program, NgtscCompilerHost) {
        let fs = get_file_system();
        let mut root_files = Vec::new();
        for &(raw_path, contents) in files {
            let abs = absolute_from(raw_path);
            fs.ensure_dir(&abs.dirname()).unwrap();
            fs.write_file_str(&abs, contents).unwrap();
            root_files.push(abs.into_string());
        }

        let opts = CompilerOptions {
            target: ScriptTarget::ES2022,
            module: ModuleKind::ES_NEXT,
            module_resolution: ModuleResolutionKind::BUNDLER,
            experimental_decorators: Tristate::True,
            strict: Tristate::True,
            no_lib: Tristate::True,
            single_threaded: Tristate::True,
            ..CompilerOptions::default()
        };
        let host = NgtscCompilerHost::new(Arc::clone(&fs), opts.clone());
        let cmd = P::new(new_parsed_command_line(
            P::new(opts),
            root_files,
            Vec::new(),
            ComparePathsOptions {
                use_case_sensitive_file_names: host.use_case_sensitive_file_names(),
                current_directory: host.get_current_directory(),
            },
        ));
        let program = host.create_single_threaded_program(cmd);
        (program, host)
    }

    fn get_class(program: &'static Program, file_name: &str, class_name: &str) -> ClassDeclaration {
        let sf = program
            .get_source_file(file_name)
            .unwrap_or_else(|| panic!("missing source file {file_name}"));
        for &stmt in sf.statements().nodes() {
            if let Some(cls) = ClassDeclaration::try_from_node(stmt)
                && cls.name == class_name
            {
                return cls;
            }
        }
        panic!("class {class_name} not found in {file_name}");
    }

    #[test]
    fn ngtsc_indexing_context_and_generate_analysis_across_file_systems() {
        run_in_each_file_system(|_os| {
            let (program, _) = make_fs_program(&[
                ("/app/parent.ts", "export class ParentCmp {}\nexport class ChildCmp {}\nexport class FmtPipe {}"),
            ]);
            let parent_path = absolute_from("/app/parent.ts");
            let ext_html_path = absolute_from("/app/parent.html");

            let parent_cls = get_class(program, parent_path.as_str(), "ParentCmp");
            let child_cls = get_class(program, parent_path.as_str(), "ChildCmp");
            let pipe_cls = get_class(program, parent_path.as_str(), "FmtPipe");

            // Build DirectiveMeta for ChildCmp with an @Input `label` and @Output `clicked`
            let mut child_meta = DirectiveMeta::new(Reference::new(child_cls.clone()));
            child_meta.selector = Some("child-cmp".to_owned());
            child_meta.is_component = true;
            child_meta.inputs = ClassPropertyMapping::from_entries([(
                "label".to_owned(),
                InputMapping::new("label", "label", false, false, None),
            )]);
            child_meta.outputs = ClassPropertyMapping::from_entries([(
                "clicked".to_owned(),
                InputOrOutput {
                    class_property_name: "clicked".to_owned(),
                    binding_property_name: "clicked".to_owned(),
                    is_signal: false,
                },
            )]);

            let mut matcher = SelectorMatcher::new();
            let parsed_sel = CssSelector::parse("child-cmp").unwrap();
            matcher.add_selectables(&parsed_sel, vec![child_meta]);

            let tpl_str = "<child-cmp [label]=\"title | fmt\" (clicked)=\"onChild($event)\"></child-cmp>";
            let parsed_tpl = parse_template(
                tpl_str,
                ext_html_path.as_str(),
                ParseTemplateOptions {
                    preserve_whitespaces: Some(true),
                    leading_trivia_chars: Some(Vec::new()),
                    ..ParseTemplateOptions::default()
                },
            );

            let binder = R3TargetBinder::new(Some(&matcher), None);
            let bound = binder.bind(Target::from_template(parsed_tpl.nodes));

            let mut pipes = IndexMap::new();
            pipes.insert("fmt".to_owned(), pipe_cls.node);

            // 1. External template preserves `ext_html_path`
            let mut ctx = NgtscIndexingContext::new();
            ctx.add_component_from_bound_target(
                &Reference::new(parent_cls.clone()),
                Some("parent-cmp".to_owned()),
                bound,
                pipes.clone(),
                false,
                ParseSourceFile::new(tpl_str, ext_html_path.as_str()),
            );

            let analysis = ctx.generate_analysis();
            assert_eq!(analysis.len(), 1);
            let indexed = analysis.get(&parent_cls.node).expect("ParentCmp indexed");
            assert_eq!(indexed.name, "ParentCmp");
            assert_eq!(indexed.selector.as_deref(), Some("parent-cmp"));
            assert_eq!(indexed.file_url, parent_path.as_str());
            assert_eq!(indexed.template.file_url, ext_html_path.as_str());
            assert!(indexed.errors.is_empty());

            // Verify ChildCmp directive reference, `label` Input, `clicked` Output, and `fmt` Pipe all point to exact `DeclarationNode`s!
            let child_el = indexed
                .template
                .identifiers
                .iter()
                .find_map(TopLevelIdentifier::as_element)
                .expect("<child-cmp> element");
            assert!(child_el.used_directives.contains(&DirectiveReference::new(
                child_cls.node,
                Some("child-cmp".to_owned()),
            )));
            assert!(indexed.template.identifiers.contains(&TopLevelIdentifier::BoundAttribute(
                BoundAttributeIdentifier::new(
                    "label",
                    AbsoluteSourceSpan::new(12, 17),
                    IdentifierKind::Input,
                    Some(TargetNode::new(child_cls.node)),
                )
            )));
            assert!(indexed.template.identifiers.contains(&TopLevelIdentifier::BoundAttribute(
                BoundAttributeIdentifier::new(
                    "clicked",
                    AbsoluteSourceSpan::new(34, 41),
                    IdentifierKind::Output,
                    Some(TargetNode::new(child_cls.node)),
                )
            )));
            assert!(indexed.template.identifiers.contains(&TopLevelIdentifier::Pipe(
                PipeIdentifier::new(
                    "fmt",
                    AbsoluteSourceSpan::new(28, 31),
                    Some(TargetNode::new(pipe_cls.node)),
                )
            )));

            // 2. Inline template uses `parent_path` as `template.file_url`
            let parsed_inline = parse_template("<div>{{inlineProp}}</div>", parent_path.as_str(), ParseTemplateOptions::default());
            let inline_bound = R3TargetBinder::<DirectiveMeta>::new(None, None)
                .bind(Target::from_template(parsed_inline.nodes));
            let mut inline_ctx = NgtscIndexingContext::new();
            inline_ctx.add_component_from_bound_target(
                &Reference::new(parent_cls.clone()),
                Some("parent-cmp".to_owned()),
                inline_bound,
                IndexMap::new(),
                true,
                ParseSourceFile::new("<div>{{inlineProp}}</div>", "/virtual/inline.html"),
            );
            let inline_analysis = generate_analysis(&inline_ctx);
            assert_eq!(
                inline_analysis[&parent_cls.node].template.file_url,
                parent_path.as_str()
            );
        });
    }

    #[test]
    fn indexes_component_analysis_data_end_to_end_via_component_decorator_handler() {
        use crate::annotations::component::{ComponentDecoratorHandler, ComponentHandlerOptions};
        use crate::annotations::ng_module::{
            InjectableClassRegistry, JitDeclarationRegistry, NoopReferencesRegistry,
        };
        use crate::cycles::{CycleAnalyzer, ImportGraph};
        use crate::file_system::testing::{MockOsKind, init_mock_file_system};
        use crate::imports::{
            ImportedSymbolsTracker, LocalIdentifierStrategy, ModuleResolver, ReferenceEmitter,
        };

        #[derive(Default)]
        struct EmptyResourceHost;
        impl ResourceHost for EmptyResourceHost {
            fn read_resource(&self, f: &str) -> Result<String, String> {
                Err(format!("ENOENT: {f}"))
            }
            fn file_exists(&self, _f: &str) -> bool {
                false
            }
            fn get_current_directory(&self) -> String {
                "/".to_owned()
            }
        }

        init_mock_file_system(MockOsKind::Unix, Some("/"));
        let program = make_program(&[
            (
                "/node_modules/@angular/core/index.d.ts",
                r"
                export declare function Component(meta: any): ClassDecorator;
                export declare function Pipe(meta: any): ClassDecorator;
                export declare function Input(alias?: string): PropertyDecorator;
                ",
            ),
            (
                "/app.ts",
                r"
                import { Component, Pipe, Input } from '@angular/core';

                @Component({ selector: 'badge-cmp', standalone: true, template: '<span></span>' })
                export class BadgeCmp {
                    @Input() text = '';
                }

                @Pipe({ name: 'shout', standalone: true })
                export class ShoutPipe {}

                @Component({
                    selector: 'app-root',
                    standalone: true,
                    imports: [BadgeCmp, ShoutPipe],
                    template: '@let msg = greeting; <badge-cmp #b [text]=`msg | shout`>{{ b }}</badge-cmp>',
                })
                export class AppCmp {
                    greeting = 'hi';
                }
                "
                .replace('`', "\"")
                .as_str(),
            ),
        ]);

        let host = TypeScriptReflectionHost::from_program(program);
        let evaluator = PartialEvaluator::new(&host, None);
        let local_meta = Rc::new(LocalMetadataRegistry::new());
        let dts_reader = Rc::new(DtsMetadataReader::new(TypeScriptReflectionHost::from_program(
            program,
        )));
        let full_reader: Rc<dyn MetadataReader> = Rc::new(CompoundMetadataReader::new(vec![
            Box::new(Rc::clone(&local_meta)),
            Box::new(Rc::clone(&dts_reader)),
        ]));
        let ref_emitter = ReferenceEmitter::new(vec![Box::new(LocalIdentifierStrategy::new())]);
        let scope_reg = Rc::new(LocalModuleScopeRegistry::new(
            Rc::clone(&local_meta),
            Rc::clone(&full_reader),
            MetadataDtsModuleScopeResolver::new(Rc::clone(&dts_reader), None),
            &ref_emitter,
            None,
        ));
        let standalone_reader = Rc::new(StandaloneComponentScopeReader::new(
            Rc::clone(&full_reader),
            &scope_reg,
            MetadataDtsModuleScopeResolver::new(Rc::clone(&dts_reader), None),
        ));
        let scope_reader = CompoundComponentScopeReader::new(vec![
            Box::new(Rc::clone(&scope_reg)),
            Box::new(Rc::clone(&standalone_reader)),
        ]);
        let compound_reg = CompoundMetadataRegistry::new(vec![
            Box::new(Rc::clone(&local_meta)),
            Box::new(Rc::clone(&scope_reg)),
        ]);
        let host_dir_resolver = HostDirectivesResolver::new(Rc::clone(&full_reader));
        let tc_scope_reg =
            TypeCheckScopeRegistry::new(&scope_reader, Rc::clone(&full_reader), &host_dir_resolver);

        let res_reg = ResourceRegistry::new();
        let res_loader = AdapterResourceLoader::with_default_options(EmptyResourceHost);
        let mod_resolver = ModuleResolver::from_program(program);
        let cycle_analyzer = CycleAnalyzer::new(ImportGraph::from_program_noop(program));
        let noop_refs = NoopReferencesRegistry;
        let inj_reg = InjectableClassRegistry::new(&host, false);
        let import_tracker = ImportedSymbolsTracker::new();
        let jit_reg = JitDeclarationRegistry::new();

        let cmp_handler = ComponentDecoratorHandler::new(
            &host,
            &evaluator,
            &compound_reg,
            &*full_reader,
            &scope_reader,
            &scope_reg,
            &res_reg,
            &res_loader,
            &mod_resolver,
            &cycle_analyzer,
            &ref_emitter,
            &noop_refs,
            None,
            &inj_reg,
            None,
            None,
            &import_tracker,
            None,
            None,
            &jit_reg,
            ComponentHandlerOptions::default(),
        );

        let badge_cls = get_class(program, "/app.ts", "BadgeCmp");
        let pipe_cls = get_class(program, "/app.ts", "ShoutPipe");
        let app_cls = get_class(program, "/app.ts", "AppCmp");

        // Register BadgeCmp and ShoutPipe
        let badge_det = cmp_handler
            .detect(&badge_cls, host.get_decorators_of_declaration(badge_cls.node).as_deref())
            .unwrap();
        let badge_analysis = cmp_handler
            .analyze(&badge_cls, &badge_det.metadata)
            .unwrap()
            .analysis
            .unwrap();
        cmp_handler.register(&badge_cls, &badge_analysis);

        let mut pipe_meta = PipeMeta::new(Reference::new(pipe_cls.clone()), Some("shout".to_owned()));
        pipe_meta.is_standalone = true;
        compound_reg.register_pipe_metadata(pipe_meta);

        // Analyze & register AppCmp, then index it!
        let app_det = cmp_handler
            .detect(&app_cls, host.get_decorators_of_declaration(app_cls.node).as_deref())
            .unwrap();
        let app_analysis = cmp_handler
            .analyze(&app_cls, &app_det.metadata)
            .unwrap()
            .analysis
            .unwrap();
        cmp_handler.register(&app_cls, &app_analysis);

        let mut ctx = NgtscIndexingContext::new();
        assert!(ctx.index_analyzed_component(
            &app_cls,
            &app_analysis,
            &scope_reader,
            &tc_scope_reg,
            false,
        ));

        let indexed_map = ctx.generate_analysis();
        let app_indexed = indexed_map.get(&app_cls.node).expect("AppCmp indexed");
        assert_eq!(app_indexed.name, "AppCmp");
        assert_eq!(app_indexed.selector.as_deref(), Some("app-root"));
        assert_eq!(app_indexed.file_url, "/app.ts");
        assert_eq!(app_indexed.template.file_url, "/app.ts");
        assert!(app_indexed.errors.is_empty());

        let ids = &app_indexed.template.identifiers;
        assert!(ids.iter().any(|id| id.kind() == IdentifierKind::LetDeclaration && id.name() == "msg"));
        assert!(ids.iter().any(|id| {
            id.as_bound_attribute().is_some_and(|b| {
                b.name == "text"
                    && b.kind == IdentifierKind::Input
                    && b.target == Some(TargetNode::new(badge_cls.node))
            })
        }));
        assert!(ids.iter().any(|id| {
            id.as_pipe().is_some_and(|p| {
                p.name == "shout" && p.target == Some(TargetNode::new(pipe_cls.node))
            })
        }));
        assert!(ids.iter().any(|id| {
            id.as_reference().is_some_and(|r| {
                r.name == "b"
                    && r.target
                        .as_ref()
                        .is_some_and(|t| t.directive == Some(badge_cls.node))
            })
        }));
    }
}

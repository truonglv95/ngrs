//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/indexer/test/util.ts`.

use std::sync::Arc;

use indexmap::IndexMap;
use ngrs_compiler::directive_matching::{CssSelector, SelectorMatcher};
use ngrs_compiler::indexer::{
    AbstractBoundTemplate, BoundBindingConsumer, BoundReferenceTarget, DirectiveReference,
    UsedDirective,
};
use ngrs_compiler::property_mapping::ClassPropertyMapping;
use ngrs_compiler::render3::r3_ast;
use ngrs_compiler::render3::view::t2_api::{
    BindingConsumer, BindingNode, BoundTarget, DirectiveMeta, DirectiveOwner, DirectiveOwnerNode,
    LegacyAnimationTriggerNames, MatchSource, ReferenceTarget, Target, TargetBinder,
    TemplateEntity,
};
use ngrs_compiler::render3::view::t2_binder::{R3BoundTarget, R3TargetBinder};
use ngrs_compiler::render3::view::template::{ParseTemplateOptions, parse_template};
use ngrs_ngtsc::file_system::{AbsoluteFsPath, NgtscCompilerHost, absolute_from, get_file_system};
use ngrs_ngtsc::imports::Reference;
use ngrs_ngtsc::reflection::{ClassDeclaration, DeclarationNode};
use tsrs_core::{
    CompilerOptions, ModuleKind, ModuleResolutionKind, P, ScriptTarget, Tristate,
    tspath::ComparePathsOptions,
};
use tsrs_tsoptions::new_parsed_command_line;

/// Component metadata for template binding in indexer tests, mirroring `ComponentMeta` in `util.ts`.
#[derive(Debug, Clone, PartialEq)]
pub struct ComponentMeta {
    pub r#ref: Reference<ClassDeclaration>,
    pub selector: Option<String>,
    pub name: String,
    pub is_component: bool,
    pub inputs: ClassPropertyMapping,
    pub outputs: ClassPropertyMapping,
    pub export_as: Option<Vec<String>>,
    pub is_structural: bool,
    pub animation_trigger_names: Option<LegacyAnimationTriggerNames>,
    pub ng_content_selectors: Option<Vec<String>>,
    pub preserve_whitespaces: bool,
    pub match_source: MatchSource,
}

impl DirectiveMeta for ComponentMeta {
    fn name(&self) -> &str {
        &self.name
    }

    fn ref_key(&self) -> &str {
        self.r#ref.debug_name().unwrap_or(&self.name)
    }

    fn selector(&self) -> Option<&str> {
        self.selector.as_deref()
    }

    fn is_component(&self) -> bool {
        self.is_component
    }

    fn inputs(&self) -> &ClassPropertyMapping {
        &self.inputs
    }

    fn outputs(&self) -> &ClassPropertyMapping {
        &self.outputs
    }

    fn export_as(&self) -> Option<&[String]> {
        self.export_as.as_deref()
    }

    fn is_structural(&self) -> bool {
        self.is_structural
    }

    fn ng_content_selectors(&self) -> Option<&[String]> {
        self.ng_content_selectors.as_deref()
    }

    fn preserve_whitespaces(&self) -> bool {
        self.preserve_whitespaces
    }

    fn animation_trigger_names(&self) -> Option<&LegacyAnimationTriggerNames> {
        self.animation_trigger_names.as_ref()
    }

    fn match_source(&self) -> MatchSource {
        self.match_source
    }

    fn with_merged_bindings(
        &self,
        inputs: ClassPropertyMapping,
        outputs: ClassPropertyMapping,
    ) -> Self {
        let mut copy = self.clone();
        copy.inputs = inputs;
        copy.outputs = outputs;
        copy
    }
}

/// Dummy file URL (`/TEST_FILE.ts` resolved in the active file system).
pub fn get_test_file_path() -> AbsoluteFsPath {
    absolute_from("/TEST_FILE.ts")
}

/// Creates a class declaration from a component source code string.
///
/// Mirrors `getComponentDeclaration(componentStr, className)` in `util.ts`.
pub fn get_component_declaration(component_str: &str, class_name: &str) -> ClassDeclaration {
    let fs = get_file_system();
    let test_file = get_test_file_path();
    fs.ensure_dir(&test_file.dirname())
        .expect("ensure test file parent dir");
    fs.write_file_str(&test_file, component_str)
        .expect("write test file");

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
        vec![test_file.as_str().to_owned()],
        Vec::new(),
        ComparePathsOptions {
            use_case_sensitive_file_names: host.use_case_sensitive_file_names(),
            current_directory: host.get_current_directory(),
        },
    ));
    let program = host.create_single_threaded_program(cmd);
    let sf = program
        .get_source_file(test_file.as_str())
        .unwrap_or_else(|| panic!("expected source file {test_file}"));
    for &stmt in sf.statements().nodes() {
        if let Some(cls) = ClassDeclaration::try_from_node(stmt)
            && cls.name == class_name
        {
            return cls;
        }
    }
    panic!("class {class_name} not found in {test_file}");
}

/// Component entry passed to [`get_bound_template`].
pub struct TestComponentSpec<'a> {
    pub selector: Option<&'a str>,
    pub declaration: ClassDeclaration,
    pub inputs: &'a [(&'a str, &'a str)],
    pub outputs: &'a [(&'a str, &'a str)],
}

/// Pipe entry passed to [`get_bound_template`].
pub struct TestPipeSpec<'a> {
    pub name: &'a str,
    pub declaration: ClassDeclaration,
}

struct TestAbstractBoundTemplate {
    bound_template: R3BoundTarget<ComponentMeta>,
    pipes: Vec<(String, DeclarationNode)>,
}

impl AbstractBoundTemplate<DeclarationNode> for TestAbstractBoundTemplate {
    fn get_directives_of_node(
        &self,
        node: &DirectiveOwnerNode,
    ) -> Option<Vec<DirectiveReference<DeclarationNode>>> {
        let owner = match node {
            DirectiveOwnerNode::Element(el) => DirectiveOwner::Element(el.clone()),
            DirectiveOwnerNode::Template(tpl) => DirectiveOwner::Template(tpl.clone()),
        };
        let dirs = self.bound_template.get_directives_of_node(&owner)?;
        Some(
            dirs.iter()
                .map(|dir| DirectiveReference::new(dir.r#ref.node.node, dir.selector.clone()))
                .collect(),
        )
    }

    fn get_reference_target(
        &self,
        node: &r3_ast::Reference,
    ) -> Option<BoundReferenceTarget<DeclarationNode>> {
        match self.bound_template.get_reference_target(node)? {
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
        binding: &BindingNode,
    ) -> Option<BoundBindingConsumer<DeclarationNode>> {
        match self.bound_template.get_consumer_of_binding(binding)? {
            BindingConsumer::Directive(dir) => {
                Some(BoundBindingConsumer::Directive(dir.r#ref.node.node))
            }
            BindingConsumer::Element(_) | BindingConsumer::Template(_) => None,
        }
    }

    fn get_expression_target(
        &self,
        ast: &ngrs_compiler::expression_parser::ast::AST,
    ) -> Option<TemplateEntity> {
        self.bound_template.get_expression_target(ast).cloned()
    }

    fn get_used_directives(&self) -> Vec<UsedDirective<DeclarationNode>> {
        self.bound_target_used_directives()
    }

    fn get_template_ast(&self) -> Option<&[r3_ast::Node]> {
        self.bound_template.target().template.as_deref()
    }

    fn get_pipe(&self, name: &str) -> Option<DeclarationNode> {
        self.pipes
            .iter()
            .find(|(pipe_name, _)| pipe_name == name)
            .map(|(_, decl)| *decl)
    }
}

impl TestAbstractBoundTemplate {
    fn bound_target_used_directives(&self) -> Vec<UsedDirective<DeclarationNode>> {
        self.bound_template
            .get_used_directives()
            .into_iter()
            .map(|dir| UsedDirective {
                node: dir.r#ref.node.node,
                is_component: dir.is_component,
            })
            .collect()
    }
}

/// Parses a template source code and returns a template-bound target, optionally with information
/// about used components and pipes.
///
/// Mirrors `getBoundTemplate` in `util.ts`.
pub fn get_bound_template(
    template: &str,
    options: ParseTemplateOptions,
    components: &[TestComponentSpec<'_>],
    pipes: &[TestPipeSpec<'_>],
) -> Box<dyn AbstractBoundTemplate<DeclarationNode>> {
    let mut matcher: SelectorMatcher<Vec<ComponentMeta>> = SelectorMatcher::new();

    for comp in components {
        let inputs_map: IndexMap<String, String> = comp
            .inputs
            .iter()
            .map(|&(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        let outputs_map: IndexMap<String, String> = comp
            .outputs
            .iter()
            .map(|&(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        let current = ComponentMeta {
            name: comp.declaration.name.clone(),
            r#ref: Reference::new(comp.declaration.clone()),
            selector: comp.selector.map(str::to_owned),
            is_component: true,
            inputs: ClassPropertyMapping::from_mapped_object(inputs_map),
            outputs: ClassPropertyMapping::from_mapped_object(outputs_map),
            export_as: None,
            is_structural: false,
            animation_trigger_names: None,
            ng_content_selectors: None,
            preserve_whitespaces: false,
            match_source: MatchSource::Selector,
        };
        if let Some(selector) = &current.selector {
            let parsed_selectors =
                CssSelector::parse(selector).unwrap_or_else(|e| panic!("invalid selector: {e}"));
            matcher.add_selectables(&parsed_selectors, vec![current]);
        }
    }

    let test_file = get_test_file_path();
    let parsed = parse_template(template, test_file.as_str(), options);
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let bound_template = binder.bind(Target::from_template(parsed.nodes));

    let pipe_entries = pipes
        .iter()
        .map(|p| (p.name.to_owned(), p.declaration.node))
        .collect();

    Box::new(TestAbstractBoundTemplate {
        bound_template,
        pipes: pipe_entries,
    })
}

//! 1:1 port of `_submodules/angular/packages/compiler-cli/src/ngtsc/annotations/directive/test/directive_spec.ts`.

use std::rc::Rc;

use indexmap::IndexMap;
use ngrs_compiler::directive_matching::{CssSelector, SelectorMatcher};
use ngrs_compiler::property_mapping::{ClassPropertyMapping, InputOrOutput};
use ngrs_compiler::render3::r3_ast::Node as TmplNode;
use ngrs_compiler::render3::view::t2_api::{
    BindingConsumer, BindingNode, BoundTarget, MatchSource, SimpleDirectiveMeta, Target,
    TargetBinder,
};
use ngrs_compiler::render3::view::t2_binder::R3TargetBinder;
use ngrs_compiler::render3::view::template::{ParseTemplateOptions, parse_template};
use ngrs_ngtsc::annotations::common::{
    InjectableClassRegistry, JitDeclarationRegistry, NoopReferencesRegistry,
};
use ngrs_ngtsc::annotations::{
    DirectiveDecoratorHandler, DirectiveHandlerData, DirectiveHandlerOptions,
};
use ngrs_ngtsc::imports::{ImportedSymbolsTracker, ReferenceEmitter};
use ngrs_ngtsc::metadata::{
    CompoundMetadataReader, DtsMetadataReader, HostDirectivesResolver, LocalMetadataRegistry,
    MetadataReader, ResourceRegistry,
};
use ngrs_ngtsc::partial_evaluator::PartialEvaluator;
use ngrs_ngtsc::perf::NOOP_PERF_RECORDER;
use ngrs_ngtsc::reflection::{
    ClassDeclaration, ClassMember, CtorParameter, Declaration, DeclarationNode, Decorator,
    FunctionDefinition, Import, ReflectionHost, TypeScriptReflectionHost,
};
use ngrs_ngtsc::scope::{
    LocalModuleScopeRegistry, MetadataDtsModuleScopeResolver, TypeCheckScopeRegistry,
};
use ngrs_ngtsc::transform::CompilationMode;
use pretty_assertions::assert_eq;
use tsrs_ast::Node;
use tsrs_compiler::Program;
use tsrs_core::P;

use crate::test_helpers_2::{get_class_declaration, make_program};

struct TestReflectionHost<'a> {
    inner: TypeScriptReflectionHost<'a>,
    has_base_class: bool,
}

impl ReflectionHost for TestReflectionHost<'_> {
    fn get_decorators_of_declaration(&self, declaration: DeclarationNode) -> Option<Vec<Decorator>> {
        self.inner.get_decorators_of_declaration(declaration)
    }

    fn get_members_of_class(&self, clazz: &ClassDeclaration) -> Vec<ClassMember> {
        self.inner.get_members_of_class(clazz)
    }

    fn get_constructor_parameters(&self, clazz: &ClassDeclaration) -> Option<Vec<CtorParameter>> {
        self.inner.get_constructor_parameters(clazz)
    }

    fn get_definition_of_function(&self, fn_node: P<Node>) -> Option<FunctionDefinition> {
        self.inner.get_definition_of_function(fn_node)
    }

    fn get_import_of_identifier(&self, id: P<Node>) -> Option<Import> {
        self.inner.get_import_of_identifier(id)
    }

    fn get_declaration_of_identifier(&self, id: P<Node>) -> Option<Declaration> {
        self.inner.get_declaration_of_identifier(id)
    }

    fn get_exports_of_module(&self, module: P<Node>) -> Option<IndexMap<String, Declaration>> {
        self.inner.get_exports_of_module(module)
    }

    fn is_class(&self, node: P<Node>) -> bool {
        self.inner.is_class(node)
    }

    fn has_base_class(&self, _clazz: &ClassDeclaration) -> bool {
        self.has_base_class
    }

    fn get_base_class_expression(&self, clazz: &ClassDeclaration) -> Option<P<Node>> {
        self.inner.get_base_class_expression(clazz)
    }

    fn get_generic_arity_of_class(&self, clazz: &ClassDeclaration) -> Option<usize> {
        self.inner.get_generic_arity_of_class(clazz)
    }

    fn get_variable_value(&self, declaration: P<Node>) -> Option<P<Node>> {
        self.inner.get_variable_value(declaration)
    }

    fn is_statically_exported(&self, decl: P<Node>) -> bool {
        self.inner.is_statically_exported(decl)
    }

    fn get_adjacent_name_of_class(&self, clazz: &ClassDeclaration) -> P<Node> {
        self.inner.get_adjacent_name_of_class(clazz)
    }
}

fn analyze_directive(
    program: &'static Program,
    dir_name: &str,
    has_base_class: bool,
) -> DirectiveHandlerData {
    let reflection_host = TestReflectionHost {
        inner: TypeScriptReflectionHost::from_program(program),
        has_base_class,
    };
    let reflector_dyn: &dyn ReflectionHost = &reflection_host;
    let evaluator = PartialEvaluator::new(reflector_dyn, None);
    let meta_registry = Rc::new(LocalMetadataRegistry::new());
    let dts_reader = Rc::new(DtsMetadataReader::new(TypeScriptReflectionHost::from_program(
        program,
    )));
    let compound_reader = CompoundMetadataReader::new(vec![
        Box::new(Rc::clone(&meta_registry)),
        Box::new(Rc::clone(&dts_reader)),
    ]);
    let meta_reader: &dyn MetadataReader = &compound_reader;
    let ref_emitter = ReferenceEmitter::new(Vec::new());
    let reference_registry = NoopReferencesRegistry;
    let dts_scope_resolver = MetadataDtsModuleScopeResolver::new(dts_reader, None);
    let scope_registry = Rc::new(LocalModuleScopeRegistry::new(
        meta_registry.as_ref(),
        meta_reader,
        &dts_scope_resolver,
        &ref_emitter,
        None,
    ));
    let injectable_registry = InjectableClassRegistry::new(reflector_dyn, false);
    let import_tracker = ImportedSymbolsTracker::new();
    let jit_declaration_registry = JitDeclarationRegistry::new();
    let resource_registry = ResourceRegistry::new();
    let _host_directives_resolver = HostDirectivesResolver::new(meta_reader);
    let type_check_scope_registry = TypeCheckScopeRegistry::new(
        Rc::clone(&scope_registry),
        meta_reader,
        meta_reader,
    );

    let handler = DirectiveDecoratorHandler::new(
        reflector_dyn,
        &evaluator,
        meta_registry.as_ref(),
        meta_reader,
        &injectable_registry,
        &ref_emitter,
        &reference_registry,
        &import_tracker,
        &jit_declaration_registry,
        &resource_registry,
        &NOOP_PERF_RECORDER,
        None,
        DirectiveHandlerOptions {
            compilation_mode: CompilationMode::Full,
            use_poisoned_data: false,
            ..DirectiveHandlerOptions::default()
        },
    )
    .with_scope_registry(scope_registry.as_ref())
    .with_type_check_scope_registry(&type_check_scope_registry);

    let dir_node = get_class_declaration(program, "/entry.ts", dir_name);
    let decorators = reflection_host
        .get_decorators_of_declaration(dir_node.node)
        .unwrap();
    let detected = handler
        .detect(&dir_node, Some(&decorators))
        .unwrap_or_else(|| panic!("Failed to recognize @Directive ({dir_name})."));
    handler
        .analyze(&dir_node, detected.metadata.as_ref())
        .unwrap_or_else(|e| panic!("Failed to analyze @Directive ({dir_name}): {e:?}"))
        .analysis
        .unwrap_or_else(|| panic!("Expected analysis for {dir_name}"))
}

#[test]
fn should_use_the_reflection_host_to_detect_class_inheritance() {
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Directive: any;",
            ),
            (
                "/entry.ts",
                r"
          import {Directive} from '@angular/core';

          @Directive({selector: 'test-dir-1'})
          export class TestDir1 {}

          @Directive({selector: 'test-dir-2'})
          export class TestDir2 {}
        ",
            ),
        ],
        None,
        true,
    );

    let analysis1 = analyze_directive(out.program, "TestDir1", false);
    assert!(!analysis1.meta.uses_inheritance);

    let analysis2 = analyze_directive(out.program, "TestDir2", true);
    assert!(analysis2.meta.uses_inheritance);
}

#[test]
fn should_record_the_source_span_of_a_directive_class_type() {
    let src = "\n        import {Directive} from '@angular/core';\n\n        @Directive({selector: 'test-dir'})\n        export class TestDir {}\n      ";
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Directive: any;",
            ),
            ("/entry.ts", src),
        ],
        None,
        true,
    );

    let analysis = analyze_directive(out.program, "TestDir", false);
    let span = &analysis.meta.type_source_span;
    assert_eq!(span.to_string(), "TestDir");
    assert!(
        span.start.to_string().contains("/entry.ts@5:22"),
        "actual start: {}",
        span.start
    );
    assert!(
        span.end.to_string().contains("/entry.ts@5:29"),
        "actual end: {}",
        span.end
    );
}

#[test]
fn should_produce_metadata_compatible_with_template_binding() {
    let src = r"
        import {Directive, Input} from '@angular/core';

        @Directive({selector: '[dir]'})
        export class TestDir {
          @Input('propName')
          fieldName!: string;
        }
      ";
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Directive: any; export const Input: any;",
            ),
            ("/entry.ts", src),
        ],
        None,
        true,
    );

    let analysis = analyze_directive(out.program, "TestDir", false);
    let inputs_t2: ClassPropertyMapping<InputOrOutput> = ClassPropertyMapping::from_mapped_object(
        analysis
            .inputs
            .iter()
            .map(|entry| {
                (
                    entry.class_property_name.clone(),
                    InputOrOutput {
                        class_property_name: entry.class_property_name.clone(),
                        binding_property_name: entry.binding_property_name.clone(),
                        is_signal: entry.is_signal,
                    },
                )
            }),
    );

    let mut matcher: SelectorMatcher<Vec<SimpleDirectiveMeta>> = SelectorMatcher::new();
    let dir_meta = SimpleDirectiveMeta {
        ref_key: "TestDir".to_owned(),
        export_as: None,
        inputs: inputs_t2,
        outputs: analysis.outputs,
        is_component: false,
        name: "Dir".to_owned(),
        selector: Some("[dir]".to_owned()),
        is_structural: false,
        animation_trigger_names: None,
        ng_content_selectors: None,
        preserve_whitespaces: false,
        match_source: MatchSource::Selector,
    };
    matcher.add_selectables(
        &CssSelector::parse("[dir]").expect("valid selector"),
        vec![dir_meta.clone()],
    );

    let parsed = parse_template(
        "<div dir [propName]=\"expr\"></div>",
        "unimportant.html",
        ParseTemplateOptions::default(),
    );
    let binder = R3TargetBinder::new(Some(&matcher), None);
    let bound = binder.bind(Target::from_template(parsed.nodes.clone()));
    let TmplNode::Element(elem) = &parsed.nodes[0] else {
        panic!("expected Element");
    };
    let prop_binding = BindingNode::BoundAttribute(elem.inputs[0].clone());
    let consumer = bound
        .get_consumer_of_binding(&prop_binding)
        .expect("expected consumer of binding");
    assert_eq!(consumer, &BindingConsumer::Directive(dir_meta));
}

#[test]
fn should_identify_a_structural_directive() {
    let src = r"
        import {Directive, TemplateRef} from '@angular/core';

        @Directive({selector: 'test-dir'})
        export class TestDir {
          constructor(private ref: TemplateRef) {}
        }
      ";
    let out = make_program(
        &[
            (
                "/node_modules/@angular/core/index.d.ts",
                "export const Directive: any; export declare class TemplateRef {}",
            ),
            ("/entry.ts", src),
        ],
        None,
        true,
    );

    let analysis = analyze_directive(out.program, "TestDir", false);
    assert!(analysis.is_structural);
}

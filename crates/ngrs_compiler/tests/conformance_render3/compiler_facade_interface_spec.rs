//! 1:1 port of `@angular/compiler/test/compiler_facade_interface_spec.ts`.
//!
//! Verifies that all compiler facade interfaces, enum discriminants, JIT reflector / resource
//! loader contracts, full metadata structs (`R3*Metadata`), and partial declaration structs
//! (`R3Declare*Metadata` in `ngrs_compiler::render3::partial`) match Angular's
//! `compiler_facade_interface.ts` 1:1.

use indexmap::IndexMap;
use pretty_assertions::assert_eq;

use ngrs_compiler::core::{ChangeDetectionStrategy, ViewEncapsulation};
use ngrs_compiler::output::output_ast as o;
use ngrs_compiler::render3::partial::{
    DeclareComponentTemplateInfo, LegacyInputPartialMapping, R3DeclareClassMetadata,
    R3DeclareClassMetadataAsync, R3DeclareComponentMetadata, R3DeclareControlCreateMetadata,
    R3DeclareDependencyMetadata, R3DeclareDirectiveDependencyKind,
    R3DeclareDirectiveDependencyMetadata, R3DeclareDirectiveMetadata, R3DeclareFactoryDeps,
    R3DeclareFactoryMetadata, R3DeclareHostDirectiveMetadata, R3DeclareHostMetadata,
    R3DeclareInjectableMetadata, R3DeclareInjectorMetadata, R3DeclareInputEntry,
    R3DeclareInputMetadata, R3DeclareNgModuleDependencyMetadata, R3DeclareNgModuleMetadata,
    R3DeclarePipeDependencyMetadata, R3DeclarePipeMetadata, R3DeclareQueryMetadata,
    R3DeclareQueryPredicate, R3DeclareServiceMetadata, R3DeclareTemplateDependencyMetadata,
    R3PartialDeclaration,
};
use ngrs_compiler::render3::r3_factory::R3DependencyMetadata as R3FactoryDependencyMetadata;
use ngrs_compiler::render3::r3_jit::{ExternalReferenceResolver, R3JitReflector};
use ngrs_compiler::render3::util::{ForwardRefHandling, MaybeForwardRefExpression};
use ngrs_compiler::render3::view::{
    DeclarationListEmitMode, R3ChangeDetectionMetadata, R3ComponentDeferMetadata,
    R3ComponentMetadata, R3ComponentTemplateMetadata, R3ControlCreateMetadata,
    R3DependencyMetadata, R3DirectiveDependencyMetadata, R3DirectiveDeps, R3DirectiveMetadata,
    R3HostDirectiveMetadata, R3HostMetadata, R3InputMetadata, R3LifecycleMetadata,
    R3NgModuleDependencyMetadata, R3PipeDependencyMetadata, R3QueryMetadata, R3QueryPredicate,
    R3TemplateDependency, R3TemplateDependencyKind, R3TemplateDependencyMetadata,
};
use ngrs_compiler::resource_loader::{ResourceLoader, ResourceLoaderError};
use ngrs_compiler::util::r3_jit_type_source_span;
use ngrs_compiler::{
    ConstantPool, FactoryTarget, JsEmitter, ParseTemplateOptions, R3ConstructorFactoryMetadata,
    R3FactoryDeps, R3FactoryMetadata, R3InjectableMetadata, R3InjectorMetadata,
    R3NgModuleMetadata, R3NgModuleMetadataCommon, R3NgModuleMetadataGlobal, R3PipeMetadata,
    R3Reference, R3SelectorScopeMode, R3ServiceMetadata, compile_component_from_metadata,
    compile_declare_component_from_metadata, compile_declare_directive_from_metadata,
    compile_declare_factory_function, compile_declare_injectable_from_metadata,
    compile_declare_injector_from_metadata, compile_declare_ng_module_from_metadata,
    compile_declare_pipe_from_metadata, compile_declare_service_from_metadata,
    compile_directive_from_metadata, compile_factory_function, compile_injectable,
    compile_injector, compile_ng_module, compile_pipe_from_metadata, compile_service,
    make_binding_parser, parse_template,
};

fn make_ref(name: &str) -> R3Reference {
    R3Reference {
        value: o::variable(name),
        r#type: o::variable(name),
    }
}

fn sample_partial_base(type_name: &str) -> R3PartialDeclaration {
    R3PartialDeclaration {
        min_version: "14.0.0".to_string(),
        version: "0.0.0-PLACEHOLDER".to_string(),
        ng_import: o::variable("i0"),
        r#type: o::variable(type_name),
    }
}

#[test]
fn factory_target_and_view_encapsulation_and_template_dependency_kind_discriminants_match_facade() {
    // FactoryTarget (compiler_facade_interface.ts lines 130-137)
    assert_eq!(FactoryTarget::Directive as u8, 0);
    assert_eq!(FactoryTarget::Component as u8, 1);
    assert_eq!(FactoryTarget::Injectable as u8, 2);
    assert_eq!(FactoryTarget::Pipe as u8, 3);
    assert_eq!(FactoryTarget::NgModule as u8, 4);
    assert_eq!(FactoryTarget::Service as u8, 5);

    // Re-export parity: top-level `ngrs_compiler::FactoryTarget` == `ngrs_compiler::render3::FactoryTarget`
    let target_from_root: FactoryTarget = FactoryTarget::Component;
    let target_from_render3: ngrs_compiler::render3::FactoryTarget = target_from_root;
    assert_eq!(target_from_root, target_from_render3);

    // ViewEncapsulation (compiler_facade_interface.ts lines 370-376)
    assert_eq!(ViewEncapsulation::Emulated as u8, 0);
    assert_eq!(ViewEncapsulation::None as u8, 2);
    assert_eq!(ViewEncapsulation::ShadowDom as u8, 3);
    assert_eq!(ViewEncapsulation::ExperimentalIsolatedShadowDom as u8, 4);

    // ChangeDetectionStrategy
    assert_eq!(ChangeDetectionStrategy::OnPush as u8, 0);
    assert_eq!(ChangeDetectionStrategy::Default as u8, 1);

    // R3TemplateDependencyKind (compiler_facade_interface.ts lines 330-334)
    assert_eq!(R3TemplateDependencyKind::Directive as u8, 0);
    assert_eq!(R3TemplateDependencyKind::Pipe as u8, 1);
    assert_eq!(R3TemplateDependencyKind::NgModule as u8, 2);
}

#[test]
fn core_environment_and_resource_loader_and_parse_source_span_facade_contracts() {
    struct MemoryResourceLoader;
    impl ResourceLoader for MemoryResourceLoader {
        fn get(&self, url: &str) -> Result<String, ResourceLoaderError> {
            Ok(format!("<span>{url}</span>"))
        }
    }

    // CoreEnvironment / R3JitReflector
    let mut env = IndexMap::new();
    env.insert("ɵɵdefineComponent".to_string(), "defineComponentFn".to_string());
    let reflector = R3JitReflector::new(env);
    let ext_ref = o::ExternalReference::new(Some("@angular/core"), Some("ɵɵdefineComponent"));
    assert_eq!(
        reflector.resolve_external_reference(&ext_ref).unwrap(),
        "defineComponentFn"
    );

    // ResourceLoader
    let loader = MemoryResourceLoader;
    assert_eq!(loader.get("app.html").unwrap(), "<span>app.html</span>");

    // createParseSourceSpan equivalent (`r3_jit_type_source_span`)
    let span = r3_jit_type_source_span("Component", "AppCmp", "ng:///AppCmp.js");
    assert_eq!(
        span.start.file.url,
        "in Component AppCmp in ng:///AppCmp.js"
    );
}

#[test]
fn dependency_and_query_metadata_and_declare_facade_shapes_match_1_to_1() {
    // R3DependencyMetadataFacade & R3DeclareDependencyMetadataFacade
    let full_dep = R3DependencyMetadata {
        token: Some(o::variable("MyToken")),
        attribute_name_type: Some(o::literal("data-attr")),
        host: true,
        optional: true,
        self_: false,
        skip_self: true,
    };
    assert!(full_dep.host && full_dep.optional && !full_dep.self_ && full_dep.skip_self);

    let declare_dep = R3DeclareDependencyMetadata {
        token: Some(o::variable("MyToken")),
        attribute: Some(true),
        host: Some(true),
        optional: Some(true),
        self_: Some(false),
        skip_self: Some(true),
    };
    assert_eq!(declare_dep.attribute, Some(true));

    // R3QueryMetadataFacade & R3DeclareQueryMetadataFacade
    let full_query = R3QueryMetadata {
        property_name: "itemRef".to_string(),
        first: true,
        predicate: R3QueryPredicate::Selectors(vec!["item".to_string()]),
        descendants: true,
        emit_distinct_changes_only: true,
        read: Some(o::variable("ElementRef")),
        r#static: false,
        is_signal: true,
    };
    assert_eq!(full_query.property_name, "itemRef");
    assert!(full_query.is_signal);

    let declare_query = R3DeclareQueryMetadata {
        property_name: "itemRef".to_string(),
        first: Some(true),
        predicate: R3DeclareQueryPredicate::Selectors(vec!["item".to_string()]),
        descendants: Some(true),
        emit_distinct_changes_only: Some(true),
        read: Some(o::variable("ElementRef")),
        r#static: Some(false),
        is_signal: true,
    };
    assert_eq!(declare_query.property_name, "itemRef");
    assert_eq!(
        R3DeclareQueryPredicate::Expression(o::variable("ChildCmp")),
        R3DeclareQueryPredicate::Expression(o::variable("ChildCmp"))
    );
}

#[test]
fn partial_declaration_facade_structs_cover_all_compiler_facade_interfaces() {
    let base = sample_partial_base("SampleClass");

    // R3DeclarePipeFacade
    let pipe_decl = R3DeclarePipeMetadata {
        base: base.clone(),
        name: "myPipe".to_string(),
        pure: Some(true),
        is_standalone: Some(true),
    };
    assert_eq!(pipe_decl.name, "myPipe");

    // R3DeclareInjectableFacade
    let inj_decl = R3DeclareInjectableMetadata {
        base: base.clone(),
        provided_in: Some(o::literal("root")),
        use_class: Some(o::variable("ImplClass")),
        use_factory: Some(o::variable("factoryFn")),
        use_existing: Some(o::variable("ExistingToken")),
        use_value: Some(o::literal(42)),
        deps: Some(Vec::new()),
    };
    assert!(inj_decl.provided_in.is_some());

    // R3DeclareServiceFacade
    let svc_decl = R3DeclareServiceMetadata {
        base: base.clone(),
        auto_provided: Some(true),
        factory: None,
    };
    assert_eq!(svc_decl.auto_provided, Some(true));

    // R3DeclareNgModuleFacade
    let mod_decl = R3DeclareNgModuleMetadata {
        base: base.clone(),
        bootstrap: Some(vec![o::variable("AppCmp")]),
        declarations: Some(vec![o::variable("AppCmp")]),
        imports: Some(vec![o::variable("CommonModule")]),
        exports: Some(vec![o::variable("AppCmp")]),
        schemas: Some(vec![o::variable("CUSTOM_ELEMENTS_SCHEMA")]),
        id: Some(o::literal("app-mod")),
    };
    assert_eq!(mod_decl.declarations.as_ref().unwrap().len(), 1);

    // R3DeclareInjectorFacade
    let injector_decl = R3DeclareInjectorMetadata {
        base: base.clone(),
        providers: Some(o::literal_arr(Vec::new())),
        imports: Some(vec![o::variable("CommonModule")]),
    };
    assert_eq!(injector_decl.imports.as_ref().unwrap().len(), 1);

    // R3DeclareFactoryFacade
    let fac_decl = R3DeclareFactoryMetadata {
        base: base.clone(),
        deps: R3DeclareFactoryDeps::Invalid,
        target: FactoryTarget::Directive,
    };
    assert_eq!(fac_decl.deps, R3DeclareFactoryDeps::Invalid);

    // R3DeclareDirectiveFacade & R3DeclareComponentFacade + template dependency facades
    let mut inputs = IndexMap::new();
    inputs.insert(
        "propA".to_string(),
        R3DeclareInputEntry::Structured(R3DeclareInputMetadata {
            class_property_name: "propA".to_string(),
            public_name: "aliasA".to_string(),
            is_signal: true,
            is_required: true,
            transform_function: None,
        }),
    );
    inputs.insert(
        "propB".to_string(),
        R3DeclareInputEntry::Legacy(LegacyInputPartialMapping::Aliased {
            binding_property_name: "aliasB".to_string(),
            class_property_name: "propB".to_string(),
            transform_function: None,
        }),
    );
    let dir_decl = R3DeclareDirectiveMetadata {
        base: base.clone(),
        selector: Some("[my-dir]".to_string()),
        inputs: Some(inputs),
        outputs: Some(IndexMap::new()),
        host: Some(R3DeclareHostMetadata::default()),
        queries: Some(Vec::new()),
        view_queries: Some(Vec::new()),
        providers: None,
        export_as: Some(vec!["myDir".to_string()]),
        uses_inheritance: Some(false),
        uses_on_changes: Some(true),
        control_create: Some(R3DeclareControlCreateMetadata {
            pass_through_input: Some("formField".to_string()),
        }),
        is_standalone: Some(true),
        host_directives: Some(vec![R3DeclareHostDirectiveMetadata {
            directive: o::variable("HostDir"),
            inputs: Some(vec!["in".to_string()]),
            outputs: Some(vec!["out".to_string()]),
        }]),
    };

    let dir_dep = R3DeclareDirectiveDependencyMetadata {
        kind: R3DeclareDirectiveDependencyKind::Component,
        selector: "child-cmp".to_string(),
        r#type: o::variable("ChildCmp"),
        inputs: Some(vec!["x".to_string()]),
        outputs: None,
        export_as: None,
    };
    let pipe_dep = R3DeclarePipeDependencyMetadata {
        name: "fmt".to_string(),
        r#type: o::variable("FmtPipe"),
    };
    let ngmod_dep = R3DeclareNgModuleDependencyMetadata {
        r#type: o::variable("SharedModule"),
    };

    let cmp_decl = R3DeclareComponentMetadata {
        directive: dir_decl,
        template: o::literal("<child-cmp [x]=\"1 | fmt\"></child-cmp>"),
        is_inline: Some(true),
        styles: Some(vec![":host { display: block; }".to_string()]),
        components: Some(vec![dir_dep.clone()]),
        directives: None,
        dependencies: Some(vec![
            R3DeclareTemplateDependencyMetadata::Directive(dir_dep),
            R3DeclareTemplateDependencyMetadata::Pipe(pipe_dep),
            R3DeclareTemplateDependencyMetadata::NgModule(ngmod_dep),
        ]),
        defer_block_dependencies: None,
        pipes: None,
        view_providers: None,
        animations: None,
        change_detection: Some(ChangeDetectionStrategy::OnPush),
        encapsulation: Some(ViewEncapsulation::Emulated),
        preserve_whitespaces: Some(false),
    };
    assert_eq!(cmp_decl.dependencies.as_ref().unwrap().len(), 3);

    // R3DeclareClassMetadata & R3DeclareClassMetadataAsync
    let cls_meta = R3DeclareClassMetadata {
        base: base.clone(),
        decorators: o::literal_arr(Vec::new()),
        ctor_parameters: None,
        prop_decorators: None,
    };
    let cls_async = R3DeclareClassMetadataAsync {
        base,
        resolve_deferred_deps: o::variable("resolveDeps"),
        resolve_metadata: o::variable("resolveMeta"),
    };
    assert_eq!(cls_meta.base.min_version, cls_async.base.min_version);
}

#[test]
fn compiler_facade_compile_and_compile_declaration_methods_all_emit_1_to_1() {
    let emitter = JsEmitter::new();

    // 1. compilePipe & compilePipeDeclaration
    let pipe_meta = R3PipeMetadata {
        name: "UpperPipe".to_string(),
        r#type: make_ref("UpperPipe"),
        type_argument_count: 0,
        pipe_name: Some("upper".to_string()),
        deps: None,
        pure: true,
        is_standalone: true,
    };
    assert!(
        emitter
            .emit_expression(&compile_pipe_from_metadata(&pipe_meta).expression)
            .contains("i0.ɵɵdefinePipe(")
    );
    assert!(
        emitter
            .emit_expression(&compile_declare_pipe_from_metadata(&pipe_meta).expression)
            .contains("i0.ɵɵngDeclarePipe(")
    );

    // 2. compileInjectable & compileInjectableDeclaration
    let inj_meta = R3InjectableMetadata {
        name: "MyInjectable".to_string(),
        r#type: make_ref("MyInjectable"),
        type_argument_count: 0,
        provided_in: MaybeForwardRefExpression::new(o::literal("root"), ForwardRefHandling::None),
        use_class: None,
        use_factory: None,
        use_existing: None,
        use_value: None,
        deps: None,
    };
    assert!(
        emitter
            .emit_expression(&compile_injectable(&inj_meta, false).expression)
            .contains("i0.ɵɵdefineInjectable(")
    );
    assert!(
        emitter
            .emit_expression(&compile_declare_injectable_from_metadata(&inj_meta).expression)
            .contains("i0.ɵɵngDeclareInjectable(")
    );

    // 3. compileInjector & compileInjectorDeclaration
    let injector_meta = R3InjectorMetadata {
        name: "MyInjector".to_string(),
        r#type: make_ref("MyInjector"),
        providers: None,
        imports: vec![o::variable("OtherModule")],
    };
    assert!(
        emitter
            .emit_expression(&compile_injector(&injector_meta).expression)
            .contains("i0.ɵɵdefineInjector(")
    );
    assert!(
        emitter
            .emit_expression(&compile_declare_injector_from_metadata(&injector_meta).expression)
            .contains("i0.ɵɵngDeclareInjector(")
    );

    // 4. compileNgModule & compileNgModuleDeclaration
    let ng_mod_meta = R3NgModuleMetadata::Global(R3NgModuleMetadataGlobal {
        common: R3NgModuleMetadataCommon {
            r#type: make_ref("AppModule"),
            selector_scope_mode: R3SelectorScopeMode::SideEffect,
            schemas: None,
            id: None,
        },
        bootstrap: Vec::new(),
        declarations: Vec::new(),
        public_declaration_types: None,
        imports: Vec::new(),
        include_import_types: true,
        exports: Vec::new(),
        contains_forward_decls: false,
    });
    assert!(
        emitter
            .emit_expression(&compile_ng_module(&ng_mod_meta).expression)
            .contains("i0.ɵɵdefineNgModule(")
    );
    assert!(
        emitter
            .emit_expression(&compile_declare_ng_module_from_metadata(&ng_mod_meta).expression)
            .contains("i0.ɵɵngDeclareNgModule(")
    );

    // 5. compileDirective & compileDirectiveDeclaration
    let dir_meta = R3DirectiveMetadata {
        name: "MyDir".to_string(),
        r#type: make_ref("MyDir"),
        type_argument_count: 0,
        type_source_span: r3_jit_type_source_span("Directive", "MyDir", "dir.ts"),
        deps: R3DirectiveDeps::Valid(Vec::new()),
        selector: Some("[myDir]".to_string()),
        queries: Vec::new(),
        view_queries: Vec::new(),
        host: R3HostMetadata::default(),
        lifecycle: R3LifecycleMetadata {
            uses_on_changes: false,
        },
        inputs: IndexMap::from([(
            "val".to_string(),
            R3InputMetadata {
                class_property_name: "val".to_string(),
                binding_property_name: "val".to_string(),
                required: false,
                is_signal: false,
                transform_function: None,
            },
        )]),
        outputs: IndexMap::new(),
        uses_inheritance: false,
        control_create: Some(R3ControlCreateMetadata {
            pass_through_input: None,
        }),
        export_as: None,
        providers: None,
        is_standalone: true,
        host_directives: Some(vec![R3HostDirectiveMetadata {
            directive: make_ref("HostDir"),
            is_forward_reference: false,
            inputs: None,
            outputs: None,
        }]),
        legacy_optional_chaining: false,
        enable_css_var_namespacing: false,
    };
    let mut pool = ConstantPool::default();
    let mut bp = make_binding_parser();
    assert!(
        emitter
            .emit_expression(&compile_directive_from_metadata(&dir_meta, &mut pool, &mut bp).expression)
            .contains("i0.ɵɵdefineDirective(")
    );
    assert!(
        emitter
            .emit_expression(&compile_declare_directive_from_metadata(&dir_meta).expression)
            .contains("i0.ɵɵngDeclareDirective(")
    );

    // 6. compileComponent & compileComponentDeclaration + R3TemplateDependency trait
    let parsed = parse_template("<div>Hello</div>", "cmp.html", ParseTemplateOptions::default());
    let dep_dir = R3TemplateDependencyMetadata::Directive(R3DirectiveDependencyMetadata {
        r#type: o::variable("MyDir"),
        selector: "[myDir]".to_string(),
        inputs: Vec::new(),
        outputs: Vec::new(),
        export_as: None,
        is_component: false,
    });
    let dep_pipe = R3TemplateDependencyMetadata::Pipe(R3PipeDependencyMetadata {
        r#type: o::variable("UpperPipe"),
        name: "upper".to_string(),
    });
    let dep_mod = R3TemplateDependencyMetadata::NgModule(R3NgModuleDependencyMetadata {
        r#type: o::variable("AppModule"),
    });
    assert_eq!(dep_dir.kind(), R3TemplateDependencyKind::Directive);
    assert_eq!(dep_pipe.kind(), R3TemplateDependencyKind::Pipe);
    assert_eq!(dep_mod.kind(), R3TemplateDependencyKind::NgModule);

    let cmp_meta = R3ComponentMetadata {
        directive: dir_meta,
        template: R3ComponentTemplateMetadata {
            nodes: parsed.nodes.clone().into(),
            ng_content_selectors: parsed.ng_content_selectors.clone(),
            preserve_whitespaces: parsed.preserve_whitespaces,
        },
        declarations: vec![dep_dir, dep_pipe, dep_mod],
        defer: R3ComponentDeferMetadata::PerBlock { blocks: Vec::new() },
        declaration_list_emit_mode: DeclarationListEmitMode::Direct,
        styles: Vec::new(),
        external_styles: None,
        encapsulation: ViewEncapsulation::Emulated,
        animations: None,
        view_providers: None,
        relative_context_file_path: "cmp.ts".to_string(),
        i18n_use_external_ids: false,
        change_detection: Some(R3ChangeDetectionMetadata::Strategy(
            ChangeDetectionStrategy::Default,
        )),
        relative_template_path: Some("cmp.html".to_string()),
        has_directive_dependencies: true,
        raw_imports: None,
        foreign_imports: None,
        enable_template_source_locations: None,
    };
    let mut cmp_pool = ConstantPool::default();
    let mut cmp_bp = make_binding_parser();
    assert!(
        emitter
            .emit_expression(&compile_component_from_metadata(&cmp_meta, &mut cmp_pool, &mut cmp_bp).expression)
            .contains("i0.ɵɵdefineComponent(")
    );
    assert!(
        emitter
            .emit_expression(
                &compile_declare_component_from_metadata(
                    &cmp_meta,
                    &parsed,
                    &DeclareComponentTemplateInfo {
                        content: "<div>Hello</div>".to_string(),
                        source_url: "cmp.html".to_string(),
                        is_inline: true,
                        inline_template_literal_expression: None,
                    },
                )
                .expression
            )
            .contains("i0.ɵɵngDeclareComponent(")
    );

    // 7. compileFactory & compileFactoryDeclaration
    let fac_meta = R3FactoryMetadata::Constructor(R3ConstructorFactoryMetadata {
        name: "MyInjectable".to_string(),
        r#type: make_ref("MyInjectable"),
        type_argument_count: 0,
        deps: R3FactoryDeps::Valid(vec![R3FactoryDependencyMetadata {
            token: Some(o::variable("DepToken")),
            attribute_name_type: None,
            host: false,
            optional: false,
            self_: false,
            skip_self: false,
        }]),
        target: FactoryTarget::Injectable,
    });
    assert!(
        emitter
            .emit_expression(&compile_factory_function(&fac_meta).expression)
            .contains("MyInjectable_Factory")
    );
    assert!(
        emitter
            .emit_expression(&compile_declare_factory_function(&fac_meta).expression)
            .contains("i0.ɵɵngDeclareFactory(")
    );

    // 8. compileService & compileServiceDeclaration
    let svc_meta = R3ServiceMetadata {
        name: "MySvc".to_string(),
        r#type: make_ref("MySvc"),
        type_argument_count: 0,
        auto_provided: Some(true),
        factory: None,
    };
    assert!(
        emitter
            .emit_expression(&compile_service(&svc_meta, false).expression)
            .contains("i0.ɵɵdefineService(")
    );
    assert!(
        emitter
            .emit_expression(&compile_declare_service_from_metadata(&svc_meta).expression)
            .contains("i0.ɵɵngDeclareService(")
    );
}

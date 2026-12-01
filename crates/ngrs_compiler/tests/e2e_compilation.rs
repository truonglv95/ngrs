//! End-to-end compilation tests for `ngrs_compiler`:
//! HTML template string -> `parse_template` -> `compile_component_from_metadata` /
//! `compile_directive_from_metadata` / `compile_declare_*` -> `JsEmitter` JavaScript output.

use indexmap::IndexMap;

use ngrs_compiler::core::{ChangeDetectionStrategy, ViewEncapsulation};
use ngrs_compiler::output::output_ast as o;
use ngrs_compiler::render3::r3_ast as t;
use ngrs_compiler::render3::r3_class_metadata_compiler::R3CtorParameters;
use ngrs_compiler::render3::r3_factory::R3DependencyMetadata as R3FactoryDep;
use ngrs_compiler::render3::util::{ForwardRefHandling, MaybeForwardRefExpression};
use ngrs_compiler::render3::view::api::{
    DeclarationListEmitMode, R3ChangeDetectionMetadata, R3ComponentDeferMetadata,
    R3ComponentMetadata, R3ComponentTemplateMetadata, R3DeferPerBlockDependency,
    R3DeferPerComponentDependency, R3DeferResolverFunctionMetadata, R3DirectiveDependencyMetadata,
    R3DirectiveDeps, R3DirectiveMetadata, R3HostMetadata, R3InputMetadata, R3LifecycleMetadata,
    R3PipeDependencyMetadata, R3QueryMetadata, R3QueryPredicate, R3TemplateDependencyMetadata,
};
use ngrs_compiler::util::r3_jit_type_source_span;
use ngrs_compiler::{
    ConstantPool, DeclareComponentTemplateInfo, FactoryTarget, JsEmitter, ParseTemplateOptions,
    R3ClassMetadata, R3ConstructorFactoryMetadata, R3FactoryDeps, R3FactoryMetadata,
    R3InjectableMetadata, R3InjectorMetadata, R3NgModuleMetadata, R3NgModuleMetadataCommon,
    R3NgModuleMetadataGlobal, R3PipeMetadata, R3Reference, R3SelectorScopeMode, R3ServiceMetadata,
    compile_component_declare_class_metadata, compile_component_from_metadata,
    compile_declare_class_metadata, compile_declare_component_from_metadata,
    compile_declare_directive_from_metadata, compile_declare_factory_function,
    compile_declare_injectable_from_metadata, compile_declare_injector_from_metadata,
    compile_declare_ng_module_from_metadata, compile_declare_pipe_from_metadata,
    compile_declare_service_from_metadata, compile_defer_resolver_function,
    compile_directive_from_metadata, compile_factory_function, compile_injectable,
    compile_injector, compile_ng_module, compile_pipe_from_metadata, compile_service,
    encapsulate_style, make_binding_parser, parse_host_bindings, parse_template,
    verify_host_bindings,
};

fn make_ref(name: &str) -> R3Reference {
    R3Reference {
        value: o::variable(name),
        r#type: o::variable(name),
    }
}

fn base_directive_meta(name: &str, selector: &str) -> R3DirectiveMetadata {
    R3DirectiveMetadata {
        name: name.to_string(),
        r#type: make_ref(name),
        type_argument_count: 0,
        type_source_span: r3_jit_type_source_span("Component", name, "test.ts"),
        deps: R3DirectiveDeps::Valid(Vec::new()),
        selector: Some(selector.to_string()),
        queries: Vec::new(),
        view_queries: Vec::new(),
        host: R3HostMetadata::default(),
        lifecycle: R3LifecycleMetadata::default(),
        inputs: IndexMap::new(),
        outputs: IndexMap::new(),
        uses_inheritance: false,
        control_create: None,
        export_as: None,
        providers: None,
        is_standalone: true,
        host_directives: None,
        legacy_optional_chaining: false,
        enable_css_var_namespacing: false,
    }
}

fn base_component_meta(
    name: &str,
    selector: &str,
    template_str: &str,
) -> R3ComponentMetadata<R3TemplateDependencyMetadata> {
    let parsed = parse_template(template_str, "test.html", ParseTemplateOptions::default());
    assert!(
        parsed.errors.is_none(),
        "Unexpected template parse errors: {:?}",
        parsed.errors
    );

    R3ComponentMetadata {
        directive: base_directive_meta(name, selector),
        template: R3ComponentTemplateMetadata {
            nodes: parsed.nodes.into(),
            ng_content_selectors: parsed.ng_content_selectors,
            preserve_whitespaces: parsed.preserve_whitespaces,
        },
        declarations: Vec::new(),
        defer: R3ComponentDeferMetadata::PerBlock { blocks: Vec::new() },
        declaration_list_emit_mode: DeclarationListEmitMode::Direct,
        styles: parsed.styles,
        external_styles: None,
        encapsulation: ViewEncapsulation::Emulated,
        animations: None,
        view_providers: None,
        relative_context_file_path: "test.ts".to_string(),
        i18n_use_external_ids: false,
        change_detection: None,
        relative_template_path: Some("test.html".to_string()),
        has_directive_dependencies: false,
        raw_imports: None,
        foreign_imports: None,
        enable_template_source_locations: None,
    }
}

fn emit_component_js(meta: &R3ComponentMetadata<R3TemplateDependencyMetadata>) -> String {
    let mut pool = ConstantPool::default();
    let mut binding_parser = make_binding_parser();
    let compiled = compile_component_from_metadata(meta, &mut pool, &mut binding_parser);
    assert!(
        binding_parser.errors.is_empty(),
        "Unexpected binding errors: {:?}",
        binding_parser.errors
    );

    let mut stmts = pool.statements;
    stmts.extend(compiled.statements);
    let assign = o::Expression::BinaryOperator(
        o::ReadPropExpr::new(o::variable(&meta.directive.name), "ɵcmp", None, None)
            .set(compiled.expression),
    )
    .to_stmt();
    stmts.push(assign);

    JsEmitter::new().emit_statements(&stmts)
}

#[test]
fn e2e_interpolations_property_event_and_two_way_bindings() {
    let mut meta = base_component_meta(
        "CounterCmp",
        "app-counter",
        r#"<h1>Hello {{ title }}!</h1><button [disabled]="isDisabled" (click)="onClick($event)">Save</button><input [(value)]="val" />"#,
    );
    // Enable Full mode to exercise full `ɵɵelement*`, `ɵɵproperty`, `ɵɵlistener`, `ɵɵtwoWay*` instructions.
    meta.has_directive_dependencies = true;
    meta.directive.inputs.insert(
        "title".to_string(),
        R3InputMetadata {
            class_property_name: "title".to_string(),
            binding_property_name: "title".to_string(),
            required: true,
            is_signal: false,
            transform_function: None,
        },
    );
    meta.directive
        .outputs
        .insert("saved".to_string(), "saved".to_string());

    let js = emit_component_js(&meta);

    assert!(js.contains("CounterCmp.ɵcmp = i0.ɵɵdefineComponent("), "{js}");
    assert!(js.contains("selectors: [['app-counter']]"), "{js}");
    assert!(js.contains("inputs: {title: 'title'}"), "{js}");
    assert!(js.contains("outputs: {saved: 'saved'}"), "{js}");
    assert!(js.contains("ɵɵelementStart("), "{js}");
    assert!(js.contains("ɵɵlistener('click',"), "{js}");
    assert!(js.contains("ctx.onClick($event)"), "{js}");
    assert!(js.contains("ɵɵtwoWayListener('valueChange',"), "{js}");
    assert!(js.contains("ɵɵtwoWayBindingSet("), "{js}");
    assert!(js.contains("ɵɵtextInterpolate1('Hello ', ctx.title, '!')") || js.contains("ɵɵtextInterpolate1('Hello ',ctx.title,'!')"), "{js}");
    assert!(js.contains("ɵɵproperty('disabled', ctx.isDisabled)") || js.contains("ɵɵproperty('disabled',ctx.isDisabled)"), "{js}");
    assert!(js.contains("ɵɵtwoWayProperty('value', ctx.val)") || js.contains("ɵɵtwoWayProperty('value',ctx.val)"), "{js}");
}

#[test]
fn e2e_dom_only_standalone_component_uses_dom_instructions() {
    let meta = base_component_meta(
        "BannerCmp",
        "app-banner",
        r#"<section class="banner" [disabled]="locked" (click)="dismiss($event)"><span>{{ message }}</span></section>"#,
    );

    let js = emit_component_js(&meta);

    assert!(js.contains("ɵɵdomElementStart("), "{js}");
    assert!(js.contains("ɵɵdomListener('click',"), "{js}");
    assert!(js.contains("ɵɵdomProperty('disabled',"), "{js}");
    assert!(js.contains("ɵɵtextInterpolate("), "{js}");
}

#[test]
fn e2e_control_flow_if_for_switch_and_let() {
    let meta = base_component_meta(
        "DashboardCmp",
        "app-dashboard",
        r"
        @let heading = prefix + ' Dashboard';
        @let localOnly = subTitle;
        <h2>{{ localOnly }}</h2>
        @if (user; as u) {
            <div class='user'>{{ heading }}: {{ u.name }}</div>
        } @else if (loading) {
            <p>Loading user...</p>
        } @else {
            <span>Anonymous</span>
        }
        <ul>
            @for (item of items; track item.id; let idx = $index) {
                <li>{{ idx }}: {{ item.label }}</li>
            } @empty {
                <li class='empty'>No items</li>
            }
        </ul>
        @switch (tab) {
            @case ('overview') { <section>Overview</section> }
            @case ('settings') { <section>Settings</section> }
            @default { <section>Other</section> }
        }
        ",
    );

    let js = emit_component_js(&meta);

    // Embedded view functions emitted in ConstantPool
    assert!(js.contains("function DashboardCmp_Conditional_"), "{js}");
    assert!(js.contains("function DashboardCmp_For_"), "{js}");
    assert!(js.contains("function DashboardCmp_ForEmpty_"), "{js}");
    assert!(js.contains("function DashboardCmp_Case_"), "{js}");

    // Control-flow & @let runtime instructions (including cross-view @let + chained branches)
    assert!(js.contains("ɵɵdeclareLet("), "{js}");
    assert!(js.contains("ɵɵstoreLet("), "{js}");
    assert!(js.contains("ɵɵreadContextLet("), "{js}");
    assert!(js.contains("ɵɵconditionalCreate("), "{js}");
    // Chained conditionalBranchCreate calls: `ɵɵconditionalCreate(...)(4, ...)(5, ...)`
    assert!(js.contains(")(4,") || js.contains("ɵɵconditionalBranchCreate("), "{js}");
    assert!(js.contains("ɵɵconditional("), "{js}");
    assert!(js.contains("ɵɵrepeaterCreate("), "{js}");
    assert!(js.contains("ɵɵrepeater("), "{js}");
}

#[test]
fn e2e_defer_block_with_triggers_placeholder_loading_error_and_resolver() {
    let template_str = r"@defer (when isReady; on viewport; prefetch on idle) { <heavy-chart /> } @placeholder (minimum 200ms) { <div>Chart placeholder</div> } @loading (after 100ms; minimum 400ms) { <div>Loading chart...</div> } @error { <div>Chart failed</div> }";
    let parsed = parse_template(template_str, "defer.html", ParseTemplateOptions::default());
    assert!(parsed.errors.is_none(), "{:?}", parsed.errors);

    let defer_block = parsed
        .nodes
        .iter()
        .find_map(|n| match n {
            t::Node::DeferredBlock(b) => Some(b.clone()),
            _ => None,
        })
        .expect("expected DeferredBlock in parsed template");

    let resolver_fn = o::Expression::ArrowFunction(compile_defer_resolver_function(
        &R3DeferResolverFunctionMetadata::PerBlock {
            dependencies: vec![R3DeferPerBlockDependency {
                type_reference: o::variable("HeavyChartCmp"),
                symbol_name: "HeavyChartCmp".to_string(),
                is_deferrable: true,
                import_path: Some("./heavy-chart".to_string()),
                is_default_import: false,
            }],
        },
    ));

    let mut meta = base_component_meta("AnalyticsCmp", "app-analytics", template_str);
    meta.template.nodes = parsed.nodes.into();
    meta.has_directive_dependencies = true;
    meta.defer = R3ComponentDeferMetadata::PerBlock {
        blocks: vec![(defer_block, Some(resolver_fn))],
    };

    let js = emit_component_js(&meta);

    assert!(js.contains("import('./heavy-chart').then("), "{js}");
    assert!(js.contains("AnalyticsCmp_Defer_"), "{js}");
    assert!(js.contains("ɵɵdefer("), "{js}");
    assert!(js.contains("ɵɵdeferWhen("), "{js}");
    assert!(js.contains("ɵɵdeferOnViewport("), "{js}");
    assert!(js.contains("ɵɵdeferPrefetchOnIdle("), "{js}");
    assert!(js.contains("i0.ɵɵdeferEnableTimerScheduling"), "{js}");
}

#[test]
fn e2e_pipes_ng_content_local_refs_emulated_styles_and_queries() {
    let mut meta = base_component_meta(
        "CardCmp",
        "app-card",
        r#"<header><ng-content select="[card-title]"></ng-content></header><div class="body" #bodyEl>{{ name | uppercase }} - {{ total | currency:'USD' }}<ng-content></ng-content></div><button (click)="inspect(bodyEl)">Inspect</button>"#,
    );
    meta.has_directive_dependencies = true;
    meta.styles = vec![":host { display: block; } .body { color: navy; }".to_string()];
    meta.encapsulation = ViewEncapsulation::Emulated;
    meta.change_detection = Some(R3ChangeDetectionMetadata::Strategy(
        ChangeDetectionStrategy::Default,
    ));
    meta.declarations = vec![
        R3TemplateDependencyMetadata::Pipe(R3PipeDependencyMetadata {
            r#type: o::variable("UpperCasePipe"),
            name: "uppercase".to_string(),
        }),
        R3TemplateDependencyMetadata::Pipe(R3PipeDependencyMetadata {
            r#type: o::variable("CurrencyPipe"),
            name: "currency".to_string(),
        }),
    ];
    meta.directive.view_queries.push(R3QueryMetadata {
        property_name: "bodyRef".to_string(),
        first: true,
        predicate: R3QueryPredicate::Selectors(vec!["bodyEl".to_string()]),
        descendants: true,
        emit_distinct_changes_only: true,
        read: None,
        r#static: false,
        is_signal: false,
    });
    meta.directive.queries.push(R3QueryMetadata {
        property_name: "projectedItems".to_string(),
        first: false,
        predicate: R3QueryPredicate::Expression(MaybeForwardRefExpression::new(
            o::variable("ItemDir"),
            ForwardRefHandling::None,
        )),
        descendants: true,
        emit_distinct_changes_only: true,
        read: None,
        r#static: false,
        is_signal: true,
    });

    let js = emit_component_js(&meta);

    // Pipes
    assert!(js.contains("ɵɵpipe("), "{js}");
    assert!(js.contains("'uppercase'"), "{js}");
    assert!(js.contains("'currency'"), "{js}");
    assert!(js.contains("ɵɵpipeBind1("), "{js}");
    assert!(js.contains("ɵɵpipeBind2("), "{js}");
    assert!(js.contains("dependencies: [UpperCasePipe, CurrencyPipe]"), "{js}");

    // Content projection & local ref
    assert!(js.contains("ngContentSelectors:"), "{js}");
    assert!(js.contains("ɵɵprojectionDef("), "{js}");
    assert!(js.contains("ɵɵprojection("), "{js}");
    assert!(js.contains("ɵɵreference("), "{js}");

    // Emulated view encapsulation shimmed styles (default Emulated omits `encapsulation` key)
    assert!(js.contains("[_nghost-%COMP%]"), "{js}");
    assert!(js.contains(".body[_ngcontent-%COMP%]"), "{js}");
    assert!(!js.contains("encapsulation:"), "{js}");

    // Queries & ChangeDetectionStrategy::Default (1)
    assert!(js.contains("contentQueries:"), "{js}");
    assert!(js.contains("ɵɵcontentQuerySignal("), "{js}");
    assert!(js.contains("viewQuery:"), "{js}");
    assert!(js.contains("ɵɵviewQuery("), "{js}");
    assert!(js.contains("changeDetection: 1"), "{js}");

    // Standalone encapsulate_style helper with explicit component ID
    let shimmed = encapsulate_style(".btn { padding: 4px; }", Some("c42"));
    assert!(shimmed.contains(".btn[_ngcontent-c42]"), "{shimmed}");
}

#[test]
fn e2e_host_bindings_and_directive_compilation() {
    let span = r3_jit_type_source_span("Directive", "TooltipDir", "tooltip.ts");
    let parsed_host = parse_host_bindings([
        ("role", "tooltip"),
        ("class", "ng-tooltip fade"),
        ("style", "position: absolute"),
        ("[class.visible]", "isVisible"),
        ("[style.top.px]", "topOffset"),
        ("[attr.aria-hidden]", "!isVisible"),
        ("(mouseenter)", "onEnter($event)"),
        ("(window:keydown.escape)", "close()"),
    ])
    .expect("host bindings should parse cleanly");

    let host_errors = verify_host_bindings(&parsed_host, &span);
    assert!(host_errors.is_empty(), "unexpected errors: {host_errors:?}");

    // Verify security check rejects `[onclick]` in host bindings
    let unsafe_host = parse_host_bindings([("[onclick]", "evil()")]).unwrap();
    let security_errors = verify_host_bindings(&unsafe_host, &span);
    assert_eq!(security_errors.len(), 1);
    assert!(security_errors[0].msg.contains("disallowed for security reasons"));

    let mut dir_meta = base_directive_meta("TooltipDir", "[appTooltip]");
    dir_meta.host = parsed_host;
    dir_meta.export_as = Some(vec!["appTooltip".to_string()]);
    dir_meta.lifecycle.uses_on_changes = true;
    dir_meta.uses_inheritance = true;

    let mut pool = ConstantPool::default();
    let mut binding_parser = make_binding_parser();
    let compiled = compile_directive_from_metadata(&dir_meta, &mut pool, &mut binding_parser);
    assert!(binding_parser.errors.is_empty());

    let mut stmts = pool.statements;
    stmts.push(
        o::Expression::BinaryOperator(
            o::ReadPropExpr::new(o::variable("TooltipDir"), "ɵdir", None, None)
                .set(compiled.expression),
        )
        .to_stmt(),
    );
    let js = JsEmitter::new().emit_statements(&stmts);

    assert!(js.contains("TooltipDir.ɵdir = i0.ɵɵdefineDirective("), "{js}");
    assert!(js.contains("selectors: [['', 'appTooltip', '']]"), "{js}");
    assert!(js.contains("hostAttrs:"), "{js}");
    assert!(js.contains("hostVars:"), "{js}");
    assert!(js.contains("hostBindings: function TooltipDir_HostBindings(rf, ctx)"), "{js}");
    assert!(js.contains("ɵɵdomListener(") || js.contains("ɵɵlistener("), "{js}");
    assert!(js.contains("ɵɵclassProp('visible', ctx.isVisible)") || js.contains("ɵɵclassProp('visible',ctx.isVisible)"), "{js}");
    assert!(js.contains("ɵɵstyleProp('top', ctx.topOffset, 'px')") || js.contains("ɵɵstyleProp('top',ctx.topOffset,'px')"), "{js}");
    assert!(js.contains("exportAs: ['appTooltip']"), "{js}");
    assert!(js.contains("i0.ɵɵInheritDefinitionFeature"), "{js}");
    assert!(js.contains("i0.ɵɵNgOnChangesFeature"), "{js}");
}

#[test]
fn e2e_partial_declarations_for_library_distribution() {
    let emitter = JsEmitter::new();

    // 1. Partial Component (`ɵɵngDeclareComponent`) with `@if` block -> minVersion 17.0.0
    let tpl_src = "@if (shown) { <my-dir [label]=\"text\">{{ text | fmt }}</my-dir> }";
    let parsed_tpl = parse_template(tpl_src, "lib.cmp.ts", ParseTemplateOptions::default());
    assert!(parsed_tpl.errors.is_none());

    let mut cmp_meta = base_component_meta("LibCmp", "lib-cmp", tpl_src);
    cmp_meta.styles = vec![":host { display: inline-block; }".to_string()];
    cmp_meta.encapsulation = ViewEncapsulation::ShadowDom;
    cmp_meta.change_detection = Some(R3ChangeDetectionMetadata::Strategy(
        ChangeDetectionStrategy::OnPush,
    ));
    cmp_meta.directive.inputs.insert(
        "text".to_string(),
        R3InputMetadata {
            class_property_name: "text".to_string(),
            binding_property_name: "labelText".to_string(),
            required: true,
            is_signal: true,
            transform_function: None,
        },
    );
    cmp_meta.declarations = vec![
        R3TemplateDependencyMetadata::Directive(R3DirectiveDependencyMetadata {
            r#type: o::variable("MyDir"),
            selector: "my-dir".to_string(),
            inputs: vec!["label".to_string()],
            outputs: Vec::new(),
            export_as: None,
            is_component: false,
        }),
        R3TemplateDependencyMetadata::Pipe(R3PipeDependencyMetadata {
            r#type: o::variable("FmtPipe"),
            name: "fmt".to_string(),
        }),
    ];

    let partial_cmp = compile_declare_component_from_metadata(
        &cmp_meta,
        &parsed_tpl,
        &DeclareComponentTemplateInfo {
            content: tpl_src.to_string(),
            source_url: "lib.cmp.ts".to_string(),
            is_inline: true,
            inline_template_literal_expression: None,
        },
    );
    let cmp_js = emitter.emit_expression(&partial_cmp.expression);
    assert!(cmp_js.contains("i0.ɵɵngDeclareComponent("), "{cmp_js}");
    assert!(cmp_js.contains("minVersion: '17.0.0'"), "{cmp_js}");
    assert!(cmp_js.contains("isInline: true"), "{cmp_js}");
    assert!(cmp_js.contains("isSignal: true"), "{cmp_js}");
    assert!(cmp_js.contains("i0.ChangeDetectionStrategy.OnPush"), "{cmp_js}");
    assert!(cmp_js.contains("i0.ViewEncapsulation.ShadowDom"), "{cmp_js}");
    assert!(cmp_js.contains("kind: 'directive'"), "{cmp_js}");
    assert!(cmp_js.contains("kind: 'pipe'"), "{cmp_js}");

    // 2. Partial Directive (`ɵɵngDeclareDirective`)
    let dir_meta = base_directive_meta("LibDir", "[libDir]");
    let partial_dir = compile_declare_directive_from_metadata(&dir_meta);
    let dir_js = emitter.emit_expression(&partial_dir.expression);
    assert!(dir_js.contains("i0.ɵɵngDeclareDirective("), "{dir_js}");
    assert!(dir_js.contains("selector: '[libDir]'"), "{dir_js}");

    // 3. Partial Pipe (`ɵɵngDeclarePipe`)
    let pipe_meta = R3PipeMetadata {
        name: "FmtPipe".to_string(),
        r#type: make_ref("FmtPipe"),
        type_argument_count: 0,
        pipe_name: Some("fmt".to_string()),
        deps: None,
        pure: false,
        is_standalone: true,
    };
    let full_pipe = compile_pipe_from_metadata(&pipe_meta);
    assert!(emitter.emit_expression(&full_pipe.expression).contains("i0.ɵɵdefinePipe("));
    let partial_pipe = compile_declare_pipe_from_metadata(&pipe_meta);
    let pipe_js = emitter.emit_expression(&partial_pipe.expression);
    assert!(pipe_js.contains("i0.ɵɵngDeclarePipe("), "{pipe_js}");
    assert!(pipe_js.contains("name: 'fmt'"), "{pipe_js}");
    assert!(pipe_js.contains("pure: false"), "{pipe_js}");

    // 4. Partial Injectable (`ɵɵngDeclareInjectable`) & Service (`ɵɵngDeclareService`)
    let inj_meta = R3InjectableMetadata {
        name: "DataService".to_string(),
        r#type: make_ref("DataService"),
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
    let partial_inj_js =
        emitter.emit_expression(&compile_declare_injectable_from_metadata(&inj_meta).expression);
    assert!(partial_inj_js.contains("i0.ɵɵngDeclareInjectable("), "{partial_inj_js}");
    assert!(partial_inj_js.contains("providedIn: 'root'"), "{partial_inj_js}");

    let svc_meta = R3ServiceMetadata {
        name: "CoreSvc".to_string(),
        r#type: make_ref("CoreSvc"),
        type_argument_count: 0,
        auto_provided: Some(false),
        factory: None,
    };
    assert!(
        emitter
            .emit_expression(&compile_service(&svc_meta, false).expression)
            .contains("i0.ɵɵdefineService(")
    );
    let partial_svc_js =
        emitter.emit_expression(&compile_declare_service_from_metadata(&svc_meta).expression);
    assert!(partial_svc_js.contains("i0.ɵɵngDeclareService("), "{partial_svc_js}");
    assert!(partial_svc_js.contains("autoProvided: false"), "{partial_svc_js}");

    // 5. Partial Factory (`ɵɵngDeclareFactory`)
    let fac_meta = R3FactoryMetadata::Constructor(R3ConstructorFactoryMetadata {
        name: "DataService".to_string(),
        r#type: make_ref("DataService"),
        type_argument_count: 0,
        deps: R3FactoryDeps::Valid(vec![R3FactoryDep {
            token: Some(o::variable("HttpClient")),
            attribute_name_type: None,
            host: false,
            optional: true,
            self_: false,
            skip_self: false,
        }]),
        target: FactoryTarget::Injectable,
    });
    assert!(
        emitter
            .emit_expression(&compile_factory_function(&fac_meta).expression)
            .contains("DataService_Factory")
    );
    let partial_fac_js =
        emitter.emit_expression(&compile_declare_factory_function(&fac_meta).expression);
    assert!(partial_fac_js.contains("i0.ɵɵngDeclareFactory("), "{partial_fac_js}");
    assert!(partial_fac_js.contains("i0.ɵɵFactoryTarget.Injectable"), "{partial_fac_js}");
    assert!(partial_fac_js.contains("optional: true"), "{partial_fac_js}");

    // 6. Partial Injector & NgModule (`ɵɵngDeclareInjector`, `ɵɵngDeclareNgModule`)
    let injector_meta = R3InjectorMetadata {
        name: "LibModule".to_string(),
        r#type: make_ref("LibModule"),
        providers: Some(o::literal_arr(vec![o::variable("DataService")])),
        imports: vec![o::variable("CommonModule")],
    };
    assert!(
        emitter
            .emit_expression(&compile_injector(&injector_meta).expression)
            .contains("i0.ɵɵdefineInjector(")
    );
    let partial_injector_js =
        emitter.emit_expression(&compile_declare_injector_from_metadata(&injector_meta).expression);
    assert!(partial_injector_js.contains("i0.ɵɵngDeclareInjector("), "{partial_injector_js}");

    let ng_mod_meta = R3NgModuleMetadata::Global(R3NgModuleMetadataGlobal {
        common: R3NgModuleMetadataCommon {
            r#type: make_ref("LibModule"),
            selector_scope_mode: R3SelectorScopeMode::Inline,
            schemas: None,
            id: Some(o::literal("lib-mod")),
        },
        bootstrap: Vec::new(),
        declarations: vec![make_ref("LibCmp"), make_ref("LibDir")],
        public_declaration_types: None,
        imports: vec![make_ref("CommonModule")],
        include_import_types: true,
        exports: vec![make_ref("LibCmp")],
        contains_forward_decls: false,
    });
    assert!(
        emitter
            .emit_expression(&compile_ng_module(&ng_mod_meta).expression)
            .contains("i0.ɵɵdefineNgModule(")
    );
    let partial_mod_js =
        emitter.emit_expression(&compile_declare_ng_module_from_metadata(&ng_mod_meta).expression);
    assert!(partial_mod_js.contains("i0.ɵɵngDeclareNgModule("), "{partial_mod_js}");
    assert!(partial_mod_js.contains("declarations: [LibCmp, LibDir]"), "{partial_mod_js}");

    // 7. Partial Class Metadata (`ɵɵngDeclareClassMetadata` & `ɵɵngDeclareClassMetadataAsync`)
    let class_meta = R3ClassMetadata {
        r#type: o::variable("LibCmp"),
        decorators: o::literal_arr(Vec::new()),
        ctor_parameters: Some(R3CtorParameters::Params(Vec::new())),
        prop_decorators: None,
    };
    let cls_js = emitter.emit_expression(&compile_declare_class_metadata(&class_meta));
    assert!(cls_js.contains("i0.ɵɵngDeclareClassMetadata("), "{cls_js}");

    let async_cls_js = emitter.emit_expression(&compile_component_declare_class_metadata(
        &class_meta,
        Some(&[R3DeferPerComponentDependency {
            symbol_name: "LazyDep".to_string(),
            import_path: "./lazy-dep".to_string(),
            is_default_import: false,
        }]),
    ));
    assert!(async_cls_js.contains("i0.ɵɵngDeclareClassMetadataAsync("), "{async_cls_js}");
    assert!(async_cls_js.contains("minVersion: '18.0.0'"), "{async_cls_js}");
}

#[test]
fn css_custom_properties_do_not_inject_ns_placeholder_by_default_and_gate_on_flag() {
    let raw_style = ".tcb-website-header-profile{gap:var(--comp-website-header-size-gap-horizontal-1, 8px);color:var(--comp-website-header-color-icon-primary)}";
    let tpl_html = r#"<div class="tcb-website-header-profile" [style.--comp-accent]="accent"></div>"#;

    // 1. Default (`enable_css_var_namespacing = false`): Angular <= 21 runtime compatibility
    let parsed_default = parse_template(tpl_html, "header.html", ParseTemplateOptions::default());
    let mut meta_default = base_component_meta("TcbHeaderProfile", "tcb-header-profile", tpl_html);
    meta_default.template.nodes = parsed_default.nodes.into();
    meta_default.styles = vec![raw_style.to_string()];
    meta_default
        .directive
        .host
        .properties
        .insert("style.--comp-host-gap".to_string(), "gap".to_string());

    let js_default = emit_component_js(&meta_default);
    assert!(
        !js_default.contains("%NS%"),
        "Default compilation must not inject %NS% into styles, template bindings, or host bindings:\n{js_default}"
    );
    assert!(
        js_default.contains("var(--comp-website-header-size-gap-horizontal-1, 8px)"),
        "{js_default}"
    );
    assert!(
        js_default.contains("var(--comp-website-header-color-icon-primary)"),
        "{js_default}"
    );
    assert!(js_default.contains("'--comp-accent'"), "{js_default}");
    assert!(js_default.contains("'--comp-host-gap'"), "{js_default}");

    // 2. Explicit opt-in (`enable_css_var_namespacing = true` for Angular >= 22.4 `CSS_VAR_NAMESPACE`)
    let parsed_ns = parse_template(
        tpl_html,
        "header.html",
        ParseTemplateOptions {
            enable_css_var_namespacing: Some(true),
            ..ParseTemplateOptions::default()
        },
    );
    let mut meta_ns = meta_default;
    meta_ns.template.nodes = parsed_ns.nodes.into();
    meta_ns.directive.enable_css_var_namespacing = true;

    let js_ns = emit_component_js(&meta_ns);
    assert!(
        js_ns.contains("var(--%NS%comp-website-header-size-gap-horizontal-1, 8px)"),
        "{js_ns}"
    );
    assert!(
        js_ns.contains("var(--%NS%comp-website-header-color-icon-primary)"),
        "{js_ns}"
    );
    assert!(js_ns.contains("'--%NS%comp-accent'"), "{js_ns}");
    assert!(js_ns.contains("'--%NS%comp-host-gap'"), "{js_ns}");
}

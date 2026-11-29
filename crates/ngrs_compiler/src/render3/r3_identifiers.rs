//! Port of `@angular/compiler/src/render3/r3_identifiers.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/r3_identifiers.ts`

use crate::output::output_ast::ExternalReference;

pub const CORE: &str = "@angular/core";

#[inline]
const fn core_ref(name: &'static str) -> ExternalReference {
    ExternalReference::new_static(Some(CORE), Some(name))
}

/// Render3 runtime instruction and declaration external references from `@angular/core`.
#[derive(Debug, Clone, Copy, Default)]
pub struct Identifiers;

impl Identifiers {
    pub const fn core() -> ExternalReference {
        ExternalReference::new_static(Some(CORE), None)
    }

    pub fn namespace_html() -> ExternalReference {
        core_ref("ɵɵnamespaceHTML")
    }

    pub fn namespace_math_ml() -> ExternalReference {
        core_ref("ɵɵnamespaceMathML")
    }

    pub fn namespace_svg() -> ExternalReference {
        core_ref("ɵɵnamespaceSVG")
    }

    pub fn element() -> ExternalReference {
        core_ref("ɵɵelement")
    }

    pub fn element_start() -> ExternalReference {
        core_ref("ɵɵelementStart")
    }

    pub fn element_end() -> ExternalReference {
        core_ref("ɵɵelementEnd")
    }

    pub fn foreign_component() -> ExternalReference {
        core_ref("ɵɵforeignComponent")
    }

    pub fn foreign_content() -> ExternalReference {
        core_ref("ɵɵforeignContent")
    }

    pub fn foreign_content_fn() -> ExternalReference {
        core_ref("ɵɵforeignContentFn")
    }

    pub fn dom_element() -> ExternalReference {
        core_ref("ɵɵdomElement")
    }

    pub fn dom_element_start() -> ExternalReference {
        core_ref("ɵɵdomElementStart")
    }

    pub fn dom_element_end() -> ExternalReference {
        core_ref("ɵɵdomElementEnd")
    }

    pub fn dom_element_container() -> ExternalReference {
        core_ref("ɵɵdomElementContainer")
    }

    pub fn dom_element_container_start() -> ExternalReference {
        core_ref("ɵɵdomElementContainerStart")
    }

    pub fn dom_element_container_end() -> ExternalReference {
        core_ref("ɵɵdomElementContainerEnd")
    }

    pub fn dom_template() -> ExternalReference {
        core_ref("ɵɵdomTemplate")
    }

    pub fn dom_listener() -> ExternalReference {
        core_ref("ɵɵdomListener")
    }

    pub fn advance() -> ExternalReference {
        core_ref("ɵɵadvance")
    }

    pub fn synthetic_host_property() -> ExternalReference {
        core_ref("ɵɵsyntheticHostProperty")
    }

    pub fn synthetic_host_listener() -> ExternalReference {
        core_ref("ɵɵsyntheticHostListener")
    }

    pub fn attribute() -> ExternalReference {
        core_ref("ɵɵattribute")
    }

    pub fn class_prop() -> ExternalReference {
        core_ref("ɵɵclassProp")
    }

    pub fn element_container_start() -> ExternalReference {
        core_ref("ɵɵelementContainerStart")
    }

    pub fn element_container_end() -> ExternalReference {
        core_ref("ɵɵelementContainerEnd")
    }

    pub fn element_container() -> ExternalReference {
        core_ref("ɵɵelementContainer")
    }

    pub fn style_map() -> ExternalReference {
        core_ref("ɵɵstyleMap")
    }

    pub fn class_map() -> ExternalReference {
        core_ref("ɵɵclassMap")
    }

    pub fn style_prop() -> ExternalReference {
        core_ref("ɵɵstyleProp")
    }

    pub fn interpolate() -> ExternalReference {
        core_ref("ɵɵinterpolate")
    }

    pub fn interpolate1() -> ExternalReference {
        core_ref("ɵɵinterpolate1")
    }

    pub fn interpolate2() -> ExternalReference {
        core_ref("ɵɵinterpolate2")
    }

    pub fn interpolate3() -> ExternalReference {
        core_ref("ɵɵinterpolate3")
    }

    pub fn interpolate4() -> ExternalReference {
        core_ref("ɵɵinterpolate4")
    }

    pub fn interpolate5() -> ExternalReference {
        core_ref("ɵɵinterpolate5")
    }

    pub fn interpolate6() -> ExternalReference {
        core_ref("ɵɵinterpolate6")
    }

    pub fn interpolate7() -> ExternalReference {
        core_ref("ɵɵinterpolate7")
    }

    pub fn interpolate8() -> ExternalReference {
        core_ref("ɵɵinterpolate8")
    }

    pub fn interpolate_v() -> ExternalReference {
        core_ref("ɵɵinterpolateV")
    }

    pub fn next_context() -> ExternalReference {
        core_ref("ɵɵnextContext")
    }

    pub fn reset_view() -> ExternalReference {
        core_ref("ɵɵresetView")
    }

    pub fn template_create() -> ExternalReference {
        core_ref("ɵɵtemplate")
    }

    pub fn defer() -> ExternalReference {
        core_ref("ɵɵdefer")
    }

    pub fn defer_when() -> ExternalReference {
        core_ref("ɵɵdeferWhen")
    }

    pub fn defer_on_idle() -> ExternalReference {
        core_ref("ɵɵdeferOnIdle")
    }

    pub fn defer_on_immediate() -> ExternalReference {
        core_ref("ɵɵdeferOnImmediate")
    }

    pub fn defer_on_timer() -> ExternalReference {
        core_ref("ɵɵdeferOnTimer")
    }

    pub fn defer_on_hover() -> ExternalReference {
        core_ref("ɵɵdeferOnHover")
    }

    pub fn defer_on_interaction() -> ExternalReference {
        core_ref("ɵɵdeferOnInteraction")
    }

    pub fn defer_on_viewport() -> ExternalReference {
        core_ref("ɵɵdeferOnViewport")
    }

    pub fn defer_prefetch_when() -> ExternalReference {
        core_ref("ɵɵdeferPrefetchWhen")
    }

    pub fn defer_prefetch_on_idle() -> ExternalReference {
        core_ref("ɵɵdeferPrefetchOnIdle")
    }

    pub fn defer_prefetch_on_immediate() -> ExternalReference {
        core_ref("ɵɵdeferPrefetchOnImmediate")
    }

    pub fn defer_prefetch_on_timer() -> ExternalReference {
        core_ref("ɵɵdeferPrefetchOnTimer")
    }

    pub fn defer_prefetch_on_hover() -> ExternalReference {
        core_ref("ɵɵdeferPrefetchOnHover")
    }

    pub fn defer_prefetch_on_interaction() -> ExternalReference {
        core_ref("ɵɵdeferPrefetchOnInteraction")
    }

    pub fn defer_prefetch_on_viewport() -> ExternalReference {
        core_ref("ɵɵdeferPrefetchOnViewport")
    }

    pub fn defer_hydrate_when() -> ExternalReference {
        core_ref("ɵɵdeferHydrateWhen")
    }

    pub fn defer_hydrate_never() -> ExternalReference {
        core_ref("ɵɵdeferHydrateNever")
    }

    pub fn defer_hydrate_on_idle() -> ExternalReference {
        core_ref("ɵɵdeferHydrateOnIdle")
    }

    pub fn defer_hydrate_on_immediate() -> ExternalReference {
        core_ref("ɵɵdeferHydrateOnImmediate")
    }

    pub fn defer_hydrate_on_timer() -> ExternalReference {
        core_ref("ɵɵdeferHydrateOnTimer")
    }

    pub fn defer_hydrate_on_hover() -> ExternalReference {
        core_ref("ɵɵdeferHydrateOnHover")
    }

    pub fn defer_hydrate_on_interaction() -> ExternalReference {
        core_ref("ɵɵdeferHydrateOnInteraction")
    }

    pub fn defer_hydrate_on_viewport() -> ExternalReference {
        core_ref("ɵɵdeferHydrateOnViewport")
    }

    pub fn defer_enable_timer_scheduling() -> ExternalReference {
        core_ref("ɵɵdeferEnableTimerScheduling")
    }

    pub fn enable_incremental_hydration_runtime() -> ExternalReference {
        core_ref("ɵɵenableIncrementalHydrationRuntime")
    }

    pub fn conditional_create() -> ExternalReference {
        core_ref("ɵɵconditionalCreate")
    }

    pub fn conditional_branch_create() -> ExternalReference {
        core_ref("ɵɵconditionalBranchCreate")
    }

    pub fn conditional() -> ExternalReference {
        core_ref("ɵɵconditional")
    }

    pub fn boundary_create() -> ExternalReference {
        core_ref("ɵɵboundaryCreate")
    }

    pub fn boundary_update() -> ExternalReference {
        core_ref("ɵɵboundaryUpdate")
    }

    pub fn get_boundary() -> ExternalReference {
        core_ref("ɵɵgetBoundary")
    }

    pub fn repeater() -> ExternalReference {
        core_ref("ɵɵrepeater")
    }

    pub fn repeater_create() -> ExternalReference {
        core_ref("ɵɵrepeaterCreate")
    }

    pub fn repeater_track_by_index() -> ExternalReference {
        core_ref("ɵɵrepeaterTrackByIndex")
    }

    pub fn repeater_track_by_identity() -> ExternalReference {
        core_ref("ɵɵrepeaterTrackByIdentity")
    }

    pub fn component_instance() -> ExternalReference {
        core_ref("ɵɵcomponentInstance")
    }

    pub fn text() -> ExternalReference {
        core_ref("ɵɵtext")
    }

    pub fn enable_bindings() -> ExternalReference {
        core_ref("ɵɵenableBindings")
    }

    pub fn disable_bindings() -> ExternalReference {
        core_ref("ɵɵdisableBindings")
    }

    pub fn get_current_view() -> ExternalReference {
        core_ref("ɵɵgetCurrentView")
    }

    pub fn text_interpolate() -> ExternalReference {
        core_ref("ɵɵtextInterpolate")
    }

    pub fn text_interpolate1() -> ExternalReference {
        core_ref("ɵɵtextInterpolate1")
    }

    pub fn text_interpolate2() -> ExternalReference {
        core_ref("ɵɵtextInterpolate2")
    }

    pub fn text_interpolate3() -> ExternalReference {
        core_ref("ɵɵtextInterpolate3")
    }

    pub fn text_interpolate4() -> ExternalReference {
        core_ref("ɵɵtextInterpolate4")
    }

    pub fn text_interpolate5() -> ExternalReference {
        core_ref("ɵɵtextInterpolate5")
    }

    pub fn text_interpolate6() -> ExternalReference {
        core_ref("ɵɵtextInterpolate6")
    }

    pub fn text_interpolate7() -> ExternalReference {
        core_ref("ɵɵtextInterpolate7")
    }

    pub fn text_interpolate8() -> ExternalReference {
        core_ref("ɵɵtextInterpolate8")
    }

    pub fn text_interpolate_v() -> ExternalReference {
        core_ref("ɵɵtextInterpolateV")
    }

    pub fn restore_view() -> ExternalReference {
        core_ref("ɵɵrestoreView")
    }

    pub fn pure_function0() -> ExternalReference {
        core_ref("ɵɵpureFunction0")
    }

    pub fn pure_function1() -> ExternalReference {
        core_ref("ɵɵpureFunction1")
    }

    pub fn pure_function2() -> ExternalReference {
        core_ref("ɵɵpureFunction2")
    }

    pub fn pure_function3() -> ExternalReference {
        core_ref("ɵɵpureFunction3")
    }

    pub fn pure_function4() -> ExternalReference {
        core_ref("ɵɵpureFunction4")
    }

    pub fn pure_function5() -> ExternalReference {
        core_ref("ɵɵpureFunction5")
    }

    pub fn pure_function6() -> ExternalReference {
        core_ref("ɵɵpureFunction6")
    }

    pub fn pure_function7() -> ExternalReference {
        core_ref("ɵɵpureFunction7")
    }

    pub fn pure_function8() -> ExternalReference {
        core_ref("ɵɵpureFunction8")
    }

    pub fn pure_function_v() -> ExternalReference {
        core_ref("ɵɵpureFunctionV")
    }

    pub fn pipe_bind1() -> ExternalReference {
        core_ref("ɵɵpipeBind1")
    }

    pub fn pipe_bind2() -> ExternalReference {
        core_ref("ɵɵpipeBind2")
    }

    pub fn pipe_bind3() -> ExternalReference {
        core_ref("ɵɵpipeBind3")
    }

    pub fn pipe_bind4() -> ExternalReference {
        core_ref("ɵɵpipeBind4")
    }

    pub fn pipe_bind_v() -> ExternalReference {
        core_ref("ɵɵpipeBindV")
    }

    pub fn dom_property() -> ExternalReference {
        core_ref("ɵɵdomProperty")
    }

    pub fn aria_property() -> ExternalReference {
        core_ref("ɵɵariaProperty")
    }

    pub fn property() -> ExternalReference {
        core_ref("ɵɵproperty")
    }

    pub fn control() -> ExternalReference {
        core_ref("ɵɵcontrol")
    }

    pub fn control_create() -> ExternalReference {
        core_ref("ɵɵcontrolCreate")
    }

    pub fn animation_enter_listener() -> ExternalReference {
        core_ref("ɵɵanimateEnterListener")
    }

    pub fn animation_leave_listener() -> ExternalReference {
        core_ref("ɵɵanimateLeaveListener")
    }

    pub fn animation_enter() -> ExternalReference {
        core_ref("ɵɵanimateEnter")
    }

    pub fn animation_leave() -> ExternalReference {
        core_ref("ɵɵanimateLeave")
    }

    pub fn i18n() -> ExternalReference {
        core_ref("ɵɵi18n")
    }

    pub fn i18n_attributes() -> ExternalReference {
        core_ref("ɵɵi18nAttributes")
    }

    pub fn i18n_exp() -> ExternalReference {
        core_ref("ɵɵi18nExp")
    }

    pub fn i18n_start() -> ExternalReference {
        core_ref("ɵɵi18nStart")
    }

    pub fn i18n_end() -> ExternalReference {
        core_ref("ɵɵi18nEnd")
    }

    pub fn i18n_apply() -> ExternalReference {
        core_ref("ɵɵi18nApply")
    }

    pub fn i18n_postprocess() -> ExternalReference {
        core_ref("ɵɵi18nPostprocess")
    }

    pub fn pipe() -> ExternalReference {
        core_ref("ɵɵpipe")
    }

    pub fn projection() -> ExternalReference {
        core_ref("ɵɵprojection")
    }

    pub fn projection_def() -> ExternalReference {
        core_ref("ɵɵprojectionDef")
    }

    pub fn reference() -> ExternalReference {
        core_ref("ɵɵreference")
    }

    pub fn invalid() -> ExternalReference {
        core_ref("ɵɵinvalid")
    }

    pub fn inject() -> ExternalReference {
        core_ref("ɵɵinject")
    }

    pub fn inject_attribute() -> ExternalReference {
        core_ref("ɵɵinjectAttribute")
    }

    pub fn directive_inject() -> ExternalReference {
        core_ref("ɵɵdirectiveInject")
    }

    pub fn invalid_factory() -> ExternalReference {
        core_ref("ɵɵinvalidFactory")
    }

    pub fn invalid_factory_dep() -> ExternalReference {
        core_ref("ɵɵinvalidFactoryDep")
    }

    pub fn template_ref_extractor() -> ExternalReference {
        core_ref("ɵɵtemplateRefExtractor")
    }

    pub fn forward_ref() -> ExternalReference {
        core_ref("forwardRef")
    }

    pub fn resolve_forward_ref() -> ExternalReference {
        core_ref("resolveForwardRef")
    }

    pub fn replace_metadata() -> ExternalReference {
        core_ref("ɵɵreplaceMetadata")
    }

    pub fn get_replace_metadata_url() -> ExternalReference {
        core_ref("ɵɵgetReplaceMetadataURL")
    }

    pub fn define_injectable() -> ExternalReference {
        core_ref("ɵɵdefineInjectable")
    }

    pub fn declare_injectable() -> ExternalReference {
        core_ref("ɵɵngDeclareInjectable")
    }

    pub fn injectable_declaration() -> ExternalReference {
        core_ref("ɵɵInjectableDeclaration")
    }

    pub fn define_service() -> ExternalReference {
        core_ref("ɵɵdefineService")
    }

    pub fn declare_service() -> ExternalReference {
        core_ref("ɵɵngDeclareService")
    }

    pub fn resolve_window() -> ExternalReference {
        core_ref("ɵɵresolveWindow")
    }

    pub fn resolve_document() -> ExternalReference {
        core_ref("ɵɵresolveDocument")
    }

    pub fn resolve_body() -> ExternalReference {
        core_ref("ɵɵresolveBody")
    }

    pub fn get_component_deps_factory() -> ExternalReference {
        core_ref("ɵɵgetComponentDepsFactory")
    }

    pub fn define_component() -> ExternalReference {
        core_ref("ɵɵdefineComponent")
    }

    pub fn declare_component() -> ExternalReference {
        core_ref("ɵɵngDeclareComponent")
    }

    pub fn set_component_scope() -> ExternalReference {
        core_ref("ɵɵsetComponentScope")
    }

    pub fn change_detection_strategy() -> ExternalReference {
        core_ref("ChangeDetectionStrategy")
    }

    pub fn view_encapsulation() -> ExternalReference {
        core_ref("ViewEncapsulation")
    }

    pub fn component_declaration() -> ExternalReference {
        core_ref("ɵɵComponentDeclaration")
    }

    pub fn factory_declaration() -> ExternalReference {
        core_ref("ɵɵFactoryDeclaration")
    }

    pub fn declare_factory() -> ExternalReference {
        core_ref("ɵɵngDeclareFactory")
    }

    pub fn factory_target() -> ExternalReference {
        core_ref("ɵɵFactoryTarget")
    }

    pub fn define_directive() -> ExternalReference {
        core_ref("ɵɵdefineDirective")
    }

    pub fn declare_directive() -> ExternalReference {
        core_ref("ɵɵngDeclareDirective")
    }

    pub fn directive_declaration() -> ExternalReference {
        core_ref("ɵɵDirectiveDeclaration")
    }

    pub fn injector_def() -> ExternalReference {
        core_ref("ɵɵInjectorDef")
    }

    pub fn injector_declaration() -> ExternalReference {
        core_ref("ɵɵInjectorDeclaration")
    }

    pub fn define_injector() -> ExternalReference {
        core_ref("ɵɵdefineInjector")
    }

    pub fn declare_injector() -> ExternalReference {
        core_ref("ɵɵngDeclareInjector")
    }

    pub fn ng_module_declaration() -> ExternalReference {
        core_ref("ɵɵNgModuleDeclaration")
    }

    pub fn module_with_providers() -> ExternalReference {
        core_ref("ModuleWithProviders")
    }

    pub fn define_ng_module() -> ExternalReference {
        core_ref("ɵɵdefineNgModule")
    }

    pub fn declare_ng_module() -> ExternalReference {
        core_ref("ɵɵngDeclareNgModule")
    }

    pub fn set_ng_module_scope() -> ExternalReference {
        core_ref("ɵɵsetNgModuleScope")
    }

    pub fn register_ng_module_type() -> ExternalReference {
        core_ref("ɵɵregisterNgModuleType")
    }

    pub fn pipe_declaration() -> ExternalReference {
        core_ref("ɵɵPipeDeclaration")
    }

    pub fn define_pipe() -> ExternalReference {
        core_ref("ɵɵdefinePipe")
    }

    pub fn declare_pipe() -> ExternalReference {
        core_ref("ɵɵngDeclarePipe")
    }

    pub fn declare_class_metadata() -> ExternalReference {
        core_ref("ɵɵngDeclareClassMetadata")
    }

    pub fn declare_class_metadata_async() -> ExternalReference {
        core_ref("ɵɵngDeclareClassMetadataAsync")
    }

    pub fn set_class_metadata() -> ExternalReference {
        core_ref("ɵsetClassMetadata")
    }

    pub fn set_class_metadata_async() -> ExternalReference {
        core_ref("ɵsetClassMetadataAsync")
    }

    pub fn set_class_debug_info() -> ExternalReference {
        core_ref("ɵsetClassDebugInfo")
    }

    pub fn query_refresh() -> ExternalReference {
        core_ref("ɵɵqueryRefresh")
    }

    pub fn view_query() -> ExternalReference {
        core_ref("ɵɵviewQuery")
    }

    pub fn load_query() -> ExternalReference {
        core_ref("ɵɵloadQuery")
    }

    pub fn content_query() -> ExternalReference {
        core_ref("ɵɵcontentQuery")
    }

    pub fn view_query_signal() -> ExternalReference {
        core_ref("ɵɵviewQuerySignal")
    }

    pub fn content_query_signal() -> ExternalReference {
        core_ref("ɵɵcontentQuerySignal")
    }

    pub fn query_advance() -> ExternalReference {
        core_ref("ɵɵqueryAdvance")
    }

    pub fn two_way_property() -> ExternalReference {
        core_ref("ɵɵtwoWayProperty")
    }

    pub fn two_way_binding_set() -> ExternalReference {
        core_ref("ɵɵtwoWayBindingSet")
    }

    pub fn two_way_listener() -> ExternalReference {
        core_ref("ɵɵtwoWayListener")
    }

    pub fn declare_let() -> ExternalReference {
        core_ref("ɵɵdeclareLet")
    }

    pub fn store_let() -> ExternalReference {
        core_ref("ɵɵstoreLet")
    }

    pub fn read_context_let() -> ExternalReference {
        core_ref("ɵɵreadContextLet")
    }

    pub fn arrow_function() -> ExternalReference {
        core_ref("ɵɵarrowFunction")
    }

    pub fn attach_source_locations() -> ExternalReference {
        core_ref("ɵɵattachSourceLocations")
    }

    pub fn ng_on_changes_feature() -> ExternalReference {
        core_ref("ɵɵNgOnChangesFeature")
    }

    pub fn control_feature() -> ExternalReference {
        core_ref("ɵɵControlFeature")
    }

    pub fn inherit_definition_feature() -> ExternalReference {
        core_ref("ɵɵInheritDefinitionFeature")
    }

    pub fn providers_feature() -> ExternalReference {
        core_ref("ɵɵProvidersFeature")
    }

    pub fn host_directives_feature() -> ExternalReference {
        core_ref("ɵɵHostDirectivesFeature")
    }

    pub fn external_styles_feature() -> ExternalReference {
        core_ref("ɵɵExternalStylesFeature")
    }

    pub fn listener() -> ExternalReference {
        core_ref("ɵɵlistener")
    }

    pub fn get_inherited_factory() -> ExternalReference {
        core_ref("ɵɵgetInheritedFactory")
    }

    pub fn sanitize_html() -> ExternalReference {
        core_ref("ɵɵsanitizeHtml")
    }

    pub fn sanitize_style() -> ExternalReference {
        core_ref("ɵɵsanitizeStyle")
    }

    pub fn validate_attribute() -> ExternalReference {
        core_ref("ɵɵvalidateAttribute")
    }

    pub fn sanitize_resource_url() -> ExternalReference {
        core_ref("ɵɵsanitizeResourceUrl")
    }

    pub fn sanitize_script() -> ExternalReference {
        core_ref("ɵɵsanitizeScript")
    }

    pub fn sanitize_url() -> ExternalReference {
        core_ref("ɵɵsanitizeUrl")
    }

    pub fn sanitize_url_or_resource_url() -> ExternalReference {
        core_ref("ɵɵsanitizeUrlOrResourceUrl")
    }

    pub fn trust_constant_html() -> ExternalReference {
        core_ref("ɵɵtrustConstantHtml")
    }

    pub fn trust_constant_resource_url() -> ExternalReference {
        core_ref("ɵɵtrustConstantResourceUrl")
    }

    pub fn input_decorator() -> ExternalReference {
        core_ref("Input")
    }

    pub fn output_decorator() -> ExternalReference {
        core_ref("Output")
    }

    pub fn view_child_decorator() -> ExternalReference {
        core_ref("ViewChild")
    }

    pub fn view_children_decorator() -> ExternalReference {
        core_ref("ViewChildren")
    }

    pub fn content_child_decorator() -> ExternalReference {
        core_ref("ContentChild")
    }

    pub fn content_children_decorator() -> ExternalReference {
        core_ref("ContentChildren")
    }

    pub fn input_signal_brand_write_type() -> ExternalReference {
        core_ref("ɵINPUT_SIGNAL_BRAND_WRITE_TYPE")
    }

    pub fn unwrap_directive_signal_inputs() -> ExternalReference {
        core_ref("ɵUnwrapDirectiveSignalInputs")
    }

    pub fn unwrap_writable_signal() -> ExternalReference {
        core_ref("ɵunwrapWritableSignal")
    }

    pub fn assert_type() -> ExternalReference {
        core_ref("ɵassertType")
    }
}

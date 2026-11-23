//! Render3 AST, template transform, full compilers (`ɵɵdefine*`), and partial compilers (`ɵɵngDeclare*`).
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/`

pub mod partial;
pub mod r3_ast;
pub mod r3_boundaries;
pub mod r3_class_debug_info_compiler;
pub mod r3_class_metadata_compiler;
pub mod r3_content_blocks;
pub mod r3_control_flow;
pub mod r3_deferred_blocks;
pub mod r3_deferred_triggers;
pub mod r3_factory;
pub mod r3_hmr_compiler;
pub mod r3_hmr_dependencies;
pub mod r3_identifiers;
pub mod r3_injector_compiler;
pub mod r3_jit;
pub mod r3_module_compiler;
pub mod r3_pipe_compiler;
pub mod r3_template_transform;
pub mod util;
pub mod view;

pub use partial::{
    DeclareComponentTemplateInfo, compile_component_declare_class_metadata,
    compile_declare_class_metadata, compile_declare_component_from_metadata,
    compile_declare_directive_from_metadata, compile_declare_factory_function,
    compile_declare_injectable_from_metadata, compile_declare_injector_from_metadata,
    compile_declare_ng_module_from_metadata, compile_declare_pipe_from_metadata,
    compile_declare_service_from_metadata,
};
pub use r3_class_debug_info_compiler::{R3ClassDebugInfo, compile_class_debug_info};
pub use r3_class_metadata_compiler::{
    R3ClassMetadata, compile_class_metadata, compile_component_class_metadata,
};
pub use r3_factory::{
    FactoryTarget, R3ConstructorFactoryMetadata, R3DelegatedFnOrClassMetadata,
    R3ExpressionFactoryMetadata, R3FactoryDelegateType, R3FactoryDeps, R3FactoryMetadata,
    compile_factory_function, create_factory_type,
};
pub use r3_hmr_compiler::{R3HmrMetadata, R3HmrNamespaceDependency, compile_hmr_initializer};
pub use r3_identifiers::Identifiers;
pub use r3_injector_compiler::{R3InjectorMetadata, compile_injector, create_injector_type};
pub use r3_module_compiler::{
    R3NgModuleMetadata, R3NgModuleMetadataCommon, R3NgModuleMetadataGlobal,
    R3NgModuleMetadataIsolated, R3NgModuleMetadataKind, R3NgModuleMetadataLocal,
    R3SelectorScopeMode, compile_ng_module, create_ng_module_type,
};
pub use r3_pipe_compiler::{R3PipeMetadata, compile_pipe_from_metadata, create_pipe_type};
pub use util::{R3CompiledExpression, R3Reference};
pub use view::{
    LEADING_TRIVIA_CHARS, ParseTemplateOptions, ParsedHostBindings, ParsedTemplate,
    compile_component_from_metadata, compile_defer_resolver_function,
    compile_directive_from_metadata, compile_styles, create_component_type, create_directive_type,
    encapsulate_style, make_binding_parser, parse_host_bindings, parse_template,
    verify_host_bindings,
};

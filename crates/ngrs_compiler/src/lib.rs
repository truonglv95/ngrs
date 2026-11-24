//! # `ngrs_compiler` — Angular Template Compiler in Rust
//!
//! Responsible for:
//! - Parsing Angular HTML templates and expressions
//! - Transforming templates through the 75-phase IR pipeline
//! - Generating Ivy-compatible JavaScript (`ɵɵdefine*` & `ɵɵngDeclare*`) and Type Check Blocks
//!
//! ## Compilation Pipeline
//!
//! ```text
//! Template String
//!       │
//!       ▼
//! ┌─────────────┐
//! │ ml_parser    │  HTML Lexer → HTML AST
//! └──────┬──────┘
//!        ▼
//! ┌─────────────┐
//! │ template_    │  HTML AST → R3 AST
//! │ parser       │  (+ expression_parser for bindings)
//! └──────┬──────┘
//!        ▼
//! ┌─────────────┐
//! │ template/    │  R3 AST → IR (ingest)
//! │ pipeline     │  → 75 phases → Output AST (emit)
//! └──────┬──────┘
//!        ▼
//! ┌─────────────┐
//! │ output/      │  Output AST → JavaScript string
//! └─────────────┘
//! ```
//!
//! ## Reference
//!
//! Original source: `_submodules/angular/packages/compiler/src/`

pub mod chars;
pub mod combined_visitor;
pub mod config;
pub mod constant_pool;
pub mod core;
pub mod directive_matching;
pub mod expression_parser;
pub mod i18n;
pub mod indexer;
pub mod injectable_compiler_2;
pub mod legacy_optional_chaining_default;
pub mod ml_parser;
pub mod output;
pub mod property_mapping;
pub mod render3;
pub mod resource_loader;
pub mod schema;
pub mod service_compiler;
pub mod shadow_css;
pub mod style_url_resolver;
pub mod template;
pub mod template_parser;
pub mod typecheck;
pub mod util;

pub use constant_pool::ConstantPool;
pub use injectable_compiler_2::{
    R3InjectableMetadata, compile_injectable, create_injectable_type,
};
pub use output::JsEmitter;
pub use render3::{
    DeclareComponentTemplateInfo, FactoryTarget, Identifiers, LEADING_TRIVIA_CHARS,
    ParseTemplateOptions, ParsedHostBindings, ParsedTemplate, R3ClassDebugInfo, R3ClassMetadata,
    R3CompiledExpression, R3ConstructorFactoryMetadata, R3DelegatedFnOrClassMetadata,
    R3ExpressionFactoryMetadata, R3FactoryDelegateType, R3FactoryDeps, R3FactoryMetadata,
    R3HmrMetadata, R3HmrNamespaceDependency, R3InjectorMetadata, R3NgModuleMetadata,
    R3NgModuleMetadataCommon, R3NgModuleMetadataGlobal, R3NgModuleMetadataIsolated,
    R3NgModuleMetadataKind, R3NgModuleMetadataLocal, R3PipeMetadata, R3Reference,
    R3SelectorScopeMode, compile_class_debug_info, compile_class_metadata,
    compile_component_class_metadata, compile_component_declare_class_metadata,
    compile_component_from_metadata, compile_declare_class_metadata,
    compile_declare_component_from_metadata, compile_declare_directive_from_metadata,
    compile_declare_factory_function, compile_declare_injectable_from_metadata,
    compile_declare_injector_from_metadata, compile_declare_ng_module_from_metadata,
    compile_declare_pipe_from_metadata, compile_declare_service_from_metadata,
    compile_defer_resolver_function, compile_directive_from_metadata, compile_factory_function,
    compile_hmr_initializer, compile_injector, compile_ng_module, compile_pipe_from_metadata,
    compile_styles, create_component_type, create_directive_type, create_factory_type,
    create_injector_type, create_ng_module_type, create_pipe_type, encapsulate_style,
    make_binding_parser, parse_host_bindings, parse_template, verify_host_bindings,
};
pub use service_compiler::{R3ServiceMetadata, compile_service};
pub use typecheck::{generate_type_check_block, generate_type_ctor_declaration_fn};

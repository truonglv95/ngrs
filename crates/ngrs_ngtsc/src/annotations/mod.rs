//! Port of `@angular/compiler-cli/src/ngtsc/annotations/`.
//!
//! Reference: `_submodules/angular/packages/compiler-cli/src/ngtsc/annotations/`

pub mod common;
pub mod component;
pub mod directive;
pub mod injectable;
pub mod ng_module;
pub mod pipe;
pub mod service;

pub use common::{
    InjectableClassRegistry, InjectableMeta, InjectableRegistry, JitDeclarationRegistry,
    NoopReferencesRegistry, ReferencesRegistry,
};
pub use component::{
    ComponentAnalysisData, ComponentDecoratorHandler, ComponentHandlerOptions,
    ComponentResolutionData, ComponentSymbol,
};
pub use directive::{
    DirectiveDecoratorHandler, DirectiveHandlerData, DirectiveHandlerOptions, DirectiveSymbol,
};
pub use injectable::{
    InjectableDecoratorHandler, InjectableHandlerData, InjectableHandlerOptions,
};
pub use ng_module::{
    NgModuleAnalysis, NgModuleDecoratorHandler, NgModuleHandlerOptions, NgModuleResolution,
    NgModuleSymbol,
};
pub use pipe::{PipeDecoratorHandler, PipeHandlerData, PipeHandlerOptions, PipeSymbol};
pub use service::{
    InjectableServiceHandler, InjectableServiceHandlerData, InjectableServiceHandlerOptions,
    ServiceDecoratorHandler, ServiceHandlerData, ServiceHandlerOptions,
};

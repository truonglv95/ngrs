//! Render3 partial compilation (`ɵɵngDeclare*`) for Angular library distribution.
//!
//! Reference: `_submodules/angular/packages/compiler/src/render3/partial/`

pub mod api;
pub mod class_metadata;
pub mod component;
pub mod directive;
pub mod factory;
pub mod injectable;
pub mod injector;
pub mod ng_module;
pub mod pipe;
pub mod service;
pub mod util;

pub use api::*;
pub use class_metadata::{
    compile_component_declare_class_metadata, compile_declare_class_metadata,
};
pub use component::{DeclareComponentTemplateInfo, compile_declare_component_from_metadata};
pub use directive::{compile_declare_directive_from_metadata, create_directive_definition_map};
pub use factory::compile_declare_factory_function;
pub use injectable::compile_declare_injectable_from_metadata;
pub use injector::compile_declare_injector_from_metadata;
pub use ng_module::compile_declare_ng_module_from_metadata;
pub use pipe::compile_declare_pipe_from_metadata;
pub use service::compile_declare_service_from_metadata;
pub use util::{
    compile_dependencies, compile_dependency, to_optional_literal_array, to_optional_literal_map,
};

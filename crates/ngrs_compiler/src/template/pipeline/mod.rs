//! Port of `@angular/compiler/src/template/pipeline/`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/`

pub mod ir;
pub mod src;

pub use src::compilation::{
    AnyOpRef, CompilationJob, CompilationJobKind, CompilationUnit, ComponentCompilationJob,
    ContextVariableValue, HostBindingCompilationJob, HostBindingCompilationUnit,
    TemplateCompilationMode, ViewCompilationUnit,
};
pub use src::emit::{
    TransformJob, emit_host_binding_function, emit_template_fn, emit_template_fn_with_pool,
    transform,
};
pub use src::ingest::{HostBindingInput, ingest_component, ingest_host_binding, is_i18n_root_node};

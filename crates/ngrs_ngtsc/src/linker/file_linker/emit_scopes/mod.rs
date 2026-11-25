//! Emit scopes (`EmitScope` and `LocalEmitScope`) managing `ConstantPool` and IIFE emission.
//!
//! Reference: `_submodules/angular/packages/compiler-cli/linker/src/file_linker/emit_scopes/`

pub mod emit_scope;
pub mod local_emit_scope;

pub use emit_scope::EmitScope;
pub use local_emit_scope::LocalEmitScope;

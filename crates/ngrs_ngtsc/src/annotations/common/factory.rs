//! Ivy `ɵfac` factory field compilation helpers (`compile_ng_factory_def_field` and
//! `compile_declare_factory`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/common/src/factory.ts`.

use ngrs_compiler::render3::{
    R3FactoryMetadata, compile_declare_factory_function, compile_factory_function,
};

use crate::transform::CompileResult;

/// Function pointer type compiling an [`R3FactoryMetadata`] into a `ɵfac` [`CompileResult`].
///
/// Mirrors `CompileFactoryFn` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/factory.ts`.
pub type CompileFactoryFn = fn(&R3FactoryMetadata) -> CompileResult;

/// Compiles a full AOT `ɵfac` static field [`CompileResult`] from `metadata`.
///
/// Mirrors `compileNgFactoryDefField` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/factory.ts`.
pub fn compile_ng_factory_def_field(metadata: &R3FactoryMetadata) -> CompileResult {
    let res = compile_factory_function(metadata);
    CompileResult::new("ɵfac", Some(res.expression), res.statements, res.r#type)
}

/// Compiles a partial-linker `ɵfac` (`ɵɵngDeclareFactory`) static field [`CompileResult`] from
/// `metadata`.
///
/// Mirrors `compileDeclareFactory` in
/// `@angular/compiler-cli/src/ngtsc/annotations/common/src/factory.ts`.
pub fn compile_declare_factory(metadata: &R3FactoryMetadata) -> CompileResult {
    let res = compile_declare_factory_function(metadata);
    CompileResult::new("ɵfac", Some(res.expression), res.statements, res.r#type)
}

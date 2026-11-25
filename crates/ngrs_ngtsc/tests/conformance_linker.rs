//! 1:1 Conformance test suite for `@angular/compiler-cli/linker`:
//!
//! 1. `test/ast/ast_value_spec.ts`
//! 2. `test/ast/typescript/typescript_ast_host_spec.ts`
//! 3. `test/fatal_linker_error_spec.ts`
//! 4. `test/file_linker/emit_scopes/emit_scope_spec.ts`
//! 5. `test/file_linker/emit_scopes/local_emit_scope_spec.ts`
//! 6. `test/file_linker/file_linker_spec.ts`
//! 7. `test/file_linker/needs_linking_spec.ts`
//! 8. `test/file_linker/partial_linkers/partial_linker_selector_spec.ts`
//! 9. `test/file_linker/translator_spec.ts`
//! 10. `test/linker_import_generator_spec.ts`
//! 11. `babel/test/ast/babel_ast_factory_spec.ts`
//! 12. `babel/test/ast/babel_ast_host_spec.ts`
//! 13. `babel/test/babel_declaration_scope_spec.ts`
//! 14. `babel/test/babel_plugin_spec.ts`
//! 15. `babel/test/es2015_linker_plugin_spec.ts`

#[path = "conformance_linker/helpers.rs"]
mod helpers;

#[path = "conformance_linker/ast_value_spec.rs"]
mod ast_value_spec;

#[path = "conformance_linker/typescript_ast_host_spec.rs"]
mod typescript_ast_host_spec;

#[path = "conformance_linker/fatal_linker_error_spec.rs"]
mod fatal_linker_error_spec;

#[path = "conformance_linker/emit_scope_spec.rs"]
mod emit_scope_spec;

#[path = "conformance_linker/local_emit_scope_spec.rs"]
mod local_emit_scope_spec;

#[path = "conformance_linker/file_linker_spec.rs"]
mod file_linker_spec;

#[path = "conformance_linker/needs_linking_spec.rs"]
mod needs_linking_spec;

#[path = "conformance_linker/partial_linker_selector_spec.rs"]
mod partial_linker_selector_spec;

#[path = "conformance_linker/translator_spec.rs"]
mod translator_spec;

#[path = "conformance_linker/linker_import_generator_spec.rs"]
mod linker_import_generator_spec;

#[path = "conformance_linker/babel_ast_factory_spec.rs"]
mod babel_ast_factory_spec;

#[path = "conformance_linker/babel_ast_host_spec.rs"]
mod babel_ast_host_spec;

#[path = "conformance_linker/babel_declaration_scope_spec.rs"]
mod babel_declaration_scope_spec;

#[path = "conformance_linker/babel_plugin_spec.rs"]
mod babel_plugin_spec;

#[path = "conformance_linker/es2015_linker_plugin_spec.rs"]
mod es2015_linker_plugin_spec;

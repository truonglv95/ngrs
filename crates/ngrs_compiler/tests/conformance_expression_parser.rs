//! 1:1 Conformance test suite for `@angular/compiler/test/expression_parser/*_spec.ts`.
//!
//! Mirrors:
//! - `_submodules/angular/packages/compiler/test/expression_parser/utils/span.ts`
//! - `_submodules/angular/packages/compiler/test/expression_parser/utils/unparser.ts`
//! - `_submodules/angular/packages/compiler/test/expression_parser/utils/validator.ts`
//! - `_submodules/angular/packages/compiler/test/expression_parser/ast_spec.ts`
//! - `_submodules/angular/packages/compiler/test/expression_parser/serializer_spec.ts`
//! - `_submodules/angular/packages/compiler/test/expression_parser/lexer_spec.ts`
//! - `_submodules/angular/packages/compiler/test/expression_parser/parser_spec.ts`

#[path = "conformance_expression_parser/utils.rs"]
mod utils;

#[path = "conformance_expression_parser/ast_spec.rs"]
mod ast_spec;

#[path = "conformance_expression_parser/serializer_spec.rs"]
mod serializer_spec;

#[path = "conformance_expression_parser/lexer_spec.rs"]
mod lexer_spec;

#[path = "conformance_expression_parser/parser_spec.rs"]
mod parser_spec;

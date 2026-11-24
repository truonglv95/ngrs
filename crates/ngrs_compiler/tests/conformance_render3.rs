//! 1:1 Conformance test suite for `@angular/compiler/test/render3`, `render3/view`,
//! `integration_spec.ts`, and `compiler_facade_interface_spec.ts`.
//!
//! Mirrors:
//! - `_submodules/angular/packages/compiler/test/render3/view/util.ts`
//! - `_submodules/angular/packages/compiler/test/render3/util/expression.ts`
//! - `_submodules/angular/packages/compiler/test/render3/r3_ast_absolute_span_spec.ts`
//! - `_submodules/angular/packages/compiler/test/render3/r3_ast_spans_spec.ts`
//! - `_submodules/angular/packages/compiler/test/render3/r3_ast_visitor_spec.ts`
//! - `_submodules/angular/packages/compiler/test/render3/r3_template_transform_spec.ts`
//! - `_submodules/angular/packages/compiler/test/render3/style_parser_spec.ts`
//! - `_submodules/angular/packages/compiler/test/render3/view/binding_spec.ts`
//! - `_submodules/angular/packages/compiler/test/render3/view/i18n_spec.ts`
//! - `_submodules/angular/packages/compiler/test/render3/view/parse_template_options_spec.ts`
//! - `_submodules/angular/packages/compiler/test/integration_spec.ts`
//! - `_submodules/angular/packages/compiler/test/compiler_facade_interface_spec.ts`

#[path = "conformance_render3/util.rs"]
mod util;

#[path = "conformance_render3/expression_util.rs"]
mod expression_util;

#[path = "conformance_render3/r3_ast_absolute_span_spec.rs"]
mod r3_ast_absolute_span_spec;

#[path = "conformance_render3/r3_ast_spans_spec.rs"]
mod r3_ast_spans_spec;

#[path = "conformance_render3/r3_ast_visitor_spec.rs"]
mod r3_ast_visitor_spec;

#[path = "conformance_render3/r3_template_transform_spec.rs"]
mod r3_template_transform_spec;

#[path = "conformance_render3/style_parser_spec.rs"]
mod style_parser_spec;

#[path = "conformance_render3/view_binding_spec.rs"]
mod view_binding_spec;

#[path = "conformance_render3/view_i18n_spec.rs"]
mod view_i18n_spec;

#[path = "conformance_render3/view_parse_template_options_spec.rs"]
mod view_parse_template_options_spec;

#[path = "conformance_render3/integration_spec.rs"]
mod integration_spec;

#[path = "conformance_render3/compiler_facade_interface_spec.rs"]
mod compiler_facade_interface_spec;

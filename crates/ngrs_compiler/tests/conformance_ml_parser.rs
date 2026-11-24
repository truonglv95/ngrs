//! 1:1 Conformance test suite ported from `@angular/compiler/test/ml_parser/*_spec.ts`.

#[macro_use]
mod conformance_ml_parser {
    #[macro_use]
    pub mod util;
    pub mod ast_serializer_spec;
    pub mod html_parser_spec;
    pub mod html_whitespaces_spec;
    pub mod inline_comment_spec;
    pub mod lexer_spec;
}

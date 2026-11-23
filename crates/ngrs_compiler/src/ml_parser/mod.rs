//! Port of `@angular/compiler/src/ml_parser/`
//!
//! Reference: `_submodules/angular/packages/compiler/src/ml_parser/`

pub mod ast;
pub mod entities;
pub mod html_parser;
pub mod html_tags;
pub mod html_whitespaces;
pub mod lexer;
pub mod parser;
pub mod tags;
pub mod tokens;
pub mod xml_parser;
pub mod xml_tags;

#[cfg(test)]
mod tests;

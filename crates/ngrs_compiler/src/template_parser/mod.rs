//! Angular template preparser and binding parser.
//!
//! Reference: `_submodules/angular/packages/compiler/src/template_parser/`

pub mod binding_parser;
pub mod template_preparser;

pub use binding_parser::{
    BindingParser, HostListeners, HostProperties, MatchableAttr, ParsedEventListenerName,
    ParsedLegacyAnimationEventName, calc_possible_security_contexts,
};
pub use template_preparser::{PreparsedElement, PreparsedElementType, preparse_element};

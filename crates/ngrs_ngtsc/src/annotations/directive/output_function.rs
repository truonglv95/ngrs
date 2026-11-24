//! Initializer-based `output()` and `outputFromObservable()` recognizer and metadata parser.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/directive/src/output_function.ts`.

use ngrs_compiler::property_mapping::InputOrOutput;
use tsrs_ast::Node;
use tsrs_core::P;

use crate::diagnostics::{ErrorCode, FatalDiagnosticError};
use crate::imports::ImportedSymbolsTracker;
use crate::reflection::{ClassMember, ReflectionHost};

use super::initializer_function_access::validate_access_of_initializer_api_member;
pub use super::initializer_functions::OUTPUT_INITIALIZER_FNS;
use super::initializer_functions::try_parse_initializer_api;
use super::input_output_parse_options::parse_and_validate_input_and_output_options;

/// Parsed initializer-based output (`output()` or `outputFromObservable()`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedInitializerOutput {
    /// Call expression node declaring the output.
    pub call: P<Node>,
    /// Extracted [`InputOrOutput`] mapping metadata (`is_signal = false`).
    pub metadata: InputOrOutput,
}

/// Attempts to parse an `output()` or `outputFromObservable()` class member initializer.
///
/// Mirrors `tryParseInitializerBasedOutput` in `output_function.ts`.
pub fn try_parse_initializer_based_output(
    member: &ClassMember,
    reflector: &dyn ReflectionHost,
    import_tracker: &ImportedSymbolsTracker,
) -> Result<Option<ParsedInitializerOutput>, FatalDiagnosticError> {
    let Some(value) = member.value else {
        return Ok(None);
    };

    let Some(output) =
        try_parse_initializer_api(OUTPUT_INITIALIZER_FNS, value, reflector, import_tracker)
    else {
        return Ok(None);
    };

    if output.is_required {
        return Err(FatalDiagnosticError::new(
            ErrorCode::InitializerApiNoRequiredFunction,
            output.call,
            "Output does not support \".required()\".",
        ));
    }

    validate_access_of_initializer_api_member(&output, member.access_level)?;

    // Options are the 1st argument for `output()`, and the 2nd argument for `outputFromObservable()`.
    let args = output.call.as_call_expression().arguments().nodes();
    let options_node = if output.api.function_name == "output" {
        args.first().copied()
    } else {
        args.get(1).copied()
    };

    let options = match options_node {
        Some(node) => Some(parse_and_validate_input_and_output_options(node)?),
        None => None,
    };

    let class_property_name = member.name.clone();
    let binding_property_name = options
        .and_then(|o| o.alias)
        .unwrap_or_else(|| class_property_name.clone());

    Ok(Some(ParsedInitializerOutput {
        call: output.call,
        metadata: InputOrOutput {
            is_signal: false,
            class_property_name,
            binding_property_name,
        },
    }))
}

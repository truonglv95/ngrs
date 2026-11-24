//! Signal `input()` and `input.required()` recognizer and metadata parser.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/directive/src/input_function.ts`.

use crate::diagnostics::FatalDiagnosticError;
use crate::imports::ImportedSymbolsTracker;
use crate::metadata::InputMapping;
use crate::reflection::{ClassMember, ReflectionHost};

use super::initializer_function_access::validate_access_of_initializer_api_member;
pub use super::initializer_functions::INPUT_INITIALIZER_FN;
use super::initializer_functions::try_parse_initializer_api;
use super::input_output_parse_options::parse_and_validate_input_and_output_options;

/// Attempts to parse a signal `input()` or `input.required()` class member initializer into an
/// [`InputMapping`].
///
/// Mirrors `tryParseSignalInputMapping` in `input_function.ts`.
pub fn try_parse_signal_input_mapping(
    member: &ClassMember,
    reflector: &dyn ReflectionHost,
    import_tracker: &ImportedSymbolsTracker,
) -> Result<Option<InputMapping>, FatalDiagnosticError> {
    let Some(value) = member.value else {
        return Ok(None);
    };

    let Some(signal_input) =
        try_parse_initializer_api(&[INPUT_INITIALIZER_FN], value, reflector, import_tracker)
    else {
        return Ok(None);
    };

    validate_access_of_initializer_api_member(&signal_input, member.access_level)?;

    let args = signal_input.call.as_call_expression().arguments().nodes();
    let options_node = if signal_input.is_required {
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

    Ok(Some(InputMapping {
        is_signal: true,
        class_property_name,
        binding_property_name,
        required: signal_input.is_required,
        transform: None,
    }))
}

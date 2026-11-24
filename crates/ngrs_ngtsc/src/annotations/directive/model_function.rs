//! Signal `model()` and `model.required()` two-way binding recognizer and metadata parser.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/directive/src/model_function.ts`.

use ngrs_compiler::property_mapping::InputOrOutput;

use crate::diagnostics::FatalDiagnosticError;
use crate::imports::ImportedSymbolsTracker;
use crate::metadata::{InputMapping, ModelMapping};
use crate::reflection::{ClassMember, ReflectionHost};

use super::initializer_function_access::validate_access_of_initializer_api_member;
pub use super::initializer_functions::MODEL_INITIALIZER_FN;
use super::initializer_functions::try_parse_initializer_api;
use super::input_output_parse_options::parse_and_validate_input_and_output_options;

/// Attempts to parse a `model()` or `model.required()` class member initializer into a
/// [`ModelMapping`] (generating both signal `input` `prop` and non-signal `output` `propChange`).
///
/// Mirrors `tryParseSignalModelMapping` in `model_function.ts`.
pub fn try_parse_signal_model_mapping(
    member: &ClassMember,
    reflector: &dyn ReflectionHost,
    import_tracker: &ImportedSymbolsTracker,
) -> Result<Option<ModelMapping>, FatalDiagnosticError> {
    let Some(value) = member.value else {
        return Ok(None);
    };

    let Some(model) =
        try_parse_initializer_api(&[MODEL_INITIALIZER_FN], value, reflector, import_tracker)
    else {
        return Ok(None);
    };

    validate_access_of_initializer_api_member(&model, member.access_level)?;

    let args = model.call.as_call_expression().arguments().nodes();
    let options_node = if model.is_required {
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
    let output_binding_name = format!("{binding_property_name}Change");

    Ok(Some(ModelMapping {
        call: model.call,
        input: InputMapping {
            is_signal: true,
            transform: None,
            class_property_name: class_property_name.clone(),
            binding_property_name,
            required: model.is_required,
        },
        output: InputOrOutput {
            is_signal: false,
            class_property_name,
            binding_property_name: output_binding_name,
        },
    }))
}

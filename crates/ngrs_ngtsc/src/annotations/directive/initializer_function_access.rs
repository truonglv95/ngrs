//! Visibility & access-level validation for Angular initializer API class members.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/directive/src/initializer_function_access.ts`.

use crate::diagnostics::{ErrorCode, FatalDiagnosticError, make_diagnostic_chain};
use crate::reflection::{ClassMemberAccessLevel, class_member_access_level_to_string};

use super::initializer_functions::InitializerFunctionMetadata;

/// Validates that an initializer-API class member has an allowed visibility/access level,
/// returning a [`FatalDiagnosticError`] (`ErrorCode::InitializerApiDisallowedMemberVisibility`)
/// if disallowed (e.g. `private` or `#field` on `input()` / `output()` / `model()`, or `#field` on
/// signal queries).
///
/// Mirrors `validateAccessOfInitializerApiMember` in `initializer_function_access.ts`.
pub fn validate_access_of_initializer_api_member(
    meta: &InitializerFunctionMetadata,
    access_level: ClassMemberAccessLevel,
) -> Result<(), FatalDiagnosticError> {
    if meta.api.allowed_access_levels.contains(&access_level) {
        return Ok(());
    }

    let allowed_list = meta
        .api
        .allowed_access_levels
        .iter()
        .copied()
        .map(class_member_access_level_to_string)
        .collect::<Vec<_>>()
        .join(", ");

    let chain = make_diagnostic_chain(
        format!(
            "Cannot use \"{}\" on a class member that is declared as {}.",
            meta.api.function_name,
            class_member_access_level_to_string(access_level),
        ),
        Some(vec![make_diagnostic_chain(
            format!("Update the class field to be either: {allowed_list}"),
            None,
        )]),
    );

    Err(FatalDiagnosticError::new(
        ErrorCode::InitializerApiDisallowedMemberVisibility,
        meta.call,
        chain,
    ))
}

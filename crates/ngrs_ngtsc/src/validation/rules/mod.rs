//! Validation rules for Angular TypeScript source files.

pub mod api;
pub mod forbidden_required_initializer_invocation_rule;
pub mod initializer_api;
pub mod initializer_api_usage_rule;
pub mod unused_standalone_imports_rule;

pub use api::{SourceFileValidationRule, SourceFileValidatorRule};
pub use forbidden_required_initializer_invocation_rule::{
    ForbiddenRequiredInitializerInvocationRule, ForbiddenRequiredInitializersInvocationRule,
    SyncForbiddenRequiredInitializerInvocationRule,
};
pub use initializer_api::{
    ALL_INITIALIZER_FNS, INPUT_INITIALIZER_FN, InitializerApiFunction, InitializerFunctionMetadata,
    MODEL_INITIALIZER_FN, OUTPUT_INITIALIZER_FNS, QUERY_INITIALIZER_FNS, REQUIRED_INITIALIZER_FNS,
    try_parse_initializer_api,
};
pub use initializer_api_usage_rule::{InitializerApiUsageRule, SyncInitializerApiUsageRule};
pub use unused_standalone_imports_rule::{
    SimpleTemplateUsageTracker, StandaloneImportUsageTracker, UnusedStandaloneImportsRule,
};

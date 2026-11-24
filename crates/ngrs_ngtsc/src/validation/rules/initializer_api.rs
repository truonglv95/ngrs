//! Initializer API descriptors (`input`, `output`, `outputFromObservable`, `model`, `viewChild`,
//! `viewChildren`, `contentChild`, `contentChildren`) and `try_parse_initializer_api`.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/annotations/directive/src/initializer_functions.ts`
//! (used by validation rules).

use tsrs_ast::{
    Kind, Node, is_call_expression, is_identifier, is_parenthesized_expression,
    is_property_access_expression,
};
use tsrs_core::P;

use crate::imports::ImportedSymbolsTracker;
use crate::reflection::{ClassMemberAccessLevel, ReflectionHost};

/// Descriptor for an Angular initializer-based API function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InitializerApiFunction {
    /// Module name from which the initializer function is imported (`"@angular/core"` or
    /// `"@angular/core/rxjs-interop"`).
    pub owning_module: &'static str,
    /// Exported symbol name of the initializer function.
    pub function_name: &'static str,
    /// Class member access levels compatible with this API.
    pub allowed_access_levels: &'static [ClassMemberAccessLevel],
}

/// Metadata describing a recognized Angular initializer API invocation (`input()`,
/// `input.required()`, `core.viewChild()`, etc.).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InitializerFunctionMetadata {
    pub api: InitializerApiFunction,
    pub call: P<Node>,
    pub is_required: bool,
}

const INPUT_MODEL_ACCESS_LEVELS: &[ClassMemberAccessLevel] = &[
    ClassMemberAccessLevel::PublicWritable,
    ClassMemberAccessLevel::PublicReadonly,
    ClassMemberAccessLevel::Protected,
];

const OUTPUT_ACCESS_LEVELS: &[ClassMemberAccessLevel] = &[
    ClassMemberAccessLevel::PublicWritable,
    ClassMemberAccessLevel::PublicReadonly,
    ClassMemberAccessLevel::Protected,
];

const QUERY_ACCESS_LEVELS: &[ClassMemberAccessLevel] = &[
    ClassMemberAccessLevel::PublicWritable,
    ClassMemberAccessLevel::PublicReadonly,
    ClassMemberAccessLevel::Protected,
    ClassMemberAccessLevel::Private,
];

/// `input` / `input.required` initializer API descriptor.
pub const INPUT_INITIALIZER_FN: InitializerApiFunction = InitializerApiFunction {
    owning_module: "@angular/core",
    function_name: "input",
    allowed_access_levels: INPUT_MODEL_ACCESS_LEVELS,
};

/// `model` / `model.required` initializer API descriptor.
pub const MODEL_INITIALIZER_FN: InitializerApiFunction = InitializerApiFunction {
    owning_module: "@angular/core",
    function_name: "model",
    allowed_access_levels: INPUT_MODEL_ACCESS_LEVELS,
};

/// `output` and `outputFromObservable` initializer API descriptors.
pub const OUTPUT_INITIALIZER_FNS: &[InitializerApiFunction] = &[
    InitializerApiFunction {
        owning_module: "@angular/core",
        function_name: "output",
        allowed_access_levels: OUTPUT_ACCESS_LEVELS,
    },
    InitializerApiFunction {
        owning_module: "@angular/core/rxjs-interop",
        function_name: "outputFromObservable",
        allowed_access_levels: OUTPUT_ACCESS_LEVELS,
    },
];

/// `viewChild`, `viewChildren`, `contentChild`, and `contentChildren` initializer API descriptors.
pub const QUERY_INITIALIZER_FNS: &[InitializerApiFunction] = &[
    InitializerApiFunction {
        owning_module: "@angular/core",
        function_name: "viewChild",
        allowed_access_levels: QUERY_ACCESS_LEVELS,
    },
    InitializerApiFunction {
        owning_module: "@angular/core",
        function_name: "viewChildren",
        allowed_access_levels: QUERY_ACCESS_LEVELS,
    },
    InitializerApiFunction {
        owning_module: "@angular/core",
        function_name: "contentChild",
        allowed_access_levels: QUERY_ACCESS_LEVELS,
    },
    InitializerApiFunction {
        owning_module: "@angular/core",
        function_name: "contentChildren",
        allowed_access_levels: QUERY_ACCESS_LEVELS,
    },
];

/// All Angular initializer APIs checked by `InitializerApiUsageRule`.
pub const ALL_INITIALIZER_FNS: &[InitializerApiFunction] = &[
    INPUT_INITIALIZER_FN,
    MODEL_INITIALIZER_FN,
    OUTPUT_INITIALIZER_FNS[0],
    OUTPUT_INITIALIZER_FNS[1],
    QUERY_INITIALIZER_FNS[0],
    QUERY_INITIALIZER_FNS[1],
    QUERY_INITIALIZER_FNS[2],
    QUERY_INITIALIZER_FNS[3],
];

/// Initializer APIs supporting `.required(...)`, checked by
/// `ForbiddenRequiredInitializerInvocationRule`.
pub const REQUIRED_INITIALIZER_FNS: &[InitializerApiFunction] = &[
    INPUT_INITIALIZER_FN,
    MODEL_INITIALIZER_FN,
    QUERY_INITIALIZER_FNS[0],
    QUERY_INITIALIZER_FNS[1],
    QUERY_INITIALIZER_FNS[2],
    QUERY_INITIALIZER_FNS[3],
];

struct StaticInitializerData {
    api: InitializerApiFunction,
    api_reference: P<Node>,
    is_required: bool,
}

/// Attempts to identify an Angular initializer function call (`fn(...)`, `fn.required(...)`,
/// `ns.fn(...)`, or `ns.fn.required(...)`), first filtering syntactically via `import_tracker` and
/// then verifying via `reflector.get_import_of_identifier` to account for local shadowing.
///
/// Mirrors `tryParseInitializerApi` in `initializer_functions.ts`.
pub fn try_parse_initializer_api(
    functions: &[InitializerApiFunction],
    mut expression: P<Node>,
    reflector: &dyn ReflectionHost,
    import_tracker: &ImportedSymbolsTracker,
) -> Option<InitializerFunctionMetadata> {
    while expression.kind() == Kind::AsExpression || is_parenthesized_expression(expression) {
        expression = expression.expression()?;
    }

    if !is_call_expression(expression) {
        return None;
    }

    let static_result = parse_top_level_call(expression, functions, import_tracker)
        .or_else(|| parse_top_level_required_call(expression, functions, import_tracker))
        .or_else(|| parse_top_level_call_from_namespace(expression, functions, import_tracker))?;

    let resolved_import = reflector.get_import_of_identifier(static_result.api_reference)?;
    if resolved_import.name != static_result.api.function_name
        || resolved_import.from != static_result.api.owning_module
    {
        return None;
    }

    Some(InitializerFunctionMetadata {
        api: static_result.api,
        call: expression,
        is_required: static_result.is_required,
    })
}

fn parse_top_level_call(
    call: P<Node>,
    functions: &[InitializerApiFunction],
    import_tracker: &ImportedSymbolsTracker,
) -> Option<StaticInitializerData> {
    let callee = call.as_call_expression().expression();
    if !is_identifier(callee) {
        return None;
    }
    let matching_api = functions.iter().copied().find(|fn_meta| {
        import_tracker.is_potential_reference_to_named_import(
            callee,
            fn_meta.function_name,
            fn_meta.owning_module,
        )
    })?;
    Some(StaticInitializerData {
        api: matching_api,
        api_reference: callee,
        is_required: false,
    })
}

fn parse_top_level_required_call(
    call: P<Node>,
    functions: &[InitializerApiFunction],
    import_tracker: &ImportedSymbolsTracker,
) -> Option<StaticInitializerData> {
    let callee = call.as_call_expression().expression();
    if !is_property_access_expression(callee) {
        return None;
    }
    let pa = callee.as_property_access_expression();
    if !is_identifier(pa.expression()) || pa.name().text() != "required" {
        return None;
    }
    let expr = pa.expression();
    let matching_api = functions.iter().copied().find(|fn_meta| {
        import_tracker.is_potential_reference_to_named_import(
            expr,
            fn_meta.function_name,
            fn_meta.owning_module,
        )
    })?;
    Some(StaticInitializerData {
        api: matching_api,
        api_reference: expr,
        is_required: true,
    })
}

fn parse_top_level_call_from_namespace(
    call: P<Node>,
    functions: &[InitializerApiFunction],
    import_tracker: &ImportedSymbolsTracker,
) -> Option<StaticInitializerData> {
    let callee = call.as_call_expression().expression();
    if !is_property_access_expression(callee) {
        return None;
    }
    let pa = callee.as_property_access_expression();

    // `ns.input()`
    if is_identifier(pa.expression()) && is_identifier(pa.name()) {
        let namespace_ref = pa.expression();
        let api_reference = pa.name();
        let matching_api = functions.iter().copied().find(|fn_meta| {
            api_reference.text() == fn_meta.function_name
                && import_tracker
                    .is_potential_reference_to_namespace_import(namespace_ref, fn_meta.owning_module)
        })?;
        return Some(StaticInitializerData {
            api: matching_api,
            api_reference,
            is_required: false,
        });
    }

    // `ns.input.required()`
    if is_property_access_expression(pa.expression()) && pa.name().text() == "required" {
        let inner_pa = pa.expression().as_property_access_expression();
        if is_identifier(inner_pa.expression()) && is_identifier(inner_pa.name()) {
            let namespace_ref = inner_pa.expression();
            let api_reference = inner_pa.name();
            let matching_api = functions.iter().copied().find(|fn_meta| {
                api_reference.text() == fn_meta.function_name
                    && import_tracker.is_potential_reference_to_namespace_import(
                        namespace_ref,
                        fn_meta.owning_module,
                    )
            })?;
            return Some(StaticInitializerData {
                api: matching_api,
                api_reference,
                is_required: true,
            });
        }
    }

    None
}

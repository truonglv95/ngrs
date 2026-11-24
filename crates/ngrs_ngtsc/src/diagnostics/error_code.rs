//! Angular compiler diagnostic error codes and formatting utilities.
//!
//! Port of:
//! - `@angular/compiler-cli/src/ngtsc/diagnostics/src/error_code.ts`
//! - `@angular/compiler-cli/src/ngtsc/diagnostics/src/error_details_base_url.ts`
//! - `@angular/compiler-cli/src/ngtsc/diagnostics/src/util.ts`

use std::fmt;

use ngrs_compiler::util::Version;

/// Default Angular version placeholder matching `@angular/compiler`.
pub const COMPILER_VERSION_PLACEHOLDER: &str = "0.0.0-PLACEHOLDER";

/// Base URL for Angular documentation pages (pre-release/placeholder default).
pub const DOC_PAGE_BASE_URL: &str = "https://next.angular.dev";

/// Base URL for Angular error detail pages (pre-release/placeholder default).
pub const ERROR_DETAILS_PAGE_BASE_URL: &str = "https://next.angular.dev/errors";

/// Prefix marker prepended to Angular diagnostic codes (`-99XXXX`) so TypeScript's `TS-99XXXX`
/// formatting can be rewritten to `NGXXXX`.
const ERROR_CODE_MARKER: i64 = 99;
const ERROR_CODE_MARKER_DIGITS: u32 = 2;

/// Computes the documentation base URL for a specific [`Version`].
pub fn doc_page_base_url_for_version(version: &Version) -> String {
    let full = version.full.as_str();
    let is_pre_release = full.contains("-next")
        || full.contains("-rc")
        || full == COMPILER_VERSION_PLACEHOLDER;
    if is_pre_release {
        "https://next.angular.dev".to_owned()
    } else {
        format!("https://v{}.angular.dev", version.major)
    }
}

/// Computes the error details base URL for a specific [`Version`].
pub fn error_details_page_base_url_for_version(version: &Version) -> String {
    format!("{}/errors", doc_page_base_url_for_version(version))
}

macro_rules! define_error_codes {
    (
        $(
            $(#[doc = $doc:literal])*
            $variant:ident = ($code:literal, guide: $has_guide:literal),
        )+
    ) => {
        /// Angular compiler diagnostic error codes (`@angular/compiler-cli` `ErrorCode`).
        ///
        /// Discriminants hold the positive numeric wire code (`u32`). Use [`ErrorCode::has_guide`]
        /// or [`ErrorCode::raw_value`] to inspect whether an error code has an associated guide page
        /// on `angular.dev/errors` (represented as negative values in TypeScript's `ErrorCode`).
        #[repr(u32)]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum ErrorCode {
            $(
                $(#[doc = $doc])*
                $variant = $code,
            )+
        }

        impl ErrorCode {
            /// All defined [`ErrorCode`] variants in declaration order.
            pub const ALL: &'static [ErrorCode] = &[
                $(ErrorCode::$variant,)+
            ];

            /// Positive numeric code (`u32`), e.g. `1001` for `NG1001`.
            #[inline]
            pub const fn code(self) -> u32 {
                self as u32
            }

            /// Whether this error code has a detailed guide page on `angular.dev/errors`.
            #[inline]
            pub const fn has_guide(self) -> bool {
                match self {
                    $(ErrorCode::$variant => $has_guide,)+
                }
            }

            /// Signed TypeScript enum value (negative when [`ErrorCode::has_guide`] is `true`).
            #[inline]
            pub const fn raw_value(self) -> i32 {
                let code = self as u32 as i32;
                if self.has_guide() {
                    -code
                } else {
                    code
                }
            }

            /// Looks up an [`ErrorCode`] from its positive numeric code (e.g. `1001` or `8008`).
            pub const fn from_code(code: u32) -> Option<Self> {
                match code {
                    $($code => Some(ErrorCode::$variant),)+
                    _ => None,
                }
            }

            /// Looks up an [`ErrorCode`] from its signed TypeScript enum value (e.g. `-1001` or `1002`).
            pub const fn from_raw_value(raw: i32) -> Option<Self> {
                let Some(err) = Self::from_code(raw.unsigned_abs()) else {
                    return None;
                };
                if err.raw_value() == raw {
                    Some(err)
                } else {
                    None
                }
            }
        }
    };
}

define_error_codes! {
    DecoratorArgNotLiteral = (1001, guide: true),
    DecoratorArityWrong = (1002, guide: false),
    DecoratorNotCalled = (1003, guide: false),
    DecoratorUnexpected = (1005, guide: false),

    /// Indicates that there are incompatible decorators on a type or a class field.
    DecoratorCollision = (1006, guide: false),

    ValueHasWrongType = (1010, guide: false),
    ValueNotLiteral = (1011, guide: false),
    DuplicateDecoratedProperties = (1012, guide: false),

    /// Raised when an initializer API is annotated with an unexpected decorator.
    InitializerApiWithDisallowedDecorator = (1050, guide: false),

    /// Raised when an initializer API feature (like signal inputs) is also declared in class decorator metadata.
    InitializerApiDecoratorMetadataCollision = (1051, guide: false),

    /// Raised whenever an initializer API does not support the `.required` function.
    InitializerApiNoRequiredFunction = (1052, guide: false),

    /// Raised whenever an initializer API is used on a class member with disallowed visibility.
    InitializerApiDisallowedMemberVisibility = (1053, guide: false),

    /// Raised whenever there are duplicate binding property names for outputs, inputs & models.
    DuplicateBindingName = (1054, guide: false),

    /// An Angular feature, like inputs, outputs or queries, is incorrectly declared on a static member.
    IncorrectlyDeclaredOnStaticMember = (1100, guide: false),

    ComponentMissingTemplate = (2001, guide: false),
    PipeMissingName = (2002, guide: false),
    ParamMissingToken = (2003, guide: true),
    DirectiveMissingSelector = (2004, guide: false),

    /// Raised when an undecorated class is passed in as a provider to a module or a directive.
    UndecoratedProvider = (2005, guide: false),

    /// Raised when a Directive inherits its constructor from a base class without an Angular decorator.
    DirectiveInheritsUndecoratedCtor = (2006, guide: false),

    /// Raised when an undecorated class that is using Angular features has been discovered.
    UndecoratedClassUsingAngularFeatures = (2007, guide: false),

    /// Raised when a component cannot resolve an external resource, such as a template or a style sheet.
    ComponentResourceNotFound = (2008, guide: false),

    /// Raised when a component uses `ShadowDom` view encapsulation, but its selector is invalid.
    ComponentInvalidShadowDomSelector = (2009, guide: true),

    /// Raised when a component has `imports` but is not marked as `standalone: true`.
    ComponentNotStandalone = (2010, guide: false),

    /// Raised when a type in the `imports` of a component is a directive or pipe, but is not standalone.
    ComponentImportNotStandalone = (2011, guide: false),

    /// Raised when a type in the `imports` of a component is not a directive, pipe, or `NgModule`.
    ComponentUnknownImport = (2012, guide: false),

    /// Raised when the compiler wasn't able to resolve the metadata of a host directive.
    HostDirectiveInvalid = (2013, guide: false),

    /// Raised when a host directive isn't standalone.
    HostDirectiveNotStandalone = (2014, guide: false),

    /// Raised when a host directive is a component.
    HostDirectiveComponent = (2015, guide: false),

    /// Raised when a type with Angular decorator inherits an incompatible constructor.
    InjectableInheritsInvalidConstructor = (2016, guide: false),

    /// Raised when a host tries to alias a host directive binding that does not exist.
    HostDirectiveUndefinedBinding = (2017, guide: false),

    /// Raised when a host tries to alias a host directive binding to a pre-existing public name.
    HostDirectiveConflictingAlias = (2018, guide: false),

    /// Raised when a host directive definition doesn't expose a required binding.
    HostDirectiveMissingRequiredBinding = (2019, guide: false),

    /// Raised when an input has both a `transform` function and `ngAcceptInputType_` member.
    ConflictingInputTransform = (2020, guide: false),

    /// Raised when a component has both `styleUrls` and `styleUrl`.
    ComponentInvalidStyleUrls = (2021, guide: false),

    /// Raised when a type in `deferredImports` is not a component, directive or pipe.
    ComponentUnknownDeferredImport = (2022, guide: false),

    /// Raised when a `standalone: false` component is declared while `strictStandalone` is set.
    NonStandaloneNotAllowed = (2023, guide: false),

    /// A component is using both `animations` and `animate.enter` or `animate.leave`.
    ComponentAnimationsConflict = (2027, guide: false),

    /// Raised when an `@Service` class is using constructor dependency injection.
    ServiceConstructorDi = (2028, guide: false),

    SymbolNotExported = (3001, guide: false),

    /// Raised when a relationship between directives and/or pipes would cause an unhandled cyclic import.
    ImportCycleDetected = (3003, guide: true),

    /// Raised when the compiler is unable to generate an import statement for a reference.
    ImportGenerationFailure = (3004, guide: false),

    ConfigFlatModuleNoIndex = (4001, guide: false),
    ConfigStrictTemplatesImpliesFullTemplateTypecheck = (4002, guide: false),
    ConfigExtendedDiagnosticsImpliesStrictTemplates = (4003, guide: false),
    ConfigExtendedDiagnosticsUnknownCategoryLabel = (4004, guide: false),
    ConfigExtendedDiagnosticsUnknownCheck = (4005, guide: false),
    ConfigEmitDeclarationOnlyUnsupported = (4006, guide: false),

    /// Raised when a host expression has a parse error.
    HostBindingParseError = (5001, guide: false),

    /// Raised when the compiler cannot parse a component's template.
    TemplateParseError = (5002, guide: false),

    /// Raised when an `NgModule` contains an invalid reference in `declarations`.
    NgModuleInvalidDeclaration = (6001, guide: false),

    /// Raised when an `NgModule` contains an invalid type in `imports`.
    NgModuleInvalidImport = (6002, guide: false),

    /// Raised when an `NgModule` contains an invalid type in `exports`.
    NgModuleInvalidExport = (6003, guide: false),

    /// Raised when an `NgModule` contains a type in `exports` which is neither declared nor imported.
    NgModuleInvalidReexport = (6004, guide: false),

    /// Raised when a `ModuleWithProviders` with a missing generic type argument is passed into an `NgModule`.
    NgModuleModuleWithProvidersMissingGeneric = (6005, guide: false),

    /// Raised when an `NgModule` exports multiple directives/pipes of the same name.
    NgModuleReexportNameCollision = (6006, guide: false),

    /// Raised when a directive/pipe is part of the declarations of two or more `NgModules`.
    NgModuleDeclarationNotUnique = (6007, guide: false),

    /// Raised when a standalone directive/pipe is part of the declarations of an `NgModule`.
    NgModuleDeclarationIsStandalone = (6008, guide: false),

    /// Raised when a standalone component is part of the bootstrap list of an `NgModule`.
    NgModuleBootstrapIsStandalone = (6009, guide: false),

    /// Indicates that an `NgModule` is declared with `id: module.id`.
    WarnNgModuleIdUnnecessary = (6100, guide: true),

    /// An element name failed validation against the DOM schema.
    SchemaInvalidElement = (8001, guide: true),

    /// An element's attribute name failed validation against the DOM schema.
    SchemaInvalidAttribute = (8002, guide: true),

    /// No matching directive was found for a `#ref="target"` expression.
    MissingReferenceTarget = (8003, guide: true),

    /// No matching pipe was found for a pipe expression.
    MissingPipe = (8004, guide: false),

    /// The left-hand side of an assignment expression was a read-only template variable.
    WriteToReadOnlyVariable = (8005, guide: false),

    /// A template variable was declared twice.
    DuplicateVariableDeclaration = (8006, guide: false),

    /// A two-way binding in a template binds input and output to different targets.
    SplitTwoWayBinding = (8007, guide: false),

    /// A directive usage isn't binding to one or more required inputs.
    MissingRequiredInputs = (8008, guide: false),

    /// The tracking expression of a `@for` loop block is accessing an unavailable variable.
    IllegalForLoopTrackAccess = (8009, guide: false),

    /// The trigger of a `@defer` block cannot access its trigger element.
    InaccessibleDeferredTriggerElement = (8010, guide: false),

    /// A control flow node is projected at the root of a component and prevents content projection.
    ControlFlowPreventingContentProjection = (8011, guide: true),

    /// A pipe imported via `@Component.deferredImports` is used eagerly outside `@defer`.
    DeferredPipeUsedEagerly = (8012, guide: false),

    /// A directive/component imported via `@Component.deferredImports` is used eagerly outside `@defer`.
    DeferredDirectiveUsedEagerly = (8013, guide: false),

    /// A dependency imported via `@Component.deferredImports` is also in `@Component.imports`.
    DeferredDependencyImportedEagerly = (8014, guide: false),

    /// An expression is trying to write to an `@let` declaration.
    IllegalLetWrite = (8015, guide: false),

    /// An expression is trying to read an `@let` before it has been defined.
    LetUsedBeforeDefinition = (8016, guide: false),

    /// A `@let` declaration conflicts with another symbol in the same scope.
    ConflictingLetDeclaration = (8017, guide: false),

    /// An `@defer` block with an implicit trigger does not have a placeholder.
    DeferImplicitTriggerMissingPlaceholder = (8019, guide: false),

    /// The `@placeholder` for an implicit `@defer` trigger is not set up correctly.
    DeferImplicitTriggerInvalidPlaceholder = (8020, guide: false),

    /// Raised when an `@defer` block defines unreachable or redundant triggers.
    DeferTriggerMisconfiguration = (8021, guide: false),

    /// Raised when the user has an unsupported binding on a `FormField` directive.
    FormFieldUnsupportedBinding = (8022, guide: true),

    /// Raised when multiple components in the compilation scope match an element in a template.
    MultipleMatchingComponents = (8023, guide: true),

    /// Raised when a host directive input/output is exposed multiple times under the same name.
    ConflictingHostDirectiveBinding = (8024, guide: true),

    /// Raised when a foreign component node has an unsupported Angular binding.
    ForeignComponentUnsupportedBinding = (8025, guide: false),

    /// Raised when a `@content` block is not used as a direct child of a foreign component.
    InvalidContentPlacement = (8026, guide: false),

    /// Raised when a `@content` block is named `children` unnecessarily.
    ForeignComponentContentUnnecessaryForChildren = (8027, guide: false),

    /// Raised when multiple `@content` blocks with the same name are defined for a foreign component.
    ConflictingContentDeclaration = (8028, guide: false),

    /// Raised when a `@content` block name conflicts with an input binding on the parent foreign component.
    ConflictingContentAndProperty = (8029, guide: false),

    /// An event binding on an element with matched directives refers to an unclaimed event.
    UnclaimedEventBinding = (8030, guide: false),

    /// A two-way binding in a template has incorrect syntax `([foo])="bar"`.
    InvalidBananaInBox = (8101, guide: false),

    /// The left side of a nullish coalescing operation is not nullable.
    NullishCoalescingNotNullable = (8102, guide: false),

    /// A known control flow directive (e.g. `*ngIf`) is used without importing `CommonModule`.
    MissingControlFlowDirective = (8103, guide: false),

    /// A text attribute is not interpreted as a binding but likely intended to be.
    TextAttributeNotBinding = (8104, guide: false),

    /// `NgForOf` is used in a template without `let`.
    MissingNgForOfLet = (8105, guide: false),

    /// Indicates that the binding suffix is not supported.
    SuffixNotSupported = (8106, guide: false),

    /// The left side of an optional chain operation is not nullable.
    OptionalChainNotNullable = (8107, guide: false),

    /// `ngSkipHydration` should not be a dynamic binding.
    SkipHydrationNotStatic = (8108, guide: false),

    /// Signal functions should be invoked when interpolated in templates.
    InterpolatedSignalNotInvoked = (8109, guide: false),

    /// Initializer-based APIs can only be invoked from inside a property initializer.
    UnsupportedInitializerApiUsage = (8110, guide: false),

    /// A function in an event binding is not called.
    UninvokedFunctionInEventBinding = (8111, guide: false),

    /// A `@let` declaration in a template isn't used.
    UnusedLetDeclaration = (8112, guide: false),

    /// A symbol referenced in `@Component.imports` isn't used within the template.
    UnusedStandaloneImports = (8113, guide: false),

    /// An expression mixes nullish coalescing and logical and/or without parentheses.
    UnparenthesizedNullishCoalescing = (8114, guide: false),

    /// The function passed to `@for` track is not invoked.
    UninvokedTrackFunction = (8115, guide: false),

    /// A structural directive is used in a template, but the directive is not imported.
    MissingStructuralDirective = (8116, guide: false),

    /// A function in a text interpolation is not invoked.
    UninvokedFunctionInTextInterpolation = (8117, guide: false),

    /// A required initializer is invoked in a forbidden context such as a constructor.
    ForbiddenRequiredInitializerInvocation = (8118, guide: false),

    /// A numeric value is bound to a CSS property that requires a unit.
    NumericCssPropertyRequiresUnit = (8119, guide: false),

    /// Inline type check block is required, but unsupported by the current environment.
    InlineTcbRequired = (8900, guide: false),

    /// Inline type constructor is required, but unsupported by the current environment.
    InlineTypeCtorRequired = (8901, guide: false),

    /// An injectable already has a `ɵprov` property.
    InjectableDuplicateProv = (9001, guide: false),

    /// Suggests enabling `strictTemplates` for Angular language service capabilities.
    SuggestStrictTemplates = (10001, guide: false),

    /// Indicates suboptimal structural directive type inference under current config.
    SuggestSuboptimalTypeInference = (10002, guide: false),

    /// In local compilation mode a const imported from an external file cannot be statically resolved.
    LocalCompilationUnresolvedConst = (11001, guide: false),

    /// In local compilation mode an expression or syntax is unsupported.
    LocalCompilationUnsupportedExpression = (11003, guide: false),

    /// Raised when a `@defer` block is missing a `name` parameter while `deferredImports` is an object.
    DeferBlockMissingNameParameter = (11100, guide: false),

    /// Raised when a `@defer` block specifies a `name` parameter not present in `deferredImports`.
    DeferBlockUnknownNameParameter = (11101, guide: false),

    /// Raised when a `@defer` block specifies a `name` parameter while `deferredImports` is not an object.
    DeferBlockInvalidNameParameter = (11102, guide: false),
}

/// Convenience aliases matching common shorthand names across compiler phases.
#[allow(non_upper_case_globals)]
impl ErrorCode {
    /// Alias for [`ErrorCode::MissingRequiredInputs`].
    pub const MissingRequiredInput: Self = Self::MissingRequiredInputs;

    /// Alias for [`ErrorCode::ComponentImportNotStandalone`].
    pub const DirectiveNotStandalone: Self = Self::ComponentImportNotStandalone;
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.code())
    }
}

const fn decimal_digits(mut value: u32) -> u32 {
    let mut digits = 1;
    while value >= 10 {
        value /= 10;
        digits += 1;
    }
    digits
}

/// Converts an [`ErrorCode`] into the TypeScript diagnostic code (`-99XXXX`), matching Angular's
/// `ngErrorCode`.
///
/// For example:
/// - `ErrorCode::DecoratorArgNotLiteral` (`1001`) -> `-991001`
/// - `ErrorCode::SuggestStrictTemplates` (`10001`) -> `-9910001`
#[inline]
pub const fn ng_error_code(code: ErrorCode) -> i32 {
    let abs_code = code.code();
    let multiplier = 10_i64.pow(decimal_digits(abs_code));
    -((ERROR_CODE_MARKER * multiplier + abs_code as i64) as i32)
}

/// Formats an [`ErrorCode`] with the `"NG"` prefix (e.g. `"NG1001"`).
pub fn format_compiler_error_code(code: ErrorCode) -> String {
    format!("NG{}", code.code())
}

/// Extracts the positive Angular error code from a raw TypeScript diagnostic code (e.g. `-991001` -> `Some(1001)`).
pub const fn absolute_error_code_from_diagnostic_code(code: i32) -> Option<u32> {
    if code >= 0 {
        return None;
    }
    let diagnostic_code = code.unsigned_abs();
    let digits = decimal_digits(diagnostic_code);
    if digits <= ERROR_CODE_MARKER_DIGITS {
        return None;
    }
    let marker_multiplier = 10_u64.pow(digits - ERROR_CODE_MARKER_DIGITS);
    if marker_multiplier <= 1 {
        return None;
    }
    let diag_u64 = diagnostic_code as u64;
    let marker = diag_u64 / marker_multiplier;
    if marker == ERROR_CODE_MARKER as u64 {
        Some((diag_u64 % marker_multiplier) as u32)
    } else {
        None
    }
}

/// Given a raw TypeScript diagnostic code (`-99XXXX`), returns the corresponding [`ErrorCode`].
pub const fn error_code_from_diagnostic_code(code: i32) -> Option<ErrorCode> {
    let Some(abs_code) = absolute_error_code_from_diagnostic_code(code) else {
        return None;
    };
    ErrorCode::from_code(abs_code)
}

/// Given a raw TypeScript diagnostic code, returns the corresponding [`ErrorCode`] if and only if
/// it is an Angular error code that has an associated error guide on `angular.dev/errors`.
pub const fn error_code_with_guide_from_diagnostic_code(code: i32) -> Option<ErrorCode> {
    let Some(err_code) = error_code_from_diagnostic_code(code) else {
        return None;
    };
    if err_code.has_guide() {
        Some(err_code)
    } else {
        None
    }
}

/// Appends a `"Find more at <url>"` guide link to the message text of a diagnostic.
pub fn add_diagnostic_details(code: ErrorCode, message_text: &str) -> String {
    let details = format!(
        "Find more at {ERROR_DETAILS_PAGE_BASE_URL}/{}",
        format_compiler_error_code(code)
    );
    append_message_text(message_text, &details)
}

fn append_message_text(message_text: &str, text_to_append: &str) -> String {
    if message_text.is_empty() {
        return text_to_append.to_owned();
    }
    let separator = if message_text.ends_with(['.', ',', ';', '!', '?', '\n']) {
        " "
    } else {
        ". "
    };
    format!("{message_text}{separator}{text_to_append}")
}

/// Replaces ANSI-colored occurrences of `TS-99XXXX:` with `NGXXXX:`, matching Angular's
/// `replaceTsWithNgInErrors` (`(\u001b\[\d+m ?)TS-99(\d+: ?\u001b\[\d+m)` -> `$1NG$2`).
pub fn replace_ts_with_ng_in_errors(errors: &str) -> String {
    let bytes = errors.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut last_copied = 0usize;
    let mut i = 0usize;

    while i < len {
        if bytes[i] == 0x1b
            && let Some((prefix_end, ts_start, digits_start, match_end)) =
                match_ansi_ts_error_code(bytes, i)
        {
            out.push_str(&errors[last_copied..prefix_end]);
            debug_assert_eq!(&errors[prefix_end..digits_start], "TS-99");
            let _ = ts_start;
            out.push_str("NG");
            out.push_str(&errors[digits_start..match_end]);
            i = match_end;
            last_copied = match_end;
            continue;
        }
        i += 1;
    }

    if last_copied == 0 {
        return errors.to_owned();
    }
    out.push_str(&errors[last_copied..]);
    out
}

/// Matches `(\x1b\[\d+m ?)TS-99(\d+: ?\x1b\[\d+m)` starting at `start`.
/// Returns `(prefix_end, ts_start, digits_start, match_end)`.
fn match_ansi_ts_error_code(bytes: &[u8], start: usize) -> Option<(usize, usize, usize, usize)> {
    let after_esc1 = match_ansi_sgr(bytes, start)?;
    let prefix_end = if bytes.get(after_esc1) == Some(&b' ') {
        after_esc1 + 1
    } else {
        after_esc1
    };
    if !bytes[prefix_end..].starts_with(b"TS-99") {
        return None;
    }
    let digits_start = prefix_end + 5;
    let mut p = digits_start;
    while p < bytes.len() && bytes[p].is_ascii_digit() {
        p += 1;
    }
    if p == digits_start || bytes.get(p) != Some(&b':') {
        return None;
    }
    p += 1; // ':'
    if bytes.get(p) == Some(&b' ') {
        p += 1;
    }
    let match_end = match_ansi_sgr(bytes, p)?;
    Some((prefix_end, prefix_end, digits_start, match_end))
}

/// Matches `\x1b\[\d+m` at `pos`, returning the byte index immediately following `'m'`.
fn match_ansi_sgr(bytes: &[u8], pos: usize) -> Option<usize> {
    if bytes.get(pos) != Some(&0x1b) || bytes.get(pos + 1) != Some(&b'[') {
        return None;
    }
    let digits_start = pos + 2;
    let mut p = digits_start;
    while p < bytes.len() && bytes[p].is_ascii_digit() {
        p += 1;
    }
    if p == digits_start || bytes.get(p) != Some(&b'm') {
        return None;
    }
    Some(p + 1)
}

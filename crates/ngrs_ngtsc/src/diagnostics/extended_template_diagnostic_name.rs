//! Extended template diagnostic names for configuration and reporting.
//!
//! Port of `@angular/compiler-cli/src/ngtsc/diagnostics/src/extended_template_diagnostic_name.ts`.

use std::fmt;
use std::str::FromStr;

use super::error_code::ErrorCode;

/// Enum holding the user-facing configuration name of each extended template diagnostic.
///
/// Reference: `packages/compiler-cli/src/ngtsc/diagnostics/src/extended_template_diagnostic_name.ts`
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ExtendedTemplateDiagnosticName {
    InvalidBananaInBox,
    NullishCoalescingNotNullable,
    OptionalChainNotNullable,
    MissingControlFlowDirective,
    MissingStructuralDirective,
    TextAttributeNotBinding,
    UninvokedFunctionInEventBinding,
    MissingNgForOfLet,
    SuffixNotSupported,
    SkipHydrationNotStatic,
    InterpolatedSignalNotInvoked,
    ControlFlowPreventingContentProjection,
    UnusedLetDeclaration,
    UninvokedTrackFunction,
    UnusedStandaloneImports,
    UnparenthesizedNullishCoalescing,
    UninvokedFunctionInTextInterpolation,
    DeferTriggerMisconfiguration,
    NumericCssPropertyRequiresUnit,
}

impl ExtendedTemplateDiagnosticName {
    /// All extended template diagnostic names in declaration order.
    pub const ALL: &'static [Self] = &[
        Self::InvalidBananaInBox,
        Self::NullishCoalescingNotNullable,
        Self::OptionalChainNotNullable,
        Self::MissingControlFlowDirective,
        Self::MissingStructuralDirective,
        Self::TextAttributeNotBinding,
        Self::UninvokedFunctionInEventBinding,
        Self::MissingNgForOfLet,
        Self::SuffixNotSupported,
        Self::SkipHydrationNotStatic,
        Self::InterpolatedSignalNotInvoked,
        Self::ControlFlowPreventingContentProjection,
        Self::UnusedLetDeclaration,
        Self::UninvokedTrackFunction,
        Self::UnusedStandaloneImports,
        Self::UnparenthesizedNullishCoalescing,
        Self::UninvokedFunctionInTextInterpolation,
        Self::DeferTriggerMisconfiguration,
        Self::NumericCssPropertyRequiresUnit,
    ];

    /// Returns the camelCase configuration string used in `angularCompilerOptions.extendedDiagnostics`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidBananaInBox => "invalidBananaInBox",
            Self::NullishCoalescingNotNullable => "nullishCoalescingNotNullable",
            Self::OptionalChainNotNullable => "optionalChainNotNullable",
            Self::MissingControlFlowDirective => "missingControlFlowDirective",
            Self::MissingStructuralDirective => "missingStructuralDirective",
            Self::TextAttributeNotBinding => "textAttributeNotBinding",
            Self::UninvokedFunctionInEventBinding => "uninvokedFunctionInEventBinding",
            Self::MissingNgForOfLet => "missingNgForOfLet",
            Self::SuffixNotSupported => "suffixNotSupported",
            Self::SkipHydrationNotStatic => "skipHydrationNotStatic",
            Self::InterpolatedSignalNotInvoked => "interpolatedSignalNotInvoked",
            Self::ControlFlowPreventingContentProjection => {
                "controlFlowPreventingContentProjection"
            }
            Self::UnusedLetDeclaration => "unusedLetDeclaration",
            Self::UninvokedTrackFunction => "uninvokedTrackFunction",
            Self::UnusedStandaloneImports => "unusedStandaloneImports",
            Self::UnparenthesizedNullishCoalescing => "unparenthesizedNullishCoalescing",
            Self::UninvokedFunctionInTextInterpolation => "uninvokedFunctionInTextInterpolation",
            Self::DeferTriggerMisconfiguration => "deferTriggerMisconfiguration",
            Self::NumericCssPropertyRequiresUnit => "numericCssPropertyRequiresUnit",
        }
    }

    /// Parses an [`ExtendedTemplateDiagnosticName`] from its configuration string.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "invalidBananaInBox" => Some(Self::InvalidBananaInBox),
            "nullishCoalescingNotNullable" => Some(Self::NullishCoalescingNotNullable),
            "optionalChainNotNullable" => Some(Self::OptionalChainNotNullable),
            "missingControlFlowDirective" => Some(Self::MissingControlFlowDirective),
            "missingStructuralDirective" => Some(Self::MissingStructuralDirective),
            "textAttributeNotBinding" => Some(Self::TextAttributeNotBinding),
            "uninvokedFunctionInEventBinding" => Some(Self::UninvokedFunctionInEventBinding),
            "missingNgForOfLet" => Some(Self::MissingNgForOfLet),
            "suffixNotSupported" => Some(Self::SuffixNotSupported),
            "skipHydrationNotStatic" => Some(Self::SkipHydrationNotStatic),
            "interpolatedSignalNotInvoked" => Some(Self::InterpolatedSignalNotInvoked),
            "controlFlowPreventingContentProjection" => {
                Some(Self::ControlFlowPreventingContentProjection)
            }
            "unusedLetDeclaration" => Some(Self::UnusedLetDeclaration),
            "uninvokedTrackFunction" => Some(Self::UninvokedTrackFunction),
            "unusedStandaloneImports" => Some(Self::UnusedStandaloneImports),
            "unparenthesizedNullishCoalescing" => Some(Self::UnparenthesizedNullishCoalescing),
            "uninvokedFunctionInTextInterpolation" => {
                Some(Self::UninvokedFunctionInTextInterpolation)
            }
            "deferTriggerMisconfiguration" => Some(Self::DeferTriggerMisconfiguration),
            "numericCssPropertyRequiresUnit" => Some(Self::NumericCssPropertyRequiresUnit),
            _ => None,
        }
    }

    /// Returns the corresponding [`ErrorCode`] for this extended template diagnostic.
    pub const fn error_code(self) -> ErrorCode {
        match self {
            Self::InvalidBananaInBox => ErrorCode::InvalidBananaInBox,
            Self::NullishCoalescingNotNullable => ErrorCode::NullishCoalescingNotNullable,
            Self::OptionalChainNotNullable => ErrorCode::OptionalChainNotNullable,
            Self::MissingControlFlowDirective => ErrorCode::MissingControlFlowDirective,
            Self::MissingStructuralDirective => ErrorCode::MissingStructuralDirective,
            Self::TextAttributeNotBinding => ErrorCode::TextAttributeNotBinding,
            Self::UninvokedFunctionInEventBinding => ErrorCode::UninvokedFunctionInEventBinding,
            Self::MissingNgForOfLet => ErrorCode::MissingNgForOfLet,
            Self::SuffixNotSupported => ErrorCode::SuffixNotSupported,
            Self::SkipHydrationNotStatic => ErrorCode::SkipHydrationNotStatic,
            Self::InterpolatedSignalNotInvoked => ErrorCode::InterpolatedSignalNotInvoked,
            Self::ControlFlowPreventingContentProjection => {
                ErrorCode::ControlFlowPreventingContentProjection
            }
            Self::UnusedLetDeclaration => ErrorCode::UnusedLetDeclaration,
            Self::UninvokedTrackFunction => ErrorCode::UninvokedTrackFunction,
            Self::UnusedStandaloneImports => ErrorCode::UnusedStandaloneImports,
            Self::UnparenthesizedNullishCoalescing => ErrorCode::UnparenthesizedNullishCoalescing,
            Self::UninvokedFunctionInTextInterpolation => {
                ErrorCode::UninvokedFunctionInTextInterpolation
            }
            Self::DeferTriggerMisconfiguration => ErrorCode::DeferTriggerMisconfiguration,
            Self::NumericCssPropertyRequiresUnit => ErrorCode::NumericCssPropertyRequiresUnit,
        }
    }

    /// Looks up the [`ExtendedTemplateDiagnosticName`] corresponding to an [`ErrorCode`], if any.
    pub const fn from_error_code(code: ErrorCode) -> Option<Self> {
        match code {
            ErrorCode::InvalidBananaInBox => Some(Self::InvalidBananaInBox),
            ErrorCode::NullishCoalescingNotNullable => Some(Self::NullishCoalescingNotNullable),
            ErrorCode::OptionalChainNotNullable => Some(Self::OptionalChainNotNullable),
            ErrorCode::MissingControlFlowDirective => Some(Self::MissingControlFlowDirective),
            ErrorCode::MissingStructuralDirective => Some(Self::MissingStructuralDirective),
            ErrorCode::TextAttributeNotBinding => Some(Self::TextAttributeNotBinding),
            ErrorCode::UninvokedFunctionInEventBinding => {
                Some(Self::UninvokedFunctionInEventBinding)
            }
            ErrorCode::MissingNgForOfLet => Some(Self::MissingNgForOfLet),
            ErrorCode::SuffixNotSupported => Some(Self::SuffixNotSupported),
            ErrorCode::SkipHydrationNotStatic => Some(Self::SkipHydrationNotStatic),
            ErrorCode::InterpolatedSignalNotInvoked => Some(Self::InterpolatedSignalNotInvoked),
            ErrorCode::ControlFlowPreventingContentProjection => {
                Some(Self::ControlFlowPreventingContentProjection)
            }
            ErrorCode::UnusedLetDeclaration => Some(Self::UnusedLetDeclaration),
            ErrorCode::UninvokedTrackFunction => Some(Self::UninvokedTrackFunction),
            ErrorCode::UnusedStandaloneImports => Some(Self::UnusedStandaloneImports),
            ErrorCode::UnparenthesizedNullishCoalescing => {
                Some(Self::UnparenthesizedNullishCoalescing)
            }
            ErrorCode::UninvokedFunctionInTextInterpolation => {
                Some(Self::UninvokedFunctionInTextInterpolation)
            }
            ErrorCode::DeferTriggerMisconfiguration => Some(Self::DeferTriggerMisconfiguration),
            ErrorCode::NumericCssPropertyRequiresUnit => {
                Some(Self::NumericCssPropertyRequiresUnit)
            }
            _ => None,
        }
    }
}

impl AsRef<str> for ExtendedTemplateDiagnosticName {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for ExtendedTemplateDiagnosticName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Error returned when parsing an unknown extended template diagnostic name.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("Unknown extended template diagnostic name: `{0}`")]
pub struct UnknownExtendedTemplateDiagnosticError(pub String);

impl FromStr for ExtendedTemplateDiagnosticName {
    type Err = UnknownExtendedTemplateDiagnosticError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s).ok_or_else(|| UnknownExtendedTemplateDiagnosticError(s.to_owned()))
    }
}

impl TryFrom<&str> for ExtendedTemplateDiagnosticName {
    type Error = UnknownExtendedTemplateDiagnosticError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::from_str(value)
    }
}

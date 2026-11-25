//! Shared utilities for partial linkers (`wrap_reference`, `parse_enum`, `get_dependency`,
//! `extract_forward_ref`, `get_default_standalone_value`, `SemVer`, `SemVerRange`).
//!
//! 1:1 port of `@angular/compiler-cli/linker/src/file_linker/partial_linkers/util.ts`.

use std::cmp::Ordering;
use std::fmt;

use ngrs_compiler::core::{ChangeDetectionStrategy, ViewEncapsulation};
use ngrs_compiler::output::output_ast::{Expression, literal};
use ngrs_compiler::render3::r3_factory::{FactoryTarget, R3DependencyMetadata};
use ngrs_compiler::render3::util::{
    ForwardRefHandling, MaybeForwardRefExpression, R3Reference,
    create_may_be_forward_ref_expression,
};
use tsrs_ast::Node;
use tsrs_core::P;

use super::super::super::ast::{AstObject, AstValue};
use super::super::super::fatal_linker_error::FatalLinkerError;

/// Local unstamped Angular version placeholder (`'0.0.0-PLACEHOLDER'`).
///
/// Mirrors `PLACEHOLDER_VERSION` in
/// `@angular/compiler-cli/linker/src/file_linker/partial_linkers/util.ts`.
pub const PLACEHOLDER_VERSION: &str = "0.0.0-PLACEHOLDER";

/// Current Angular compiler release line mirrored from `_submodules/angular/package.json`
/// (`22.4.0-next.0`).
pub const CURRENT_COMPILER_VERSION: &str = "22.4.0-next.0";

/// Wraps an opaque `Expression` (typically `Expression::WrappedNode`) into an [`R3Reference`]
/// whose `value` and `type` both point to `wrapped`.
///
/// Mirrors `wrapReference` in `partial_linkers/util.ts`.
#[inline]
pub fn wrap_reference(wrapped: Expression) -> R3Reference {
    R3Reference {
        value: wrapped.clone(),
        r#type: wrapped,
    }
}

/// Trait implemented by Angular runtime enums that can be resolved by symbol name in partial
/// declarations (`FactoryTarget`, `ViewEncapsulation`, `ChangeDetectionStrategy`).
pub trait LinkerEnum: Sized {
    /// Human-readable enum name used in error messages.
    const ENUM_NAME: &'static str;

    /// Looks up an enum variant from its TypeScript identifier name.
    fn from_symbol_name(name: &str) -> Option<Self>;
}

impl LinkerEnum for FactoryTarget {
    const ENUM_NAME: &'static str = "FactoryTarget";

    fn from_symbol_name(name: &str) -> Option<Self> {
        match name {
            "Directive" => Some(Self::Directive),
            "Component" => Some(Self::Component),
            "Injectable" => Some(Self::Injectable),
            "Pipe" => Some(Self::Pipe),
            "NgModule" => Some(Self::NgModule),
            "Service" => Some(Self::Service),
            _ => None,
        }
    }
}

impl LinkerEnum for ViewEncapsulation {
    const ENUM_NAME: &'static str = "ViewEncapsulation";

    fn from_symbol_name(name: &str) -> Option<Self> {
        match name {
            "Emulated" => Some(Self::Emulated),
            "None" => Some(Self::None),
            "ShadowDom" => Some(Self::ShadowDom),
            "ExperimentalIsolatedShadowDom" => Some(Self::ExperimentalIsolatedShadowDom),
            _ => None,
        }
    }
}

impl LinkerEnum for ChangeDetectionStrategy {
    const ENUM_NAME: &'static str = "ChangeDetectionStrategy";

    fn from_symbol_name(name: &str) -> Option<Self> {
        match name {
            "OnPush" => Some(Self::OnPush),
            "Default" | "Eager" => Some(Self::Default),
            _ => None,
        }
    }
}

/// Parses an enum variant of `TEnum` from `value`'s symbol name, returning [`FatalLinkerError`] if
/// `value` has no symbol name or does not match a known variant.
///
/// Mirrors `parseEnum` in `partial_linkers/util.ts`.
pub fn parse_enum<TEnum: LinkerEnum>(value: &AstValue<'_, P<Node>>) -> Result<TEnum, FatalLinkerError> {
    let symbol_name = value.get_symbol_name().ok_or_else(|| {
        FatalLinkerError::with_node(value.expression, "Expected value to have a symbol name")
    })?;
    TEnum::from_symbol_name(&symbol_name).ok_or_else(|| {
        FatalLinkerError::with_node(
            value.expression,
            format!("Unsupported enum value for {}", TEnum::ENUM_NAME),
        )
    })
}

/// Parses an [`R3DependencyMetadata`] structure from a `ɵɵngDeclare*` dependency AST object.
///
/// Mirrors `getDependency` in `partial_linkers/util.ts`.
pub fn get_dependency(dep_obj: &AstObject<'_, P<Node>>) -> Result<R3DependencyMetadata, FatalLinkerError> {
    let is_attribute = dep_obj.has("attribute") && dep_obj.get_boolean("attribute")?;
    let token = dep_obj.get_value("token")?;
    let token_expr = if token.is_null() {
        None
    } else {
        Some(token.get_opaque())
    };
    let attribute_name_type = is_attribute.then(|| literal("unknown"));
    Ok(R3DependencyMetadata {
        token: token_expr,
        attribute_name_type,
        host: dep_obj.has("host") && dep_obj.get_boolean("host")?,
        optional: dep_obj.has("optional") && dep_obj.get_boolean("optional")?,
        self_: dep_obj.has("self") && dep_obj.get_boolean("self")?,
        skip_self: dep_obj.has("skipSelf") && dep_obj.get_boolean("skipSelf")?,
    })
}

/// Extracts either the unwrapped type reference from a `forwardRef(() => Foo)` call expression or
/// the direct opaque expression itself.
///
/// Mirrors `extractForwardRef` in `partial_linkers/util.ts`.
pub fn extract_forward_ref(
    expr: &AstValue<'_, P<Node>>,
) -> Result<MaybeForwardRefExpression, FatalLinkerError> {
    if !expr.is_call_expression() {
        return Ok(create_may_be_forward_ref_expression(
            expr.get_opaque(),
            ForwardRefHandling::None,
        ));
    }

    let callee = expr.get_callee()?;
    if callee.get_symbol_name().as_deref() != Some("forwardRef") {
        return Err(FatalLinkerError::with_node(
            callee.expression,
            "Unsupported expression, expected a `forwardRef()` call or a type reference",
        ));
    }

    let args = expr.get_arguments()?;
    if args.len() != 1 {
        return Err(FatalLinkerError::with_node(
            expr.expression,
            "Unsupported `forwardRef(fn)` call, expected a single argument",
        ));
    }

    let wrapper_fn = &args[0];
    if !wrapper_fn.is_function() {
        return Err(FatalLinkerError::with_node(
            wrapper_fn.expression,
            "Unsupported `forwardRef(fn)` call, expected its argument to be a function",
        ));
    }

    let unwrapped = wrapper_fn.get_function_return_value()?.get_opaque();
    Ok(create_may_be_forward_ref_expression(
        unwrapped,
        ForwardRefHandling::Unwrapped,
    ))
}

/// Returns whether `standalone` defaults to `true` for a partial declaration compiled with
/// `version`.
///
/// Mirrors `STANDALONE_IS_DEFAULT_RANGE = new semver.Range('>= 19.0.0 || 0.0.0-PLACEHOLDER', { includePrerelease: true })`
/// and `getDefaultStandaloneValue` in `partial_linkers/util.ts`.
pub fn get_default_standalone_value(version: &str) -> bool {
    if version == PLACEHOLDER_VERSION {
        return true;
    }
    let Ok(parsed) = SemVer::parse(version) else {
        return false;
    };
    // With `includePrerelease: true`, `semver` compares `(major, minor, patch, no_prerelease)` >= `(19, 0, 0, true)`:
    // - `19.0.0-next.0` < `19.0.0` -> `false`
    // - `19.0.0` >= `19.0.0` -> `true`
    // - `19.0.1-next.0`, `19.1.0-next.0`, `20.0.0-next.0` > `19.0.0` -> `true`
    (
        parsed.major,
        parsed.minor,
        parsed.patch,
        parsed.prerelease.is_empty(),
    ) >= (19, 0, 0, true)
}

// ============================================================================
// Minimal exact SemVer & Range implementation matching `node-semver`
// ============================================================================

/// Parsed Semantic Version (`major.minor.patch` + optional `prerelease` identifiers).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub prerelease: Vec<String>,
}

impl SemVer {
    /// Parses a `SemVer` string such as `"17.1.0"`, `"11.1.0-next.1"`, or `"0.0.0-PLACEHOLDER"`.
    pub fn parse(input: &str) -> Result<Self, String> {
        let trimmed = input.trim();
        let without_v = trimmed.strip_prefix('v').unwrap_or(trimmed);
        // Strip `+build` metadata if present
        let without_build = without_v.split('+').next().unwrap_or(without_v);
        let (core, prerelease_str) = match without_build.split_once('-') {
            Some((c, pre)) => {
                if pre.is_empty() {
                    return Err(format!("Invalid Version: {input}"));
                }
                (c, Some(pre))
            }
            None => (without_build, None),
        };

        let mut parts = core.split('.');
        let major_str = parts
            .next()
            .ok_or_else(|| format!("Invalid Version: {input}"))?;
        let minor_str = parts
            .next()
            .ok_or_else(|| format!("Invalid Version: {input}"))?;
        let patch_str = parts
            .next()
            .ok_or_else(|| format!("Invalid Version: {input}"))?;
        if parts.next().is_some() {
            return Err(format!("Invalid Version: {input}"));
        }

        let major = major_str
            .parse::<u64>()
            .map_err(|_| format!("Invalid Version: {input}"))?;
        let minor = minor_str
            .parse::<u64>()
            .map_err(|_| format!("Invalid Version: {input}"))?;
        let patch = patch_str
            .parse::<u64>()
            .map_err(|_| format!("Invalid Version: {input}"))?;

        let prerelease = match prerelease_str {
            Some(pre) => pre.split('.').map(ToOwned::to_owned).collect(),
            None => Vec::new(),
        };

        Ok(Self {
            major,
            minor,
            patch,
            prerelease,
        })
    }

    /// Returns a copy of this [`SemVer`] with `prerelease` cleared (`version.prerelease = []`).
    #[must_use]
    pub fn without_prerelease(mut self) -> Self {
        self.prerelease.clear();
        self
    }

    /// Returns `(major, minor, patch)` tuple for release-line ordering.
    #[inline]
    pub const fn release_tuple(&self) -> (u64, u64, u64) {
        (self.major, self.minor, self.patch)
    }
}

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.prerelease.is_empty() {
            write!(f, "-{}", self.prerelease.join("."))?;
        }
        Ok(())
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        match self.release_tuple().cmp(&other.release_tuple()) {
            Ordering::Equal => compare_prereleases(&self.prerelease, &other.prerelease),
            non_eq => non_eq,
        }
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn compare_prereleases(a: &[String], b: &[String]) -> Ordering {
    match (a.is_empty(), b.is_empty()) {
        (true, true) => Ordering::Equal,
        // Normal version has higher precedence than a prerelease version
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => {
            for (pa, pb) in a.iter().zip(b.iter()) {
                let ord = match (pa.parse::<u64>(), pb.parse::<u64>()) {
                    (Ok(na), Ok(nb)) => na.cmp(&nb),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => pa.cmp(pb),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            a.len().cmp(&b.len())
        }
    }
}

/// `SemVer` comparator range used by [`super::partial_linker_selector::PartialLinkerSelector`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemVerRange {
    /// Matches all versions (`*.*.*`).
    Any,
    /// `<= major.minor.patch` (prerelease stripped).
    LessOrEqual((u64, u64, u64)),
    /// `>= major.minor.patch` (prerelease stripped).
    GreaterOrEqual((u64, u64, u64)),
}

impl SemVerRange {
    /// Parses a simple range string such as `"*.*.*"`, `"<=12.0.0"`, or `">=11.1.2"`.
    pub fn parse(range_str: &str) -> Result<Self, String> {
        let s = range_str.trim();
        if s == "*" || s == "*.*.*" {
            return Ok(Self::Any);
        }
        if let Some(rest) = s.strip_prefix("<=") {
            let ver = SemVer::parse(rest)?.without_prerelease();
            return Ok(Self::LessOrEqual(ver.release_tuple()));
        }
        if let Some(rest) = s.strip_prefix(">=") {
            let ver = SemVer::parse(rest)?.without_prerelease();
            return Ok(Self::GreaterOrEqual(ver.release_tuple()));
        }
        let ver = SemVer::parse(s)?.without_prerelease();
        Ok(Self::LessOrEqual(ver.release_tuple()))
    }

    /// Returns `true` if `self` and `other` have a non-empty intersection, matching
    /// `semver.intersects(a, b)` for linker ranges.
    pub fn intersects(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Any, _) | (_, Self::Any) => true,
            (Self::LessOrEqual(max_a), Self::LessOrEqual(_max_b)) => {
                let _ = max_a;
                true
            }
            (Self::GreaterOrEqual(_min_a), Self::GreaterOrEqual(_min_b)) => true,
            (Self::GreaterOrEqual(min_v), Self::LessOrEqual(max_v))
            | (Self::LessOrEqual(max_v), Self::GreaterOrEqual(min_v)) => min_v <= max_v,
        }
    }
}

//! Port of `@angular/compiler/src/core.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/core.ts`

// Attention:
// This file duplicates types and values from `@angular/core`
// so that we are able to make `@angular/compiler` independent of `@angular/core`.

use std::ops::{BitAnd, BitOr};

pub use crate::schema::{
    CUSTOM_ELEMENTS_SCHEMA, NO_ERRORS_SCHEMA, SchemaMetadata, SecurityContext,
};

/// Stores the default value of `emitDistinctChangesOnly` when `emitDistinctChangesOnly` is not
/// explicitly set.
pub const EMIT_DISTINCT_CHANGES_ONLY_DEFAULT_VALUE: bool = true;

/// Defines template and style encapsulation options available for Component's `encapsulation`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum ViewEncapsulation {
    #[default]
    Emulated = 0,
    // Historically the 1 value was for `Native` encapsulation which has been removed as of v11.
    None = 2,
    ShadowDom = 3,
    ExperimentalIsolatedShadowDom = 4,
}

/// Strategy that the default change detector uses to detect changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum ChangeDetectionStrategy {
    OnPush = 0,
    #[default]
    Default = 1,
}

impl ChangeDetectionStrategy {
    /// Alias for `ChangeDetectionStrategy::Default` (`Eager = 1` in Angular TS).
    pub const EAGER: Self = Self::Default;
}

/// Metadata describing a directive or component `@Input()`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Input {
    pub alias: Option<String>,
    pub required: bool,
    pub transform: Option<String>,
    // Note: This field is marked as `internal` in `@angular/core`, but in the compiler
    // we rely on it for JIT processing at runtime.
    pub is_signal: bool,
}

/// Flags describing an input for a directive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum InputFlags {
    #[default]
    None = 0,
    SignalBased = 1 << 0,
    HasDecoratorInputTransform = 1 << 1,
}

impl InputFlags {
    pub const fn bits(self) -> u8 {
        self as u8
    }

    pub const fn contains(bits: u8, flag: Self) -> bool {
        (bits & (flag as u8)) != 0
    }
}

impl BitOr for InputFlags {
    type Output = u8;

    fn bitor(self, rhs: Self) -> Self::Output {
        (self as u8) | (rhs as u8)
    }
}

impl BitOr<InputFlags> for u8 {
    type Output = u8;

    fn bitor(self, rhs: InputFlags) -> Self::Output {
        self | (rhs as u8)
    }
}

impl BitAnd for InputFlags {
    type Output = u8;

    fn bitand(self, rhs: Self) -> Self::Output {
        (self as u8) & (rhs as u8)
    }
}

/// Metadata describing a directive or component `@Output()`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Output {
    pub alias: Option<String>,
}

/// Metadata describing a `@HostBinding()`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HostBinding {
    pub host_property_name: Option<String>,
}

/// Metadata describing a `@HostListener()`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HostListener {
    pub event_name: Option<String>,
    pub args: Vec<String>,
}

/// Injection flags for DI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum InjectFlags {
    #[default]
    Default = 0,
    /// Specifies that an injector should retrieve a dependency from any injector until reaching
    /// the host element of the current component. (Only used with Element Injector)
    Host = 1 << 0,
    /// Don't descend into ancestors of the node requesting injection.
    Self_ = 1 << 1,
    /// Skip the node that is requesting injection.
    SkipSelf = 1 << 2,
    /// Inject `defaultValue` instead if token not found.
    Optional = 1 << 3,
    /// This token is being injected into a pipe.
    ForPipe = 1 << 4,
}

impl InjectFlags {
    pub const fn bits(self) -> u8 {
        self as u8
    }

    pub const fn contains(bits: u8, flag: Self) -> bool {
        (bits & (flag as u8)) != 0
    }
}

impl BitOr for InjectFlags {
    type Output = u8;

    fn bitor(self, rhs: Self) -> Self::Output {
        (self as u8) | (rhs as u8)
    }
}

impl BitOr<InjectFlags> for u8 {
    type Output = u8;

    fn bitor(self, rhs: InjectFlags) -> Self::Output {
        self | (rhs as u8)
    }
}

/// Strategy for handling missing translations in i18n.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum MissingTranslationStrategy {
    Error = 0,
    #[default]
    Warning = 1,
    Ignore = 2,
}

/// Flags used to generate R3-style CSS Selectors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum SelectorFlags {
    /// Indicates this is the beginning of a new negative selector.
    Not = 0b0001,
    /// Mode for matching attributes.
    Attribute = 0b0010,
    /// Mode for matching tag names.
    Element = 0b0100,
    /// Mode for matching class names.
    Class = 0b1000,
}

impl SelectorFlags {
    pub const NOT: Self = Self::Not;
    pub const ATTRIBUTE: Self = Self::Attribute;
    pub const ELEMENT: Self = Self::Element;
    pub const CLASS: Self = Self::Class;

    pub const fn bits(self) -> u8 {
        self as u8
    }
}

impl BitOr for SelectorFlags {
    type Output = u8;

    fn bitor(self, rhs: Self) -> Self::Output {
        (self as u8) | (rhs as u8)
    }
}

impl BitOr<SelectorFlags> for u8 {
    type Output = u8;

    fn bitor(self, rhs: SelectorFlags) -> Self::Output {
        self | (rhs as u8)
    }
}

/// Element in an R3 CSS selector representation (`string | SelectorFlags` in TS).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum R3CssSelectorPart {
    Str(String),
    Flags(u8),
}

pub type R3CssSelector = Vec<R3CssSelectorPart>;
pub type R3CssSelectorList = Vec<R3CssSelector>;

fn parser_selector_to_simple_selector(
    selector: &crate::directive_matching::CssSelector,
) -> R3CssSelector {
    let classes: R3CssSelector = if !selector.class_names.is_empty() {
        let mut out = Vec::with_capacity(1 + selector.class_names.len());
        out.push(R3CssSelectorPart::Flags(SelectorFlags::CLASS.bits()));
        for cls in &selector.class_names {
            out.push(R3CssSelectorPart::Str(cls.clone()));
        }
        out
    } else {
        Vec::new()
    };

    let element_name = match selector.element.as_deref() {
        Some(el) if el != "*" => el.to_string(),
        _ => String::new(),
    };

    let mut result = Vec::with_capacity(1 + selector.attrs.len() + classes.len());
    result.push(R3CssSelectorPart::Str(element_name));
    for attr in &selector.attrs {
        result.push(R3CssSelectorPart::Str(attr.clone()));
    }
    result.extend(classes);
    result
}

fn parser_selector_to_negative_selector(
    selector: &crate::directive_matching::CssSelector,
) -> R3CssSelector {
    let classes: R3CssSelector = if !selector.class_names.is_empty() {
        let mut out = Vec::with_capacity(1 + selector.class_names.len());
        out.push(R3CssSelectorPart::Flags(SelectorFlags::CLASS.bits()));
        for cls in &selector.class_names {
            out.push(R3CssSelectorPart::Str(cls.clone()));
        }
        out
    } else {
        Vec::new()
    };

    if let Some(element) = &selector.element {
        let mut out = Vec::with_capacity(2 + selector.attrs.len() + classes.len());
        out.push(R3CssSelectorPart::Flags(
            SelectorFlags::NOT | SelectorFlags::ELEMENT,
        ));
        out.push(R3CssSelectorPart::Str(element.clone()));
        for attr in &selector.attrs {
            out.push(R3CssSelectorPart::Str(attr.clone()));
        }
        out.extend(classes);
        out
    } else if !selector.attrs.is_empty() {
        let mut out = Vec::with_capacity(1 + selector.attrs.len() + classes.len());
        out.push(R3CssSelectorPart::Flags(
            SelectorFlags::NOT | SelectorFlags::ATTRIBUTE,
        ));
        for attr in &selector.attrs {
            out.push(R3CssSelectorPart::Str(attr.clone()));
        }
        out.extend(classes);
        out
    } else if !selector.class_names.is_empty() {
        let mut out = Vec::with_capacity(1 + selector.class_names.len());
        out.push(R3CssSelectorPart::Flags(
            SelectorFlags::NOT | SelectorFlags::CLASS,
        ));
        for cls in &selector.class_names {
            out.push(R3CssSelectorPart::Str(cls.clone()));
        }
        out
    } else {
        Vec::new()
    }
}

fn parser_selector_to_r3_selector(
    selector: &crate::directive_matching::CssSelector,
) -> R3CssSelector {
    let mut positive = parser_selector_to_simple_selector(selector);
    for not_selector in &selector.not_selectors {
        positive.extend(parser_selector_to_negative_selector(not_selector));
    }
    positive
}

/// Parses a CSS selector string into an [`R3CssSelectorList`] matching `parseSelectorToR3Selector`
/// in `@angular/compiler/src/core.ts`.
pub fn parse_selector_to_r3_selector(selector: Option<&str>) -> R3CssSelectorList {
    let Some(selector) = selector.filter(|s| !s.is_empty()) else {
        return Vec::new();
    };
    crate::directive_matching::CssSelector::parse(selector)
        .unwrap_or_default()
        .iter()
        .map(parser_selector_to_r3_selector)
        .collect()
}

/// Flags passed into template functions to determine which blocks (i.e. creation, update)
/// should be executed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum RenderFlags {
    /// Whether to run the creation block (e.g. create elements and directives).
    Create = 0b01,
    /// Whether to run the update block (e.g. refresh bindings).
    Update = 0b10,
}

impl RenderFlags {
    pub const fn bits(self) -> u8 {
        self as u8
    }
}

impl BitOr for RenderFlags {
    type Output = u8;

    fn bitor(self, rhs: Self) -> Self::Output {
        (self as u8) | (rhs as u8)
    }
}

/// A set of marker values to be used in the attributes arrays. These markers indicate that some
/// items are not regular attributes and the processing should be adapted accordingly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum AttributeMarker {
    /// Marker indicates that the following 3 values in the attributes array are:
    /// `namespaceUri`, `attributeName`, `attributeValue` in that order.
    NamespaceURI = 0,
    /// Signals class declaration.
    Classes = 1,
    /// Signals style declaration.
    Styles = 2,
    /// Signals that the following attribute names were extracted from input or output bindings.
    Bindings = 3,
    /// Signals that the following attribute names were hoisted from an inline-template declaration.
    Template = 4,
    /// Signals that the following attribute is `ngProjectAs` and its value is a parsed `CssSelector`.
    ProjectAs = 5,
    /// Signals that the following attribute will be translated by runtime i18n.
    I18n = 6,
}

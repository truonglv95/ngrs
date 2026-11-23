//! Port of `SecurityContext` from `@angular/compiler/src/schema/dom_security_schema.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/schema/dom_security_schema.ts`

/// A `SecurityContext` marks a location that has dangerous security implications,
/// e.g. a DOM property like `innerHTML` that could cause Cross Site Scripting (XSS)
/// security bugs when improperly handled.
///
/// See `DomSanitizer` for more details on security in Angular applications.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum SecurityContext {
    #[default]
    None = 0,
    Html = 1,
    Style = 2,
    Script = 3,
    Url = 4,
    ResourceUrl = 5,
    AttributeNoBinding = 6,
}

impl SecurityContext {
    pub const NONE: Self = Self::None;
    pub const HTML: Self = Self::Html;
    pub const STYLE: Self = Self::Style;
    pub const SCRIPT: Self = Self::Script;
    pub const URL: Self = Self::Url;
    pub const RESOURCE_URL: Self = Self::ResourceUrl;
    pub const ATTRIBUTE_NO_BINDING: Self = Self::AttributeNoBinding;
}

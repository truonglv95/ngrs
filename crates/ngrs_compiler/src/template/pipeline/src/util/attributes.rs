//! Port of `@angular/compiler/src/template/pipeline/src/util/attributes.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/template/pipeline/src/util/attributes.ts`

const ARIA_PREFIX: &str = "aria-";

/// Returns whether `name` is an ARIA attribute name (starts with and is longer than `aria-`).
pub fn is_aria_attribute(name: &str) -> bool {
    name.starts_with(ARIA_PREFIX) && name.len() > ARIA_PREFIX.len()
}

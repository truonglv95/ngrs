//! Port of `@angular/compiler/src/legacy_optional_chaining_default.ts`
//!
//! Reference: `_submodules/angular/packages/compiler/src/legacy_optional_chaining_default.ts`

/// Whether legacy optional chaining is opt-in (`false`) or opt-out (`true`).
///
/// Extracted as a standalone constant matching open-source (3p) Angular.
pub const LEGACY_OPTIONAL_CHAINING_DEFAULT: bool = false;

#[cfg(test)]
mod tests {
    use super::LEGACY_OPTIONAL_CHAINING_DEFAULT;

    #[test]
    fn default_is_false_for_open_source_angular() {
        const {
            assert!(!LEGACY_OPTIONAL_CHAINING_DEFAULT);
        }
        assert!(!std::hint::black_box(LEGACY_OPTIONAL_CHAINING_DEFAULT));
    }
}

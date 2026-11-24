//! TypeScript version support verification (`check_version`, `verify_supported_type_script_version`,
//! `set_type_script_version_for_testing`, `restore_type_script_version_for_testing`).
//!
//! 1:1 port of `@angular/compiler-cli/src/typescript_support.ts`.

use std::cell::RefCell;

use super::version_helpers::compare_versions;

/// Minimum supported TypeScript version (`v >= MIN_TS_VERSION`).
pub const MIN_TS_VERSION: &str = "6.0.0";

/// Exclusive upper bound of supported TypeScript versions (`v < MAX_TS_VERSION`).
pub const MAX_TS_VERSION: &str = "6.1.0";

/// Default bundled TypeScript compatibility version reported when no test override is active.
pub const DEFAULT_TS_VERSION: &str = "6.0.0";

thread_local! {
    static TS_VERSION_OVERRIDE: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Overrides the active TypeScript version string on the current thread for testing.
///
/// Mirrors `setTypeScriptVersionForTesting` in `@angular/compiler-cli/src/typescript_support.ts`.
pub fn set_type_script_version_for_testing(version: impl Into<String>) {
    let v = version.into();
    TS_VERSION_OVERRIDE.with(|slot| {
        *slot.borrow_mut() = Some(v);
    });
}

/// Restores the default supported TypeScript version on the current thread after testing.
///
/// Mirrors `restoreTypeScriptVersionForTesting` in `@angular/compiler-cli/src/typescript_support.ts`.
pub fn restore_type_script_version_for_testing() {
    TS_VERSION_OVERRIDE.with(|slot| {
        *slot.borrow_mut() = None;
    });
}

/// Returns the currently active TypeScript version string (honoring any test override).
pub fn current_type_script_version() -> String {
    TS_VERSION_OVERRIDE.with(|slot| {
        slot.borrow()
            .clone()
            .unwrap_or_else(|| DEFAULT_TS_VERSION.to_owned())
    })
}

/// Checks whether `version` lies in `[min_version, max_version)`, returning an error message
/// identical to Angular's `checkVersion` if out of range or unparseable.
///
/// Mirrors `checkVersion` in `@angular/compiler-cli/src/typescript_support.ts`.
pub fn check_version(version: &str, min_version: &str, max_version: &str) -> Result<(), String> {
    if compare_versions(version, min_version)? < 0 || compare_versions(version, max_version)? >= 0 {
        return Err(format!(
            "The Angular Compiler requires TypeScript >={min_version} and <{max_version} but {version} was found instead."
        ));
    }
    Ok(())
}

/// Verifies that the active TypeScript version satisfies `[MIN_TS_VERSION, MAX_TS_VERSION)`.
///
/// Mirrors `verifySupportedTypeScriptVersion` in `@angular/compiler-cli/src/typescript_support.ts`.
pub fn verify_supported_type_script_version() -> Result<(), String> {
    let ts_version = current_type_script_version();
    check_version(&ts_version, MIN_TS_VERSION, MAX_TS_VERSION)
}

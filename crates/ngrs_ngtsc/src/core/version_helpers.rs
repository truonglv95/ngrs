//! Semantic version parsing and comparison helpers (`to_numbers`, `compare_numbers`,
//! `is_version_between`, `compare_versions`).
//!
//! 1:1 port of `@angular/compiler-cli/src/version_helpers.ts`.

/// Converts a `string` version into a vector of non-negative integers, dropping any pre-release
/// suffix starting at the last `'-'` so versions like `1.2.3-rc.5` are treated as `[1, 2, 3]`.
///
/// Mirrors `toNumbers` in `@angular/compiler-cli/src/version_helpers.ts`.
pub fn to_numbers(value: &str) -> Result<Vec<i64>, String> {
    let prefix = match value.rfind('-') {
        Some(idx) => &value[..idx],
        None => value,
    };

    prefix
        .split('.')
        .map(|segment| parse_js_int_base10(segment, value))
        .collect()
}

/// Parses a segment using JavaScript `parseInt(segment, 10)` rules (leading whitespace skipped,
/// optional sign, contiguous ASCII digits; fails with `Unable to parse version string ...` if no
/// leading digits exist).
fn parse_js_int_base10(segment: &str, full_value: &str) -> Result<i64, String> {
    let trimmed = segment.trim_start();
    let (neg, rest) = if let Some(after_minus) = trimmed.strip_prefix('-') {
        (true, after_minus)
    } else if let Some(after_plus) = trimmed.strip_prefix('+') {
        (false, after_plus)
    } else {
        (false, trimmed)
    };

    let digit_len = rest.bytes().take_while(u8::is_ascii_digit).count();
    if digit_len == 0 {
        return Err(format!("Unable to parse version string {full_value}."));
    }

    let num = rest[..digit_len]
        .parse::<i64>()
        .map_err(|_| format!("Unable to parse version string {full_value}."))?;
    Ok(if neg { -num } else { num })
}

/// Compares two slices of version numbers in lexicographical order, treating trailing zeros as
/// equal (`[1, 2, 3] == [1, 2, 3, 0]`, whereas `[1, 0, 1] > [1]`).
///
/// Returns `1` if `a > b`, `-1` if `a < b`, or `0` if equal.
///
/// Mirrors `compareNumbers` in `@angular/compiler-cli/src/version_helpers.ts`.
pub fn compare_numbers(a: &[i64], b: &[i64]) -> i32 {
    let max = a.len().max(b.len());
    let min = a.len().min(b.len());

    for i in 0..min {
        if a[i] > b[i] {
            return 1;
        }
        if a[i] < b[i] {
            return -1;
        }
    }

    if min != max {
        let (longest, comparison_result) = if a.len() == max { (a, 1) } else { (b, -1) };
        for &item in &longest[min..max] {
            if item > 0 {
                return comparison_result;
            }
        }
    }

    0
}

/// Checks if `version >= low` and (when `high` is `Some`) `version <= high`.
///
/// Mirrors `isVersionBetween` in `@angular/compiler-cli/src/version_helpers.ts`.
pub fn is_version_between(version: &str, low: &str, high: Option<&str>) -> Result<bool, String> {
    let ts_numbers = to_numbers(version)?;
    let low_numbers = to_numbers(low)?;
    if let Some(high_str) = high {
        let high_numbers = to_numbers(high_str)?;
        return Ok(
            compare_numbers(&low_numbers, &ts_numbers) <= 0
                && compare_numbers(&high_numbers, &ts_numbers) >= 0,
        );
    }
    Ok(compare_numbers(&low_numbers, &ts_numbers) <= 0)
}

/// Compares two version strings (`1` if `v1 > v2`, `-1` if `v1 < v2`, `0` if equal).
///
/// Mirrors `compareVersions` in `@angular/compiler-cli/src/version_helpers.ts`.
pub fn compare_versions(v1: &str, v2: &str) -> Result<i32, String> {
    Ok(compare_numbers(&to_numbers(v1)?, &to_numbers(v2)?))
}

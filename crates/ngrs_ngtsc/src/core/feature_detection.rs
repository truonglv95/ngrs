//! Angular `@angular/core` version feature detection (`core_version_supports_feature`).
//!
//! Port of `@angular/compiler-cli/src/ngtsc/core/src/feature_detection.ts`.

/// Placeholder version string used when compiling against an local/unreleased `@angular/core`
/// workspace build (`0.0.0-PLACEHOLDER`).
pub const PLACEHOLDER_CORE_VERSION: &str = "0.0.0-PLACEHOLDER";

/// Determines whether the detected `@angular/core` version supports a feature introduced in
/// `min_supported_version`.
///
/// Mirrors `coreVersionSupportsFeature` in
/// `@angular/compiler-cli/src/ngtsc/core/src/feature_detection.ts`.
pub fn core_version_supports_feature(core_version: &str, min_supported_version: &str) -> bool {
    let trimmed = core_version.trim();
    if trimmed == PLACEHOLDER_CORE_VERSION {
        return true;
    }

    let Some(core_parsed) = SemverTuple::parse(trimmed) else {
        return false;
    };
    let min_trimmed = min_supported_version.trim();
    if let Some(after_ge) = min_trimmed.strip_prefix(">=") {
        let Some(min_parsed) = SemverTuple::parse(after_ge.trim()) else {
            return false;
        };
        return core_parsed >= min_parsed;
    }
    if let Some(after_gt) = min_trimmed.strip_prefix('>') {
        let Some(min_parsed) = SemverTuple::parse(after_gt.trim()) else {
            return false;
        };
        return core_parsed > min_parsed;
    }
    let Some(min_parsed) = SemverTuple::parse(min_trimmed) else {
        return false;
    };

    core_parsed >= min_parsed
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SemverTuple<'a> {
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: Option<&'a str>,
}

impl<'a> SemverTuple<'a> {
    fn parse(raw: &'a str) -> Option<Self> {
        let without_build = raw.split('+').next()?.strip_prefix('v').unwrap_or(raw);
        let (core_part, prerelease) = match without_build.split_once('-') {
            Some((c, pre)) => (c, Some(pre)),
            None => (without_build, None),
        };
        let mut iter = core_part.split('.');
        let major = iter.next()?.parse::<u64>().ok()?;
        let minor = iter.next()?.parse::<u64>().ok()?;
        let patch = iter.next()?.parse::<u64>().ok()?;
        if iter.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
            prerelease,
        })
    }
}

impl PartialOrd for SemverTuple<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SemverTuple<'_> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        use std::cmp::Ordering;

        match (self.major, self.minor, self.patch).cmp(&(other.major, other.minor, other.patch)) {
            Ordering::Equal => match (self.prerelease, other.prerelease) {
                (None, None) => Ordering::Equal,
                // A release version has higher precedence than a pre-release of the same major.minor.patch.
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => compare_prerelease(a, b),
            },
            ord => ord,
        }
    }
}

fn compare_prerelease(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;

    let mut a_parts = a.split('.');
    let mut b_parts = b.split('.');
    loop {
        match (a_parts.next(), b_parts.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(ap), Some(bp)) => {
                let ord = match (ap.parse::<u64>(), bp.parse::<u64>()) {
                    (Ok(an), Ok(bn)) => an.cmp(&bn),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => ap.cmp(bp),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

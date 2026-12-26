use std::cmp::Ordering;

use semver::{Version, VersionReq};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteVersion {
    pub version: String,
    pub lts: Option<String>,
    pub prerelease: bool,
}

impl RemoteVersion {
    pub fn stable(version: impl Into<String>) -> Self {
        Self {
            version: version.into(),
            lts: None,
            prerelease: false,
        }
    }
}

pub fn parse_loose_semver(raw: &str) -> Option<Version> {
    let cleaned = raw.trim().strip_prefix('v').unwrap_or(raw.trim());
    if let Ok(exact) = Version::parse(cleaned) {
        return Some(exact);
    }

    let (core, pre) = split_core_and_prerelease(cleaned);

    let parts: Vec<&str> = core.split('.').collect();
    let normalized = match parts.as_slice() {
        [major] => format!("{major}.0.0"),
        [major, minor] => format!("{major}.{minor}.0"),
        [major, minor, patch] => format!("{major}.{minor}.{patch}"),
        _ => return None,
    };

    let full = match pre {
        Some(tag) => format!("{normalized}-{tag}"),
        None => normalized,
    };

    Version::parse(&full).ok()
}

fn split_core_and_prerelease(cleaned: &str) -> (&str, Option<String>) {
    if let Some((left, right)) = cleaned.split_once('-') {
        return (left, Some(right.to_string()));
    }

    for marker in ["alpha", "beta", "rc"] {
        if let Some(idx) = cleaned.find(marker) {
            let core = cleaned[..idx].trim_end_matches('.');
            let suffix = &cleaned[idx..];
            if !core.is_empty() {
                return (core, Some(suffix.to_string()));
            }
        }
    }

    (cleaned, None)
}

pub fn compare_version_strings(left: &str, right: &str) -> Ordering {
    match (parse_loose_semver(left), parse_loose_semver(right)) {
        (Some(a), Some(b)) => a.cmp(&b),
        (Some(_), None) => Ordering::Greater,
        (None, Some(_)) => Ordering::Less,
        (None, None) => left.cmp(right),
    }
}

pub fn select_matching_version(
    requested: &str,
    available: &[RemoteVersion],
) -> Option<RemoteVersion> {
    let req_trimmed = requested.trim();
    let req_clean = req_trimmed.strip_prefix('v').unwrap_or(req_trimmed);
    let req_lower = req_clean.to_ascii_lowercase();

    if let Some(exact) = available
        .iter()
        .find(|item| item.version == req_clean || item.version == req_trimmed)
    {
        return Some(exact.clone());
    }

    let mut candidates: Vec<&RemoteVersion> = match req_lower.as_str() {
        "latest" => available.iter().filter(|item| !item.prerelease).collect(),
        "lts" => available
            .iter()
            .filter(|item| !item.prerelease && item.lts.is_some())
            .collect(),
        _ => {
            let lts_matches: Vec<&RemoteVersion> = available
                .iter()
                .filter(|item| {
                    item.lts
                        .as_deref()
                        .is_some_and(|codename| codename.eq_ignore_ascii_case(&req_lower))
                })
                .collect();

            if !lts_matches.is_empty() {
                lts_matches
            } else if is_numeric_prefix(req_clean) {
                let prefix_dot = format!("{req_clean}.");
                available
                    .iter()
                    .filter(|item| {
                        !item.prerelease
                            && (item.version == req_clean || item.version.starts_with(&prefix_dot))
                    })
                    .collect()
            } else if let Ok(semver_req) = VersionReq::parse(req_clean) {
                available
                    .iter()
                    .filter(|item| {
                        !item.prerelease
                            && parse_loose_semver(&item.version)
                                .is_some_and(|ver| semver_req.matches(&ver))
                    })
                    .collect()
            } else {
                Vec::new()
            }
        }
    };

    candidates.sort_by(|a, b| compare_version_strings(&a.version, &b.version));
    candidates.pop().cloned()
}

fn is_numeric_prefix(value: &str) -> bool {
    !value.is_empty()
        && value
            .split('.')
            .all(|part| !part.is_empty() && part.chars().all(|ch| ch.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_versions() -> Vec<RemoteVersion> {
        vec![
            RemoteVersion {
                version: "20.18.0".to_string(),
                lts: Some("Iron".to_string()),
                prerelease: false,
            },
            RemoteVersion {
                version: "22.11.0".to_string(),
                lts: Some("Jod".to_string()),
                prerelease: false,
            },
            RemoteVersion {
                version: "22.12.0".to_string(),
                lts: Some("Jod".to_string()),
                prerelease: false,
            },
            RemoteVersion {
                version: "23.1.0".to_string(),
                lts: None,
                prerelease: false,
            },
            RemoteVersion {
                version: "24.0.0-rc.1".to_string(),
                lts: None,
                prerelease: true,
            },
        ]
    }

    #[test]
    fn resolves_latest_lts_prefix_codename_and_semver_req() {
        let versions = sample_versions();

        assert_eq!(
            select_matching_version("latest", &versions).map(|v| v.version),
            Some("23.1.0".to_string())
        );
        assert_eq!(
            select_matching_version("lts", &versions).map(|v| v.version),
            Some("22.12.0".to_string())
        );
        assert_eq!(
            select_matching_version("iron", &versions).map(|v| v.version),
            Some("20.18.0".to_string())
        );
        assert_eq!(
            select_matching_version("22", &versions).map(|v| v.version),
            Some("22.12.0".to_string())
        );
        assert_eq!(
            select_matching_version("^22.0.0", &versions).map(|v| v.version),
            Some("22.12.0".to_string())
        );
        assert_eq!(
            select_matching_version("24.0.0-rc.1", &versions).map(|v| v.version),
            Some("24.0.0-rc.1".to_string())
        );
    }

    #[test]
    fn orders_go_style_prereleases_correctly() {
        let mut versions = ["1.24.0", "1.9rc2", "1.23.4", "1.9.0", "1.24rc1", "1.9beta2"];
        versions.sort_by(|a, b| compare_version_strings(a, b));
        assert_eq!(
            versions,
            ["1.9beta2", "1.9rc2", "1.9.0", "1.23.4", "1.24rc1", "1.24.0"]
        );
    }
}

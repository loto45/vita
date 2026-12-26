use std::collections::BTreeMap;

use reqwest::blocking::Client;
use serde::Deserialize;

use crate::backend::{ArchiveFormat, ArtifactSpec, BackendSource, ToolBackend, ToolInfo};
use crate::error::PluginError;
use crate::platform::{ArchKind, OsKind, Platform};
use crate::version::{RemoteVersion, compare_version_strings};

const PYTHON_RELEASES_URL: &str =
    "https://api.github.com/repos/astral-sh/python-build-standalone/releases?per_page=8";

#[derive(Debug, Default)]
pub struct PythonBackend;

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    digest: Option<String>,
}

impl ToolBackend for PythonBackend {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            name: "python".to_string(),
            description: "Python runtime via precompiled python-build-standalone (native backend)"
                .to_string(),
            source: BackendSource::Native,
        }
    }

    fn list_remote_versions(&self, client: &Client) -> Result<Vec<RemoteVersion>, PluginError> {
        let releases = fetch_releases(client)?;
        let mut unique: BTreeMap<String, RemoteVersion> = BTreeMap::new();

        for release in releases {
            if release.draft || release.prerelease {
                continue;
            }
            for asset in &release.assets {
                if let Some(version) = extract_cpython_version(&asset.name) {
                    unique
                        .entry(version.clone())
                        .or_insert_with(|| RemoteVersion {
                            prerelease: version.contains('-'),
                            version,
                            lts: None,
                        });
                }
            }
        }

        let mut list: Vec<RemoteVersion> = unique.into_values().collect();
        list.sort_by(|a, b| compare_version_strings(&a.version, &b.version));
        Ok(list)
    }

    fn resolve_artifact(
        &self,
        client: &Client,
        version: &str,
        platform: Platform,
    ) -> Result<ArtifactSpec, PluginError> {
        let clean = version.trim().strip_prefix('v').unwrap_or(version.trim());
        let (triple, bin_paths) = match (platform.os, platform.arch) {
            (OsKind::Linux, ArchKind::X64) => ("x86_64-unknown-linux-gnu", vec!["bin".to_string()]),
            (OsKind::Linux, ArchKind::Arm64) => {
                ("aarch64-unknown-linux-gnu", vec!["bin".to_string()])
            }
            (OsKind::Macos, ArchKind::X64) => ("x86_64-apple-darwin", vec!["bin".to_string()]),
            (OsKind::Macos, ArchKind::Arm64) => ("aarch64-apple-darwin", vec!["bin".to_string()]),
            (OsKind::Windows, ArchKind::X64) => (
                "x86_64-pc-windows-msvc",
                vec![".".to_string(), "Scripts".to_string()],
            ),
            (OsKind::Windows, ArchKind::Arm64) => (
                "aarch64-pc-windows-msvc",
                vec![".".to_string(), "Scripts".to_string()],
            ),
        };

        let releases = fetch_releases(client)?;
        for release in releases {
            if release.draft {
                continue;
            }
            let prefix = format!("cpython-{clean}+");
            let preferred_suffix = format!("-{triple}-install_only_stripped.tar.gz");
            let fallback_suffix = format!("-{triple}-install_only.tar.gz");

            let matched = release
                .assets
                .iter()
                .find(|a| a.name.starts_with(&prefix) && a.name.ends_with(&preferred_suffix))
                .or_else(|| {
                    release
                        .assets
                        .iter()
                        .find(|a| a.name.starts_with(&prefix) && a.name.ends_with(&fallback_suffix))
                });

            if let Some(asset) = matched {
                let sha256 = resolve_asset_sha256(client, asset, &release.assets);
                let _ = &release.tag_name;
                return Ok(ArtifactSpec {
                    url: asset.browser_download_url.clone(),
                    filename: asset.name.clone(),
                    sha256,
                    format: ArchiveFormat::TarGz,
                    strip_components: 1,
                    bin_paths,
                    binary_name: None,
                });
            }
        }

        Err(PluginError::VersionNotFound {
            tool: "python".to_string(),
            requested: clean.to_string(),
        })
    }
}

fn fetch_releases(client: &Client) -> Result<Vec<GhRelease>, PluginError> {
    Ok(client
        .get(PYTHON_RELEASES_URL)
        .send()?
        .error_for_status()?
        .json()?)
}

fn extract_cpython_version(asset_name: &str) -> Option<String> {
    let rest = asset_name.strip_prefix("cpython-")?;
    if !asset_name.ends_with("install_only_stripped.tar.gz")
        && !asset_name.ends_with("install_only.tar.gz")
    {
        return None;
    }
    let (ver, _) = rest.split_once('+')?;
    (!ver.is_empty()).then(|| ver.to_string())
}

fn resolve_asset_sha256(
    client: &Client,
    asset: &GhAsset,
    all_assets: &[GhAsset],
) -> Option<String> {
    if let Some(digest) = &asset.digest
        && let Some(hex_val) = digest.strip_prefix("sha256:")
    {
        return Some(hex_val.to_ascii_lowercase());
    }

    let sha_name = format!("{}.sha256", asset.name);
    let sha_asset = all_assets
        .iter()
        .find(|candidate| candidate.name == sha_name)?;
    let body = client
        .get(&sha_asset.browser_download_url)
        .send()
        .ok()?
        .error_for_status()
        .ok()?
        .text()
        .ok()?;
    body.split_whitespace().next().map(str::to_ascii_lowercase)
}

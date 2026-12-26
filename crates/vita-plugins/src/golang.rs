use reqwest::blocking::Client;
use serde::Deserialize;

use crate::backend::{ArchiveFormat, ArtifactSpec, BackendSource, ToolBackend, ToolInfo};
use crate::error::PluginError;
use crate::platform::{ArchKind, OsKind, Platform};
use crate::version::{RemoteVersion, compare_version_strings};

const GO_RELEASES_URL: &str = "https://go.dev/dl/?mode=json&include=all";
const GO_DL_BASE: &str = "https://go.dev/dl";

#[derive(Debug, Default)]
pub struct GoBackend;

#[derive(Debug, Deserialize)]
struct GoRelease {
    version: String,
    stable: bool,
    files: Vec<GoFile>,
}

#[derive(Debug, Deserialize)]
struct GoFile {
    filename: String,
    os: String,
    arch: String,
    sha256: String,
    kind: String,
}

impl ToolBackend for GoBackend {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            name: "go".to_string(),
            description: "Go programming language toolchain (native backend)".to_string(),
            source: BackendSource::Native,
        }
    }

    fn list_remote_versions(&self, client: &Client) -> Result<Vec<RemoteVersion>, PluginError> {
        let releases = fetch_go_releases(client)?;
        let mut versions: Vec<RemoteVersion> = releases
            .into_iter()
            .filter_map(|release| {
                let ver = release.version.strip_prefix("go")?.to_string();
                Some(RemoteVersion {
                    version: ver,
                    lts: None,
                    prerelease: !release.stable,
                })
            })
            .collect();

        versions.sort_by(|a, b| compare_version_strings(&a.version, &b.version));
        Ok(versions)
    }

    fn resolve_artifact(
        &self,
        client: &Client,
        version: &str,
        platform: Platform,
    ) -> Result<ArtifactSpec, PluginError> {
        let clean_version = version.trim().strip_prefix("go").unwrap_or(version.trim());
        let target_tag = format!("go{clean_version}");
        let (go_os, go_arch, format) = match (platform.os, platform.arch) {
            (OsKind::Linux, ArchKind::X64) => ("linux", "amd64", ArchiveFormat::TarGz),
            (OsKind::Linux, ArchKind::Arm64) => ("linux", "arm64", ArchiveFormat::TarGz),
            (OsKind::Macos, ArchKind::X64) => ("darwin", "amd64", ArchiveFormat::TarGz),
            (OsKind::Macos, ArchKind::Arm64) => ("darwin", "arm64", ArchiveFormat::TarGz),
            (OsKind::Windows, ArchKind::X64) => ("windows", "amd64", ArchiveFormat::Zip),
            (OsKind::Windows, ArchKind::Arm64) => ("windows", "arm64", ArchiveFormat::Zip),
        };

        let releases = fetch_go_releases(client)?;
        let release = releases
            .into_iter()
            .find(|item| item.version == target_tag)
            .ok_or_else(|| PluginError::VersionNotFound {
                tool: "go".to_string(),
                requested: clean_version.to_string(),
            })?;

        let file = release
            .files
            .into_iter()
            .find(|item| item.kind == "archive" && item.os == go_os && item.arch == go_arch)
            .ok_or_else(|| PluginError::UnsupportedPlatform {
                tool: "go".to_string(),
                os: go_os.to_string(),
                arch: go_arch.to_string(),
            })?;

        let url = format!("{GO_DL_BASE}/{}", file.filename);
        Ok(ArtifactSpec {
            url,
            filename: file.filename,
            sha256: Some(file.sha256.to_ascii_lowercase()),
            format,
            strip_components: 1,
            bin_paths: vec!["bin".to_string()],
            binary_name: None,
        })
    }
}

fn fetch_go_releases(client: &Client) -> Result<Vec<GoRelease>, PluginError> {
    Ok(client
        .get(GO_RELEASES_URL)
        .send()?
        .error_for_status()?
        .json()?)
}

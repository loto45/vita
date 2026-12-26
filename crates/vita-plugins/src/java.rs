use reqwest::blocking::Client;
use serde::Deserialize;

use crate::backend::{ArchiveFormat, ArtifactSpec, BackendSource, ToolBackend, ToolInfo};
use crate::error::PluginError;
use crate::platform::{ArchKind, OsKind, Platform};
use crate::version::{RemoteVersion, compare_version_strings};

const ADOPTIUM_RELEASES_URL: &str = "https://api.adoptium.net/v3/info/available_releases";

#[derive(Debug, Default)]
pub struct JavaBackend;

#[derive(Debug, Deserialize)]
struct AvailableReleases {
    available_releases: Vec<u32>,
    available_lts_releases: Vec<u32>,
}

#[derive(Debug, Deserialize)]
struct FeatureRelease {
    binaries: Vec<TemurinBinary>,
}

#[derive(Debug, Deserialize)]
struct TemurinBinary {
    package: TemurinPackage,
}

#[derive(Debug, Deserialize)]
struct TemurinPackage {
    name: String,
    link: String,
    checksum: String,
}

impl ToolBackend for JavaBackend {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            name: "java".to_string(),
            description: "Java OpenJDK via Eclipse Temurin Adoptium API (native backend)"
                .to_string(),
            source: BackendSource::Native,
        }
    }

    fn list_remote_versions(&self, client: &Client) -> Result<Vec<RemoteVersion>, PluginError> {
        let payload: AvailableReleases = client
            .get(ADOPTIUM_RELEASES_URL)
            .send()?
            .error_for_status()?
            .json()?;

        let mut versions: Vec<RemoteVersion> = payload
            .available_releases
            .into_iter()
            .map(|major| {
                let is_lts = payload.available_lts_releases.contains(&major);
                RemoteVersion {
                    version: major.to_string(),
                    lts: is_lts.then(|| format!("LTS-{major}")),
                    prerelease: false,
                }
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
        let major = version.trim().split('.').next().unwrap_or(version.trim());

        let (os_name, format, bin_paths) = match platform.os {
            OsKind::Linux => ("linux", ArchiveFormat::TarGz, vec!["bin".to_string()]),
            OsKind::Macos => (
                "mac",
                ArchiveFormat::TarGz,
                vec!["Contents/Home/bin".to_string(), "bin".to_string()],
            ),
            OsKind::Windows => ("windows", ArchiveFormat::Zip, vec!["bin".to_string()]),
        };

        let arch_name = match platform.arch {
            ArchKind::X64 => "x64",
            ArchKind::Arm64 => "aarch64",
        };

        let api_url = format!(
            "https://api.adoptium.net/v3/assets/feature_releases/{major}/ga?architecture={arch_name}&heap_size=normal&image_type=jdk&jvm_impl=hotspot&os={os_name}&page_size=1&vendor=eclipse"
        );

        let releases: Vec<FeatureRelease> =
            client.get(&api_url).send()?.error_for_status()?.json()?;

        let package = releases
            .into_iter()
            .flat_map(|rel| rel.binaries)
            .next()
            .map(|bin| bin.package)
            .ok_or_else(|| PluginError::VersionNotFound {
                tool: "java".to_string(),
                requested: version.to_string(),
            })?;

        Ok(ArtifactSpec {
            url: package.link,
            filename: package.name,
            sha256: Some(package.checksum.to_ascii_lowercase()),
            format,
            strip_components: 1,
            bin_paths,
            binary_name: None,
        })
    }
}

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};

use crate::backend::{
    ArchiveFormat, ArtifactSpec, BackendSource, ToolBackend, ToolInfo, parse_checksum_line,
};
use crate::error::PluginError;
use crate::platform::Platform;
use crate::version::{RemoteVersion, compare_version_strings};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeclarativePluginManifest {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub strip_components: usize,
    #[serde(default = "default_bin_paths")]
    pub bin_paths: Vec<String>,
    pub source: PluginVersionSource,
    pub assets: BTreeMap<String, AssetTemplate>,
    pub checksum_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PluginVersionSource {
    GithubReleases {
        repo: String,
        #[serde(default)]
        tag_prefix: String,
    },
    Static {
        versions: Vec<String>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AssetTemplate {
    pub url: String,
    pub format: ArchiveFormat,
    pub binary_name: Option<String>,
    pub sha256: Option<String>,
    pub strip_components: Option<usize>,
    pub bin_paths: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
pub struct DeclarativePlugin {
    pub manifest: DeclarativePluginManifest,
    pub manifest_path: PathBuf,
}

#[derive(Debug, Deserialize)]
struct GithubReleaseEntry {
    tag_name: String,
    draft: bool,
    prerelease: bool,
}

impl DeclarativePlugin {
    pub fn load(path: &Path) -> Result<Self, PluginError> {
        let raw = fs::read_to_string(path).map_err(|source| PluginError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let manifest: DeclarativePluginManifest =
            toml::from_str(&raw).map_err(|err| PluginError::InvalidManifest {
                path: path.to_path_buf(),
                message: err.to_string(),
            })?;
        validate_manifest(&manifest, path)?;
        Ok(Self {
            manifest,
            manifest_path: path.to_path_buf(),
        })
    }

    pub fn from_str_with_path(raw: &str, path: PathBuf) -> Result<Self, PluginError> {
        let manifest: DeclarativePluginManifest =
            toml::from_str(raw).map_err(|err| PluginError::InvalidManifest {
                path: path.clone(),
                message: err.to_string(),
            })?;
        validate_manifest(&manifest, &path)?;
        Ok(Self {
            manifest,
            manifest_path: path,
        })
    }

    fn tag_for_version(&self, version: &str) -> String {
        match &self.manifest.source {
            PluginVersionSource::GithubReleases { tag_prefix, .. } => {
                if tag_prefix.is_empty() || version.starts_with(tag_prefix) {
                    version.to_string()
                } else {
                    format!("{tag_prefix}{version}")
                }
            }
            PluginVersionSource::Static { .. } => version.to_string(),
        }
    }
}

impl ToolBackend for DeclarativePlugin {
    fn info(&self) -> ToolInfo {
        let description = if self.manifest.description.is_empty() {
            format!("Declarative TOML plugin for {}", self.manifest.name)
        } else {
            self.manifest.description.clone()
        };
        ToolInfo {
            name: self.manifest.name.to_ascii_lowercase(),
            description,
            source: BackendSource::DeclarativeToml(self.manifest_path.clone()),
        }
    }

    fn list_remote_versions(&self, client: &Client) -> Result<Vec<RemoteVersion>, PluginError> {
        match &self.manifest.source {
            PluginVersionSource::Static { versions } => {
                let mut list: Vec<RemoteVersion> = versions
                    .iter()
                    .map(|ver| RemoteVersion {
                        version: ver.clone(),
                        lts: None,
                        prerelease: ver.contains('-'),
                    })
                    .collect();
                list.sort_by(|a, b| compare_version_strings(&a.version, &b.version));
                Ok(list)
            }
            PluginVersionSource::GithubReleases { repo, tag_prefix } => {
                let url = format!("https://api.github.com/repos/{repo}/releases?per_page=100");
                let releases: Vec<GithubReleaseEntry> =
                    client.get(&url).send()?.error_for_status()?.json()?;

                let mut versions: Vec<RemoteVersion> = releases
                    .into_iter()
                    .filter(|entry| !entry.draft)
                    .filter_map(|entry| {
                        let stripped = if tag_prefix.is_empty() {
                            entry
                                .tag_name
                                .strip_prefix('v')
                                .unwrap_or(&entry.tag_name)
                                .to_string()
                        } else {
                            entry.tag_name.strip_prefix(tag_prefix)?.to_string()
                        };
                        if stripped.is_empty() {
                            return None;
                        }
                        Some(RemoteVersion {
                            version: stripped,
                            lts: None,
                            prerelease: entry.prerelease,
                        })
                    })
                    .collect();

                versions.sort_by(|a, b| compare_version_strings(&a.version, &b.version));
                Ok(versions)
            }
        }
    }

    fn resolve_artifact(
        &self,
        client: &Client,
        version: &str,
        platform: Platform,
    ) -> Result<ArtifactSpec, PluginError> {
        let key = platform.key();
        let asset =
            self.manifest
                .assets
                .get(key)
                .ok_or_else(|| PluginError::UnsupportedPlatform {
                    tool: self.manifest.name.clone(),
                    os: format!("{:?}", platform.os).to_ascii_lowercase(),
                    arch: format!("{:?}", platform.arch).to_ascii_lowercase(),
                })?;

        let tag = self.tag_for_version(version);
        let url = expand_template(&asset.url, version, &tag);
        let filename = url
            .rsplit('/')
            .next()
            .filter(|part| !part.is_empty())
            .unwrap_or(&self.manifest.name)
            .to_string();

        let sha256 = if let Some(inline) = &asset.sha256 {
            Some(inline.to_ascii_lowercase())
        } else if let Some(checksum_tpl) = &self.manifest.checksum_url {
            let checksum_url = expand_template(checksum_tpl, version, &tag);
            let body = client
                .get(&checksum_url)
                .send()?
                .error_for_status()?
                .text()?;
            parse_checksum_line(&body, &filename)
        } else {
            None
        };

        Ok(ArtifactSpec {
            url,
            filename,
            sha256,
            format: asset.format,
            strip_components: asset
                .strip_components
                .unwrap_or(self.manifest.strip_components),
            bin_paths: asset
                .bin_paths
                .clone()
                .unwrap_or_else(|| self.manifest.bin_paths.clone()),
            binary_name: asset.binary_name.clone().or_else(|| {
                (asset.format == ArchiveFormat::RawBinary).then(|| self.manifest.name.clone())
            }),
        })
    }
}

pub fn render_plugin_template(name: &str) -> String {
    let clean = name.trim().to_ascii_lowercase();
    format!(
        "name = \"{clean}\"\n\
description = \"Declarative Vita plugin for {clean}\"\n\
strip_components = 0\n\
bin_paths = [\"bin\"]\n\
\n\
[source]\n\
type = \"github_releases\"\n\
repo = \"owner/{clean}\"\n\
tag_prefix = \"v\"\n\
\n\
[assets.linux-x64]\n\
url = \"https://github.com/owner/{clean}/releases/download/{{tag}}/{clean}-{{version}}-linux-x64.tar.gz\"\n\
format = \"tar_gz\"\n\
\n\
[assets.macos-arm64]\n\
url = \"https://github.com/owner/{clean}/releases/download/{{tag}}/{clean}-{{version}}-macos-arm64.tar.gz\"\n\
format = \"tar_gz\"\n"
    )
}

fn default_bin_paths() -> Vec<String> {
    vec!["bin".to_string()]
}

fn expand_template(template: &str, version: &str, tag: &str) -> String {
    template.replace("{version}", version).replace("{tag}", tag)
}

fn validate_manifest(manifest: &DeclarativePluginManifest, path: &Path) -> Result<(), PluginError> {
    if manifest.name.trim().is_empty() {
        return Err(PluginError::InvalidManifest {
            path: path.to_path_buf(),
            message: "plugin name must not be empty".to_string(),
        });
    }
    if manifest.assets.is_empty() {
        return Err(PluginError::InvalidManifest {
            path: path.to_path_buf(),
            message: "plugin must define at least one platform entry under [assets]".to_string(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{ArchKind, OsKind};

    #[test]
    fn parses_declarative_manifest_and_expands_artifact_template() {
        let raw = r#"
name = "jq"
description = "JSON processor"
strip_components = 0
bin_paths = ["bin"]

[source]
type = "static"
versions = ["1.7.1", "1.7"]

[assets.linux-x64]
url = "https://github.com/jqlang/jq/releases/download/jq-{version}/jq-linux-amd64"
format = "raw_binary"
binary_name = "jq"
sha256 = "5942c9b0934e510ee61eb3e30273f1b3fe2590df93933a93d7c58b81d19c8ff5"
"#;

        let plugin =
            DeclarativePlugin::from_str_with_path(raw, PathBuf::from("jq.toml")).expect("parse");
        let client = Client::new();
        let versions = plugin.list_remote_versions(&client).expect("list versions");
        assert_eq!(versions.len(), 2);
        assert_eq!(versions[1].version, "1.7.1");

        let artifact = plugin
            .resolve_artifact(
                &client,
                "1.7.1",
                Platform {
                    os: OsKind::Linux,
                    arch: ArchKind::X64,
                },
            )
            .expect("resolve artifact");
        assert_eq!(
            artifact.url,
            "https://github.com/jqlang/jq/releases/download/jq-1.7.1/jq-linux-amd64"
        );
        assert_eq!(artifact.format, ArchiveFormat::RawBinary);
        assert_eq!(artifact.binary_name.as_deref(), Some("jq"));
    }

    #[test]
    fn generates_valid_plugin_scaffold() {
        let template = render_plugin_template("mytool");
        let parsed = DeclarativePlugin::from_str_with_path(&template, PathBuf::from("mytool.toml"));
        assert!(parsed.is_ok());
    }
}

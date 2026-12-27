use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use vita_plugins::{ArchiveFormat, ArtifactSpec, Platform};

use crate::error::StoreError;

pub const LOCKFILE_NAME: &str = "vita.lock";
pub const LOCKFILE_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VitaLockfile {
    pub version: u32,
    #[serde(default, rename = "tool")]
    pub tools: Vec<LockedTool>,
}

impl Default for VitaLockfile {
    fn default() -> Self {
        Self {
            version: LOCKFILE_VERSION,
            tools: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockedTool {
    pub name: String,
    pub requested: String,
    pub resolved: String,
    #[serde(default)]
    pub artifacts: BTreeMap<String, LockedArtifact>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockedArtifact {
    pub url: String,
    pub filename: String,
    pub sha256: String,
    pub format: ArchiveFormat,
    pub strip_components: usize,
    pub bin_paths: Vec<String>,
    pub binary_name: Option<String>,
}

impl LockedArtifact {
    pub fn to_artifact_spec(&self) -> ArtifactSpec {
        ArtifactSpec {
            url: self.url.clone(),
            filename: self.filename.clone(),
            sha256: Some(self.sha256.clone()),
            format: self.format,
            strip_components: self.strip_components,
            bin_paths: self.bin_paths.clone(),
            binary_name: self.binary_name.clone(),
        }
    }
}

impl VitaLockfile {
    pub fn load(path: &Path) -> Result<Self, StoreError> {
        let raw = fs::read_to_string(path).map_err(|source| StoreError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        toml::from_str(&raw).map_err(|source| StoreError::LockfileParse {
            path: path.to_path_buf(),
            source: Box::new(source),
        })
    }

    pub fn save(&self, path: &Path) -> Result<(), StoreError> {
        let mut normalized = self.clone();
        normalized.version = LOCKFILE_VERSION;
        normalized.tools.sort_by(|a, b| a.name.cmp(&b.name));
        let rendered = toml::to_string_pretty(&normalized)?;
        fs::write(path, rendered).map_err(|source| StoreError::Io {
            path: path.to_path_buf(),
            source,
        })
    }

    pub fn find_tool(&self, name: &str, requested: &str) -> Option<&LockedTool> {
        let lower = name.to_ascii_lowercase();
        self.tools
            .iter()
            .find(|tool| tool.name == lower && tool.requested == requested)
    }

    pub fn artifact_for(
        &self,
        name: &str,
        requested: &str,
        platform: Platform,
    ) -> Option<(&str, &LockedArtifact)> {
        let tool = self.find_tool(name, requested)?;
        let artifact = tool.artifacts.get(platform.key())?;
        Some((tool.resolved.as_str(), artifact))
    }
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;
    use vita_plugins::{ArchKind, OsKind};

    use super::*;

    #[test]
    fn round_trips_deterministic_lockfile() {
        let temp = tempdir().expect("tempdir");
        let path = temp.path().join(LOCKFILE_NAME);

        let mut artifacts = BTreeMap::new();
        artifacts.insert(
            "linux-x64".to_string(),
            LockedArtifact {
                url: "https://example.invalid/node-22.12.0.tar.xz".to_string(),
                filename: "node-22.12.0.tar.xz".to_string(),
                sha256: "abc123".to_string(),
                format: ArchiveFormat::TarXz,
                strip_components: 1,
                bin_paths: vec!["bin".to_string()],
                binary_name: None,
            },
        );

        let lock = VitaLockfile {
            version: LOCKFILE_VERSION,
            tools: vec![
                LockedTool {
                    name: "node".to_string(),
                    requested: "22".to_string(),
                    resolved: "22.12.0".to_string(),
                    artifacts,
                },
                LockedTool {
                    name: "go".to_string(),
                    requested: "1.23".to_string(),
                    resolved: "1.23.4".to_string(),
                    artifacts: BTreeMap::new(),
                },
            ],
        };

        lock.save(&path).expect("save lock");
        let loaded = VitaLockfile::load(&path).expect("load lock");
        assert_eq!(loaded.tools[0].name, "go");
        assert_eq!(loaded.tools[1].name, "node");
        let (ver, art) = loaded
            .artifact_for(
                "node",
                "22",
                Platform {
                    os: OsKind::Linux,
                    arch: ArchKind::X64,
                },
            )
            .expect("artifact");
        assert_eq!(ver, "22.12.0");
        assert_eq!(art.sha256, "abc123");
    }
}

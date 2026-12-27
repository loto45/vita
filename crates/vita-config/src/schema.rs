use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::Path;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::ConfigError;

pub const CONFIG_FILE_NAME: &str = "vita.toml";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub version: String,
}

impl ToolSpec {
    pub fn new(name: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            version: version.into(),
        }
    }
}

impl fmt::Display for ToolSpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}@{}", self.name, self.version)
    }
}

impl FromStr for ToolSpec {
    type Err = ConfigError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(ConfigError::InvalidToolSpec(raw.to_string()));
        }

        let (name, version) = match trimmed.split_once('@') {
            Some((tool, ver)) => (tool.trim(), ver.trim()),
            None => (trimmed, "latest"),
        };

        if name.is_empty() || version.is_empty() || !is_valid_tool_name(name) {
            return Err(ConfigError::InvalidToolSpec(raw.to_string()));
        }

        Ok(Self {
            name: name.to_ascii_lowercase(),
            version: version.to_string(),
        })
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct VitaConfig {
    pub tools: BTreeMap<String, ToolVersionValue>,
    pub env: BTreeMap<String, toml::Value>,
    pub profiles: BTreeMap<String, ProfileConfig>,
    pub tasks: BTreeMap<String, TaskConfig>,
    pub settings: SettingsConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ToolVersionValue {
    Simple(String),
    Detailed(DetailedToolConfig),
}

impl ToolVersionValue {
    pub fn version(&self) -> &str {
        match self {
            Self::Simple(version) => version.as_str(),
            Self::Detailed(detail) => detail.version.as_str(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetailedToolConfig {
    pub version: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfileConfig {
    pub tools: BTreeMap<String, ToolVersionValue>,
    pub env: BTreeMap<String, toml::Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TaskConfig {
    Command(String),
    Detailed(DetailedTaskConfig),
}

impl TaskConfig {
    pub fn command(&self) -> &str {
        match self {
            Self::Command(cmd) => cmd.as_str(),
            Self::Detailed(detail) => detail.run.as_str(),
        }
    }

    pub fn depends(&self) -> &[String] {
        match self {
            Self::Command(_) => &[],
            Self::Detailed(detail) => &detail.depends,
        }
    }

    pub fn sources(&self) -> &[String] {
        match self {
            Self::Command(_) => &[],
            Self::Detailed(detail) => &detail.sources,
        }
    }

    pub fn description(&self) -> Option<&str> {
        match self {
            Self::Command(_) => None,
            Self::Detailed(detail) => detail.description.as_deref(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DetailedTaskConfig {
    pub run: String,
    pub description: Option<String>,
    pub depends: Vec<String>,
    pub sources: Vec<String>,
    pub env: BTreeMap<String, String>,
    pub dir: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SettingsConfig {
    pub auto_install: Option<bool>,
    pub legacy_files: Option<bool>,
    pub offline: Option<bool>,
}

impl VitaConfig {
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        let raw = fs::read_to_string(path).map_err(|source| ConfigError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        toml::from_str(&raw).map_err(|source| ConfigError::TomlParse {
            path: path.to_path_buf(),
            source: Box::new(source),
        })
    }

    pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|source| ConfigError::Io {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let rendered = toml::to_string_pretty(self)?;
        fs::write(path, rendered).map_err(|source| ConfigError::Io {
            path: path.to_path_buf(),
            source,
        })
    }
}

pub fn upsert_tool_in_file(path: &Path, tool: &str, version: &str) -> Result<(), ConfigError> {
    let mut config = if path.exists() {
        VitaConfig::load(path)?
    } else {
        VitaConfig::default()
    };
    config.tools.insert(
        tool.to_ascii_lowercase(),
        ToolVersionValue::Simple(version.to_string()),
    );
    config.save(path)
}

pub fn is_valid_tool_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

#[cfg(test)]
mod tests {
    use tempfile::tempdir;

    use super::*;

    #[test]
    fn parses_tool_specs() {
        let with_version: ToolSpec = "node@22.12.0".parse().expect("parse spec");
        assert_eq!(with_version.name, "node");
        assert_eq!(with_version.version, "22.12.0");

        let default_latest: ToolSpec = "Go".parse().expect("parse spec");
        assert_eq!(default_latest.name, "go");
        assert_eq!(default_latest.version, "latest");

        assert!("bad/name@1.0".parse::<ToolSpec>().is_err());
        assert!("@1.0".parse::<ToolSpec>().is_err());
    }

    #[test]
    fn round_trips_vita_toml_and_upserts_tools() {
        let temp = tempdir().expect("tempdir");
        let path = temp.path().join(CONFIG_FILE_NAME);

        upsert_tool_in_file(&path, "node", "22").expect("upsert node");
        upsert_tool_in_file(&path, "go", "1.23.4").expect("upsert go");

        let loaded = VitaConfig::load(&path).expect("load config");
        assert_eq!(loaded.tools["node"].version(), "22");
        assert_eq!(loaded.tools["go"].version(), "1.23.4");
    }
}

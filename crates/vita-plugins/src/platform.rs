use std::env;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::PluginError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OsKind {
    Linux,
    Macos,
    Windows,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArchKind {
    X64,
    Arm64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Platform {
    pub os: OsKind,
    pub arch: ArchKind,
}

impl Platform {
    pub fn current(tool: &str) -> Result<Self, PluginError> {
        let os = match env::consts::OS {
            "linux" => OsKind::Linux,
            "macos" => OsKind::Macos,
            "windows" => OsKind::Windows,
            other => {
                return Err(PluginError::UnsupportedPlatform {
                    tool: tool.to_string(),
                    os: other.to_string(),
                    arch: env::consts::ARCH.to_string(),
                });
            }
        };

        let arch = match env::consts::ARCH {
            "x86_64" => ArchKind::X64,
            "aarch64" => ArchKind::Arm64,
            other => {
                return Err(PluginError::UnsupportedPlatform {
                    tool: tool.to_string(),
                    os: env::consts::OS.to_string(),
                    arch: other.to_string(),
                });
            }
        };

        Ok(Self { os, arch })
    }

    pub fn key(self) -> &'static str {
        match (self.os, self.arch) {
            (OsKind::Linux, ArchKind::X64) => "linux-x64",
            (OsKind::Linux, ArchKind::Arm64) => "linux-arm64",
            (OsKind::Macos, ArchKind::X64) => "macos-x64",
            (OsKind::Macos, ArchKind::Arm64) => "macos-arm64",
            (OsKind::Windows, ArchKind::X64) => "windows-x64",
            (OsKind::Windows, ArchKind::Arm64) => "windows-arm64",
        }
    }

    pub fn all() -> [Self; 6] {
        [
            Self {
                os: OsKind::Linux,
                arch: ArchKind::X64,
            },
            Self {
                os: OsKind::Linux,
                arch: ArchKind::Arm64,
            },
            Self {
                os: OsKind::Macos,
                arch: ArchKind::X64,
            },
            Self {
                os: OsKind::Macos,
                arch: ArchKind::Arm64,
            },
            Self {
                os: OsKind::Windows,
                arch: ArchKind::X64,
            },
            Self {
                os: OsKind::Windows,
                arch: ArchKind::Arm64,
            },
        ]
    }
}

impl fmt::Display for Platform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.key())
    }
}

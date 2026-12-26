use std::env;
use std::fmt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::EnvError;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShellKind {
    Bash,
    Zsh,
    Fish,
    Pwsh,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ActivationMode {
    #[default]
    Hook,
    Shims,
}

impl ShellKind {
    pub fn all() -> [Self; 4] {
        [Self::Bash, Self::Zsh, Self::Fish, Self::Pwsh]
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bash => "bash",
            Self::Zsh => "zsh",
            Self::Fish => "fish",
            Self::Pwsh => "pwsh",
        }
    }

    pub fn detect_from_env() -> Result<Self, EnvError> {
        if let Ok(shell_path) = env::var("SHELL")
            && let Some(kind) = Self::detect_from_value(&shell_path)
        {
            return Ok(kind);
        }
        if env::var("PSModulePath").is_ok() {
            return Ok(Self::Pwsh);
        }
        Err(EnvError::ShellDetectionFailed)
    }

    pub fn detect_from_value(raw: &str) -> Option<Self> {
        let name = Path::new(raw)
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or(raw)
            .trim()
            .to_ascii_lowercase();

        match name.as_str() {
            "bash" | "bash.exe" => Some(Self::Bash),
            "zsh" | "zsh.exe" => Some(Self::Zsh),
            "fish" | "fish.exe" => Some(Self::Fish),
            "pwsh" | "pwsh.exe" | "powershell" | "powershell.exe" => Some(Self::Pwsh),
            _ => None,
        }
    }

    pub fn profile_path(self, home_dir: &Path) -> PathBuf {
        match self {
            Self::Bash => home_dir.join(".bashrc"),
            Self::Zsh => home_dir.join(".zshrc"),
            Self::Fish => home_dir.join(".config").join("fish").join("config.fish"),
            Self::Pwsh => {
                if cfg!(windows) {
                    home_dir
                        .join("Documents")
                        .join("PowerShell")
                        .join("Microsoft.PowerShell_profile.ps1")
                } else {
                    home_dir
                        .join(".config")
                        .join("powershell")
                        .join("Microsoft.PowerShell_profile.ps1")
                }
            }
        }
    }

    pub fn activation_line(self, mode: ActivationMode) -> String {
        let mode_flag = match mode {
            ActivationMode::Hook => "",
            ActivationMode::Shims => " --mode shims",
        };
        match self {
            Self::Bash => format!("eval \"$(vita activate bash{mode_flag})\""),
            Self::Zsh => format!("eval \"$(vita activate zsh{mode_flag})\""),
            Self::Fish => format!("vita activate fish{mode_flag} | source"),
            Self::Pwsh => {
                format!("vita activate pwsh{mode_flag} | Out-String | Invoke-Expression")
            }
        }
    }
}

impl fmt::Display for ShellKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ShellKind {
    type Err = EnvError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        Self::detect_from_value(input).ok_or_else(|| EnvError::UnsupportedShell(input.to_string()))
    }
}

impl fmt::Display for ActivationMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Hook => f.write_str("hook"),
            Self::Shims => f.write_str("shims"),
        }
    }
}

impl FromStr for ActivationMode {
    type Err = EnvError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        match input.trim().to_ascii_lowercase().as_str() {
            "hook" => Ok(Self::Hook),
            "shims" => Ok(Self::Shims),
            _ => Err(EnvError::UnsupportedShell(input.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_shells_from_paths() {
        assert_eq!(
            ShellKind::detect_from_value("/bin/bash"),
            Some(ShellKind::Bash)
        );
        assert_eq!(
            ShellKind::detect_from_value("/usr/bin/zsh"),
            Some(ShellKind::Zsh)
        );
        assert_eq!(
            ShellKind::detect_from_value("/usr/local/bin/fish"),
            Some(ShellKind::Fish)
        );
        assert_eq!(
            ShellKind::detect_from_value("pwsh.exe"),
            Some(ShellKind::Pwsh)
        );
        assert_eq!(ShellKind::detect_from_value("/bin/tcsh"), None);
    }

    #[test]
    fn builds_activation_lines() {
        assert_eq!(
            ShellKind::Bash.activation_line(ActivationMode::Hook),
            "eval \"$(vita activate bash)\""
        );
        assert_eq!(
            ShellKind::Fish.activation_line(ActivationMode::Shims),
            "vita activate fish --mode shims | source"
        );
    }
}

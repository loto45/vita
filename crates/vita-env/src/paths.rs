use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::error::EnvError;
use crate::shell::ShellKind;

pub const VITA_BINARY_NAME: &str = if cfg!(windows) { "vita.exe" } else { "vita" };
pub const SHIM_BINARY_NAME: &str = if cfg!(windows) {
    "vita-shim.exe"
} else {
    "vita-shim"
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VitaPaths {
    pub home_dir: PathBuf,
    pub install_dir: PathBuf,
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
}

impl VitaPaths {
    pub fn from_env() -> Result<Self, EnvError> {
        Self::from_lookup(|key| env::var(key).ok())
    }

    pub fn from_lookup<F>(lookup: F) -> Result<Self, EnvError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let non_empty = |key: &str| -> Option<PathBuf> {
            lookup(key)
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
                .map(PathBuf::from)
        };

        let home_dir = non_empty("HOME")
            .or_else(|| non_empty("USERPROFILE"))
            .ok_or(EnvError::MissingHomeDirectory)?;

        let vita_home = non_empty("VITA_HOME");

        let install_dir = non_empty("VITA_INSTALL_DIR").unwrap_or_else(|| {
            if cfg!(windows) {
                non_empty("LOCALAPPDATA")
                    .unwrap_or_else(|| home_dir.join("AppData").join("Local"))
                    .join("vita")
                    .join("bin")
            } else {
                home_dir.join(".local").join("bin")
            }
        });

        let config_dir = non_empty("VITA_CONFIG_DIR")
            .or_else(|| vita_home.as_ref().map(|root| root.join("config")))
            .or_else(|| non_empty("XDG_CONFIG_HOME").map(|base| base.join("vita")))
            .unwrap_or_else(|| home_dir.join(".config").join("vita"));

        let data_dir = non_empty("VITA_DATA_DIR")
            .or_else(|| vita_home.as_ref().map(|root| root.join("data")))
            .or_else(|| non_empty("XDG_DATA_HOME").map(|base| base.join("vita")))
            .unwrap_or_else(|| home_dir.join(".local").join("share").join("vita"));

        let cache_dir = non_empty("VITA_CACHE_DIR")
            .or_else(|| vita_home.as_ref().map(|root| root.join("cache")))
            .or_else(|| non_empty("XDG_CACHE_HOME").map(|base| base.join("vita")))
            .unwrap_or_else(|| home_dir.join(".cache").join("vita"));

        Ok(Self {
            home_dir,
            install_dir,
            config_dir,
            data_dir,
            cache_dir,
        })
    }

    pub fn installs_dir(&self) -> PathBuf {
        self.data_dir.join("installs")
    }

    pub fn shims_dir(&self) -> PathBuf {
        self.data_dir.join("shims")
    }

    pub fn plugins_dir(&self) -> PathBuf {
        self.data_dir.join("plugins")
    }

    pub fn completions_dir(&self) -> PathBuf {
        self.data_dir.join("completions")
    }

    pub fn completion_file(&self, shell: ShellKind) -> PathBuf {
        let filename = match shell {
            ShellKind::Bash => "vita.bash",
            ShellKind::Zsh => "_vita",
            ShellKind::Fish => "vita.fish",
            ShellKind::Pwsh => "vita.ps1",
        };
        self.completions_dir().join(filename)
    }

    pub fn global_config_file(&self) -> PathBuf {
        self.config_dir.join("vita.toml")
    }

    pub fn trust_store_file(&self) -> PathBuf {
        self.config_dir.join("trusted.json")
    }

    pub fn vita_binary(&self) -> PathBuf {
        self.install_dir.join(VITA_BINARY_NAME)
    }

    pub fn shim_binary(&self) -> PathBuf {
        self.install_dir.join(SHIM_BINARY_NAME)
    }

    pub fn managed_directories(&self) -> Vec<PathBuf> {
        vec![
            self.install_dir.clone(),
            self.config_dir.clone(),
            self.data_dir.clone(),
            self.installs_dir(),
            self.shims_dir(),
            self.plugins_dir(),
            self.completions_dir(),
            self.cache_dir.clone(),
        ]
    }

    pub fn ensure_directories(&self) -> Result<Vec<PathBuf>, EnvError> {
        let mut created = Vec::new();
        for dir in self.managed_directories() {
            if !dir.exists() {
                fs::create_dir_all(&dir).map_err(|source| EnvError::CreateDirectory {
                    path: dir.clone(),
                    source,
                })?;
                created.push(dir);
            }
        }
        Ok(created)
    }

    pub fn contains_in_path(target: &Path, path_var: Option<&std::ffi::OsStr>) -> bool {
        let Some(raw_path) = path_var else {
            return false;
        };
        let normalized_target = canonical_or_owned(target);
        env::split_paths(raw_path).any(|entry| canonical_or_owned(&entry) == normalized_target)
    }
}

fn canonical_or_owned(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::ffi::OsString;

    use tempfile::tempdir;

    use super::*;

    fn lookup_from<'a>(map: &'a HashMap<&'a str, &'a str>) -> impl Fn(&str) -> Option<String> + 'a {
        move |key| map.get(key).map(|value| (*value).to_string())
    }

    #[test]
    fn resolves_default_xdg_paths_from_home() {
        let env_map = HashMap::from([("HOME", "/tmp/vita-home")]);
        let paths = VitaPaths::from_lookup(lookup_from(&env_map)).expect("paths should resolve");
        let base = PathBuf::from("/tmp/vita-home");

        assert_eq!(paths.config_dir, base.join(".config").join("vita"));
        assert_eq!(
            paths.data_dir,
            base.join(".local").join("share").join("vita")
        );
        assert_eq!(paths.cache_dir, base.join(".cache").join("vita"));
        assert_eq!(
            paths.installs_dir(),
            base.join(".local")
                .join("share")
                .join("vita")
                .join("installs")
        );
        assert_eq!(
            paths.shims_dir(),
            base.join(".local").join("share").join("vita").join("shims")
        );
    }

    #[test]
    fn honors_vita_home_and_explicit_overrides() {
        let env_map = HashMap::from([
            ("HOME", "/tmp/vita-home"),
            ("VITA_HOME", "/opt/vita"),
            ("VITA_CACHE_DIR", "/var/cache/vita"),
            ("VITA_INSTALL_DIR", "/usr/local/bin"),
        ]);
        let paths = VitaPaths::from_lookup(lookup_from(&env_map)).expect("paths should resolve");
        let opt = PathBuf::from("/opt/vita");

        assert_eq!(paths.install_dir, PathBuf::from("/usr/local/bin"));
        assert_eq!(paths.config_dir, opt.join("config"));
        assert_eq!(paths.data_dir, opt.join("data"));
        assert_eq!(paths.cache_dir, PathBuf::from("/var/cache/vita"));
    }

    #[test]
    fn ensures_all_managed_directories_idempotently() {
        let temp = tempdir().expect("tempdir");
        let root = temp.path().to_string_lossy().to_string();
        let env_map = HashMap::from([
            ("HOME", root.as_str()),
            ("VITA_HOME", root.as_str()),
            ("VITA_INSTALL_DIR", root.as_str()),
        ]);
        let paths = VitaPaths::from_lookup(lookup_from(&env_map)).expect("paths");

        let first = paths.ensure_directories().expect("first ensure");
        assert_ne!(first, Vec::<PathBuf>::new());

        let second = paths.ensure_directories().expect("second ensure");
        assert_eq!(second, Vec::<PathBuf>::new());
    }

    #[test]
    fn detects_path_membership() {
        let temp = tempdir().expect("tempdir");
        let joined = env::join_paths([temp.path()]).expect("join paths");
        assert!(VitaPaths::contains_in_path(temp.path(), Some(&joined)));
        assert!(!VitaPaths::contains_in_path(
            temp.path(),
            Some(&OsString::from("/nonexistent/vita/path"))
        ));
    }

    #[test]
    fn resolves_completion_files_for_all_shells() {
        let env_map = HashMap::from([("HOME", "/tmp/vita-home")]);
        let paths = VitaPaths::from_lookup(lookup_from(&env_map)).expect("paths");
        let dir = paths.completions_dir();
        assert_eq!(
            dir,
            PathBuf::from("/tmp/vita-home")
                .join(".local")
                .join("share")
                .join("vita")
                .join("completions")
        );
        assert_eq!(
            paths.completion_file(ShellKind::Bash),
            dir.join("vita.bash")
        );
        assert_eq!(paths.completion_file(ShellKind::Zsh), dir.join("_vita"));
        assert_eq!(
            paths.completion_file(ShellKind::Fish),
            dir.join("vita.fish")
        );
        assert_eq!(paths.completion_file(ShellKind::Pwsh), dir.join("vita.ps1"));
    }
}

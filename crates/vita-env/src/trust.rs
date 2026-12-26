use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::EnvError;
use crate::paths::VitaPaths;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TrustStore {
    pub trusted: BTreeSet<PathBuf>,
}

impl TrustStore {
    pub fn load(paths: &VitaPaths) -> Result<Self, EnvError> {
        let store_path = paths.trust_store_file();
        if !store_path.is_file() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(&store_path).map_err(|source| EnvError::Io {
            path: store_path.clone(),
            source,
        })?;
        serde_json::from_str(&raw).map_err(|source| EnvError::Json {
            path: store_path,
            source,
        })
    }

    pub fn save(&self, paths: &VitaPaths) -> Result<(), EnvError> {
        let store_path = paths.trust_store_file();
        if let Some(parent) = store_path.parent() {
            fs::create_dir_all(parent).map_err(|source| EnvError::CreateDirectory {
                path: parent.to_path_buf(),
                source,
            })?;
        }
        let rendered = serde_json::to_string_pretty(self).map_err(|source| EnvError::Json {
            path: store_path.clone(),
            source,
        })?;
        fs::write(&store_path, rendered).map_err(|source| EnvError::Io {
            path: store_path,
            source,
        })
    }

    pub fn trust(&mut self, dir: &Path) -> PathBuf {
        let normalized = normalize_path(dir);
        self.trusted.insert(normalized.clone());
        normalized
    }

    pub fn untrust(&mut self, dir: &Path) -> (PathBuf, bool) {
        let normalized = normalize_path(dir);
        let removed = self.trusted.remove(&normalized);
        (normalized, removed)
    }

    pub fn is_trusted(&self, path: &Path) -> bool {
        let normalized = normalize_path(path);
        normalized
            .ancestors()
            .any(|ancestor| self.trusted.contains(ancestor))
    }

    pub fn list(&self) -> Vec<PathBuf> {
        self.trusted.iter().cloned().collect()
    }
}

fn normalize_path(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use tempfile::tempdir;

    use super::*;

    fn test_paths(root: &Path) -> VitaPaths {
        let root_str = root.to_string_lossy().to_string();
        let map = HashMap::from([
            ("HOME", root_str.as_str()),
            ("VITA_HOME", root_str.as_str()),
        ]);
        VitaPaths::from_lookup(|k| map.get(k).map(|v| (*v).to_string())).expect("paths")
    }

    #[test]
    fn trusts_ancestors_persists_and_untrusts() {
        let temp = tempdir().expect("tempdir");
        let paths = test_paths(temp.path());
        let workspace = temp.path().join("workspace");
        let child = workspace.join("sub");
        fs::create_dir_all(&child).expect("mkdir");

        let mut store = TrustStore::load(&paths).expect("load empty");
        assert!(!store.is_trusted(&child));

        store.trust(&workspace);
        store.save(&paths).expect("save");

        let reloaded = TrustStore::load(&paths).expect("reload");
        assert!(reloaded.is_trusted(&workspace));
        assert!(reloaded.is_trusted(&child));

        let mut updated = reloaded;
        let (_, removed) = updated.untrust(&workspace);
        assert!(removed);
        assert!(!updated.is_trusted(&child));
    }
}

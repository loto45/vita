pub mod archive;
pub mod cache;
pub mod error;
pub mod installer;
pub mod lockfile;

pub use archive::{compute_file_sha256, extract_artifact, verify_file_sha256};
pub use cache::{
    CacheCleanReport, CacheStatus, cache_status, clean_cache, downloads_cache_dir, index_cache_dir,
    read_cached_versions, write_cached_versions,
};
pub use error::StoreError;
pub use installer::{
    InstallOutcome, InstallPlanItem, ProgressCallback, ProgressEvent, ProgressPhase,
    install_parallel, install_parallel_with_progress, install_single, install_single_with_progress,
    is_version_installed, list_installed, tool_bin_dirs_for, uninstall_version,
    version_install_dir,
};
pub use lockfile::{LOCKFILE_NAME, LOCKFILE_VERSION, LockedArtifact, LockedTool, VitaLockfile};

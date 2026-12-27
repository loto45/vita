pub mod discovery;
pub mod dotenv;
pub mod error;
pub mod hooks;
pub mod paths;
pub mod shell;
pub mod trust;

pub use discovery::{
    INSTALL_META_FILE, InstallMetadata, bin_dirs_for_install_root, discover_installed_executables,
    find_executable_in_dir, installed_tool_bin_dirs, is_executable_file,
    is_windows_executable_name, normalize_windows_shim_name, resolve_executable,
    windows_executable_candidates,
};
pub use dotenv::{load_dotenv_file, load_dotenv_files, parse_dotenv};
pub use error::EnvError;
pub use hooks::{
    HookEnvState, VITA_DIFF_ENV_VAR, render_activation_script, render_env_exports,
    render_hook_env_diff_script, render_hook_env_script,
};
pub use paths::{SHIM_BINARY_NAME, VITA_BINARY_NAME, VitaPaths};
pub use shell::{ActivationMode, ShellKind};
pub use trust::TrustStore;

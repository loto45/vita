use std::collections::BTreeMap;
use std::env;
use std::process::ExitCode;

use vita_core::{auto_install_if_trusted, resolve_environment};
use vita_env::{
    VitaPaths, installed_tool_bin_dirs, render_activation_script, render_hook_env_diff_script,
};

use crate::cli::{ActivateArgs, HookEnvArgs};

pub fn execute_activate(paths: &VitaPaths, args: &ActivateArgs) -> ExitCode {
    let script = render_activation_script(args.shell.into(), paths, args.mode.into());
    print!("{script}");
    ExitCode::SUCCESS
}

pub fn execute_hook_env(paths: &VitaPaths, version: &str, args: &HookEnvArgs) -> ExitCode {
    let (tool_dirs, env_vars) = env::current_dir()
        .ok()
        .and_then(|cwd| {
            let _ = auto_install_if_trusted(paths, version, &cwd);
            let profile = env::var("VITA_PROFILE").ok();
            resolve_environment(paths, &cwd, profile, None, Vec::new(), false).ok()
        })
        .map_or_else(
            || (installed_tool_bin_dirs(paths), BTreeMap::new()),
            |resolved| (resolved.bin_dirs, resolved.vars),
        );

    let current_env: BTreeMap<String, String> = env::vars().collect();
    let current_path = env::var_os("PATH");
    let script = render_hook_env_diff_script(
        args.shell.into(),
        paths,
        &tool_dirs,
        &env_vars,
        &current_env,
        current_path.as_deref(),
    );
    print!("{script}");
    ExitCode::SUCCESS
}

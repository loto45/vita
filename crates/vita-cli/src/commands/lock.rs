use std::env;
use std::process::ExitCode;

use vita_core::{build_http_client, install_tool_specs, lock_project};
use vita_env::VitaPaths;
use vita_plugins::PluginRegistry;

use crate::cli::{LockArgs, SyncArgs};
use crate::output::{self, Theme};

pub fn execute_lock(
    paths: &VitaPaths,
    version: &str,
    args: &LockArgs,
    json: bool,
) -> Result<ExitCode, String> {
    let cwd =
        env::current_dir().map_err(|err| format!("unable to read current directory: {err}"))?;
    let mut registry = PluginRegistry::load(&paths.plugins_dir()).map_err(|err| err.to_string())?;
    let client = build_http_client(version).map_err(|err| err.to_string())?;

    let report = lock_project(paths, &mut registry, &client, &cwd, args.all_platforms)
        .map_err(|err| err.to_string())?;

    if json {
        output::print_json(&report)?;
        return Ok(ExitCode::SUCCESS);
    }

    let theme = Theme::stdout();
    theme.step_ok(
        &format!(
            "Locked {}",
            theme.accent(&report.lockfile_path.display().to_string())
        ),
        &format!(
            "({} tools, {} platform artifacts)",
            report.tools_locked, report.artifacts_locked
        ),
    );
    Ok(ExitCode::SUCCESS)
}

pub fn execute_sync(
    paths: &VitaPaths,
    version: &str,
    args: &SyncArgs,
    json: bool,
) -> Result<ExitCode, String> {
    let cwd =
        env::current_dir().map_err(|err| format!("unable to read current directory: {err}"))?;
    let mut registry = PluginRegistry::load(&paths.plugins_dir()).map_err(|err| err.to_string())?;
    let client = build_http_client(version).map_err(|err| err.to_string())?;

    let outcomes = install_tool_specs(paths, &mut registry, &client, &cwd, &[], args.offline)
        .map_err(|err| err.to_string())?;

    if json {
        output::print_json(&outcomes)?;
        return Ok(ExitCode::SUCCESS);
    }

    let theme = Theme::stdout();
    theme.banner("sync", &format!("{} toolchain(s)", outcomes.len()));
    for outcome in &outcomes {
        let status = if outcome.already_installed {
            theme.dim("up-to-date")
        } else {
            theme.ok("installed")
        };
        let label = format!("{}@{}", outcome.tool, outcome.version);
        anstream::println!("  {} {} {}", theme.ok("✓"), theme.accent(&label), status);
    }
    Ok(ExitCode::SUCCESS)
}

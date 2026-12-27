use std::env;
use std::process::ExitCode;

use serde::Serialize;
use vita_config::{CONFIG_FILE_NAME, ToolSpec, upsert_tool_in_file};
use vita_core::{
    build_http_client, install_tool_specs_with_progress, locate_shim_binary, rebuild_shims,
    upgrade_project_tools_with_progress,
};
use vita_env::VitaPaths;
use vita_plugins::PluginRegistry;
use vita_store::{InstallOutcome, ProgressCallback, uninstall_version};

use crate::cli::{InstallArgs, UninstallArgs, UpgradeArgs, UseArgs};
use crate::output::{self, ProgressRenderer, Theme};

#[derive(Debug, Serialize)]
struct UseReport {
    config_path: std::path::PathBuf,
    tool: String,
    version: String,
    installed: Option<InstallOutcome>,
}

#[derive(Debug, Serialize)]
struct UninstallReport {
    tool: String,
    version: String,
    removed_path: std::path::PathBuf,
}

pub fn execute_install(
    paths: &VitaPaths,
    version: &str,
    args: &InstallArgs,
    json: bool,
) -> Result<ExitCode, String> {
    let cwd =
        env::current_dir().map_err(|err| format!("unable to read current directory: {err}"))?;
    let specs = parse_specs(&args.tools)?;
    let mut registry = PluginRegistry::load(&paths.plugins_dir()).map_err(|err| err.to_string())?;
    let client = build_http_client(version).map_err(|err| err.to_string())?;

    let renderer = ProgressRenderer::new(json);
    let callback = |event: &vita_store::ProgressEvent| renderer.handle(event);
    let progress: Option<&ProgressCallback<'_>> = renderer.is_enabled().then_some(&callback as _);
    let result = install_tool_specs_with_progress(
        paths,
        &mut registry,
        &client,
        &cwd,
        &specs,
        args.offline,
        progress,
    );
    renderer.finish();
    let outcomes = result.map_err(|err| err.to_string())?;

    if json {
        output::print_json(&outcomes)?;
        return Ok(ExitCode::SUCCESS);
    }

    let theme = Theme::stdout();
    for outcome in &outcomes {
        let status = if outcome.already_installed {
            theme.dim("already installed")
        } else if outcome.from_cache {
            theme.ok("installed (cached)")
        } else {
            theme.ok("installed")
        };
        let label = format!("{}@{}", outcome.tool, outcome.version);
        anstream::println!(
            "  {} {} {} {}",
            theme.ok("✓"),
            theme.accent(&label),
            status,
            theme.dim(&format!("→ {}", outcome.install_dir.display()))
        );
    }

    Ok(ExitCode::SUCCESS)
}

pub fn execute_uninstall(
    paths: &VitaPaths,
    args: &UninstallArgs,
    json: bool,
) -> Result<ExitCode, String> {
    let spec: ToolSpec = args
        .tool
        .parse()
        .map_err(|err: vita_config::ConfigError| err.to_string())?;
    let removed_path =
        uninstall_version(paths, &spec.name, &spec.version).map_err(|err| err.to_string())?;

    if locate_shim_binary(paths).is_some() {
        let _ = rebuild_shims(paths);
    }

    let report = UninstallReport {
        tool: spec.name,
        version: spec.version,
        removed_path,
    };

    if json {
        output::print_json(&report)?;
        return Ok(ExitCode::SUCCESS);
    }

    let theme = Theme::stdout();
    let label = format!("{}@{}", report.tool, report.version);
    theme.step_ok(
        &format!("Uninstalled {}", theme.accent(&label)),
        &report.removed_path.display().to_string(),
    );
    Ok(ExitCode::SUCCESS)
}

pub fn execute_use(
    paths: &VitaPaths,
    version: &str,
    args: &UseArgs,
    json: bool,
) -> Result<ExitCode, String> {
    let spec: ToolSpec = args
        .tool
        .parse()
        .map_err(|err: vita_config::ConfigError| err.to_string())?;
    let cwd =
        env::current_dir().map_err(|err| format!("unable to read current directory: {err}"))?;
    let config_path = if args.global {
        paths.global_config_file()
    } else {
        cwd.join(CONFIG_FILE_NAME)
    };

    let installed = if args.no_install {
        None
    } else {
        let mut registry =
            PluginRegistry::load(&paths.plugins_dir()).map_err(|err| err.to_string())?;
        let client = build_http_client(version).map_err(|err| err.to_string())?;
        let renderer = ProgressRenderer::new(json);
        let callback = |event: &vita_store::ProgressEvent| renderer.handle(event);
        let progress: Option<&ProgressCallback<'_>> =
            renderer.is_enabled().then_some(&callback as _);
        let result = install_tool_specs_with_progress(
            paths,
            &mut registry,
            &client,
            &cwd,
            std::slice::from_ref(&spec),
            args.offline,
            progress,
        );
        renderer.finish();
        result.map_err(|err| err.to_string())?.into_iter().next()
    };

    upsert_tool_in_file(&config_path, &spec.name, &spec.version).map_err(|err| err.to_string())?;

    let report = UseReport {
        config_path,
        tool: spec.name,
        version: spec.version,
        installed,
    };

    if json {
        output::print_json(&report)?;
        return Ok(ExitCode::SUCCESS);
    }

    let theme = Theme::stdout();
    let label = format!("{}@{}", report.tool, report.version);
    theme.step_ok(
        &format!("Pinned {}", theme.accent(&label)),
        &format!("in {}", report.config_path.display()),
    );
    if let Some(outcome) = &report.installed {
        theme.step_info(
            "Active binary root",
            &outcome.install_dir.display().to_string(),
        );
    }

    Ok(ExitCode::SUCCESS)
}

pub fn execute_upgrade(
    paths: &VitaPaths,
    version: &str,
    args: &UpgradeArgs,
    json: bool,
) -> Result<ExitCode, String> {
    let cwd =
        env::current_dir().map_err(|err| format!("unable to read current directory: {err}"))?;
    let mut registry = PluginRegistry::load(&paths.plugins_dir()).map_err(|err| err.to_string())?;
    let client = build_http_client(version).map_err(|err| err.to_string())?;

    let renderer = ProgressRenderer::new(json);
    let callback = |event: &vita_store::ProgressEvent| renderer.handle(event);
    let progress: Option<&ProgressCallback<'_>> = renderer.is_enabled().then_some(&callback as _);
    let result = upgrade_project_tools_with_progress(
        paths,
        &mut registry,
        &client,
        &cwd,
        &args.tools,
        args.offline,
        progress,
    );
    renderer.finish();
    let items = result.map_err(|err| err.to_string())?;

    if json {
        output::print_json(&items)?;
        return Ok(ExitCode::SUCCESS);
    }

    let theme = Theme::stdout();
    for item in &items {
        let prev = item.previous.as_deref().unwrap_or("none");
        let badge = if item.upgraded {
            theme.ok("upgraded")
        } else {
            theme.dim("up-to-date")
        };
        anstream::println!(
            "  {} {} {} {} → {} [{}]",
            theme.ok("✓"),
            theme.bold(&item.tool),
            theme.dim(&format!("({})", item.requested)),
            theme.dim(prev),
            theme.accent(&item.resolved),
            badge
        );
    }

    Ok(ExitCode::SUCCESS)
}

fn parse_specs(raw: &[String]) -> Result<Vec<ToolSpec>, String> {
    raw.iter()
        .map(|entry| entry.parse::<ToolSpec>().map_err(|err| err.to_string()))
        .collect()
}

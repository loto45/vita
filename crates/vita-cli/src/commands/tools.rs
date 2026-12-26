use std::env;
use std::process::ExitCode;

use serde::Serialize;
use vita_config::{ConfigSource, ToolSpec};
use vita_core::{build_http_client, current_tools_status, fetch_remote_versions, which_binary};
use vita_env::VitaPaths;
use vita_plugins::PluginRegistry;
use vita_store::list_installed;

use crate::cli::{CurrentArgs, LsRemoteArgs, WhichArgs};
use crate::output::{self, Theme};

#[derive(Debug, Serialize)]
struct WhichReport {
    binary: String,
    path: std::path::PathBuf,
}

pub fn execute_ls(paths: &VitaPaths, json: bool) -> Result<ExitCode, String> {
    let installed = list_installed(paths);

    if json {
        output::print_json(&installed)?;
        return Ok(ExitCode::SUCCESS);
    }

    let theme = Theme::stdout();
    if installed.is_empty() {
        theme.step_info("No toolchains installed yet", "");
        return Ok(ExitCode::SUCCESS);
    }

    for (tool, versions) in installed {
        for version in versions {
            anstream::println!("  {:<14} {}", theme.bold(&tool), theme.accent(&version));
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub fn execute_ls_remote(
    paths: &VitaPaths,
    version: &str,
    args: &LsRemoteArgs,
    json: bool,
) -> Result<ExitCode, String> {
    let mut registry = PluginRegistry::load(&paths.plugins_dir()).map_err(|err| err.to_string())?;
    let client = build_http_client(version).map_err(|err| err.to_string())?;
    let mut versions =
        fetch_remote_versions(paths, &mut registry, &client, &args.tool, args.offline)
            .map_err(|err| err.to_string())?;

    if !args.all {
        versions.retain(|item| !item.prerelease);
    }

    if let Some(limit) = args.limit
        && versions.len() > limit
    {
        let start = versions.len() - limit;
        versions = versions.split_off(start);
    }

    if json {
        output::print_json(&versions)?;
        return Ok(ExitCode::SUCCESS);
    }

    let theme = Theme::stdout();
    for item in &versions {
        if let Some(lts) = &item.lts {
            anstream::println!(
                "{} {}",
                theme.accent(&item.version),
                theme.ok(&format!("(LTS: {lts})"))
            );
        } else {
            anstream::println!("{}", item.version);
        }
    }
    Ok(ExitCode::SUCCESS)
}

pub fn execute_current(
    paths: &VitaPaths,
    args: &CurrentArgs,
    json: bool,
) -> Result<ExitCode, String> {
    let cwd =
        env::current_dir().map_err(|err| format!("unable to read current directory: {err}"))?;
    let statuses =
        current_tools_status(paths, &cwd, args.profile.clone()).map_err(|err| err.to_string())?;

    if json {
        output::print_json(&statuses)?;
        return Ok(ExitCode::SUCCESS);
    }

    let theme = Theme::stdout();
    if statuses.is_empty() {
        theme.step_info("No tools active in", &cwd.display().to_string());
        return Ok(ExitCode::SUCCESS);
    }

    for item in &statuses {
        let active = match &item.resolved {
            Some(ver) => theme.ok(ver),
            None => theme.warn("missing (run 'vita install')"),
        };
        anstream::println!(
            "  {} {:<12} {} {:<10} {} {}",
            if item.installed {
                theme.ok("✓")
            } else {
                theme.warn("!")
            },
            theme.bold(&item.name),
            theme.dim("req:"),
            theme.accent(&item.requested),
            active,
            theme.dim(&format!("({})", format_source(&item.source)))
        );
    }
    Ok(ExitCode::SUCCESS)
}

pub fn execute_which(paths: &VitaPaths, args: &WhichArgs, json: bool) -> Result<ExitCode, String> {
    let cwd =
        env::current_dir().map_err(|err| format!("unable to read current directory: {err}"))?;
    let overrides: Vec<ToolSpec> = args
        .tools
        .iter()
        .map(|entry| entry.parse::<ToolSpec>().map_err(|err| err.to_string()))
        .collect::<Result<Vec<_>, _>>()?;

    let path = which_binary(paths, &cwd, &args.binary, overrides).map_err(|err| err.to_string())?;

    if json {
        output::print_json(&WhichReport {
            binary: args.binary.clone(),
            path,
        })?;
        return Ok(ExitCode::SUCCESS);
    }

    println!("{}", path.display());
    Ok(ExitCode::SUCCESS)
}

fn format_source(source: &ConfigSource) -> String {
    match source {
        ConfigSource::VitaToml(path)
        | ConfigSource::MiseToml(path)
        | ConfigSource::ToolVersions(path)
        | ConfigSource::LegacyFile(path)
        | ConfigSource::FileDirective(path)
        | ConfigSource::GlobalConfig(path) => path.display().to_string(),
        ConfigSource::CliOverride => "cli".to_string(),
    }
}

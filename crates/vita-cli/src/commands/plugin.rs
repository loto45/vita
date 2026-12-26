use std::process::ExitCode;

use serde::Serialize;
use vita_core::build_http_client;
use vita_env::VitaPaths;
use vita_plugins::{BackendSource, PluginRegistry, search_community_plugins};

use crate::cli::{PluginAction, PluginArgs};
use crate::output::{self, Theme};

#[derive(Debug, Serialize)]
struct PluginPathReport {
    name: String,
    path: std::path::PathBuf,
}

pub fn execute(
    paths: &VitaPaths,
    version: &str,
    args: &PluginArgs,
    json: bool,
) -> Result<ExitCode, String> {
    let mut registry = PluginRegistry::load(&paths.plugins_dir()).map_err(|err| err.to_string())?;
    let theme = Theme::stdout();

    match &args.action {
        PluginAction::Ls => {
            let list = registry.list();
            if json {
                output::print_json(&list)?;
                return Ok(ExitCode::SUCCESS);
            }
            for item in list {
                let kind = match item.source {
                    BackendSource::Native => theme.ok("native "),
                    BackendSource::BuiltinCatalog => theme.accent("catalog"),
                    BackendSource::DeclarativeToml(_) => theme.warn("toml   "),
                    BackendSource::LuaVfox(_) => theme.brand("lua    "),
                };
                anstream::println!(
                    "  {:<12} [{}]  {}",
                    theme.bold(&item.name),
                    kind,
                    theme.dim(&item.description)
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        PluginAction::Search { query } => {
            let client = build_http_client(version).map_err(|err| err.to_string())?;
            let entries = search_community_plugins(&client, query.as_deref())
                .map_err(|err| err.to_string())?;
            if json {
                output::print_json(&entries)?;
                return Ok(ExitCode::SUCCESS);
            }
            if entries.is_empty() {
                theme.step_warn("No community plugins matched", "");
                return Ok(ExitCode::SUCCESS);
            }
            for entry in entries {
                anstream::println!(
                    "  {:<16} {} {}",
                    theme.accent(&entry.name),
                    entry.desc,
                    theme.dim(&format!("({})", entry.homepage))
                );
            }
            Ok(ExitCode::SUCCESS)
        }
        PluginAction::Add { source } => {
            let client = build_http_client(version).map_err(|err| err.to_string())?;
            let info = registry
                .add_from_source(source, &client)
                .map_err(|err| err.to_string())?;
            if json {
                output::print_json(&info)?;
                return Ok(ExitCode::SUCCESS);
            }
            theme.step_ok(
                &format!("Added plugin {}", theme.accent(&info.name)),
                &info.description,
            );
            Ok(ExitCode::SUCCESS)
        }
        PluginAction::Remove { name } => {
            let path = registry.remove(name).map_err(|err| err.to_string())?;
            let report = PluginPathReport {
                name: name.clone(),
                path,
            };
            if json {
                output::print_json(&report)?;
                return Ok(ExitCode::SUCCESS);
            }
            theme.step_ok(
                &format!("Removed plugin {}", theme.accent(&report.name)),
                &report.path.display().to_string(),
            );
            Ok(ExitCode::SUCCESS)
        }
        PluginAction::New { name, dir } => {
            let path = registry
                .scaffold_plugin(name, dir.as_deref())
                .map_err(|err| err.to_string())?;
            let report = PluginPathReport {
                name: name.clone(),
                path,
            };
            if json {
                output::print_json(&report)?;
                return Ok(ExitCode::SUCCESS);
            }
            theme.step_ok(
                "Created plugin manifest",
                &report.path.display().to_string(),
            );
            Ok(ExitCode::SUCCESS)
        }
    }
}

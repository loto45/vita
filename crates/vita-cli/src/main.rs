mod cli;
mod commands;
mod output;

use std::process::ExitCode;

use clap::Parser;
use vita_env::VitaPaths;

use crate::cli::{Cli, Commands};

fn main() -> ExitCode {
    let cli = Cli::parse();
    let json = cli.json;

    match dispatch(cli) {
        Ok(code) => code,
        Err(message) => {
            output::print_error(json, &message);
            ExitCode::from(1)
        }
    }
}

fn dispatch(cli: Cli) -> Result<ExitCode, String> {
    let paths = VitaPaths::from_env().map_err(|err| err.to_string())?;
    let version = env!("CARGO_PKG_VERSION");

    match cli.command {
        Commands::Setup(args) => commands::setup::execute(&paths, &args, cli.json),
        Commands::Activate(args) => Ok(commands::activate::execute_activate(&paths, &args)),
        Commands::HookEnv(args) => Ok(commands::activate::execute_hook_env(&paths, version, &args)),
        Commands::Shims(args) => commands::shims::execute(&paths, &args, cli.json),
        Commands::Doctor => commands::doctor::execute(&paths, version, cli.json),
        Commands::Paths => commands::paths::execute(&paths, cli.json),
        Commands::SelfUpdate(args) => {
            commands::self_update::execute(&paths, version, &args, cli.json)
        }
        Commands::Implode(args) => commands::implode::execute(&paths, &args, cli.json),
        Commands::Init(args) => commands::init::execute(&args, cli.json),
        Commands::Install(args) => {
            commands::install::execute_install(&paths, version, &args, cli.json)
        }
        Commands::Uninstall(args) => commands::install::execute_uninstall(&paths, &args, cli.json),
        Commands::Use(args) => commands::install::execute_use(&paths, version, &args, cli.json),
        Commands::Upgrade(args) => {
            commands::install::execute_upgrade(&paths, version, &args, cli.json)
        }
        Commands::Ls => commands::tools::execute_ls(&paths, cli.json),
        Commands::LsRemote(args) => {
            commands::tools::execute_ls_remote(&paths, version, &args, cli.json)
        }
        Commands::Current(args) => commands::tools::execute_current(&paths, &args, cli.json),
        Commands::Which(args) => commands::tools::execute_which(&paths, &args, cli.json),
        Commands::Exec(args) => commands::exec::execute(&paths, &args),
        Commands::Run(args) => commands::run::execute_run(&paths, &args, cli.json),
        Commands::Tasks => commands::run::execute_tasks(&paths, cli.json),
        Commands::Env(args) => commands::env_cmd::execute(&paths, &args, cli.json),
        Commands::Trust(args) => commands::trust::execute(&paths, &args, cli.json),
        Commands::Lock(args) => commands::lock::execute_lock(&paths, version, &args, cli.json),
        Commands::Sync(args) => commands::lock::execute_sync(&paths, version, &args, cli.json),
        Commands::Cache(args) => commands::cache::execute(&paths, &args, cli.json),
        Commands::Plugin(args) => commands::plugin::execute(&paths, version, &args, cli.json),
        Commands::Completion(args) => commands::completion::execute(&paths, &args, cli.json),
    }
}

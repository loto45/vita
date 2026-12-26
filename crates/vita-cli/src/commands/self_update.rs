use std::process::ExitCode;

use vita_core::{SelfUpdateOptions, run_self_update};
use vita_env::VitaPaths;

use crate::cli::SelfUpdateArgs;
use crate::output;

pub fn execute(
    paths: &VitaPaths,
    version: &str,
    args: &SelfUpdateArgs,
    json: bool,
) -> Result<ExitCode, String> {
    let mut options = SelfUpdateOptions::default();
    if let Some(repo) = &args.repo {
        options.repo.clone_from(repo);
    }
    options.target_version.clone_from(&args.version);
    options.check_only = args.check;

    let report = run_self_update(paths, version, &options).map_err(|err| err.to_string())?;

    if json {
        output::print_json(&report)?;
        return Ok(ExitCode::SUCCESS);
    }

    if report.updated {
        println!(
            "Updated vita from {} to {} (sha256 verified)",
            report.current_version, report.latest_version
        );
        for binary in &report.installed_binaries {
            println!("  installed: {}", binary.display());
        }
    } else if report.update_available {
        println!(
            "Update available: {} -> {} (asset: {})",
            report.current_version, report.latest_version, report.asset_name
        );
    } else {
        println!("vita {} is already up to date", report.current_version);
    }

    Ok(ExitCode::SUCCESS)
}

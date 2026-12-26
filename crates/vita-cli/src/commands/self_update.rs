use std::process::ExitCode;

use vita_core::{SelfUpdateOptions, run_self_update};
use vita_env::VitaPaths;

use crate::cli::SelfUpdateArgs;
use crate::output::{self, Theme};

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

    let theme = Theme::stdout();
    if report.updated {
        theme.banner(
            "self-update",
            &format!("v{} → v{}", report.current_version, report.latest_version),
        );
        theme.step_ok("SHA-256 verified", &report.asset_name);
        for binary in &report.installed_binaries {
            theme.step_ok("Installed", &binary.display().to_string());
        }
    } else if report.update_available {
        theme.step_info(
            &format!(
                "Update available: {} → {}",
                theme.dim(&report.current_version),
                theme.accent(&report.latest_version)
            ),
            &report.asset_name,
        );
    } else {
        theme.step_ok(
            &format!(
                "vita {} is already up to date",
                theme.accent(&report.current_version)
            ),
            "",
        );
    }

    Ok(ExitCode::SUCCESS)
}

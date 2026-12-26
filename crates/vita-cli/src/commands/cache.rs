use std::env;
use std::process::ExitCode;

use vita_core::prune_unused_versions;
use vita_env::VitaPaths;
use vita_store::{cache_status, clean_cache};

use crate::cli::{CacheAction, CacheArgs};
use crate::output::{self, Theme};

pub fn execute(paths: &VitaPaths, args: &CacheArgs, json: bool) -> Result<ExitCode, String> {
    let theme = Theme::stdout();

    match args.action {
        CacheAction::Status => {
            let status = cache_status(paths);
            if json {
                output::print_json(&status)?;
                return Ok(ExitCode::SUCCESS);
            }
            theme.banner("cache", &status.cache_dir.display().to_string());
            anstream::println!(
                "  {:<20} {}",
                theme.dim("Downloads cache"),
                theme.accent(&format!("{} bytes", status.downloads_bytes))
            );
            anstream::println!(
                "  {:<20} {}",
                theme.dim("Index cache"),
                theme.accent(&format!("{} bytes", status.index_bytes))
            );
            anstream::println!(
                "  {:<20} {} {}",
                theme.dim("Installed runtimes"),
                theme.accent(&format!("{} bytes", status.installs_bytes)),
                theme.dim(&format!("({} versions)", status.installed_versions))
            );
            Ok(ExitCode::SUCCESS)
        }
        CacheAction::Clean => {
            let report = clean_cache(paths).map_err(|err| err.to_string())?;
            if json {
                output::print_json(&report)?;
                return Ok(ExitCode::SUCCESS);
            }
            theme.step_ok(
                &format!("Cleaned {} cached file(s)", report.removed_files),
                &format!("freed {} bytes", report.removed_bytes),
            );
            Ok(ExitCode::SUCCESS)
        }
        CacheAction::Prune { dry_run } => {
            let cwd = env::current_dir()
                .map_err(|err| format!("unable to read current directory: {err}"))?;
            let report =
                prune_unused_versions(paths, &cwd, dry_run).map_err(|err| err.to_string())?;
            if json {
                output::print_json(&report)?;
                return Ok(ExitCode::SUCCESS);
            }
            let verb = if report.dry_run {
                "Would remove"
            } else {
                "Removed"
            };
            if report.removed.is_empty() {
                theme.step_ok(
                    "No unused toolchain versions to prune",
                    &format!("kept {}", report.kept),
                );
            } else {
                for entry in &report.removed {
                    theme.step_ok(verb, &format!("{}@{}", entry.tool, entry.version));
                }
                theme.step_info("Kept active versions", &report.kept.to_string());
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

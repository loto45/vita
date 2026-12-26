use std::env;
use std::process::ExitCode;

use vita_core::prune_unused_versions;
use vita_env::VitaPaths;
use vita_store::{cache_status, clean_cache};

use crate::cli::{CacheAction, CacheArgs};
use crate::output;

pub fn execute(paths: &VitaPaths, args: &CacheArgs, json: bool) -> Result<ExitCode, String> {
    match args.action {
        CacheAction::Status => {
            let status = cache_status(paths);
            if json {
                output::print_json(&status)?;
                return Ok(ExitCode::SUCCESS);
            }
            println!("Cache directory:    {}", status.cache_dir.display());
            println!("Downloads cache:    {} bytes", status.downloads_bytes);
            println!("Index cache:        {} bytes", status.index_bytes);
            println!(
                "Installed runtimes: {} bytes ({} versions)",
                status.installs_bytes, status.installed_versions
            );
            Ok(ExitCode::SUCCESS)
        }
        CacheAction::Clean => {
            let report = clean_cache(paths).map_err(|err| err.to_string())?;
            if json {
                output::print_json(&report)?;
                return Ok(ExitCode::SUCCESS);
            }
            println!(
                "Cleaned {} cached file(s), freed {} bytes",
                report.removed_files, report.removed_bytes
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
                println!(
                    "No unused toolchain versions to prune (kept {}).",
                    report.kept
                );
            } else {
                for entry in &report.removed {
                    println!("  {verb}: {}@{}", entry.tool, entry.version);
                }
                println!("Kept {} active version(s).", report.kept);
            }
            Ok(ExitCode::SUCCESS)
        }
    }
}

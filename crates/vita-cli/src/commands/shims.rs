use std::fs;
use std::process::ExitCode;

use serde::Serialize;
use vita_core::rebuild_shims;
use vita_env::VitaPaths;

use crate::cli::ShimsArgs;
use crate::output::{self, Theme};

#[derive(Debug, Serialize)]
struct ShimsListing {
    shims_dir: std::path::PathBuf,
    shims: Vec<String>,
}

pub fn execute(paths: &VitaPaths, args: &ShimsArgs, json: bool) -> Result<ExitCode, String> {
    let theme = Theme::stdout();

    if args.rebuild {
        let report = rebuild_shims(paths).map_err(|err| err.to_string())?;
        if json {
            output::print_json(&report)?;
            return Ok(ExitCode::SUCCESS);
        }
        theme.banner("shims", &report.shims_dir.display().to_string());
        theme.step_ok(
            "Rebuilt shims",
            &format!(
                "created: {}, removed: {}, total: {}",
                report.created.len(),
                report.removed.len(),
                report.total
            ),
        );
        return Ok(ExitCode::SUCCESS);
    }

    let shims_dir = paths.shims_dir();
    let mut shims = Vec::new();
    if let Ok(entries) = fs::read_dir(&shims_dir) {
        for entry in entries.filter_map(Result::ok) {
            if let Some(name) = entry.file_name().to_str() {
                shims.push(name.to_string());
            }
        }
    }
    shims.sort();

    if json {
        output::print_json(&ShimsListing { shims_dir, shims })?;
        return Ok(ExitCode::SUCCESS);
    }

    theme.banner("shims", &shims_dir.display().to_string());
    if shims.is_empty() {
        theme.step_info("No shims installed", "");
    } else {
        for shim in shims {
            anstream::println!("  {} {}", theme.ok("✓"), theme.accent(&shim));
        }
    }
    Ok(ExitCode::SUCCESS)
}

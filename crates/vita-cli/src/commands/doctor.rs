use std::process::ExitCode;

use vita_core::{CheckStatus, run_doctor};
use vita_env::VitaPaths;

use crate::output::{self, Theme};

pub fn execute(paths: &VitaPaths, version: &str, json: bool) -> Result<ExitCode, String> {
    let report = run_doctor(paths, version);

    if json {
        output::print_json(&report)?;
    } else {
        let theme = Theme::stdout();
        let meta = match &report.target {
            Some(target) => format!(
                "v{} ({}/{}, {target})",
                report.version, report.os, report.arch
            ),
            None => format!("v{} ({}/{})", report.version, report.os, report.arch),
        };
        theme.banner("doctor", &meta);
        anstream::println!();

        for check in &report.checks {
            let badge = match check.status {
                CheckStatus::Ok => theme.ok("✓ OK  "),
                CheckStatus::Warn => theme.warn("! WARN"),
                CheckStatus::Fail => theme.err("✗ FAIL"),
            };
            anstream::println!(
                "  {badge}  {} {}",
                theme.bold(&check.label),
                theme.dim(&check.message)
            );
            if let Some(hint) = &check.hint {
                anstream::println!("          {} {}", theme.accent("→"), theme.dim(hint));
            }
        }
    }

    if report.healthy {
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(ExitCode::from(1))
    }
}

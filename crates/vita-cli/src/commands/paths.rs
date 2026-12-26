use std::process::ExitCode;

use serde::Serialize;
use vita_env::VitaPaths;

use crate::output::{self, Theme};

#[derive(Debug, Serialize)]
struct PathsSummary<'a> {
    install_dir: &'a std::path::Path,
    config_dir: &'a std::path::Path,
    data_dir: &'a std::path::Path,
    cache_dir: &'a std::path::Path,
    installs_dir: std::path::PathBuf,
    shims_dir: std::path::PathBuf,
    plugins_dir: std::path::PathBuf,
    global_config: std::path::PathBuf,
}

pub fn execute(paths: &VitaPaths, json: bool) -> Result<ExitCode, String> {
    let summary = PathsSummary {
        install_dir: &paths.install_dir,
        config_dir: &paths.config_dir,
        data_dir: &paths.data_dir,
        cache_dir: &paths.cache_dir,
        installs_dir: paths.installs_dir(),
        shims_dir: paths.shims_dir(),
        plugins_dir: paths.plugins_dir(),
        global_config: paths.global_config_file(),
    };

    if json {
        output::print_json(&summary)?;
        return Ok(ExitCode::SUCCESS);
    }

    let theme = Theme::stdout();
    theme.banner("paths", "");
    let rows = [
        ("install_dir", summary.install_dir.display().to_string()),
        ("config_dir", summary.config_dir.display().to_string()),
        ("data_dir", summary.data_dir.display().to_string()),
        ("cache_dir", summary.cache_dir.display().to_string()),
        ("installs_dir", summary.installs_dir.display().to_string()),
        ("shims_dir", summary.shims_dir.display().to_string()),
        ("plugins_dir", summary.plugins_dir.display().to_string()),
        ("global_config", summary.global_config.display().to_string()),
    ];
    for (label, value) in rows {
        anstream::println!("  {:<15} {}", theme.dim(label), theme.accent(&value));
    }
    Ok(ExitCode::SUCCESS)
}

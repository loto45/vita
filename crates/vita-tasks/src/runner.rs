use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use serde::Serialize;
use vita_config::TaskConfig;

use crate::cache::{compute_task_fingerprint, is_task_cache_hit, save_task_fingerprint};
use crate::dag::build_execution_waves;
use crate::error::TaskError;

#[derive(Debug, Clone)]
pub struct TaskRunOptions {
    pub workdir: PathBuf,
    pub env: BTreeMap<String, String>,
    pub path_env: Option<OsString>,
    pub cache_dir: PathBuf,
    pub force: bool,
    pub dry_run: bool,
    pub capture_output: bool,
    pub extra_args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskRunEntry {
    pub name: String,
    pub command: String,
    pub cached: bool,
    pub dry_run: bool,
    pub duration_ms: u128,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TaskRunReport {
    pub target: String,
    pub waves: Vec<Vec<String>>,
    pub entries: Vec<TaskRunEntry>,
}

pub fn run_task_graph(
    tasks: &BTreeMap<String, TaskConfig>,
    target: &str,
    options: &TaskRunOptions,
) -> Result<TaskRunReport, TaskError> {
    let waves = build_execution_waves(tasks, target)?;
    let mut entries = Vec::new();

    for wave in &waves {
        let wave_results: Vec<Result<TaskRunEntry, TaskError>> = std::thread::scope(|scope| {
            let handles: Vec<_> = wave
                .iter()
                .map(|task_name| {
                    let task = &tasks[task_name];
                    let extra = if task_name == target {
                        options.extra_args.as_slice()
                    } else {
                        &[]
                    };
                    scope.spawn(move || run_single_task(task_name, task, options, extra))
                })
                .collect();

            handles
                .into_iter()
                .map(|handle| {
                    handle.join().unwrap_or_else(|_| {
                        Err(TaskError::Execution {
                            task: target.to_string(),
                            message: "task worker thread panicked".to_string(),
                        })
                    })
                })
                .collect()
        });

        for result in wave_results {
            entries.push(result?);
        }
    }

    Ok(TaskRunReport {
        target: target.to_string(),
        waves,
        entries,
    })
}

fn run_single_task(
    name: &str,
    task: &TaskConfig,
    options: &TaskRunOptions,
    extra_args: &[String],
) -> Result<TaskRunEntry, TaskError> {
    let start = Instant::now();
    let task_workdir = match task {
        TaskConfig::Detailed(detail) => match &detail.dir {
            Some(subdir) => options.workdir.join(subdir),
            None => options.workdir.clone(),
        },
        TaskConfig::Command(_) => options.workdir.clone(),
    };

    let mut effective_env = options.env.clone();
    if let TaskConfig::Detailed(detail) = task {
        for (key, value) in &detail.env {
            effective_env.insert(key.clone(), value.clone());
        }
    }

    let full_command = if extra_args.is_empty() {
        task.command().to_string()
    } else {
        format!("{} {}", task.command(), shell_join_args(extra_args))
    };

    let fingerprint = compute_task_fingerprint(
        name,
        &full_command,
        &task_workdir,
        &effective_env,
        task.sources(),
    )?;

    if !options.force
        && let Some(fp) = &fingerprint
        && is_task_cache_hit(&options.cache_dir, &task_workdir, name, fp)
    {
        return Ok(TaskRunEntry {
            name: name.to_string(),
            command: full_command,
            cached: true,
            dry_run: options.dry_run,
            duration_ms: start.elapsed().as_millis(),
        });
    }

    if options.dry_run {
        return Ok(TaskRunEntry {
            name: name.to_string(),
            command: full_command,
            cached: false,
            dry_run: true,
            duration_ms: start.elapsed().as_millis(),
        });
    }

    execute_shell_command(
        name,
        &full_command,
        &task_workdir,
        &effective_env,
        options.path_env.as_deref(),
        options.capture_output,
    )?;

    if let Some(fp) = &fingerprint {
        save_task_fingerprint(&options.cache_dir, &task_workdir, name, fp)?;
    }

    Ok(TaskRunEntry {
        name: name.to_string(),
        command: full_command,
        cached: false,
        dry_run: false,
        duration_ms: start.elapsed().as_millis(),
    })
}

fn execute_shell_command(
    task_name: &str,
    command_line: &str,
    workdir: &Path,
    env_vars: &BTreeMap<String, String>,
    path_env: Option<&std::ffi::OsStr>,
    capture_output: bool,
) -> Result<(), TaskError> {
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let mut command = Command::new("cmd");
        command
            .args(["/D", "/S", "/C"])
            .raw_arg(format!("\"{command_line}\""));
        command
    };

    #[cfg(not(windows))]
    let mut cmd = {
        let mut command = Command::new("sh");
        command.args(["-c", command_line]);
        command
    };

    cmd.current_dir(workdir);
    if let Some(path_val) = path_env {
        cmd.env("PATH", path_val);
    }
    for (key, value) in env_vars {
        cmd.env(key, value);
    }

    let status = if capture_output {
        cmd.output()
            .map_err(|err| TaskError::Execution {
                task: task_name.to_string(),
                message: err.to_string(),
            })?
            .status
    } else {
        cmd.status().map_err(|err| TaskError::Execution {
            task: task_name.to_string(),
            message: err.to_string(),
        })?
    };

    if status.success() {
        Ok(())
    } else {
        Err(TaskError::CommandFailed {
            task: task_name.to_string(),
            code: status.code().unwrap_or(1),
        })
    }
}

fn shell_join_args(args: &[String]) -> String {
    args.iter()
        .map(|arg| {
            if arg.chars().all(|ch| {
                ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '/' | ':' | '=')
            }) {
                arg.clone()
            } else {
                format!("'{}'", arg.replace('\'', "'\"'\"'"))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;
    use vita_config::DetailedTaskConfig;

    use super::*;

    #[test]
    fn runs_dag_and_uses_incremental_cache_on_second_run() {
        let temp = tempdir().expect("tempdir");
        let workdir = temp.path().join("project");
        let cache_dir = temp.path().join("cache");
        fs::create_dir_all(&workdir).expect("mkdir");
        fs::write(workdir.join("input.txt"), "v1").expect("write input");

        let marker = workdir.join("runs.log");
        let tasks = BTreeMap::from([
            (
                "prepare".to_string(),
                TaskConfig::Detailed(DetailedTaskConfig {
                    run: format!("echo prep >> \"{}\"", marker.display()),
                    sources: vec!["input.txt".to_string()],
                    ..DetailedTaskConfig::default()
                }),
            ),
            (
                "build".to_string(),
                TaskConfig::Detailed(DetailedTaskConfig {
                    run: format!("echo build >> \"{}\"", marker.display()),
                    depends: vec!["prepare".to_string()],
                    sources: vec!["input.txt".to_string()],
                    ..DetailedTaskConfig::default()
                }),
            ),
        ]);

        let opts = TaskRunOptions {
            workdir: workdir.clone(),
            env: BTreeMap::new(),
            path_env: None,
            cache_dir,
            force: false,
            dry_run: false,
            capture_output: false,
            extra_args: Vec::new(),
        };

        let first = run_task_graph(&tasks, "build", &opts).expect("first run");
        assert!(first.entries.iter().all(|e| !e.cached));

        let second = run_task_graph(&tasks, "build", &opts).expect("second run");
        assert!(second.entries.iter().all(|e| e.cached));

        fs::write(workdir.join("input.txt"), "v2").expect("update input");
        let third = run_task_graph(&tasks, "build", &opts).expect("third run");
        assert!(third.entries.iter().all(|e| !e.cached));
    }
}

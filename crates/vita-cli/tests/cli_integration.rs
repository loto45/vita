use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;
use tempfile::tempdir;

fn vita_bin() -> &'static str {
    env!("CARGO_BIN_EXE_vita")
}

#[test]
fn setup_doctor_paths_and_implode_end_to_end() {
    let temp = tempdir().expect("tempdir");
    let home = temp.path();
    let install_dir = home.join("bin");

    let paths_out = run_vita(home, home, &["--json", "paths"]);
    assert!(paths_out.status.success());
    let paths_json: Value = serde_json::from_slice(&paths_out.stdout).expect("valid json");
    assert_eq!(
        paths_json["install_dir"].as_str(),
        Some(install_dir.to_string_lossy().as_ref())
    );

    let setup_out = run_vita(home, home, &["--json", "setup", "--shell", "bash"]);
    assert!(setup_out.status.success());
    let setup_json: Value = serde_json::from_slice(&setup_out.stdout).expect("valid json");
    assert_eq!(setup_json["profile_status"].as_str(), Some("added"));

    let activate_out = run_vita(home, home, &["activate", "bash"]);
    assert!(activate_out.status.success());
    let activate_script = String::from_utf8(activate_out.stdout).expect("utf8");
    assert!(activate_script.contains("VITA_SHELL=bash"));

    let doctor_out = run_vita(home, home, &["--json", "doctor"]);
    assert!(doctor_out.status.success());
    let doctor_json: Value = serde_json::from_slice(&doctor_out.stdout).expect("valid json");
    assert_eq!(doctor_json["healthy"].as_bool(), Some(true));

    let implode_out = run_vita(home, home, &["--json", "implode", "--dry-run"]);
    assert!(implode_out.status.success());
    let implode_json: Value = serde_json::from_slice(&implode_out.stdout).expect("valid json");
    assert_eq!(implode_json["dry_run"].as_bool(), Some(true));
}

#[test]
fn init_current_plugin_which_and_exec_with_file_directive() {
    let temp = tempdir().expect("tempdir");
    let home = temp.path();
    let vita_home = home.join("vita-home");
    let project = home.join("app");
    fs::create_dir_all(&project).expect("mkdir project");
    fs::write(project.join(".nvmrc"), "22.12.0\n").expect("write nvmrc");

    assert!(
        run_vita(home, &project, &["--json", "init"])
            .status
            .success()
    );

    for version in ["22.12.0", "20.18.0"] {
        let dir = vita_home.join(format!("data/installs/node/{version}/bin"));
        fs::create_dir_all(&dir).expect("mkdir node");
        write_fake_bin(&dir.join("node"), &format!("v{version}"));
    }

    let current_out = run_vita(home, &project, &["--json", "current"]);
    assert!(current_out.status.success());
    let current_json: Value = serde_json::from_slice(&current_out.stdout).expect("valid json");
    assert_eq!(current_json[0]["resolved"].as_str(), Some("22.12.0"));

    let script = project.join("check.js");
    fs::write(&script, "// @vita node=20.18.0\n").expect("write script");
    let script_str = script.to_string_lossy().to_string();
    let exec_out = run_vita(
        home,
        &project,
        &["exec", "--file", &script_str, "--", "node"],
    );
    assert!(exec_out.status.success());
    assert_eq!(String::from_utf8_lossy(&exec_out.stdout).trim(), "v20.18.0");

    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("workspace root")
        .to_path_buf();
    let jq_manifest = workspace_root.join("plugins/jq.toml");
    let jq_str = jq_manifest.to_string_lossy().to_string();

    let plugin_add = run_vita(home, &project, &["--json", "plugin", "add", &jq_str]);
    assert!(plugin_add.status.success());
    let plugin_json: Value = serde_json::from_slice(&plugin_add.stdout).expect("valid json");
    assert_eq!(plugin_json["name"].as_str(), Some("jq"));
}

#[test]
fn trust_and_env_loading_end_to_end() {
    let temp = tempdir().expect("tempdir");
    let home = temp.path();
    let project = home.join("workspace");
    fs::create_dir_all(&project).expect("mkdir");
    fs::write(project.join(".env"), "APP_TOKEN=secret-123\n").expect("write .env");
    fs::write(
        project.join("vita.toml"),
        "[env]\n_.file = \".env\"\nMODE = \"dev\"\n",
    )
    .expect("write vita.toml");

    let env_untrusted = run_vita(home, &project, &["--json", "env"]);
    assert!(env_untrusted.status.success());
    let untrusted_json: Value = serde_json::from_slice(&env_untrusted.stdout).expect("json");
    assert_eq!(untrusted_json["trusted"].as_bool(), Some(false));
    assert!(untrusted_json["vars"].as_object().expect("obj").is_empty());

    assert!(
        run_vita(home, &project, &["--json", "trust"])
            .status
            .success()
    );

    let env_trusted = run_vita(home, &project, &["--json", "env"]);
    assert!(env_trusted.status.success());
    let trusted_json: Value = serde_json::from_slice(&env_trusted.stdout).expect("json");
    assert_eq!(trusted_json["trusted"].as_bool(), Some(true));
    assert_eq!(
        trusted_json["vars"]["APP_TOKEN"].as_str(),
        Some("secret-123")
    );
    assert_eq!(trusted_json["vars"]["MODE"].as_str(), Some("dev"));
}

#[test]
fn dag_tasks_file_run_and_prune_end_to_end() {
    let temp = tempdir().expect("tempdir");
    let home = temp.path();
    let vita_home = home.join("vita-home");
    let project = home.join("workspace");
    fs::create_dir_all(&project).expect("mkdir");

    for version in ["22.12.0", "20.18.0", "18.20.0"] {
        let dir = vita_home.join(format!("data/installs/node/{version}/bin"));
        fs::create_dir_all(&dir).expect("mkdir node");
        write_fake_bin(&dir.join("node"), &format!("v{version}"));
    }

    fs::write(project.join("src.txt"), "hello").expect("write src");
    fs::write(
        project.join("vita.toml"),
        "[tools]\nnode = \"22\"\n\n[tasks.lint]\nsources = [\"src.txt\"]\nrun = \"echo lint\"\n\n[tasks.build]\ndepends = [\"lint\"]\nsources = [\"src.txt\"]\nrun = \"echo build\"\n",
    )
    .expect("write vita.toml");

    let run_first = run_vita(home, &project, &["--json", "run", "build"]);
    assert!(run_first.status.success());
    let first_json: Value = serde_json::from_slice(&run_first.stdout).expect("json");
    assert_eq!(first_json["entries"][0]["cached"].as_bool(), Some(false));

    let run_second = run_vita(home, &project, &["--json", "run", "build"]);
    assert!(run_second.status.success());
    let second_json: Value = serde_json::from_slice(&run_second.stdout).expect("json");
    assert_eq!(second_json["entries"][0]["cached"].as_bool(), Some(true));
    assert_eq!(second_json["entries"][1]["cached"].as_bool(), Some(true));

    let script = project.join("demo.js");
    fs::write(&script, "// @vita node=20.18.0\nconsole.log('hi');\n").expect("write script");
    let run_script = run_vita(home, &project, &["run", "demo.js"]);
    assert!(run_script.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run_script.stdout).trim(),
        "v20.18.0"
    );

    let prune_out = run_vita(home, &project, &["--json", "cache", "prune"]);
    assert!(prune_out.status.success());
    let prune_json: Value = serde_json::from_slice(&prune_out.stdout).expect("json");
    assert_eq!(prune_json["kept"].as_u64(), Some(1));
    assert_eq!(prune_json["removed"].as_array().expect("arr").len(), 2);
}

#[cfg(unix)]
#[test]
fn hook_env_diff_reverts_path_and_env_in_real_bash() {
    let temp = tempdir().expect("tempdir");
    let home = temp.path();
    let vita_home = home.join("vita-home");
    let installs = vita_home.join("data").join("installs");

    let node20_bin = installs.join("node").join("20.18.0").join("bin");
    let go23_bin = installs.join("go").join("1.23.0").join("bin");
    fs::create_dir_all(&node20_bin).expect("mkdir node20");
    fs::create_dir_all(&go23_bin).expect("mkdir go23");
    write_fake_bin(&node20_bin.join("node"), "v20.18.0");
    write_fake_bin(&go23_bin.join("go"), "go1.23.0");

    let node_project = home.join("proj-node");
    let go_project = home.join("proj-go");
    let outside = home.join("outside");
    fs::create_dir_all(&node_project).expect("mkdir node project");
    fs::create_dir_all(&go_project).expect("mkdir go project");
    fs::create_dir_all(&outside).expect("mkdir outside");

    fs::write(
        node_project.join("vita.toml"),
        "[tools]\nnode = \"20\"\n\n[env]\nNODE_ENV = \"development\"\nAPP_SECRET = \"alpha\"\n",
    )
    .expect("write node toml");
    fs::write(
        go_project.join("vita.toml"),
        "[tools]\ngo = \"1.23\"\n\n[env]\nNODE_ENV = \"production\"\nGO_FLAG = \"1\"\n",
    )
    .expect("write go toml");

    assert!(run_vita(home, &node_project, &["trust"]).status.success());
    assert!(run_vita(home, &go_project, &["trust"]).status.success());

    let vita = vita_bin();
    let script = format!(
        "set -e\n\
export NODE_ENV=staging\n\
cd '{a}'\n\
eval \"$('{vita}' hook-env -s bash)\"\n\
echo \"A:$NODE_ENV:${{APP_SECRET:-UNSET}}:$PATH\"\n\
cd '{b}'\n\
eval \"$('{vita}' hook-env -s bash)\"\n\
echo \"B:$NODE_ENV:${{APP_SECRET:-UNSET}}:${{GO_FLAG:-UNSET}}:${{GOROOT:-UNSET}}:$PATH\"\n\
cd '{out}'\n\
eval \"$('{vita}' hook-env -s bash)\"\n\
echo \"O:$NODE_ENV:${{APP_SECRET:-UNSET}}:${{GO_FLAG:-UNSET}}:${{GOROOT:-UNSET}}:${{__VITA_DIFF:-UNSET}}:$PATH\"\n",
        a = node_project.display(),
        b = go_project.display(),
        out = outside.display(),
    );

    let output = Command::new("bash")
        .args(["-c", &script])
        .env("HOME", home)
        .env("VITA_HOME", &vita_home)
        .env("VITA_INSTALL_DIR", home.join("bin"))
        .output()
        .expect("run bash");
    assert!(
        output.status.success(),
        "bash failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(lines.len(), 3, "unexpected output: {stdout}");

    assert!(lines[0].starts_with("A:development:alpha:"));
    assert!(lines[0].contains("installs/node/20.18.0/bin"));

    assert!(lines[1].starts_with("B:production:UNSET:1:"));
    assert!(lines[1].contains("installs/go/1.23.0/bin"));
    assert!(!lines[1].contains("installs/node/20.18.0/bin"));

    assert!(lines[2].starts_with("O:staging:UNSET:UNSET:UNSET:UNSET:"));
    assert!(!lines[2].contains("installs/go/1.23.0/bin"));
    assert!(!lines[2].contains("installs/node/20.18.0/bin"));
}

#[test]
fn completion_generates_scripts_for_all_shells() {
    let temp = tempdir().expect("tempdir");
    let home = temp.path();

    for shell in ["bash", "zsh", "fish", "pwsh"] {
        let out = run_vita(home, home, &["completion", shell]);
        assert!(out.status.success(), "completion failed for {shell}");
        let script = String::from_utf8(out.stdout).expect("utf8");
        assert!(
            script.contains("vita"),
            "completion output for {shell} did not reference vita"
        );
    }
}

fn run_vita(home: &Path, cwd: &Path, args: &[&str]) -> Output {
    Command::new(vita_bin())
        .args(args)
        .current_dir(cwd)
        .env("HOME", home)
        .env("VITA_HOME", home.join("vita-home"))
        .env("VITA_INSTALL_DIR", home.join("bin"))
        .output()
        .expect("run vita")
}

fn write_fake_bin(path: &Path, output: &str) {
    #[cfg(windows)]
    {
        let cmd_path = path.with_extension("cmd");
        fs::write(&cmd_path, format!("@echo off\r\necho {output}\r\n"))
            .expect("write fake cmd bin");
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::write(path, format!("#!/bin/sh\necho {output}\n")).expect("write fake bin");
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("chmod");
    }
}

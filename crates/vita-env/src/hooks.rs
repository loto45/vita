use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::paths::VitaPaths;
use crate::shell::{ActivationMode, ShellKind};

pub fn render_activation_script(
    shell: ShellKind,
    paths: &VitaPaths,
    mode: ActivationMode,
) -> String {
    let install_dir = escape_for_shell(shell, &paths.install_dir);
    let shims_dir = escape_for_shell(shell, &paths.shims_dir());

    match (shell, mode) {
        (ShellKind::Bash, ActivationMode::Hook) => format!(
            "export VITA_SHELL=bash\n\
case \":$PATH:\" in\n\
  *:\"{install_dir}\":*) ;;\n\
  *) export PATH=\"{install_dir}:$PATH\" ;;\n\
esac\n\
_vita_hook() {{\n\
  local previous_exit=$?\n\
  if [ \"${{_VITA_LAST_PWD:-}}\" != \"$PWD\" ]; then\n\
    _VITA_LAST_PWD=\"$PWD\"\n\
    eval \"$(vita hook-env -s bash)\"\n\
  fi\n\
  return $previous_exit\n\
}}\n\
if [[ \";${{PROMPT_COMMAND:-}};\" != *\";_vita_hook;\"* ]]; then\n\
  PROMPT_COMMAND=\"_vita_hook${{PROMPT_COMMAND:+;$PROMPT_COMMAND}}\"\n\
fi\n\
_vita_hook\n"
        ),
        (ShellKind::Zsh, ActivationMode::Hook) => format!(
            "export VITA_SHELL=zsh\n\
case \":$PATH:\" in\n\
  *:\"{install_dir}\":*) ;;\n\
  *) export PATH=\"{install_dir}:$PATH\" ;;\n\
esac\n\
_vita_hook() {{\n\
  if [[ \"${{_VITA_LAST_PWD:-}}\" != \"$PWD\" ]]; then\n\
    _VITA_LAST_PWD=\"$PWD\"\n\
    eval \"$(vita hook-env -s zsh)\"\n\
  fi\n\
}}\n\
autoload -Uz add-zsh-hook\n\
add-zsh-hook chpwd _vita_hook\n\
_vita_hook\n"
        ),
        (ShellKind::Fish, ActivationMode::Hook) => format!(
            "set -gx VITA_SHELL fish\n\
fish_add_path -p \"{install_dir}\"\n\
function _vita_hook --on-variable PWD\n\
  if test \"$_VITA_LAST_PWD\" != \"$PWD\"\n\
    set -g _VITA_LAST_PWD \"$PWD\"\n\
    vita hook-env -s fish | source\n\
  end\n\
end\n\
_vita_hook\n"
        ),
        (ShellKind::Pwsh, ActivationMode::Hook) => format!(
            "$env:VITA_SHELL = 'pwsh'\n\
if (-not ($env:PATH.Split([IO.Path]::PathSeparator) -contains '{install_dir}')) {{\n\
  $env:PATH = '{install_dir}' + [IO.Path]::PathSeparator + $env:PATH\n\
}}\n\
function global:_vita_hook {{\n\
  if ($global:_VitaLastPwd -ne $PWD.Path) {{\n\
    $global:_VitaLastPwd = $PWD.Path\n\
    vita hook-env -s pwsh | Out-String | Invoke-Expression\n\
  }}\n\
}}\n\
if (-not (Test-Path function:global:_vita_original_prompt)) {{\n\
  Copy-Item function:global:prompt function:global:_vita_original_prompt\n\
  function global:prompt {{\n\
    _vita_hook\n\
    _vita_original_prompt\n\
  }}\n\
}}\n\
_vita_hook\n"
        ),
        (ShellKind::Bash | ShellKind::Zsh, ActivationMode::Shims) => {
            let name = shell.as_str();
            format!(
                "export VITA_SHELL={name}\n\
export PATH=\"{shims_dir}:{install_dir}:$PATH\"\n"
            )
        }
        (ShellKind::Fish, ActivationMode::Shims) => format!(
            "set -gx VITA_SHELL fish\n\
fish_add_path -p \"{install_dir}\"\n\
fish_add_path -p \"{shims_dir}\"\n"
        ),
        (ShellKind::Pwsh, ActivationMode::Shims) => format!(
            "$env:VITA_SHELL = 'pwsh'\n\
$env:PATH = '{shims_dir}' + [IO.Path]::PathSeparator + '{install_dir}' + [IO.Path]::PathSeparator + $env:PATH\n"
        ),
    }
}

pub fn render_hook_env_script(
    shell: ShellKind,
    paths: &VitaPaths,
    tool_bin_dirs: &[PathBuf],
    env_vars: &BTreeMap<String, String>,
) -> String {
    let mut ordered = Vec::with_capacity(tool_bin_dirs.len() + 2);
    for dir in tool_bin_dirs {
        ordered.push(dir.clone());
    }
    ordered.push(paths.shims_dir());
    ordered.push(paths.install_dir.clone());

    let mut script = String::new();
    match shell {
        ShellKind::Bash | ShellKind::Zsh => {
            for dir in ordered.iter().rev() {
                let escaped = escape_for_shell(shell, dir);
                let _ = writeln!(
                    script,
                    "case \":$PATH:\" in *:\"{escaped}\":*) ;; *) export PATH=\"{escaped}:$PATH\" ;; esac"
                );
            }
        }
        ShellKind::Fish => {
            for dir in ordered.iter().rev() {
                let escaped = escape_for_shell(shell, dir);
                let _ = writeln!(script, "fish_add_path -p \"{escaped}\"");
            }
        }
        ShellKind::Pwsh => {
            for dir in ordered.iter().rev() {
                let escaped = escape_for_shell(shell, dir);
                let _ = writeln!(
                    script,
                    "if (-not ($env:PATH.Split([IO.Path]::PathSeparator) -contains '{escaped}')) {{ $env:PATH = '{escaped}' + [IO.Path]::PathSeparator + $env:PATH }}"
                );
            }
        }
    }

    script.push_str(&render_env_exports(shell, env_vars));
    script
}

pub fn render_env_exports(shell: ShellKind, env_vars: &BTreeMap<String, String>) -> String {
    let mut script = String::new();
    for (key, value) in env_vars {
        match shell {
            ShellKind::Bash | ShellKind::Zsh => {
                let escaped = escape_posix_single(value);
                let _ = writeln!(script, "export {key}='{escaped}'");
            }
            ShellKind::Fish => {
                let escaped = escape_fish(value);
                let _ = writeln!(script, "set -gx {key} '{escaped}'");
            }
            ShellKind::Pwsh => {
                let escaped = value.replace('\'', "''");
                let _ = writeln!(script, "$env:{key} = '{escaped}'");
            }
        }
    }
    script
}

fn escape_for_shell(shell: ShellKind, path: &Path) -> String {
    let raw = path.to_string_lossy();
    match shell {
        ShellKind::Pwsh => raw.replace('\'', "''"),
        ShellKind::Bash | ShellKind::Zsh | ShellKind::Fish => {
            raw.replace('\\', "\\\\").replace('"', "\\\"")
        }
    }
}

fn escape_posix_single(value: &str) -> String {
    value.replace('\'', "'\"'\"'")
}

fn escape_fish(value: &str) -> String {
    value.replace('\\', "\\\\").replace('\'', "\\'")
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn sample_paths() -> VitaPaths {
        let map = HashMap::from([("HOME", "/home/tester")]);
        VitaPaths::from_lookup(|k| map.get(k).map(|v| (*v).to_string())).expect("sample paths")
    }

    #[test]
    fn renders_bash_hook_with_pwd_guard() {
        let script =
            render_activation_script(ShellKind::Bash, &sample_paths(), ActivationMode::Hook);
        assert!(script.contains("VITA_SHELL=bash"));
        assert!(script.contains("_VITA_LAST_PWD"));
        assert!(script.contains("vita hook-env -s bash"));
    }

    #[test]
    fn renders_all_shells_in_both_modes() {
        let paths = sample_paths();
        for shell in ShellKind::all() {
            let hook = render_activation_script(shell, &paths, ActivationMode::Hook);
            let shims = render_activation_script(shell, &paths, ActivationMode::Shims);
            assert!(hook.contains("VITA_SHELL"));
            assert!(shims.contains("shims"));
        }
    }

    #[test]
    fn renders_hook_env_for_tool_paths_and_env_vars() {
        let paths = sample_paths();
        let extra = vec![PathBuf::from(
            "/home/tester/.local/share/vita/installs/node/22/bin",
        )];
        let env_vars = BTreeMap::from([("NODE_ENV".to_string(), "development".to_string())]);
        let output = render_hook_env_script(ShellKind::Zsh, &paths, &extra, &env_vars);
        assert!(output.contains("installs/node/22/bin"));
        assert!(output.contains("shims"));
        assert!(output.contains("export NODE_ENV='development'"));
    }
}

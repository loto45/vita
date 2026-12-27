use std::path::PathBuf;

use clap::{Args, Parser, Subcommand, ValueEnum};
use vita_env::{ActivationMode, ShellKind};

#[derive(Debug, Parser)]
#[command(
    name = "vita",
    version,
    about = "Fast, reproducible runtime version, environment, and task manager"
)]
pub struct Cli {
    #[arg(long, global = true, help = "Emit machine-readable JSON output")]
    pub json: bool,
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    #[command(about = "Initialize Vita directories and configure shell integration")]
    Setup(SetupArgs),
    #[command(about = "Print shell activation script for the specified shell")]
    Activate(ActivateArgs),
    #[command(name = "hook-env", hide = true)]
    HookEnv(HookEnvArgs),
    #[command(about = "Manage native shims in VITA_DATA_DIR/shims")]
    Shims(ShimsArgs),
    #[command(about = "Diagnose installation, PATH, shell hooks, and conflicts")]
    Doctor,
    #[command(about = "Display resolved XDG and installation directories")]
    Paths,
    #[command(
        name = "self-update",
        about = "Update Vita binaries with SHA-256 verification"
    )]
    SelfUpdate(SelfUpdateArgs),
    #[command(
        alias = "self-uninstall",
        about = "Remove Vita binaries, shims, cache, shell hook, and managed runtimes"
    )]
    Implode(ImplodeArgs),
    #[command(about = "Create vita.toml in current directory detecting legacy version files")]
    Init(InitArgs),
    #[command(
        alias = "i",
        about = "Install project toolchains or explicit tool@version specs"
    )]
    Install(InstallArgs),
    #[command(
        alias = "rm",
        about = "Uninstall a specific tool@version from local storage"
    )]
    Uninstall(UninstallArgs),
    #[command(
        alias = "u",
        about = "Pin a tool@version in vita.toml (or global config)"
    )]
    Use(UseArgs),
    #[command(
        alias = "up",
        about = "Upgrade project tools to latest versions matching SemVer"
    )]
    Upgrade(UpgradeArgs),
    #[command(alias = "list", about = "List installed toolchain versions")]
    Ls,
    #[command(
        name = "ls-remote",
        about = "List available remote versions for a tool"
    )]
    LsRemote(LsRemoteArgs),
    #[command(
        about = "Show active project tools and the config file or directive that defined each"
    )]
    Current(CurrentArgs),
    #[command(about = "Print the resolved path for an executable in the current project")]
    Which(WhichArgs),
    #[command(
        alias = "x",
        about = "Execute a command inside the resolved project toolchain environment"
    )]
    Exec(ExecArgs),
    #[command(
        alias = "r",
        about = "Run a project DAG task or execute a script respecting @vita directives"
    )]
    Run(RunArgs),
    #[command(about = "List tasks defined in vita.toml with dependencies and sources")]
    Tasks,
    #[command(about = "Display or export resolved project environment variables")]
    Env(EnvArgs),
    #[command(about = "Authorize or revoke directory trust for .env loading and auto_install")]
    Trust(TrustArgs),
    #[command(about = "Generate or update vita.lock with verified SHA-256 digests")]
    Lock(LockArgs),
    #[command(about = "Synchronize installed tools with vita.toml and vita.lock")]
    Sync(SyncArgs),
    #[command(about = "Inspect, clean, or prune Vita caches and unused tool versions")]
    Cache(CacheArgs),
    #[command(alias = "p", about = "Manage declarative TOML tool plugins")]
    Plugin(PluginArgs),
    #[command(
        alias = "completions",
        about = "Generate shell tab-completion script for bash, zsh, fish, or pwsh"
    )]
    Completion(CompletionArgs),
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ShellArg {
    Bash,
    Zsh,
    Fish,
    Pwsh,
}

impl From<ShellArg> for ShellKind {
    fn from(value: ShellArg) -> Self {
        match value {
            ShellArg::Bash => Self::Bash,
            ShellArg::Zsh => Self::Zsh,
            ShellArg::Fish => Self::Fish,
            ShellArg::Pwsh => Self::Pwsh,
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum, Default)]
pub enum ModeArg {
    #[default]
    Hook,
    Shims,
}

impl From<ModeArg> for ActivationMode {
    fn from(value: ModeArg) -> Self {
        match value {
            ModeArg::Hook => Self::Hook,
            ModeArg::Shims => Self::Shims,
        }
    }
}

#[derive(Debug, Args)]
pub struct CompletionArgs {
    #[arg(value_enum, help = "Target shell to generate completions for")]
    pub shell: ShellArg,
    #[arg(
        long,
        help = "Write static completion script into VITA_DATA_DIR/completions"
    )]
    pub write: bool,
}

#[derive(Debug, Args)]
pub struct SetupArgs {
    #[arg(long, value_enum, help = "Target shell to configure")]
    pub shell: Option<ShellArg>,
    #[arg(long, value_enum, default_value_t = ModeArg::Hook, help = "Activation mode")]
    pub mode: ModeArg,
    #[arg(long, help = "Skip modifying shell profile files")]
    pub no_modify_profile: bool,
    #[arg(long, help = "Preview actions without changing the filesystem")]
    pub dry_run: bool,
}

#[derive(Debug, Args)]
pub struct ActivateArgs {
    #[arg(value_enum, help = "Target shell")]
    pub shell: ShellArg,
    #[arg(long, value_enum, default_value_t = ModeArg::Hook, help = "Activation mode")]
    pub mode: ModeArg,
}

#[derive(Debug, Args)]
pub struct HookEnvArgs {
    #[arg(short = 's', long, value_enum, help = "Target shell")]
    pub shell: ShellArg,
}

#[derive(Debug, Args)]
pub struct ShimsArgs {
    #[arg(long, help = "Rebuild all shims from installed toolchains")]
    pub rebuild: bool,
}

#[derive(Debug, Args)]
pub struct SelfUpdateArgs {
    #[arg(
        long,
        env = "VITA_REPO",
        help = "GitHub repository in owner/repo format"
    )]
    pub repo: Option<String>,
    #[arg(long, help = "Install a specific release version tag")]
    pub version: Option<String>,
    #[arg(
        long,
        help = "Check for updates without downloading or replacing binaries"
    )]
    pub check: bool,
}

#[derive(Debug, Args)]
#[allow(clippy::struct_excessive_bools)]
pub struct ImplodeArgs {
    #[arg(long, help = "Confirm removal without interactive prompt")]
    pub yes: bool,
    #[arg(long, help = "Also remove VITA_CONFIG_DIR")]
    pub config: bool,
    #[arg(long, help = "Keep 'vita activate' lines in shell profiles")]
    pub keep_profile: bool,
    #[arg(long, help = "Show paths that would be removed without deleting them")]
    pub dry_run: bool,
}

#[derive(Debug, Args)]
pub struct InitArgs {
    #[arg(long, help = "Overwrite an existing vita.toml")]
    pub force: bool,
}

#[derive(Debug, Args)]
pub struct InstallArgs {
    #[arg(help = "Tool specifications to install (e.g. node@22 go@1.23.4)")]
    pub tools: Vec<String>,
    #[arg(long, help = "Use local cache only without network access")]
    pub offline: bool,
}

#[derive(Debug, Args)]
pub struct UninstallArgs {
    #[arg(help = "Exact tool@version specification to remove")]
    pub tool: String,
}

#[derive(Debug, Args)]
pub struct UseArgs {
    #[arg(help = "Tool specification to pin (e.g. node@22)")]
    pub tool: String,
    #[arg(
        long,
        short = 'g',
        help = "Write to global config instead of project vita.toml"
    )]
    pub global: bool,
    #[arg(long, help = "Only update config without installing immediately")]
    pub no_install: bool,
    #[arg(long, help = "Use local cache only without network access")]
    pub offline: bool,
}

#[derive(Debug, Args)]
pub struct UpgradeArgs {
    #[arg(help = "Optional tool names to upgrade (defaults to all project tools)")]
    pub tools: Vec<String>,
    #[arg(long, help = "Use cached version index without network access")]
    pub offline: bool,
}

#[derive(Debug, Args)]
pub struct LsRemoteArgs {
    #[arg(help = "Tool name (e.g. node, go, or a declarative plugin)")]
    pub tool: String,
    #[arg(long, help = "Show only the latest N matching versions")]
    pub limit: Option<usize>,
    #[arg(long, help = "Include prerelease versions (alpha, beta, rc)")]
    pub all: bool,
    #[arg(long, help = "Use cached index without network access")]
    pub offline: bool,
}

#[derive(Debug, Args)]
pub struct CurrentArgs {
    #[arg(long, help = "Optional configuration profile name")]
    pub profile: Option<String>,
}

#[derive(Debug, Args)]
pub struct WhichArgs {
    #[arg(help = "Executable name to resolve")]
    pub binary: String,
    #[arg(long = "tool", help = "Temporary tool@version override")]
    pub tools: Vec<String>,
}

#[derive(Debug, Args)]
pub struct ExecArgs {
    #[arg(long = "tool", help = "Temporary tool@version override")]
    pub tools: Vec<String>,
    #[arg(long, help = "Inspect a file for @vita inline directives")]
    pub file: Option<PathBuf>,
    #[arg(long, help = "Optional configuration profile name")]
    pub profile: Option<String>,
    #[arg(
        last = true,
        required = true,
        help = "Command and arguments to execute"
    )]
    pub command: Vec<String>,
}

#[derive(Debug, Args)]
pub struct RunArgs {
    #[arg(help = "Task name from vita.toml or path to a script file")]
    pub target: String,
    #[arg(long, help = "Optional configuration profile name")]
    pub profile: Option<String>,
    #[arg(long, help = "Bypass incremental task cache and force execution")]
    pub force: bool,
    #[arg(long, help = "Show planned waves/commands without executing them")]
    pub dry_run: bool,
    #[arg(last = true, help = "Arguments forwarded to the task or script")]
    pub args: Vec<String>,
}

#[derive(Debug, Args)]
pub struct EnvArgs {
    #[arg(long, help = "Optional configuration profile name")]
    pub profile: Option<String>,
    #[arg(long, value_enum, help = "Emit shell-compatible export commands")]
    pub shell: Option<ShellArg>,
    #[arg(long, help = "Load project .env even if directory is not yet trusted")]
    pub allow_untrusted: bool,
}

#[derive(Debug, Args)]
pub struct TrustArgs {
    #[arg(help = "Directory to trust or untrust (defaults to current directory)")]
    pub path: Option<PathBuf>,
    #[arg(long, help = "Revoke trust for the target directory")]
    pub untrust: bool,
    #[arg(long, help = "List all trusted directories")]
    pub list: bool,
}

#[derive(Debug, Args)]
pub struct LockArgs {
    #[arg(
        long,
        help = "Lock artifacts for all supported platforms instead of current platform only"
    )]
    pub all_platforms: bool,
}

#[derive(Debug, Args)]
pub struct SyncArgs {
    #[arg(long, help = "Use local cache only without network access")]
    pub offline: bool,
}

#[derive(Debug, Args)]
pub struct CacheArgs {
    #[command(subcommand)]
    pub action: CacheAction,
}

#[derive(Debug, Subcommand)]
pub enum CacheAction {
    #[command(about = "Show cache and installation disk usage")]
    Status,
    #[command(about = "Delete cached downloads and remote version indexes")]
    Clean,
    #[command(about = "Remove installed tool versions not referenced by active config")]
    Prune {
        #[arg(
            long,
            help = "Show versions that would be removed without deleting them"
        )]
        dry_run: bool,
    },
}

#[derive(Debug, Args)]
pub struct PluginArgs {
    #[command(subcommand)]
    pub action: PluginAction,
}

#[derive(Debug, Subcommand)]
pub enum PluginAction {
    #[command(
        alias = "list",
        about = "List native backends, built-in catalog, and installed plugins"
    )]
    Ls,
    #[command(about = "Search available languages and tools in the vfox community registry")]
    Search {
        #[arg(help = "Optional search keyword (e.g. ruby, php, elixir, dotnet)")]
        query: Option<String>,
    },
    #[command(about = "Install a plugin by community name, GitHub owner/repo, local path, or URL")]
    Add {
        #[arg(help = "Community name (e.g. ruby), owner/repo, .toml manifest, Lua dir, or URL")]
        source: String,
    },
    #[command(alias = "rm", about = "Remove an installed TOML or Lua plugin")]
    Remove {
        #[arg(help = "Plugin name to remove")]
        name: String,
    },
    #[command(about = "Generate a new declarative TOML plugin template")]
    New {
        #[arg(help = "New plugin name")]
        name: String,
        #[arg(long, help = "Target directory (defaults to VITA_DATA_DIR/plugins)")]
        dir: Option<PathBuf>,
    },
}

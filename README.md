# Vita

[![CI](https://github.com/loto45/vita/actions/workflows/ci.yml/badge.svg?branch=main&event=push)](https://github.com/loto45/vita/actions/workflows/ci.yml)

Fast, reproducible runtime version, environment, and task manager written in Rust.

## Highlights

- **Universal language coverage**:
  - Native Rust backends with SHA-256 verification: `node`, `go`, `python` (precompiled *python-build-standalone*), `bun`, `deno`, `java` (Eclipse Temurin), `zig`, and `rust` (complete standalone sysroot without requiring `rustup`).
  - Built-in catalog: `kotlin`, `gleam`, `odin`, `uv`, `jq`, `just`.
  - Declarative TOML plugins (`vita plugin add <path|url>`, `vita plugin new <name>`).
  - Embedded **Lua 5.4** runtime compatible with `vfox` plugins and automatic community discovery (`vita plugin search`, `vita plugin add <lang>`).
- **Per-project and per-file resolution**:
  - Reads `vita.toml`, global config, legacy files (`.nvmrc`, `.tool-versions`, `mise.toml`, `go.mod`, `rust-toolchain.toml`, `.python-version`, `.ruby-version`, `.java-version`, `.sdkmanrc`, `global.json`, etc.), and inline `@vita` directives inside scripts (`// @vita node=20.18.0`).
  - Automatic toolchain exports: `JAVA_HOME`, `GOROOT`, and project Python `.venv` (`VIRTUAL_ENV` + `.venv/bin` or `.venv/Scripts`).
- **Deterministic lockfile & offline mode**: `vita.lock` with SHA-256 verification, parallel downloads with live progress bar, local cache, `--offline`, and automatic `GITHUB_TOKEN`/`GH_TOKEN` support for `api.github.com`.
- **Safe environment & parallel DAG tasks**: directory trust (`vita trust`), `.env` and profile loading (`vita env`), stateful clean revert (`__VITA_DIFF`) when leaving projects, and a parallel DAG task runner with SHA-256 source-file caching (`vita run`, `vita tasks`).
- **Instant zero-overhead shell integration**: lightweight `vita` wrapper for immediate same-directory refreshes (`bash`, `zsh`, `fish`, `pwsh`), project-aware native `vita-shim`, and zero-subprocess static tab completions installed automatically by `vita setup`.
- **Supply-chain security**: every GitHub Release publishes `SHA256SUMS.txt`, SLSA build provenance attestations (`gh attestation verify`), and ready-to-use Scoop (`vita.json`) and Homebrew (`vita.rb`) manifests.

## Installation

### Linux / macOS

```sh
curl -fsSL https://raw.githubusercontent.com/loto45/vita/main/install.sh | sh
vita setup
```

### Windows (PowerShell)

```powershell
irm https://raw.githubusercontent.com/loto45/vita/main/install.ps1 | iex
vita setup --shell pwsh
```

### Scoop (Windows)

```powershell
scoop install https://github.com/loto45/vita/releases/latest/download/vita.json
vita setup --shell pwsh
```

### Homebrew (macOS / Linux)

```sh
curl -fsSLO https://github.com/loto45/vita/releases/latest/download/vita.rb
brew install --formula ./vita.rb
vita setup
```

### From Source

```sh
git clone https://github.com/loto45/vita.git
cd vita
./scripts/install-local.sh --setup
```

### Verify Release Provenance (SLSA)

```sh
gh attestation verify vita-v1.0.0-x86_64-unknown-linux-musl.tar.gz --repo loto45/vita
```

## Quick Start

```sh
vita init
vita use node@22
vita use python@3.13
vita lock
vita trust
vita current
vita run build
vita doctor
```

See the full [Command & Configuration Reference](docs/COMMANDS.md) and [Changelog](CHANGELOG.md).

## Uninstall

### Built-in CLI

```sh
vita self-uninstall --yes --config
```

### Windows (PowerShell)

```powershell
irm https://raw.githubusercontent.com/loto45/vita/main/uninstall.ps1 | iex
```

### Linux / macOS

```sh
curl -fsSL https://raw.githubusercontent.com/loto45/vita/main/uninstall.sh | sh
```

## License

Licensed under the [MIT License](LICENSE). See [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) for third-party dependency licenses and trademark notices.

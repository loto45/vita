use std::path::PathBuf;

use crate::backend::{BackendSource, ToolBackend, ToolInfo};
use crate::declarative::DeclarativePlugin;

const CATALOG_ENTRIES: [(&str, &str); 6] = [
    (
        "kotlin",
        r#"
name = "kotlin"
description = "Kotlin programming language compiler (built-in catalog)"
strip_components = 1
bin_paths = ["bin"]

[source]
type = "github_releases"
repo = "JetBrains/kotlin"
tag_prefix = "v"

[assets.linux-x64]
url = "https://github.com/JetBrains/kotlin/releases/download/v{version}/kotlin-compiler-{version}.zip"
format = "zip"

[assets.linux-arm64]
url = "https://github.com/JetBrains/kotlin/releases/download/v{version}/kotlin-compiler-{version}.zip"
format = "zip"

[assets.macos-x64]
url = "https://github.com/JetBrains/kotlin/releases/download/v{version}/kotlin-compiler-{version}.zip"
format = "zip"

[assets.macos-arm64]
url = "https://github.com/JetBrains/kotlin/releases/download/v{version}/kotlin-compiler-{version}.zip"
format = "zip"

[assets.windows-x64]
url = "https://github.com/JetBrains/kotlin/releases/download/v{version}/kotlin-compiler-{version}.zip"
format = "zip"

[assets.windows-arm64]
url = "https://github.com/JetBrains/kotlin/releases/download/v{version}/kotlin-compiler-{version}.zip"
format = "zip"
"#,
    ),
    (
        "gleam",
        r#"
name = "gleam"
description = "Gleam type-safe language for BEAM and JS (built-in catalog)"
strip_components = 0
bin_paths = ["."]

[source]
type = "github_releases"
repo = "gleam-lang/gleam"
tag_prefix = "v"

[assets.linux-x64]
url = "https://github.com/gleam-lang/gleam/releases/download/v{version}/gleam-v{version}-x86_64-unknown-linux-musl.tar.gz"
format = "tar_gz"

[assets.linux-arm64]
url = "https://github.com/gleam-lang/gleam/releases/download/v{version}/gleam-v{version}-aarch64-unknown-linux-musl.tar.gz"
format = "tar_gz"

[assets.macos-x64]
url = "https://github.com/gleam-lang/gleam/releases/download/v{version}/gleam-v{version}-x86_64-apple-darwin.tar.gz"
format = "tar_gz"

[assets.macos-arm64]
url = "https://github.com/gleam-lang/gleam/releases/download/v{version}/gleam-v{version}-aarch64-apple-darwin.tar.gz"
format = "tar_gz"

[assets.windows-x64]
url = "https://github.com/gleam-lang/gleam/releases/download/v{version}/gleam-v{version}-x86_64-pc-windows-msvc.zip"
format = "zip"

[assets.windows-arm64]
url = "https://github.com/gleam-lang/gleam/releases/download/v{version}/gleam-v{version}-aarch64-pc-windows-msvc.zip"
format = "zip"
"#,
    ),
    (
        "odin",
        r#"
name = "odin"
description = "Odin systems programming language (built-in catalog)"
strip_components = 1
bin_paths = ["."]

[source]
type = "github_releases"
repo = "odin-lang/Odin"
tag_prefix = ""

[assets.linux-x64]
url = "https://github.com/odin-lang/Odin/releases/download/{tag}/odin-linux-amd64-{tag}.tar.gz"
format = "tar_gz"

[assets.macos-x64]
url = "https://github.com/odin-lang/Odin/releases/download/{tag}/odin-macos-amd64-{tag}.tar.gz"
format = "tar_gz"

[assets.macos-arm64]
url = "https://github.com/odin-lang/Odin/releases/download/{tag}/odin-macos-arm64-{tag}.tar.gz"
format = "tar_gz"

[assets.windows-x64]
url = "https://github.com/odin-lang/Odin/releases/download/{tag}/odin-windows-amd64-{tag}.zip"
format = "zip"
"#,
    ),
    (
        "uv",
        r#"
name = "uv"
description = "Extremely fast Python package and project manager (built-in catalog)"
strip_components = 1
bin_paths = ["."]

[source]
type = "github_releases"
repo = "astral-sh/uv"
tag_prefix = ""

[assets.linux-x64]
url = "https://github.com/astral-sh/uv/releases/download/{version}/uv-x86_64-unknown-linux-musl.tar.gz"
format = "tar_gz"

[assets.linux-arm64]
url = "https://github.com/astral-sh/uv/releases/download/{version}/uv-aarch64-unknown-linux-musl.tar.gz"
format = "tar_gz"

[assets.macos-x64]
url = "https://github.com/astral-sh/uv/releases/download/{version}/uv-x86_64-apple-darwin.tar.gz"
format = "tar_gz"

[assets.macos-arm64]
url = "https://github.com/astral-sh/uv/releases/download/{version}/uv-aarch64-apple-darwin.tar.gz"
format = "tar_gz"

[assets.windows-x64]
url = "https://github.com/astral-sh/uv/releases/download/{version}/uv-x86_64-pc-windows-msvc.zip"
format = "zip"
strip_components = 0

[assets.windows-arm64]
url = "https://github.com/astral-sh/uv/releases/download/{version}/uv-aarch64-pc-windows-msvc.zip"
format = "zip"
strip_components = 0
"#,
    ),
    (
        "jq",
        r#"
name = "jq"
description = "Command-line JSON processor (built-in catalog)"
strip_components = 0
bin_paths = ["bin"]

[source]
type = "github_releases"
repo = "jqlang/jq"
tag_prefix = "jq-"

[assets.linux-x64]
url = "https://github.com/jqlang/jq/releases/download/{tag}/jq-linux-amd64"
format = "raw_binary"
binary_name = "jq"

[assets.linux-arm64]
url = "https://github.com/jqlang/jq/releases/download/{tag}/jq-linux-arm64"
format = "raw_binary"
binary_name = "jq"

[assets.macos-x64]
url = "https://github.com/jqlang/jq/releases/download/{tag}/jq-macos-amd64"
format = "raw_binary"
binary_name = "jq"

[assets.macos-arm64]
url = "https://github.com/jqlang/jq/releases/download/{tag}/jq-macos-arm64"
format = "raw_binary"
binary_name = "jq"

[assets.windows-x64]
url = "https://github.com/jqlang/jq/releases/download/{tag}/jq-windows-amd64.exe"
format = "raw_binary"
binary_name = "jq.exe"
"#,
    ),
    (
        "just",
        r#"
name = "just"
description = "Command runner written in Rust (built-in catalog)"
strip_components = 0
bin_paths = ["."]

[source]
type = "github_releases"
repo = "casey/just"
tag_prefix = ""

[assets.linux-x64]
url = "https://github.com/casey/just/releases/download/{tag}/just-{version}-x86_64-unknown-linux-musl.tar.gz"
format = "tar_gz"

[assets.linux-arm64]
url = "https://github.com/casey/just/releases/download/{tag}/just-{version}-aarch64-unknown-linux-musl.tar.gz"
format = "tar_gz"

[assets.macos-x64]
url = "https://github.com/casey/just/releases/download/{tag}/just-{version}-x86_64-apple-darwin.tar.gz"
format = "tar_gz"

[assets.macos-arm64]
url = "https://github.com/casey/just/releases/download/{tag}/just-{version}-aarch64-apple-darwin.tar.gz"
format = "tar_gz"

[assets.windows-x64]
url = "https://github.com/casey/just/releases/download/{tag}/just-{version}-x86_64-pc-windows-msvc.zip"
format = "zip"

[assets.windows-arm64]
url = "https://github.com/casey/just/releases/download/{tag}/just-{version}-aarch64-pc-windows-msvc.zip"
format = "zip"
"#,
    ),
];

pub struct BuiltinCatalogPlugin {
    inner: DeclarativePlugin,
}

impl ToolBackend for BuiltinCatalogPlugin {
    fn info(&self) -> ToolInfo {
        let mut info = self.inner.info();
        info.source = BackendSource::BuiltinCatalog;
        info
    }

    fn list_remote_versions(
        &self,
        client: &reqwest::blocking::Client,
    ) -> Result<Vec<crate::version::RemoteVersion>, crate::error::PluginError> {
        self.inner.list_remote_versions(client)
    }

    fn resolve_artifact(
        &self,
        client: &reqwest::blocking::Client,
        version: &str,
        platform: crate::platform::Platform,
    ) -> Result<crate::backend::ArtifactSpec, crate::error::PluginError> {
        self.inner.resolve_artifact(client, version, platform)
    }
}

pub fn load_builtin_catalog() -> Vec<(String, BuiltinCatalogPlugin)> {
    CATALOG_ENTRIES
        .iter()
        .filter_map(|(name, raw)| {
            let plugin = DeclarativePlugin::from_str_with_path(
                raw,
                PathBuf::from(format!("builtin://{name}.toml")),
            )
            .ok()?;
            Some(((*name).to_string(), BuiltinCatalogPlugin { inner: plugin }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{ArchKind, OsKind, Platform};

    #[test]
    fn parses_all_embedded_catalog_entries() {
        let entries = load_builtin_catalog();
        assert_eq!(entries.len(), CATALOG_ENTRIES.len());
        assert!(entries.iter().any(|(name, _)| name == "kotlin"));
        assert!(entries.iter().any(|(name, _)| name == "gleam"));
        let (_, uv) = entries
            .iter()
            .find(|(name, _)| name == "uv")
            .expect("uv entry");
        let client = reqwest::blocking::Client::new();
        let win_spec = uv
            .resolve_artifact(
                &client,
                "0.14.0",
                Platform {
                    os: OsKind::Windows,
                    arch: ArchKind::X64,
                },
            )
            .expect("uv windows artifact");
        assert_eq!(win_spec.strip_components, 0);
        let linux_spec = uv
            .resolve_artifact(
                &client,
                "0.14.0",
                Platform {
                    os: OsKind::Linux,
                    arch: ArchKind::X64,
                },
            )
            .expect("uv linux artifact");
        assert_eq!(linux_spec.strip_components, 1);
    }
}

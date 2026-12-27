pub mod backend;
pub mod builtin_catalog;
pub mod bun;
pub mod community;
pub mod declarative;
pub mod deno;
pub mod error;
pub mod github;
pub mod golang;
pub mod java;
pub mod lua_plugin;
pub mod node;
pub mod platform;
pub mod python;
pub mod registry;
pub mod rust_lang;
pub mod version;
pub mod zig;

pub use backend::{
    ArchiveFormat, ArtifactSpec, BackendSource, ToolBackend, ToolInfo, infer_archive_format,
    parse_checksum_line,
};
pub use bun::BunBackend;
pub use community::{
    CommunityPluginEntry, VFOX_COMMUNITY_INDEX_URL, fetch_community_index, find_community_plugin,
    install_github_lua_plugin, parse_github_repo_slug, search_community_plugins,
};
pub use declarative::{
    AssetTemplate, DeclarativePlugin, DeclarativePluginManifest, PluginVersionSource,
    render_plugin_template,
};
pub use deno::DenoBackend;
pub use error::PluginError;
pub use github::{github_get, github_token, is_github_api_url};
pub use golang::GoBackend;
pub use java::JavaBackend;
pub use lua_plugin::LuaPlugin;
pub use node::NodeBackend;
pub use platform::{ArchKind, OsKind, Platform};
pub use python::PythonBackend;
pub use registry::{PluginRegistry, canonical_name};
pub use rust_lang::RustBackend;
pub use version::{
    RemoteVersion, compare_version_strings, parse_loose_semver, select_matching_version,
};
pub use zig::ZigBackend;

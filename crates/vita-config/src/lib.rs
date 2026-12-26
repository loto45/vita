pub mod directive;
pub mod error;
pub mod legacy;
pub mod resolve;
pub mod schema;

pub use directive::{parse_directive_line, parse_file_directives};
pub use error::ConfigError;
pub use legacy::{ConfigSource, LegacyToolEntry, discover_legacy_tools};
pub use resolve::{
    EffectiveSettings, ResolveOptions, ResolvedConfig, ResolvedTool, detect_directory_tools,
    resolve_config,
};
pub use schema::{
    CONFIG_FILE_NAME, DetailedTaskConfig, DetailedToolConfig, ProfileConfig, SettingsConfig,
    TaskConfig, ToolSpec, ToolVersionValue, VitaConfig, is_valid_tool_name, upsert_tool_in_file,
};

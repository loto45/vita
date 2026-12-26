use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum TaskError {
    #[error("unknown task '{0}'")]
    UnknownTask(String),
    #[error("task '{task}' depends on unknown task '{dependency}'")]
    MissingDependency { task: String, dependency: String },
    #[error("cyclic task dependency detected involving '{0}'")]
    CyclicDependency(String),
    #[error("task '{task}' exited with status {code}")]
    CommandFailed { task: String, code: i32 },
    #[error("i/o error at '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to execute task '{task}': {message}")]
    Execution { task: String, message: String },
}

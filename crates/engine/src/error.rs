use thiserror::Error;

/// Core engine errors returned across IPC and disk/database operations.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum EngineError {
    /// Input validation failed (e.g. unsupported URL scheme, invalid path, or out-of-range setting).
    #[error("invalid input: {0}")]
    InvalidInput(String),

    /// Requested resource or record could not be found.
    #[error("not found: {0}")]
    NotFound(String),

    /// Operation blocked by a domain rule (e.g. deleting the last library or a library with active transfers).
    #[error("conflict: {0}")]
    Conflict(String),

    /// SQLite database or migration error.
    #[error("database error: {0}")]
    Database(String),

    /// Serialization or JSON parsing failure.
    #[error("serialization error: {0}")]
    Serialization(String),

    /// Filesystem I/O failure.
    #[error("io error: {0}")]
    Io(String),
}

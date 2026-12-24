//! Typed errors returned by core scene, undo, command, and serialization operations.

use thiserror::Error;

/// Unified error type for `anvil3d-core`.
#[derive(Debug, Error)]
pub enum CoreError {
    #[error("object not found: {0}")]
    ObjectNotFound(String),

    #[error("mesh not found: {0}")]
    MeshNotFound(String),

    #[error("material not found: {0}")]
    MaterialNotFound(String),

    #[error("collection not found: {0}")]
    CollectionNotFound(String),

    #[error("invalid hierarchy: parenting would create a cycle")]
    HierarchyCycle,

    #[error("invalid parameter: {0}")]
    InvalidParam(String),

    #[error("invalid project file: {0}")]
    InvalidProjectFile(String),

    #[error("unsupported project format version {found} (max supported: {supported})")]
    UnsupportedVersion { found: u32, supported: u32 },

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, CoreError>;

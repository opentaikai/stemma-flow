//! Errors at the application boundary.
//!
//! Storage and domain failures arrive as [`DbError`]; this type adds the
//! orchestration states the tree window can produce (no active tree, a busy
//! connection, a running job) and maps to `UiStatus` text at the edge.

use thiserror::Error;

use crate::db::DbError;

#[derive(Debug, Error)]
pub enum AppError {
    #[error(transparent)]
    Db(#[from] DbError),

    #[error("No tree is open")]
    NoTree,

    /// The tree failed to open; carries the original message.
    #[error("{0}")]
    Unavailable(String),

    #[error("database connection is busy")]
    ConnectionBusy,

    #[error("Another operation is running")]
    JobBusy,

    #[error("Operation cancelled")]
    Cancelled,

    #[error("{0}")]
    Validation(String),

    /// A ZIP archive could not be read or written.
    #[error("{0}")]
    Archive(String),

    /// A backup or share manifest was missing, malformed or unsupported.
    #[error("{0}")]
    Manifest(String),

    #[error(transparent)]
    Io(#[from] std::io::Error),
}

impl AppError {
    pub fn validation(message: impl Into<String>) -> Self {
        Self::Validation(message.into())
    }

    pub fn archive(message: impl Into<String>) -> Self {
        Self::Archive(message.into())
    }

    pub fn manifest(message: impl Into<String>) -> Self {
        Self::Manifest(message.into())
    }

    /// Whether this is SQLite writer contention rather than a real failure.
    pub fn is_lock(&self) -> bool {
        match self {
            Self::Db(error) => error.is_lock(),
            _ => false,
        }
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Db(DbError::Sqlite(error))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_connection_states() {
        assert_eq!(AppError::NoTree.to_string(), "No tree is open");
        assert_eq!(
            AppError::ConnectionBusy.to_string(),
            "database connection is busy"
        );
        assert_eq!(
            AppError::JobBusy.to_string(),
            "Another operation is running"
        );
        assert_eq!(
            AppError::Unavailable("unable to open tree".to_string()).to_string(),
            "unable to open tree"
        );
    }

    #[test]
    fn wraps_db_errors_transparently() {
        let error = AppError::from(DbError::not_found("person", "p1"));
        assert_eq!(error.to_string(), "no person with id p1");
        assert!(matches!(error, AppError::Db(DbError::NotFound { .. })));
    }

    #[test]
    fn keeps_archive_and_manifest_failures_distinct() {
        let archive = AppError::archive("invalid Zip archive");
        assert_eq!(archive.to_string(), "invalid Zip archive");
        assert!(matches!(archive, AppError::Archive(_)));

        let manifest = AppError::manifest("invalid backup manifest: missing version");
        assert_eq!(
            manifest.to_string(),
            "invalid backup manifest: missing version"
        );
        assert!(matches!(manifest, AppError::Manifest(_)));
    }

    #[test]
    fn classifies_lock_errors_through_the_db_wrapper() {
        let locked = AppError::from(DbError::from(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY),
            None,
        )));
        assert!(locked.is_lock());
        assert!(!AppError::JobBusy.is_lock());
        assert!(!AppError::validation("not a lock").is_lock());
    }
}

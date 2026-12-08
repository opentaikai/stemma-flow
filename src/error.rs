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

    #[error("{0}")]
    Validation(String),

    #[error(transparent)]
    Io(#[from] std::io::Error),
}

impl AppError {
    pub fn validation(message: impl Into<String>) -> Self {
        Self::Validation(message.into())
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

/// Temporary bridge while most app methods still return `String`.
impl From<AppError> for String {
    fn from(error: AppError) -> Self {
        error.to_string()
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
    fn classifies_lock_errors_through_the_db_wrapper() {
        let locked = AppError::from(DbError::from(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY),
            None,
        )));
        assert!(locked.is_lock());
        assert!(!AppError::JobBusy.is_lock());
        assert!(!AppError::validation("not a lock").is_lock());
    }

    #[test]
    fn converts_into_a_string_for_unconverted_callers() {
        let message: String = AppError::JobBusy.into();
        assert_eq!(message, "Another operation is running");
    }
}

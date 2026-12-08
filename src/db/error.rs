//! Typed errors for the storage and domain layer.
//!
//! The [`DbError`] variants let callers tell a missing record from a rule
//! violation or a SQLite failure without matching on message text. Message
//! text is kept stable because the UI and several tests display it directly.

use thiserror::Error;

/// An error produced while reading or writing a tree.
#[derive(Debug, Error)]
pub enum DbError {
    /// A record referenced by an operation does not exist.
    #[error("no {entity} with id {id}")]
    NotFound { entity: &'static str, id: String },

    /// Input or operation rules rejected the request.
    #[error("{0}")]
    Validation(String),

    /// The request conflicts with the current state, such as a stale draft.
    #[error("{0}")]
    Conflict(String),

    /// SQLite rejected the statement.
    #[error(transparent)]
    Sqlite(#[from] rusqlite::Error),

    /// A stored JSON payload could not be encoded or decoded.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

impl DbError {
    /// A missing row in `entity`, rendered as "no {entity} with id {id}".
    pub fn not_found(entity: &'static str, id: impl Into<String>) -> Self {
        Self::NotFound {
            entity,
            id: id.into(),
        }
    }

    pub fn validation(message: impl Into<String>) -> Self {
        Self::Validation(message.into())
    }

    pub fn conflict(message: impl Into<String>) -> Self {
        Self::Conflict(message.into())
    }

    /// Whether this is SQLite writer contention rather than a real failure.
    pub fn is_lock(&self) -> bool {
        matches!(
            self,
            Self::Sqlite(error)
                if matches!(
                    error.sqlite_error_code(),
                    Some(
                        rusqlite::ffi::ErrorCode::DatabaseBusy
                            | rusqlite::ffi::ErrorCode::DatabaseLocked
                    )
                )
        )
    }
}

/// Result alias used by the storage and domain layer.
pub type DbResult<T> = std::result::Result<T, DbError>;

/// Temporary bridge while unconverted callers still return `String`.
impl From<DbError> for String {
    fn from(error: DbError) -> Self {
        error.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_missing_records_with_the_existing_text() {
        assert_eq!(
            DbError::not_found("person", "p1").to_string(),
            "no person with id p1"
        );
        assert_eq!(
            DbError::validation("enter at least a first or last name").to_string(),
            "enter at least a first or last name"
        );
        assert_eq!(
            DbError::conflict("record changed since the draft was saved").to_string(),
            "record changed since the draft was saved"
        );
    }

    #[test]
    fn classifies_sqlite_lock_errors() {
        for code in [rusqlite::ffi::SQLITE_BUSY, rusqlite::ffi::SQLITE_LOCKED] {
            let error = DbError::from(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(code),
                None,
            ));
            assert!(error.is_lock(), "{} should be a lock error", error);
        }

        let ordinary = DbError::from(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_ERROR),
            None,
        ));
        assert!(!ordinary.is_lock());
        assert!(!DbError::validation("not a lock").is_lock());
    }

    #[test]
    fn sqlite_errors_stay_transparent() {
        let error = DbError::from(rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_BUSY),
            Some("database is locked".to_string()),
        ));
        assert!(matches!(error, DbError::Sqlite(_)));
        assert!(error.to_string().contains("database is locked"));
    }

    #[test]
    fn converts_into_a_string_for_unconverted_callers() {
        let message: String = DbError::not_found("source", "s1").into();
        assert_eq!(message, "no source with id s1");
    }
}

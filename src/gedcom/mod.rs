//! GEDCOM 5.5.1 and 7.0 import/export engine.

pub mod export;
pub mod import;
pub mod version;

#[cfg(test)]
mod tests;

pub use export::{
    ExportOptions, export_to_gedcom, export_to_gedcom_file, export_to_gedcom_file_with_progress,
    export_to_gedcom_with_bases, export_to_gedcom_with_options,
};
pub use import::{
    import_gedcom, import_gedcom_with_base, import_gedcom_with_bases,
    import_gedcom_with_bases_progress,
};
pub use version::GedcomVersion;

use thiserror::Error;

/// Summary of a completed import, including recoverable parse problems.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ImportReport {
    pub people: usize,
    pub families: usize,
    pub child_links: usize,
    pub events: usize,
    pub citations: usize,
    pub participants: usize,
    /// Dialect declared by the imported document's `HEAD.GEDC.VERS` line.
    pub source_version: Option<GedcomVersion>,
    pub warnings: Vec<String>,
}

/// Errors that abort a GEDCOM operation.
///
/// Recoverable parse problems (dangling pointers, malformed lines) are not
/// errors; they are collected as warnings in the import report instead.
#[derive(Debug, Error)]
pub enum GedcomError {
    #[error("I/O error while reading GEDCOM data: {0}")]
    Io(#[from] std::io::Error),
    #[error("database error during GEDCOM transfer: {0}")]
    Db(#[from] rusqlite::Error),
    #[error(transparent)]
    Store(#[from] crate::db::DbError),
    #[error("GEDCOM transfer cancelled")]
    Cancelled,
}

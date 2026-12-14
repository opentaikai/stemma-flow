//! Import, export and tree creation helpers.

use std::path::Path;

use crate::db;
use crate::error::AppError;
use crate::gedcom::{
    ExportOptions, GedcomError, ImportReport, export_to_gedcom_file_with_progress,
    import_gedcom_with_bases_progress,
};

/// Creates a fresh database file at `path` with the schema initialised.
///
/// This is the dialog-free half of the "Create New Family Tree" action.
pub(crate) fn create_tree(path: &Path) -> Result<(), AppError> {
    let conn = db::open_connection(path)?;
    db::init_db(&conn)?;
    Ok(())
}

/// Opens `source` and streams it into the database at `db_path`.
#[cfg(test)]
pub(crate) fn perform_import(db_path: &Path, source: &Path) -> Result<ImportReport, AppError> {
    perform_import_with_progress(db_path, source, |_| true)
}

/// Streams a GEDCOM import while reporting record progress and accepting
/// cancellation.
pub(crate) fn perform_import_with_progress(
    db_path: &Path,
    source: &Path,
    progress: impl FnMut(usize) -> bool + 'static,
) -> Result<ImportReport, AppError> {
    let mut conn = db::open_connection(db_path)?;
    db::init_db(&conn)?;
    let file = std::fs::File::open(source)?;
    let report = import_gedcom_with_bases_progress(
        &mut conn,
        std::io::BufReader::new(file),
        source.parent(),
        db_path.parent(),
        progress,
    )
    .map_err(transfer_error)?;
    let _ = conn.execute_batch("PRAGMA optimize; PRAGMA wal_checkpoint(PASSIVE);");
    Ok(report)
}

/// Serializes the database at `db_path` into a UTF-8 GEDCOM file at `dest`.
///
/// Returns the number of bytes written.
#[cfg(test)]
pub(crate) fn perform_export(
    db_path: &Path,
    dest: &Path,
    options: &ExportOptions,
) -> Result<usize, AppError> {
    perform_export_with_progress(db_path, dest, options, |_, _| true)
}

/// Streams a GEDCOM export while reporting visible people progress and
/// accepting cancellation.
pub(crate) fn perform_export_with_progress(
    db_path: &Path,
    dest: &Path,
    options: &ExportOptions,
    mut progress: impl FnMut(usize, usize) -> bool,
) -> Result<usize, AppError> {
    let conn = db::open_connection(db_path)?;
    db::init_db(&conn)?;
    let bytes =
        export_to_gedcom_file_with_progress(&conn, options, db_path.parent(), dest, &mut progress)
            .map_err(transfer_error)?;
    Ok(bytes as usize)
}

fn transfer_error(error: GedcomError) -> AppError {
    match error {
        GedcomError::Cancelled => AppError::Cancelled,
        other => AppError::Unavailable(other.to_string()),
    }
}

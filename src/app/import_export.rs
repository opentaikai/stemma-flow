//! Import, export and tree creation helpers.

use std::path::Path;

use crate::db;

use crate::gedcom::{ExportOptions, ImportReport, export_to_gedcom_with_bases};

/// Creates a fresh database file at `path` with the schema initialised.
///
/// This is the dialog-free half of the "Create New Family Tree" action.
pub(crate) fn create_tree(path: &Path) -> Result<(), String> {
    let conn = db::open_connection(path).map_err(|error| error.to_string())?;
    db::init_db(&conn).map_err(|error| error.to_string())
}

/// Opens `source` and streams it into the database at `db_path`.
pub(crate) fn perform_import(db_path: &Path, source: &Path) -> Result<ImportReport, String> {
    let mut conn = db::open_connection(db_path).map_err(|error| error.to_string())?;
    db::init_db(&conn).map_err(|error| error.to_string())?;
    let file = std::fs::File::open(source).map_err(|error| error.to_string())?;
    crate::gedcom::import_gedcom_with_bases(
        &mut conn,
        std::io::BufReader::new(file),
        source.parent(),
        db_path.parent(),
    )
    .map_err(|error| error.to_string())
}

/// Serializes the database at `db_path` into a UTF-8 GEDCOM file at `dest`.
///
/// Returns the number of bytes written.
pub(crate) fn perform_export(
    db_path: &Path,
    dest: &Path,
    options: &ExportOptions,
) -> Result<usize, String> {
    let conn = db::open_connection(db_path).map_err(|error| error.to_string())?;
    db::init_db(&conn).map_err(|error| error.to_string())?;
    let gedcom = export_to_gedcom_with_bases(&conn, options, db_path.parent())
        .map_err(|error| error.to_string())?;
    std::fs::write(dest, gedcom.as_bytes()).map_err(|error| error.to_string())?;
    Ok(gedcom.len())
}

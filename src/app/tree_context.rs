//! Active tree database, selection and change tracking.

use std::cell::{Ref, RefCell, RefMut};
use std::path::{Path, PathBuf};

use rusqlite::Connection;

use crate::db;
use crate::error::AppError;
use crate::gedcom::ImportReport;

use super::Changes;

/// Owns the active tree connection, selection and pending-change set.
#[derive(Default)]
pub(super) struct TreeContext {
    pub(super) active_db: Option<PathBuf>,
    pub(super) conn: RefCell<Option<Connection>>,
    pub(super) conn_error: Option<String>,
    pub(super) selected_person_id: Option<String>,
    pub(super) changes: Changes,
    pub(super) new_import_report: Option<ImportReport>,
    pub(super) pending_recent_path: Option<PathBuf>,
}

impl TreeContext {
    /// The tree database currently open, if any.
    pub(crate) fn active_db(&self) -> Option<&Path> {
        self.active_db.as_deref()
    }

    /// Makes `path` the active tree and clears any stale selection.
    pub(crate) fn activate_tree(&mut self, path: impl Into<PathBuf>) {
        let path = path.into();
        match db::open_connection(&path) {
            Ok(conn) => {
                *self.conn.get_mut() = Some(conn);
                self.conn_error = None;
            }
            Err(error) => {
                *self.conn.get_mut() = None;
                self.conn_error = Some(error.to_string());
            }
        }
        self.active_db = Some(path);
        self.selected_person_id = None;
        self.changes = Changes::default();
    }

    /// Unloads the active tree so the welcome dashboard takes over.
    pub(crate) fn close_tree(&mut self) {
        *self.conn.get_mut() = None;
        self.conn_error = None;
        self.active_db = None;
        self.selected_person_id = None;
        self.changes = Changes::default();
    }

    /// Person under the most recent canvas click, if any.
    pub(crate) fn selected_person_id(&self) -> Option<&str> {
        self.selected_person_id.as_deref()
    }

    /// Records the canvas selection; `None` clears it.
    pub(crate) fn set_selected_person(&mut self, person_id: Option<String>) {
        self.selected_person_id = person_id;
    }

    /// Drains the changes accumulated since the last UI refresh.
    pub(crate) fn take_changes(&mut self) -> Changes {
        std::mem::take(&mut self.changes)
    }

    /// Whether any tree or row data changed since the last refresh.
    #[cfg(test)]
    pub(crate) fn has_pending_changes(&self) -> bool {
        !self.changes.is_empty()
    }

    pub(super) fn mark_tree_changed(&mut self) {
        self.changes = Changes {
            tree: true,
            ..Changes::default()
        };
    }

    pub(super) fn mark_rows_changed(&mut self) {
        if !self.changes.tree {
            self.changes.rows = true;
            self.changes.people.clear();
        }
    }

    pub(super) fn mark_people_changed(&mut self, person_ids: impl IntoIterator<Item = String>) {
        if !self.changes.tree && !self.changes.rows {
            self.changes.people.extend(person_ids);
        }
    }

    /// Shared access to the active tree's UI-thread connection.
    pub(super) fn conn(&self) -> Result<Ref<'_, Connection>, AppError> {
        let slot = self
            .conn
            .try_borrow()
            .map_err(|_| AppError::ConnectionBusy)?;
        Ref::filter_map(slot, |slot| slot.as_ref()).map_err(|_| self.no_connection_error())
    }

    /// Exclusive access to the active tree's UI-thread connection.
    pub(super) fn conn_mut(&self) -> Result<RefMut<'_, Connection>, AppError> {
        let slot = self
            .conn
            .try_borrow_mut()
            .map_err(|_| AppError::ConnectionBusy)?;
        RefMut::filter_map(slot, |slot| slot.as_mut()).map_err(|_| self.no_connection_error())
    }

    fn no_connection_error(&self) -> AppError {
        match &self.conn_error {
            Some(message) => AppError::Unavailable(message.clone()),
            None => AppError::NoTree,
        }
    }

    /// Runs `f` with shared access to the active tree's UI-thread connection.
    pub(super) fn with_conn<T>(
        &self,
        f: impl FnOnce(&Connection) -> Result<T, crate::db::DbError>,
    ) -> Result<T, AppError> {
        let conn = self.conn()?;
        f(&conn).map_err(AppError::from)
    }
}

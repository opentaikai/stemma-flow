//! LDS ordinance actions.

use crate::db::lds::{self as lds_store, LdsOrdinanceDraft, LdsOrdinanceRecord};
use crate::error::AppError;

use super::{StemmaApp, UiStatus};

impl StemmaApp {
    /// Loads a person's LDS ordinances and spouse-family sealings.
    pub(crate) fn load_lds_ordinances(
        &self,
        person_id: &str,
    ) -> Result<Vec<LdsOrdinanceRecord>, AppError> {
        let conn = self.tree.conn()?;
        Ok(lds_store::list_person_lds_ordinances(&conn, person_id)?)
    }

    /// Inserts or updates one LDS ordinance.
    pub(crate) fn save_lds_ordinance(
        &mut self,
        person_id: &str,
        draft: &LdsOrdinanceDraft,
    ) -> Result<String, AppError> {
        let mut conn = self.tree.conn_mut()?;
        let id = lds_store::save_lds_ordinance(&mut conn, person_id, draft)?;
        drop(conn);
        self.tree.mark_rows_changed();
        self.set_status(UiStatus::success("status.lds_saved"));
        Ok(id)
    }

    /// Deletes one LDS ordinance.
    pub(crate) fn delete_lds_ordinance(
        &mut self,
        person_id: &str,
        event_id: &str,
    ) -> Result<(), AppError> {
        let mut conn = self.tree.conn_mut()?;
        lds_store::delete_lds_ordinance(&mut conn, person_id, event_id)?;
        drop(conn);
        self.tree.mark_rows_changed();
        self.set_status(UiStatus::success("status.lds_deleted"));
        Ok(())
    }
}

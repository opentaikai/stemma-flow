//! Tree settings, alternate names and privacy.

use crate::db::names::{self as name_store, AlternateName, AlternateNameDraft};
use crate::db::privacy::{
    self as privacy_store, DEFAULT_LIVING_AGE, PersonPrivacy, PrivacySnapshot,
};
use crate::db::settings as settings_store;
use crate::error::AppError;

use super::{StemmaApp, UiStatus};

impl StemmaApp {
    /// Loads the active tree's display settings.
    #[cfg(test)]
    pub(crate) fn tree_settings(&self) -> Result<settings_store::TreeSettings, AppError> {
        let conn = self.tree.conn()?;
        Ok(settings_store::load_tree_settings(&conn)?)
    }

    /// Updates the active tree's surname-first preference.
    pub(crate) fn set_surname_first(&mut self, surname_first: bool) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        settings_store::set_surname_first(&conn, surname_first)?;
        drop(conn);
        self.set_status(UiStatus::success("status.display_preference_updated"));
        Ok(())
    }

    /// Stores or clears the active tree's root person.
    pub(crate) fn set_root_person(&mut self, person_id: Option<&str>) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        Ok(settings_store::set_root_person(&conn, person_id)?)
    }

    /// Lists a person's alternate names.
    pub(crate) fn alternate_names(&self, person_id: &str) -> Result<Vec<AlternateName>, AppError> {
        let conn = self.tree.conn()?;
        Ok(name_store::list_alternate_names(&conn, person_id)?)
    }

    /// Inserts or updates an alternate name.
    pub(crate) fn save_alternate_name(
        &mut self,
        person_id: &str,
        draft: &AlternateNameDraft,
    ) -> Result<String, AppError> {
        let mut conn = self.tree.conn_mut()?;
        let id = name_store::save_alternate_name(&mut conn, person_id, draft)?;
        drop(conn);
        self.set_status(UiStatus::success("status.alternate_name_saved"));
        Ok(id)
    }

    /// Deletes an alternate name.
    pub(crate) fn delete_alternate_name(&mut self, id: &str) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        name_store::delete_alternate_name(&conn, id)?;
        drop(conn);
        self.set_status(UiStatus::success("status.alternate_name_deleted"));
        Ok(())
    }

    /// Loads the selected person's privacy flags and event list.
    pub(crate) fn person_privacy(
        &self,
        person_id: &str,
    ) -> Result<Option<PersonPrivacy>, AppError> {
        let conn = self.tree.conn()?;
        let year = privacy_store::current_year(&conn)?;
        Ok(privacy_store::load_person_privacy(
            &conn,
            person_id,
            year,
            DEFAULT_LIVING_AGE,
        )?)
    }

    /// Loads privacy and living state for every person in one pass.
    pub(crate) fn privacy_snapshot(
        &self,
    ) -> Result<std::collections::HashMap<String, PrivacySnapshot>, AppError> {
        let conn = self.tree.conn()?;
        let year = privacy_store::current_year(&conn)?;
        Ok(privacy_store::load_privacy_snapshot(
            &conn,
            year,
            DEFAULT_LIVING_AGE,
        )?)
    }

    /// Updates a person's private flag.
    pub(crate) fn set_person_private(
        &mut self,
        person_id: &str,
        private: bool,
    ) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        privacy_store::set_person_private(&conn, person_id, private)?;
        drop(conn);
        self.set_status(UiStatus::success("status.privacy_updated"));
        Ok(())
    }

    /// Updates the Auto/Living/Deceased override.
    pub(crate) fn set_living_override(
        &mut self,
        person_id: &str,
        override_value: Option<bool>,
    ) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        privacy_store::set_living_override(&conn, person_id, override_value)?;
        drop(conn);
        self.set_status(UiStatus::success("status.living_status_updated"));
        Ok(())
    }

    /// Updates an event's private flag.
    pub(crate) fn set_event_private(
        &mut self,
        event_id: &str,
        private: bool,
    ) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        privacy_store::set_event_private(&conn, event_id, private)?;
        drop(conn);
        self.set_status(UiStatus::success("status.fact_privacy_updated"));
        Ok(())
    }
}

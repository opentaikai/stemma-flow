//! Events, fact types, places and repositories.
//!
//! Every successful write marks the scene data it invalidates. The UI drains
//! these through `take_changes` instead of reloading the scene itself.

use crate::db::events::{
    self as event_store, EventListRow, PersonEventRow, PlaceEventDraft, PlaceEventRecord,
};
use crate::db::facts::{
    self as fact_store, FactRoleDraft, FactTypeDraft, FactTypeRecord, FactTypeSummary,
};
use crate::db::participants::{self as participant_store, EventContext, ParticipantDraft};
use crate::db::places::{self as place_store, PlaceDraft, PlaceRecord, PlaceSummary, PlaceUsage};
use crate::db::repositories::{
    self as repository_store, RepositoryDraft, RepositoryRecord, RepositorySummary,
};

use crate::error::AppError;

use super::{StemmaApp, UiStatus};

impl StemmaApp {
    /// Loads an event with its roles and participants.
    pub(crate) fn load_event_context(
        &self,
        event_id: &str,
        surname_first: bool,
    ) -> Result<Option<EventContext>, AppError> {
        let conn = self.tree.conn()?;
        Ok(participant_store::load_event_context(
            &conn,
            event_id,
            surname_first,
        )?)
    }

    /// Replaces an event's participants.
    pub(crate) fn save_event_participants(
        &mut self,
        event_id: &str,
        participants: &[ParticipantDraft],
    ) -> Result<(), AppError> {
        let mut conn = self.tree.conn_mut()?;
        participant_store::save_event_participants(&mut conn, event_id, participants)?;
        drop(conn);
        self.tree.mark_rows_changed();
        self.set_status(UiStatus::success("status.witnesses_saved"));
        Ok(())
    }

    /// Lists fact types with role/event counts.
    pub(crate) fn list_fact_types(&self) -> Result<Vec<FactTypeSummary>, AppError> {
        let conn = self.tree.conn()?;
        Ok(fact_store::list_fact_type_summaries(&conn)?)
    }

    /// Loads one fact type and its roles.
    pub(crate) fn load_fact_type(&self, key: &str) -> Result<Option<FactTypeRecord>, AppError> {
        let conn = self.tree.conn()?;
        Ok(fact_store::load_fact_type(&conn, key)?)
    }

    /// Inserts or updates a custom fact type.
    pub(crate) fn save_fact_type(&mut self, draft: &FactTypeDraft) -> Result<String, AppError> {
        let mut conn = self.tree.conn_mut()?;
        let key = fact_store::save_fact_type(&mut conn, draft)?;
        drop(conn);
        self.tree.mark_rows_changed();
        self.set_status(UiStatus::success("status.fact_type_saved"));
        Ok(key)
    }

    /// Replaces the roles of a fact type, including built-ins.
    pub(crate) fn save_fact_roles(
        &mut self,
        key: &str,
        roles: &[FactRoleDraft],
    ) -> Result<(), AppError> {
        let mut conn = self.tree.conn_mut()?;
        fact_store::save_fact_roles(&mut conn, key, roles)?;
        drop(conn);
        self.tree.mark_rows_changed();
        self.set_status(UiStatus::success("status.fact_roles_saved"));
        Ok(())
    }

    /// Deletes an unused custom fact type.
    pub(crate) fn delete_fact_type(&mut self, key: &str) -> Result<(), AppError> {
        let mut conn = self.tree.conn_mut()?;
        fact_store::delete_fact_type(&mut conn, key)?;
        drop(conn);
        self.tree.mark_rows_changed();
        self.set_status(UiStatus::success("status.fact_type_deleted"));
        Ok(())
    }

    /// Lists places with their event counts.
    pub(crate) fn list_places(&self) -> Result<Vec<PlaceSummary>, AppError> {
        let conn = self.tree.conn()?;
        Ok(place_store::list_places(&conn)?)
    }

    /// Loads one place for editing.
    pub(crate) fn load_place(&self, id: &str) -> Result<Option<PlaceRecord>, AppError> {
        let conn = self.tree.conn()?;
        Ok(place_store::load_place(&conn, id)?)
    }

    /// Lists the events that use a place.
    pub(crate) fn place_usage(
        &self,
        id: &str,
        surname_first: bool,
    ) -> Result<Vec<PlaceUsage>, AppError> {
        let conn = self.tree.conn()?;
        Ok(place_store::list_place_usage(&conn, id, surname_first)?)
    }

    /// Returns the places linked to any of `person_ids`.
    pub(crate) fn place_ids_for_people(
        &self,
        person_ids: &[String],
    ) -> Result<std::collections::HashSet<String>, AppError> {
        let conn = self.tree.conn()?;
        Ok(place_store::place_ids_for_people(&conn, person_ids)?)
    }

    /// Loads one event for editing from the place list.
    pub(crate) fn load_event(&self, id: &str) -> Result<Option<PlaceEventRecord>, AppError> {
        let conn = self.tree.conn()?;
        Ok(event_store::load_event(&conn, id)?)
    }

    /// Loads every event connected to a person for comparison.
    pub(crate) fn load_person_events(
        &self,
        person_id: &str,
    ) -> Result<Vec<PersonEventRow>, AppError> {
        let conn = self.tree.conn()?;
        Ok(event_store::list_person_events(&conn, person_id)?)
    }

    /// Loads every event in the tree for the global Events view.
    pub(crate) fn list_events(&self) -> Result<Vec<EventListRow>, AppError> {
        let conn = self.tree.conn()?;
        Ok(event_store::list_events(&conn)?)
    }

    /// Updates an event's date, description and privacy.
    pub(crate) fn save_event(&mut self, draft: &PlaceEventDraft) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        event_store::save_event(&conn, draft)?;
        drop(conn);
        self.tree.mark_rows_changed();
        self.set_status(UiStatus::success("status.event_saved"));
        Ok(())
    }

    /// Inserts or updates a place.
    pub(crate) fn save_place(&mut self, draft: &PlaceDraft) -> Result<String, AppError> {
        let mut conn = self.tree.conn_mut()?;
        let id = place_store::save_place(&mut conn, draft)?;
        drop(conn);
        self.tree.mark_rows_changed();
        self.set_status(UiStatus::success("status.place_saved"));
        Ok(id)
    }

    /// Deletes a place; events lose their place reference.
    pub(crate) fn delete_place(&mut self, id: &str) -> Result<(), AppError> {
        let mut conn = self.tree.conn_mut()?;
        place_store::delete_place(&mut conn, id)?;
        drop(conn);
        self.tree.mark_rows_changed();
        self.set_status(UiStatus::success("status.place_deleted"));
        Ok(())
    }

    /// Lists repositories with their linked-source counts.
    pub(crate) fn list_repositories(&self) -> Result<Vec<RepositorySummary>, AppError> {
        let conn = self.tree.conn()?;
        Ok(repository_store::list_repositories(&conn)?)
    }

    /// Loads one repository for editing.
    pub(crate) fn load_repository(&self, id: &str) -> Result<Option<RepositoryRecord>, AppError> {
        let conn = self.tree.conn()?;
        Ok(repository_store::load_repository(&conn, id)?)
    }

    /// Inserts or updates a repository and its source links.
    pub(crate) fn save_repository(&mut self, draft: &RepositoryDraft) -> Result<String, AppError> {
        let mut conn = self.tree.conn_mut()?;
        let id = repository_store::save_repository(&mut conn, draft)?;
        drop(conn);
        self.tree.mark_rows_changed();
        self.set_status(UiStatus::success("status.repository_saved"));
        Ok(id)
    }

    /// Deletes a repository and its source links.
    pub(crate) fn delete_repository(&mut self, id: &str) -> Result<(), AppError> {
        let mut conn = self.tree.conn_mut()?;
        repository_store::delete_repository(&mut conn, id)?;
        drop(conn);
        self.tree.mark_rows_changed();
        self.set_status(UiStatus::success("status.repository_deleted"));
        Ok(())
    }
}

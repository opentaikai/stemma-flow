//! Person records, relations, drafts and audit actions.

use crate::db;
use crate::db::Pedigree;
use crate::db::merge::{self as merge_store, MergeDraft, MergePreview, MergeReport};
use crate::db::people::{self, ParentRole, PersonDetails};
use crate::error::AppError;
use crate::model::audit::{
    AuditAction, AuditEntry, AuditFilter, AuditInput, AuditLogRow, person_diff,
};

use super::{StemmaApp, UiStatus};

impl StemmaApp {
    /// Inserts an unlinked person into the active tree.
    pub(crate) fn add_person(&mut self, details: PersonDetails) -> Result<String, AppError> {
        let name = details.display_name();
        let mut conn = self.tree.conn_mut()?;
        let person_id = people::insert_person(&mut conn, details)?;
        drop(conn);
        self.tree.mark_tree_changed();
        self.set_status(UiStatus::success_args(
            "status.person_added",
            &[("name", name)],
        ));
        Ok(person_id)
    }

    /// Updates how a child is related to a family.
    pub(crate) fn set_child_pedigree(
        &mut self,
        family_id: &str,
        child_id: &str,
        pedigree: Pedigree,
    ) -> Result<(), AppError> {
        self.tree
            .with_conn(|conn| people::set_child_pedigree(conn, family_id, child_id, pedigree))?;
        self.tree.mark_rows_changed();
        Ok(())
    }

    /// Loads both sides of a potential duplicate merge.
    pub(crate) fn preview_people_merge(
        &self,
        keep_id: &str,
        merge_id: &str,
    ) -> Result<MergePreview, AppError> {
        let conn = self.tree.conn()?;
        Ok(merge_store::preview_merge(&conn, keep_id, merge_id)?)
    }

    /// Merges one person into another and deletes the merged record.
    pub(crate) fn merge_people(&mut self, draft: &MergeDraft) -> Result<MergeReport, AppError> {
        let mut conn = self.tree.conn_mut()?;
        let report = merge_store::merge_people(&mut conn, draft)?;
        drop(conn);
        if self.tree.selected_person_id.as_deref() == Some(draft.merge_id.as_str()) {
            self.tree.selected_person_id = Some(draft.keep_id.clone());
        }
        self.tree.mark_tree_changed();
        self.set_status(UiStatus::success_args(
            "status.person_merged",
            &[("name", draft.details.display_name())],
        ));
        Ok(report)
    }

    /// Removes a person; FK cascades clean up events, citations and links.
    pub(crate) fn delete_person(&mut self, person_id: &str) -> Result<(), AppError> {
        let mut conn = self.tree.conn_mut()?;
        people::delete_person(&mut conn, person_id)?;
        drop(conn);
        if self.tree.selected_person_id.as_deref() == Some(person_id) {
            self.tree.selected_person_id = None;
        }
        self.tree.mark_tree_changed();
        self.set_status(UiStatus::success("status.person_deleted"));
        Ok(())
    }

    /// Writes edited profile fields back over `person_id`.
    pub(crate) fn edit_person(
        &mut self,
        person_id: &str,
        details: PersonDetails,
    ) -> Result<(), AppError> {
        let name = details.display_name();
        let mut conn = self.tree.conn_mut()?;
        people::update_person(&mut conn, person_id, details)?;
        drop(conn);
        self.tree.mark_people_changed([person_id.to_string()]);
        self.set_status(UiStatus::success_args(
            "status.person_saved",
            &[("name", name)],
        ));
        Ok(())
    }

    /// Applies an audited profile update; audit mode must be enabled.
    pub(crate) fn edit_person_audited(
        &mut self,
        person_id: &str,
        details: PersonDetails,
        input: AuditInput,
        expected_base: Option<String>,
    ) -> Result<(), AppError> {
        let audit_mode = self.tree.with_conn(db::settings::audit_mode)?;
        if !audit_mode {
            return self.edit_person(person_id, details);
        }
        if !input.can_commit() {
            return Err(AppError::validation("a change explanation is required"));
        }
        let previous = self.tree.with_conn(|conn| {
            people::load_person_details(conn, person_id)?
                .ok_or_else(|| db::DbError::not_found("person", person_id))
        })?;
        let name = details.display_name();
        let entry = AuditEntry {
            user_id: crate::model::audit::author(&input.user_id),
            entity_type: "person".to_string(),
            entity_id: person_id.to_string(),
            entity_label: name.clone(),
            action: AuditAction::Updated,
            category: input.category,
            explanation: input.explanation.trim().to_string(),
            diff: person_diff(&previous, &details),
        };
        {
            let mut conn = self.tree.conn_mut()?;
            people::update_person_audited(
                &mut conn,
                person_id,
                details,
                Some(&entry),
                expected_base.as_deref(),
            )?;
        }
        self.tree.mark_people_changed([person_id.to_string()]);
        self.set_status(UiStatus::success_args(
            "status.person_saved",
            &[("name", name)],
        ));
        Ok(())
    }

    /// Stores a person's work-in-progress edit without touching the live record.
    pub(crate) fn save_person_draft(
        &self,
        person_id: &str,
        details: &PersonDetails,
    ) -> Result<(), AppError> {
        self.tree
            .with_conn(|conn| db::drafts::save(conn, person_id, details))
    }

    /// Loads a stored person draft, if any.
    pub(crate) fn person_draft(
        &self,
        person_id: &str,
    ) -> Result<Option<db::drafts::PersonDraft>, AppError> {
        self.tree
            .with_conn(|conn| db::drafts::load(conn, person_id))
    }

    /// Removes a stored person draft.
    pub(crate) fn delete_person_draft(&self, person_id: &str) -> Result<(), AppError> {
        self.tree
            .with_conn(|conn| db::drafts::delete(conn, person_id))
    }

    /// Enables or disables the audit-mode requirement for the active tree.
    pub(crate) fn set_audit_mode(&self, enabled: bool) -> Result<(), AppError> {
        self.tree
            .with_conn(|conn| db::settings::set_audit_mode(conn, enabled))
    }

    /// Loads audit rows and the total count for a filter.
    pub(crate) fn load_audit_logs(
        &self,
        filter: &AuditFilter,
        limit: Option<usize>,
    ) -> Result<(Vec<AuditLogRow>, usize), AppError> {
        self.tree.with_conn(|conn| {
            let rows = db::audit::list(conn, filter, limit)?;
            let total = db::audit::count(conn, filter)?;
            Ok((rows, total))
        })
    }

    /// Creates a new parent of `child_id` under `role` in one step.
    pub(crate) fn add_parent(
        &mut self,
        child_id: &str,
        role: ParentRole,
        details: PersonDetails,
    ) -> Result<String, AppError> {
        let name = details.display_name();
        let mut conn = self.tree.conn_mut()?;
        let person_id = people::link_parent(&mut conn, child_id, role, details)?;
        drop(conn);
        self.tree.mark_tree_changed();
        self.set_status(UiStatus::success_args(
            "status.person_added",
            &[("name", name)],
        ));
        Ok(person_id)
    }

    /// Creates a partner for `person_id` in a new family record.
    pub(crate) fn add_spouse(
        &mut self,
        person_id: &str,
        details: PersonDetails,
    ) -> Result<String, AppError> {
        let name = details.display_name();
        let mut conn = self.tree.conn_mut()?;
        let spouse_id = people::link_spouse(&mut conn, person_id, details)?;
        drop(conn);
        self.tree.mark_tree_changed();
        self.set_status(UiStatus::success_args(
            "status.person_added",
            &[("name", name)],
        ));
        Ok(spouse_id)
    }

    /// Adds a child to `person_id`'s primary family, creating it if needed.
    pub(crate) fn add_child(
        &mut self,
        person_id: &str,
        details: PersonDetails,
    ) -> Result<String, AppError> {
        let name = details.display_name();
        let mut conn = self.tree.conn_mut()?;
        let child_id = people::link_child(&mut conn, person_id, details)?;
        drop(conn);
        self.tree.mark_tree_changed();
        self.set_status(UiStatus::success_args(
            "status.person_added",
            &[("name", name)],
        ));
        Ok(child_id)
    }

    /// Links an existing person as `child_id`'s parent.
    pub(crate) fn link_existing_parent(
        &mut self,
        child_id: &str,
        parent_id: &str,
        role: ParentRole,
    ) -> Result<(), AppError> {
        let mut conn = self.tree.conn_mut()?;
        people::link_existing_parent(&mut conn, child_id, parent_id, role)?;
        drop(conn);
        self.finish_link()
    }

    /// Links an existing person as `person_id`'s spouse.
    pub(crate) fn link_existing_spouse(
        &mut self,
        person_id: &str,
        spouse_id: &str,
    ) -> Result<(), AppError> {
        let mut conn = self.tree.conn_mut()?;
        people::link_existing_spouse(&mut conn, person_id, spouse_id)?;
        drop(conn);
        self.finish_link()
    }

    /// Links an existing person as `parent_id`'s child.
    pub(crate) fn link_existing_child(
        &mut self,
        parent_id: &str,
        child_id: &str,
    ) -> Result<(), AppError> {
        let mut conn = self.tree.conn_mut()?;
        people::link_existing_child(&mut conn, parent_id, child_id)?;
        drop(conn);
        self.finish_link()
    }

    fn finish_link(&mut self) -> Result<(), AppError> {
        self.tree.mark_tree_changed();
        self.set_status(UiStatus::success("status.linked_existing_person"));
        Ok(())
    }
}

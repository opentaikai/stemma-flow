//! Citations, sources, groups, labels, bookmarks, tasks, associations and notes.

use crate::db::associations::{self, AssociationDraft, AssociationRecord, AssociationViewRow};
use crate::db::bookmarks::{self as bookmark_store, BookmarkPerson};
use crate::db::citations::{
    self as citation_store, CitationEdit, CitationListRow, CitationRecord, CitationTarget,
    SourceCitation,
};
use crate::db::groups::{self as group_store, GroupDraft, GroupMember, GroupRecord, GroupSummary};
use crate::db::labels::{
    self as label_store, LabelDraft, LabelMember, LabelRecord, LabelSummary, PersonLabel,
};
use crate::db::notes::{self as note_store, Note, NoteListRow, NoteOwner};
use crate::db::settings::{self as settings_store};
use crate::db::sources::{
    self as source_store, SourceDraft, SourceMergeReport, SourceOverview, SourceRecord,
    SourceSummary,
};
use crate::db::statistics::{self as statistics_store, TreeStatistics};
use crate::db::tasks::{
    self as task_store, TaskDraft, TaskLinkSummary, TaskOwner, TaskRecord, TaskSummary,
};
use crate::error::AppError;
use crate::model::book::BookDefinition;
use crate::model::source_template::SourceTemplate;

use super::{StemmaApp, UiStatus};

impl StemmaApp {
    /// Lists the citations attached to a person's events.
    pub(crate) fn list_person_citations(
        &self,
        person_id: &str,
    ) -> Result<Vec<CitationRecord>, AppError> {
        let conn = self.tree.conn()?;
        Ok(citation_store::list_person_citations(&conn, person_id)?)
    }

    /// Lists every citation in the tree with owners and usage.
    pub(crate) fn list_all_citations(
        &self,
        surname_first: bool,
    ) -> Result<Vec<CitationListRow>, AppError> {
        let conn = self.tree.conn()?;
        Ok(citation_store::list_all_citations(&conn, surname_first)?)
    }

    /// Updates a citation's page and quality values.
    pub(crate) fn save_citation(&mut self, edit: &CitationEdit) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        citation_store::save_citation(&conn, edit)?;
        drop(conn);
        self.set_status(UiStatus::success("status.citation_saved"));
        Ok(())
    }

    /// Lists the events the person inspector can attach citations to.
    pub(crate) fn citation_targets(
        &self,
        person_id: &str,
    ) -> Result<Vec<CitationTarget>, AppError> {
        let conn = self.tree.conn()?;
        Ok(citation_store::list_citation_targets(&conn, person_id)?)
    }

    /// Lists a source's citations for reuse, with usage counts.
    pub(crate) fn source_citations(
        &self,
        source_id: &str,
    ) -> Result<Vec<SourceCitation>, AppError> {
        let conn = self.tree.conn()?;
        Ok(citation_store::list_source_citations(&conn, source_id)?)
    }

    /// Attaches a source to a target event, creating the event if needed.
    pub(crate) fn add_citation(
        &mut self,
        source_id: &str,
        person_id: &str,
        target: &str,
        page: Option<&str>,
        data_date: Option<&str>,
    ) -> Result<String, AppError> {
        let mut conn = self.tree.conn_mut()?;
        let id =
            citation_store::add_citation(&mut conn, source_id, person_id, target, page, data_date)?;
        drop(conn);
        self.set_status(UiStatus::success("status.citation_added"));
        Ok(id)
    }

    /// Attaches an existing citation to another event.
    pub(crate) fn attach_citation(
        &mut self,
        citation_id: &str,
        person_id: &str,
        target: &str,
    ) -> Result<bool, AppError> {
        let mut conn = self.tree.conn_mut()?;
        let added = citation_store::attach_citation(&mut conn, citation_id, person_id, target)?;
        drop(conn);
        self.set_status(UiStatus::success(if added {
            "status.citation_attached"
        } else {
            "status.citation_already_attached"
        }));
        Ok(added)
    }

    /// Removes one citation-to-event link.
    pub(crate) fn detach_citation(
        &mut self,
        citation_id: &str,
        event_id: &str,
    ) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        citation_store::detach_citation(&conn, citation_id, event_id)?;
        drop(conn);
        self.set_status(UiStatus::success("status.citation_detached"));
        Ok(())
    }

    /// Deletes a citation without touching its source or event.
    pub(crate) fn delete_citation(&mut self, id: &str) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        citation_store::delete_citation(&conn, id)?;
        drop(conn);
        self.set_status(UiStatus::success("status.citation_deleted"));
        Ok(())
    }

    /// Loads the source template catalogue.
    pub(crate) fn source_templates(&self) -> Result<Vec<SourceTemplate>, AppError> {
        let conn = self.tree.conn()?;
        Ok(source_store::load_templates(&conn)?)
    }

    /// Lists sources with their citation counts.
    pub(crate) fn list_sources(&self) -> Result<Vec<SourceSummary>, AppError> {
        let conn = self.tree.conn()?;
        Ok(source_store::list_sources(&conn)?)
    }

    /// Lists sources with author, publication, citations and repositories.
    pub(crate) fn list_source_overviews(&self) -> Result<Vec<SourceOverview>, AppError> {
        let conn = self.tree.conn()?;
        Ok(source_store::list_source_overviews(&conn)?)
    }

    /// Counts the tree's records and event types.
    pub(crate) fn tree_statistics(&self) -> Result<TreeStatistics, AppError> {
        let conn = self.tree.conn()?;
        Ok(statistics_store::load(&conn)?)
    }

    /// Loads one source for editing.
    pub(crate) fn load_source(&self, id: &str) -> Result<Option<SourceRecord>, AppError> {
        let conn = self.tree.conn()?;
        Ok(source_store::load_source(&conn, id)?)
    }

    /// Inserts or updates a source.
    pub(crate) fn save_source(&mut self, draft: &SourceDraft) -> Result<String, AppError> {
        let mut conn = self.tree.conn_mut()?;
        let id = source_store::save_source(&mut conn, draft)?;
        drop(conn);
        self.set_status(UiStatus::success("status.source_saved"));
        Ok(id)
    }

    /// Merges one source into another, moving citations and links.
    pub(crate) fn merge_sources(
        &mut self,
        source_id: &str,
        target_id: &str,
    ) -> Result<SourceMergeReport, AppError> {
        let mut conn = self.tree.conn_mut()?;
        let report = source_store::merge_sources(&mut conn, source_id, target_id)?;
        drop(conn);
        self.set_status(UiStatus::success_plural(
            "status.source_merged",
            report.citations,
        ));
        Ok(report)
    }

    /// Deletes a source and its citations.
    pub(crate) fn delete_source(&mut self, id: &str) -> Result<(), AppError> {
        let mut conn = self.tree.conn_mut()?;
        source_store::delete_source(&mut conn, id)?;
        drop(conn);
        self.set_status(UiStatus::success("status.source_deleted"));
        Ok(())
    }

    /// Lists every static group with member counts.
    pub(crate) fn list_groups(&self) -> Result<Vec<GroupSummary>, AppError> {
        let conn = self.tree.conn()?;
        Ok(group_store::list_groups(&conn)?)
    }

    /// Lists groups containing one person.
    pub(crate) fn list_groups_for_person(
        &self,
        person_id: &str,
    ) -> Result<Vec<GroupSummary>, AppError> {
        let conn = self.tree.conn()?;
        Ok(group_store::list_groups_for_person(&conn, person_id)?)
    }

    /// Loads one group for editing.
    pub(crate) fn load_group(&self, id: &str) -> Result<Option<GroupRecord>, AppError> {
        let conn = self.tree.conn()?;
        Ok(group_store::load_group(&conn, id)?)
    }

    /// Inserts or updates a group.
    pub(crate) fn save_group(&mut self, draft: &GroupDraft) -> Result<String, AppError> {
        let conn = self.tree.conn()?;
        let id = group_store::save_group(&conn, draft)?;
        drop(conn);
        self.set_status(UiStatus::success("status.group_saved"));
        Ok(id)
    }

    /// Deletes one group and its memberships.
    pub(crate) fn delete_group(&mut self, id: &str) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        group_store::delete_group(&conn, id)?;
        drop(conn);
        self.set_status(UiStatus::success("status.group_deleted"));
        Ok(())
    }

    /// Lists the tree's saved family history books.
    pub(crate) fn list_books(&self) -> Result<Vec<BookDefinition>, AppError> {
        let conn = self.tree.conn()?;
        Ok(settings_store::load_books(&conn)?)
    }

    /// Stores the tree's family history books.
    pub(crate) fn save_books(&mut self, books: &[BookDefinition]) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        Ok(settings_store::save_books(&conn, books)?)
    }

    /// Lists bookmarked people in insertion order.
    pub(crate) fn list_bookmarks(
        &self,
        surname_first: bool,
    ) -> Result<Vec<BookmarkPerson>, AppError> {
        let conn = self.tree.conn()?;
        Ok(bookmark_store::list_bookmarks(&conn, surname_first)?)
    }

    /// Adds or removes a person bookmark.
    pub(crate) fn toggle_bookmark(&mut self, person_id: &str) -> Result<bool, AppError> {
        let conn = self.tree.conn()?;
        Ok(bookmark_store::toggle_bookmark(&conn, person_id)?)
    }

    /// Removes a person bookmark when present.
    pub(crate) fn remove_bookmark(&mut self, person_id: &str) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        Ok(bookmark_store::remove_bookmark(&conn, person_id)?)
    }

    /// Lists every coloured person label with member counts.
    pub(crate) fn list_labels(&self) -> Result<Vec<LabelSummary>, AppError> {
        let conn = self.tree.conn()?;
        Ok(label_store::list_labels(&conn)?)
    }

    /// Loads one label for editing.
    pub(crate) fn load_label(&self, id: &str) -> Result<Option<LabelRecord>, AppError> {
        let conn = self.tree.conn()?;
        Ok(label_store::load_label(&conn, id)?)
    }

    /// Inserts or updates a label.
    pub(crate) fn save_label(&mut self, draft: &LabelDraft) -> Result<String, AppError> {
        let conn = self.tree.conn()?;
        let id = label_store::save_label(&conn, draft)?;
        drop(conn);
        self.set_status(UiStatus::success("status.label_saved"));
        Ok(id)
    }

    /// Deletes one label and its assignments.
    pub(crate) fn delete_label(&mut self, id: &str) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        label_store::delete_label(&conn, id)?;
        drop(conn);
        self.set_status(UiStatus::success("status.label_deleted"));
        Ok(())
    }

    /// Lists a label's members.
    pub(crate) fn list_label_members(
        &self,
        label_id: &str,
        surname_first: bool,
    ) -> Result<Vec<LabelMember>, AppError> {
        let conn = self.tree.conn()?;
        Ok(label_store::list_members(&conn, label_id, surname_first)?)
    }

    /// Lists labels carried by one person.
    pub(crate) fn list_labels_for_person(
        &self,
        person_id: &str,
    ) -> Result<Vec<LabelSummary>, AppError> {
        let conn = self.tree.conn()?;
        Ok(label_store::list_labels_for_person(&conn, person_id)?)
    }

    /// Loads every person-label assignment for badge building.
    pub(crate) fn list_all_person_labels(&self) -> Result<Vec<PersonLabel>, AppError> {
        let conn = self.tree.conn()?;
        Ok(label_store::list_all_person_labels(&conn)?)
    }

    /// Adds a person to a label.
    pub(crate) fn add_label_member(
        &mut self,
        label_id: &str,
        person_id: &str,
    ) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        label_store::add_member(&conn, label_id, person_id)?;
        Ok(())
    }

    /// Removes a person from a label.
    pub(crate) fn remove_label_member(
        &mut self,
        label_id: &str,
        person_id: &str,
    ) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        label_store::remove_member(&conn, label_id, person_id)?;
        Ok(())
    }

    /// Lists a group's members.
    pub(crate) fn list_group_members(
        &self,
        group_id: &str,
        surname_first: bool,
    ) -> Result<Vec<GroupMember>, AppError> {
        let conn = self.tree.conn()?;
        Ok(group_store::list_members(&conn, group_id, surname_first)?)
    }

    /// Adds a person to a group.
    pub(crate) fn add_group_member(
        &mut self,
        group_id: &str,
        person_id: &str,
    ) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        group_store::add_member(&conn, group_id, person_id)?;
        drop(conn);
        self.set_status(UiStatus::success("status.group_member_added"));
        Ok(())
    }

    /// Removes a person from a group.
    pub(crate) fn remove_group_member(
        &mut self,
        group_id: &str,
        person_id: &str,
    ) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        group_store::remove_member(&conn, group_id, person_id)?;
        drop(conn);
        self.set_status(UiStatus::success("status.group_member_removed"));
        Ok(())
    }

    /// Lists every task with its link count.
    pub(crate) fn list_tasks(&self) -> Result<Vec<TaskSummary>, AppError> {
        let conn = self.tree.conn()?;
        Ok(task_store::list_tasks(&conn)?)
    }

    /// Loads one task for editing.
    pub(crate) fn load_task(&self, id: &str) -> Result<Option<TaskRecord>, AppError> {
        let conn = self.tree.conn()?;
        Ok(task_store::load_task(&conn, id)?)
    }

    /// Inserts or updates a task.
    pub(crate) fn save_task(&mut self, draft: &TaskDraft) -> Result<String, AppError> {
        let conn = self.tree.conn()?;
        let id = task_store::save_task(&conn, draft)?;
        drop(conn);
        self.set_status(UiStatus::success("status.task_saved"));
        Ok(id)
    }

    /// Deletes one task and its links.
    pub(crate) fn delete_task(&mut self, id: &str) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        task_store::delete_task(&conn, id)?;
        drop(conn);
        self.set_status(UiStatus::success("status.task_deleted"));
        Ok(())
    }

    /// Lists the distinct task folders.
    pub(crate) fn list_task_folders(&self) -> Result<Vec<String>, AppError> {
        let conn = self.tree.conn()?;
        Ok(task_store::list_folders(&conn)?)
    }

    /// Lists tasks linked to one record.
    pub(crate) fn list_owner_tasks(&self, owner: &TaskOwner) -> Result<Vec<TaskSummary>, AppError> {
        let conn = self.tree.conn()?;
        Ok(task_store::list_owner_tasks(&conn, owner)?)
    }

    /// Attaches a task to one record.
    pub(crate) fn attach_task(&mut self, task_id: &str, owner: &TaskOwner) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        task_store::attach_task(&conn, task_id, owner)?;
        drop(conn);
        self.set_status(UiStatus::success("status.task_attached"));
        Ok(())
    }

    /// Detaches a task from one record.
    pub(crate) fn detach_task(&mut self, task_id: &str, owner: &TaskOwner) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        task_store::detach_task(&conn, task_id, owner)?;
        drop(conn);
        self.set_status(UiStatus::success("status.task_detached"));
        Ok(())
    }

    /// Lists the records linked to one task.
    pub(crate) fn list_task_links(
        &self,
        task_id: &str,
        surname_first: bool,
    ) -> Result<Vec<TaskLinkSummary>, AppError> {
        let conn = self.tree.conn()?;
        Ok(task_store::list_task_links(&conn, task_id, surname_first)?)
    }

    /// Lists every directed association.
    pub(crate) fn list_all_associations(
        &self,
        surname_first: bool,
    ) -> Result<Vec<AssociationViewRow>, AppError> {
        let conn = self.tree.conn()?;
        Ok(associations::list_all_associations(&conn, surname_first)?)
    }

    /// Lists the outgoing associations of a person.
    pub(crate) fn list_associations(
        &self,
        person_id: &str,
        surname_first: bool,
    ) -> Result<Vec<AssociationRecord>, AppError> {
        let conn = self.tree.conn()?;
        Ok(associations::list_associations(
            &conn,
            person_id,
            surname_first,
        )?)
    }

    /// Adds or updates a person association.
    pub(crate) fn save_association(
        &mut self,
        draft: &AssociationDraft,
    ) -> Result<String, AppError> {
        let mut conn = self.tree.conn_mut()?;
        let id = associations::save_association(&mut conn, draft)?;
        drop(conn);
        self.set_status(UiStatus::success("status.association_saved"));
        Ok(id)
    }

    /// Deletes one person association.
    pub(crate) fn delete_association(&mut self, id: &str) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        associations::delete_association(&conn, id)?;
        drop(conn);
        self.set_status(UiStatus::success("status.association_deleted"));
        Ok(())
    }

    /// Lists the notes attached to one record.
    pub(crate) fn list_notes(&self, owner: &NoteOwner) -> Result<Vec<Note>, AppError> {
        let conn = self.tree.conn()?;
        Ok(note_store::list_notes(&conn, owner)?)
    }

    /// Lists every note in the tree with its owning record.
    pub(crate) fn list_all_notes(&self, surname_first: bool) -> Result<Vec<NoteListRow>, AppError> {
        let conn = self.tree.conn()?;
        Ok(note_store::list_all_notes(&conn, surname_first)?)
    }

    /// Adds a note to one record.
    pub(crate) fn add_note(&mut self, owner: &NoteOwner, body: &str) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        note_store::add_note(&conn, owner, body)?;
        drop(conn);
        self.set_status(UiStatus::success("status.note_added"));
        Ok(())
    }

    /// Updates an existing note.
    pub(crate) fn update_note(&mut self, id: &str, body: &str) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        note_store::update_note(&conn, id, body)?;
        drop(conn);
        self.set_status(UiStatus::success("status.note_saved"));
        Ok(())
    }

    /// Deletes one note.
    pub(crate) fn delete_note(&mut self, id: &str) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        note_store::delete_note(&conn, id)?;
        drop(conn);
        self.set_status(UiStatus::success("status.note_deleted"));
        Ok(())
    }
}

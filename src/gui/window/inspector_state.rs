//! Selected-person detail, inspector form and editor state.

use std::collections::HashMap;

use crate::db::associations::AssociationRecord;
use crate::db::facts::PersonFact;
use crate::db::notes::Note;
use crate::db::privacy::PersonPrivacy;
use crate::gui::associations::AssociationForm;
use crate::gui::audit::AuditDraft;
use crate::gui::citations::CitationsState;
use crate::gui::inspector::InspectorForm;
use crate::gui::inspector::NewPersonState;
use crate::gui::inspector::ParticipantForm;
use crate::gui::inspector::RelationForm;
use crate::gui::names::NamesState;
use crate::gui::notes::NotesState;
use crate::gui::person_editor::PersonEditor;

/// Selected-person detail, inspector form and editor state.
#[derive(Default)]
pub(in crate::gui) struct InspectorState {
    pub(super) form: InspectorForm,
    pub(super) audit: AuditDraft,
    pub(super) draft_base: Option<String>,
    pub(super) inspected: Option<String>,
    pub(super) pending_relation: Option<RelationForm>,
    pub(super) pending_new_person: Option<NewPersonState>,
    pub(super) pending_participants: Option<ParticipantForm>,
    pub(super) names: NamesState,
    pub(super) notes: NotesState,
    pub(super) person_editor: Option<PersonEditor>,
    pub(super) citations: CitationsState,
    pub(super) person_facts: HashMap<String, Vec<PersonFact>>,
    pub(super) person_notes: Vec<Note>,
    pub(super) person_notes_owner: Option<String>,
    pub(super) person_privacy: Option<PersonPrivacy>,
    pub(super) associations: Vec<AssociationRecord>,
    pub(super) associations_owner: Option<String>,
    pub(super) pending_association: Option<AssociationForm>,
}

impl InspectorState {
    /// Clears the per-tree dialogs and editors when the active tree changes.
    pub(super) fn reset(&mut self) {
        self.pending_participants = None;
        self.pending_new_person = None;
        self.names = Default::default();
        self.citations = Default::default();
        self.person_privacy = None;
        self.person_notes.clear();
        self.person_notes_owner = None;
        self.notes = Default::default();
        self.person_editor = None;
        self.associations.clear();
        self.associations_owner = None;
        self.pending_association = None;
    }
}

//! Person editor, inspector, notes, citations and relation actions.

use crate::app::UiStatus;
use crate::db::Pedigree;
use crate::db::notes::NoteOwner;
use crate::db::people::{ParentRole, PersonDetails};
use crate::gui::associations::{self as associations_dialog, AssociationOutcome};
use crate::gui::citations::CitationDraft;
use crate::gui::inspector;
use crate::gui::inspector::InspectorAction;
use crate::gui::inspector::InspectorForm;
use crate::gui::inspector::RelationForm;
use crate::gui::inspector::RelationKind;
use crate::gui::inspector::RelationOutcome;
use crate::gui::notes::{self as notes_dialog, NotesOutcome};
use crate::gui::person_editor::{EditorPrompt, PersonEditor};
use crate::gui::tabs;
use egui::Ui;

use super::TreeWindow;

impl TreeWindow {
    /// Rebuilds a clean person editor when its vital dates changed elsewhere.
    pub(super) fn refresh_person_editor_after_event(&mut self, person_id: Option<&str>) {
        let Some(person_id) = person_id else {
            return;
        };
        let should_refresh = self
            .inspector
            .person_editor
            .as_ref()
            .is_some_and(|editor| editor.person_id == person_id && !editor.is_dirty());
        if should_refresh {
            self.inspector.person_editor = self.build_person_editor(person_id);
        }
    }

    pub(super) fn refresh_editor_bookmark(&mut self, person_id: &str) {
        let bookmarked = self
            .session
            .bookmarks
            .iter()
            .any(|bookmark| bookmark.person_id == person_id);
        if let Some(editor) = &mut self.inspector.person_editor
            && editor.person_id == person_id
        {
            editor.bookmarked = bookmarked;
        }
    }

    pub(super) fn refresh_editor_memberships(&mut self) {
        let Some(person_id) = self
            .inspector
            .person_editor
            .as_ref()
            .map(|editor| editor.person_id.clone())
        else {
            return;
        };
        let groups = self.person_group_summaries(&person_id);
        let labels = self
            .app
            .list_labels_for_person(&person_id)
            .unwrap_or_default();
        if let Some(editor) = &mut self.inspector.person_editor {
            editor.groups = groups;
            editor.labels = labels;
        }
    }

    pub(super) fn open_person_editor(&mut self, person_id: &str) {
        if self
            .inspector
            .person_editor
            .as_ref()
            .is_some_and(|editor| editor.person_id == person_id)
        {
            return;
        }
        if let Some(editor) = self.inspector.person_editor.as_mut()
            && editor.is_dirty()
        {
            editor.prompt = Some(EditorPrompt::Switch(person_id.to_string()));
            return;
        }
        if let Some(editor) = self.build_person_editor(person_id) {
            self.inspector.person_editor = Some(editor);
        }
    }

    pub(super) fn build_person_editor(&self, person_id: &str) -> Option<PersonEditor> {
        let person = self
            .session
            .tree
            .people
            .iter()
            .find(|person| person.id == person_id)?;
        let saved_form =
            crate::gui::inspector::InspectorForm::from_person(person, &self.session.dates);
        let mut form = saved_form.clone();
        let mut audit = crate::gui::audit::AuditDraft::default();
        let mut draft_base = None;
        if let Ok(Some(draft)) = self.app.person_draft(person_id) {
            form = crate::gui::inspector::InspectorForm::from_details(&draft.details);
            audit.stale = draft.stale;
            draft_base = Some(draft.base_payload);
        }
        let mut names = crate::gui::names::NamesState {
            person_id: Some(person_id.to_string()),
            loaded: true,
            ..crate::gui::names::NamesState::default()
        };
        match self.app.alternate_names(person_id) {
            Ok(list) => names.names = list,
            Err(error) => names.error = Some(super::error_text(&error)),
        }
        let mut citations = crate::gui::citations::CitationsState {
            person_id: Some(person_id.to_string()),
            loaded: true,
            ..crate::gui::citations::CitationsState::default()
        };
        self.fill_editor_citations(&mut citations, person_id);
        let associations = self
            .app
            .list_associations(person_id, self.session.tree_settings.surname_first)
            .unwrap_or_default();
        let privacy = self.app.person_privacy(person_id).ok().flatten();
        let groups = self.person_group_summaries(person_id);
        let labels = self
            .app
            .list_labels_for_person(person_id)
            .unwrap_or_default();
        let notes = self
            .app
            .list_notes(&NoteOwner::Person(person_id.to_string()))
            .unwrap_or_default();
        Some(PersonEditor {
            person_id: person_id.to_string(),
            saved_form,
            form,
            audit,
            draft_base,
            names,
            citations,
            associations,
            associations_owner: Some(person_id.to_string()),
            notes,
            privacy,
            groups,
            labels,
            bookmarked: self
                .session
                .bookmarks
                .iter()
                .any(|bookmark| bookmark.person_id == person_id),
            prompt: None,
            prompt_error: None,
        })
    }

    pub(super) fn fill_editor_citations(
        &self,
        citations: &mut crate::gui::citations::CitationsState,
        person_id: &str,
    ) {
        citations.error = None;
        citations.dirty = false;
        citations.pending_delete = None;
        citations.choices.clear();
        citations.choices_source = None;
        let sources = self.app.list_sources();
        match (
            self.app.list_person_citations(person_id),
            sources,
            self.app.citation_targets(person_id),
        ) {
            (Ok(records), Ok(sources), Ok(targets)) => {
                citations.citations = CitationDraft::from_records(&records);
                citations.sources = sources;
                citations.targets = targets;
                if !citations
                    .targets
                    .iter()
                    .any(|target| target.key == citations.add_target)
                {
                    citations.add_target = citations
                        .targets
                        .first()
                        .map(|target| target.key.clone())
                        .unwrap_or_else(|| "BIRTH".to_string());
                }
                if let Some(source_id) = citations.add_source.as_deref()
                    && !citations
                        .sources
                        .iter()
                        .any(|source| source.id == source_id)
                {
                    citations.add_source = None;
                }
            }
            (Err(error), _, _) | (_, Err(error), _) | (_, _, Err(error)) => {
                citations.error = Some(super::error_text(&error));
            }
        }
    }

    fn refresh_editor_names(&self, editor: &mut PersonEditor) {
        match self.app.alternate_names(&editor.person_id) {
            Ok(names) => editor.names.names = names,
            Err(error) => editor.names.error = Some(super::error_text(&error)),
        }
    }

    fn refresh_editor_associations(&mut self, editor: &mut PersonEditor) {
        match self
            .app
            .list_associations(&editor.person_id, self.session.tree_settings.surname_first)
        {
            Ok(associations) => editor.associations = associations,
            Err(error) => self.app.set_status(super::error_status(error)),
        }
    }

    fn refresh_editor_privacy(&self, editor: &mut PersonEditor) {
        editor.privacy = self.app.person_privacy(&editor.person_id).ok().flatten();
        editor.groups = self
            .app
            .list_groups_for_person(&editor.person_id)
            .unwrap_or_default();
    }

    fn save_editor_profile(&mut self, editor: &mut PersonEditor) -> Result<(), String> {
        if self.app.is_busy() {
            return Err(crate::i18n::tr("status.tree_busy").to_string());
        }
        let details = editor.form.to_details();
        self.app
            .edit_person(&editor.person_id, details)
            .map_err(|error| super::error_text(&error))?;
        editor.saved_form = editor.form.clone();
        self.apply_pending_changes();
        self.refresh_editor_privacy(editor);
        Ok(())
    }

    fn resolve_editor_prompt(&mut self, editor: &mut PersonEditor) -> bool {
        let Some(prompt) = editor.prompt.take() else {
            return true;
        };
        match prompt {
            EditorPrompt::Close => false,
            EditorPrompt::Switch(person_id) => match self.build_person_editor(&person_id) {
                Some(next) => {
                    *editor = next;
                    self.app.set_selected_person(Some(person_id));
                    true
                }
                None => false,
            },
        }
    }

    fn set_child_pedigree(&mut self, family_id: String, child_id: String, pedigree: Pedigree) {
        match self.app.set_child_pedigree(&family_id, &child_id, pedigree) {
            Ok(()) => self
                .app
                .set_status(UiStatus::success("status.child_relationship_saved")),
            Err(error) => self.app.set_status(super::error_status(error)),
        }
    }

    pub(super) fn apply_editor_action(
        &mut self,
        editor: &mut PersonEditor,
        action: InspectorAction,
    ) {
        let person_id = editor.person_id.clone();
        match action {
            InspectorAction::Save(details) => self.commit_editor_profile(editor, *details),
            InspectorAction::SaveDraft(details) => self.save_editor_draft(editor, &details),
            InspectorAction::DiscardDraft => self.discard_editor_draft(editor),
            InspectorAction::Close => editor.prompt = Some(EditorPrompt::Close),
            InspectorAction::OpenEditor => {}
            InspectorAction::SetRoot => self.set_root_person(Some(&person_id)),
            InspectorAction::ClearRoot => self.set_root_person(None),
            InspectorAction::SwitchEditor(target) => {
                if target != person_id {
                    if editor.is_dirty() {
                        editor.prompt = Some(EditorPrompt::Switch(target));
                    } else if let Some(next) = self.build_person_editor(&target) {
                        *editor = next;
                        self.app.set_selected_person(Some(target));
                    }
                }
            }
            InspectorAction::OpenGroups => {
                self.tab = crate::gui::tabs::AppTab::Research;
                self.research.tab = crate::gui::research::ResearchTab::Groups;
            }
            InspectorAction::OpenLabels => {
                self.tab = crate::gui::tabs::AppTab::Research;
                self.research.tab = crate::gui::research::ResearchTab::Labels;
            }
            InspectorAction::OpenSources => {
                self.tab = crate::gui::tabs::AppTab::Sources;
            }
            InspectorAction::ToggleBookmark => self.toggle_bookmark(&person_id),
            InspectorAction::Focus(target) => self.focus_person(&target),
            InspectorAction::AddParentAs(role) => {
                self.open_relation_with_role(&person_id, RelationKind::Parent, role)
            }
            InspectorAction::AddSpouse => self.open_relation(&person_id, RelationKind::Spouse),
            InspectorAction::AddChild => self.open_relation(&person_id, RelationKind::Child),
            InspectorAction::SetChildPedigree {
                family_id,
                child_id,
                pedigree,
            } => self.set_child_pedigree(family_id, child_id, pedigree),
            InspectorAction::EditParticipants(event_id) => self.open_participants(&event_id),
            InspectorAction::ManageMedia { owner, title } => self.open_media(owner, title),
            InspectorAction::ManageTasks { owner, title } => self.open_tasks(owner, title),
            InspectorAction::OpenNotes { owner, title } => self.open_notes(owner, title),
            InspectorAction::OpenLdsOrdinances => self.open_lds_ordinances(&person_id),
            InspectorAction::SaveCitations(edits) => {
                let mut failure = None;
                for edit in edits.iter() {
                    if let Err(error) = self.app.save_citation(edit) {
                        failure = Some(super::error_text(&error));
                        break;
                    }
                }
                if let Some(message) = failure {
                    editor.citations.error = Some(message);
                } else {
                    self.fill_editor_citations(&mut editor.citations, &person_id);
                }
            }
            InspectorAction::AddCitation {
                source_id,
                target,
                page,
                date,
            } => match self.app.add_citation(
                &source_id,
                &person_id,
                &target,
                page.as_deref(),
                date.as_deref(),
            ) {
                Ok(_) => {
                    editor.citations.add_page.clear();
                    editor.citations.add_date.clear();
                    self.citations_view.loaded = false;
                    self.fill_editor_citations(&mut editor.citations, &person_id);
                }
                Err(error) => editor.citations.error = Some(super::error_text(&error)),
            },
            InspectorAction::AttachCitation {
                citation_id,
                target,
            } => match self.app.attach_citation(&citation_id, &person_id, &target) {
                Ok(_) => {
                    self.citations_view.loaded = false;
                    self.fill_editor_citations(&mut editor.citations, &person_id);
                }
                Err(error) => editor.citations.error = Some(super::error_text(&error)),
            },
            InspectorAction::DetachCitation {
                citation_id,
                event_id,
            } => match self.app.detach_citation(&citation_id, &event_id) {
                Ok(()) => {
                    self.citations_view.loaded = false;
                    self.fill_editor_citations(&mut editor.citations, &person_id);
                }
                Err(error) => editor.citations.error = Some(super::error_text(&error)),
            },
            InspectorAction::DeleteCitation(id) => match self.app.delete_citation(&id) {
                Ok(()) => {
                    editor.citations.pending_delete = None;
                    self.citations_view.loaded = false;
                    self.fill_editor_citations(&mut editor.citations, &person_id);
                }
                Err(error) => editor.citations.error = Some(super::error_text(&error)),
            },
            InspectorAction::LoadCitationChoices(source_id) => {
                editor.citations.add_source = Some(source_id.clone());
                match self.app.source_citations(&source_id) {
                    Ok(choices) => {
                        editor.citations.choices = choices;
                        editor.citations.choices_source = Some(source_id);
                    }
                    Err(error) => editor.citations.error = Some(super::error_text(&error)),
                }
            }
            InspectorAction::SetPersonPrivate(private) => {
                match self.app.set_person_private(&person_id, private) {
                    Ok(()) => self.refresh_editor_privacy(editor),
                    Err(error) => self.app.set_status(super::error_status(error)),
                }
            }
            InspectorAction::SetLivingOverride(value) => {
                match self.app.set_living_override(&person_id, value) {
                    Ok(()) => self.refresh_editor_privacy(editor),
                    Err(error) => self.app.set_status(super::error_status(error)),
                }
            }
            InspectorAction::SetEventPrivate { event_id, private } => {
                match self.app.set_event_private(&event_id, private) {
                    Ok(()) => self.refresh_editor_privacy(editor),
                    Err(error) => self.app.set_status(super::error_status(error)),
                }
            }
            InspectorAction::SaveAlternateName(draft) => {
                match self.app.save_alternate_name(&person_id, &draft) {
                    Ok(_) => {
                        editor.names.editing = false;
                        editor.names.draft = crate::db::names::AlternateNameDraft::default();
                        self.refresh_editor_names(editor);
                    }
                    Err(error) => editor.names.error = Some(super::error_text(&error)),
                }
            }
            InspectorAction::DeleteAlternateName(id) => match self.app.delete_alternate_name(&id) {
                Ok(()) => self.refresh_editor_names(editor),
                Err(error) => editor.names.error = Some(super::error_text(&error)),
            },
            InspectorAction::AddAssociation => {
                self.inspector.pending_association =
                    Some(associations_dialog::AssociationForm::new(&person_id));
            }
            InspectorAction::EditAssociation(id) => {
                if let Some(record) = editor.associations.iter().find(|record| record.id == id) {
                    self.inspector.pending_association =
                        Some(associations_dialog::AssociationForm::from_record(record));
                }
            }
            InspectorAction::DeleteAssociation(id) => match self.app.delete_association(&id) {
                Ok(()) => self.refresh_editor_associations(editor),
                Err(error) => self.app.set_status(super::error_status(error)),
            },
        }
    }

    pub(super) fn show_person_editor(&mut self, ctx: &egui::Context) {
        let Some(mut editor) = self.inspector.person_editor.take() else {
            return;
        };
        let Some(person) = self
            .session
            .tree
            .people
            .iter()
            .find(|person| person.id == editor.person_id)
            .cloned()
        else {
            return;
        };
        let person_id = editor.person_id.clone();
        let mut connections = inspector::connections(
            &self.session.tree,
            &person_id,
            &self.session.marriages,
            &self.session.child_pedigrees,
            self.session.tree_settings.surname_first,
        );
        if self.config.reverse_place_names {
            inspector::reverse_marriage_places(&mut connections);
        }
        let facts = self
            .inspector
            .person_facts
            .get(&person_id)
            .cloned()
            .unwrap_or_default();
        let associations = editor.associations.clone();
        let notes = editor.notes.clone();
        let groups = editor.groups.clone();
        let dates = self.session.dates.get(&person_id).cloned();
        let root_relationship = self
            .root_relationship(&person_id)
            .map(|kinship| kinship.label());
        let is_root =
            self.session.tree_settings.root_person_id.as_deref() == Some(person_id.as_str());
        let surname_first = self.session.tree_settings.surname_first;
        let audit_mode = self.session.tree_settings.audit_mode;
        let mut action = None;
        let mut open = true;
        egui::Window::new(format!(
            "Edit Person — {}",
            inspector::person_label(&person, surname_first)
        ))
        .id(egui::Id::unique("person_editor_window"))
        .resizable(true)
        .default_width(760.0)
        .default_height(720.0)
        .min_width(620.0)
        .open(&mut open)
        .show(ctx, |ui| {
            let inspector_ctx = inspector::InspectorContext {
                person: Some(&person),
                dates: dates.as_ref(),
                connections,
                associations: &associations,
                groups: &groups,
                labels: &editor.labels,
                bookmarked: editor.bookmarked,
                facts: &facts,
                notes: &notes,
                privacy: editor.privacy.as_ref(),
                root_relationship: root_relationship.as_deref(),
                is_root,
                surname_first,
                editor_mode: true,
                audit_mode,
                busy: self.app.is_busy(),
            };
            action = inspector::show(
                ui,
                &mut editor.form,
                &mut editor.citations,
                &mut editor.names,
                &mut editor.audit,
                &inspector_ctx,
            );
        });
        if !open {
            if editor.is_dirty() {
                editor.prompt = Some(EditorPrompt::Close);
            } else {
                return;
            }
        }
        if let Some(action) = action {
            self.apply_editor_action(&mut editor, action);
        }
        if editor.prompt.is_some() {
            let mut outcome = None;
            egui::Window::new(crate::i18n::tr("editor.unsaved_title"))
                .id(egui::Id::unique("person_editor_prompt"))
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(crate::i18n::tr("editor.unsaved_hint"));
                    if let Some(error) = &editor.prompt_error {
                        ui.label(
                            egui::RichText::new(error)
                                .color(ui.visuals().error_fg_color)
                                .small(),
                        );
                    }
                    ui.horizontal(|ui| {
                        if ui.button(crate::i18n::tr("editor.save")).clicked() {
                            outcome = Some("save");
                        }
                        if ui.button(crate::i18n::tr("editor.discard")).clicked() {
                            outcome = Some("discard");
                        }
                        if ui.button(crate::i18n::tr("common.cancel")).clicked() {
                            outcome = Some("cancel");
                        }
                    });
                });
            let mut keep = true;
            match outcome {
                Some("save") => match self.save_editor_profile(&mut editor) {
                    Ok(()) => keep = self.resolve_editor_prompt(&mut editor),
                    Err(message) => editor.prompt_error = Some(message),
                },
                Some("discard") => keep = self.resolve_editor_prompt(&mut editor),
                Some("cancel") => {
                    editor.prompt = None;
                    editor.prompt_error = None;
                }
                _ => {}
            }
            if keep {
                self.inspector.person_editor = Some(editor);
            }
        } else {
            self.inspector.person_editor = Some(editor);
        }
    }

    /// Rebuilds a clean person editor after place names changed.
    pub(super) fn refresh_clean_person_editor(&mut self) {
        let Some(editor) = self.inspector.person_editor.as_ref() else {
            return;
        };
        if editor.is_dirty() {
            return;
        }
        let person_id = editor.person_id.clone();
        self.inspector.person_editor = self.build_person_editor(&person_id);
    }

    /// Renders the inspector side panel for the selected person.
    pub(super) fn person_inspector(&mut self, ui: &mut Ui) {
        self.sync_inspector_form();
        self.sync_citations();
        self.sync_alternate_names();
        self.sync_associations();
        self.sync_person_notes();
        let Some(person_id) = self.app.selected_person_id() else {
            return;
        };
        let root_relationship = self
            .root_relationship(person_id)
            .map(|kinship| kinship.label());
        let person = self
            .session
            .tree
            .people
            .iter()
            .find(|person| person.id == person_id);
        let mut connections = inspector::connections(
            &self.session.tree,
            person_id,
            &self.session.marriages,
            &self.session.child_pedigrees,
            self.session.tree_settings.surname_first,
        );
        if self.config.reverse_place_names {
            inspector::reverse_marriage_places(&mut connections);
        }
        let associations = &self.inspector.associations;
        let person_notes = &self.inspector.person_notes;
        let is_root = self.session.tree_settings.root_person_id.as_deref() == Some(person_id);
        let audit_mode = self.session.tree_settings.audit_mode;
        let facts = self
            .inspector
            .person_facts
            .get(person_id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let bookmarked = self.selected_is_bookmarked();
        let inspector_ctx = inspector::InspectorContext {
            person,
            dates: self.session.dates.get(person_id),
            connections,
            associations,
            groups: &[],
            labels: &[],
            bookmarked,
            facts,
            notes: person_notes,
            privacy: self.inspector.person_privacy.as_ref(),
            root_relationship: root_relationship.as_deref(),
            is_root,
            surname_first: self.session.tree_settings.surname_first,
            editor_mode: false,
            audit_mode,
            busy: self.app.is_busy(),
        };
        let action = inspector::show(
            ui,
            &mut self.inspector.form,
            &mut self.inspector.citations,
            &mut self.inspector.names,
            &mut self.inspector.audit,
            &inspector_ctx,
        );
        if let Some(action) = action {
            let person_id = person_id.to_string();
            self.apply_inspector_action(action, &person_id);
        }
    }

    /// Applies an action emitted by the inspector for `person_id`.
    pub(super) fn apply_inspector_action(&mut self, action: InspectorAction, person_id: &str) {
        match action {
            InspectorAction::Save(details) => self.edit_person(*details),
            InspectorAction::SaveDraft(details) => self.save_inspector_draft(&details),
            InspectorAction::DiscardDraft => self.discard_inspector_draft(),
            InspectorAction::AddParentAs(role) => {
                self.open_relation_with_role(person_id, RelationKind::Parent, role)
            }
            InspectorAction::AddSpouse => self.open_relation(person_id, RelationKind::Spouse),
            InspectorAction::AddChild => self.open_relation(person_id, RelationKind::Child),
            InspectorAction::SetChildPedigree {
                family_id,
                child_id,
                pedigree,
            } => self.set_child_pedigree(family_id, child_id, pedigree),
            InspectorAction::OpenEditor => self.open_person_editor(person_id),
            InspectorAction::SetRoot => self.set_root_person(Some(person_id)),
            InspectorAction::ClearRoot => self.set_root_person(None),
            InspectorAction::SwitchEditor(target) => self.open_person_editor(&target),
            InspectorAction::OpenGroups => {
                self.tab = tabs::AppTab::Research;
                self.research.tab = crate::gui::research::ResearchTab::Groups;
            }
            InspectorAction::OpenLabels => {
                self.tab = tabs::AppTab::Research;
                self.research.tab = crate::gui::research::ResearchTab::Labels;
            }
            InspectorAction::OpenSources => {
                self.tab = tabs::AppTab::Sources;
            }
            InspectorAction::ToggleBookmark => self.toggle_bookmark(person_id),
            InspectorAction::Focus(target) => self.focus_person(&target),
            InspectorAction::Close => self.app.set_selected_person(None),
            InspectorAction::SaveCitations(edits) => {
                let mut failure = None;
                for edit in edits.iter() {
                    if let Err(error) = self.app.save_citation(edit) {
                        failure = Some(super::error_text(&error));
                        break;
                    }
                }
                if let Some(message) = failure {
                    self.inspector.citations.error = Some(message);
                } else {
                    self.inspector.citations.dirty = false;
                    self.inspector.citations.loaded = false;
                    self.citations_view.loaded = false;
                }
            }
            InspectorAction::AddCitation {
                source_id,
                target,
                page,
                date,
            } => match self.app.add_citation(
                &source_id,
                person_id,
                &target,
                page.as_deref(),
                date.as_deref(),
            ) {
                Ok(_) => {
                    self.inspector.citations.add_page.clear();
                    self.inspector.citations.add_date.clear();
                    self.inspector.citations.loaded = false;
                    self.citations_view.loaded = false;
                }
                Err(error) => self.inspector.citations.error = Some(super::error_text(&error)),
            },
            InspectorAction::AttachCitation {
                citation_id,
                target,
            } => match self.app.attach_citation(&citation_id, person_id, &target) {
                Ok(_) => {
                    self.inspector.citations.loaded = false;
                    self.citations_view.loaded = false;
                }
                Err(error) => self.inspector.citations.error = Some(super::error_text(&error)),
            },
            InspectorAction::DetachCitation {
                citation_id,
                event_id,
            } => match self.app.detach_citation(&citation_id, &event_id) {
                Ok(()) => {
                    self.inspector.citations.loaded = false;
                    self.citations_view.loaded = false;
                }
                Err(error) => self.inspector.citations.error = Some(super::error_text(&error)),
            },
            InspectorAction::DeleteCitation(id) => match self.app.delete_citation(&id) {
                Ok(()) => {
                    self.research.tasks.loaded = false;
                    self.inspector.citations.pending_delete = None;
                    self.inspector.citations.loaded = false;
                    self.citations_view.loaded = false;
                }
                Err(error) => self.inspector.citations.error = Some(super::error_text(&error)),
            },
            InspectorAction::LoadCitationChoices(source_id) => {
                self.inspector.citations.add_source = Some(source_id);
                self.load_citation_choices();
            }
            InspectorAction::EditParticipants(event_id) => self.open_participants(&event_id),
            InspectorAction::SetPersonPrivate(private) => {
                match self.app.set_person_private(person_id, private) {
                    Ok(()) => self.reload_person_privacy(),
                    Err(error) => self.app.set_status(super::error_status(error)),
                }
            }
            InspectorAction::SetLivingOverride(value) => {
                match self.app.set_living_override(person_id, value) {
                    Ok(()) => self.reload_person_privacy(),
                    Err(error) => self.app.set_status(super::error_status(error)),
                }
            }
            InspectorAction::SetEventPrivate { event_id, private } => {
                match self.app.set_event_private(&event_id, private) {
                    Ok(()) => self.reload_person_privacy(),
                    Err(error) => self.app.set_status(super::error_status(error)),
                }
            }
            InspectorAction::AddAssociation => {
                self.inspector.pending_association =
                    Some(associations_dialog::AssociationForm::new(person_id));
            }
            InspectorAction::EditAssociation(id) => {
                if let Some(record) = self
                    .inspector
                    .associations
                    .iter()
                    .find(|record| record.id == id)
                {
                    self.inspector.pending_association =
                        Some(associations_dialog::AssociationForm::from_record(record));
                }
            }
            InspectorAction::DeleteAssociation(id) => match self.app.delete_association(&id) {
                Ok(()) => {
                    self.inspector.associations_owner = None;
                    self.sync_associations();
                }
                Err(error) => self.app.set_status(super::error_status(error)),
            },
            InspectorAction::ManageMedia { owner, title } => self.open_media(owner, title),
            InspectorAction::ManageTasks { owner, title } => self.open_tasks(owner, title),
            InspectorAction::OpenNotes { owner, title } => self.open_notes(owner, title),
            InspectorAction::OpenLdsOrdinances => self.open_lds_ordinances(person_id),
            InspectorAction::SaveAlternateName(draft) => {
                match self.app.save_alternate_name(person_id, &draft) {
                    Ok(_) => {
                        self.inspector.names.loaded = false;
                        self.inspector.names.editing = false;
                        self.inspector.names.draft =
                            crate::db::names::AlternateNameDraft::default();
                    }
                    Err(error) => self.inspector.names.error = Some(super::error_text(&error)),
                }
            }
            InspectorAction::DeleteAlternateName(id) => match self.app.delete_alternate_name(&id) {
                Ok(()) => self.inspector.names.loaded = false,
                Err(error) => self.inspector.names.error = Some(super::error_text(&error)),
            },
        }
    }

    pub(super) fn open_notes(&mut self, owner: NoteOwner, title: String) {
        match self.app.list_notes(&owner) {
            Ok(notes) => {
                if matches!(&owner, NoteOwner::Person(_)) && notes.len() == 1 {
                    let note_id = notes[0].id.clone();
                    self.inspector
                        .notes
                        .open_editing(owner, title, notes, &note_id);
                } else {
                    self.inspector.notes.open(owner, title, notes);
                }
            }
            Err(error) => self.app.set_status(super::error_status(error)),
        }
    }

    pub(super) fn open_notes_for_edit(&mut self, owner: NoteOwner, title: String, note_id: &str) {
        match self.app.list_notes(&owner) {
            Ok(notes) => self
                .inspector
                .notes
                .open_editing(owner, title, notes, note_id),
            Err(error) => self.app.set_status(super::error_status(error)),
        }
    }

    pub(super) fn show_notes(&mut self, ctx: &egui::Context) {
        let Some(outcome) = notes_dialog::show(ctx, &mut self.inspector.notes) else {
            return;
        };
        let Some(owner) = self.inspector.notes.target.clone() else {
            return;
        };
        let result = match outcome {
            NotesOutcome::Save { id, body } => match id {
                Some(id) => self.app.update_note(&id, &body),
                None => self.app.add_note(&owner, &body),
            },
            NotesOutcome::Delete(id) => self.app.delete_note(&id),
        };
        match result {
            Ok(()) => {
                self.inspector.notes.finish_edit();
                self.notes.loaded = false;
                let fresh_notes = match self.app.list_notes(&owner) {
                    Ok(notes) => {
                        self.inspector.notes.replace_notes(notes.clone());
                        Some(notes)
                    }
                    Err(error) => {
                        self.inspector.notes.error = Some(super::error_text(&error));
                        None
                    }
                };
                match owner {
                    NoteOwner::Place(_) => self.places.loaded = false,
                    NoteOwner::Citation(_) => self.inspector.citations.loaded = false,
                    NoteOwner::Event(_) => self.reload_scene_quiet(),
                    NoteOwner::Person(person_id) => {
                        self.inspector.person_notes_owner = None;
                        if let Some(notes) = fresh_notes
                            && let Some(editor) = &mut self.inspector.person_editor
                            && editor.person_id == person_id
                        {
                            editor.notes = notes;
                        }
                    }
                    NoteOwner::Family(_) => {}
                }
            }
            Err(error) => self.inspector.notes.error = Some(super::error_text(&error)),
        }
    }

    pub(super) fn sync_person_notes(&mut self) {
        let current = self.app.selected_person_id().map(str::to_string);
        if self.inspector.person_notes_owner == current {
            return;
        }
        self.inspector.person_notes_owner = current.clone();
        let Some(person_id) = current else {
            self.inspector.person_notes.clear();
            return;
        };
        match self.app.list_notes(&NoteOwner::Person(person_id)) {
            Ok(notes) => self.inspector.person_notes = notes,
            Err(error) => {
                self.inspector.person_notes.clear();
                self.app.set_status(super::error_status(error));
            }
        }
    }

    pub(super) fn sync_associations(&mut self) {
        let current = self.app.selected_person_id().map(str::to_string);
        if self.inspector.associations_owner == current {
            return;
        }
        self.inspector.associations_owner = current.clone();
        let Some(person_id) = current else {
            self.inspector.associations.clear();
            return;
        };
        match self
            .app
            .list_associations(&person_id, self.session.tree_settings.surname_first)
        {
            Ok(associations) => self.inspector.associations = associations,
            Err(error) => self.app.set_status(super::error_status(error)),
        }
    }

    pub(super) fn show_association_window(&mut self, ctx: &egui::Context) {
        let Some(mut form) = self.inspector.pending_association.take() else {
            return;
        };
        match associations_dialog::show(
            ctx,
            &mut form,
            &self.session.tree,
            self.session.tree_settings.surname_first,
        ) {
            None => self.inspector.pending_association = Some(form),
            Some(AssociationOutcome::Cancel) => {}
            Some(AssociationOutcome::Save(draft)) => match self.app.save_association(&draft) {
                Ok(_) => {
                    self.inspector.associations_owner = None;
                    self.association_view.loaded = false;
                    self.sync_associations();
                }
                Err(error) => {
                    form.error = Some(super::error_text(&error));
                    self.inspector.pending_association = Some(form);
                }
            },
        }
    }

    pub(super) fn sync_alternate_names(&mut self) {
        let current = self.app.selected_person_id().map(str::to_string);
        if self.inspector.names.loaded && self.inspector.names.person_id == current {
            return;
        }
        self.inspector.names.person_id = current.clone();
        self.inspector.names.loaded = true;
        self.inspector.names.error = None;
        let Some(person_id) = current else {
            self.inspector.names.names.clear();
            return;
        };
        match self.app.alternate_names(&person_id) {
            Ok(names) => self.inspector.names.names = names,
            Err(error) => self.inspector.names.error = Some(super::error_text(&error)),
        }
    }

    pub(super) fn reload_person_privacy(&mut self) {
        self.inspector.person_privacy = if let Some(id) = self.inspector.inspected.as_deref() {
            match self.app.person_privacy(id) {
                Ok(privacy) => privacy,
                Err(error) => {
                    self.app.set_status(super::error_status(error));
                    None
                }
            }
        } else {
            None
        };
    }

    pub(super) fn open_participants(&mut self, event_id: &str) {
        match self
            .app
            .load_event_context(event_id, self.session.tree_settings.surname_first)
        {
            Ok(Some(context)) => {
                self.inspector.pending_participants =
                    Some(inspector::ParticipantForm::from_context(context));
            }
            Ok(None) => self
                .app
                .set_status(UiStatus::Error(format!("no event with id {event_id}"))),
            Err(error) => self.app.set_status(super::error_status(error)),
        }
    }

    pub(super) fn show_participant_window(&mut self, ctx: &egui::Context) {
        let Some(mut form) = self.inspector.pending_participants.take() else {
            return;
        };
        match inspector::participant_window(
            ctx,
            &mut form,
            &self.session.tree,
            self.session.tree_settings.surname_first,
        ) {
            None => self.inspector.pending_participants = Some(form),
            Some(inspector::ParticipantOutcome::Cancel) => {}
            Some(inspector::ParticipantOutcome::Save {
                event_id,
                participants,
            }) => match self.app.save_event_participants(&event_id, &participants) {
                Ok(()) => self.apply_pending_changes(),
                Err(error) => {
                    form.error = Some(super::error_text(&error));
                    self.inspector.pending_participants = Some(form);
                }
            },
        }
    }

    /// Loads citations, sources and attachment targets for the selected person.
    pub(super) fn sync_citations(&mut self) {
        let current = self.app.selected_person_id().map(str::to_string);
        if self.inspector.citations.loaded && self.inspector.citations.person_id == current {
            return;
        }
        self.inspector.citations.person_id = current.clone();
        self.inspector.citations.loaded = true;
        self.inspector.citations.error = None;
        self.inspector.citations.dirty = false;
        self.inspector.citations.pending_delete = None;
        self.inspector.citations.choices.clear();
        self.inspector.citations.choices_source = None;
        let Some(person_id) = current else {
            self.inspector.citations.citations.clear();
            self.inspector.citations.sources.clear();
            self.inspector.citations.targets.clear();
            return;
        };
        let sources = self.app.list_sources();
        match (
            self.app.list_person_citations(&person_id),
            sources,
            self.app.citation_targets(&person_id),
        ) {
            (Ok(citations), Ok(sources), Ok(targets)) => {
                self.inspector.citations.citations = CitationDraft::from_records(&citations);
                self.inspector.citations.sources = sources;
                self.inspector.citations.targets = targets;
                if !self
                    .inspector
                    .citations
                    .targets
                    .iter()
                    .any(|target| target.key == self.inspector.citations.add_target)
                {
                    self.inspector.citations.add_target = self
                        .inspector
                        .citations
                        .targets
                        .first()
                        .map(|target| target.key.clone())
                        .unwrap_or_else(|| "BIRTH".to_string());
                }
                if let Some(source_id) = self.inspector.citations.add_source.as_deref()
                    && !self
                        .inspector
                        .citations
                        .sources
                        .iter()
                        .any(|source| source.id == source_id)
                {
                    self.inspector.citations.add_source = None;
                }
                self.load_citation_choices();
            }
            (Err(error), _, _) | (_, Err(error), _) | (_, _, Err(error)) => {
                self.inspector.citations.error = Some(super::error_text(&error));
            }
        }
    }

    /// Loads the citations of the source selected for reuse.
    pub(super) fn load_citation_choices(&mut self) {
        let Some(source_id) = self.inspector.citations.add_source.clone() else {
            self.inspector.citations.choices.clear();
            self.inspector.citations.choices_source = None;
            return;
        };
        match self.app.source_citations(&source_id) {
            Ok(choices) => {
                self.inspector.citations.choices = choices;
                self.inspector.citations.choices_source = Some(source_id);
            }
            Err(error) => {
                self.inspector.citations.choices.clear();
                self.inspector.citations.choices_source = None;
                self.inspector.citations.error = Some(super::error_text(&error));
            }
        }
    }

    /// Refills the buffer whenever the selection changes.
    pub(super) fn sync_inspector_form(&mut self) {
        let selected = self.app.selected_person_id().map(str::to_string);
        if selected == self.inspector.inspected {
            return;
        }
        self.inspector.inspected = selected;
        let person = self.inspector.inspected.as_ref().and_then(|person_id| {
            self.session
                .tree
                .people
                .iter()
                .find(|person| person.id == *person_id)
        });
        self.inspector.form = person
            .map(|person| InspectorForm::from_person(person, &self.session.dates))
            .unwrap_or_default();
        self.inspector.audit = crate::gui::audit::AuditDraft::default();
        self.inspector.draft_base = None;
        if let Some(person_id) = self.inspector.inspected.clone()
            && let Ok(Some(draft)) = self.app.person_draft(&person_id)
        {
            self.inspector.form = InspectorForm::from_details(&draft.details);
            self.inspector.audit.stale = draft.stale;
            self.inspector.draft_base = Some(draft.base_payload);
        }
        self.reload_person_privacy();
    }

    /// Persists the buffered profile through the app layer.
    pub(super) fn edit_person(&mut self, details: PersonDetails) {
        if self.app.is_busy() {
            self.app.set_status(UiStatus::Error(
                crate::i18n::tr("status.tree_busy").to_string(),
            ));
            return;
        }
        let Some(person_id) = self.app.selected_person_id().map(str::to_string) else {
            return;
        };
        if self.session.tree_settings.audit_mode {
            let input = self
                .inspector
                .audit
                .input(self.config.researcher_name.clone());
            if !input.can_commit() {
                self.inspector.audit.error =
                    Some(crate::i18n::tr("audit.explanation_required").to_string());
                return;
            }
            let expected = self.inspector.draft_base.clone();
            match self
                .app
                .edit_person_audited(&person_id, details, input, expected)
            {
                Ok(()) => {
                    self.inspector.audit.clear();
                    self.inspector.draft_base = None;
                    self.places.loaded = false;
                    self.apply_pending_changes();
                    self.reload_person_privacy();
                }
                Err(error) => {
                    let message = error.to_string();
                    self.inspector.audit.error = Some(message.clone());
                    self.app.set_status(super::error_status(error));
                }
            }
            return;
        }
        match self.app.edit_person(&person_id, details) {
            Ok(()) => {
                self.inspector.audit.clear();
                self.inspector.draft_base = None;
                self.places.loaded = false;
                self.apply_pending_changes();
                self.reload_person_privacy();
            }
            Err(error) => self.app.set_status(super::error_status(error)),
        }
    }

    fn commit_editor_profile(&mut self, editor: &mut PersonEditor, details: PersonDetails) {
        let person_id = editor.person_id.clone();
        let result = if self.session.tree_settings.audit_mode {
            let input = editor.audit.input(self.config.researcher_name.clone());
            if !input.can_commit() {
                editor.audit.error =
                    Some(crate::i18n::tr("audit.explanation_required").to_string());
                return;
            }
            self.app
                .edit_person_audited(&person_id, details, input, editor.draft_base.clone())
        } else {
            self.app.edit_person(&person_id, details)
        };
        match result {
            Ok(()) => {
                editor.saved_form = editor.form.clone();
                editor.audit.clear();
                editor.draft_base = None;
                self.places.loaded = false;
                self.apply_pending_changes();
                self.refresh_editor_privacy(editor);
            }
            Err(error) => {
                let message = error.to_string();
                editor.audit.error = Some(message.clone());
                self.app.set_status(super::error_status(error));
            }
        }
    }

    fn save_editor_draft(&mut self, editor: &mut PersonEditor, details: &PersonDetails) {
        let person_id = editor.person_id.clone();
        match self.app.save_person_draft(&person_id, details) {
            Ok(()) => {
                editor.audit.error = None;
                if let Ok(Some(draft)) = self.app.person_draft(&person_id) {
                    editor.draft_base = Some(draft.base_payload);
                    editor.audit.stale = draft.stale;
                }
                self.app.set_status(UiStatus::success("status.draft_saved"));
            }
            Err(error) => {
                let message = error.to_string();
                editor.audit.error = Some(message.clone());
                self.app.set_status(super::error_status(error));
            }
        }
    }

    fn discard_editor_draft(&mut self, editor: &mut PersonEditor) {
        let person_id = editor.person_id.clone();
        match self.app.delete_person_draft(&person_id) {
            Ok(()) => {
                if let Some(person) = self
                    .session
                    .tree
                    .people
                    .iter()
                    .find(|person| person.id == person_id)
                {
                    editor.form = crate::gui::inspector::InspectorForm::from_person(
                        person,
                        &self.session.dates,
                    );
                    editor.saved_form = editor.form.clone();
                }
                editor.audit.clear();
                editor.draft_base = None;
                self.app
                    .set_status(UiStatus::success("status.draft_discarded"));
            }
            Err(error) => {
                let message = error.to_string();
                editor.audit.error = Some(message.clone());
                self.app.set_status(super::error_status(error));
            }
        }
    }

    fn save_inspector_draft(&mut self, details: &PersonDetails) {
        if self.app.is_busy() {
            self.app.set_status(UiStatus::Error(
                crate::i18n::tr("status.tree_busy").to_string(),
            ));
            return;
        }
        let Some(person_id) = self.app.selected_person_id().map(str::to_string) else {
            return;
        };
        match self.app.save_person_draft(&person_id, details) {
            Ok(()) => {
                self.inspector.audit.error = None;
                if let Ok(Some(draft)) = self.app.person_draft(&person_id) {
                    self.inspector.draft_base = Some(draft.base_payload);
                    self.inspector.audit.stale = draft.stale;
                }
                self.app.set_status(UiStatus::success("status.draft_saved"));
            }
            Err(error) => {
                let message = error.to_string();
                self.inspector.audit.error = Some(message.clone());
                self.app.set_status(super::error_status(error));
            }
        }
    }

    fn discard_inspector_draft(&mut self) {
        let Some(person_id) = self.app.selected_person_id().map(str::to_string) else {
            return;
        };
        match self.app.delete_person_draft(&person_id) {
            Ok(()) => {
                if let Some(person) = self
                    .session
                    .tree
                    .people
                    .iter()
                    .find(|person| person.id == person_id)
                {
                    self.inspector.form = crate::gui::inspector::InspectorForm::from_person(
                        person,
                        &self.session.dates,
                    );
                }
                self.inspector.audit.clear();
                self.inspector.draft_base = None;
                self.app
                    .set_status(UiStatus::success("status.draft_discarded"));
            }
            Err(error) => {
                let message = error.to_string();
                self.inspector.audit.error = Some(message.clone());
                self.app.set_status(super::error_status(error));
            }
        }
    }

    pub(super) fn open_relation(&mut self, target: &str, kind: RelationKind) {
        let target_label = self
            .session
            .tree
            .people
            .iter()
            .find(|person| person.id == target)
            .map(|person| inspector::person_label(person, self.session.tree_settings.surname_first))
            .unwrap_or_else(|| "(unnamed)".to_string());
        self.inspector.pending_relation = Some(RelationForm::new(target, kind, &target_label));
    }

    pub(super) fn open_relation_with_role(
        &mut self,
        target: &str,
        kind: RelationKind,
        role: crate::db::people::ParentRole,
    ) {
        let target_label = self
            .session
            .tree
            .people
            .iter()
            .find(|person| person.id == target)
            .map(|person| inspector::person_label(person, self.session.tree_settings.surname_first))
            .unwrap_or_else(|| "(unnamed)".to_string());
        self.inspector.pending_relation = Some(inspector::RelationForm::new_with_role(
            target,
            kind,
            &target_label,
            role,
        ));
    }

    pub(super) fn show_relation_window(&mut self, ctx: &egui::Context) {
        let Some(mut form) = self.inspector.pending_relation.take() else {
            return;
        };
        match inspector::relation_window(
            ctx,
            &mut form,
            &self.session.tree,
            &self.session.dates,
            self.session.tree_settings.surname_first,
        ) {
            None => self.inspector.pending_relation = Some(form),
            Some(RelationOutcome::Cancel) => {}
            Some(RelationOutcome::Submit) => self.submit_relation(form),
            Some(RelationOutcome::Link(person_id)) => {
                self.link_existing_relation(&form.target, form.kind, &person_id, form.role);
            }
        }
    }

    pub(super) fn submit_relation(&mut self, form: RelationForm) {
        let details = form.details.to_details();
        let result = match form.kind {
            RelationKind::Parent => self.app.add_parent(&form.target, form.role, details),
            RelationKind::Spouse => self.app.add_spouse(&form.target, details),
            RelationKind::Child => self.app.add_child(&form.target, details),
        };
        match result {
            Ok(_) => self.apply_pending_changes(),
            Err(error) => self.app.set_status(super::error_status(error)),
        }
    }

    /// Links an existing person as the target's parent, spouse or child.
    pub(super) fn link_existing_relation(
        &mut self,
        target: &str,
        kind: RelationKind,
        person_id: &str,
        role: ParentRole,
    ) {
        let result = match kind {
            RelationKind::Parent => self.app.link_existing_parent(target, person_id, role),
            RelationKind::Spouse => self.app.link_existing_spouse(target, person_id),
            RelationKind::Child => self.app.link_existing_child(target, person_id),
        };
        match result {
            Ok(()) => self.apply_pending_changes(),
            Err(error) => self.app.set_status(super::error_status(error)),
        }
    }
}

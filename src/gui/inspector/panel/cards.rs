//! Small inspector cards.

use crate::gui::citations::{self, CitationsEvent, CitationsState};

use egui::{RichText, Ui};

use crate::db::Person;
use crate::db::associations::AssociationRecord;
use crate::db::groups::GroupSummary;
use crate::db::labels::LabelSummary;
use crate::db::media::MediaOwner;
use crate::db::notes::{Note, NoteOwner};
use crate::db::tasks::TaskOwner;
use crate::i18n::{tr, tr_args};

use super::super::InspectorAction;
use super::super::connections::{FamilyLink, person_label};

use super::{InspectorContext, card};

pub(super) fn header_card(
    ui: &mut Ui,
    person: &Person,
    ctx: &InspectorContext<'_>,
) -> Option<InspectorAction> {
    let mut action = None;
    card(ui, &person_label(person, ctx.surname_first), |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(gender_word(person.gender.as_str()))
                    .weak()
                    .size(12.0),
            );
            let mark = if ctx.bookmarked {
                tr("bookmarks.marked")
            } else {
                tr("bookmarks.mark")
            };
            let tooltip = if ctx.bookmarked {
                tr("bookmarks.remove_current")
            } else {
                tr("bookmarks.add_current")
            };
            if ui.small_button(mark).on_hover_text(tooltip).clicked() {
                action = Some(InspectorAction::ToggleBookmark);
            }
        });
        if ctx.is_root {
            ui.label(RichText::new(tr("root.badge")).strong().small());
        } else if let Some(relationship) = ctx.root_relationship {
            ui.label(
                RichText::new(crate::i18n::tr_args(
                    "root.relationship",
                    &[("relationship", relationship.to_string())],
                ))
                .weak()
                .small(),
            );
        }
        if ctx.is_root {
            if ui.small_button(tr("root.clear")).clicked() {
                action = Some(InspectorAction::ClearRoot);
            }
        } else if ui.small_button(tr("root.set")).clicked() {
            action = Some(InspectorAction::SetRoot);
        }
    });
    action
}

pub(super) fn families_card(ui: &mut Ui, families: &[FamilyLink]) -> Option<InspectorAction> {
    let mut action = None;
    card(ui, tr("inspector.card_families"), |ui| {
        for family in families {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&family.label).strong());
                if ui.small_button(tr("inspector.notes_button")).clicked() {
                    action = Some(InspectorAction::OpenNotes {
                        owner: NoteOwner::Family(family.id.clone()),
                        title: tr_args("inspector.notes_title", &[("label", family.label.clone())]),
                    });
                }
            });
        }
    });
    action
}

pub(super) fn associations_card(
    ui: &mut Ui,
    associations: &[AssociationRecord],
) -> Option<InspectorAction> {
    let mut action = None;
    card(ui, tr("inspector.card_associations"), |ui| {
        if associations.is_empty() {
            ui.label(RichText::new(tr("inspector.none")).weak().size(12.0));
        }
        for association in associations {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&association.relationship).strong());
                if ui
                    .link(&association.associate_name)
                    .on_hover_text(tr("inspector.focus_person"))
                    .clicked()
                {
                    action = Some(InspectorAction::Focus(association.associate_id.clone()));
                }
                if ui.small_button(tr("common.edit")).clicked() {
                    action = Some(InspectorAction::EditAssociation(association.id.clone()));
                }
                if ui.small_button(tr("common.delete")).clicked() {
                    action = Some(InspectorAction::DeleteAssociation(association.id.clone()));
                }
            });
        }
        if ui.button(tr("inspector.add_association")).clicked() {
            action = Some(InspectorAction::AddAssociation);
        }
    });
    action
}

pub(super) fn groups_card(ui: &mut Ui, groups: &[GroupSummary]) -> Option<InspectorAction> {
    let mut action = None;
    card(ui, tr("editor.groups"), |ui| {
        for group in groups {
            ui.horizontal(|ui| {
                if let Some(color) = group.color {
                    crate::gui::symbols::color_swatch(ui, crate::gui::labels::color32(color));
                }
                ui.label(RichText::new(&group.name).strong());
            });
        }
        if ui.button(tr("editor.manage_groups")).clicked() {
            action = Some(InspectorAction::OpenGroups);
        }
    });
    action
}

pub(super) fn labels_card(ui: &mut Ui, labels: &[LabelSummary]) -> Option<InspectorAction> {
    let mut action = None;
    card(ui, tr("editor.labels"), |ui| {
        for label in labels {
            ui.horizontal(|ui| {
                crate::gui::symbols::color_swatch(ui, crate::gui::labels::color32(label.color));
                ui.label(RichText::new(&label.name).strong());
            });
        }
        if ui.button(tr("editor.manage_labels")).clicked() {
            action = Some(InspectorAction::OpenLabels);
        }
    });
    action
}

pub(super) fn citations_card(
    ui: &mut Ui,
    citations: &mut CitationsState,
) -> Option<InspectorAction> {
    let mut action = None;
    card(ui, tr("inspector.card_citations"), |ui| {
        if let Some(event) = citations::show(ui, citations) {
            action = Some(match event {
                CitationsEvent::Save(edits) => InspectorAction::SaveCitations(Box::new(edits)),
                CitationsEvent::Add {
                    source_id,
                    target,
                    page,
                    date,
                } => InspectorAction::AddCitation {
                    source_id,
                    target,
                    page,
                    date,
                },
                CitationsEvent::Attach {
                    citation_id,
                    target,
                } => InspectorAction::AttachCitation {
                    citation_id,
                    target,
                },
                CitationsEvent::Detach {
                    citation_id,
                    event_id,
                } => InspectorAction::DetachCitation {
                    citation_id,
                    event_id,
                },
                CitationsEvent::Delete(id) => InspectorAction::DeleteCitation(id),
                CitationsEvent::LoadChoices(source_id) => {
                    InspectorAction::LoadCitationChoices(source_id)
                }
                CitationsEvent::Notes { citation_id, title } => InspectorAction::OpenNotes {
                    owner: NoteOwner::Citation(citation_id),
                    title,
                },
                CitationsEvent::Tasks { citation_id, title } => InspectorAction::ManageTasks {
                    owner: TaskOwner::Citation(citation_id),
                    title,
                },
            });
        }
    });
    action
}

pub(super) fn media_card(
    ui: &mut Ui,
    person: &Person,
    surname_first: bool,
) -> Option<InspectorAction> {
    let mut action = None;
    card(ui, tr("inspector.card_media"), |ui| {
        if ui.button(tr("inspector.manage_media")).clicked() {
            action = Some(InspectorAction::ManageMedia {
                owner: MediaOwner::Person(person.id.clone()),
                title: tr_args(
                    "inspector.media_title",
                    &[("label", person_label(person, surname_first))],
                ),
            });
        }
    });
    action
}

/// One framed, titled section of the inspector body.
pub(super) fn notes_card(
    ui: &mut Ui,
    person: &Person,
    surname_first: bool,
    notes: &[Note],
) -> Option<InspectorAction> {
    let mut action = None;
    card(ui, tr("inspector.card_notes"), |ui| {
        if notes.is_empty() {
            ui.label(RichText::new(tr("notes.empty")).weak());
        } else {
            for (index, note) in notes.iter().enumerate() {
                if index > 0 {
                    ui.separator();
                }
                ui.add(egui::Label::new(RichText::new(&note.body)).wrap());
            }
            ui.add_space(2.0);
        }
        if ui.button(tr("inspector.edit_notes")).clicked() {
            action = Some(InspectorAction::OpenNotes {
                owner: NoteOwner::Person(person.id.clone()),
                title: tr_args(
                    "inspector.notes_title",
                    &[("name", person_label(person, surname_first))],
                ),
            });
        }
    });
    action
}

pub(super) fn gender_word(code: &str) -> &'static str {
    tr(match code {
        "M" => "inspector.male",
        "F" => "inspector.female",
        _ => "inspector.unknown",
    })
}

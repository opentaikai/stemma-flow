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

use super::{card, card_action, card_with_action, header_row};

pub(super) fn families_card(ui: &mut Ui, families: &[FamilyLink]) -> Option<InspectorAction> {
    let mut action = None;
    card(ui, tr("inspector.card_families"), |ui| {
        for family in families {
            action = action.take().or(header_row(
                ui,
                RichText::new(&family.label).strong(),
                |ui| {
                    ui.small_button(tr("inspector.notes_button"))
                        .clicked()
                        .then_some(InspectorAction::OpenNotes {
                            owner: NoteOwner::Family(family.id.clone()),
                            title: tr_args(
                                "inspector.notes_title",
                                &[("label", family.label.clone())],
                            ),
                        })
                },
            ));
        }
    });
    action
}

pub(super) fn associations_card(
    ui: &mut Ui,
    associations: &[AssociationRecord],
) -> Option<InspectorAction> {
    card_with_action(
        ui,
        tr("inspector.card_associations"),
        |ui| {
            ui.small_button(tr("inspector.add_association"))
                .clicked()
                .then_some(InspectorAction::AddAssociation)
        },
        |ui| {
            let mut action = None;
            if associations.is_empty() {
                ui.label(RichText::new(tr("inspector.none")).weak());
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
            action
        },
    )
}

pub(super) fn groups_card(ui: &mut Ui, groups: &[GroupSummary]) -> Option<InspectorAction> {
    card_with_action(
        ui,
        tr("editor.groups"),
        |ui| {
            ui.small_button(tr("editor.manage_groups"))
                .clicked()
                .then_some(InspectorAction::OpenGroups)
        },
        |ui| {
            for group in groups {
                ui.horizontal(|ui| {
                    if let Some(color) = group.color {
                        crate::gui::symbols::color_swatch(ui, crate::gui::labels::color32(color));
                    }
                    let width = ui.available_width();
                    let height = ui.spacing().interact_size.y;
                    ui.add_sized(
                        [width, height],
                        egui::Label::new(RichText::new(&group.name).strong())
                            .halign(egui::Align::LEFT)
                            .truncate(),
                    )
                    .on_hover_text(&group.name);
                });
            }
            None
        },
    )
}

pub(super) fn labels_card(ui: &mut Ui, labels: &[LabelSummary]) -> Option<InspectorAction> {
    card_with_action(
        ui,
        tr("editor.labels"),
        |ui| {
            ui.small_button(tr("editor.manage_labels"))
                .clicked()
                .then_some(InspectorAction::OpenLabels)
        },
        |ui| {
            for label in labels {
                ui.horizontal(|ui| {
                    crate::gui::symbols::color_swatch(ui, crate::gui::labels::color32(label.color));
                    let width = ui.available_width();
                    let height = ui.spacing().interact_size.y;
                    ui.add_sized(
                        [width, height],
                        egui::Label::new(RichText::new(&label.name).strong())
                            .halign(egui::Align::LEFT)
                            .truncate(),
                    )
                    .on_hover_text(&label.name);
                });
            }
            None
        },
    )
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
                CitationsEvent::OpenSources => InspectorAction::OpenSources,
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
    card_action(ui, tr("inspector.card_media"), |ui| {
        ui.small_button(tr("inspector.manage_media"))
            .clicked()
            .then_some(InspectorAction::ManageMedia {
                owner: MediaOwner::Person(person.id.clone()),
                title: tr_args(
                    "inspector.media_title",
                    &[("label", person_label(person, surname_first))],
                ),
            })
    })
}

/// One framed, titled section of the inspector body.
pub(super) fn notes_card(
    ui: &mut Ui,
    person: &Person,
    surname_first: bool,
    notes: &[Note],
) -> Option<InspectorAction> {
    card_with_action(
        ui,
        tr("inspector.card_notes"),
        |ui| {
            ui.small_button(tr("inspector.edit_notes"))
                .clicked()
                .then_some(InspectorAction::OpenNotes {
                    owner: NoteOwner::Person(person.id.clone()),
                    title: tr_args(
                        "inspector.notes_title",
                        &[("name", person_label(person, surname_first))],
                    ),
                })
        },
        |ui| {
            if notes.is_empty() {
                ui.label(RichText::new(tr("notes.empty")).weak());
            } else {
                let fill = ui.visuals().extreme_bg_color;
                let stroke =
                    egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color);
                egui::Frame::new()
                    .fill(fill)
                    .stroke(stroke)
                    .corner_radius(4.0)
                    .inner_margin(8)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for (index, note) in notes.iter().enumerate() {
                            if index > 0 {
                                ui.separator();
                            }
                            ui.add(egui::Label::new(RichText::new(&note.body).monospace()).wrap());
                        }
                    });
            }
            None
        },
    )
}

pub(super) fn gender_word(code: &str) -> &'static str {
    tr(match code {
        "M" => "inspector.male",
        "F" => "inspector.female",
        _ => "inspector.unknown",
    })
}

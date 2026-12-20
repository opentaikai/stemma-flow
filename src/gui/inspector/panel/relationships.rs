//! Relationship list card and row renderers.

use std::fmt::Write as _;

use egui::{RichText, Ui};

use crate::db::Pedigree;
use crate::db::people::ParentRole;
use crate::i18n::{tr, tr_args};
use crate::model::age;

use super::super::InspectorAction;
use super::super::RelationKind;
use super::super::connections::{Connections, Relative};

use super::{card, header_row};

pub(super) fn relationships_card(
    ui: &mut Ui,
    connections: &Connections,
    birth: &str,
    editor_mode: bool,
) -> Option<InspectorAction> {
    let mut action = None;
    card(ui, tr("inspector.card_relationships"), |ui| {
        for (title, relatives, kind) in [
            (
                tr("inspector.parents"),
                &connections.parents,
                Some(RelationKind::Parent),
            ),
            (tr("inspector.siblings"), &connections.siblings, None),
            (
                tr("inspector.spouses"),
                &connections.spouses,
                Some(RelationKind::Spouse),
            ),
            (
                tr("inspector.children"),
                &connections.children,
                Some(RelationKind::Child),
            ),
        ] {
            action = action.take().or(section_heading(ui, title, kind));
            if relatives.is_empty() {
                ui.label(RichText::new(tr("inspector.none")).weak());
            }
            for relative in relatives {
                action = action
                    .take()
                    .or(relative_row(ui, relative, kind, birth, editor_mode));
            }
            if kind.is_some() {
                ui.add_space(4.0);
            }
        }
    });
    action
}

fn section_heading(
    ui: &mut Ui,
    title: &str,
    kind: Option<RelationKind>,
) -> Option<InspectorAction> {
    header_row(ui, RichText::new(title).weak(), |ui| {
        let mut action = None;
        match kind {
            Some(RelationKind::Parent) => {
                if ui.small_button(tr("inspector.add_mother")).clicked() {
                    action = Some(InspectorAction::AddParentAs(ParentRole::Mother));
                }
                if ui.small_button(tr("inspector.add_father")).clicked() {
                    action = Some(InspectorAction::AddParentAs(ParentRole::Father));
                }
            }
            Some(RelationKind::Spouse) => {
                if ui.small_button(tr("inspector.add_spouse")).clicked() {
                    action = Some(InspectorAction::AddSpouse);
                }
            }
            Some(RelationKind::Child) if ui.small_button(tr("inspector.add_child")).clicked() => {
                action = Some(InspectorAction::AddChild);
            }
            _ => {}
        }
        action
    })
}

fn row_label(text: &str) -> egui::Label {
    egui::Label::new(RichText::new(text).strong())
        .halign(egui::Align::LEFT)
        .sense(egui::Sense::click())
        .truncate()
}

pub(super) fn relative_row(
    ui: &mut Ui,
    relative: &Relative,
    kind: Option<RelationKind>,
    birth: &str,
    editor_mode: bool,
) -> Option<InspectorAction> {
    let mut action = None;
    let mut text = relative.label.clone();
    if let Some(marriage) = &relative.marriage {
        let mut marriage_facts = [marriage.date.as_deref(), marriage.place.as_deref()]
            .into_iter()
            .flatten()
            .map(str::to_string)
            .collect::<Vec<_>>();
        if let Some(derived) = age::age_at(Some(birth), marriage.date.as_deref()) {
            marriage_facts.push(tr_args(
                "inspector.age_short",
                &[("age", derived.to_string())],
            ));
        }
        if !marriage_facts.is_empty() {
            let _ = write!(text, " \u{00b7} {}", marriage_facts.join(" \u{00b7} "));
        }
    }
    let event_id = relative
        .marriage
        .as_ref()
        .and_then(|marriage| marriage.event_id.clone());
    let switch = editor_mode && matches!(kind, Some(RelationKind::Parent | RelationKind::Spouse));
    let hint = if switch {
        tr("editor.switch_hint")
    } else {
        tr("editor.focus_hint")
    };
    let add_controls = |ui: &mut Ui, reverse: bool| -> Option<InspectorAction> {
        let mut controls_action = None;
        let add_notes = |ui: &mut Ui, out: &mut Option<InspectorAction>| {
            if kind == Some(RelationKind::Spouse)
                && let Some(family_id) = relative.family_id.as_deref()
                && ui.small_button(tr("inspector.notes_button")).clicked()
            {
                *out = Some(InspectorAction::OpenNotes {
                    owner: crate::db::notes::NoteOwner::Family(family_id.to_string()),
                    title: tr_args(
                        "inspector.notes_title",
                        &[("label", relative.label.clone())],
                    ),
                });
            }
        };
        let add_witnesses = |ui: &mut Ui, out: &mut Option<InspectorAction>| {
            if let Some(event_id) = event_id.as_deref()
                && ui.small_button(tr("inspector.witnesses_button")).clicked()
            {
                *out = Some(InspectorAction::EditParticipants(event_id.to_string()));
            }
        };
        let add_focus = |ui: &mut Ui, out: &mut Option<InspectorAction>| {
            if switch && ui.small_button(tr("editor.focus")).clicked() {
                *out = Some(InspectorAction::Focus(relative.id.clone()));
            }
        };
        let add_child = |ui: &mut Ui, out: &mut Option<InspectorAction>| {
            if kind == Some(RelationKind::Child)
                && let Some(family_id) = relative.family_id.as_deref()
                && let Some(pedigree) = relative.pedigree
            {
                ui.label(RichText::new(tr("inspector.child_relationship")).weak());
                egui::ComboBox::from_id_salt(("child_pedigree", family_id, relative.id.as_str()))
                    .selected_text(tr(pedigree.label_key()))
                    .show_ui(ui, |ui| {
                        for option in Pedigree::ALL {
                            if ui
                                .selectable_label(option == pedigree, tr(option.label_key()))
                                .clicked()
                            {
                                *out = Some(InspectorAction::SetChildPedigree {
                                    family_id: family_id.to_string(),
                                    child_id: relative.id.clone(),
                                    pedigree: option,
                                });
                            }
                        }
                    });
            }
        };
        if reverse {
            add_notes(ui, &mut controls_action);
            add_witnesses(ui, &mut controls_action);
            add_focus(ui, &mut controls_action);
            add_child(ui, &mut controls_action);
        } else {
            add_child(ui, &mut controls_action);
            add_focus(ui, &mut controls_action);
            add_witnesses(ui, &mut controls_action);
            add_notes(ui, &mut controls_action);
        }
        controls_action
    };

    let inline = super::trailing_controls_fit(ui, 48.0, &mut |ui| {
        let _ = add_controls(ui, false);
    });
    let height = ui.spacing().interact_size.y;
    let select = |action: &mut Option<InspectorAction>| {
        *action = Some(if switch {
            InspectorAction::SwitchEditor(relative.id.clone())
        } else {
            InspectorAction::Focus(relative.id.clone())
        });
    };
    if inline {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let controls_action = add_controls(ui, true);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let width = ui.available_width();
                    if ui
                        .add_sized([width, height], row_label(&text))
                        .on_hover_text(hint)
                        .clicked()
                    {
                        select(&mut action);
                    }
                });
                if action.is_none() {
                    action = controls_action;
                }
            });
        });
    } else {
        ui.horizontal(|ui| {
            let width = ui.available_width();
            if ui
                .add_sized([width, height], row_label(&text))
                .on_hover_text(hint)
                .clicked()
            {
                select(&mut action);
            }
        });
        ui.horizontal_wrapped(|ui| {
            let controls_action = add_controls(ui, false);
            if action.is_none() {
                action = controls_action;
            }
        });
    }
    action
}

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

use super::card;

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
            ui.label(RichText::new(title).weak().size(12.0));
            if relatives.is_empty() {
                ui.label(RichText::new(tr("inspector.none")).weak().size(12.0));
            }
            for relative in relatives {
                action = action
                    .take()
                    .or(relative_row(ui, relative, kind, birth, editor_mode));
            }
            action = action.take().or(relation_actions(ui, kind));
            if kind.is_some() {
                ui.add_space(4.0);
            }
        }
    });
    action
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
    let row = egui::Label::new(RichText::new(text).strong())
        .sense(egui::Sense::click())
        .truncate();
    ui.horizontal(|ui| {
        let width = if event_id.is_some() {
            (ui.available_width() - 86.0).max(80.0)
        } else if switch {
            (ui.available_width() - 52.0).max(80.0)
        } else {
            ui.available_width()
        };
        if ui
            .add_sized([width, ui.spacing().interact_size.y], row)
            .on_hover_text(hint)
            .clicked()
        {
            action = Some(if switch {
                InspectorAction::SwitchEditor(relative.id.clone())
            } else {
                InspectorAction::Focus(relative.id.clone())
            });
        }
        if switch && ui.small_button(tr("editor.focus")).clicked() {
            action = Some(InspectorAction::Focus(relative.id.clone()));
        }
        if let Some(event_id) = event_id
            && ui.small_button(tr("inspector.witnesses_button")).clicked()
        {
            action = Some(InspectorAction::EditParticipants(event_id));
        }
    });
    if kind == Some(RelationKind::Child)
        && let Some(family_id) = relative.family_id.as_deref()
        && let Some(pedigree) = relative.pedigree
    {
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.label(
                RichText::new(tr("inspector.child_relationship"))
                    .weak()
                    .size(12.0),
            );
            egui::ComboBox::from_id_salt(("child_pedigree", family_id, relative.id.as_str()))
                .selected_text(tr(pedigree.label_key()))
                .show_ui(ui, |ui| {
                    for option in Pedigree::ALL {
                        if ui
                            .selectable_label(option == pedigree, tr(option.label_key()))
                            .clicked()
                        {
                            action = Some(InspectorAction::SetChildPedigree {
                                family_id: family_id.to_string(),
                                child_id: relative.id.clone(),
                                pedigree: option,
                            });
                        }
                    }
                });
        });
    }
    action
}

pub(super) fn relation_actions(ui: &mut Ui, kind: Option<RelationKind>) -> Option<InspectorAction> {
    let mut action = None;
    match kind {
        Some(RelationKind::Parent) => {
            ui.horizontal_wrapped(|ui| {
                if ui.small_button(tr("inspector.add_father")).clicked() {
                    action = Some(InspectorAction::AddParentAs(ParentRole::Father));
                }
                if ui.small_button(tr("inspector.add_mother")).clicked() {
                    action = Some(InspectorAction::AddParentAs(ParentRole::Mother));
                }
            });
        }
        Some(RelationKind::Spouse) if ui.small_button(tr("inspector.add_spouse")).clicked() => {
            action = Some(InspectorAction::AddSpouse);
        }
        Some(RelationKind::Child) if ui.small_button(tr("inspector.add_child")).clicked() => {
            action = Some(InspectorAction::AddChild);
        }
        Some(RelationKind::Spouse | RelationKind::Child) | None => {}
    }
    action
}

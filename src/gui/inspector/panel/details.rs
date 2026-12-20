//! Fact and privacy cards.

use egui::{Color32, RichText, Ui};

use crate::db::facts::PersonFact;
use crate::db::notes::NoteOwner;
use crate::db::privacy::{EventPrivacy, PersonPrivacy};
use crate::i18n::{fact_label, tr, tr_args};
use crate::model::age;

use super::super::InspectorAction;

use super::{card, card_with_action};

pub(super) fn facts_card(
    ui: &mut Ui,
    facts: &[PersonFact],
    birth: &str,
) -> Option<InspectorAction> {
    card_with_action(
        ui,
        tr("inspector.card_other_facts"),
        |ui| {
            ui.small_button(tr("lds.open"))
                .clicked()
                .then_some(InspectorAction::OpenLdsOrdinances)
        },
        |ui| {
            let mut action = None;
            if facts.is_empty() {
                ui.label(RichText::new(tr("inspector.none")).weak());
            }
            for fact in facts {
                action = action.take().or(fact_row(ui, fact, birth));
            }
            action
        },
    )
}

pub(super) fn fact_row(ui: &mut Ui, fact: &PersonFact, birth: &str) -> Option<InspectorAction> {
    let mut action = None;
    ui.push_id(&fact.event_id, |ui| {
        let fact_label = fact_label(&fact.event_type, &fact.label);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(fact_label.clone()).strong());
            if let Some(role) = &fact.role {
                ui.label(
                    RichText::new(tr_args("inspector.role_for", &[("role", role.to_string())]))
                        .weak()
                        .small(),
                );
                if let Some(principal) = &fact.principal {
                    if let Some(principal_id) = &fact.principal_id {
                        if ui
                            .link(principal)
                            .on_hover_text(tr("inspector.focus_person"))
                            .clicked()
                        {
                            action = Some(InspectorAction::Focus(principal_id.clone()));
                        }
                    } else {
                        ui.label(RichText::new(principal).weak().small());
                    }
                }
            }
        });
        let mut details = [
            fact.date.as_deref(),
            fact.place.as_deref(),
            fact.value.as_deref(),
        ]
        .into_iter()
        .flatten()
        .filter(|detail| !detail.trim().is_empty())
        .map(str::to_string)
        .collect::<Vec<_>>();
        if let Some(temple) = fact
            .temple
            .as_deref()
            .map(str::trim)
            .filter(|temple| !temple.is_empty())
        {
            details.push(tr_args("lds.temple_label", &[("temple", temple)]));
        }
        if let Some(status) = fact
            .lds_status
            .as_deref()
            .map(str::trim)
            .filter(|status| !status.is_empty())
        {
            details.push(tr_args("lds.status_label", &[("status", status)]));
        }
        let details = details.join(" \u{00b7} ");
        if details.is_empty() {
            ui.label(RichText::new("\u{2014}").weak().small());
        } else {
            ui.add(egui::Label::new(RichText::new(details).weak().small()).wrap());
        }
        if let Some(derived) = age::age_at(Some(birth), fact.date.as_deref()) {
            ui.label(
                RichText::new(tr_args("inspector.age", &[("age", derived.to_string())]))
                    .weak()
                    .small(),
            );
        }
        if fact.role.is_none() && !fact.participants.is_empty() {
            let witnesses = fact
                .participants
                .iter()
                .map(|participant| {
                    format!("{} ({})", participant.person_name, participant.role_label)
                })
                .collect::<Vec<_>>()
                .join(", ");
            ui.add(
                egui::Label::new(
                    RichText::new(tr_args("inspector.witnesses", &[("witnesses", witnesses)]))
                        .weak()
                        .small(),
                )
                .wrap(),
            );
        }
        let label = if fact.participants.is_empty() {
            tr("inspector.add_witnesses")
        } else {
            tr("inspector.edit_witnesses")
        };
        ui.horizontal_wrapped(|ui| {
            if ui.small_button(label).clicked() {
                action = Some(InspectorAction::EditParticipants(fact.event_id.clone()));
            }
            if ui.small_button(tr("inspector.notes_button")).clicked() {
                action = Some(InspectorAction::OpenNotes {
                    owner: NoteOwner::Event(fact.event_id.clone()),
                    title: tr_args("inspector.notes_title", &[("label", fact_label)]),
                });
            }
        });
    });
    ui.add_space(4.0);
    action
}

fn privacy_checkbox(
    ui: &mut Ui,
    checked: &mut bool,
    label: impl Into<egui::WidgetText>,
) -> egui::Response {
    let is_checked = *checked;
    let dark = ui.visuals().dark_mode;
    let border = if dark {
        Color32::from_rgb(75, 85, 99)
    } else {
        Color32::from_rgb(203, 210, 220)
    };
    let accent = Color32::from_rgb(37, 99, 235);
    let background = if dark {
        Color32::from_rgb(30, 34, 39)
    } else {
        Color32::WHITE
    };
    let text = ui.visuals().text_color();
    ui.scope(|ui| {
        let widgets = &mut ui.visuals_mut().widgets;
        widgets.inactive.bg_fill = if is_checked { accent } else { background };
        widgets.hovered.bg_fill = if is_checked { accent } else { background };
        widgets.active.bg_fill = if is_checked { accent } else { background };
        widgets.inactive.bg_stroke =
            egui::Stroke::new(1.0, if is_checked { accent } else { border });
        widgets.hovered.bg_stroke = egui::Stroke::new(1.0, accent);
        widgets.active.bg_stroke = egui::Stroke::new(1.0, accent);
        widgets.inactive.fg_stroke =
            egui::Stroke::new(2.0, if is_checked { Color32::WHITE } else { text });
        widgets.hovered.fg_stroke =
            egui::Stroke::new(2.0, if is_checked { Color32::WHITE } else { text });
        widgets.active.fg_stroke =
            egui::Stroke::new(2.0, if is_checked { Color32::WHITE } else { text });
        ui.checkbox(checked, label)
    })
    .inner
}

pub(super) fn privacy_card(ui: &mut Ui, privacy: &PersonPrivacy) -> Option<InspectorAction> {
    let mut action = None;
    card(ui, tr("inspector.card_privacy"), |ui| {
        let mut private = privacy.private;
        if privacy_checkbox(ui, &mut private, tr("inspector.private_person")).changed() {
            action = Some(InspectorAction::SetPersonPrivate(private));
        }
        let current_override = match privacy.living_override {
            None => tr_args(
                "inspector.living_auto",
                &[(
                    "status",
                    if privacy.auto_living {
                        tr("inspector.living").to_string()
                    } else {
                        tr("inspector.deceased").to_string()
                    },
                )],
            ),
            Some(true) => tr("inspector.living").to_string(),
            Some(false) => tr("inspector.deceased").to_string(),
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("inspector.living_status"));
            egui::ComboBox::from_id_salt("privacy_living_override")
                .width(ui.available_width().min(ui.spacing().combo_width))
                .selected_text(current_override)
                .truncate()
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(
                            privacy.living_override.is_none(),
                            tr_args(
                                "inspector.living_auto",
                                &[(
                                    "status",
                                    if privacy.auto_living {
                                        tr("inspector.living").to_string()
                                    } else {
                                        tr("inspector.deceased").to_string()
                                    },
                                )],
                            ),
                        )
                        .clicked()
                    {
                        action = Some(InspectorAction::SetLivingOverride(None));
                    }
                    if ui
                        .selectable_label(
                            privacy.living_override == Some(true),
                            tr("inspector.living"),
                        )
                        .clicked()
                    {
                        action = Some(InspectorAction::SetLivingOverride(Some(true)));
                    }
                    if ui
                        .selectable_label(
                            privacy.living_override == Some(false),
                            tr("inspector.deceased"),
                        )
                        .clicked()
                    {
                        action = Some(InspectorAction::SetLivingOverride(Some(false)));
                    }
                });
        });
        ui.add(
            egui::Label::new(
                RichText::new(tr_args(
                    "inspector.effective_status",
                    &[(
                        "status",
                        if privacy.effective_living {
                            tr("inspector.living").to_string()
                        } else {
                            tr("inspector.deceased").to_string()
                        },
                    )],
                ))
                .weak()
                .small(),
            )
            .wrap(),
        );
        ui.separator();
        ui.label(RichText::new(tr("inspector.private_facts")).strong());
        if privacy.events.is_empty() {
            ui.label(RichText::new(tr("inspector.none")).weak().small());
        }
        for event in &privacy.events {
            action = action.take().or(privacy_event_row(ui, event));
        }
    });
    action
}

pub(super) fn privacy_event_row(ui: &mut Ui, event: &EventPrivacy) -> Option<InspectorAction> {
    let mut action = None;
    ui.push_id(&event.event_id, |ui| {
        ui.horizontal_wrapped(|ui| {
            let mut private = event.private;
            let label = match event.date.as_deref() {
                Some(date) => {
                    format!("{} ({date})", fact_label(&event.event_type, &event.label))
                }
                None => fact_label(&event.event_type, &event.label),
            };
            if privacy_checkbox(ui, &mut private, label).changed() {
                action = Some(InspectorAction::SetEventPrivate {
                    event_id: event.event_id.clone(),
                    private,
                });
            }
            if event.family_event {
                ui.label(RichText::new(tr("inspector.family_badge")).weak().small());
            }
        });
    });
    action
}

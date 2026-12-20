//! Shared profile field editors and their inspector cards.

use crate::gui::names::{self, NamesEvent, NamesState};

use egui::{RichText, Ui};

use crate::db::Person;
use crate::db::notes::NoteOwner;
use crate::db::people::VitalDates;
use crate::gui::date_picker::date_edit_width;
use crate::gui::icons;
use crate::gui::inspector::connections::person_label;
use crate::i18n::{tr, tr_args};
use crate::model::age;
use crate::model::person_search::year_of;

use super::super::InspectorAction;
use super::super::form::InspectorForm;
use super::InspectorContext;
use super::card;
use super::card_frame;
use super::cards::gender_word;

const LABEL_WIDTH: f32 = 120.0;
const FIELD_GAP: f32 = 12.0;

pub(crate) fn field_row(ui: &mut Ui, label: &str, add_field: impl FnOnce(&mut Ui, f32)) {
    let height = ui.spacing().interact_size.y;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = FIELD_GAP;
        ui.add_sized([LABEL_WIDTH, height], egui::Label::new(label));
        let width = ui.available_width();
        ui.allocate_ui_with_layout(
            egui::vec2(width, height),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| add_field(ui, width),
        );
    });
}

fn error_row(ui: &mut Ui, error: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = FIELD_GAP;
        ui.add_space(LABEL_WIDTH);
        let width = ui.available_width();
        ui.allocate_ui_with_layout(
            egui::vec2(width, ui.spacing().interact_size.y),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.add(
                    egui::Label::new(RichText::new(error).color(ui.visuals().error_fg_color))
                        .wrap(),
                );
            },
        );
    });
}

/// Renders the profile editors shared by the panel and relation pop-up.
pub fn field_editors(ui: &mut Ui, form: &mut InspectorForm) {
    name_editors(ui, form);
    vital_editors(ui, form);
}

/// Name and gender fields, used by every form that edits a person.
pub fn name_editors(ui: &mut Ui, form: &mut InspectorForm) {
    let has_name = form.has_name();
    let height = ui.spacing().interact_size.y;
    for (label, value) in [
        ("inspector.prefix", &mut form.name_prefix),
        ("inspector.given_name", &mut form.given_name),
        ("inspector.middle_name", &mut form.middle_name),
        ("inspector.surname", &mut form.surname),
        ("inspector.suffix", &mut form.name_suffix),
    ] {
        field_row(ui, tr(label), |ui, width| {
            ui.add_sized([width, height], egui::TextEdit::singleline(value));
        });
    }
    if !has_name {
        error_row(ui, tr("inspector.name_required"));
    }
    field_row(ui, tr("inspector.nickname"), |ui, width| {
        ui.add_sized(
            [width, height],
            egui::TextEdit::singleline(&mut form.nickname),
        );
    });
    field_row(ui, tr("inspector.gender"), |ui, _width| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.selectable_value(&mut form.gender, "M".to_string(), tr("inspector.male"));
            ui.selectable_value(&mut form.gender, "F".to_string(), tr("inspector.female"));
            ui.selectable_value(&mut form.gender, "U".to_string(), tr("inspector.unknown"));
        });
    });
}

/// Birth and death dates with their places.
pub fn vital_editors(ui: &mut Ui, form: &mut InspectorForm) {
    let errors = form.date_errors();
    let height = ui.spacing().interact_size.y;
    field_row(ui, tr("inspector.birth_date"), |ui, width| {
        date_edit_width(ui, &mut form.birth, "birth_date", width);
    });
    if let Some(error) = &errors.birth {
        error_row(ui, error);
    }
    field_row(ui, tr("inspector.birth_place"), |ui, width| {
        ui.add_sized(
            [width, height],
            egui::TextEdit::singleline(&mut form.birth_place),
        );
    });
    field_row(ui, tr("inspector.death_date"), |ui, width| {
        date_edit_width(ui, &mut form.death, "death_date", width);
    });
    if let Some(error) = &errors.death {
        error_row(ui, error);
    }
    field_row(ui, tr("inspector.death_place"), |ui, width| {
        ui.add_sized(
            [width, height],
            egui::TextEdit::singleline(&mut form.death_place),
        );
    });
    if let Some(derived) = age::age_at(Some(&form.birth), Some(&form.death)) {
        ui.label(
            RichText::new(tr_args(
                "inspector.age_at_death",
                &[("age", derived.to_string())],
            ))
            .weak()
            .small(),
        );
    }
}

pub(super) fn lifespan_summary(form: &InspectorForm) -> Option<String> {
    let birth = year_of(Some(&form.birth))
        .map(|year| year.to_string())
        .or_else(|| {
            let value = form.birth.trim();
            (!value.is_empty()).then(|| value.to_string())
        });
    let death = year_of(Some(&form.death))
        .map(|year| year.to_string())
        .or_else(|| {
            let value = form.death.trim();
            (!value.is_empty()).then(|| value.to_string())
        });
    match (birth, death) {
        (Some(birth), Some(death)) => Some(format!("{birth}–{death}")),
        (Some(year), None) => Some(tr_args("inspector.lifespan_born", &[("year", year)])),
        (None, Some(year)) => Some(tr_args("inspector.lifespan_died", &[("year", year)])),
        (None, None) => None,
    }
}

pub(super) fn profile_card(
    ui: &mut Ui,
    person: &Person,
    form: &mut InspectorForm,
    ctx: &InspectorContext<'_>,
) -> Option<InspectorAction> {
    let mut action = None;
    card_frame(ui, |ui| {
        let name = person_label(person, ctx.surname_first);
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !ctx.editor_mode
                    && ui
                        .small_button("×")
                        .on_hover_text(tr("inspector.close_hint"))
                        .clicked()
                {
                    action = Some(InspectorAction::Close);
                }
                if ctx.is_root {
                    if ui.small_button(tr("root.clear")).clicked() {
                        action = Some(InspectorAction::ClearRoot);
                    }
                } else if ui.small_button(tr("root.set")).clicked() {
                    action = Some(InspectorAction::SetRoot);
                }
                let mark_tint = if ctx.bookmarked {
                    egui::Color32::from_rgb(245, 158, 11)
                } else {
                    ui.visuals().text_color()
                };
                let mark = (if ctx.bookmarked {
                    icons::star_filled()
                } else {
                    icons::star_outline()
                })
                .fit_to_exact_size(egui::vec2(18.0, 18.0))
                .tint(mark_tint);
                let tooltip = if ctx.bookmarked {
                    tr("bookmarks.remove_current")
                } else {
                    tr("bookmarks.add_current")
                };
                if ui
                    .add(egui::Button::new(mark))
                    .on_hover_text(tooltip)
                    .clicked()
                {
                    action = Some(InspectorAction::ToggleBookmark);
                }
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.add(egui::Label::new(RichText::new(&name).heading()).truncate())
                        .on_hover_text(&name);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(gender_word(person.gender.as_str())).weak());
                        if let Some(lifespan) = lifespan_summary(form) {
                            ui.label(RichText::new("·").weak());
                            ui.label(RichText::new(lifespan).weak());
                        }
                        if ctx.is_root {
                            ui.label(RichText::new(tr("root.badge")).strong());
                        } else if let Some(relationship) = ctx.root_relationship {
                            ui.label(
                                RichText::new(crate::i18n::tr_args(
                                    "root.relationship",
                                    &[("relationship", relationship.to_string())],
                                ))
                                .weak(),
                            );
                        }
                    });
                });
            });
        });
        ui.separator();
        name_editors(ui, form);
    });
    action
}

pub(super) fn vitals_card(
    ui: &mut Ui,
    form: &mut InspectorForm,
    dates: Option<&VitalDates>,
) -> Option<InspectorAction> {
    let mut action = None;
    card(ui, tr("inspector.card_vital"), |ui| {
        vital_editors(ui, form);
        if let Some(dates) = dates {
            ui.horizontal_wrapped(|ui| {
                for (label, event_id) in [
                    (tr("inspector.birth"), dates.birth_event_id.as_deref()),
                    (tr("inspector.death"), dates.death_event_id.as_deref()),
                ] {
                    if let Some(event_id) = event_id
                        && ui
                            .small_button(tr_args(
                                "inspector.event_notes_button",
                                &[("label", label.to_string())],
                            ))
                            .clicked()
                    {
                        action = Some(InspectorAction::OpenNotes {
                            owner: NoteOwner::Event(event_id.to_string()),
                            title: tr_args(
                                "inspector.notes_title",
                                &[("label", label.to_string())],
                            ),
                        });
                    }
                }
            });
        }
    });
    action
}

pub(super) fn names_card(
    ui: &mut Ui,
    names: &mut NamesState,
    surname_first: bool,
) -> Option<InspectorAction> {
    let mut action = None;
    card(ui, tr("inspector.card_names"), |ui| {
        if let Some(event) = names::show(ui, names, surname_first) {
            action = Some(match event {
                NamesEvent::Save(draft) => InspectorAction::SaveAlternateName(draft),
                NamesEvent::Delete(id) => InspectorAction::DeleteAlternateName(id),
            });
        }
    });
    action
}

//! Shared profile field editors and their inspector cards.

use crate::gui::names::{self, NamesEvent, NamesState};

use egui::{RichText, Ui};

use crate::db::notes::NoteOwner;
use crate::db::people::VitalDates;
use crate::gui::date_picker::date_edit;
use crate::i18n::{tr, tr_args};
use crate::model::age;

use super::super::InspectorAction;
use super::super::form::InspectorForm;

use super::card;

/// Renders the profile editors shared by the panel and relation pop-up.
pub fn field_editors(ui: &mut Ui, form: &mut InspectorForm) {
    name_editors(ui, form);
    vital_editors(ui, form);
}

/// Name and gender fields, used by every form that edits a person.
pub fn name_editors(ui: &mut Ui, form: &mut InspectorForm) {
    let has_name = form.has_name();
    egui::Grid::new("person_name_fields")
        .num_columns(2)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            ui.label(tr("inspector.prefix"));
            ui.text_edit_singleline(&mut form.name_prefix);
            ui.end_row();

            ui.label(tr("inspector.given_name"));
            ui.text_edit_singleline(&mut form.given_name);
            ui.end_row();

            ui.label(tr("inspector.middle_name"));
            ui.text_edit_singleline(&mut form.middle_name);
            ui.end_row();

            ui.label(tr("inspector.surname"));
            ui.text_edit_singleline(&mut form.surname);
            ui.end_row();

            ui.label(tr("inspector.suffix"));
            ui.text_edit_singleline(&mut form.name_suffix);
            ui.end_row();
            if !has_name {
                ui.label("");
                ui.label(
                    RichText::new(tr("inspector.name_required"))
                        .color(ui.visuals().error_fg_color)
                        .small(),
                );
                ui.end_row();
            }

            ui.label(tr("inspector.nickname"));
            ui.text_edit_singleline(&mut form.nickname);
            ui.end_row();

            ui.label(tr("inspector.gender"));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut form.gender, "M".to_string(), tr("inspector.male"));
                ui.selectable_value(&mut form.gender, "F".to_string(), tr("inspector.female"));
                ui.selectable_value(&mut form.gender, "U".to_string(), tr("inspector.unknown"));
            });
            ui.end_row();
        });
}

/// Birth and death dates with their places.
pub fn vital_editors(ui: &mut Ui, form: &mut InspectorForm) {
    let errors = form.date_errors();
    egui::Grid::new("person_vital_fields")
        .num_columns(2)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            ui.label(tr("inspector.birth_date"));
            date_edit(ui, &mut form.birth, "birth_date");
            ui.end_row();
            if let Some(error) = &errors.birth {
                ui.label("");
                ui.label(
                    RichText::new(error)
                        .color(ui.visuals().error_fg_color)
                        .small(),
                );
                ui.end_row();
            }

            ui.label(tr("inspector.birth_place"));
            ui.text_edit_singleline(&mut form.birth_place);
            ui.end_row();

            ui.label(tr("inspector.death_date"));
            date_edit(ui, &mut form.death, "death_date");
            ui.end_row();
            if let Some(error) = &errors.death {
                ui.label("");
                ui.label(
                    RichText::new(error)
                        .color(ui.visuals().error_fg_color)
                        .small(),
                );
                ui.end_row();
            }

            ui.label(tr("inspector.death_place"));
            ui.text_edit_singleline(&mut form.death_place);
            ui.end_row();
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

pub(super) fn profile_card(ui: &mut Ui, form: &mut InspectorForm) {
    card(ui, tr("inspector.card_profile"), |ui| {
        name_editors(ui, form)
    });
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
                        title: tr_args("inspector.notes_title", &[("label", label.to_string())]),
                    });
                }
            }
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

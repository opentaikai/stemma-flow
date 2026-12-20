//! Alternate-name editor shown in the person inspector.

use egui::{RichText, Ui};

use crate::gui::inspector::field_row;
use crate::i18n::tr;

use crate::db::names::{AlternateName, AlternateNameDraft};

/// Action requested by the names card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NamesEvent {
    Save(Box<AlternateNameDraft>),
    Delete(String),
}

/// State owned by the window while the names card is visible.
#[derive(Debug, Default)]
pub struct NamesState {
    pub person_id: Option<String>,
    pub names: Vec<AlternateName>,
    pub draft: AlternateNameDraft,
    pub editing: bool,
    pub error: Option<String>,
    pub loaded: bool,
}

/// Converts an alternate name into an editable draft.
pub fn draft_from_name(name: &AlternateName) -> AlternateNameDraft {
    AlternateNameDraft {
        id: Some(name.id.clone()),
        name_type: name.name_type.clone(),
        prefix: name.prefix.clone(),
        given_name: name.given_name.clone(),
        middle_name: name.middle_name.clone(),
        surname: name.surname.clone(),
        suffix: name.suffix.clone(),
        nickname: name.nickname.clone(),
    }
}

/// Draws the alternate-name card.
pub fn show(ui: &mut Ui, state: &mut NamesState, surname_first: bool) -> Option<NamesEvent> {
    let mut event = None;
    ui.horizontal(|ui| {
        if ui.small_button(tr("names.add")).clicked() {
            state.draft = AlternateNameDraft {
                name_type: "aka".to_string(),
                ..AlternateNameDraft::default()
            };
            state.editing = true;
            state.error = None;
        }
    });
    if state.names.is_empty() {
        ui.label(RichText::new(tr("inspector.none")).weak().small());
    }
    let mut delete = None;
    for name in &state.names {
        let display_name = name.display_name(surname_first);
        let mut edit_requested = false;
        let mut delete_requested = false;
        let mut add_controls = |ui: &mut Ui, reverse: bool| {
            let mut add_edit = |ui: &mut Ui| {
                if ui.small_button(tr("common.edit")).clicked() {
                    edit_requested = true;
                }
            };
            let mut add_delete = |ui: &mut Ui| {
                if ui.small_button(tr("common.delete")).clicked() {
                    delete_requested = true;
                }
            };
            if reverse {
                add_delete(ui);
                add_edit(ui);
                ui.label(RichText::new(&name.name_type).weak().small());
            } else {
                ui.label(RichText::new(&name.name_type).weak().small());
                add_edit(ui);
                add_delete(ui);
            }
        };
        let inline = crate::gui::inspector::trailing_controls_fit(ui, 48.0, &mut |ui| {
            add_controls(ui, false);
        });
        let label = |text: &str| {
            egui::Label::new(RichText::new(text).strong())
                .halign(egui::Align::LEFT)
                .truncate()
        };
        let height = ui.spacing().interact_size.y;
        if inline {
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    add_controls(ui, true);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let width = ui.available_width();
                        ui.add_sized([width, height], label(&display_name))
                            .on_hover_text(&display_name);
                    });
                });
            });
        } else {
            ui.horizontal(|ui| {
                let width = ui.available_width();
                ui.add_sized([width, height], label(&display_name))
                    .on_hover_text(&display_name);
            });
            ui.horizontal_wrapped(|ui| add_controls(ui, false));
        }
        if edit_requested {
            state.draft = draft_from_name(name);
            state.editing = true;
            state.error = None;
        }
        if delete_requested {
            delete = Some(name.id.clone());
        }
    }

    if state.editing {
        ui.separator();
        let height = ui.spacing().interact_size.y;
        for (label, value) in [
            ("names.type", &mut state.draft.name_type),
            ("inspector.prefix", &mut state.draft.prefix),
            ("names.given", &mut state.draft.given_name),
            ("names.middle", &mut state.draft.middle_name),
            ("inspector.surname", &mut state.draft.surname),
            ("inspector.suffix", &mut state.draft.suffix),
            ("inspector.nickname", &mut state.draft.nickname),
        ] {
            field_row(ui, tr(label), |ui, width| {
                ui.add_sized([width, height], egui::TextEdit::singleline(value));
            });
        }
        ui.add(egui::Label::new(RichText::new(tr("names.type_examples")).weak().small()).wrap());
        if let Some(error) = &state.error {
            ui.add(
                egui::Label::new(
                    RichText::new(error)
                        .color(ui.visuals().error_fg_color)
                        .small(),
                )
                .wrap(),
            );
        }
        let valid =
            !state.draft.given_name.trim().is_empty() || !state.draft.surname.trim().is_empty();
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(valid, egui::Button::new(tr("names.save")))
                .clicked()
            {
                event = Some(NamesEvent::Save(Box::new(state.draft.clone())));
            }
            if ui.button(tr("common.cancel")).clicked() {
                state.editing = false;
                state.draft = AlternateNameDraft::default();
                state.error = None;
            }
        });
    }

    if let Some(id) = delete {
        event = Some(NamesEvent::Delete(id));
    }
    event
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, RawInput};

    fn name() -> AlternateName {
        AlternateName {
            id: "n1".to_string(),
            person_id: "p1".to_string(),
            name_type: "married".to_string(),
            prefix: "Dr.".to_string(),
            given_name: "Ada".to_string(),
            middle_name: "Lynn".to_string(),
            surname: "Lovelace".to_string(),
            suffix: "Jr.".to_string(),
            nickname: "Addy".to_string(),
            sort_order: 0,
        }
    }

    #[test]
    fn drafts_round_trip_name_pieces() {
        let draft = draft_from_name(&name());
        assert_eq!(draft.id.as_deref(), Some("n1"));
        assert_eq!(draft.name_type, "married");
        assert_eq!(draft.prefix, "Dr.");
        assert_eq!(draft.suffix, "Jr.");
        assert_eq!(name().display_name(false), "Dr. Ada Lynn Lovelace Jr.");
    }

    #[test]
    fn names_card_renders_headless() {
        let ctx = Context::default();
        let mut state = NamesState {
            person_id: Some("p1".to_string()),
            names: vec![name()],
            editing: false,
            ..NamesState::default()
        };
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            show(ui, &mut state, false);
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty(), "the names card paints");
    }
}

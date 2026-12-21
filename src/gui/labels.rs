//! Coloured person labels and their memberships.

use egui::{Color32, RichText, Ui};

use crate::db::Person;
use crate::db::labels::{LabelDraft, LabelMember, LabelRecord, LabelSummary};
use crate::gui::drawer;
use crate::i18n::{tr, tr_args};

/// A label buffered for editing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelEdit {
    pub id: Option<String>,
    pub name: String,
    pub color: u32,
}

impl Default for LabelEdit {
    fn default() -> Self {
        Self {
            id: None,
            name: String::new(),
            color: 0x3b82f6,
        }
    }
}

impl LabelEdit {
    pub fn from_record(record: &LabelRecord) -> Self {
        Self {
            id: Some(record.id.clone()),
            name: record.name.clone(),
            color: record.color,
        }
    }

    pub fn to_draft(&self) -> LabelDraft {
        LabelDraft {
            id: self.id.clone(),
            name: self.name.clone(),
            color: self.color,
        }
    }
}

/// What the labels view asks the shell to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LabelEvent {
    New,
    Select(String),
    Save(Box<LabelDraft>),
    Delete(String),
    AddMember(String),
    RemoveMember(String),
}

/// State owned by the window while the Labels sub-tab is visible.
#[derive(Debug, Default)]
pub struct LabelsState {
    pub labels: Vec<LabelSummary>,
    pub selected: Option<String>,
    pub draft: LabelEdit,
    pub members: Vec<LabelMember>,
    pub filter: String,
    pub search: String,
    pub editing: bool,
    pub error: Option<String>,
    pub loaded: bool,
}

/// Draws the label list and editor.
pub fn show(
    ui: &mut Ui,
    state: &mut LabelsState,
    people: &[Person],
    surname_first: bool,
) -> Option<LabelEvent> {
    let mut event = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("common.filter"));
        ui.add(egui::TextEdit::singleline(&mut state.filter).hint_text(tr("labels.filter_hint")));
        if ui
            .add_enabled(
                !state.filter.is_empty(),
                egui::Button::new(tr("common.clear")),
            )
            .clicked()
        {
            state.filter.clear();
        }
        if ui
            .add(egui::Button::new(RichText::new(tr("labels.new")).strong()))
            .clicked()
        {
            event = Some(LabelEvent::New);
        }
    });
    ui.separator();
    if drawer::stacks_vertically(ui) {
        ui.vertical(|ui| {
            label_list(ui, state, &mut event, true);
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("label_editor")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    label_editor(ui, state, people, surname_first, &mut event)
                });
        });
    } else {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| label_list(ui, state, &mut event, false));
            ui.separator();
            ui.vertical(|ui| {
                egui::ScrollArea::vertical()
                    .id_salt("label_editor")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        label_editor(ui, state, people, surname_first, &mut event)
                    });
            });
        });
    }
    event
}

fn label_list(ui: &mut Ui, state: &mut LabelsState, event: &mut Option<LabelEvent>, compact: bool) {
    if compact {
        ui.set_width(ui.available_width());
    } else {
        ui.set_width(300.0);
    }
    let needle = state.filter.trim().to_lowercase();
    let mut list = egui::ScrollArea::vertical()
        .id_salt("label_list")
        .auto_shrink([false, false]);
    if compact {
        list = list.max_height(180.0);
    }
    list.show(ui, |ui| {
        if state.labels.is_empty() {
            ui.label(RichText::new(tr("labels.empty")).weak().small());
        }
        for label in &state.labels {
            if !needle.is_empty() && !label.name.to_lowercase().contains(&needle) {
                continue;
            }
            let selected = state.selected.as_deref() == Some(label.id.as_str());
            let text = tr_args(
                "labels.list_item",
                &[
                    ("name", label.name.clone()),
                    ("count", label.member_count.to_string()),
                ],
            );
            ui.horizontal(|ui| {
                crate::gui::symbols::color_swatch(ui, color32(label.color));
                if ui.selectable_label(selected, text).clicked() {
                    *event = Some(LabelEvent::Select(label.id.clone()));
                }
            });
        }
    });
}

fn label_editor(
    ui: &mut Ui,
    state: &mut LabelsState,
    people: &[Person],
    surname_first: bool,
    event: &mut Option<LabelEvent>,
) {
    if !state.editing {
        ui.label(RichText::new(tr("labels.select_prompt")).weak());
        return;
    }
    ui.heading(if state.draft.id.is_some() {
        "Edit label"
    } else {
        "New label"
    });
    egui::Grid::new("label_fields")
        .num_columns(2)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            ui.label(RichText::new(tr("labels.name_required")).strong());
            ui.text_edit_singleline(&mut state.draft.name);
            ui.end_row();

            ui.label(tr("labels.colour"));
            let mut color = color32(state.draft.color);
            if ui.color_edit_button_srgba(&mut color).changed() {
                state.draft.color = color_value(color);
            }
            ui.end_row();
        });
    if let Some(error) = &state.error {
        ui.label(
            RichText::new(error)
                .color(ui.visuals().error_fg_color)
                .small(),
        );
    }
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                !state.draft.name.trim().is_empty(),
                egui::Button::new(RichText::new(tr("common.save")).strong()),
            )
            .clicked()
        {
            *event = Some(LabelEvent::Save(Box::new(state.draft.to_draft())));
        }
        if let Some(id) = state.draft.id.clone()
            && ui.button(tr("common.delete")).clicked()
        {
            *event = Some(LabelEvent::Delete(id));
        }
    });

    if state.draft.id.is_none() {
        return;
    }
    ui.separator();
    ui.label(
        RichText::new(tr_args(
            "labels.members",
            &[("count", state.members.len().to_string())],
        ))
        .strong(),
    );
    if state.members.is_empty() {
        ui.label(RichText::new(tr("inspector.none")).weak().small());
    }
    for member in &state.members {
        ui.horizontal(|ui| {
            ui.label(RichText::new(&member.name).strong());
            if ui.small_button(tr("common.remove")).clicked() {
                *event = Some(LabelEvent::RemoveMember(member.person_id.clone()));
            }
        });
    }
    ui.separator();
    ui.label(RichText::new(tr("labels.add_person")).strong());
    ui.add(egui::TextEdit::singleline(&mut state.search).hint_text(tr("media.search_people_hint")));
    let needle = state.search.trim().to_lowercase();
    let choices: Vec<&Person> = people
        .iter()
        .filter(|person| {
            !state
                .members
                .iter()
                .any(|member| member.person_id == person.id)
        })
        .filter(|person| {
            needle.is_empty()
                || crate::gui::inspector::person_label(person, surname_first)
                    .to_lowercase()
                    .contains(&needle)
        })
        .take(12)
        .collect();
    egui::ScrollArea::vertical()
        .id_salt("label_people")
        .max_height(150.0)
        .show(ui, |ui| {
            if choices.is_empty() {
                ui.label(RichText::new(tr("common.no_matches")).weak().small());
            }
            for person in choices {
                ui.horizontal(|ui| {
                    ui.label(crate::gui::inspector::person_label(person, surname_first));
                    if ui.small_button(tr("common.add")).clicked() {
                        *event = Some(LabelEvent::AddMember(person.id.clone()));
                    }
                });
            }
        });
}

pub(crate) fn color32(value: u32) -> Color32 {
    Color32::from_rgb(
        ((value >> 16) & 0xff) as u8,
        ((value >> 8) & 0xff) as u8,
        (value & 0xff) as u8,
    )
}

pub(crate) fn color_value(color: Color32) -> u32 {
    ((color.r() as u32) << 16) | ((color.g() as u32) << 8) | color.b() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Person;
    use egui::{Context, RawInput};

    fn state() -> LabelsState {
        LabelsState {
            labels: vec![LabelSummary {
                id: "l1".to_string(),
                name: "Maternal".to_string(),
                color: 0xff3366,
                member_count: 1,
            }],
            selected: Some("l1".to_string()),
            draft: LabelEdit {
                id: Some("l1".to_string()),
                name: "Maternal".to_string(),
                color: 0xff3366,
            },
            members: vec![LabelMember {
                person_id: "p1".to_string(),
                name: "Ada King".to_string(),
            }],
            editing: true,
            ..LabelsState::default()
        }
    }

    #[test]
    fn label_view_renders_headless() {
        let ctx = Context::default();
        let mut state = state();
        let people = vec![
            Person::new("Ada", "King", "F"),
            Person::new("Charles", "Babbage", "M"),
        ];
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            show(ui, &mut state, &people, false);
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty(), "the label view paints");
    }
}

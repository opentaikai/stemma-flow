//! Global Notes category view: filter, sort and navigate every tree note.

use std::cmp::Ordering;

use egui::{RichText, Sense, Ui};
use egui_extras::{Column, TableBuilder};

use crate::db::notes::{NoteListRow, NoteOwner, NoteOwnerKind};
use crate::gui::drawer;
use crate::i18n::{tr, tr_args};

const ROW_HEIGHT: f32 = 24.0;

/// Columns the table can sort by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteSort {
    Kind,
    Owner,
    Note,
    Updated,
}

impl NoteSort {
    fn label(self) -> &'static str {
        match self {
            Self::Kind => "notes.column_type",
            Self::Owner => "notes.column_owner",
            Self::Note => "notes.column_note",
            Self::Updated => "notes.column_updated",
        }
    }
}

/// State owned by the Notes tab.
#[derive(Debug)]
pub struct NotesViewState {
    pub notes: Vec<NoteListRow>,
    pub filter: String,
    pub kind: Option<NoteOwnerKind>,
    pub show_private: bool,
    pub sort: Option<(NoteSort, bool)>,
    pub selected: Option<String>,
    pub loaded: bool,
    pub error: Option<String>,
}

impl Default for NotesViewState {
    fn default() -> Self {
        Self {
            notes: Vec::new(),
            filter: String::new(),
            kind: None,
            show_private: true,
            sort: Some((NoteSort::Updated, false)),
            selected: None,
            loaded: false,
            error: None,
        }
    }
}

/// Navigation or editing requested from the Notes table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotesViewEvent {
    OpenOwner {
        owner: NoteOwner,
        citation_source_id: Option<String>,
    },
    EditNote {
        owner: NoteOwner,
        note_id: String,
        owner_label: String,
    },
}

/// Computed widths for the fixed Notes table columns.
#[derive(Debug, Clone, Copy, PartialEq)]
struct NoteColumnWidths {
    kind: f32,
    owner: f32,
    updated: f32,
    actions: f32,
}

/// Sizes the non-remaining columns from the available table width so larger
/// fonts and narrower windows never clip the right-hand columns.
fn column_widths(available: f32) -> NoteColumnWidths {
    let usable = (available - 48.0).max(40.0);
    NoteColumnWidths {
        kind: usable * 0.12,
        owner: usable * 0.22,
        updated: usable * 0.17,
        actions: (usable * 0.11).clamp(50.0, 90.0).min(usable * 0.30),
    }
}

/// Draws the Notes tab.
pub fn show(ui: &mut Ui, state: &mut NotesViewState) -> Option<NotesViewEvent> {
    let mut event = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("common.filter"));
        ui.add(egui::TextEdit::singleline(&mut state.filter).hint_text(tr("notes.filter_hint")));
        if ui
            .add_enabled(
                !state.filter.is_empty(),
                egui::Button::new(tr("common.clear")),
            )
            .clicked()
        {
            state.filter.clear();
        }
        ui.label(tr("notes.type"));
        let selected = state
            .kind
            .map(|kind| tr(kind.label_key()))
            .unwrap_or_else(|| tr("notes.all_types"));
        egui::ComboBox::from_id_salt("notes_kind_filter")
            .selected_text(selected)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(state.kind.is_none(), tr("notes.all_types"))
                    .clicked()
                {
                    state.kind = None;
                }
                for kind in NoteOwnerKind::ALL {
                    let active = state.kind == Some(kind);
                    if ui.selectable_label(active, tr(kind.label_key())).clicked() {
                        state.kind = Some(kind);
                    }
                }
            });
        ui.checkbox(&mut state.show_private, tr("notes.show_private"));
    });

    let visible = visible_indices(state);
    if let Some(error) = &state.error {
        ui.label(RichText::new(error).color(ui.visuals().error_fg_color));
    }
    ui.label(
        RichText::new(tr_args(
            "notes.showing",
            &[
                ("visible", visible.len().to_string()),
                ("total", state.notes.len().to_string()),
            ],
        ))
        .weak(),
    );
    if state.notes.is_empty() {
        ui.label(RichText::new(tr("notes.empty")).weak());
        return event;
    }
    if visible.is_empty() {
        ui.label(RichText::new(tr("notes.no_matches")).weak());
        return event;
    }

    if let Some(selected) = &state.selected
        && !visible.iter().any(|&index| {
            state
                .notes
                .get(index)
                .is_some_and(|row| &row.id == selected)
        })
    {
        state.selected = None;
    }
    let selected_id = state.selected.clone();
    let available = ui.available_height();
    let grid_height = (available * 0.5).max(140.0).min(available.max(0.0));
    let mut new_selected = None;
    ui.allocate_ui(egui::vec2(ui.available_width(), grid_height), |ui| {
        let widths = column_widths(ui.available_width());
        let mut sort_clicked = None;
        drawer::scrollable_table(ui, "notes_table", 660.0, |ui| {
            TableBuilder::new(ui)
                .striped(true)
                .column(Column::initial(widths.kind).clip(true))
                .column(Column::initial(widths.owner).clip(true))
                .column(Column::remainder().clip(true))
                .column(Column::initial(widths.updated).clip(true))
                .column(Column::initial(widths.actions).clip(true))
                .header(22.0, |mut header| {
                    for column in [
                        NoteSort::Kind,
                        NoteSort::Owner,
                        NoteSort::Note,
                        NoteSort::Updated,
                    ] {
                        header.col(|ui| {
                            let strong = state.sort.map(|(active, _)| active) == Some(column);
                            let text = tr(column.label());
                            let label = egui::Label::new(if strong {
                                RichText::new(text).strong()
                            } else {
                                RichText::new(text)
                            })
                            .sense(Sense::click());
                            if ui.add(label).clicked() {
                                sort_clicked = Some(column);
                            }
                        });
                    }
                    header.col(|ui| {
                        ui.label(RichText::new(tr("notes.column_actions")).strong());
                    });
                })
                .body(|body| {
                    body.rows(ROW_HEIGHT, visible.len(), |mut row| {
                        let Some(&index) = visible.get(row.index()) else {
                            return;
                        };
                        let Some(record) = state.notes.get(index) else {
                            return;
                        };
                        row.set_selected(selected_id.as_deref() == Some(record.id.as_str()));
                        row.col(|ui| {
                            let response = ui.add(
                                egui::Label::new(tr(record.owner.kind().label_key()))
                                    .sense(Sense::click()),
                            );
                            if response.clicked() {
                                new_selected = Some(record.id.clone());
                            }
                        });
                        row.col(|ui| {
                            ui.horizontal(|ui| {
                                let label = owner_display(record);
                                if ui.link(label).clicked() {
                                    event = Some(NotesViewEvent::OpenOwner {
                                        owner: record.owner.clone(),
                                        citation_source_id: record.citation_source_id.clone(),
                                    });
                                }
                                if record.private {
                                    ui.label(RichText::new(tr("notes.private")).weak().small());
                                }
                                if !record.owner_detail.trim().is_empty() {
                                    ui.label(RichText::new(&record.owner_detail).weak().small());
                                }
                            });
                        });
                        row.col(|ui| {
                            let first = record.body.lines().next().unwrap_or_default();
                            let response =
                                ui.add(egui::Label::new(first).truncate().sense(Sense::click()));
                            if response.clicked() {
                                new_selected = Some(record.id.clone());
                            }
                            if record.body.contains('\n') || record.body.chars().count() > 60 {
                                response.on_hover_text(&record.body);
                            }
                        });
                        row.col(|ui| {
                            let updated = if record.updated_at.trim().is_empty() {
                                "\u{2014}"
                            } else {
                                record.updated_at.as_str()
                            };
                            let response = ui.add(
                                egui::Label::new(RichText::new(updated).weak())
                                    .sense(Sense::click()),
                            );
                            if response.clicked() {
                                new_selected = Some(record.id.clone());
                            }
                        });
                        row.col(|ui| {
                            if ui.small_button(tr("common.edit")).clicked() {
                                event = Some(NotesViewEvent::EditNote {
                                    owner: record.owner.clone(),
                                    note_id: record.id.clone(),
                                    owner_label: owner_display(record).to_string(),
                                });
                            }
                        });
                    });
                });
        });
        if let Some(column) = sort_clicked {
            toggle_sort(state, column);
        }
    });
    if let Some(id) = new_selected {
        state.selected = Some(id);
    }
    ui.separator();
    let detail_height = ui.available_height().max(0.0);
    ui.allocate_ui(egui::vec2(ui.available_width(), detail_height), |ui| {
        note_detail(ui, state, &mut event);
    });
    let remaining = ui.available_height();
    if remaining > 0.1 {
        ui.allocate_space(egui::vec2(ui.available_width(), remaining));
    }
    event
}

fn note_detail(ui: &mut Ui, state: &NotesViewState, event: &mut Option<NotesViewEvent>) {
    let Some(selected) = state.selected.as_deref() else {
        ui.label(RichText::new(tr("notes.select_prompt")).weak());
        return;
    };
    let Some(record) = state.notes.iter().find(|note| note.id == selected) else {
        ui.label(RichText::new(tr("notes.select_prompt")).weak());
        return;
    };
    egui::ScrollArea::vertical()
        .id_salt("note_detail")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(tr(record.owner.kind().label_key())).strong());
                let label = owner_display(record);
                if ui.link(label).clicked() {
                    *event = Some(NotesViewEvent::OpenOwner {
                        owner: record.owner.clone(),
                        citation_source_id: record.citation_source_id.clone(),
                    });
                }
                if record.private {
                    ui.label(RichText::new(tr("notes.private")).weak().small());
                }
                if !record.owner_detail.trim().is_empty() {
                    ui.label(RichText::new(&record.owner_detail).weak().small());
                }
            });
            let updated = if record.updated_at.trim().is_empty() {
                "\u{2014}"
            } else {
                record.updated_at.as_str()
            };
            ui.label(RichText::new(format!("{}: {updated}", tr("notes.column_updated"))).weak());
            ui.separator();
            ui.add(egui::Label::new(RichText::new(&record.body)).wrap());
            ui.add_space(4.0);
            if ui.button(tr("common.edit")).clicked() {
                *event = Some(NotesViewEvent::EditNote {
                    owner: record.owner.clone(),
                    note_id: record.id.clone(),
                    owner_label: owner_display(record).to_string(),
                });
            }
        });
}
fn owner_display(record: &NoteListRow) -> &str {
    let label = record.owner_label.trim();
    if label.is_empty() {
        tr("notes.unknown_owner")
    } else {
        label
    }
}

fn visible_indices(state: &NotesViewState) -> Vec<usize> {
    let needle = state.filter.trim().to_lowercase();
    let mut indices: Vec<usize> = state
        .notes
        .iter()
        .enumerate()
        .filter(|(_, record)| {
            if record.private && !state.show_private {
                return false;
            }
            if let Some(kind) = state.kind
                && record.owner.kind() != kind
            {
                return false;
            }
            if needle.is_empty() {
                return true;
            }
            let haystack = format!(
                "{} {} {} {}",
                tr(record.owner.kind().label_key()),
                record.owner_label,
                record.owner_detail,
                record.body
            )
            .to_lowercase();
            haystack.contains(&needle)
        })
        .map(|(index, _)| index)
        .collect();
    if let Some((column, ascending)) = state.sort {
        indices.sort_by(|&left, &right| {
            let (Some(left), Some(right)) = (state.notes.get(left), state.notes.get(right)) else {
                return Ordering::Equal;
            };
            let order = match column {
                NoteSort::Kind => tr(left.owner.kind().label_key())
                    .to_lowercase()
                    .cmp(&tr(right.owner.kind().label_key()).to_lowercase())
                    .then_with(|| text_cmp(&left.owner_label, &right.owner_label)),
                NoteSort::Owner => {
                    text_cmp(&left.owner_label, &right.owner_label).then_with(|| {
                        tr(left.owner.kind().label_key())
                            .to_lowercase()
                            .cmp(&tr(right.owner.kind().label_key()).to_lowercase())
                    })
                }
                NoteSort::Note => text_cmp(&left.body, &right.body),
                NoteSort::Updated => left.updated_at.cmp(&right.updated_at),
            };
            if ascending { order } else { order.reverse() }
        });
    }
    indices
}

fn text_cmp(left: &str, right: &str) -> Ordering {
    left.to_lowercase().cmp(&right.to_lowercase())
}

fn toggle_sort(state: &mut NotesViewState, column: NoteSort) {
    state.sort = match state.sort {
        Some((active, ascending)) if active == column => Some((active, !ascending)),
        _ => Some((column, true)),
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, RawInput};

    fn row(
        id: &str,
        owner: NoteOwner,
        label: &str,
        body: &str,
        private: bool,
        updated_at: &str,
    ) -> NoteListRow {
        NoteListRow {
            id: id.to_string(),
            body: body.to_string(),
            owner,
            owner_label: label.to_string(),
            owner_detail: String::new(),
            citation_source_id: None,
            private,
            created_at: String::new(),
            updated_at: updated_at.to_string(),
        }
    }

    fn state() -> NotesViewState {
        NotesViewState {
            notes: vec![
                row(
                    "n1",
                    NoteOwner::Person("p1".to_string()),
                    "Ada King",
                    "Correspondent",
                    false,
                    "2026-01-02 10:00:00",
                ),
                row(
                    "n2",
                    NoteOwner::Place("pl1".to_string()),
                    "London",
                    "Parish register",
                    true,
                    "2026-01-03 10:00:00",
                ),
            ],
            ..NotesViewState::default()
        }
    }

    #[test]
    fn filters_by_text_kind_and_privacy() {
        let mut state = state();
        assert_eq!(visible_indices(&state), vec![1, 0]);
        state.filter = "parish".to_string();
        assert_eq!(visible_indices(&state), vec![1]);
        state.filter.clear();
        state.kind = Some(NoteOwnerKind::Person);
        assert_eq!(visible_indices(&state), vec![0]);
        state.kind = None;
        state.show_private = false;
        assert_eq!(visible_indices(&state), vec![0]);
    }

    #[test]
    fn sorts_by_updated_and_owner() {
        let mut state = state();
        state.sort = Some((NoteSort::Updated, true));
        assert_eq!(visible_indices(&state), vec![0, 1]);
        state.sort = Some((NoteSort::Owner, true));
        assert_eq!(visible_indices(&state), vec![0, 1]);
    }

    #[test]
    fn tab_renders_headless() {
        let ctx = Context::default();
        let mut state = state();
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            assert!(show(ui, &mut state).is_none());
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }

    #[test]
    fn selected_note_renders_full_text_detail_headless() {
        let ctx = Context::default();
        let mut state = state();
        state.notes[0].body = "First line\nSecond line".to_string();
        state.selected = Some("n1".to_string());
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            assert!(show(ui, &mut state).is_none());
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
        assert_eq!(state.selected.as_deref(), Some("n1"));
    }

    #[test]
    fn clears_selection_hidden_by_filter() {
        let ctx = Context::default();
        let mut state = state();
        state.selected = Some("n2".to_string());
        state.filter = "correspondent".to_string();
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            assert!(show(ui, &mut state).is_none());
        });
        output.textures_delta.clear();
        assert_eq!(state.selected, None);
    }

    #[test]
    fn column_widths_leave_room_for_note_and_fit_available_width() {
        for available in [320.0, 520.0, 900.0, 1400.0] {
            let widths = column_widths(available);
            let fixed = widths.kind + widths.owner + widths.updated + widths.actions;
            assert!(
                fixed + 48.0 < available,
                "fixed widths overflow at {available}"
            );
            assert!(widths.actions >= 30.0, "edit action stays visible");
        }
    }
}

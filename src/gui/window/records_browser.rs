//! Paged global record lists for large trees.

use egui::{Key, Layout, RichText, Sense, Ui};
use egui_extras::{Column, TableBuilder};

use crate::db::records::{RecordCursor, RecordKind, RecordRow};
use crate::i18n::{tr, tr_args};

const PAGE_SIZE: usize = 100;
const ROW_HEIGHT: f32 = 24.0;

/// What the records view asks the shell to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum RecordsAction {
    BackToOverview,
    Cancel,
}

/// Cursor and result state for one global record list.
pub(in crate::gui) struct RecordsState {
    pub kind: RecordKind,
    pub filter: String,
    pub submitted_filter: String,
    pub page: usize,
    pub cursors: Vec<Option<RecordCursor>>,
    pub rows: Vec<RecordRow>,
    pub total: usize,
    pub next: Option<RecordCursor>,
    pub dirty: bool,
    pub loading: bool,
    pub token: Option<u64>,
    pub error: Option<String>,
    pub selected: Option<String>,
}

impl Default for RecordsState {
    fn default() -> Self {
        Self {
            kind: RecordKind::Event,
            filter: String::new(),
            submitted_filter: String::new(),
            page: 0,
            cursors: vec![None],
            rows: Vec::new(),
            total: 0,
            next: None,
            dirty: true,
            loading: false,
            token: None,
            error: None,
            selected: None,
        }
    }
}

impl RecordsState {
    fn reset_to_first_page(&mut self) {
        self.page = 0;
        self.cursors.clear();
        self.cursors.push(None);
        self.next = None;
        self.dirty = true;
    }

    fn next_page(&mut self) {
        let Some(cursor) = self.next else {
            return;
        };
        self.page += 1;
        if self.cursors.len() <= self.page {
            self.cursors.push(Some(cursor));
        } else {
            self.cursors[self.page] = Some(cursor);
        }
        self.dirty = true;
    }

    fn previous_page(&mut self) {
        if self.page == 0 {
            return;
        }
        let old_page = self.page;
        self.page -= 1;
        self.next = self.cursors.get(old_page).copied().flatten();
        self.cursors.truncate(self.page + 1);
        self.dirty = true;
    }
}

fn range_text(state: &RecordsState) -> String {
    if state.total == 0 || state.rows.is_empty() {
        return tr_args(
            "records.showing_empty",
            &[("total", state.total.to_string())],
        );
    }
    let start = state.page * PAGE_SIZE + 1;
    let end = start + state.rows.len() - 1;
    tr_args(
        "records.showing",
        &[
            ("start", start.to_string()),
            ("end", end.to_string()),
            ("total", state.total.to_string()),
        ],
    )
}

/// Draws the records list and returns the requested action, if any.
pub(super) fn show(ui: &mut Ui, state: &mut RecordsState) -> Option<RecordsAction> {
    let mut action = None;
    ui.horizontal(|ui| {
        if ui.button(tr("paged_people.back")).clicked() {
            action = Some(RecordsAction::BackToOverview);
        }
        ui.heading(tr("records.title"));
        let mut kind = state.kind;
        egui::ComboBox::from_id_salt("records_kind")
            .selected_text(tr(kind.label_key()))
            .show_ui(ui, |ui| {
                for option in RecordKind::ALL {
                    ui.selectable_value(&mut kind, option, tr(option.label_key()));
                }
            });
        if kind != state.kind {
            state.kind = kind;
            state.reset_to_first_page();
        }
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            if state.loading {
                ui.spinner();
                if ui.button(tr("common.cancel")).clicked() {
                    action = Some(RecordsAction::Cancel);
                }
            }
            if ui
                .add_enabled(
                    state.next.is_some() && !state.loading,
                    egui::Button::new(tr("paged_people.next")),
                )
                .clicked()
            {
                state.next_page();
            }
            if ui
                .add_enabled(
                    state.page > 0 && !state.loading,
                    egui::Button::new(tr("paged_people.previous")),
                )
                .clicked()
            {
                state.previous_page();
            }
            ui.label(RichText::new(range_text(state)).weak().small());
        });
    });

    ui.horizontal(|ui| {
        ui.label(tr("common.filter"));
        let response = ui.add(
            egui::TextEdit::singleline(&mut state.filter).hint_text(tr("records.filter_hint")),
        );
        let enter = response.has_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        if ui.button(tr("common.search")).clicked() || enter {
            state.submitted_filter = state.filter.trim().to_string();
            state.reset_to_first_page();
        }
        if ui
            .add_enabled(
                !state.filter.is_empty(),
                egui::Button::new(tr("common.clear")),
            )
            .clicked()
        {
            state.filter.clear();
            state.submitted_filter.clear();
            state.reset_to_first_page();
        }
    });

    if let Some(error) = &state.error {
        ui.label(RichText::new(error).color(ui.visuals().error_fg_color));
    }
    if state.rows.is_empty() {
        if state.loading {
            ui.spinner();
            ui.label(RichText::new(tr("records.loading")).weak().size(13.0));
        } else {
            ui.label(RichText::new(tr("records.empty")).weak().size(13.0));
        }
        return action;
    }

    let selected = state.selected.clone();
    let mut clicked = None;
    let rows = std::mem::take(&mut state.rows);
    let selectable_labels = ui.style().interaction.selectable_labels;
    ui.style_mut().interaction.selectable_labels = false;
    let mut builder = TableBuilder::new(ui)
        .striped(true)
        .resizable(true)
        .sense(Sense::click());
    for width in [260.0, 240.0, 300.0] {
        builder = builder.column(Column::initial(width).at_least(100.0));
    }
    builder
        .header(22.0, |mut header| {
            header.col(|ui| {
                ui.label(RichText::new(tr("records.column_record")).strong());
            });
            header.col(|ui| {
                ui.label(RichText::new(tr("records.column_details")).strong());
            });
            header.col(|ui| {
                ui.label(RichText::new(tr("records.column_more")).strong());
            });
        })
        .body(|body| {
            body.rows(ROW_HEIGHT, rows.len(), |mut row| {
                let index = row.index();
                let Some(record) = rows.get(index) else {
                    return;
                };
                row.set_selected(selected.as_deref() == Some(record.id.as_str()));
                row.col(|ui| {
                    ui.label(&record.title);
                });
                row.col(|ui| {
                    ui.label(&record.subtitle);
                });
                row.col(|ui| {
                    ui.label(&record.detail);
                });
                if row.response().clicked() {
                    clicked = Some(record.id.clone());
                }
            });
        });
    ui.style_mut().interaction.selectable_labels = selectable_labels;
    state.rows = rows;
    if let Some(id) = clicked {
        state.selected = Some(id);
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, RawInput};

    #[test]
    fn records_view_renders_without_rows() {
        let ctx = Context::default();
        let mut state = RecordsState::default();
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            let action = show(ui, &mut state);
            assert!(action.is_none());
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty(), "the records view paints");
    }
}

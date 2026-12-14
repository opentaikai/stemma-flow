//! SQL-backed, keyset-paginated People table for large trees.

use egui::{Key, Layout, RichText, Sense, Ui};
use egui_extras::{Column, TableBuilder};

use crate::db::people_page::{PeopleCursor, PeopleSort};
use crate::gui::watchlist::{self, PersonRow};
use crate::i18n::{tr, tr_args};

/// Rows fetched per page.
pub(super) const PAGE_SIZE: usize = 100;
const ROW_HEIGHT: f32 = 24.0;

/// What the paged view asks the shell to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum PagedPeopleAction {
    OpenPerson(String),
    BackToOverview,
    Cancel,
}

/// Cursor and result state for one paged People view.
pub(in crate::gui) struct PagedPeopleState {
    pub query: String,
    pub submitted_query: String,
    pub sort: PeopleSort,
    pub ascending: bool,
    pub page: usize,
    /// `cursors[page]` is the keyset cursor that starts that page.
    pub cursors: Vec<Option<PeopleCursor>>,
    pub rows: Vec<PersonRow>,
    pub total: usize,
    pub next: Option<PeopleCursor>,
    pub dirty: bool,
    pub loading: bool,
    pub token: Option<u64>,
    pub error: Option<String>,
    pub selected: Option<String>,
}

impl Default for PagedPeopleState {
    fn default() -> Self {
        Self {
            query: String::new(),
            submitted_query: String::new(),
            sort: PeopleSort::Surname,
            ascending: true,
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

impl PagedPeopleState {
    fn reset_to_first_page(&mut self) {
        self.page = 0;
        self.cursors.clear();
        self.cursors.push(None);
        self.next = None;
        self.dirty = true;
    }

    fn next_page(&mut self) {
        let Some(cursor) = self.next.clone() else {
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
        self.next = self.cursors.get(old_page).cloned().flatten();
        self.cursors.truncate(self.page + 1);
        self.dirty = true;
    }
}

fn sort_header(ui: &mut Ui, state: &mut PagedPeopleState, sort: PeopleSort, label: &str) {
    let active = state.sort == sort;
    let arrow = if active {
        if state.ascending {
            crate::gui::symbols::SORT_ASC
        } else {
            crate::gui::symbols::SORT_DESC
        }
    } else {
        ""
    };
    let text = format!("{label}{arrow}");
    let label = egui::Label::new(if active {
        RichText::new(text).strong()
    } else {
        RichText::new(text)
    })
    .sense(Sense::click());
    if ui.add(label).clicked() {
        if active {
            state.ascending = !state.ascending;
        } else {
            state.sort = sort;
            state.ascending = true;
        }
        state.reset_to_first_page();
    }
}

fn plain_header(ui: &mut Ui, label: &str) {
    ui.label(RichText::new(label).strong());
}

fn range_text(state: &PagedPeopleState) -> String {
    if state.total == 0 || state.rows.is_empty() {
        return tr_args(
            "paged_people.showing_empty",
            &[("total", state.total.to_string())],
        );
    }
    let start = state.page * PAGE_SIZE + 1;
    let end = start + state.rows.len() - 1;
    tr_args(
        "paged_people.showing",
        &[
            ("start", start.to_string()),
            ("end", end.to_string()),
            ("total", state.total.to_string()),
        ],
    )
}

/// Draws the paged People table and returns the requested action, if any.
pub(super) fn show(ui: &mut Ui, state: &mut PagedPeopleState) -> Option<PagedPeopleAction> {
    let mut action = None;
    ui.horizontal(|ui| {
        if ui.button(tr("paged_people.back")).clicked() {
            action = Some(PagedPeopleAction::BackToOverview);
        }
        ui.heading(tr("paged_people.title"));
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            if state.loading {
                ui.spinner();
                if ui.button(tr("common.cancel")).clicked() {
                    action = Some(PagedPeopleAction::Cancel);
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
            egui::TextEdit::singleline(&mut state.query).hint_text(tr("paged_people.filter_hint")),
        );
        let enter = response.has_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        if ui.button(tr("common.search")).clicked() || enter {
            state.submitted_query = state.query.trim().to_string();
            state.reset_to_first_page();
        }
        if ui
            .add_enabled(
                !state.query.is_empty(),
                egui::Button::new(tr("common.clear")),
            )
            .clicked()
        {
            state.query.clear();
            state.submitted_query.clear();
            state.reset_to_first_page();
        }
    });

    if let Some(error) = &state.error {
        ui.label(RichText::new(error).color(ui.visuals().error_fg_color));
    }
    if state.rows.is_empty() {
        if state.loading {
            ui.spinner();
            ui.label(RichText::new(tr("paged_people.loading")).weak().size(13.0));
        } else {
            ui.label(RichText::new(tr("paged_people.empty")).weak().size(13.0));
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
    for width in [260.0, 90.0, 160.0, 160.0, 160.0] {
        builder = builder.column(Column::initial(width).at_least(70.0));
    }
    builder
        .header(22.0, |mut header| {
            header.col(|ui| sort_header(ui, state, PeopleSort::Surname, tr("common.name")));
            header.col(|ui| sort_header(ui, state, PeopleSort::Gender, tr("people.column_gender")));
            header.col(|ui| plain_header(ui, tr("people.column_birth_date")));
            header.col(|ui| plain_header(ui, tr("people.column_death_date")));
            header.col(|ui| {
                sort_header(
                    ui,
                    state,
                    PeopleSort::UpdatedAt,
                    tr("people.column_updated"),
                )
            });
        })
        .body(|body| {
            body.rows(ROW_HEIGHT, rows.len(), |mut row| {
                let index = row.index();
                let Some(person) = rows.get(index) else {
                    return;
                };
                row.set_selected(selected.as_deref() == Some(person.id.as_str()));
                row.col(|ui| {
                    ui.label(&person.display_name);
                });
                row.col(|ui| {
                    ui.label(watchlist::display_gender(&person.gender));
                });
                row.col(|ui| {
                    ui.label(person.birth.as_deref().unwrap_or_default());
                });
                row.col(|ui| {
                    ui.label(person.death.as_deref().unwrap_or_default());
                });
                row.col(|ui| {
                    ui.label(&person.updated_at);
                });
                if row.response().clicked() {
                    clicked = Some(person.id.clone());
                }
            });
        });
    ui.style_mut().interaction.selectable_labels = selectable_labels;
    state.rows = rows;

    if let Some(person_id) = clicked {
        state.selected = Some(person_id.clone());
        action = Some(PagedPeopleAction::OpenPerson(person_id));
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, RawInput};

    #[test]
    fn paged_view_renders_without_rows() {
        let ctx = Context::default();
        let mut state = PagedPeopleState::default();
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            let action = show(ui, &mut state);
            assert!(action.is_none());
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty(), "the paged view paints");
    }

    #[test]
    fn page_navigation_tracks_cursors_and_stops_at_the_first_page() {
        let first = PeopleCursor {
            keys: vec!["Jane".to_string(), "Doe".to_string()],
            id: "p2".to_string(),
        };
        let second = PeopleCursor {
            keys: vec!["John".to_string(), "Doe".to_string()],
            id: "p3".to_string(),
        };
        let mut state = PagedPeopleState {
            next: Some(first.clone()),
            ..PagedPeopleState::default()
        };
        state.next_page();
        assert_eq!(state.page, 1);
        assert_eq!(state.cursors.len(), 2);
        state.next = Some(second.clone());
        state.next_page();
        assert_eq!(state.page, 2);
        assert_eq!(state.cursors.len(), 3);

        state.previous_page();
        assert_eq!(state.page, 1);
        assert_eq!(
            state.next,
            Some(second),
            "going back restores the page cursor"
        );
        state.previous_page();
        assert_eq!(state.page, 0);
        assert_eq!(
            state.next,
            Some(first),
            "going back restores the first cursor"
        );
        assert_eq!(state.cursors.len(), 1);

        state.next = None;
        state.next_page();
        assert_eq!(state.page, 0, "no cursor means no next page");
        state.previous_page();
        assert_eq!(state.page, 0, "the first page is the lower bound");
    }
}

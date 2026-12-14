//! Search-first landing view for trees that are too large to load fully.

use egui::{Key, RichText, ScrollArea, Ui};

use crate::db::find::{FindKind, FindPhase, FindResults, FindTarget};
use crate::db::people::PersonDetails;
use crate::i18n::{tr, tr_args};
use crate::model::tree_scale::TreeScale;

use super::focused_graph::FocusedGraphState;
use super::paged_people::PagedPeopleState;
use super::records_browser::RecordsState;

/// Which large-tree view is active.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::gui) enum LargeTreeView {
    Overview,
    People,
    Records,
    Graph,
}

/// What the landing view asks the shell to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum LargeTreeAction {
    Search,
    CancelSearch,
    BrowsePeople,
    BrowseRecords,
    OpenPerson(String),
    OpenGraph(String),
}

/// A person loaded on demand for the read-only preview.
#[derive(Debug, Clone)]
pub(in crate::gui) struct LargeTreePreview {
    pub person_id: String,
    pub name: String,
    pub details: PersonDetails,
}

/// Persistent state for the large-tree landing view.
pub(in crate::gui) struct LargeTreeState {
    pub view: LargeTreeView,
    pub scale: TreeScale,
    pub root_person_id: Option<String>,
    pub bookmarks: Vec<crate::db::bookmarks::BookmarkPerson>,
    pub query: String,
    pub submitted_query: String,
    pub results: FindResults,
    pub searched: bool,
    pub search_token: Option<u64>,
    pub search_phase: Option<FindPhase>,
    pub search_progress: Option<(usize, usize)>,
    pub error: Option<String>,
    pub preview: Option<LargeTreePreview>,
    pub people: PagedPeopleState,
    pub records: RecordsState,
    pub graph: Option<FocusedGraphState>,
}

impl LargeTreeState {
    pub(super) fn new(scale: TreeScale, root_person_id: Option<String>) -> Self {
        Self {
            view: LargeTreeView::Overview,
            scale,
            root_person_id,
            bookmarks: Vec::new(),
            query: String::new(),
            submitted_query: String::new(),
            results: FindResults::default(),
            searched: false,
            search_token: None,
            search_phase: None,
            search_progress: None,
            error: None,
            preview: None,
            people: PagedPeopleState::default(),
            records: RecordsState::default(),
            graph: None,
        }
    }
}

/// Draws the landing view and returns the requested action, if any.
pub(super) fn show(ui: &mut Ui, state: &mut LargeTreeState) -> Option<LargeTreeAction> {
    let mut action = None;

    egui::Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .stroke(egui::Stroke::new(1.0, ui.visuals().warn_fg_color))
        .corner_radius(4)
        .inner_margin(8)
        .show(ui, |ui| {
            ui.label(
                RichText::new(tr("large_tree.banner"))
                    .strong()
                    .color(ui.visuals().warn_fg_color),
            );
        });

    ui.add_space(8.0);
    ui.heading(tr("large_tree.title"));
    ui.label(tr_args(
        "large_tree.summary",
        &[
            ("people", state.scale.people.to_string()),
            ("families", state.scale.families.to_string()),
            ("events", state.scale.events.to_string()),
        ],
    ));
    ui.add_space(4.0);
    ui.label(RichText::new(tr("large_tree.explanation")).weak());

    ui.add_space(12.0);
    ui.horizontal(|ui| {
        if let Some(root) = state.root_person_id.clone()
            && ui.button(tr("large_tree.open_root")).clicked()
        {
            action = Some(LargeTreeAction::OpenPerson(root));
        }
        if ui.button(tr("large_tree.browse_people")).clicked() {
            action = Some(LargeTreeAction::BrowsePeople);
        }
        if ui.button(tr("large_tree.browse_records")).clicked() {
            action = Some(LargeTreeAction::BrowseRecords);
        }
    });

    if !state.bookmarks.is_empty() {
        ui.add_space(6.0);
        ui.label(RichText::new(tr("large_tree.bookmarks")).strong());
        for bookmark in &state.bookmarks {
            if ui
                .selectable_label(false, RichText::new(&bookmark.name).strong())
                .clicked()
            {
                action = Some(LargeTreeAction::OpenPerson(bookmark.person_id.clone()));
            }
        }
    }

    ui.separator();
    ui.horizontal(|ui| {
        let button_width = 90.0;
        let field_width = (ui.available_width() - button_width).max(160.0);
        let response = ui.add_sized(
            [field_width, ui.spacing().interact_size.y],
            egui::TextEdit::singleline(&mut state.query).hint_text(tr("large_tree.search_hint")),
        );
        let enter = response.has_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        let searching = state.search_token.is_some();
        if ui
            .add_enabled(!searching, egui::Button::new(tr("common.search")))
            .clicked()
            || (enter && !searching)
        {
            action = Some(LargeTreeAction::Search);
        }
        if searching {
            ui.spinner();
            if let Some(phase) = state.search_phase {
                ui.label(
                    RichText::new(crate::i18n::tr_args(
                        "large_tree.searching",
                        &[("kind", tr(phase.label_key()).to_string())],
                    ))
                    .weak()
                    .small(),
                );
            }
            if ui.button(tr("common.cancel")).clicked() {
                action = Some(LargeTreeAction::CancelSearch);
            }
        } else if ui
            .add_enabled(
                !state.query.is_empty(),
                egui::Button::new(tr("common.clear")),
            )
            .clicked()
        {
            state.query.clear();
            action = Some(LargeTreeAction::Search);
        }
    });

    if let Some(error) = &state.error {
        ui.label(RichText::new(error).color(ui.visuals().error_fg_color));
    }
    if let Some((done, total)) = state.search_progress
        && total > 0
    {
        ui.add(
            egui::ProgressBar::new(done as f32 / total as f32)
                .desired_width(220.0)
                .show_percentage(),
        );
    }
    if state.searched {
        ui.add_space(6.0);
        ui.label(RichText::new(tr("large_tree.people_only")).weak().small());
        let mut has_hits = false;
        ScrollArea::vertical()
            .id_salt("large_tree_results")
            .max_height(220.0)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for group in state
                    .results
                    .groups
                    .iter()
                    .filter(|group| group.kind == FindKind::Person)
                {
                    for hit in &group.hits {
                        has_hits = true;
                        if ui
                            .selectable_label(false, RichText::new(&hit.title).strong())
                            .clicked()
                            && let FindTarget::Person(person_id) = &hit.target
                        {
                            action = Some(LargeTreeAction::OpenPerson(person_id.clone()));
                        }
                        if !hit.context.is_empty() {
                            ui.horizontal(|ui| {
                                ui.add_space(8.0);
                                ui.label(RichText::new(&hit.context).weak().small());
                            });
                        }
                    }
                    if group.truncated {
                        ui.label(RichText::new(tr("find.truncated")).weak().small());
                    }
                }
            });
        if !has_hits {
            ui.label(
                RichText::new(tr_args(
                    "large_tree.no_person_matches",
                    &[("query", state.submitted_query.clone())],
                ))
                .weak(),
            );
        }
    }

    if let Some(preview) = &state.preview {
        ui.add_space(8.0);
        ui.separator();
        ui.heading(preview.name.as_str());
        ui.label(format!(
            "{}: {}",
            tr("people.column_gender"),
            crate::gui::watchlist::display_gender(&preview.details.gender)
        ));
        if let Some(date) = preview.details.birth_date.as_deref() {
            ui.label(format!("{}: {}", tr("people.column_birth_date"), date));
        }
        if let Some(place) = preview.details.birth_place.as_deref() {
            ui.label(format!("{}: {}", tr("people.column_birth_place"), place));
        }
        if let Some(date) = preview.details.death_date.as_deref() {
            ui.label(format!("{}: {}", tr("people.column_death_date"), date));
        }
        if let Some(place) = preview.details.death_place.as_deref() {
            ui.label(format!("{}: {}", tr("people.column_death_place"), place));
        }
        ui.label(RichText::new(tr("large_tree.preview_hint")).weak().small());
        if ui.button(tr("large_tree.open_graph")).clicked() {
            action = Some(LargeTreeAction::OpenGraph(preview.person_id.clone()));
        }
    }

    action
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, RawInput};

    fn state() -> LargeTreeState {
        LargeTreeState::new(
            TreeScale {
                people: 1_400_000,
                families: 524_284,
                events: 2_460_606,
            },
            None,
        )
    }

    #[test]
    fn landing_view_renders_without_a_loaded_tree() {
        let ctx = Context::default();
        let mut state = state();
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            let action = show(ui, &mut state);
            assert!(action.is_none(), "idle rendering requests no action");
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty(), "the landing view paints");
    }
}

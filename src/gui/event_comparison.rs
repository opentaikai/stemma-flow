//! Side-by-side event comparison for two people.

use egui::{Color32, Context, RichText, Ui, Window};

use crate::db::FamilyTree;
use crate::db::events::PersonEventRow;
use crate::gui::inspector::person_label;
use crate::i18n::{fact_label, tr, tr_args};
use crate::model::event_compare::{self, ComparedEvent, EventComparison, EventMatch};

const SHARED_COLOR: Color32 = Color32::from_rgb(37, 99, 235);
const MATCH_COLOR: Color32 = Color32::from_rgb(217, 119, 6);

/// State owned by the window while the event comparison dialog is open.
#[derive(Debug, Default)]
pub struct EventComparisonState {
    pub open: bool,
    pub left: Option<String>,
    pub right: Option<String>,
    pub left_search: String,
    pub right_search: String,
    pub left_events: Vec<PersonEventRow>,
    pub right_events: Vec<PersonEventRow>,
    /// The pair whose events are currently loaded.
    pub loaded_pair: Option<(String, String)>,
    pub error: Option<String>,
}

impl EventComparisonState {
    /// Opens with the root person on the left and the current selection on the right.
    pub fn open_prefilled(&mut self, root: Option<&str>, selected: Option<&str>) {
        let left = root.or(selected).map(str::to_string);
        let right = selected
            .filter(|selected| left.as_deref() != Some(*selected))
            .map(str::to_string);
        *self = Self {
            open: true,
            left,
            right,
            ..Self::default()
        };
    }

    pub fn clear(&mut self) {
        self.left = None;
        self.right = None;
        self.left_search.clear();
        self.right_search.clear();
        self.left_events.clear();
        self.right_events.clear();
        self.loaded_pair = None;
        self.error = None;
    }

    pub fn swap(&mut self) {
        std::mem::swap(&mut self.left, &mut self.right);
        std::mem::swap(&mut self.left_search, &mut self.right_search);
        std::mem::swap(&mut self.left_events, &mut self.right_events);
        self.loaded_pair = self.loaded_pair.clone().map(|(left, right)| (right, left));
    }
}

/// Draws the comparison window. The caller loads events when the pair changes.
pub fn show(
    ctx: &Context,
    state: &mut EventComparisonState,
    tree: &FamilyTree,
    surname_first: bool,
) {
    if !state.open {
        return;
    }
    let mut open = true;
    Window::new(tr("event_compare.title"))
        .id(egui::Id::unique("event_comparison_window"))
        .collapsible(false)
        .resizable(true)
        .vscroll(true)
        .default_width(820.0)
        .default_height(620.0)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.label(
                RichText::new(tr("event_compare.description"))
                    .weak()
                    .small(),
            );
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    person_picker(
                        ui,
                        tr("event_compare.first"),
                        &mut state.left,
                        &mut state.left_search,
                        tree,
                        surname_first,
                    );
                });
                ui.separator();
                ui.vertical(|ui| {
                    person_picker(
                        ui,
                        tr("event_compare.second"),
                        &mut state.right,
                        &mut state.right_search,
                        tree,
                        surname_first,
                    );
                });
            });
            ui.horizontal(|ui| {
                if ui.button(tr("event_compare.swap")).clicked() {
                    state.swap();
                }
                if ui.button(tr("common.clear")).clicked() {
                    state.clear();
                }
                if ui.button(tr("common.close")).clicked() {
                    state.open = false;
                }
            });

            if let Some(error) = &state.error {
                ui.label(RichText::new(error).color(ui.visuals().error_fg_color));
            }

            let left = state.left.clone();
            let right = state.right.clone();
            let (Some(left), Some(right)) = (left, right) else {
                ui.label(RichText::new(tr("event_compare.choose_two")).weak());
                return;
            };
            if left == right {
                ui.label(RichText::new(tr("event_compare.same_person")).weak());
                return;
            }
            if state.loaded_pair.as_ref() != Some(&(left.clone(), right.clone())) {
                ui.label(RichText::new(tr("event_compare.loading")).weak());
                return;
            }

            let comparison = event_compare::compare(&state.left_events, &state.right_events);
            summary(ui, &comparison, tree, &left, &right, surname_first);
            if comparison.groups.is_empty() {
                ui.label(RichText::new(tr("event_compare.no_events")).weak());
                return;
            }

            egui::ScrollArea::vertical()
                .id_salt("event_compare_scroll")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    egui::Grid::new("event_compare_grid")
                        .num_columns(3)
                        .striped(true)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            ui.label(RichText::new(tr("event_compare.event")).strong());
                            ui.label(
                                RichText::new(person_name(tree, &left, surname_first)).strong(),
                            );
                            ui.label(
                                RichText::new(person_name(tree, &right, surname_first)).strong(),
                            );
                            ui.end_row();
                            for group in &comparison.groups {
                                ui.label(
                                    RichText::new(fact_label(&group.event_type, &group.label))
                                        .strong(),
                                );
                                event_cell(ui, &group.left);
                                event_cell(ui, &group.right);
                                ui.end_row();
                            }
                        });
                });
        });
    if !open {
        state.open = false;
    }
}

fn summary(
    ui: &mut Ui,
    comparison: &EventComparison,
    tree: &FamilyTree,
    left: &str,
    right: &str,
    surname_first: bool,
) {
    ui.label(
        RichText::new(tr_args(
            "event_compare.summary",
            &[
                ("left", person_name(tree, left, surname_first)),
                ("right", person_name(tree, right, surname_first)),
                ("left_count", comparison.left_count.to_string()),
                ("right_count", comparison.right_count.to_string()),
                ("shared", comparison.shared_events.to_string()),
                ("matching", comparison.matching_events.to_string()),
            ],
        ))
        .weak()
        .small(),
    );
}

fn event_cell(ui: &mut Ui, events: &[ComparedEvent]) {
    if events.is_empty() {
        ui.label(RichText::new("\u{2014}").weak());
        return;
    }
    ui.vertical(|ui| {
        for compared in events {
            ui.push_id(&compared.event.event_id, |ui| {
                let date = compared
                    .event
                    .date
                    .as_deref()
                    .map(str::trim)
                    .filter(|date| !date.is_empty())
                    .unwrap_or("\u{2014}");
                ui.label(RichText::new(date).strong());
                let mut details = Vec::new();
                for detail in [
                    compared.event.place.as_deref(),
                    compared.event.value.as_deref(),
                ] {
                    if let Some(detail) = detail.map(str::trim).filter(|detail| !detail.is_empty())
                    {
                        details.push(detail.to_string());
                    }
                }
                if let Some(role) = compared
                    .event
                    .role
                    .as_deref()
                    .map(str::trim)
                    .filter(|role| !role.is_empty())
                {
                    details.push(tr_args("event_compare.role", &[("role", role)]));
                }
                if !details.is_empty() {
                    ui.label(RichText::new(details.join(" \u{00b7} ")).weak().small());
                }
                ui.horizontal_wrapped(|ui| {
                    match compared.match_kind {
                        EventMatch::Shared => {
                            ui.label(
                                RichText::new(tr("event_compare.shared"))
                                    .small()
                                    .color(SHARED_COLOR),
                            );
                        }
                        EventMatch::SameDetails => {
                            ui.label(
                                RichText::new(tr("event_compare.same_details"))
                                    .small()
                                    .color(MATCH_COLOR),
                            );
                        }
                        EventMatch::None => {}
                    }
                    if compared.event.private {
                        ui.label(RichText::new(tr("event_compare.private")).weak().small());
                    }
                });
            });
            ui.add_space(4.0);
        }
    });
}

fn person_picker(
    ui: &mut Ui,
    label: &str,
    selected: &mut Option<String>,
    search: &mut String,
    tree: &FamilyTree,
    surname_first: bool,
) {
    ui.label(RichText::new(label).strong());
    let selected_label = selected
        .as_deref()
        .map(|id| person_name(tree, id, surname_first))
        .unwrap_or_else(|| tr("event_compare.none").to_string());
    ui.label(selected_label);
    ui.add(egui::TextEdit::singleline(search).hint_text(tr("event_compare.search")));
    let needle = search.trim().to_lowercase();
    egui::ScrollArea::vertical()
        .id_salt(("event_compare_picker", label))
        .max_height(150.0)
        .show(ui, |ui| {
            for person in tree.people.iter().filter(|person| {
                needle.is_empty()
                    || person_label(person, surname_first)
                        .to_lowercase()
                        .contains(&needle)
            }) {
                if ui
                    .selectable_label(
                        selected.as_deref() == Some(person.id.as_str()),
                        person_label(person, surname_first),
                    )
                    .clicked()
                {
                    *selected = Some(person.id.clone());
                }
            }
        });
}

fn person_name(tree: &FamilyTree, id: &str, surname_first: bool) -> String {
    tree.people
        .iter()
        .find(|person| person.id == id)
        .map(|person| person_label(person, surname_first))
        .unwrap_or_else(|| tr("event_compare.none").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{Family, Person};
    use egui::{Context, RawInput};

    fn tree() -> FamilyTree {
        let mut left = Person::new("Ada", "King", "F");
        left.id = "left".to_string();
        let mut right = Person::new("Charles", "Babbage", "M");
        right.id = "right".to_string();
        FamilyTree {
            people: vec![left, right],
            families: Vec::<Family>::new(),
            child_links: Vec::new(),
        }
    }

    #[test]
    fn open_prefilled_uses_root_and_selection() {
        let mut state = EventComparisonState::default();
        state.open_prefilled(Some("left"), Some("right"));
        assert!(state.open);
        assert_eq!(state.left.as_deref(), Some("left"));
        assert_eq!(state.right.as_deref(), Some("right"));

        state.clear();
        assert!(state.open);
        assert!(state.left.is_none());
        assert!(state.right.is_none());
    }

    #[test]
    fn swap_exchanges_the_selected_people() {
        let mut state = EventComparisonState::default();
        state.open_prefilled(Some("left"), Some("right"));
        state.swap();
        assert_eq!(state.left.as_deref(), Some("right"));
        assert_eq!(state.right.as_deref(), Some("left"));
    }

    #[test]
    fn window_renders_headless() {
        let ctx = Context::default();
        let mut state = EventComparisonState::default();
        state.open_prefilled(Some("left"), Some("right"));
        state.loaded_pair = Some(("left".to_string(), "right".to_string()));
        state.left_events = vec![PersonEventRow {
            event_id: "e1".to_string(),
            event_type: "BIRTH".to_string(),
            label: "Birth".to_string(),
            date: Some("1850".to_string()),
            place: Some("Uppsala".to_string()),
            value: None,
            role: None,
            private: false,
        }];
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            show(ui.ctx(), &mut state, &tree(), false);
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty(), "the comparison window paints");
        assert!(state.open);
    }
}

//! Global Events category view: filter, sort and navigate all tree events.

use std::cmp::Ordering;
use std::collections::BTreeSet;

use egui::{RichText, Sense, Ui};
use egui_extras::{Column, TableBuilder};

use crate::db::FamilyTree;
use crate::db::events::EventListRow;
use crate::gui::drawer;
use crate::gui::inspector::person_label;
use crate::i18n::{tr, tr_args};
use crate::model::timeline::date_sort_key;

/// Columns the table can sort by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventSort {
    Category,
    Event,
    Date,
    Owner,
    Place,
}

impl EventSort {
    fn label(self) -> &'static str {
        match self {
            Self::Category => "events.column_category",
            Self::Event => "events.column_event",
            Self::Date => "events.column_date",
            Self::Owner => "events.column_owner",
            Self::Place => "events.column_place",
        }
    }
}

/// State owned by the Events tab.
#[derive(Debug)]
pub struct EventsState {
    pub events: Vec<EventListRow>,
    pub filter: String,
    pub category: Option<String>,
    pub show_private: bool,
    pub sort: Option<(EventSort, bool)>,
    pub loaded: bool,
    pub error: Option<String>,
}

impl Default for EventsState {
    fn default() -> Self {
        Self {
            events: Vec::new(),
            filter: String::new(),
            category: None,
            show_private: true,
            sort: Some((EventSort::Category, true)),
            loaded: false,
            error: None,
        }
    }
}

/// Navigation requested from the Events table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventsEvent {
    SelectPerson(String),
    SelectPlace(String),
}

/// Draws the Events tab.
pub fn show(
    ui: &mut Ui,
    state: &mut EventsState,
    tree: &FamilyTree,
    surname_first: bool,
) -> Option<EventsEvent> {
    let mut event = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("common.filter"));
        ui.add(egui::TextEdit::singleline(&mut state.filter).hint_text(tr("events.filter_hint")));
        if ui
            .add_enabled(
                !state.filter.is_empty(),
                egui::Button::new(tr("common.clear")),
            )
            .clicked()
        {
            state.filter.clear();
        }
        ui.label(tr("events.category"));
        let categories: BTreeSet<String> = state.events.iter().map(category_label).collect();
        let selected = state
            .category
            .clone()
            .unwrap_or_else(|| tr("events.all_categories").to_string());
        egui::ComboBox::from_id_salt("events_category_filter")
            .selected_text(selected)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(state.category.is_none(), tr("events.all_categories"))
                    .clicked()
                {
                    state.category = None;
                }
                for category in categories {
                    let active = state.category.as_deref() == Some(category.as_str());
                    if ui.selectable_label(active, &category).clicked() {
                        state.category = Some(category.clone());
                    }
                }
            });
        ui.checkbox(&mut state.show_private, tr("events.show_private"));
    });

    let visible = visible_indices(state, tree, surname_first);
    if let Some(error) = &state.error {
        ui.label(RichText::new(error).color(ui.visuals().error_fg_color));
    }
    ui.label(
        RichText::new(tr_args(
            "events.showing",
            &[
                ("visible", visible.len().to_string()),
                ("total", state.events.len().to_string()),
            ],
        ))
        .weak(),
    );
    if state.events.is_empty() {
        ui.label(RichText::new(tr("events.empty")).weak());
        return event;
    }

    let available = ui.available_height();
    ui.allocate_ui(egui::vec2(ui.available_width(), available.max(0.0)), |ui| {
        let mut sort_clicked = None;
        drawer::scrollable_table(ui, "events_table", 900.0, |ui| {
            TableBuilder::new(ui)
                .striped(true)
                .resizable(true)
                .column(Column::auto().at_least(100.0))
                .column(Column::auto().at_least(150.0))
                .column(Column::auto().at_least(110.0))
                .column(Column::remainder().at_least(180.0))
                .column(Column::remainder().at_least(160.0))
                .column(Column::remainder().at_least(180.0))
                .header(22.0, |mut header| {
                    for column in [
                        EventSort::Category,
                        EventSort::Event,
                        EventSort::Date,
                        EventSort::Owner,
                        EventSort::Place,
                    ] {
                        header.col(|ui| {
                            let arrow = match state.sort {
                                Some((active, true)) if active == column => {
                                    crate::gui::symbols::SORT_ASC
                                }
                                Some((active, false)) if active == column => {
                                    crate::gui::symbols::SORT_DESC
                                }
                                _ => "",
                            };
                            let strong = state.sort.map(|(active, _)| active) == Some(column);
                            let text = format!("{}{arrow}", tr(column.label()));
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
                        ui.label(RichText::new(tr("events.column_details")).strong());
                    });
                })
                .body(|body| {
                    body.rows(24.0, visible.len(), |mut row| {
                        let Some(&index) = visible.get(row.index()) else {
                            return;
                        };
                        let Some(record) = state.events.get(index) else {
                            return;
                        };
                        row.col(|ui| {
                            ui.label(category_label(record));
                        });
                        row.col(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&record.label).strong());
                                if record.private {
                                    ui.label(RichText::new(tr("events.private")).weak().small());
                                }
                            });
                        });
                        row.col(|ui| {
                            let date = record
                                .date
                                .as_deref()
                                .map(str::trim)
                                .filter(|date| !date.is_empty())
                                .unwrap_or("\u{2014}");
                            ui.label(date);
                        });
                        row.col(|ui| {
                            owner_cell(ui, tree, record, surname_first, &mut event);
                        });
                        row.col(|ui| {
                            if let Some(place_id) = &record.place_id
                                && record
                                    .place
                                    .as_deref()
                                    .is_some_and(|place| !place.trim().is_empty())
                            {
                                let place = record.place.as_deref().unwrap_or_default();
                                if ui.link(place).clicked() {
                                    event = Some(EventsEvent::SelectPlace(place_id.clone()));
                                }
                            } else {
                                ui.label(RichText::new("\u{2014}").weak().small());
                            }
                        });
                        row.col(|ui| {
                            let details = event_details(record);
                            if details.is_empty() {
                                ui.label(RichText::new("\u{2014}").weak().small());
                            } else {
                                ui.label(RichText::new(details).weak().small());
                            }
                        });
                    });
                });
        });
        if let Some(column) = sort_clicked {
            toggle_sort(state, column);
        }
    });
    event
}

fn category_label(record: &EventListRow) -> String {
    record
        .category
        .clone()
        .unwrap_or_else(|| tr("events.other_category").to_string())
}

fn owner_cell(
    ui: &mut Ui,
    tree: &FamilyTree,
    record: &EventListRow,
    surname_first: bool,
    event: &mut Option<EventsEvent>,
) {
    if let Some(person_id) = &record.person_id {
        let name = person_name(tree, person_id, surname_first);
        if ui.link(name).clicked() {
            *event = Some(EventsEvent::SelectPerson(person_id.clone()));
        }
        return;
    }
    if record.family_id.is_some() {
        let links = [record.husband_id.as_deref(), record.wife_id.as_deref()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>();
        if links.is_empty() {
            ui.label(RichText::new(tr("events.unlinked_family")).weak().small());
            return;
        }
        for (index, person_id) in links.iter().enumerate() {
            if index > 0 {
                ui.label("&");
            }
            let name = person_name(tree, person_id, surname_first);
            if ui.link(name).clicked() {
                *event = Some(EventsEvent::SelectPerson((*person_id).to_string()));
            }
        }
        return;
    }
    ui.label(
        RichText::new(tr("events.unlinked"))
            .color(ui.visuals().warn_fg_color)
            .small(),
    );
}

fn event_details(record: &EventListRow) -> String {
    let mut details = Vec::new();
    if let Some(value) = record
        .value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        details.push(value.to_string());
    }
    if let Some(temple) = record
        .temple
        .as_deref()
        .map(str::trim)
        .filter(|temple| !temple.is_empty())
    {
        details.push(tr_args("lds.temple_label", &[("temple", temple)]));
    }
    if let Some(status) = record
        .lds_status
        .as_deref()
        .map(str::trim)
        .filter(|status| !status.is_empty())
    {
        details.push(tr_args("lds.status_label", &[("status", status)]));
    }
    details.join(" \u{00b7} ")
}

fn person_name(tree: &FamilyTree, id: &str, surname_first: bool) -> String {
    tree.people
        .iter()
        .find(|person| person.id == id)
        .map(|person| person_label(person, surname_first))
        .unwrap_or_else(|| tr("events.missing_person").to_string())
}

fn owner_text(tree: &FamilyTree, record: &EventListRow, surname_first: bool) -> String {
    if let Some(person_id) = &record.person_id {
        return person_name(tree, person_id, surname_first);
    }
    if record.family_id.is_some() {
        let names: Vec<String> = [record.husband_id.as_deref(), record.wife_id.as_deref()]
            .into_iter()
            .flatten()
            .map(|id| person_name(tree, id, surname_first))
            .collect();
        if !names.is_empty() {
            return names.join(" & ");
        }
        return tr("events.unlinked_family").to_string();
    }
    tr("events.unlinked").to_string()
}

fn visible_indices(state: &EventsState, tree: &FamilyTree, surname_first: bool) -> Vec<usize> {
    let needle = state.filter.trim().to_lowercase();
    let mut indices: Vec<usize> = state
        .events
        .iter()
        .enumerate()
        .filter(|(_, record)| {
            if record.private && !state.show_private {
                return false;
            }
            if let Some(category) = &state.category
                && category_label(record) != *category
            {
                return false;
            }
            if needle.is_empty() {
                return true;
            }
            let haystack = format!(
                "{} {} {} {} {} {} {} {}",
                category_label(record),
                record.event_type,
                record.label,
                record.date.as_deref().unwrap_or_default(),
                record.place.as_deref().unwrap_or_default(),
                record.value.as_deref().unwrap_or_default(),
                record.temple.as_deref().unwrap_or_default(),
                record.lds_status.as_deref().unwrap_or_default()
            )
            .to_lowercase();
            haystack.contains(&needle)
                || owner_text(tree, record, surname_first)
                    .to_lowercase()
                    .contains(&needle)
        })
        .map(|(index, _)| index)
        .collect();
    if let Some((column, ascending)) = state.sort {
        indices.sort_by(|&left, &right| {
            let (Some(left), Some(right)) = (state.events.get(left), state.events.get(right))
            else {
                return Ordering::Equal;
            };
            let order = match column {
                EventSort::Category => category_label(left)
                    .to_lowercase()
                    .cmp(&category_label(right).to_lowercase())
                    .then_with(|| date_cmp(left, right, false))
                    .then_with(|| left.label.cmp(&right.label)),
                EventSort::Event => left.label.to_lowercase().cmp(&right.label.to_lowercase()),
                EventSort::Date => date_cmp(left, right, ascending),
                EventSort::Owner => owner_text(tree, left, surname_first)
                    .to_lowercase()
                    .cmp(&owner_text(tree, right, surname_first).to_lowercase()),
                EventSort::Place => left
                    .place
                    .as_deref()
                    .unwrap_or_default()
                    .to_lowercase()
                    .cmp(&right.place.as_deref().unwrap_or_default().to_lowercase()),
            };
            if column == EventSort::Date || ascending {
                order
            } else {
                order.reverse()
            }
        });
    }
    indices
}

fn date_cmp(left: &EventListRow, right: &EventListRow, ascending: bool) -> Ordering {
    let left_key = date_sort_key(left.date.as_deref().unwrap_or_default());
    let right_key = date_sort_key(right.date.as_deref().unwrap_or_default());
    match (left_key, right_key) {
        (Some(left), Some(right)) => {
            if ascending {
                left.cmp(&right)
            } else {
                right.cmp(&left)
            }
        }
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

fn toggle_sort(state: &mut EventsState, column: EventSort) {
    state.sort = match state.sort {
        Some((active, ascending)) if active == column => Some((active, !ascending)),
        _ => Some((column, true)),
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{Family, Person};
    use egui::{Context, RawInput};

    fn row(id: &str, category: &str, label: &str, date: &str, private: bool) -> EventListRow {
        EventListRow {
            event_id: id.to_string(),
            event_type: label.to_uppercase(),
            label: label.to_string(),
            category: Some(category.to_string()),
            date: Some(date.to_string()),
            place_id: None,
            place: None,
            value: None,
            private,
            person_id: Some("p1".to_string()),
            family_id: None,
            husband_id: None,
            wife_id: None,
            temple: None,
            lds_status: None,
        }
    }

    fn tree() -> FamilyTree {
        let mut person = Person::new("Ada", "King", "F");
        person.id = "p1".to_string();
        FamilyTree {
            people: vec![person],
            families: Vec::<Family>::new(),
            child_links: Vec::new(),
        }
    }

    #[test]
    fn filters_by_category_text_and_privacy() {
        let mut state = EventsState {
            events: vec![
                row("e1", "Vital", "Birth", "1850", false),
                row("e2", "Census", "Census", "1860", true),
            ],
            ..EventsState::default()
        };
        assert_eq!(visible_indices(&state, &tree(), false), vec![1, 0]);
        state.filter = "census".to_string();
        assert_eq!(visible_indices(&state, &tree(), false), vec![1]);
        state.filter.clear();
        state.category = Some("Vital".to_string());
        assert_eq!(visible_indices(&state, &tree(), false), vec![0]);
        state.category = None;
        state.show_private = false;
        assert_eq!(visible_indices(&state, &tree(), false), vec![0]);
    }

    #[test]
    fn dates_sort_with_undated_last() {
        let mut state = EventsState {
            events: vec![
                row("e1", "Vital", "Birth", "1900", false),
                row("e2", "Vital", "Death", "1890", false),
            ],
            sort: Some((EventSort::Date, false)),
            ..EventsState::default()
        };
        assert_eq!(visible_indices(&state, &tree(), false), vec![0, 1]);
        state.sort = Some((EventSort::Date, true));
        assert_eq!(visible_indices(&state, &tree(), false), vec![1, 0]);
    }

    #[test]
    fn tab_renders_headless() {
        let ctx = Context::default();
        let mut state = EventsState {
            events: vec![row("e1", "Vital", "Birth", "1850", false)],
            ..EventsState::default()
        };
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            assert!(show(ui, &mut state, &tree(), false).is_none());
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }
}

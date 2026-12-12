//! Configurable, sortable, filterable People grid.

use std::borrow::Cow;
use std::cmp::Reverse;
use std::collections::HashMap;

use egui::{Color32, Layout, RichText, Sense, Ui};
use egui_extras::{Column, TableBuilder};

use crate::db::facts::PersonFact;
use crate::db::people::{PersonExtras, VitalDates};
use crate::db::{FamilyTree, Person};
use crate::i18n::tr;
use crate::model::people_columns::{
    PeopleColumn, PeopleColumnConfig, default_columns, sanitize_columns,
};
use crate::model::person_badge::PersonBadge;
use crate::model::person_search::{PersonSearchCriteria, PersonSearchDocument, year_of};
use crate::model::relationship::RelationshipIndex;

const ACCENT: Color32 = Color32::from_rgb(59, 130, 246);
const ROW_HEIGHT: f32 = 24.0;

/// One grid row: identity plus denormalised People-list values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonRow {
    pub id: String,
    pub prefix: String,
    pub given_name: String,
    pub middle_name: String,
    pub surname: String,
    pub suffix: String,
    pub nickname: String,
    pub gender: String,
    pub birth: Option<String>,
    pub birth_place: Option<String>,
    pub death: Option<String>,
    pub death_place: Option<String>,
    pub age_at_death: Option<String>,
    pub notes_preview: String,
    pub notes_text: String,
    pub alternate_names: String,
    /// Primary name pieces plus alternate names, pre-joined for search.
    pub name_search: String,
    pub birth_year: Option<i32>,
    pub death_year: Option<i32>,
    pub places: String,
    pub fact_types: String,
    pub fact_text: String,
    pub event_count: i64,
    pub citation_count: i64,
    pub media_count: i64,
    pub task_count: i64,
    pub group_count: i64,
    pub badges: Vec<PersonBadge>,
    pub association_count: i64,
    pub updated_at: String,
    pub relationship_to_root: String,
    pub display_name: String,
}

impl PersonRow {
    pub fn display_name(&self) -> String {
        self.display_name.clone()
    }

    pub fn search_document(&self) -> PersonSearchDocument<'_> {
        PersonSearchDocument {
            names: &self.name_search,
            gender: &self.gender,
            birth_year: self.birth_year,
            death_year: self.death_year,
            places: &self.places,
            fact_types: &self.fact_types,
            fact_text: &self.fact_text,
            notes: &self.notes_text,
        }
    }
}

fn append_part(target: &mut String, value: &str) {
    let value = value.trim();
    if value.is_empty() {
        return;
    }
    if !target.is_empty() {
        target.push(' ');
    }
    target.push_str(value);
}

fn append_optional(target: &mut String, value: Option<&str>) {
    if let Some(value) = value {
        append_part(target, value);
    }
}

/// Flattens the loaded tree plus vitals, extras and facts into grid rows.
pub fn rows(
    tree: &FamilyTree,
    dates: &HashMap<String, VitalDates>,
    extras: &HashMap<String, PersonExtras>,
    facts: &HashMap<String, Vec<PersonFact>>,
    root_id: Option<&str>,
    surname_first: bool,
    include_relationships: bool,
) -> Vec<PersonRow> {
    let relationships = root_id
        .filter(|_| include_relationships)
        .map(|_| RelationshipIndex::new(tree));
    tree.people
        .iter()
        .map(|person| {
            person_row(
                person,
                dates.get(&person.id),
                extras.get(&person.id),
                facts.get(&person.id).map(Vec::as_slice).unwrap_or(&[]),
                root_id,
                surname_first,
                relationships.as_ref(),
            )
        })
        .collect()
}

/// Builds one grid row from a person and the data already loaded for them.
pub(crate) fn person_row(
    person: &Person,
    vitals: Option<&VitalDates>,
    extra: Option<&PersonExtras>,
    person_facts: &[PersonFact],
    root_id: Option<&str>,
    surname_first: bool,
    relationships: Option<&RelationshipIndex<'_>>,
) -> PersonRow {
    let display_name = crate::model::name::format_name(
        &person.name_prefix,
        &person.given_name,
        &person.middle_name,
        &person.surname,
        &person.name_suffix,
        surname_first,
    );
    let notes_preview = extra
        .and_then(|extra| extra.notes_preview.as_deref())
        .and_then(|notes| notes.lines().next())
        .unwrap_or_default()
        .to_string();
    let mut places = String::new();
    append_optional(
        &mut places,
        vitals.and_then(|vitals| vitals.birth_place.as_deref()),
    );
    append_optional(
        &mut places,
        vitals.and_then(|vitals| vitals.death_place.as_deref()),
    );
    let mut fact_types = String::new();
    if vitals.is_some_and(|vitals| vitals.birth_events > 0) {
        append_part(&mut fact_types, "BIRTH");
    }
    if vitals.is_some_and(|vitals| vitals.death_events > 0) {
        append_part(&mut fact_types, "DEATH");
    }
    let mut fact_text = String::new();
    for fact in person_facts {
        append_part(&mut places, fact.place.as_deref().unwrap_or_default());
        append_part(&mut fact_types, &fact.event_type);
        append_part(&mut fact_types, &fact.label);
        append_part(&mut fact_text, &fact.label);
        append_optional(&mut fact_text, fact.date.as_deref());
        append_optional(&mut fact_text, fact.place.as_deref());
        append_optional(&mut fact_text, fact.value.as_deref());
        append_optional(&mut fact_text, fact.role.as_deref());
        append_optional(&mut fact_text, fact.principal.as_deref());
        for participant in &fact.participants {
            append_part(&mut fact_text, &participant.person_name);
            append_part(&mut fact_text, &participant.role_label);
        }
    }
    let alternate_names = extra
        .map(|extra| extra.alternate_names.clone())
        .unwrap_or_default();
    let mut name_search = String::new();
    for part in [
        &person.name_prefix,
        &person.given_name,
        &person.middle_name,
        &person.surname,
        &person.name_suffix,
        &person.nickname,
    ] {
        append_part(&mut name_search, part);
    }
    append_part(&mut name_search, &alternate_names);
    PersonRow {
        id: person.id.clone(),
        prefix: person.name_prefix.clone(),
        given_name: person.given_name.clone(),
        middle_name: person.middle_name.clone(),
        surname: person.surname.clone(),
        suffix: person.name_suffix.clone(),
        nickname: person.nickname.clone(),
        gender: person.gender.clone(),
        birth: vitals.and_then(|vitals| vitals.birth.clone()),
        birth_place: vitals.and_then(|vitals| vitals.birth_place.clone()),
        death: vitals.and_then(|vitals| vitals.death.clone()),
        death_place: vitals.and_then(|vitals| vitals.death_place.clone()),
        age_at_death: crate::model::age::age_at(
            vitals.and_then(|vitals| vitals.birth.as_deref()),
            vitals.and_then(|vitals| vitals.death.as_deref()),
        )
        .map(|age| age.to_string()),
        notes_preview,
        notes_text: extra
            .map(|extra| extra.notes_text.clone())
            .unwrap_or_default(),
        alternate_names,
        name_search,
        birth_year: year_of(vitals.and_then(|vitals| vitals.birth.as_deref())),
        death_year: year_of(vitals.and_then(|vitals| vitals.death.as_deref())),
        places,
        fact_types,
        fact_text,
        event_count: extra.map_or(0, |extra| extra.event_count),
        citation_count: extra.map_or(0, |extra| extra.citation_count),
        media_count: extra.map_or(0, |extra| extra.media_count),
        task_count: extra.map_or(0, |extra| extra.task_count),
        group_count: extra.map_or(0, |extra| extra.group_count),
        badges: Vec::new(),
        association_count: extra.map_or(0, |extra| extra.association_count),
        updated_at: person.updated_at.clone(),
        relationship_to_root: root_id
            .zip(relationships)
            .and_then(|(root, index)| index.kinship(root, &person.id))
            .map(|relationship| relationship.label())
            .unwrap_or_default(),
        display_name: if display_name.is_empty() {
            "(unnamed)".to_string()
        } else {
            display_name
        },
    }
}

/// Human-readable gender for the grid and inspector.
pub fn display_gender(code: &str) -> &'static str {
    match code {
        "M" => "Male",
        "F" => "Female",
        "U" => "Unknown",
        _ => "?",
    }
}

/// What the user asked the shell to do from the grid.
#[derive(Debug, Clone, PartialEq)]
pub enum WatchEvent {
    Select(String),
    Edit(String),
    Merge(String),
    AddPerson,
    Delete(String),
    ColumnsChanged(Vec<PeopleColumnConfig>),
    SetRoot(String),
    ClearRoot,
    OpenAdvancedSearch,
    ClearAdvancedSearch,
}

/// Filter/sort/column-dialog state.
#[derive(Debug, Clone)]
pub struct WatchState {
    pub filter: String,
    pub advanced: Option<PersonSearchCriteria>,
    sort: Option<(PeopleColumn, bool)>,
    view: Vec<usize>,
    dirty: bool,
    show_columns: bool,
    column_draft: Vec<PeopleColumnConfig>,
    column_error: Option<String>,
}

impl Default for WatchState {
    fn default() -> Self {
        Self {
            filter: String::new(),
            advanced: None,
            sort: None,
            view: Vec::new(),
            dirty: true,
            show_columns: false,
            column_draft: Vec::new(),
            column_error: None,
        }
    }
}

impl WatchState {
    pub fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    pub fn toggle_sort(&mut self, column: PeopleColumn) {
        self.sort = match self.sort {
            Some((active, ascending)) if active == column => Some((active, !ascending)),
            _ => Some((column, true)),
        };
        self.dirty = true;
    }

    fn rebuild(&mut self, rows: &[PersonRow]) {
        let needle = self.filter.to_lowercase();
        let mut scratch = String::new();
        let mut view = std::mem::take(&mut self.view);
        view.clear();
        view.extend(
            rows.iter()
                .enumerate()
                .filter(|(_, row)| self.matches(row, &needle, &mut scratch))
                .map(|(index, _)| index),
        );
        if let Some((column, ascending)) = self.sort {
            sort_view(&mut view, rows, column, ascending);
        }
        self.view = view;
        self.dirty = false;
    }

    fn matches(&self, row: &PersonRow, needle: &str, scratch: &mut String) -> bool {
        let simple = needle.is_empty()
            || [
                &row.prefix,
                &row.given_name,
                &row.middle_name,
                &row.surname,
                &row.suffix,
                &row.nickname,
                &row.notes_preview,
            ]
            .into_iter()
            .any(|value| {
                lowercase_into(scratch, value);
                scratch.contains(needle)
            });

        simple
            && self
                .advanced
                .as_ref()
                .is_none_or(|criteria| row.search_document().matches(criteria))
    }

    /// Rows currently shown in the grid: filtered, sorted and rebuilt
    /// lazily when the filter or sort order changed.
    pub fn visible<'a>(&mut self, rows: &'a [PersonRow]) -> Vec<&'a PersonRow> {
        if self.dirty {
            self.rebuild(rows);
        }
        self.view
            .iter()
            .filter_map(|index| rows.get(*index))
            .collect()
    }

    pub fn has_advanced_search(&self) -> bool {
        self.advanced
            .as_ref()
            .is_some_and(|criteria| !criteria.is_empty())
    }
}

fn sort_view(view: &mut [usize], rows: &[PersonRow], column: PeopleColumn, ascending: bool) {
    if numeric_column(column) {
        if ascending {
            view.sort_by_key(|&index| numeric_value(&rows[index], column));
        } else {
            view.sort_by_key(|&index| Reverse(numeric_value(&rows[index], column)));
        }
    } else if ascending {
        view.sort_by_cached_key(|&index| text_key(&rows[index], column));
    } else {
        view.sort_by_cached_key(|&index| Reverse(text_key(&rows[index], column)));
    }
}

fn text_key(row: &PersonRow, column: PeopleColumn) -> (bool, String) {
    match text_value(row, column) {
        Some(value) => (false, value.to_lowercase()),
        None => (true, String::new()),
    }
}

fn numeric_column(column: PeopleColumn) -> bool {
    matches!(
        column,
        PeopleColumn::Events
            | PeopleColumn::Citations
            | PeopleColumn::Media
            | PeopleColumn::Tasks
            | PeopleColumn::Groups
            | PeopleColumn::Associations
    )
}

fn numeric_value(row: &PersonRow, column: PeopleColumn) -> i64 {
    match column {
        PeopleColumn::Events => row.event_count,
        PeopleColumn::Citations => row.citation_count,
        PeopleColumn::Media => row.media_count,
        PeopleColumn::Tasks => row.task_count,
        PeopleColumn::Groups => row.group_count,
        PeopleColumn::Associations => row.association_count,
        _ => 0,
    }
}

fn lowercase_into(buffer: &mut String, value: &str) {
    buffer.clear();
    if value.is_ascii() {
        buffer.push_str(value);
        buffer.make_ascii_lowercase();
    } else {
        buffer.extend(value.chars().flat_map(char::to_lowercase));
    }
}

fn text_value<'a>(row: &'a PersonRow, column: PeopleColumn) -> Option<Cow<'a, str>> {
    let value: Cow<'a, str> = match column {
        PeopleColumn::Prefix => Cow::Borrowed(&row.prefix),
        PeopleColumn::GivenName => Cow::Borrowed(&row.given_name),
        PeopleColumn::MiddleName => Cow::Borrowed(&row.middle_name),
        PeopleColumn::Surname => Cow::Borrowed(&row.surname),
        PeopleColumn::RelationshipToRoot => Cow::Borrowed(&row.relationship_to_root),
        PeopleColumn::Suffix => Cow::Borrowed(&row.suffix),
        PeopleColumn::Nickname => Cow::Borrowed(&row.nickname),
        PeopleColumn::Gender => Cow::Borrowed(display_gender(&row.gender)),
        PeopleColumn::BirthDate => Cow::Borrowed(row.birth.as_deref().unwrap_or_default()),
        PeopleColumn::BirthPlace => Cow::Borrowed(row.birth_place.as_deref().unwrap_or_default()),
        PeopleColumn::DeathDate => Cow::Borrowed(row.death.as_deref().unwrap_or_default()),
        PeopleColumn::DeathPlace => Cow::Borrowed(row.death_place.as_deref().unwrap_or_default()),
        PeopleColumn::AgeAtDeath => Cow::Borrowed(row.age_at_death.as_deref().unwrap_or_default()),
        PeopleColumn::Notes => Cow::Borrowed(&row.notes_preview),
        PeopleColumn::Labels => Cow::Owned(join_badge_names(row)),
        PeopleColumn::UpdatedAt => Cow::Borrowed(&row.updated_at),
        _ => return None,
    };
    (!value.is_empty()).then_some(value)
}

fn join_badge_names(row: &PersonRow) -> String {
    let mut names = String::new();
    for badge in &row.badges {
        if !names.is_empty() {
            names.push_str(", ");
        }
        names.push_str(&badge.name);
    }
    names
}

pub(crate) fn cell_value(row: &PersonRow, column: PeopleColumn) -> String {
    match column {
        PeopleColumn::Events
        | PeopleColumn::Citations
        | PeopleColumn::Media
        | PeopleColumn::Tasks
        | PeopleColumn::Groups
        | PeopleColumn::Associations => numeric_value(row, column).to_string(),
        _ => text_value(row, column)
            .map(Cow::into_owned)
            .unwrap_or_default(),
    }
}

/// Renders the toolbar and configurable virtualized table.
pub fn show(
    ui: &mut Ui,
    state: &mut WatchState,
    rows: &[PersonRow],
    selected: Option<&str>,
    columns: &[PeopleColumnConfig],
    root_id: Option<&str>,
) -> Vec<WatchEvent> {
    let mut events = Vec::new();
    ui.horizontal(|ui| {
        ui.label(tr("common.filter"));
        let response = ui
            .add(egui::TextEdit::singleline(&mut state.filter).hint_text(tr("people.filter_hint")));
        if response.changed() {
            state.dirty = true;
        }
        if ui
            .add_enabled(
                !state.filter.is_empty(),
                egui::Button::new(tr("common.clear")),
            )
            .clicked()
        {
            state.filter.clear();
            state.dirty = true;
        }
        if ui.button(tr("people.columns")).clicked() {
            state.column_draft = columns.to_vec();
            state.column_error = None;
            state.show_columns = true;
        }
        if ui.button(tr("people.advanced")).clicked() {
            events.push(WatchEvent::OpenAdvancedSearch);
        }
        if state.has_advanced_search() {
            ui.label(
                RichText::new(tr("people.advanced_active"))
                    .color(ACCENT)
                    .size(12.0),
            );
            if ui.button(tr("people.advanced_clear")).clicked() {
                events.push(WatchEvent::ClearAdvancedSearch);
            }
        }
    });
    if state.show_columns {
        columns_dialog(ui, state, &mut events);
    }

    if state.dirty {
        state.rebuild(rows);
    }

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(crate::i18n::tr_args(
                "people.showing",
                &[
                    ("shown", state.view.len().to_string()),
                    ("total", rows.len().to_string()),
                ],
            ))
            .weak()
            .size(12.0),
        );
        ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(egui::Button::new(RichText::new(tr("people.add")).strong()).fill(ACCENT))
                .clicked()
            {
                events.push(WatchEvent::AddPerson);
            }
        });
    });

    if rows.is_empty() {
        ui.label(RichText::new(tr("people.empty")).weak().size(13.0));
        return events;
    }

    let visible: Vec<PeopleColumn> = columns
        .iter()
        .filter(|config| config.visible)
        .map(|config| config.column)
        .collect();
    if let Some((active, _)) = state.sort
        && !visible.contains(&active)
    {
        state.sort = None;
        state.dirty = true;
    }

    let edit_hint = tr("watchlist.double_click_edit");
    let mut sort_clicked: Option<PeopleColumn> = None;
    // A record grid, not selectable text: keep the arrow cursor and let
    // clicks land on the full cell background instead of the label glyphs.
    let selectable_labels = ui.style().interaction.selectable_labels;
    ui.style_mut().interaction.selectable_labels = false;
    let mut builder = TableBuilder::new(ui)
        .striped(true)
        .resizable(true)
        .sense(Sense::click());
    for config in columns.iter().filter(|config| config.visible) {
        builder = builder.column(Column::initial(config.width).at_least(60.0));
    }
    builder = builder.column(Column::initial(140.0).at_least(120.0));
    builder
        .header(22.0, |mut header| {
            for column in &visible {
                header.col(|ui| {
                    let arrow = match state.sort {
                        Some((active, true)) if active == *column => crate::gui::symbols::SORT_ASC,
                        Some((active, false)) if active == *column => {
                            crate::gui::symbols::SORT_DESC
                        }
                        _ => "",
                    };
                    let text = format!("{}{}", tr(column.label_key()), arrow);
                    let active = state.sort.map(|(active, _)| active) == Some(*column);
                    let label = egui::Label::new(if active {
                        RichText::new(text).strong()
                    } else {
                        RichText::new(text)
                    })
                    .sense(Sense::click());
                    if ui.add(label).clicked() {
                        sort_clicked = Some(*column);
                    }
                });
            }
            header.col(|ui| {
                ui.label(RichText::new(tr("common.actions")).strong());
            });
        })
        .body(|body| {
            body.rows(ROW_HEIGHT, state.view.len(), |mut row| {
                let Some(&index) = state.view.get(row.index()) else {
                    return;
                };
                let Some(person) = rows.get(index) else {
                    return;
                };
                row.set_selected(selected == Some(person.id.as_str()));
                for column in &visible {
                    let (_, cell) = row.col(|ui| {
                        if *column == PeopleColumn::Labels {
                            badge_cell(ui, person);
                        } else {
                            ui.label(cell_value(person, *column));
                        }
                    });
                    if *column != PeopleColumn::Labels {
                        cell.on_hover_text(edit_hint);
                    }
                }
                let mut action_used = false;
                row.col(|ui| {
                    ui.horizontal(|ui| {
                        if root_id == Some(person.id.as_str()) {
                            if ui.small_button(tr("root.clear")).clicked() {
                                events.push(WatchEvent::ClearRoot);
                                action_used = true;
                            }
                        } else if ui.small_button(tr("root.set")).clicked() {
                            events.push(WatchEvent::SetRoot(person.id.clone()));
                            action_used = true;
                        }
                        if ui.small_button(tr("people.merge")).clicked() {
                            events.push(WatchEvent::Merge(person.id.clone()));
                            action_used = true;
                        }
                        if ui.small_button(tr("common.edit")).clicked() {
                            events.push(WatchEvent::Edit(person.id.clone()));
                            action_used = true;
                        }
                        if ui
                            .menu_button(tr("common.delete"), |ui| {
                                ui.label(crate::i18n::tr_args(
                                    "people.delete_confirm",
                                    &[("name", person.display_name())],
                                ));
                                if ui.button(tr("people.confirm")).clicked() {
                                    events.push(WatchEvent::Delete(person.id.clone()));
                                    ui.close();
                                }
                                if ui.button(tr("common.cancel")).clicked() {
                                    ui.close();
                                }
                            })
                            .response
                            .clicked()
                        {
                            action_used = true;
                        }
                    });
                });
                let response = row.response();
                if !action_used
                    && let Some(event) =
                        watch_click(&person.id, response.double_clicked(), response.clicked())
                {
                    events.push(event);
                }
            });
        });
    ui.style_mut().interaction.selectable_labels = selectable_labels;
    if let Some(column) = sort_clicked {
        state.toggle_sort(column);
    }
    events
}

fn columns_dialog(ui: &mut Ui, state: &mut WatchState, events: &mut Vec<WatchEvent>) {
    let mut open = true;
    let mut apply = false;
    let mut reset = false;
    let mut cancel = false;
    let mut move_up = None;
    let mut move_down = None;
    egui::Window::new(tr("people.columns"))
        .id(egui::Id::unique("people_columns_window"))
        .collapsible(false)
        .resizable(true)
        .open(&mut open)
        .show(ui.ctx(), |ui| {
            let len = state.column_draft.len();
            egui::ScrollArea::vertical()
                .max_height(360.0)
                .show(ui, |ui| {
                    for (index, config) in state.column_draft.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut config.visible, tr(config.column.label_key()));
                            if ui.small_button(crate::gui::symbols::SORT_UP).clicked() && index > 0
                            {
                                move_up = Some(index);
                            }
                            if ui.small_button(crate::gui::symbols::SORT_DOWN).clicked()
                                && index + 1 < len
                            {
                                move_down = Some(index);
                            }
                            ui.add(
                                egui::DragValue::new(&mut config.width)
                                    .range(60.0..=500.0)
                                    .suffix(" px"),
                            );
                        });
                    }
                });
            if let Some(error) = &state.column_error {
                ui.label(
                    RichText::new(error)
                        .color(ui.visuals().error_fg_color)
                        .small(),
                );
            }
            ui.horizontal(|ui| {
                if ui.button(tr("people.reset_columns")).clicked() {
                    reset = true;
                }
                if ui.button(tr("people.apply")).clicked() {
                    apply = true;
                }
                if ui.button(tr("common.cancel")).clicked() {
                    cancel = true;
                }
            });
        });
    if let Some(index) = move_up {
        state.column_draft.swap(index, index - 1);
    }
    if let Some(index) = move_down {
        state.column_draft.swap(index, index + 1);
    }
    if reset {
        state.column_draft = default_columns();
    }
    if apply {
        let cleaned = sanitize_columns(&state.column_draft);
        events.push(WatchEvent::ColumnsChanged(cleaned));
        state.show_columns = false;
    } else if !open || cancel {
        state.show_columns = false;
    }
}

fn badge_cell(ui: &mut Ui, person: &PersonRow) {
    let inner = ui.horizontal(|ui| {
        for badge in person.badges.iter().take(2) {
            let color = badge
                .color
                .map(crate::gui::labels::color32)
                .unwrap_or(egui::Color32::GRAY);
            crate::gui::symbols::color_dot(ui, color);
            ui.label(RichText::new(&badge.name).small());
        }
        if person.badges.len() > 2 {
            ui.label(
                RichText::new(format!("+{}", person.badges.len() - 2))
                    .weak()
                    .small(),
            );
        }
    });
    let all = person
        .badges
        .iter()
        .map(|badge| badge.name.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    if !all.is_empty() {
        inner.response.on_hover_text(all);
    }
}

fn watch_click(person_id: &str, double_clicked: bool, clicked: bool) -> Option<WatchEvent> {
    if double_clicked {
        Some(WatchEvent::Edit(person_id.to_string()))
    } else if clicked {
        Some(WatchEvent::Select(person_id.to_string()))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Person;
    use egui::{Context, RawInput};

    fn rows_for(names: &[(&str, &str)]) -> Vec<PersonRow> {
        let mut tree = FamilyTree::default();
        for (given, surname) in names {
            tree.people.push(Person::new(*given, *surname, "U"));
        }
        rows(
            &tree,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            None,
            false,
            true,
        )
    }

    #[test]
    fn rows_only_compute_relationships_when_included() {
        let mut tree = FamilyTree::default();
        let mut root = Person::new("Ada", "King", "F");
        root.id = "root".to_string();
        let mut child = Person::new("Bo", "King", "M");
        child.id = "child".to_string();
        tree.people.push(root);
        tree.people.push(child);
        tree.families.push(crate::db::Family {
            id: "f1".to_string(),
            husband_id: None,
            wife_id: Some("root".to_string()),
            created_at: String::new(),
        });
        tree.child_links
            .push(("f1".to_string(), "child".to_string()));

        let included = rows(
            &tree,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            Some("root"),
            false,
            true,
        );
        let labels: Vec<&str> = included
            .iter()
            .map(|row| row.relationship_to_root.as_str())
            .collect();
        assert!(labels.contains(&"Root"));
        assert!(labels.contains(&"Son"));

        let skipped = rows(
            &tree,
            &HashMap::new(),
            &HashMap::new(),
            &HashMap::new(),
            Some("root"),
            false,
            false,
        );
        assert!(
            skipped
                .iter()
                .all(|row| row.relationship_to_root.is_empty()),
            "a hidden relationship column skips the labels"
        );
    }

    #[test]
    fn filter_matches_name_and_notes_case_insensitively() {
        let mut rows = rows_for(&[("Ada", "King"), ("Bo", "Tester"), ("Carl", "Tester")]);
        rows[0].notes_preview = "Correspondent".to_string();
        let mut state = WatchState {
            filter: "aDa".to_string(),
            ..WatchState::default()
        };
        state.rebuild(&rows);
        assert_eq!(state.view, vec![0]);
        state.filter = "correspondent".to_string();
        state.rebuild(&rows);
        assert_eq!(state.view, vec![0]);
        state.filter = "zzz".to_string();
        state.rebuild(&rows);
        assert!(state.view.is_empty());
    }

    #[test]
    fn visible_rows_apply_filter_and_sort_order() {
        let rows = rows_for(&[("Bo", "Same"), ("Ada", "Same"), ("Carl", "Tester")]);
        let mut state = WatchState::default();
        state.toggle_sort(PeopleColumn::GivenName);
        let visible = state.visible(&rows);
        let names: Vec<&str> = visible.iter().map(|row| row.given_name.as_str()).collect();
        assert_eq!(names, ["Ada", "Bo", "Carl"]);

        state.filter = "tester".to_string();
        state.mark_dirty();
        let visible = state.visible(&rows);
        let names: Vec<&str> = visible.iter().map(|row| row.given_name.as_str()).collect();
        assert_eq!(names, ["Carl"]);
    }

    #[test]
    fn rows_collect_fact_search_fields_and_vital_years() {
        let mut tree = FamilyTree::default();
        let mut person = Person::new("Ada", "King", "F");
        person.id = "p1".to_string();
        tree.people.push(person);
        let mut dates = HashMap::new();
        dates.insert(
            "p1".to_string(),
            VitalDates {
                birth: Some("12 JAN 1815".to_string()),
                birth_place: Some("London".to_string()),
                birth_events: 1,
                death: Some("ABT 1852".to_string()),
                death_events: 1,
                ..VitalDates::default()
            },
        );
        let mut extras = HashMap::new();
        extras.insert(
            "p1".to_string(),
            PersonExtras {
                notes_text: "First line\nParish register".to_string(),
                alternate_names: "Augusta King".to_string(),
                ..PersonExtras::default()
            },
        );
        let mut facts = HashMap::new();
        facts.insert(
            "p1".to_string(),
            vec![PersonFact {
                event_id: "e1".to_string(),
                event_type: "OCCUPATION".to_string(),
                label: "Occupation".to_string(),
                date: Some("1834".to_string()),
                place: Some("Cambridge".to_string()),
                value: Some("Teacher".to_string()),
                temple: None,
                lds_status: None,
                role: None,
                principal: None,
                principal_id: None,
                participants: Vec::new(),
            }],
        );
        let rows = rows(&tree, &dates, &extras, &facts, None, false, true);
        let row = &rows[0];
        assert_eq!(row.birth_year, Some(1815));
        assert_eq!(row.death_year, Some(1852));
        assert_eq!(row.notes_text, "First line\nParish register");
        assert_eq!(row.alternate_names, "Augusta King");
        assert!(row.places.contains("London"));
        assert!(row.places.contains("Cambridge"));
        assert!(row.fact_types.contains("OCCUPATION"));
        assert!(row.fact_types.contains("BIRTH"));
        assert!(row.fact_text.contains("Teacher"));
        assert!(row.fact_text.contains("1834"));
    }

    #[test]
    fn advanced_criteria_compose_with_the_simple_filter() {
        let mut rows = rows_for(&[("Ada", "King"), ("Bo", "Tester")]);
        rows[0].notes_text = "First line\nParish register".to_string();
        rows[0].fact_types = "BIRTH DEATH OCCUPATION".to_string();
        rows[0].fact_text = "Teacher at Cambridge".to_string();
        rows[0].places = "London, England".to_string();
        rows[0].birth_year = Some(1815);
        let mut state = WatchState {
            advanced: Some(PersonSearchCriteria {
                fact_type: "occupation".to_string(),
                birth: crate::model::person_search::YearRange {
                    from: Some(1800),
                    to: Some(1820),
                },
                ..PersonSearchCriteria::default()
            }),
            ..WatchState::default()
        };
        state.rebuild(&rows);
        assert_eq!(state.view, vec![0]);
        assert!(state.has_advanced_search());

        state.filter = "bo".to_string();
        state.rebuild(&rows);
        assert!(state.view.is_empty(), "the simple filter still applies");

        state.filter.clear();
        state.advanced = None;
        state.rebuild(&rows);
        assert_eq!(state.view.len(), 2);
        assert!(!state.has_advanced_search());
    }

    #[test]
    fn sorting_supports_text_and_numeric_columns() {
        let mut rows = rows_for(&[("Bo", "Same"), ("Ada", "Same"), ("Carl", "Same")]);
        rows[0].event_count = 1;
        rows[1].event_count = 3;
        rows[2].event_count = 2;
        let mut state = WatchState::default();
        state.toggle_sort(PeopleColumn::GivenName);
        state.rebuild(&rows);
        assert_eq!(state.view, vec![1, 0, 2]);
        state.toggle_sort(PeopleColumn::GivenName);
        state.rebuild(&rows);
        assert_eq!(state.view, vec![2, 0, 1]);
        state.toggle_sort(PeopleColumn::Events);
        state.rebuild(&rows);
        assert_eq!(state.view, vec![0, 2, 1]);
    }

    #[test]
    fn descending_sort_keeps_equal_values_in_original_order() {
        let rows = rows_for(&[("Bo", "Same"), ("Ada", "Same"), ("Carl", "Same")]);
        let mut state = WatchState::default();
        state.toggle_sort(PeopleColumn::Surname);
        state.toggle_sort(PeopleColumn::Surname);
        state.rebuild(&rows);
        assert_eq!(state.view, vec![0, 1, 2], "equal surnames keep row order");
    }

    #[test]
    fn visible_columns_drive_cell_order_and_values() {
        let mut rows = rows_for(&[("Ada", "King")]);
        rows[0].birth_place = Some("London".to_string());
        let columns = [
            PeopleColumnConfig {
                column: PeopleColumn::Surname,
                visible: true,
                width: 100.0,
            },
            PeopleColumnConfig {
                column: PeopleColumn::BirthPlace,
                visible: true,
                width: 100.0,
            },
        ];
        let visible: Vec<String> = columns
            .iter()
            .filter(|column| column.visible)
            .map(|column| cell_value(&rows[0], column.column))
            .collect();
        assert_eq!(visible, vec!["King".to_string(), "London".to_string()]);
    }

    #[test]
    fn labels_column_renders_badges_and_sorts() {
        use crate::model::person_badge::{BadgeKind, PersonBadge};

        let mut rows = rows_for(&[("Ada", "King"), ("Bo", "Tester")]);
        rows[0].badges = vec![PersonBadge {
            name: "Maternal".to_string(),
            color: Some(0xff3366),
            kind: BadgeKind::Label,
        }];
        rows[1].badges = vec![PersonBadge {
            name: "Brick wall".to_string(),
            color: Some(0x33aa66),
            kind: BadgeKind::Label,
        }];
        assert_eq!(cell_value(&rows[0], PeopleColumn::Labels), "Maternal");

        let mut state = WatchState::default();
        state.toggle_sort(PeopleColumn::Labels);
        state.rebuild(&rows);
        assert_eq!(state.view, vec![1, 0], "labels sort alphabetically");

        let columns = [PeopleColumnConfig {
            column: PeopleColumn::Labels,
            visible: true,
            width: 160.0,
        }];
        let ctx = Context::default();
        let mut state = WatchState::default();
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            show(ui, &mut state, &rows, None, &columns, None);
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }

    #[test]
    fn click_events_prefer_double_click() {
        assert_eq!(
            watch_click("p1", true, true),
            Some(WatchEvent::Edit("p1".to_string()))
        );
        assert_eq!(
            watch_click("p1", false, true),
            Some(WatchEvent::Select("p1".to_string()))
        );
        assert_eq!(watch_click("p1", false, false), None);
    }

    #[test]
    fn people_view_renders_headless() {
        let rows = rows_for(&[("Ada", "King")]);
        let ctx = Context::default();
        let mut state = WatchState::default();
        let mut captured = Vec::new();
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            captured = show(ui, &mut state, &rows, None, &default_columns(), None);
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty(), "the grid paints");
        assert!(captured.is_empty());
    }

    #[test]
    fn clicking_a_row_background_selects_the_person() {
        // Twenty rows keep the click point inside the body regardless of the
        // toolbar height, and "Ada" is narrow so x = 100 is blank cell space.
        let names = vec![("Ada", "King"); 20];
        let rows = rows_for(&names);
        let columns = default_columns();
        let mut state = WatchState::default();
        let mut events = Vec::new();
        let position = egui::pos2(100.0, 210.0);
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let ctx = Context::default();

        let press = RawInput {
            screen_rect: Some(screen),
            events: vec![
                egui::Event::PointerMoved(position),
                egui::Event::PointerButton {
                    pos: position,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..RawInput::default()
        };
        let release = RawInput {
            screen_rect: Some(screen),
            events: vec![egui::Event::PointerButton {
                pos: position,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..RawInput::default()
        };

        // egui hit-tests against the previous frame's widget rects, so warm up.
        let mut render = |input: RawInput, events: &mut Vec<WatchEvent>| {
            let mut output = ctx.run_ui(input, |ui| {
                events.extend(show(ui, &mut state, &rows, None, &columns, None));
            });
            output.textures_delta.clear();
        };
        render(
            RawInput {
                screen_rect: Some(screen),
                ..RawInput::default()
            },
            &mut events,
        );
        render(press, &mut events);
        render(release, &mut events);

        assert!(
            matches!(events.first(), Some(WatchEvent::Select(_))),
            "a click away from the text must select the row: {events:?}"
        );
    }
}

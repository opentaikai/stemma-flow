//! Global Citations category view: filter, sort, inspect and edit all citations.

use std::cmp::Ordering;

use egui::{RichText, Sense, Ui};
use egui_extras::{Column, TableBuilder};

use crate::db::citations::{CitationEdit, CitationListRow, CitationListUse};
use crate::gui::citations::{
    self, certainty_combo, citation_quality_summary, evidence_combo, information_combo,
    source_combo,
};
use crate::gui::date_picker::date_edit;
use crate::gui::drawer;
use crate::i18n::{tr, tr_args};
use crate::model::quality::{Certainty, EvidenceQuality, InformationQuality, SourceQuality};
use crate::model::timeline::date_sort_key;

const ROW_HEIGHT: f32 = 24.0;

/// Columns the table can sort by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CitationSort {
    Source,
    Owner,
    Page,
    Date,
    Quality,
}

impl CitationSort {
    fn label(self) -> &'static str {
        match self {
            Self::Source => "citations_view.column_source",
            Self::Owner => "citations_view.column_owner",
            Self::Page => "citations_view.column_page",
            Self::Date => "citations_view.column_date",
            Self::Quality => "citations_view.column_quality",
        }
    }
}

/// Editable citation fields for the selected row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CitationEditDraft {
    pub page: String,
    pub date: String,
    pub quality_source: Option<SourceQuality>,
    pub quality_information: Option<InformationQuality>,
    pub quality_evidence: Option<EvidenceQuality>,
    pub quality_certainty: Option<Certainty>,
}

impl CitationEditDraft {
    fn from_row(row: &CitationListRow) -> Self {
        Self {
            page: row.page.clone().unwrap_or_default(),
            date: row.data_date.clone().unwrap_or_default(),
            quality_source: row.quality_source,
            quality_information: row.quality_information,
            quality_evidence: row.quality_evidence,
            quality_certainty: row.quality_certainty,
        }
    }

    fn to_edit(&self, id: &str) -> CitationEdit {
        CitationEdit {
            id: id.to_string(),
            page: clean(&self.page),
            data_date: clean(&self.date),
            quality_source: self.quality_source,
            quality_information: self.quality_information,
            quality_evidence: self.quality_evidence,
            quality_certainty: self.quality_certainty,
        }
    }
}

fn clean(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// State owned by the Citations tab.
#[derive(Debug)]
pub struct CitationsViewState {
    pub citations: Vec<CitationListRow>,
    pub filter: String,
    pub source_filter: Option<String>,
    pub show_private: bool,
    pub sort: Option<(CitationSort, bool)>,
    pub selected: Option<String>,
    pub draft: Option<CitationEditDraft>,
    pub dirty: bool,
    pub loaded: bool,
    pub error: Option<String>,
}

impl Default for CitationsViewState {
    fn default() -> Self {
        Self {
            citations: Vec::new(),
            filter: String::new(),
            source_filter: None,
            show_private: true,
            sort: Some((CitationSort::Source, true)),
            selected: None,
            draft: None,
            dirty: false,
            loaded: false,
            error: None,
        }
    }
}

impl CitationsViewState {
    pub fn sync_selection(&mut self) {
        let selected_exists = self
            .selected
            .as_deref()
            .is_some_and(|id| self.citations.iter().any(|row| row.id == id));
        if !selected_exists {
            self.selected = None;
            self.draft = None;
            self.dirty = false;
            return;
        }
        if let Some(row) = self
            .selected
            .as_deref()
            .and_then(|id| self.citations.iter().find(|row| row.id == id))
            .cloned()
            && (!self.dirty || self.draft.is_none())
        {
            self.draft = Some(CitationEditDraft::from_row(&row));
            self.dirty = false;
        }
    }

    pub fn select(&mut self, id: Option<&str>) {
        self.selected = id.map(str::to_string);
        self.dirty = false;
        self.draft = self.selected.as_deref().and_then(|id| {
            self.citations
                .iter()
                .find(|row| row.id == id)
                .map(CitationEditDraft::from_row)
        });
    }
}

/// Navigation or editing requested from the Citations table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CitationsViewEvent {
    Save(CitationEdit),
    OpenSource(String),
    OpenPerson(String),
    OpenFamily(String),
    OpenEvent(String),
    Notes { citation_id: String, title: String },
    Tasks { citation_id: String, title: String },
}

/// Computed widths for the fixed citation table columns.
#[derive(Debug, Clone, Copy, PartialEq)]
struct CitationColumnWidths {
    source: f32,
    owner: f32,
    page: f32,
    date: f32,
}

fn column_widths(available: f32) -> CitationColumnWidths {
    let usable = (available - 48.0).max(40.0);
    CitationColumnWidths {
        source: usable * 0.24,
        owner: usable * 0.21,
        page: usable * 0.12,
        date: usable * 0.15,
    }
}

fn quality_summary(row: &CitationListRow) -> String {
    citation_quality_summary(
        row.quality_source,
        row.quality_information,
        row.quality_evidence,
        row.quality_certainty,
    )
}

/// Draws the Citations tab.
pub fn show(ui: &mut Ui, state: &mut CitationsViewState) -> Option<CitationsViewEvent> {
    let mut event = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("common.filter"));
        ui.add(
            egui::TextEdit::singleline(&mut state.filter)
                .hint_text(tr("citations_view.filter_hint")),
        );
        if ui
            .add_enabled(
                !state.filter.is_empty(),
                egui::Button::new(tr("common.clear")),
            )
            .clicked()
        {
            state.filter.clear();
        }
        ui.label(tr("citations.source"));
        let mut sources: Vec<(String, String)> = Vec::new();
        for row in &state.citations {
            if !sources
                .iter()
                .any(|(source_id, _)| source_id == &row.source_id)
            {
                sources.push((row.source_id.clone(), row.source_title.clone()));
            }
        }
        sources.sort_by(|left, right| {
            left.1
                .to_lowercase()
                .cmp(&right.1.to_lowercase())
                .then_with(|| left.0.cmp(&right.0))
        });
        let selected = state
            .source_filter
            .as_deref()
            .and_then(|id| sources.iter().find(|(source_id, _)| source_id == id))
            .map(|(_, title)| title.clone())
            .unwrap_or_else(|| tr("citations_view.all_sources").to_string());
        egui::ComboBox::from_id_salt("citations_source_filter")
            .selected_text(selected)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(
                        state.source_filter.is_none(),
                        tr("citations_view.all_sources"),
                    )
                    .clicked()
                {
                    state.source_filter = None;
                }
                for (source_id, title) in &sources {
                    let active = state.source_filter.as_deref() == Some(source_id.as_str());
                    if ui.selectable_label(active, title).clicked() {
                        state.source_filter = Some(source_id.clone());
                    }
                }
            });
        ui.checkbox(&mut state.show_private, tr("citations_view.show_private"));
    });

    if !state
        .selected
        .as_deref()
        .is_some_and(|id| state.citations.iter().any(|row| row.id == id))
    {
        state.selected = None;
        state.draft = None;
        state.dirty = false;
    }
    let visible = visible_indices(state);
    if let Some(error) = &state.error {
        ui.label(RichText::new(error).color(ui.visuals().error_fg_color));
    }
    ui.label(
        RichText::new(tr_args(
            "citations_view.showing",
            &[
                ("visible", visible.len().to_string()),
                ("total", state.citations.len().to_string()),
            ],
        ))
        .weak(),
    );
    if state.citations.is_empty() {
        ui.label(RichText::new(tr("citations_view.empty")).weak());
        return event;
    }
    if visible.is_empty() {
        ui.label(RichText::new(tr("citations_view.no_matches")).weak());
        return event;
    }

    let selected_id = state.selected.clone();
    let available = ui.available_height();
    let grid_height = (available * 0.5).max(140.0).min(available.max(0.0));
    let mut new_selected = None;
    ui.allocate_ui(egui::vec2(ui.available_width(), grid_height), |ui| {
        let widths = column_widths(ui.available_width());
        let mut sort_clicked = None;
        drawer::scrollable_table(ui, "citations_table", 720.0, |ui| {
            TableBuilder::new(ui)
                .striped(true)
                .column(Column::initial(widths.source).clip(true))
                .column(Column::initial(widths.owner).clip(true))
                .column(Column::initial(widths.page).clip(true))
                .column(Column::initial(widths.date).clip(true))
                .column(Column::remainder().clip(true))
                .header(22.0, |mut header| {
                    for column in [
                        CitationSort::Source,
                        CitationSort::Owner,
                        CitationSort::Page,
                        CitationSort::Date,
                        CitationSort::Quality,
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
                })
                .body(|body| {
                    body.rows(ROW_HEIGHT, visible.len(), |mut row| {
                        let Some(&index) = visible.get(row.index()) else {
                            return;
                        };
                        let Some(record) = state.citations.get(index) else {
                            return;
                        };
                        row.set_selected(selected_id.as_deref() == Some(record.id.as_str()));
                        row.col(|ui| {
                            if ui
                                .link(RichText::new(&record.source_title))
                                .on_hover_text(&record.source_title)
                                .clicked()
                            {
                                event =
                                    Some(CitationsViewEvent::OpenSource(record.source_id.clone()));
                            }
                        });
                        row.col(|ui| {
                            owner_cell(ui, record, &mut event);
                        });
                        row.col(|ui| {
                            let page = record.page.as_deref().unwrap_or_default();
                            if selectable_cell(ui, page, &record.id) {
                                new_selected = Some(record.id.clone());
                            }
                        });
                        row.col(|ui| {
                            let date = record.data_date.as_deref().unwrap_or_default();
                            if selectable_cell(ui, date, &record.id) {
                                new_selected = Some(record.id.clone());
                            }
                        });
                        row.col(|ui| {
                            let summary = quality_summary(record);
                            let response = ui.add(
                                egui::Label::new(summary.as_str())
                                    .truncate()
                                    .sense(Sense::click()),
                            );
                            if response.clicked() {
                                new_selected = Some(record.id.clone());
                            }
                            if summary.chars().count() > 40 {
                                response.on_hover_text(summary);
                            }
                        });
                    });
                });
        });
        if let Some(column) = sort_clicked {
            toggle_sort(state, column);
        }
    });
    if let Some(id) = new_selected
        && let Some(row) = state.citations.iter().find(|row| row.id == id).cloned()
    {
        state.selected = Some(id);
        state.draft = Some(CitationEditDraft::from_row(&row));
        state.dirty = false;
    }
    ui.separator();
    let detail_height = ui.available_height().max(0.0);
    ui.allocate_ui(egui::vec2(ui.available_width(), detail_height), |ui| {
        citation_detail(ui, state, &mut event);
    });
    let remaining = ui.available_height();
    if remaining > 0.1 {
        ui.allocate_space(egui::vec2(ui.available_width(), remaining));
    }
    event
}

fn selectable_cell(ui: &mut Ui, text: &str, _id: &str) -> bool {
    let shown = if text.trim().is_empty() {
        "\u{2014}"
    } else {
        text
    };
    ui.add(egui::Label::new(shown).truncate().sense(Sense::click()))
        .clicked()
}

fn owner_cell(ui: &mut Ui, record: &CitationListRow, event: &mut Option<CitationsViewEvent>) {
    let Some(use_) = record.uses.first() else {
        ui.label(RichText::new(tr("citations_view.unlinked")).weak().small());
        return;
    };
    let label = owner_label(use_);
    let clicked = if use_.person_id.is_some() || use_.family_id.is_some() {
        ui.link(label).clicked()
    } else {
        ui.label(label);
        false
    };
    if clicked {
        if let Some(person_id) = &use_.person_id {
            *event = Some(CitationsViewEvent::OpenPerson(person_id.clone()));
        } else if let Some(family_id) = &use_.family_id {
            *event = Some(CitationsViewEvent::OpenFamily(family_id.clone()));
        }
    }
    if record.uses.len() > 1 {
        let all: Vec<String> = record.uses.iter().map(owner_label).collect();
        ui.label(
            RichText::new(format!("+{}", record.uses.len() - 1))
                .weak()
                .small(),
        )
        .on_hover_text(all.join("\n"));
    }
    if record.private {
        ui.label(RichText::new(tr("citations_view.private")).weak().small());
    }
}

fn owner_label(use_: &CitationListUse) -> String {
    let label = use_.owner_label.trim();
    if !label.is_empty() {
        return label.to_string();
    }
    if use_.person_id.is_some() || use_.family_id.is_some() {
        tr("notes.unknown_owner").to_string()
    } else {
        tr("citations_view.unlinked").to_string()
    }
}

fn citation_detail(
    ui: &mut Ui,
    state: &mut CitationsViewState,
    event: &mut Option<CitationsViewEvent>,
) {
    let Some(selected) = state.selected.as_deref() else {
        ui.label(RichText::new(tr("citations_view.select_prompt")).weak());
        return;
    };
    let Some(record) = state
        .citations
        .iter()
        .find(|row| row.id == selected)
        .cloned()
    else {
        ui.label(RichText::new(tr("citations_view.select_prompt")).weak());
        return;
    };
    if state.draft.is_none() {
        state.draft = Some(CitationEditDraft::from_row(&record));
    }
    egui::ScrollArea::vertical()
        .id_salt("citation_detail")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .link(RichText::new(&record.source_title).strong())
                    .clicked()
                {
                    *event = Some(CitationsViewEvent::OpenSource(record.source_id.clone()));
                }
                if let Some(page) = record
                    .page
                    .as_deref()
                    .filter(|page| !page.trim().is_empty())
                {
                    ui.label(RichText::new(page).weak());
                }
                if let Some(date) = record
                    .data_date
                    .as_deref()
                    .filter(|date| !date.trim().is_empty())
                {
                    ui.label(RichText::new(date).weak());
                }
                if record.private {
                    ui.label(RichText::new(tr("citations_view.private")).weak().small());
                }
            });
            ui.separator();
            ui.label(RichText::new(tr("citations_view.uses")).strong());
            if record.uses.is_empty() {
                ui.label(RichText::new(tr("citations_view.unlinked")).weak());
            } else {
                for use_ in &record.uses {
                    ui.horizontal_wrapped(|ui| {
                        let label = event_use_label(use_);
                        if ui.link(label).clicked() {
                            *event = Some(CitationsViewEvent::OpenEvent(use_.event_id.clone()));
                        }
                        if let Some(place) = use_
                            .place
                            .as_deref()
                            .filter(|place| !place.trim().is_empty())
                        {
                            ui.label(RichText::new(place).weak());
                        }
                        let owner = owner_label(use_);
                        if use_.person_id.is_some() || use_.family_id.is_some() {
                            if ui.link(owner).clicked() {
                                if let Some(person_id) = &use_.person_id {
                                    *event =
                                        Some(CitationsViewEvent::OpenPerson(person_id.clone()));
                                } else if let Some(family_id) = &use_.family_id {
                                    *event =
                                        Some(CitationsViewEvent::OpenFamily(family_id.clone()));
                                }
                            }
                        } else {
                            ui.label(RichText::new(owner).weak());
                        }
                        if use_.private {
                            ui.label(RichText::new(tr("citations_view.private")).weak().small());
                        }
                    });
                }
            }
            if record
                .data_text
                .as_deref()
                .is_some_and(|text| !text.trim().is_empty())
                || record
                    .media_type
                    .as_deref()
                    .is_some_and(|text| !text.trim().is_empty())
            {
                ui.separator();
                if let Some(text) = record
                    .data_text
                    .as_deref()
                    .filter(|text| !text.trim().is_empty())
                {
                    ui.label(RichText::new(text).weak());
                }
                if let Some(media) = record
                    .media_type
                    .as_deref()
                    .filter(|text| !text.trim().is_empty())
                {
                    ui.label(RichText::new(media).weak().small());
                }
            }
            ui.separator();
            let Some(draft) = state.draft.as_mut() else {
                return;
            };
            let record_id = record.id.clone();
            let mut dirty = state.dirty;
            ui.push_id("citations_view_editor", |ui| {
                egui::Grid::new("citation_view_fields")
                    .num_columns(2)
                    .spacing([8.0, 4.0])
                    .show(ui, |ui| {
                        ui.label(tr("citations.page"));
                        if ui.text_edit_singleline(&mut draft.page).changed() {
                            dirty = true;
                        }
                        ui.end_row();

                        ui.label(tr("citations.date"));
                        if date_edit(ui, &mut draft.date, "citation_view_date") {
                            dirty = true;
                        }
                        ui.end_row();

                        ui.label(tr("citations.source"));
                        if source_combo(ui, &mut draft.quality_source) {
                            dirty = true;
                        }
                        ui.end_row();

                        ui.label(tr("citations.information"));
                        if information_combo(ui, &mut draft.quality_information) {
                            dirty = true;
                        }
                        ui.end_row();

                        ui.label(tr("citations.evidence"));
                        if evidence_combo(ui, &mut draft.quality_evidence) {
                            dirty = true;
                        }
                        ui.end_row();

                        ui.label(tr("citations.certainty"));
                        if certainty_combo(ui, &mut draft.quality_certainty) {
                            dirty = true;
                        }
                        ui.end_row();
                    });
            });
            state.dirty = dirty;
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(dirty, egui::Button::new(tr("citations.save")))
                    .clicked()
                    && let Some(draft) = state.draft.as_ref()
                {
                    *event = Some(CitationsViewEvent::Save(draft.to_edit(&record_id)));
                }
                if ui.small_button(tr("citations.notes")).clicked() {
                    *event = Some(CitationsViewEvent::Notes {
                        citation_id: record_id.clone(),
                        title: tr_args(
                            "citations.notes_title",
                            &[("title", record.source_title.clone())],
                        ),
                    });
                }
                if ui.small_button(tr("citations.tasks")).clicked() {
                    *event = Some(CitationsViewEvent::Tasks {
                        citation_id: record_id.clone(),
                        title: tr_args(
                            "citations.tasks_title",
                            &[("title", record.source_title.clone())],
                        ),
                    });
                }
            });
        });
}

fn event_use_label(use_: &CitationListUse) -> String {
    match use_.event_type.as_str() {
        "BIRTH" | "DEATH" | "MARRIAGE" => {
            citations::use_label(&use_.event_type, use_.event_date.as_deref())
        }
        _ => {
            let label = use_.event_label.trim();
            let base = if label.is_empty() {
                use_.event_type.as_str()
            } else {
                label
            };
            match use_
                .event_date
                .as_deref()
                .map(str::trim)
                .filter(|date| !date.is_empty())
            {
                Some(date) => format!("{base} ({date})"),
                None => base.to_string(),
            }
        }
    }
}

fn visible_indices(state: &CitationsViewState) -> Vec<usize> {
    let needle = state.filter.trim().to_lowercase();
    let mut indices: Vec<usize> = state
        .citations
        .iter()
        .enumerate()
        .filter(|(_, record)| {
            if record.private && !state.show_private {
                return false;
            }
            if let Some(source_filter) = &state.source_filter
                && &record.source_id != source_filter
            {
                return false;
            }
            if needle.is_empty() {
                return true;
            }
            let mut haystack = format!(
                "{} {} {} {} {}",
                record.source_title,
                record.page.as_deref().unwrap_or_default(),
                record.data_date.as_deref().unwrap_or_default(),
                record.data_text.as_deref().unwrap_or_default(),
                quality_summary(record),
            );
            for use_ in &record.uses {
                haystack.push(' ');
                haystack.push_str(&use_.event_type);
                haystack.push(' ');
                haystack.push_str(&use_.event_label);
                haystack.push(' ');
                haystack.push_str(use_.event_date.as_deref().unwrap_or_default());
                haystack.push(' ');
                haystack.push_str(use_.place.as_deref().unwrap_or_default());
                haystack.push(' ');
                haystack.push_str(&owner_label(use_));
            }
            haystack.to_lowercase().contains(&needle)
        })
        .map(|(index, _)| index)
        .collect();
    if let Some((column, ascending)) = state.sort {
        indices.sort_by(|&left, &right| {
            let (Some(left), Some(right)) = (state.citations.get(left), state.citations.get(right))
            else {
                return Ordering::Equal;
            };
            let owner = |record: &CitationListRow| {
                record
                    .uses
                    .first()
                    .map(owner_label)
                    .unwrap_or_else(|| tr("citations_view.unlinked").to_string())
            };
            let order = match column {
                CitationSort::Source => text_cmp(&left.source_title, &right.source_title)
                    .then_with(|| page_cmp(left, right)),
                CitationSort::Owner => text_cmp(&owner(left), &owner(right))
                    .then_with(|| text_cmp(&left.source_title, &right.source_title)),
                CitationSort::Page => page_cmp(left, right)
                    .then_with(|| text_cmp(&left.source_title, &right.source_title)),
                CitationSort::Date => date_cmp(left, right, ascending),
                CitationSort::Quality => text_cmp(&quality_summary(left), &quality_summary(right)),
            };
            if column == CitationSort::Date || ascending {
                order
            } else {
                order.reverse()
            }
        });
    }
    indices
}

fn text_cmp(left: &str, right: &str) -> Ordering {
    left.to_lowercase().cmp(&right.to_lowercase())
}

fn page_cmp(left: &CitationListRow, right: &CitationListRow) -> Ordering {
    text_cmp(
        left.page.as_deref().unwrap_or_default(),
        right.page.as_deref().unwrap_or_default(),
    )
}

fn date_cmp(left: &CitationListRow, right: &CitationListRow, ascending: bool) -> Ordering {
    let left_key = date_sort_key(left.data_date.as_deref().unwrap_or_default());
    let right_key = date_sort_key(right.data_date.as_deref().unwrap_or_default());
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

fn toggle_sort(state: &mut CitationsViewState, column: CitationSort) {
    state.sort = match state.sort {
        Some((active, ascending)) if active == column => Some((active, !ascending)),
        _ => Some((column, true)),
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, RawInput};

    fn use_row(owner: &str) -> CitationListUse {
        CitationListUse {
            event_id: "e1".to_string(),
            event_type: "BIRTH".to_string(),
            event_label: "Birth".to_string(),
            event_date: Some("1900".to_string()),
            place_id: None,
            place: Some("London".to_string()),
            person_id: Some("p1".to_string()),
            family_id: None,
            husband_id: None,
            wife_id: None,
            owner_label: owner.to_string(),
            private: false,
        }
    }

    fn row(
        id: &str,
        source: &str,
        owner: &str,
        page: &str,
        date: Option<&str>,
        private: bool,
    ) -> CitationListRow {
        CitationListRow {
            id: id.to_string(),
            source_id: format!("s-{id}"),
            source_title: source.to_string(),
            page: Some(page.to_string()),
            data_date: date.map(str::to_string),
            data_text: None,
            media_type: None,
            quality_source: Some(SourceQuality::Original),
            quality_information: None,
            quality_evidence: None,
            quality_certainty: None,
            uses: vec![use_row(owner)],
            private,
        }
    }

    fn state() -> CitationsViewState {
        CitationsViewState {
            citations: vec![
                row("c1", "Parish Book", "Ada King", "12", Some("1900"), false),
                row("c2", "Census", "Bo King", "7", Some("1850"), true),
            ],
            ..CitationsViewState::default()
        }
    }

    #[test]
    fn filters_by_text_source_and_privacy() {
        let mut state = state();
        assert_eq!(visible_indices(&state), vec![1, 0]);
        state.filter = "parish".to_string();
        assert_eq!(visible_indices(&state), vec![0]);
        state.filter.clear();
        state.source_filter = Some("s-c1".to_string());
        assert_eq!(visible_indices(&state), vec![0]);
        state.source_filter = None;
        state.show_private = false;
        assert_eq!(visible_indices(&state), vec![0]);
    }

    #[test]
    fn sorts_by_date_and_source() {
        let mut state = state();
        state.sort = Some((CitationSort::Date, true));
        assert_eq!(visible_indices(&state), vec![1, 0]);
        state.sort = Some((CitationSort::Date, false));
        assert_eq!(visible_indices(&state), vec![0, 1]);
        state.sort = Some((CitationSort::Source, true));
        assert_eq!(visible_indices(&state), vec![1, 0]);
    }

    #[test]
    fn selection_syncs_edit_draft() {
        let mut state = state();
        state.select(Some("c1"));
        assert_eq!(state.selected.as_deref(), Some("c1"));
        let draft = state.draft.as_ref().expect("draft");
        assert_eq!(draft.page, "12");
        assert_eq!(draft.date, "1900");
        state.dirty = true;
        state.sync_selection();
        assert_eq!(state.draft.as_ref().expect("draft").page, "12");
        state.selected = Some("missing".to_string());
        state.sync_selection();
        assert!(state.selected.is_none());
        assert!(state.draft.is_none());
    }

    #[test]
    fn tab_renders_headless() {
        let ctx = Context::default();
        let mut state = state();
        state.select(Some("c1"));
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            assert!(show(ui, &mut state).is_none());
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }

    #[test]
    fn column_widths_fit_available_width() {
        for available in [360.0, 520.0, 900.0, 1400.0] {
            let widths = column_widths(available);
            let fixed = widths.source + widths.owner + widths.page + widths.date;
            assert!(
                fixed + 48.0 < available,
                "fixed widths overflow at {available}"
            );
        }
    }
}

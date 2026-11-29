//! Change-history report dialog and preview table.

use chrono::NaiveDate;
use egui::{Context, RichText, Window};
use egui_extras::{Column, TableBuilder};

use crate::i18n::{tr, tr_args};
use crate::model::audit::{
    AUDIT_CATEGORIES, AuditExportFormat, AuditFilter, AuditLogRow, category_label_key,
};

const PREVIEW_LIMIT: usize = 200;

/// State owned by the change-history window.
#[derive(Debug, Clone)]
pub struct AuditReportState {
    pub open: bool,
    pub from: String,
    pub to: String,
    pub record: String,
    pub category: Option<String>,
    pub include_drafts: bool,
    pub format: AuditExportFormat,
    pub rows: Vec<AuditLogRow>,
    pub total: usize,
    pub error: Option<String>,
}

impl Default for AuditReportState {
    fn default() -> Self {
        Self {
            open: false,
            from: String::new(),
            to: String::new(),
            record: String::new(),
            category: None,
            include_drafts: false,
            format: AuditExportFormat::Html,
            rows: Vec::new(),
            total: 0,
            error: None,
        }
    }
}

impl AuditReportState {
    /// Parses the date fields into a query filter.
    pub fn filter(&self) -> Result<AuditFilter, String> {
        let from = parse_date(&self.from)?;
        let to = parse_date(&self.to)?;
        if let (Some(from), Some(to)) = (from, to)
            && from > to
        {
            return Err(tr("audit.report.invalid_range").to_string());
        }
        Ok(AuditFilter {
            from,
            to,
            record: self.record.clone(),
            category: self.category.clone(),
            include_drafts: self.include_drafts,
        })
    }
}

/// What the dialog asks the shell to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditReportEvent {
    Apply(AuditFilter),
    Export(AuditFilter, AuditExportFormat),
}

/// Draws the dialog; `None` keeps it open.
pub fn show(ctx: &Context, state: &mut AuditReportState) -> Option<AuditReportEvent> {
    if !state.open {
        return None;
    }
    let mut open = true;
    let mut event = None;
    Window::new(tr("audit.report.title"))
        .id(egui::Id::unique("audit_report_window"))
        .collapsible(false)
        .resizable(true)
        .default_width(900.0)
        .default_height(520.0)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.label(RichText::new(tr("audit.report.intro")).weak().small());
            ui.horizontal(|ui| {
                ui.label(tr("audit.report.from"));
                ui.add(egui::TextEdit::singleline(&mut state.from).desired_width(90.0));
                ui.label(tr("audit.report.to"));
                ui.add(egui::TextEdit::singleline(&mut state.to).desired_width(90.0));
                ui.label(tr("audit.report.record"));
                ui.add(egui::TextEdit::singleline(&mut state.record).desired_width(140.0));
                ui.label(tr("audit.report.category"));
                let selected = state
                    .category
                    .as_deref()
                    .and_then(category_label_key)
                    .map(tr)
                    .unwrap_or(tr("audit.report.any_category"));
                egui::ComboBox::from_id_salt("audit_category_filter")
                    .selected_text(selected)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut state.category,
                            None,
                            tr("audit.report.any_category"),
                        );
                        for (key, label) in AUDIT_CATEGORIES {
                            ui.selectable_value(
                                &mut state.category,
                                Some(key.to_string()),
                                tr(label),
                            );
                        }
                    });
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut state.include_drafts, tr("audit.report.include_drafts"));
                ui.label(tr("audit.report.format"));
                for format in [
                    AuditExportFormat::Html,
                    AuditExportFormat::Pdf,
                    AuditExportFormat::Csv,
                ] {
                    ui.selectable_value(&mut state.format, format, tr(format.label_key()));
                }
            });
            if let Some(error) = &state.error {
                ui.label(
                    RichText::new(error)
                        .color(ui.visuals().error_fg_color)
                        .small(),
                );
            }
            ui.horizontal(|ui| {
                if ui.button(tr("audit.report.apply")).clicked() {
                    match state.filter() {
                        Ok(filter) => {
                            state.error = None;
                            event = Some(AuditReportEvent::Apply(filter));
                        }
                        Err(message) => state.error = Some(message),
                    }
                }
                if ui.button(tr("audit.report.export")).clicked() {
                    match state.filter() {
                        Ok(filter) => {
                            state.error = None;
                            event = Some(AuditReportEvent::Export(filter, state.format));
                        }
                        Err(message) => state.error = Some(message),
                    }
                }
                if ui.button(tr("common.close")).clicked() {
                    state.open = false;
                }
            });
            ui.separator();
            ui.label(
                RichText::new(tr_args(
                    "audit.report.showing",
                    &[
                        ("shown", state.rows.len().to_string()),
                        ("total", state.total.to_string()),
                    ],
                ))
                .weak()
                .small(),
            );
            if state.rows.is_empty() {
                ui.label(RichText::new(tr("audit.report.empty")).weak().small());
                return;
            }
            TableBuilder::new(ui)
                .striped(true)
                .max_scroll_height(300.0)
                .column(Column::initial(130.0).at_least(110.0))
                .column(Column::initial(150.0).at_least(110.0))
                .column(Column::initial(80.0).at_least(70.0))
                .column(Column::initial(140.0).at_least(90.0))
                .column(Column::remainder().at_least(160.0))
                .header(20.0, |mut header| {
                    for key in [
                        "audit.report.column_date",
                        "audit.report.column_record",
                        "audit.report.column_action",
                        "audit.report.column_changes",
                        "audit.report.column_explanation",
                    ] {
                        header.col(|ui| {
                            ui.label(RichText::new(tr(key)).strong());
                        });
                    }
                })
                .body(|body| {
                    body.rows(22.0, state.rows.len(), |mut row_ui| {
                        let row = &state.rows[row_ui.index()];
                        row_ui.col(|ui| {
                            ui.label(&row.created_at);
                        });
                        row_ui.col(|ui| {
                            ui.label(record_text(row));
                        });
                        row_ui.col(|ui| {
                            ui.label(action_text(row));
                        });
                        row_ui.col(|ui| {
                            ui.label(row.changed_fields().join(", "));
                        });
                        row_ui.col(|ui| {
                            ui.label(explanation_text(row));
                        });
                    });
                });
        });
    if !open {
        state.open = false;
    }
    event
}

/// Rows requested for the preview.
pub fn preview_limit() -> Option<usize> {
    Some(PREVIEW_LIMIT)
}

fn parse_date(value: &str) -> Result<Option<NaiveDate>, String> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| tr("audit.report.invalid_date").to_string())
}

fn record_text(row: &AuditLogRow) -> String {
    if row.entity_label.trim().is_empty() {
        row.entity_id.clone()
    } else {
        row.entity_label.clone()
    }
}

fn action_text(row: &AuditLogRow) -> String {
    row.action_label_key()
        .map(tr)
        .unwrap_or(row.action.as_str())
        .to_string()
}

fn explanation_text(row: &AuditLogRow) -> String {
    let category = category_label_key(&row.category).map(tr).unwrap_or("");
    match (category.is_empty(), row.explanation.trim().is_empty()) {
        (false, false) => format!("{category}: {}", row.explanation.trim()),
        (false, true) => category.to_string(),
        (true, false) => row.explanation.trim().to_string(),
        (true, true) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filter_validates_dates_and_order() {
        let mut state = AuditReportState::default();
        assert_eq!(
            state.filter().expect("empty filter"),
            AuditFilter::default()
        );
        state.from = "2026-02-01".into();
        state.to = "2026-01-01".into();
        assert!(state.filter().is_err(), "reversed range is rejected");
        state.from = "nope".into();
        state.to.clear();
        assert!(state.filter().is_err(), "invalid date is rejected");
    }

    #[test]
    fn dialog_renders_headless() {
        let ctx = Context::default();
        let mut state = AuditReportState {
            open: true,
            ..AuditReportState::default()
        };
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = show(ui.ctx(), &mut state);
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }
}

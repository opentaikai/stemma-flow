//! Semantic database check and repair window.

use std::collections::HashSet;
use std::path::PathBuf;

use egui::{Color32, Context, RichText, Ui, Window};

use crate::db::semantic::{
    SemanticCategory, SemanticCategoryReport, SemanticRepairResult, SemanticReport,
    SemanticSeverity,
};
use crate::i18n::{tr, tr_args};

const OK_COLOR: Color32 = Color32::from_rgb(34, 197, 94);
const ERROR_COLOR: Color32 = Color32::from_rgb(220, 38, 38);
const WARNING_COLOR: Color32 = Color32::from_rgb(217, 119, 6);

/// State of the semantic check window.
#[derive(Debug, Default)]
pub struct SemanticCheckState {
    pub open: bool,
    pub scanning: bool,
    pub repairing: bool,
    pub report: Option<SemanticReport>,
    pub selection: HashSet<SemanticCategory>,
    pub confirm: bool,
    pub result: Option<(SemanticRepairResult, Option<PathBuf>)>,
    pub error: Option<String>,
}

impl SemanticCheckState {
    pub fn open(&mut self) {
        *self = Self {
            open: true,
            scanning: true,
            ..Self::default()
        };
    }
}

/// What the semantic window asks the shell to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemanticCheckEvent {
    Scan,
    Repair(Vec<SemanticCategory>),
}

/// Draws the semantic check window.
pub fn show(ctx: &Context, state: &mut SemanticCheckState) -> Option<SemanticCheckEvent> {
    if !state.open {
        return None;
    }
    let mut open = true;
    let mut event = None;
    Window::new(tr("semantic.title"))
        .id(egui::Id::unique("semantic_check_window"))
        .collapsible(false)
        .resizable(true)
        .vscroll(true)
        .default_width(760.0)
        .default_height(640.0)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.label(RichText::new(tr("semantic.description")).weak().small());
            ui.horizontal(|ui| {
                let busy = state.scanning || state.repairing;
                if ui
                    .add_enabled(!busy, egui::Button::new(tr("semantic.scan")))
                    .clicked()
                {
                    state.scanning = true;
                    state.confirm = false;
                    state.result = None;
                    state.error = None;
                    event = Some(SemanticCheckEvent::Scan);
                }
                if ui
                    .add_enabled(
                        !busy && state.report.is_some(),
                        egui::Button::new(tr("semantic.select_repairable")),
                    )
                    .clicked()
                {
                    state.selection = SemanticCategory::REPAIRABLE.into_iter().collect();
                }
                if ui
                    .add_enabled(
                        !busy && !state.selection.is_empty(),
                        egui::Button::new(tr("semantic.select_none")),
                    )
                    .clicked()
                {
                    state.selection.clear();
                }
            });
            if state.scanning {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(tr("semantic.scanning")).weak());
                });
            }
            if state.repairing {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(tr("semantic.repairing")).weak());
                });
            }
            if let Some(error) = &state.error {
                ui.label(RichText::new(error).color(ui.visuals().error_fg_color));
            }
            if let Some((result, backup)) = &state.result {
                ui.separator();
                ui.label(
                    RichText::new(tr_args(
                        "semantic.result",
                        &[
                            ("fixed", result.fixed.to_string()),
                            ("skipped", result.skipped.to_string()),
                            ("remaining", result.report_after.total.to_string()),
                        ],
                    ))
                    .color(OK_COLOR)
                    .strong(),
                );
                if let Some(path) = backup {
                    ui.label(
                        RichText::new(tr_args(
                            "semantic.backup_created",
                            &[("path", path.display().to_string())],
                        ))
                        .weak()
                        .small(),
                    );
                }
            }
            ui.separator();
            if ui.button(tr("common.close")).clicked() {
                state.open = false;
                return;
            }
            ui.separator();

            let Some(report) = state.report.as_ref() else {
                if !state.scanning && !state.repairing {
                    ui.label(RichText::new(tr("semantic.not_scanned")).weak());
                }
                return;
            };
            ui.label(
                RichText::new(tr_args(
                    "semantic.summary",
                    &[
                        ("total", report.total.to_string()),
                        ("repairable", report.repairable.to_string()),
                        ("review", report.review.to_string()),
                    ],
                ))
                .strong(),
            );
            if report.total == 0 {
                ui.label(
                    RichText::new(tr("semantic.healthy"))
                        .color(OK_COLOR)
                        .strong(),
                );
            }
            ui.label(RichText::new(tr("semantic.problems_hint")).weak().small());
            let mut selection = state.selection.clone();
            egui::ScrollArea::vertical()
                .id_salt("semantic_categories")
                .max_height(420.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for category in &report.categories {
                        category_row(ui, category, &mut selection);
                    }
                });
            state.selection = selection;

            if !state.selection.is_empty() {
                ui.separator();
                if state.confirm {
                    let categories = state.selection.len();
                    let issues = selected_issue_count(report, &state.selection);
                    ui.label(
                        RichText::new(tr_args(
                            "semantic.confirm",
                            &[
                                ("categories", categories.to_string()),
                                ("issues", issues.to_string()),
                            ],
                        ))
                        .color(ERROR_COLOR)
                        .strong(),
                    );
                    ui.label(
                        RichText::new(tr("semantic.backup_required"))
                            .color(WARNING_COLOR)
                            .small(),
                    );
                    ui.horizontal(|ui| {
                        if ui
                            .add(egui::Button::new(
                                RichText::new(tr("semantic.repair")).strong(),
                            ))
                            .clicked()
                        {
                            let categories: Vec<SemanticCategory> = SemanticCategory::ALL
                                .into_iter()
                                .filter(|category| state.selection.contains(category))
                                .collect();
                            state.confirm = false;
                            state.repairing = true;
                            state.result = None;
                            state.error = None;
                            event = Some(SemanticCheckEvent::Repair(categories));
                        }
                        if ui.button(tr("common.cancel")).clicked() {
                            state.confirm = false;
                        }
                    });
                } else if ui
                    .add_enabled(
                        !state.scanning && !state.repairing,
                        egui::Button::new(RichText::new(tr("semantic.repair_selected")).strong()),
                    )
                    .clicked()
                {
                    state.confirm = true;
                }
            }
        });
    if !open {
        state.open = false;
    }
    event
}

fn selected_issue_count(report: &SemanticReport, selection: &HashSet<SemanticCategory>) -> usize {
    report
        .categories
        .iter()
        .filter(|category| selection.contains(&category.category))
        .map(|category| category.count)
        .sum()
}

fn category_row(
    ui: &mut Ui,
    category: &SemanticCategoryReport,
    selection: &mut HashSet<SemanticCategory>,
) {
    ui.push_id(category.category, |ui| {
        ui.horizontal_wrapped(|ui| {
            if category.category.is_repairable() {
                let mut selected = selection.contains(&category.category);
                if ui.checkbox(&mut selected, "").changed() {
                    if selected {
                        selection.insert(category.category);
                    } else {
                        selection.remove(&category.category);
                    }
                }
            } else {
                ui.label(
                    RichText::new(tr("semantic.review_only"))
                        .color(WARNING_COLOR)
                        .small(),
                );
            }
            ui.label(
                RichText::new(tr(category.category.label_key()))
                    .strong()
                    .small(),
            );
            ui.label(RichText::new(category.count.to_string()).weak().small());
        });
        ui.label(
            RichText::new(tr(category.category.hint_key()))
                .weak()
                .small(),
        );
        ui.collapsing(
            format!("{} ({})", tr("semantic.details"), category.sample.len()),
            |ui| {
                for issue in &category.sample {
                    ui.push_id(&issue.key, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if let Some(color) = severity_color(issue.severity) {
                                ui.label(
                                    RichText::new(tr(issue.severity.label_key()))
                                        .color(color)
                                        .small(),
                                );
                            }
                            ui.label(RichText::new(&issue.title).strong().small());
                        });
                        if !issue.details.is_empty() {
                            ui.label(
                                RichText::new(issue.details.join(" \u{00b7} "))
                                    .weak()
                                    .small(),
                            );
                        }
                    });
                }
                if category.truncated {
                    ui.label(RichText::new(tr("semantic.truncated")).weak().small());
                }
            },
        );
        ui.separator();
    });
}

fn severity_color(severity: SemanticSeverity) -> Option<Color32> {
    match severity {
        SemanticSeverity::Error => Some(ERROR_COLOR),
        SemanticSeverity::Warning => Some(WARNING_COLOR),
        SemanticSeverity::Review => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::semantic::SemanticCategoryReport;
    use egui::{Context, RawInput};

    fn report() -> SemanticReport {
        SemanticReport {
            categories: vec![SemanticCategoryReport {
                category: SemanticCategory::DanglingLinks,
                count: 1,
                sample: Vec::new(),
                truncated: false,
            }],
            total: 1,
            repairable: 1,
            review: 0,
            duration_ms: 1,
        }
    }

    #[test]
    fn window_renders_and_exposes_repair_selection() {
        let ctx = Context::default();
        let mut state = SemanticCheckState::default();
        state.open();
        state.scanning = false;
        state.report = Some(report());
        state.selection.insert(SemanticCategory::DanglingLinks);
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            assert!(show(ui.ctx(), &mut state).is_none());
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
        assert!(state.open);
        assert_eq!(state.selection.len(), 1);
    }
}

//! Menu bar, status bar and welcome dashboard.

use crate::app::status_text::{job_outcome_text, running_text, status_message_text};
use crate::app::{RunningJob, UiStatus};
use crate::gui::welcome::WelcomeAction;
use crate::gui::{icons, tabs, welcome};
use crate::i18n::{tr, tr_args};
use eframe::Frame;
use egui::Color32;
use egui::RichText;
use egui::Ui;

use super::TreeWindow;

impl TreeWindow {
    pub(super) fn top_panel(&mut self, ui: &mut Ui, frame: &mut Frame) {
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button(tr("menu.file"), |ui| {
                if ui.button(tr("menu.new_tree")).clicked() {
                    ui.close();
                    self.create_new_tree(frame);
                }
                if ui.button(tr("menu.open_tree")).clicked() {
                    ui.close();
                    self.open_tree(frame);
                }
                if ui.button(tr("menu.import_gedcom")).clicked() {
                    ui.close();
                    if self.app.active_db().is_some() {
                        self.import_gedcom();
                    } else {
                        self.import_gedcom_new();
                    }
                }
                let can_export = self.app.active_db().is_some() && !self.app.is_busy();
                if ui
                    .add_enabled(can_export, egui::Button::new(tr("menu.export_gedcom")))
                    .clicked()
                {
                    ui.close();
                    self.export_options = crate::gedcom::ExportOptions::default();
                    self.show_export = true;
                }
                ui.separator();
                if ui
                    .add_enabled(
                        self.app.active_db().is_some() && !self.app.is_busy(),
                        egui::Button::new(tr("menu.backup_tree")),
                    )
                    .clicked()
                {
                    ui.close();
                    self.app.begin_backup();
                }
                if ui
                    .add_enabled(
                        !self.app.is_busy(),
                        egui::Button::new(tr("menu.restore_backup")),
                    )
                    .clicked()
                {
                    ui.close();
                    self.app.begin_restore();
                }
                if !self.recent.is_empty() {
                    self.recent_menu(ui, frame);
                }
                if self.app.active_db().is_some() {
                    ui.separator();
                    if ui.button(tr("menu.close_tree")).clicked() {
                        ui.close();
                        self.app.close_tree();
                    }
                }
                ui.separator();
                if ui.button(tr("menu.settings")).clicked() {
                    ui.close();
                    self.show_settings = true;
                }
                ui.separator();
                if ui.button(tr("menu.quit")).clicked() {
                    ui.close();
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            if self.app.active_db().is_some() {
                let mut surname_first = self.session.tree_settings.surname_first;
                let mut changed = None;
                ui.menu_button(tr("menu.view"), |ui| {
                    if ui
                        .checkbox(&mut surname_first, tr("menu.surname_first"))
                        .changed()
                    {
                        changed = Some(surname_first);
                    }
                });
                if let Some(value) = changed {
                    self.set_surname_first(value);
                }
            }
            if self.large_tree.is_none() {
                ui.menu_button(tr("tools.menu"), |ui| {
                    if self.app.active_db().is_some()
                        && !self.app.is_busy()
                        && ui.button(tr("tools.find")).clicked()
                    {
                        ui.close();
                        self.find.open = true;
                    }
                    if ui.button(tr("tools.calculator")).clicked() {
                        ui.close();
                        self.open_relationship_calculator();
                    }
                    if self.app.active_db().is_some()
                        && !self.app.is_busy()
                        && ui.button(tr("tools.event_comparison")).clicked()
                    {
                        ui.close();
                        self.open_event_comparison();
                    }
                    if ui.button(tr("tools.date_calculator")).clicked() {
                        ui.close();
                        self.date_calculator.open = true;
                    }
                    if ui.button(tr("tools.soundex")).clicked() {
                        ui.close();
                        self.soundex.open = true;
                    }
                    if self.app.active_db().is_some()
                        && ui.button(tr("tools.merge_people")).clicked()
                    {
                        ui.close();
                        self.open_merge_dialog(self.app.selected_person_id().map(str::to_string));
                    }
                    if self.app.active_db().is_some()
                        && !self.app.is_busy()
                        && ui.button(tr("tools.database")).clicked()
                    {
                        ui.close();
                        self.open_database_tools();
                    }
                    if self.app.active_db().is_some()
                        && !self.app.is_busy()
                        && ui.button(tr("tools.dataclean")).clicked()
                    {
                        ui.close();
                        self.open_data_clean();
                    }
                    if self.app.active_db().is_some()
                        && !self.app.is_busy()
                        && ui.button(tr("tools.placeclean")).clicked()
                    {
                        ui.close();
                        self.open_place_clean();
                    }
                    if self.app.active_db().is_some()
                        && !self.app.is_busy()
                        && ui.button(tr("tools.geocode")).clicked()
                    {
                        ui.close();
                        self.open_geocode();
                    }
                    if self.app.active_db().is_some()
                        && !self.app.is_busy()
                        && ui.button(tr("tools.gazetteer")).clicked()
                    {
                        ui.close();
                        self.open_gazetteer();
                    }
                    if self.app.active_db().is_some()
                        && !self.app.is_busy()
                        && ui.button(tr("tools.media_repair")).clicked()
                    {
                        ui.close();
                        self.open_media_repair();
                    }
                    if self.app.active_db().is_some()
                        && !self.app.is_busy()
                        && ui.button(tr("tools.share_bundle")).clicked()
                    {
                        ui.close();
                        self.open_share_bundle();
                    }
                    if self.app.active_db().is_some()
                        && !self.app.is_busy()
                        && ui.button(tr("tools.replace")).clicked()
                    {
                        ui.close();
                        self.search_replace.open = true;
                    }
                });
            }
            if self.large_tree.is_none() {
                ui.menu_button(tr("menu.reports"), |ui| {
                    let can_report = self.app.active_db().is_some() && !self.app.is_busy();
                    let report = |ui: &mut Ui, label: &str| {
                        ui.add_enabled(can_report, egui::Button::new(label))
                            .clicked()
                    };
                    if report(ui, tr("tools.photo_tree")) {
                        ui.close();
                        self.open_photo_tree();
                    }
                    if report(ui, tr("tools.scrapbook")) {
                        ui.close();
                        self.open_scrapbook();
                    }
                    ui.separator();
                    if report(ui, tr("tools.pedigree_chart")) {
                        ui.close();
                        self.open_pedigree_chart();
                    }
                    if report(ui, tr("tools.fan_chart")) {
                        ui.close();
                        self.open_fan_chart();
                    }
                    if report(ui, tr("tools.hourglass_chart")) {
                        ui.close();
                        self.open_hourglass_chart();
                    }
                    if report(ui, tr("tools.wall_chart")) {
                        ui.close();
                        self.open_wall_chart();
                    }
                    ui.separator();
                    if report(ui, tr("tools.ahnentafel_list")) {
                        ui.close();
                        self.open_ahnentafel_list();
                    }
                    if report(ui, tr("tools.descendant_list")) {
                        ui.close();
                        self.open_descendant_list();
                    }
                    if report(ui, tr("tools.family_sheet")) {
                        ui.close();
                        self.open_family_sheet();
                    }
                    if report(ui, tr("tools.individual_summary")) {
                        ui.close();
                        self.open_individual_summary();
                    }
                    if report(ui, tr("tools.individual_list")) {
                        ui.close();
                        self.open_individual_list();
                    }
                    if report(ui, tr("tools.kinship_report")) {
                        ui.close();
                        self.open_kinship_report();
                    }
                    if report(ui, tr("tools.calendar_reports")) {
                        ui.close();
                        self.open_calendar_report();
                    }
                    if report(ui, tr("tools.timeline")) {
                        ui.close();
                        self.open_timeline();
                    }
                    if report(ui, tr("tools.administrative_lists")) {
                        ui.close();
                        self.open_administrative_lists();
                    }
                    if report(ui, tr("tools.audit_log")) {
                        self.open_audit_report();
                    }
                    if report(ui, tr("tools.cleanup_reports")) {
                        ui.close();
                        self.open_cleanup_reports();
                    }
                    ui.separator();
                    if report(ui, tr("tools.family_book")) {
                        ui.close();
                        self.open_family_book();
                    }
                    if report(ui, tr("tools.website")) {
                        ui.close();
                        self.open_website_export();
                    }
                    ui.separator();
                    if ui.button(tr("tools.print_settings")).clicked() {
                        ui.close();
                        self.open_print_settings();
                    }
                });
            }
            if self.app.active_db().is_some() {
                let items = &self.session.bookmarks;
                let mut chosen = None;
                let mut removed = None;
                ui.menu_button(tr("bookmarks.menu"), |ui| {
                    if items.is_empty() {
                        ui.label(egui::RichText::new(tr("bookmarks.empty")).weak());
                    }
                    for bookmark in items {
                        ui.horizontal(|ui| {
                            if ui.button(&bookmark.name).clicked() {
                                chosen = Some(bookmark.person_id.clone());
                                ui.close();
                            }
                            if ui
                                .small_button("×")
                                .on_hover_text(tr("bookmarks.remove"))
                                .clicked()
                            {
                                removed = Some(bookmark.person_id.clone());
                            }
                        });
                    }
                });
                if let Some(person_id) = chosen {
                    self.focus_person(&person_id);
                }
                if let Some(person_id) = removed {
                    self.remove_bookmark(&person_id);
                }
            }
            ui.menu_button(tr("menu.help"), |ui| {
                if ui.button(tr("menu.about")).clicked() {
                    ui.close();
                    self.show_about = true;
                }
                ui.separator();
                if ui.button(tr("menu.report_bug")).clicked() {
                    ui.close();
                    ui.ctx()
                        .open_url(egui::OpenUrl::same_tab(crate::gui::about::ISSUES_URL));
                }
            });
            if let Some(path) = self.app.active_db() {
                let label = tr_args("menu.active_tree", &[("name", welcome::display_name(path))]);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(egui::RichText::new(label).weak());
                });
            }
        });
        let rect = ui.max_rect();
        ui.painter().hline(
            rect.x_range(),
            rect.bottom(),
            egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color),
        );
    }

    pub(super) fn workspace_toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            let can_back = self.session.history.can_back();
            let back_tint = if can_back {
                ui.visuals().text_color()
            } else {
                ui.visuals().weak_text_color()
            };
            let back = ui
                .add_enabled(
                    can_back,
                    egui::Button::new(
                        icons::chevron_left()
                            .fit_to_exact_size(egui::vec2(18.0, 18.0))
                            .tint(back_tint),
                    ),
                )
                .on_hover_text(tr("nav.back"));
            if back.clicked() {
                self.navigate_back();
            }
            let can_forward = self.session.history.can_forward();
            let forward_tint = if can_forward {
                ui.visuals().text_color()
            } else {
                ui.visuals().weak_text_color()
            };
            let forward = ui
                .add_enabled(
                    can_forward,
                    egui::Button::new(
                        icons::chevron_right()
                            .fit_to_exact_size(egui::vec2(18.0, 18.0))
                            .tint(forward_tint),
                    ),
                )
                .on_hover_text(tr("nav.forward"));
            if forward.clicked() {
                self.navigate_forward();
            }
            let selected = self.app.selected_person_id().is_some();
            let bookmarked = self.selected_is_bookmarked();
            let mark_tint = if !selected {
                ui.visuals().weak_text_color()
            } else if bookmarked {
                Color32::from_rgb(245, 158, 11)
            } else {
                ui.visuals().text_color()
            };
            let mark = (if bookmarked {
                icons::star_filled()
            } else {
                icons::star_outline()
            })
            .fit_to_exact_size(egui::vec2(18.0, 18.0))
            .tint(mark_tint);
            let tooltip = if bookmarked {
                tr("bookmarks.remove_current")
            } else {
                tr("bookmarks.add_current")
            };
            if ui
                .add_enabled(selected, egui::Button::new(mark))
                .on_hover_text(tooltip)
                .clicked()
            {
                self.toggle_selected_bookmark();
            }
            ui.separator();
            tabs::buttons(ui, &mut self.tab);
        });
    }

    pub(super) fn recent_menu(&mut self, ui: &mut Ui, frame: &mut Frame) {
        let mut chosen = None;
        ui.menu_button(tr("menu.recent"), |ui| {
            for path in self.recent.clone().iter().take(welcome::RECENT_CAP) {
                let name = welcome::display_name(path);
                if ui
                    .button(name)
                    .on_hover_text(path.display().to_string())
                    .clicked()
                {
                    chosen = Some(path.clone());
                    ui.close();
                }
            }
        });
        if let Some(path) = chosen {
            self.open_tree_at(path, frame);
        }
    }

    pub(super) fn status_bar(&mut self, ui: &mut Ui) {
        let status = self.app.status().clone();
        ui.horizontal(|ui| match status {
            UiStatus::Idle => {
                ui.label(tr("status.ready"));
            }
            UiStatus::Running(job) => {
                ui.spinner();
                ui.label(running_text(job));
                match job {
                    RunningJob::Importing => {
                        if let Some(records) = self.app.import_progress() {
                            ui.label(
                                RichText::new(tr_args(
                                    "running.import_progress",
                                    &[("records", records.to_string())],
                                ))
                                .weak()
                                .small(),
                            );
                        }
                        if ui.button(tr("common.cancel")).clicked() {
                            self.app.cancel_import();
                        }
                    }
                    RunningJob::Exporting => {
                        if let Some((done, total)) = self.app.export_progress() {
                            ui.label(
                                RichText::new(tr_args(
                                    "running.export_progress",
                                    &[("done", done.to_string()), ("total", total.to_string())],
                                ))
                                .weak()
                                .small(),
                            );
                            if total > 0 {
                                ui.add(
                                    egui::ProgressBar::new(done as f32 / total as f32)
                                        .desired_width(160.0),
                                );
                            }
                        }
                        if ui.button(tr("common.cancel")).clicked() {
                            self.app.cancel_export();
                        }
                    }
                    _ => {}
                }
            }
            UiStatus::Success(message) => {
                ui.colored_label(
                    Color32::from_rgb(34, 197, 94),
                    status_message_text(&message),
                );
            }
            UiStatus::Job(outcome) => {
                let color = if outcome.is_error() {
                    Color32::from_rgb(239, 68, 68)
                } else {
                    Color32::from_rgb(34, 197, 94)
                };
                ui.colored_label(color, job_outcome_text(&outcome));
            }
            UiStatus::Cancelled => {
                ui.colored_label(Color32::from_gray(150), tr("status.cancelled"));
            }
            UiStatus::Error(message) => {
                ui.colored_label(Color32::from_rgb(239, 68, 68), message);
            }
        });
    }

    pub(super) fn welcome(&mut self, ui: &mut Ui, frame: &mut Frame) {
        let Some(action) = welcome::show(ui, &self.recent) else {
            return;
        };
        match action {
            WelcomeAction::CreateNew => self.create_new_tree(frame),
            WelcomeAction::OpenTree => self.open_tree(frame),
            WelcomeAction::ImportGedcom => self.import_gedcom_new(),
            WelcomeAction::RestoreBackup => self.app.begin_restore(),
            WelcomeAction::OpenRecent(path) => self.open_tree_at(path, frame),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{JobOutcome, StatusMessage};

    #[test]
    fn toolbar_icons_render_headless() {
        let ctx = egui::Context::default();
        egui_extras::install_image_loaders(&ctx);
        let mut window = super::TreeWindow::new(crate::app::StemmaApp::new(), None);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            window.workspace_toolbar(ui);
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty(), "the toolbar paints");
    }

    #[test]
    fn job_outcomes_substitute_all_placeholders() {
        let imported = job_outcome_text(&JobOutcome::Imported {
            people: 5,
            families: 2,
            events: 3,
            citations: 1,
            participants: 0,
            warnings: 2,
        });
        assert!(imported.contains('5'));
        assert!(!imported.contains('{'), "{imported}");

        let backed_up = job_outcome_text(&JobOutcome::BackedUp {
            path: "/tmp/tree-backup.zip".into(),
            media_included: 2,
            media_missing: 1,
        });
        assert!(backed_up.contains('2'));
        assert!(backed_up.contains('1'));
        assert!(backed_up.contains("tree-backup.zip"));
        assert!(!backed_up.contains('{'), "{backed_up}");

        let bundle = job_outcome_text(&JobOutcome::ShareBundleExported {
            path: "/tmp/family-share".into(),
            media: 3,
            total_bytes: 4096,
            database_bytes: 1024,
        });
        assert!(bundle.contains('3'));
        assert!(bundle.contains("4096"));
        assert!(bundle.contains("1024"));
        assert!(bundle.contains("family-share"));
        assert!(!bundle.contains('{'), "{bundle}");
    }

    #[test]
    fn status_messages_render_arguments_and_plurals() {
        let added = status_message_text(&StatusMessage {
            key: "status.person_added",
            args: vec![("name", "Ada King".to_string())],
            plural: None,
        });
        assert!(added.contains("Ada King"), "{added}");
        assert!(!added.contains('{'), "{added}");

        let replaced = status_message_text(&StatusMessage {
            key: "status.fields_replaced",
            args: Vec::new(),
            plural: Some(3),
        });
        assert!(replaced.contains('3'), "{replaced}");
        assert!(!replaced.contains('{'), "{replaced}");
    }

    #[test]
    fn every_running_job_has_localized_text() {
        let jobs = [
            RunningJob::Importing,
            RunningJob::Exporting,
            RunningJob::ChoosingBackupDestination,
            RunningJob::ChoosingRestoreSource,
            RunningJob::RunningMaintenance,
            RunningJob::ChoosingReportDestination,
            RunningJob::ChoosingSvgDestination,
            RunningJob::ChoosingWebsiteDestination,
            RunningJob::ChoosingShareBundleDestination,
            RunningJob::Geocoding,
        ];
        for job in jobs {
            let text = running_text(job);
            assert!(!text.is_empty(), "{job:?}");
            assert!(!text.contains('{'), "{job:?}: {text}");
        }
    }
}

//! The main egui window: menu bar, status bar, welcome dashboard and the
//! interactive canvas.

mod actions;
mod canvas_state;
mod focused_graph;
mod inspector_actions;
mod inspector_state;
mod large_jobs;
mod large_tree;
mod lifecycle;
mod loading;
mod paged_people;
mod panels;
mod records_browser;
mod reports;
mod tree_session;

use loading::loadable;

use super::about;
use super::advanced_search;
use super::associations_view;
use super::citations_view;
use super::command_palette;
use super::couples;
use super::database_tools;
use super::dataclean as dataclean_ui;
use super::date_calculator;
use super::event_comparison;
use super::event_editor;
use super::events;
use super::fact_types;
use super::file_prompt;
use super::find_everywhere;
use super::gazetteer;
use super::geocode;
use super::import_report;
use super::lds;
use super::map;
use super::media;
use super::media_repair;
use super::merge as merge_dialog;
use super::notes_view;
use super::pedigree;
use super::place_clean;
use super::places;
use super::print_settings;
use super::relationship_calculator;
use super::repositories;
use super::research;
use super::search_replace;
use super::semantic_check;
use super::settings;
use super::soundex;
use super::sources;
use super::tasks;
use super::view_mode::ViewMode;
use super::watchlist;
use crate::app::StemmaApp;
use crate::app::UiStatus;
use crate::config::AppConfig;
use crate::gedcom::ImportReport;
use crate::i18n;
use crate::model::relationship::Kinship;
use eframe::{App, Frame};
use egui::Color32;
use egui::Ui;
use std::path::PathBuf;

const HINT_TEXT: &str = "Import a GEDCOM file to begin";
const HINT_COLOR: Color32 = Color32::from_gray(150);
const RECENT_TREES_KEY: &str = "recent_trees";

/// Converts a typed app error into user-facing text, localizing lock contention.
pub(super) fn error_text(error: &crate::error::AppError) -> String {
    if error.is_lock() {
        crate::i18n::tr("status.database_busy").to_string()
    } else {
        error.to_string()
    }
}

/// Converts a typed app error into status text, localizing lock contention.
pub(super) fn error_status(error: crate::error::AppError) -> UiStatus {
    UiStatus::Error(error_text(&error))
}

#[derive(Debug, Clone)]
pub(super) struct RelationshipCache {
    root_id: String,
    person_id: String,
    tree_revision: u64,
    kinship: Option<Kinship>,
}

/// Root widget owning the canvas view state, the recent-trees list and the
/// scene rebuilt from SQLite whenever the active tree changes.
pub struct TreeWindow {
    pub(super) app: StemmaApp,
    pub(super) canvas: canvas_state::CanvasState,
    pub(super) recent: Vec<PathBuf>,
    pub(super) view: ViewMode,
    pub(super) command_palette: command_palette::CommandPaletteState,
    pub(super) watch: watchlist::WatchState,
    pub(super) advanced_search: advanced_search::AdvancedSearchState,
    pub(super) find: find_everywhere::FindState,
    pub(super) search_replace: search_replace::SearchReplaceState,
    pub(super) couples: couples::CouplesState,
    pub(super) couple_rows: Vec<crate::model::couples::Couple>,
    pub(super) couple_rows_stale: bool,
    pub(super) association_view: associations_view::AssociationViewState,
    pub(super) relationship_calculator: relationship_calculator::RelationshipCalculatorState,
    pub(super) event_comparison: event_comparison::EventComparisonState,
    pub(super) merge: merge_dialog::MergeState,
    pub(super) db_tools: database_tools::DatabaseToolsState,
    pub(super) semantic_check: semantic_check::SemanticCheckState,
    pub(super) data_clean: dataclean_ui::DataCleanState,
    pub(super) place_clean: place_clean::PlaceCleanState,
    pub(super) geocode: geocode::GeocodeState,
    pub(super) gazetteer: gazetteer::GazetteerState,
    pub(super) date_calculator: date_calculator::DateCalculatorState,
    pub(super) association_rows: Vec<crate::db::associations::AssociationViewRow>,
    pub(super) places: places::PlacesState,
    pub(super) map: map::MapState,
    pub(super) media: media::MediaState,
    pub(super) events: events::EventsState,
    pub(super) notes: notes_view::NotesViewState,
    pub(super) citations_view: citations_view::CitationsViewState,
    pub(super) media_repair: media_repair::MediaRepairState,
    pub(super) media_attach: Option<media::MediaAttachState>,
    pub(super) research: research::ResearchState,
    pub(super) task_attach: Option<tasks::TaskAttachState>,
    pub(super) reports: reports::ReportCenter,
    pub(super) print_settings: print_settings::PrintSettingsState,
    pub(super) event_editor: Option<event_editor::EventEditor>,
    pub(super) lds: Option<lds::LdsOrdinanceState>,
    pub(super) pedigree: pedigree::PedigreeState,
    pub(super) fact_types: fact_types::FactTypesState,
    pub(super) sources: sources::SourcesState,
    pub(super) soundex: soundex::SoundexState,
    pub(super) repositories: repositories::RepositoriesState,
    pub(super) session: tree_session::TreeSession,
    pub(super) inspector: inspector_state::InspectorState,
    pub(super) large_jobs: large_jobs::LargeTreeJobs,
    pub(super) large_tree: Option<large_tree::LargeTreeState>,
    pub(super) large_tree_policy: crate::model::tree_scale::LargeTreePolicy,
    pub(super) config: AppConfig,
    pub(super) show_settings: bool,
    pub(super) show_about: bool,
    pub(super) file_prompt: file_prompt::FilePrompt,
    pub(super) show_export: bool,
    pub(super) export_options: crate::gedcom::ExportOptions,
    pub(super) pending_apply: bool,
    pub(super) import_report: Option<ImportReport>,
    pub(super) show_import_report: bool,
}

impl TreeWindow {
    /// Restores the recent-trees list from `storage` (when the persistence
    /// feature is on), reopens the most recent entry when its database
    /// still loads, and loads the initial scene.
    pub fn new(app: StemmaApp, storage: Option<&dyn eframe::Storage>) -> Self {
        let recent = storage
            .and_then(|storage| eframe::get_value::<Vec<PathBuf>>(storage, RECENT_TREES_KEY))
            .unwrap_or_default();
        let config_load = AppConfig::load_with_warning();
        let mut window = Self {
            app,
            canvas: canvas_state::CanvasState::default(),
            recent,
            view: ViewMode::default(),
            command_palette: command_palette::CommandPaletteState::default(),
            watch: watchlist::WatchState::default(),
            advanced_search: advanced_search::AdvancedSearchState::default(),
            find: find_everywhere::FindState::default(),
            search_replace: search_replace::SearchReplaceState::default(),
            couples: couples::CouplesState::default(),
            couple_rows: Vec::new(),
            couple_rows_stale: false,
            association_view: associations_view::AssociationViewState::default(),
            relationship_calculator: relationship_calculator::RelationshipCalculatorState::default(
            ),
            event_comparison: event_comparison::EventComparisonState::default(),
            merge: merge_dialog::MergeState::default(),
            db_tools: database_tools::DatabaseToolsState::default(),
            semantic_check: semantic_check::SemanticCheckState::default(),
            data_clean: dataclean_ui::DataCleanState::default(),
            place_clean: place_clean::PlaceCleanState::default(),
            geocode: geocode::GeocodeState::default(),
            gazetteer: gazetteer::GazetteerState::default(),
            date_calculator: date_calculator::DateCalculatorState::default(),
            association_rows: Vec::new(),
            places: places::PlacesState::default(),
            map: map::MapState::default(),
            media: media::MediaState::default(),
            events: events::EventsState::default(),
            notes: notes_view::NotesViewState::default(),
            citations_view: citations_view::CitationsViewState::default(),
            media_repair: media_repair::MediaRepairState::default(),
            media_attach: None,
            research: research::ResearchState::default(),
            task_attach: None,
            reports: reports::ReportCenter::default(),
            print_settings: print_settings::PrintSettingsState::default(),
            event_editor: None,
            lds: None,
            pedigree: pedigree::PedigreeState::default(),
            fact_types: fact_types::FactTypesState::default(),
            sources: sources::SourcesState::default(),
            soundex: soundex::SoundexState::default(),
            repositories: repositories::RepositoriesState::default(),
            session: tree_session::TreeSession::default(),
            inspector: inspector_state::InspectorState::default(),
            large_jobs: large_jobs::LargeTreeJobs::default(),
            large_tree: None,
            large_tree_policy: crate::model::tree_scale::LargeTreePolicy::default(),
            config: config_load.config,
            show_settings: false,
            show_about: false,
            file_prompt: file_prompt::FilePrompt::default(),
            show_export: false,
            export_options: crate::gedcom::ExportOptions::default(),
            pending_apply: true,
            import_report: None,
            show_import_report: false,
        };
        i18n::set_language(&window.config.language);
        if let Some(warning) = config_load.warning {
            window.app.set_status(UiStatus::Error(warning.message()));
        }
        window
            .app
            .set_print_profiles(window.config.print_profiles.clone());
        window.app.set_report_format(window.config.report_format);
        if let Some(last) = window.recent.first().cloned() {
            if loadable(&last) {
                window.app.activate_tree(last);
            } else {
                window.recent.remove(0);
            }
        }
        window.reload_scene();
        window
    }

    /// Shows the tree-scoped and global modal dialogs in their fixed z-order.
    fn show_modals(&mut self, ctx: &egui::Context) {
        if self.app.active_db().is_some() {
            self.show_relation_window(ctx);
            self.show_new_person_window(ctx);
            self.show_participant_window(ctx);
            self.show_association_window(ctx);
            self.show_media_attach(ctx);
            self.show_media_repair_window(ctx);
            self.show_person_editor(ctx);
            self.show_photo_tree_window(ctx);
            self.show_scrapbook_window(ctx);
            self.show_pedigree_chart_window(ctx);
            self.show_family_sheet_window(ctx);
            self.show_family_book_window(ctx);
            self.show_website_export_window(ctx);
            self.show_share_bundle_window(ctx);
            self.show_individual_summary_window(ctx);
            self.show_individual_list_window(ctx);
            self.show_ahnentafel_list_window(ctx);
            self.show_descendant_list_window(ctx);
            self.show_kinship_report_window(ctx);
            self.show_calendar_report_window(ctx);
            self.show_timeline_window(ctx);
            self.show_administrative_lists_window(ctx);
            self.show_cleanup_report_window(ctx);
            self.show_audit_report(ctx);
            self.show_fan_chart_window(ctx);
            self.show_hourglass_chart_window(ctx);
            self.show_wall_chart_window(ctx);
            self.show_print_settings_window(ctx);
            self.show_event_editor(ctx);
            self.show_lds_ordinances(ctx);
            self.show_relationship_calculator(ctx);
            self.show_event_comparison(ctx);
            self.show_merge_window(ctx);
            self.show_database_tools(ctx);
            self.show_semantic_check(ctx);
            self.show_data_clean_window(ctx);
            self.show_place_clean_window(ctx);
            self.show_geocode_window(ctx);
            self.show_gazetteer_window(ctx);
            self.show_advanced_search_window(ctx);
            self.show_find_window(ctx);
            self.show_search_replace_window(ctx);
            self.show_task_attach(ctx);
            self.show_notes(ctx);
            self.show_export_dialog(ctx);
        }
        self.show_date_calculator(ctx);
        self.show_soundex(ctx);
    }
}

impl App for TreeWindow {
    fn ui(&mut self, ui: &mut Ui, frame: &mut Frame) {
        self.apply_pending_config(ui.ctx());
        self.app.poll();
        if self.app.is_maintenance() {
            egui::CentralPanel::default().show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(ui.available_height() * 0.4);
                    ui.spinner();
                    ui.label(
                        egui::RichText::new(crate::i18n::tr("db_tools.running"))
                            .strong()
                            .size(16.0),
                    );
                });
            });
            ui.ctx().request_repaint();
            return;
        }
        if self.app.active_db().is_some()
            && self.large_tree.is_none()
            && !self.app.is_busy()
            && ui.input_mut(|input| {
                input.consume_key(
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                    egui::Key::F,
                )
            })
        {
            self.find.open = true;
        }
        self.sync_scene();
        self.poll_large_tree_jobs();
        if self.app.active_db().is_some() && self.large_tree.is_none() && !self.app.is_busy() {
            if ui.input_mut(|input| input.consume_key(egui::Modifiers::ALT, egui::Key::ArrowLeft)) {
                self.navigate_back();
            }
            if ui.input_mut(|input| input.consume_key(egui::Modifiers::ALT, egui::Key::ArrowRight))
            {
                self.navigate_forward();
            }
            if ui.input_mut(|input| {
                input.consume_key(
                    egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                    egui::Key::D,
                )
            }) {
                self.toggle_selected_bookmark();
            }
        }
        if self.apply_pending_recent() {
            self.save_recent(frame);
        }
        if let Some(report) = self.app.take_new_import_report()
            && !report.warnings.is_empty()
        {
            self.import_report = Some(report);
            self.show_import_report = true;
        }
        if self.app.is_busy() {
            ui.ctx().request_repaint();
        }

        let palette_available = self.app.active_db().is_some() && self.large_tree.is_none();
        if palette_available {
            if command_palette::toggle_shortcut(ui.ctx()) {
                self.command_palette.toggle();
            }
        } else {
            self.command_palette.close();
        }

        let visuals = ui.visuals();
        let system_fill = if visuals.dark_mode {
            egui::Color32::from_rgb(34, 38, 43)
        } else {
            egui::Color32::from_rgb(236, 239, 243)
        };
        egui::Panel::top("menu_bar")
            .frame(
                egui::Frame::new()
                    .fill(system_fill)
                    .inner_margin(egui::Margin {
                        left: 8,
                        right: 8,
                        top: 3,
                        bottom: 0,
                    }),
            )
            .show(ui, |ui| self.top_panel(ui, frame));
        if self.app.active_db().is_some() && self.large_tree.is_none() {
            egui::Panel::top("tab_bar").show(ui, |ui| self.workspace_toolbar(ui));
        }
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        let active_view = self.view;
        if self.app.active_db().is_some() && self.large_tree.is_none() && active_view.is_drawer() {
            let max_drawer_width = (ui.available_width() * 0.55).clamp(340.0, 680.0);
            let mut expanded = true;
            egui::Panel::right("secondary_drawer")
                .resizable(true)
                .min_size(320.0)
                .default_size(420.0)
                .max_size(max_drawer_width)
                .show_collapsible(ui, &mut expanded, |ui| {
                    self.secondary_drawer(ui, active_view);
                });
            if !expanded {
                self.view = ViewMode::Graph;
            }
        }
        if self.app.active_db().is_some()
            && self.large_tree.is_none()
            && self.app.selected_person_id().is_some()
        {
            let max_inspector_width = (ui.available_width() * 0.5).clamp(300.0, 600.0);
            // New state id resets oversized panel widths persisted before
            // the inspector width-expansion fix.
            egui::Panel::right("person_inspector_v2")
                .min_size(300.0)
                .default_size(340.0)
                .max_size(max_inspector_width)
                .show(ui, |ui| self.person_inspector(ui));
        }
        if self.app.active_db().is_some() {
            egui::CentralPanel::default().show(ui, |ui| {
                if self.large_tree.is_some() {
                    self.large_tree_view(ui);
                } else {
                    match self.view {
                        ViewMode::Graph => self.canvas(ui),
                        ViewMode::People => self.watch_list(ui),
                        ViewMode::Map => self.map_tab(ui),
                        ViewMode::Media => self.media_tab(ui),
                        // Secondary views render in the right drawer above.
                        ViewMode::Couples
                        | ViewMode::Associations
                        | ViewMode::Places
                        | ViewMode::Events
                        | ViewMode::Research
                        | ViewMode::Notes
                        | ViewMode::Citations
                        | ViewMode::Sources
                        | ViewMode::Repositories
                        | ViewMode::FactTypes => self.canvas(ui),
                    }
                }
            });
        } else {
            self.welcome(ui, frame);
        }
        if let Some(view) = self.command_palette.show(ui.ctx()) {
            self.view = view;
        }
        self.show_modals(ui.ctx());
        let audit_mode_before = self.session.tree_settings.audit_mode;
        if self.show_settings
            && let Some(error) = settings::show(
                ui.ctx(),
                &mut self.config,
                &mut self.session.tree_settings,
                &mut self.show_settings,
            )
        {
            self.app.set_status(UiStatus::Error(error));
        }
        if self.session.tree_settings.audit_mode != audit_mode_before {
            match self
                .app
                .set_audit_mode(self.session.tree_settings.audit_mode)
            {
                Ok(()) => self
                    .app
                    .set_status(UiStatus::success("status.audit_mode_saved")),
                Err(error) => {
                    self.session.tree_settings.audit_mode = audit_mode_before;
                    self.app.set_status(error_status(error));
                }
            }
        }
        about::show(ui.ctx(), &mut self.show_about);
        self.show_file_prompt(ui.ctx(), frame);
        if self.show_import_report
            && let Some(report) = self.import_report.as_ref()
        {
            import_report::show(ui.ctx(), report, &mut self.show_import_report);
        }
        self.track_history();
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, RECENT_TREES_KEY, &self.recent);
    }
}

#[cfg(test)]
mod tests {
    use super::loading::{load_error, loadable, pan_centering};
    use super::*;
    use crate::app::JobEvent;
    use crate::db;
    use crate::db::groups::GroupDraft;
    use crate::db::merge::MergeDraft;
    use crate::db::people::{ParentRole, PersonDetails};
    use crate::db::places::PlaceDraft;
    use crate::db::sources::SourceDraft;
    use crate::geocode::GazetteerHit;
    use crate::gui::canvas::ViewportState;
    use crate::gui::event_editor::EventEditorOutcome;
    use crate::gui::fact_types::FactTypesEvent;
    use crate::gui::inspector;
    use crate::gui::inspector::InspectorAction;
    use crate::gui::inspector::RelationForm;
    use crate::gui::inspector::RelationKind;
    use crate::gui::media::MediaEvent;
    use crate::gui::places::PlacesEvent;
    use crate::gui::repositories::RepositoriesEvent;
    use crate::gui::sources::SourcesEvent;
    use crate::gui::welcome;
    use crate::model::geocode::{GeocodeOutcome, GeocodeReport, GeocodeResult};
    use crate::model::media_repair::MediaRepairMatch;
    use crate::model::quality::SourceQuality;
    use egui::{Pos2, Rect, vec2};
    use std::collections::HashMap;
    use std::path::Path;

    fn temp_path(extension: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "stemma-flow-window-{}.{}",
            uuid::Uuid::new_v4(),
            extension
        ))
    }

    fn import_people(db_file: &Path, ged: &str) {
        let ged_file = temp_path("ged");
        std::fs::write(&ged_file, ged).expect("temp gedcom must be writable");
        crate::app::perform_import(db_file, &ged_file).expect("import must succeed");
        let _ = std::fs::remove_file(&ged_file);
    }

    fn wait_for_large_jobs(window: &mut TreeWindow) {
        for _ in 0..500 {
            window.poll_large_tree_jobs();
            let busy = window.large_tree.as_ref().is_some_and(|state| {
                state.search_token.is_some()
                    || state.people.token.is_some()
                    || state.records.token.is_some()
                    || state.graph.as_ref().is_some_and(|graph| {
                        graph.tree_token.is_some() || graph.context_token.is_some()
                    })
            });
            if !busy {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("large-tree jobs did not finish");
    }

    #[derive(Default)]
    struct MapStorage(HashMap<String, String>);

    impl eframe::Storage for MapStorage {
        fn get_string(&self, key: &str) -> Option<String> {
            self.0.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            self.0.insert(key.to_string(), value);
        }
        fn remove_string(&mut self, key: &str) {
            self.0.remove(key);
        }
        fn flush(&mut self) {}
    }

    #[test]
    fn pan_centering_moves_the_target_to_the_viewport_centre() {
        let rect = Rect::from_min_size(Pos2::new(10.0, 20.0), vec2(800.0, 600.0));
        let target = Pos2::new(120.0, 340.0);
        for zoom in [0.3, 1.0, 2.5] {
            let viewport = ViewportState {
                pan: pan_centering(target, zoom),
                zoom,
            };
            let screen = viewport.canvas_to_screen(target, rect);
            assert!(
                (screen - rect.center()).length() < 0.01,
                "zoom {zoom} must centre the target"
            );
        }
    }

    #[test]
    fn window_starts_with_an_empty_scene_when_no_tree_is_active() {
        let window = TreeWindow::new(StemmaApp::new(), None);
        assert!(window.canvas.scene.nodes.is_empty());
        assert!(
            window.canvas.pending_framing,
            "first frame must centre the view"
        );
    }

    #[test]
    fn first_frame_fits_the_whole_scene_into_the_viewport() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n0 @I2@ INDI\n1 NAME Maria /Ekdahl/\n\
             0 @I3@ INDI\n1 NAME Elsa /Ahlberg/\n0 TRLR\n",
        );
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        assert!(window.canvas.pending_framing, "a fresh scene wants framing");
        window.pedigree.mode = crate::gui::pedigree::GraphMode::All;
        window.rebuild_scene_layout();
        assert_eq!(window.canvas.scene.nodes.len(), 3);

        let viewport_rect = Rect::from_min_size(Pos2::ZERO, vec2(1200.0, 800.0));
        window.canvas.fit_scene(viewport_rect);

        for node in &window.canvas.scene.nodes {
            let screen = window
                .canvas
                .viewport
                .screen_rect(node.bounds, viewport_rect);
            assert!(
                screen.min.x >= viewport_rect.min.x - 0.5
                    && screen.max.x <= viewport_rect.max.x + 0.5
                    && screen.min.y >= viewport_rect.min.y - 0.5
                    && screen.max.y <= viewport_rect.max.y + 0.5,
                "node {} must be visible after framing",
                node.person_id
            );
        }
        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn window_ignores_a_database_file_that_cannot_be_read() {
        let path = temp_path("db");
        let mut app = StemmaApp::new();
        app.activate_tree(&path);
        let window = TreeWindow::new(app, None);
        assert!(
            window.canvas.scene.nodes.is_empty(),
            "an unreadable tree degrades to an empty scene"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn sync_scene_reloads_after_an_import_event() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        assert_eq!(
            window.canvas.scene.nodes.len(),
            1,
            "the imported person must be laid out"
        );

        window
            .app
            .apply_event(JobEvent::Imported(crate::gedcom::ImportReport {
                people: 1,
                families: 0,
                child_links: 0,
                events: 0,
                citations: 0,
                participants: 0,
                source_version: None,
                warnings: Vec::new(),
            }));
        assert!(
            window.app.has_pending_changes(),
            "the tree changed but the scene has not synced yet"
        );
        window.sync_scene();
        assert!(!window.app.has_pending_changes());
        assert_eq!(window.canvas.scene.nodes.len(), 1, "scene stays consistent");

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn sync_scene_reloads_when_the_active_tree_switches() {
        let db_one = temp_path("db");
        let db_two = temp_path("db");
        import_people(
            &db_one,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n0 TRLR\n",
        );
        import_people(
            &db_two,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Anna /Berg/\n1 FAMS @F1@\n\
             0 @I2@ INDI\n1 NAME Bo /Berg/\n1 FAMS @F1@\n\
             0 @F1@ FAM\n1 HUSB @I1@\n1 WIFE @I2@\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_one);
        let mut window = TreeWindow::new(app, None);
        assert_eq!(window.canvas.scene.nodes.len(), 1);

        window.app.activate_tree(&db_two);
        window.sync_scene();
        assert_eq!(
            window.canvas.scene.nodes.len(),
            2,
            "switching databases reloads without a generation bump"
        );
        assert_eq!(window.session.seen_db, Some(db_two.clone()));

        let _ = std::fs::remove_file(&db_one);
        let _ = std::fs::remove_file(&db_two);
    }

    #[test]
    fn large_tree_mode_skips_the_full_load_and_scene() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n1 FAMS @F1@\n\
             0 @I2@ INDI\n1 NAME Maria /Ekdahl/\n1 FAMS @F1@\n\
             0 @I3@ INDI\n1 NAME Elsa /Ahlberg/\n1 FAMC @F1@\n\
             0 @F1@ FAM\n1 HUSB @I1@\n1 WIFE @I2@\n1 CHIL @I3@\n0 TRLR\n",
        );

        let person_id = {
            let conn = db::open_connection(&db_file).expect("benchmark tree opens");
            let person_id: String = conn
                .query_row(
                    "SELECT id FROM people WHERE given_name = 'Johan'",
                    [],
                    |row| row.get(0),
                )
                .expect("fixture person");
            db::bookmarks::toggle_bookmark(&conn, &person_id).expect("bookmark fixture person");
            conn.execute(
                "INSERT INTO places (id, name) VALUES ('pl-test', 'Test Place')",
                [],
            )
            .expect("fixture place");
            person_id
        };

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        assert_eq!(
            window.canvas.scene.nodes.len(),
            3,
            "the small tree loads normally first"
        );

        window.large_tree_policy.people_threshold = 2;
        window.reload_scene();

        let state = window.large_tree.as_ref().expect("large-tree mode");
        assert_eq!(state.scale.people, 3);
        assert_eq!(state.scale.families, 1);
        assert_eq!(state.scale.events, 0);
        assert_eq!(state.bookmarks.len(), 1, "bookmarks load without the tree");
        assert!(state.bookmarks[0].name.contains("Johan"));
        assert!(
            window.session.tree.people.is_empty(),
            "large mode must not materialise the family tree"
        );
        assert!(
            window.session.rows.is_empty(),
            "large mode must not build People rows"
        );
        assert!(
            window.canvas.scene.nodes.is_empty(),
            "large mode must not build the All graph scene"
        );
        assert!(!window.canvas.pending_framing, "there is no scene to frame");
        assert_eq!(window.app.selected_person_id(), None);

        if let Some(state) = window.large_tree.as_mut() {
            state.view = super::large_tree::LargeTreeView::People;
        }
        window.ensure_paged_people();
        wait_for_large_jobs(&mut window);
        let state = window.large_tree.as_ref().expect("large-tree mode");
        assert_eq!(state.people.rows.len(), 3);
        assert_eq!(state.people.total, 3);
        assert!(state.people.next.is_none());

        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            window.large_tree_view(ui);
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty(), "the paged People view paints");

        if let Some(state) = window.large_tree.as_mut() {
            state.people.query = "Johan".to_string();
            state.people.submitted_query = "Johan".to_string();
            state.people.page = 0;
            state.people.cursors = vec![None];
            state.people.dirty = true;
        }
        window.ensure_paged_people();
        wait_for_large_jobs(&mut window);
        let state = window.large_tree.as_ref().expect("large-tree mode");
        assert_eq!(state.people.total, 1);
        assert_eq!(state.people.rows.len(), 1);
        assert_eq!(state.people.rows[0].given_name, "Johan");

        if let Some(state) = window.large_tree.as_mut() {
            state.view = super::large_tree::LargeTreeView::Records;
            state.records.kind = db::records::RecordKind::Place;
            state.records.dirty = true;
        }
        window.ensure_records_page();
        wait_for_large_jobs(&mut window);
        let state = window.large_tree.as_ref().expect("large-tree mode");
        assert_eq!(state.records.total, 1);
        assert_eq!(state.records.rows[0].title, "Test Place");

        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            window.large_tree_view(ui);
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty(), "the records view paints");

        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            window.large_tree_landing(ui);
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty(), "the landing view paints");

        if let Some(state) = window.large_tree.as_mut() {
            state.query = "Johan".to_string();
        }
        window.run_large_tree_search();
        wait_for_large_jobs(&mut window);
        let state = window.large_tree.as_ref().expect("large-tree mode");
        assert!(state.searched);
        assert!(
            state.results.total() > 0,
            "search returns the fixture person"
        );

        window.open_large_tree_person(&person_id);
        let state = window.large_tree.as_ref().expect("large-tree mode");
        let preview = state.preview.as_ref().expect("person preview");
        assert!(preview.name.contains("Johan"));
        assert_eq!(preview.details.given_name, "Johan");

        window.open_focused_graph(&person_id, "Johan Ahlberg".to_string());
        if let Some(graph) = window
            .large_tree
            .as_mut()
            .and_then(|state| state.graph.as_mut())
        {
            graph.mode = db::focused::FocusedMode::Family;
            graph.dirty = true;
        }
        window.ensure_focused_graph();
        window.ensure_focused_context();
        wait_for_large_jobs(&mut window);
        let state = window.large_tree.as_ref().expect("large-tree mode");
        assert_eq!(state.view, super::large_tree::LargeTreeView::Graph);
        let graph = state.graph.as_ref().expect("focused graph");
        assert_eq!(graph.tree.people.len(), 3);
        assert!(!graph.canvas.scene.nodes.is_empty());
        let context = graph.context.as_ref().expect("on-demand inspector");
        assert_eq!(context.spouses.len(), 1);
        assert_eq!(context.children.len(), 1);

        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            window.large_tree_view(ui);
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty(), "the focused graph paints");

        window.large_tree_policy.people_threshold = 50_000;
        window.reload_scene();
        assert!(
            window.large_tree.is_none(),
            "a smaller threshold returns to the full view"
        );
        assert_eq!(
            window.canvas.scene.nodes.len(),
            3,
            "the full tree loads again"
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn default_threshold_enters_large_mode_on_open() {
        let db_file = temp_path("db");
        {
            let mut conn = db::open_connection(&db_file).expect("database opens");
            db::init_db(&conn).expect("schema initialises");
            let tx = conn.transaction().expect("write transaction");
            {
                let mut stmt = tx
                    .prepare(
                        "INSERT INTO people (id, given_name, surname, gender)
                         VALUES (?1, 'Given', 'Surname', 'U')",
                    )
                    .expect("insert statement");
                for index in 0..=50_000 {
                    stmt.execute([format!("p{index}")])
                        .expect("fixture person inserts");
                }
            }
            tx.commit().expect("fixture commits");
        }

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);

        let state = window
            .large_tree
            .as_ref()
            .expect("the default threshold selects large-tree mode");
        assert_eq!(state.scale.people, 50_001);
        assert!(
            window.session.tree.people.is_empty(),
            "opening a large tree must not load every person"
        );
        assert!(window.canvas.scene.nodes.is_empty());

        if let Some(state) = window.large_tree.as_mut() {
            state.view = super::large_tree::LargeTreeView::People;
        }
        window.ensure_paged_people();
        wait_for_large_jobs(&mut window);
        let state = window.large_tree.as_ref().expect("large-tree mode");
        assert_eq!(state.people.rows.len(), 100);
        assert_eq!(state.people.total, 50_001);
        assert!(state.people.next.is_some(), "another page is available");
        let first_id = state.people.rows[0].id.clone();
        let next = state.people.next.clone();

        if let Some(state) = window.large_tree.as_mut() {
            state.people.page = 1;
            state.people.cursors.push(next);
            state.people.dirty = true;
        }
        window.ensure_paged_people();
        wait_for_large_jobs(&mut window);
        let state = window.large_tree.as_ref().expect("large-tree mode");
        assert_eq!(state.people.page, 1);
        assert_eq!(state.people.rows.len(), 100);
        assert_ne!(state.people.rows[0].id, first_id);

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn switching_trees_closes_report_dialogs() {
        let db_one = temp_path("db");
        let db_two = temp_path("db");
        import_people(
            &db_one,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n0 TRLR\n",
        );
        import_people(&db_two, "0 HEAD\n0 @I1@ INDI\n1 NAME Anna /Berg/\n0 TRLR\n");

        let mut app = StemmaApp::new();
        app.activate_tree(&db_one);
        let mut window = TreeWindow::new(app, None);

        window.reports.photo_tree.open = true;
        window.reports.fan_chart.open = true;
        window.reports.wall_chart.open = true;

        window.app.activate_tree(&db_two);
        window.sync_scene();

        assert!(!window.reports.photo_tree.open, "photo tree must close");
        assert!(!window.reports.fan_chart.open, "fan chart must close");
        assert!(!window.reports.wall_chart.open, "wall chart must close");

        let _ = std::fs::remove_file(&db_one);
        let _ = std::fs::remove_file(&db_two);
    }

    #[test]
    fn loadable_rejects_files_that_are_not_databases() {
        let junk = temp_path("db");
        std::fs::write(&junk, b"this is not sqlite").expect("junk file must be writable");
        assert!(!loadable(&junk), "garbage bytes are not a tree");

        let foreign = temp_path("db");
        {
            let conn = db::open_connection(&foreign).expect("foreign file must open");
            conn.execute_batch("CREATE TABLE other(x TEXT)")
                .expect("unrelated schema must be writable");
        }
        let reason = load_error(&foreign).expect("an unrelated sqlite file is not a tree");
        assert!(
            reason.contains("people"),
            "the rejection names the missing marker: {reason}"
        );
        {
            let conn = db::open_connection(&foreign).expect("foreign file must reopen");
            let planted = conn
                .query_row(
                    "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'people'",
                    [],
                    |_| Ok(()),
                )
                .is_ok();
            assert!(!planted, "a foreign database must not gain our schema");
        }

        let good = temp_path("db");
        import_people(
            &good,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n0 TRLR\n",
        );
        assert!(loadable(&good), "an imported database opens");

        let _ = std::fs::remove_file(&junk);
        let _ = std::fs::remove_file(&foreign);
        let _ = std::fs::remove_file(&good);
    }

    #[test]
    fn loadable_upgrades_a_legacy_database() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n0 TRLR\n",
        );
        {
            let conn = db::open_connection(&db_file).expect("connection opens");
            conn.execute_batch(
                "ALTER TABLE people ADD COLUMN notes TEXT NOT NULL DEFAULT '';
                 UPDATE people SET notes = 'Legacy note';
                 PRAGMA user_version = 12;",
            )
            .expect("simulated legacy schema must be writable");
        }

        assert!(loadable(&db_file), "opening migrates the schema in place");

        let conn = db::open_connection(&db_file).expect("connection reopens");
        let has_notes = conn
            .query_row(
                "SELECT 1 FROM pragma_table_info('people') WHERE name = 'notes'",
                [],
                |_| Ok(()),
            )
            .is_ok();
        assert!(!has_notes, "the legacy notes column is dropped");
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM people", [], |row| row.get(0))
            .expect("rows must be countable");
        assert_eq!(count, 1, "rows survive the migration");
        let note: String = conn
            .query_row("SELECT body FROM notes", [], |row| row.get(0))
            .expect("legacy note migrates");
        assert_eq!(note, "Legacy note");

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn opens_the_local_family_tree_db_when_present() {
        // Private database in gitignored `test_data/`; skipped in CI.
        let Ok(entries) = std::fs::read_dir("test_data") else {
            return;
        };
        let db_file = entries
            .flatten()
            .find(|entry| entry.path().extension().is_some_and(|ext| ext == "db"));
        let Some(db_file) = db_file else {
            return;
        };
        assert!(
            loadable(&db_file.path()),
            "test_data/*.db must open: {:?}",
            load_error(&db_file.path())
        );
    }

    #[test]
    fn launch_reopens_the_last_tree_when_it_still_loads() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n0 TRLR\n",
        );

        let mut storage = MapStorage::default();
        eframe::set_value(&mut storage, RECENT_TREES_KEY, &vec![db_file.clone()]);

        let window = TreeWindow::new(StemmaApp::new(), Some(&storage));
        assert_eq!(window.app.active_db(), Some(db_file.as_path()));
        assert_eq!(
            window.canvas.scene.nodes.len(),
            1,
            "the scene loads during construction"
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn launch_falls_back_to_the_dashboard_when_the_last_tree_is_gone() {
        let missing = temp_path("db");

        let mut storage = MapStorage::default();
        eframe::set_value(&mut storage, RECENT_TREES_KEY, &vec![missing.clone()]);

        let window = TreeWindow::new(StemmaApp::new(), Some(&storage));
        assert_eq!(window.app.active_db(), None, "the dashboard shows instead");
        assert!(window.recent.is_empty(), "the dead entry is dropped");
    }

    #[test]
    fn recent_trees_survive_a_storage_roundtrip() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n0 TRLR\n",
        );

        let mut storage = MapStorage::default();
        let mut window = TreeWindow::new(StemmaApp::new(), None);
        welcome::push_recent(&mut window.recent, "/tmp/tree-a.db", welcome::RECENT_CAP);
        welcome::push_recent(&mut window.recent, db_file.clone(), welcome::RECENT_CAP);
        App::save(&mut window, &mut storage);

        let restored = TreeWindow::new(StemmaApp::new(), Some(&storage));
        assert_eq!(
            restored.recent, window.recent,
            "the saved list comes back through eframe persistence"
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn imported_tree_is_added_to_recent_and_persisted() {
        let db_file = temp_path("db");
        import_people(&db_file, "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 TRLR\n");
        let mut window = TreeWindow::new(StemmaApp::new(), None);
        window.app.apply_event(JobEvent::TreeReady {
            report: crate::gedcom::ImportReport {
                people: 1,
                families: 0,
                child_links: 0,
                events: 0,
                citations: 0,
                participants: 0,
                source_version: None,
                warnings: Vec::new(),
            },
            path: db_file.clone(),
        });

        assert!(window.apply_pending_recent());
        assert_eq!(window.recent.first(), Some(&db_file));
        assert!(!window.apply_pending_recent(), "path is consumed once");

        let mut storage = MapStorage::default();
        App::save(&mut window, &mut storage);
        let restored = TreeWindow::new(StemmaApp::new(), Some(&storage));
        assert_eq!(
            restored.recent.first(),
            Some(&db_file),
            "the imported tree survives a restart in Recent"
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn startup_applies_the_loaded_config_once() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n0 TRLR\n",
        );
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        window.config.theme = crate::config::ThemeMode::Dark;
        window.pending_apply = true;

        let ctx = egui::Context::default();
        window.apply_pending_config(&ctx);

        assert_eq!(ctx.theme(), egui::Theme::Dark, "settings hit the context");
        assert!(!window.pending_apply, "applied exactly once");
        window.apply_pending_config(&ctx);
        assert!(!window.pending_apply);

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn merge_dialog_prefills_the_kept_person() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 @I2@ INDI\n1 NAME Augusta /King/\n0 TRLR\n",
        );
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let first = window.session.rows[0].id.clone();
        window.open_merge_dialog(Some(first.clone()));
        assert!(window.merge.open);
        assert_eq!(window.merge.keep.as_deref(), Some(first.as_str()));
        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn applying_a_merge_selects_the_kept_person_and_deletes_the_duplicate() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 @I2@ INDI\n1 NAME Augusta /King/\n0 TRLR\n",
        );
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let keep_id = window.session.rows[0].id.clone();
        let merge_id = window.session.rows[1].id.clone();
        window.app.set_selected_person(Some(merge_id.clone()));
        let draft = MergeDraft {
            keep_id: keep_id.clone(),
            merge_id: merge_id.clone(),
            details: PersonDetails::new("Ada", "", "King", "", "U", None, None),
            private: false,
            living_override: None,
            preserve_primary_names: true,
        };

        window.apply_merge(&draft);

        assert_eq!(
            window.app.selected_person_id().map(str::to_string),
            Some(keep_id.clone())
        );
        assert!(
            window
                .session
                .tree
                .people
                .iter()
                .any(|person| person.id == keep_id)
        );
        assert!(
            window
                .session
                .tree
                .people
                .iter()
                .all(|person| person.id != merge_id),
            "the duplicate is gone"
        );
        assert!(matches!(window.app.status(), UiStatus::Success(_)));
        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn a_dirty_editor_blocks_merging() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 @I2@ INDI\n1 NAME Augusta /King/\n0 TRLR\n",
        );
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let keep_id = window.session.rows[0].id.clone();
        let merge_id = window.session.rows[1].id.clone();
        window.open_person_editor(&keep_id);
        window
            .inspector
            .person_editor
            .as_mut()
            .expect("editor")
            .form
            .given_name = "Changed".to_string();
        window.merge.open_with(Some(keep_id.clone()));
        let draft = MergeDraft {
            keep_id: keep_id.clone(),
            merge_id: merge_id.clone(),
            details: PersonDetails::new("Ada", "", "King", "", "U", None, None),
            private: false,
            living_override: None,
            preserve_primary_names: true,
        };

        window.apply_merge(&draft);

        assert_eq!(
            window.merge.error.as_deref(),
            Some(crate::i18n::tr("merge.editor_dirty"))
        );
        assert!(
            window
                .session
                .tree
                .people
                .iter()
                .any(|person| person.id == merge_id),
            "nothing was merged"
        );
        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn problem_alerts_load_and_persist_dismissals() {
        let db_file = temp_path("db");
        import_people(&db_file, "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 TRLR\n");
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        window.reload_problems();
        let key = window
            .research
            .problems
            .alerts
            .iter()
            .find(|alert| alert.kind == crate::model::problems::ProblemKind::MissingBirthDate)
            .expect("missing birth alert")
            .key
            .clone();
        assert!(!window.research.problems.dismissed.contains(&key));

        window.app.dismiss_problem(&key).expect("dismiss");
        window.reload_problems();
        assert!(window.research.problems.dismissed.contains(&key));

        window.app.clear_problem_dismissals().expect("reset");
        window.reload_problems();
        assert!(window.research.problems.dismissed.is_empty());
        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn adding_a_person_opens_the_dialog_then_inserts_on_submit() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let before = window.session.rows.len();

        window.add_person();

        assert!(
            window.inspector.pending_new_person.is_some(),
            "the dialog is open"
        );
        assert_eq!(window.session.rows.len(), before, "nothing is inserted yet");

        let details = PersonDetails::new("New", "", "Person", "", "U", None, None);
        window.inspector.pending_new_person = None;
        window.submit_new_person(details);

        assert_eq!(
            window.session.rows.len(),
            before + 1,
            "the grid sees the new row"
        );
        let selected = window
            .app
            .selected_person_id()
            .expect("the new person is selected");
        assert!(
            window.session.rows.iter().any(|row| row.id == selected),
            "the selection points at a row"
        );
        assert!(
            !window.app.has_pending_changes(),
            "the scene consumed the change"
        );
        assert!(
            matches!(window.app.status(), UiStatus::Success(_)),
            "the status reports success"
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn a_blank_draft_cannot_be_saved_until_named() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        window.create_blank_person();
        let person_id = window
            .app
            .selected_person_id()
            .expect("the draft is selected")
            .to_string();
        window.sync_inspector_form();
        assert!(
            !window.inspector.form.to_details().has_name(),
            "the draft starts unnamed"
        );

        let blank = window.inspector.form.to_details();
        window.edit_person(blank);
        assert!(
            matches!(window.app.status(), UiStatus::Error(message) if message.contains("first or last name")),
            "an unnamed draft is rejected"
        );

        window.inspector.form.given_name = "New".to_string();
        let named = window.inspector.form.to_details();
        window.edit_person(named);
        assert!(matches!(window.app.status(), UiStatus::Success(_)));
        let person = window
            .session
            .tree
            .people
            .iter()
            .find(|person| person.id == person_id)
            .expect("the draft is still there");
        assert_eq!(person.given_name, "New");

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn saving_a_source_refreshes_the_sources_list() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        window.reload_sources();
        assert!(window.sources.loaded);
        assert_eq!(window.sources.templates.len(), 5);
        assert!(window.sources.list.is_empty());

        let mut draft = SourceDraft {
            template_key: Some("book".to_string()),
            ..SourceDraft::default()
        };
        draft
            .fields
            .insert("title".to_string(), "Family History".to_string());
        let id = window.app.save_source(&draft).expect("source saves");
        window.sources.selected = Some(id);
        window.reload_sources();

        assert_eq!(window.sources.list.len(), 1);
        assert_eq!(window.sources.list[0].title, "Family History");
        assert_eq!(
            window.sources.draft.fields.get("title").map(String::as_str),
            Some("Family History")
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn citations_load_and_save_for_the_selected_person() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let person_id = window.session.rows.first().expect("one person").id.clone();
        window.app.set_selected_person(Some(person_id.clone()));

        let source_id = window
            .app
            .save_source(&SourceDraft {
                title: "Parish Book".to_string(),
                ..SourceDraft::default()
            })
            .expect("source saves");
        window
            .app
            .add_citation(&source_id, &person_id, "BIRTH", Some("12"), None)
            .expect("citation adds");

        window.sync_citations();
        assert_eq!(window.inspector.citations.citations.len(), 1);
        assert_eq!(
            window.inspector.citations.citations[0].source_title,
            "Parish Book"
        );
        assert_eq!(window.inspector.citations.citations[0].page, "12");
        assert_eq!(window.inspector.citations.citations[0].usage, 1);
        assert_eq!(window.inspector.citations.sources.len(), 1);
        assert_eq!(window.inspector.citations.targets.len(), 2);
        assert_eq!(window.inspector.citations.targets[0].key, "BIRTH");

        window.inspector.citations.add_source = Some(source_id.clone());
        window.inspector.citations.loaded = false;
        window.sync_citations();
        assert_eq!(window.inspector.citations.choices.len(), 1);
        assert_eq!(
            window.inspector.citations.choices_source.as_deref(),
            Some(source_id.as_str())
        );

        let citation_id = window.inspector.citations.citations[0].id.clone();
        window.apply_inspector_action(
            InspectorAction::AttachCitation {
                citation_id: citation_id.clone(),
                target: "DEATH".to_string(),
            },
            &person_id,
        );
        window.inspector.citations.loaded = false;
        window.sync_citations();
        assert_eq!(
            window.inspector.citations.citations.len(),
            1,
            "the shared citation is grouped into one draft"
        );
        assert_eq!(window.inspector.citations.citations[0].uses.len(), 2);
        assert_eq!(window.inspector.citations.citations[0].usage, 2);
        assert_eq!(window.inspector.citations.choices[0].usage, 2);

        let mut edit = window.inspector.citations.citations[0].to_edit();
        edit.quality_source = Some(SourceQuality::Original);
        window.apply_inspector_action(
            InspectorAction::SaveCitations(Box::new(vec![edit])),
            &person_id,
        );
        window.inspector.citations.loaded = false;
        window.sync_citations();
        assert_eq!(
            window.inspector.citations.citations[0].quality_source,
            Some(SourceQuality::Original)
        );

        let death_event = window.inspector.citations.citations[0]
            .uses
            .iter()
            .find(|use_| use_.event_type == "DEATH")
            .expect("death use")
            .event_id
            .clone();
        window.apply_inspector_action(
            InspectorAction::DetachCitation {
                citation_id,
                event_id: death_event,
            },
            &person_id,
        );
        window.inspector.citations.loaded = false;
        window.sync_citations();
        assert_eq!(window.inspector.citations.citations[0].uses.len(), 1);
        assert_eq!(window.inspector.citations.citations[0].usage, 1);

        window.apply_inspector_action(
            InspectorAction::LoadCitationChoices(source_id.clone()),
            &person_id,
        );
        assert_eq!(
            window.inspector.citations.choices_source.as_deref(),
            Some(source_id.as_str())
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn fact_type_events_save_custom_types_and_roles() {
        let db_file = temp_path("db");
        import_people(&db_file, "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 TRLR\n");

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        window.reload_fact_types();
        assert_eq!(window.fact_types.types.len(), 61);

        window.apply_fact_types_event(FactTypesEvent::New);
        window.fact_types.draft.label = "Heirloom".to_string();
        window.fact_types.draft.category = "Other".to_string();
        window.fact_types.draft.gedcom_tag = "_HEIR".to_string();
        window.fact_types.draft.scope = crate::model::fact::FactScope::Person;
        window.fact_types.draft.kind = crate::model::fact::FactKind::Attribute;
        window.fact_types.draft.roles = vec![crate::db::facts::FactRoleDraft {
            key: None,
            label: "Owner".to_string(),
        }];
        window.places.loaded = true;
        let draft = window.fact_types.draft.clone();
        window.apply_fact_types_event(FactTypesEvent::Save(Box::new(draft)));

        assert_eq!(window.fact_types.types.len(), 62);
        assert_eq!(window.fact_types.selected.as_deref(), Some("HEIRLOOM"));
        assert!(!window.places.loaded, "place labels refresh");
        let custom = window
            .app
            .load_fact_type("HEIRLOOM")
            .expect("load")
            .expect("custom fact exists");
        assert!(!custom.is_builtin);
        assert_eq!(custom.roles[0].role_key, "OWNER");

        window.apply_fact_types_event(FactTypesEvent::Select("BIRTH".to_string()));
        window.fact_types.draft.roles = vec![crate::db::facts::FactRoleDraft {
            key: None,
            label: "Witness".to_string(),
        }];
        let draft = window.fact_types.draft.clone();
        window.apply_fact_types_event(FactTypesEvent::Save(Box::new(draft)));
        let birth = window
            .app
            .load_fact_type("BIRTH")
            .expect("load")
            .expect("birth exists");
        assert!(birth.is_builtin);
        assert_eq!(birth.roles[0].role_key, "WITNESS");

        window.apply_fact_types_event(FactTypesEvent::Delete("HEIRLOOM".to_string()));
        assert_eq!(window.fact_types.types.len(), 61);
        assert!(window.fact_types.selected.is_none());
        assert!(matches!(window.app.status(), UiStatus::Success(_)));

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn alternate_name_events_save_and_delete() {
        let db_file = temp_path("db");
        import_people(&db_file, "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 TRLR\n");

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let person_id = window.session.rows.first().expect("one person").id.clone();
        window.app.set_selected_person(Some(person_id.clone()));
        window.sync_inspector_form();
        window.sync_alternate_names();
        assert!(window.inspector.names.loaded);
        assert!(window.inspector.names.names.is_empty());

        window.apply_inspector_action(
            InspectorAction::SaveAlternateName(Box::new(crate::db::names::AlternateNameDraft {
                name_type: "married".to_string(),
                given_name: "Ada".to_string(),
                surname: "Lovelace".to_string(),
                ..crate::db::names::AlternateNameDraft::default()
            })),
            &person_id,
        );
        window.sync_alternate_names();
        assert_eq!(window.inspector.names.names.len(), 1);
        assert_eq!(window.inspector.names.names[0].name_type, "married");
        assert_eq!(
            window.inspector.names.names[0].display_name(false),
            "Ada Lovelace"
        );

        let id = window.inspector.names.names[0].id.clone();
        window.apply_inspector_action(InspectorAction::DeleteAlternateName(id), &person_id);
        window.sync_alternate_names();
        assert!(window.inspector.names.names.is_empty());

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn surname_first_toggle_persists_and_relabels_views() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Ada Lynn /King/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        assert_eq!(
            window
                .session
                .rows
                .first()
                .expect("one person")
                .display_name(),
            "Ada Lynn King"
        );

        window.set_surname_first(true);

        assert!(
            window
                .app
                .tree_settings()
                .expect("settings load")
                .surname_first
        );
        assert_eq!(
            window
                .session
                .rows
                .first()
                .expect("one person")
                .display_name(),
            "King, Ada Lynn"
        );
        assert_eq!(
            window
                .canvas
                .scene
                .nodes
                .first()
                .expect("one node")
                .display_name,
            "King, Ada Lynn"
        );

        window.set_surname_first(false);
        assert_eq!(
            window
                .session
                .rows
                .first()
                .expect("one person")
                .display_name(),
            "Ada Lynn King"
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn descendant_mode_follows_generations_and_keeps_the_root_pinned() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n\
             0 @I1@ INDI\n1 NAME Root /Person/\n\
             0 @I2@ INDI\n1 NAME Spouse /Person/\n\
             0 @I3@ INDI\n1 NAME Child /Person/\n\
             0 @I4@ INDI\n1 NAME ChildSpouse /Person/\n\
             0 @I5@ INDI\n1 NAME Grandchild /Person/\n\
             0 @I6@ INDI\n1 NAME Father /Person/\n\
             0 @I7@ INDI\n1 NAME Sibling /Person/\n\
             0 @F1@ FAM\n1 HUSB @I1@\n1 WIFE @I2@\n1 CHIL @I3@\n\
             0 @F2@ FAM\n1 HUSB @I3@\n1 WIFE @I4@\n1 CHIL @I5@\n\
             0 @F3@ FAM\n1 HUSB @I6@\n1 CHIL @I1@\n1 CHIL @I7@\n0 TRLR\n",
        );
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let id_for = |window: &TreeWindow, given: &str| {
            window
                .session
                .rows
                .iter()
                .find(|row| row.given_name == given)
                .expect("person")
                .id
                .clone()
        };
        let root = id_for(&window, "Root");
        let spouse = id_for(&window, "Spouse");
        let child = id_for(&window, "Child");
        let child_spouse = id_for(&window, "ChildSpouse");
        let grandchild = id_for(&window, "Grandchild");
        let father = id_for(&window, "Father");
        let sibling = id_for(&window, "Sibling");

        window.pedigree.mode = crate::gui::pedigree::GraphMode::Descendants;
        window.pedigree.descendant_root_id = Some(root.clone());
        window.pedigree.descendant_generations = crate::gui::pedigree::DescendantGenerations::Two;
        window.rebuild_scene_layout();
        let ids: Vec<&str> = window
            .canvas
            .scene
            .nodes
            .iter()
            .map(|node| node.person_id.as_str())
            .collect();
        for expected in [&root, &spouse, &child, &child_spouse] {
            assert!(ids.contains(&expected.as_str()), "missing {expected}");
        }
        assert!(!ids.contains(&grandchild.as_str()));
        assert!(!ids.contains(&father.as_str()));
        assert!(!ids.contains(&sibling.as_str()));

        window.pedigree.descendant_generations = crate::gui::pedigree::DescendantGenerations::Three;
        window.rebuild_scene_layout();
        assert!(
            window
                .canvas
                .scene
                .nodes
                .iter()
                .any(|node| node.person_id == grandchild)
        );

        window.app.set_selected_person(Some(grandchild.clone()));
        window.rebuild_scene_layout();
        assert_eq!(
            window.pedigree.descendant_root_id.as_deref(),
            Some(root.as_str())
        );

        window.pedigree.mode = crate::gui::pedigree::GraphMode::All;
        window.rebuild_scene_layout();
        assert_eq!(window.canvas.scene.nodes.len(), 7);

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn focal_graph_defaults_to_three_generations_and_expands_branches() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Root /Person/\n1 FAMS @F1@\n\
             0 @I2@ INDI\n1 NAME Spouse /Person/\n1 FAMS @F1@\n\
             0 @I3@ INDI\n1 NAME Child /Person/\n1 FAMC @F1@\n1 FAMS @F2@\n\
             0 @I4@ INDI\n1 NAME ChildSpouse /Person/\n1 FAMS @F2@\n\
             0 @I5@ INDI\n1 NAME Grandchild /Person/\n1 FAMC @F2@\n1 FAMS @F3@\n\
             0 @I6@ INDI\n1 NAME GreatGrandchild /Person/\n1 FAMC @F3@\n1 FAMS @F4@\n\
             0 @I7@ INDI\n1 NAME GreatGreat /Person/\n1 FAMC @F4@\n\
             0 @F1@ FAM\n1 HUSB @I1@\n1 WIFE @I2@\n1 CHIL @I3@\n\
             0 @F2@ FAM\n1 HUSB @I3@\n1 WIFE @I4@\n1 CHIL @I5@\n\
             0 @F3@ FAM\n1 HUSB @I5@\n1 CHIL @I6@\n\
             0 @F4@ FAM\n1 HUSB @I6@\n1 CHIL @I7@\n0 TRLR\n",
        );
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let id_for = |window: &TreeWindow, given: &str| {
            window
                .session
                .rows
                .iter()
                .find(|row| row.given_name == given)
                .expect("person")
                .id
                .clone()
        };
        let great = id_for(&window, "GreatGrandchild");
        let great_great = id_for(&window, "GreatGreat");

        assert_eq!(window.pedigree.mode, crate::gui::pedigree::GraphMode::Focal);
        assert_eq!(
            window.pedigree.focal_depth,
            crate::gui::pedigree::FocalDepth::Three
        );
        assert!(
            window
                .canvas
                .scene
                .nodes
                .iter()
                .any(|node| node.person_id == great),
            "depth three keeps the great-grandchild"
        );
        assert!(
            !window
                .canvas
                .scene
                .nodes
                .iter()
                .any(|node| node.person_id == great_great),
            "depth three hides the fourth generation"
        );
        let toggle = window
            .canvas
            .scene
            .nodes
            .iter()
            .find(|node| node.person_id == great)
            .and_then(|node| node.branch_toggle);
        assert_eq!(
            toggle,
            Some(crate::gui::layout::BranchToggle::Expand(1)),
            "the frontier node offers expansion"
        );

        let before = window.canvas.scene.clone();
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            window.canvas(ui);
        });
        output.textures_delta.clear();
        assert_eq!(
            window.canvas.scene, before,
            "painting does not rebuild layout"
        );

        window.pedigree.expanded.insert(great.clone());
        window.rebuild_scene_layout();
        assert!(
            window
                .canvas
                .scene
                .nodes
                .iter()
                .any(|node| node.person_id == great_great),
            "expanding the branch reveals the next generation"
        );
        let toggle = window
            .canvas
            .scene
            .nodes
            .iter()
            .find(|node| node.person_id == great)
            .and_then(|node| node.branch_toggle);
        assert_eq!(
            toggle,
            Some(crate::gui::layout::BranchToggle::Collapse),
            "the expanded branch can be collapsed again"
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn family_mode_shows_the_pinned_couple_and_direct_children() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n\
             0 @I1@ INDI\n1 NAME Root /Person/\n\
             0 @I2@ INDI\n1 NAME Spouse /Person/\n\
             0 @I3@ INDI\n1 NAME Child /Person/\n\
             0 @I4@ INDI\n1 NAME Grandchild /Person/\n\
             0 @F1@ FAM\n1 HUSB @I1@\n1 WIFE @I2@\n1 CHIL @I3@\n\
             0 @F2@ FAM\n1 HUSB @I3@\n1 CHIL @I4@\n0 TRLR\n",
        );
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let id_for = |window: &TreeWindow, given: &str| {
            window
                .session
                .rows
                .iter()
                .find(|row| row.given_name == given)
                .expect("person")
                .id
                .clone()
        };
        let root = id_for(&window, "Root");
        let spouse = id_for(&window, "Spouse");
        let child = id_for(&window, "Child");
        let grandchild = id_for(&window, "Grandchild");

        window.pedigree.mode = crate::gui::pedigree::GraphMode::Family;
        window.pedigree.family_root_id = Some(root.clone());
        window.rebuild_scene_layout();
        let ids: Vec<&str> = window
            .canvas
            .scene
            .nodes
            .iter()
            .map(|node| node.person_id.as_str())
            .collect();
        assert!(ids.contains(&root.as_str()));
        assert!(ids.contains(&spouse.as_str()));
        assert!(ids.contains(&child.as_str()));
        assert!(!ids.contains(&grandchild.as_str()));
        assert!(
            window.pedigree.family_id.is_some(),
            "default family selected"
        );

        window.app.set_selected_person(Some(grandchild.clone()));
        window.rebuild_scene_layout();
        assert_eq!(
            window.pedigree.family_root_id.as_deref(),
            Some(root.as_str()),
            "selection does not re-root the family view"
        );

        window.pedigree.mode = crate::gui::pedigree::GraphMode::All;
        window.rebuild_scene_layout();
        assert_eq!(window.canvas.scene.nodes.len(), 4);

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn pedigree_mode_filters_to_the_pinned_ancestor_tree() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n\
             0 @I1@ INDI\n1 NAME Root /Person/\n\
             0 @I2@ INDI\n1 NAME Father /Person/\n\
             0 @I3@ INDI\n1 NAME Mother /Person/\n\
             0 @I4@ INDI\n1 NAME Sibling /Person/\n\
             0 @I5@ INDI\n1 NAME Child /Person/\n\
             0 @F1@ FAM\n1 HUSB @I2@\n1 WIFE @I3@\n1 CHIL @I1@\n1 CHIL @I4@\n\
             0 @F2@ FAM\n1 HUSB @I1@\n1 CHIL @I5@\n0 TRLR\n",
        );
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let id_for = |window: &TreeWindow, given: &str| {
            window
                .session
                .rows
                .iter()
                .find(|row| row.given_name == given)
                .expect("person")
                .id
                .clone()
        };
        let root = id_for(&window, "Root");
        let father = id_for(&window, "Father");
        let mother = id_for(&window, "Mother");
        let child = id_for(&window, "Child");
        let sibling = id_for(&window, "Sibling");

        window.pedigree.mode = crate::gui::pedigree::GraphMode::Pedigree;
        window.pedigree.root_id = Some(root.clone());
        window.rebuild_scene_layout();
        let ids: Vec<&str> = window
            .canvas
            .scene
            .nodes
            .iter()
            .map(|node| node.person_id.as_str())
            .collect();
        assert!(ids.contains(&root.as_str()));
        assert!(ids.contains(&father.as_str()));
        assert!(ids.contains(&mother.as_str()));
        assert!(!ids.contains(&child.as_str()), "descendants are excluded");
        assert!(!ids.contains(&sibling.as_str()), "siblings are excluded");

        window.pedigree.generations = crate::gui::pedigree::PedigreeGenerations::Six;
        window.rebuild_scene_layout();
        assert_eq!(
            window.canvas.scene.nodes.len(),
            3,
            "missing ancestors stay absent"
        );

        window.pedigree.mode = crate::gui::pedigree::GraphMode::All;
        window.rebuild_scene_layout();
        assert_eq!(
            window.canvas.scene.nodes.len(),
            5,
            "All restores the full tree"
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn relationship_calculator_prefills_root_and_selection() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n\
             0 @I2@ INDI\n1 NAME Charles /Babbage/\n0 TRLR\n",
        );
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let ids: Vec<String> = window
            .session
            .rows
            .iter()
            .map(|row| row.id.clone())
            .collect();
        window.session.tree_settings.root_person_id = Some(ids[0].clone());
        window.app.set_selected_person(Some(ids[1].clone()));

        window.open_relationship_calculator();

        assert!(window.relationship_calculator.open);
        assert_eq!(
            window.relationship_calculator.from.as_deref(),
            Some(ids[0].as_str())
        );
        assert_eq!(
            window.relationship_calculator.to.as_deref(),
            Some(ids[1].as_str())
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn root_person_updates_people_relationships() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n\
             0 @I1@ INDI\n1 NAME Ada /King/\n\
             0 @I2@ INDI\n1 NAME Father /King/\n1 SEX M\n\
             0 @I3@ INDI\n1 NAME Mother /King/\n1 SEX F\n\
             0 @F1@ FAM\n1 HUSB @I2@\n1 WIFE @I3@\n1 CHIL @I1@\n0 TRLR\n",
        );
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        window.config.people_columns = crate::model::people_columns::default_columns();
        let id_for = |window: &TreeWindow, given: &str| {
            window
                .session
                .rows
                .iter()
                .find(|row| row.given_name == given)
                .expect("person")
                .id
                .clone()
        };
        let ada = id_for(&window, "Ada");
        let father = id_for(&window, "Father");
        let mother = id_for(&window, "Mother");

        window.set_root_person(Some(&ada));
        assert_eq!(
            window.session.tree_settings.root_person_id.as_deref(),
            Some(ada.as_str())
        );
        let relation = |window: &TreeWindow, id: &str| {
            window
                .session
                .rows
                .iter()
                .find(|row| row.id == id)
                .expect("row")
                .relationship_to_root
                .clone()
        };
        assert_eq!(relation(&window, &ada), "Root");
        assert_eq!(relation(&window, &father), "Father");
        assert_eq!(relation(&window, &mother), "Mother");

        window.set_root_person(None);
        assert!(window.session.tree_settings.root_person_id.is_none());
        assert_eq!(relation(&window, &ada), "");

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn root_relationship_is_cached_and_invalidated_by_reload() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n\
             0 @I1@ INDI\n1 NAME Ada /King/\n\
             0 @I2@ INDI\n1 NAME Father /King/\n1 SEX M\n\
             0 @I3@ INDI\n1 NAME Mother /King/\n1 SEX F\n\
             0 @F1@ FAM\n1 HUSB @I2@\n1 WIFE @I3@\n1 CHIL @I1@\n0 TRLR\n",
        );
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let id_for = |window: &TreeWindow, given: &str| {
            window
                .session
                .rows
                .iter()
                .find(|row| row.given_name == given)
                .expect("person")
                .id
                .clone()
        };
        let ada = id_for(&window, "Ada");
        let father = id_for(&window, "Father");

        window.set_root_person(Some(&ada));
        let label = window
            .root_relationship(&father)
            .map(|kinship| kinship.label());
        assert_eq!(label.as_deref(), Some("Father"));

        let cached_revision = {
            let cache = window.session.relationship_cache.borrow();
            let cached = cache.as_ref().expect("relationship cache");
            assert_eq!(cached.root_id, ada);
            assert_eq!(cached.person_id, father);
            cached.tree_revision
        };
        assert_eq!(cached_revision, window.session.tree_revision);

        window.root_relationship(&father);
        assert_eq!(
            window
                .session
                .relationship_cache
                .borrow()
                .as_ref()
                .expect("cache")
                .tree_revision,
            cached_revision,
            "a cache hit keeps the tree revision"
        );

        window.reload_rows();
        assert_eq!(
            window.session.tree_revision,
            cached_revision.wrapping_add(1)
        );
        let label = window
            .root_relationship(&father)
            .map(|kinship| kinship.label());
        assert_eq!(label.as_deref(), Some("Father"));
        assert_eq!(
            window
                .session
                .relationship_cache
                .borrow()
                .as_ref()
                .expect("cache")
                .tree_revision,
            window.session.tree_revision,
            "a reload repopulates the cache at the new revision"
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn failed_reload_preserves_the_scene_and_reports_an_error() {
        let db_file = temp_path("db");
        import_people(&db_file, "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 TRLR\n");
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let person_id = window.session.rows.first().expect("row").id.clone();
        let revision = window.session.tree_revision;

        std::fs::write(&db_file, b"not a sqlite database").expect("corrupt database");
        window.reload_rows();

        assert!(
            matches!(
                window.app.status(),
                UiStatus::Error(message) if message.contains("Could not load")
            ),
            "load failures reach the status bar"
        );
        assert_eq!(
            window.session.tree.people.len(),
            1,
            "the current scene is kept"
        );
        assert_eq!(window.session.rows.len(), 1);
        assert_eq!(window.session.rows[0].id, person_id);
        assert_eq!(
            window.session.tree_revision, revision,
            "failed loads do not advance the relationship cache revision"
        );
        assert_eq!(
            window.session.seen_db.as_deref(),
            Some(db_file.as_path()),
            "the failed path is marked seen to avoid retrying every frame"
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn couple_rows_open_the_exact_family_in_family_graph_mode() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n\
             0 @I1@ INDI\n1 NAME Ada /King/\n\
             0 @I2@ INDI\n1 NAME Charles /Babbage/\n\
             0 @I3@ INDI\n1 NAME Child /King/\n\
             0 @F1@ FAM\n1 HUSB @I2@\n1 WIFE @I1@\n1 CHIL @I3@\n0 TRLR\n",
        );
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        assert_eq!(window.couple_rows.len(), 1);
        let family_id = window.couple_rows[0].family_id.clone();
        let root = window.couple_rows[0].partner1_id.clone().expect("husband");

        window.open_couple_family(&family_id);

        assert_eq!(window.view, ViewMode::Graph);
        assert_eq!(
            window.pedigree.mode,
            crate::gui::pedigree::GraphMode::Family
        );
        assert_eq!(
            window.pedigree.family_id.as_deref(),
            Some(family_id.as_str())
        );
        assert_eq!(
            window.pedigree.family_root_id.as_deref(),
            Some(root.as_str())
        );
        assert_eq!(window.canvas.scene.nodes.len(), 3);

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn watch_list_edit_opens_and_selects_the_person() {
        let db_file = temp_path("db");
        import_people(&db_file, "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 TRLR\n");
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let person_id = window.session.rows.first().expect("one person").id.clone();

        window.apply_watch_event(crate::gui::watchlist::WatchEvent::Edit(person_id.clone()));

        assert_eq!(window.app.selected_person_id(), Some(person_id.as_str()));
        assert_eq!(
            window
                .inspector
                .person_editor
                .as_ref()
                .expect("editor")
                .person_id,
            person_id
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn parent_slot_actions_open_the_picker_with_the_selected_role() {
        let db_file = temp_path("db");
        import_people(&db_file, "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 TRLR\n");
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let person_id = window.session.rows.first().expect("one person").id.clone();

        window.apply_inspector_action(
            crate::gui::inspector::InspectorAction::AddParentAs(
                crate::db::people::ParentRole::Mother,
            ),
            &person_id,
        );
        let form = window
            .inspector
            .pending_relation
            .as_ref()
            .expect("relation form");
        assert_eq!(form.kind, crate::gui::inspector::RelationKind::Parent);
        assert_eq!(form.role, crate::db::people::ParentRole::Mother);
        assert_eq!(form.details.gender, "F");

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn modeless_editor_stays_pinned_while_browsing_and_saves_its_person() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n\
             0 @I2@ INDI\n1 NAME Charles /Babbage/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let ada = window
            .session
            .rows
            .iter()
            .find(|row| row.surname == "King")
            .expect("Ada")
            .id
            .clone();
        let charles = window
            .session
            .rows
            .iter()
            .find(|row| row.surname == "Babbage")
            .expect("Charles")
            .id
            .clone();

        window.app.set_selected_person(Some(ada.clone()));
        window.sync_inspector_form();
        window.open_person_editor(&ada);
        {
            let editor = window.inspector.person_editor.as_mut().expect("editor");
            editor.form.given_name = "Augusta".to_string();
            assert!(editor.is_dirty());
        }

        window.app.set_selected_person(Some(charles.clone()));
        window.sync_inspector_form();
        assert_eq!(
            window
                .inspector
                .person_editor
                .as_ref()
                .expect("editor")
                .person_id,
            ada,
            "browsing does not retarget the editor"
        );
        assert_eq!(
            window
                .inspector
                .person_editor
                .as_ref()
                .expect("editor")
                .form
                .given_name,
            "Augusta",
            "the draft survives selection changes"
        );

        let mut editor = window.inspector.person_editor.take().expect("editor");
        let details = editor.form.to_details();
        window.apply_editor_action(
            &mut editor,
            crate::gui::inspector::InspectorAction::Save(Box::new(details)),
        );
        window.inspector.person_editor = Some(editor);
        let ada_row = window
            .session
            .rows
            .iter()
            .find(|row| row.id == ada)
            .expect("Ada row");
        assert_eq!(ada_row.given_name, "Augusta");
        let charles_row = window
            .session
            .rows
            .iter()
            .find(|row| row.id == charles)
            .expect("Charles row");
        assert_eq!(charles_row.given_name, "Charles");
        assert!(
            !window
                .inspector
                .person_editor
                .as_ref()
                .expect("editor")
                .is_dirty(),
            "save clears dirty state"
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn editor_family_switch_follows_selection_and_respects_dirty_drafts() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n\
             0 @I2@ INDI\n1 NAME Charles /Babbage/\n0 TRLR\n",
        );
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let ada = window
            .session
            .rows
            .iter()
            .find(|row| row.surname == "King")
            .expect("Ada")
            .id
            .clone();
        let charles = window
            .session
            .rows
            .iter()
            .find(|row| row.surname == "Babbage")
            .expect("Charles")
            .id
            .clone();

        window.app.set_selected_person(Some(ada.clone()));
        window.open_person_editor(&ada);
        let mut editor = window.inspector.person_editor.take().expect("editor");
        window.apply_editor_action(
            &mut editor,
            crate::gui::inspector::InspectorAction::SwitchEditor(charles.clone()),
        );
        window.inspector.person_editor = Some(editor);
        assert_eq!(
            window
                .inspector
                .person_editor
                .as_ref()
                .expect("editor")
                .person_id,
            charles
        );
        assert_eq!(window.app.selected_person_id(), Some(charles.as_str()));

        let mut editor = window.inspector.person_editor.take().expect("editor");
        editor.form.given_name = "Changed".to_string();
        window.apply_editor_action(
            &mut editor,
            crate::gui::inspector::InspectorAction::SwitchEditor(ada.clone()),
        );
        assert_eq!(
            editor.person_id, charles,
            "dirty editor does not switch yet"
        );
        assert_eq!(
            editor.prompt,
            Some(crate::gui::person_editor::EditorPrompt::Switch(ada.clone()))
        );
        assert_eq!(
            window.app.selected_person_id(),
            Some(charles.as_str()),
            "selection follows only committed switches"
        );
        window.inspector.person_editor = Some(editor);

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn dirty_editor_prompts_before_switching_people() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n\
             0 @I2@ INDI\n1 NAME Charles /Babbage/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let ids: Vec<String> = window
            .session
            .rows
            .iter()
            .map(|row| row.id.clone())
            .collect();
        window.open_person_editor(&ids[0]);
        window
            .inspector
            .person_editor
            .as_mut()
            .expect("editor")
            .form
            .given_name = "Changed".to_string();
        window.open_person_editor(&ids[1]);

        let editor = window.inspector.person_editor.as_ref().expect("editor");
        assert_eq!(editor.person_id, ids[0], "switch waits for confirmation");
        assert_eq!(
            editor.prompt,
            Some(crate::gui::person_editor::EditorPrompt::Switch(
                ids[1].clone()
            ))
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn research_tasks_and_groups_load_and_link() {
        let db_file = temp_path("db");
        import_people(&db_file, "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 TRLR\n");

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let person_id = window.session.rows.first().expect("one person").id.clone();

        let task_id = window
            .app
            .save_task(&crate::db::tasks::TaskDraft {
                title: "Find the birth record".to_string(),
                folder: "Parish".to_string(),
                priority: Some(3),
                ..crate::db::tasks::TaskDraft::default()
            })
            .expect("task saves");
        window.research.tasks.loaded = false;
        window.reload_tasks();
        assert_eq!(window.research.tasks.tasks.len(), 1);
        assert_eq!(window.research.tasks.folders, ["Parish".to_string()]);

        let owner = crate::db::tasks::TaskOwner::Person(person_id.clone());
        window.open_tasks(owner.clone(), "Tasks — Ada King".to_string());
        assert_eq!(
            window.task_attach.as_ref().expect("dialog").choices.len(),
            1
        );
        window.app.attach_task(&task_id, &owner).expect("attach");
        window.open_tasks(owner, "Tasks — Ada King".to_string());
        assert_eq!(
            window.task_attach.as_ref().expect("dialog").attached.len(),
            1
        );

        let group_id = window
            .app
            .save_group(&crate::db::groups::GroupDraft {
                name: "Friends".to_string(),
                ..crate::db::groups::GroupDraft::default()
            })
            .expect("group saves");
        window
            .app
            .add_group_member(&group_id, &person_id)
            .expect("member");
        window.research.groups.loaded = false;
        window.reload_groups();
        window.research.groups.selected = Some(group_id.clone());
        window.load_group_draft(&group_id);
        assert_eq!(window.research.groups.members.len(), 1);
        assert_eq!(window.research.groups.members[0].name, "Ada King");

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn history_and_bookmarks_follow_person_selection() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 @I2@ INDI\n1 NAME Charles /Babbage/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let first = window.session.rows[0].id.clone();
        let second = window.session.rows[1].id.clone();

        window.app.set_selected_person(Some(first.clone()));
        window.track_history();
        window.app.set_selected_person(Some(second.clone()));
        window.track_history();
        assert_eq!(
            window.session.history.entries(),
            [first.as_str(), second.as_str()]
        );

        window.navigate_back();
        assert_eq!(window.app.selected_person_id(), Some(first.as_str()));
        window.track_history();
        assert_eq!(window.session.history.current(), Some(first.as_str()));
        window.navigate_forward();
        assert_eq!(window.app.selected_person_id(), Some(second.as_str()));

        window.toggle_selected_bookmark();
        assert_eq!(window.session.bookmarks.len(), 1);
        assert_eq!(window.session.bookmarks[0].person_id, second);
        window.remove_bookmark(&second);
        assert!(window.session.bookmarks.is_empty());

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn coloured_groups_and_labels_build_person_badges() {
        let db_file = temp_path("db");
        import_people(&db_file, "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 TRLR\n");

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let person_id = window.session.rows.first().expect("one person").id.clone();

        let group_id = window
            .app
            .save_group(&crate::db::groups::GroupDraft {
                name: "Maternal".to_string(),
                color: Some(0xff3366),
                ..crate::db::groups::GroupDraft::default()
            })
            .expect("group");
        window
            .app
            .add_group_member(&group_id, &person_id)
            .expect("group member");
        let label_id = window
            .app
            .save_label(&crate::db::labels::LabelDraft {
                name: "Brick wall".to_string(),
                color: 0x33aa66,
                ..crate::db::labels::LabelDraft::default()
            })
            .expect("label");
        window
            .app
            .add_label_member(&label_id, &person_id)
            .expect("label member");
        window.refresh_person_badges();

        let badges = window
            .session
            .person_badges
            .get(&person_id)
            .expect("person badges");
        assert_eq!(badges.len(), 2);
        assert_eq!(badges[0].name, "Maternal");
        assert_eq!(badges[0].color, Some(0xff3366));
        assert_eq!(badges[1].name, "Brick wall");
        assert_eq!(badges[1].color, Some(0x33aa66));
        assert_eq!(
            window
                .session
                .rows
                .first()
                .expect("row")
                .badges
                .iter()
                .map(|badge| badge.name.as_str())
                .collect::<Vec<_>>(),
            ["Maternal", "Brick wall"]
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn media_tab_loads_and_attachment_dialog_tracks_links() {
        let db_file = temp_path("db");
        import_people(&db_file, "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 TRLR\n");

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let person_id = window.session.rows.first().expect("one person").id.clone();
        let media_id = window
            .app
            .save_media(&crate::db::media::MediaDraft {
                file_path: "/tmp/photo.jpg".to_string(),
                caption: "Photo".to_string(),
                ..crate::db::media::MediaDraft::default()
            })
            .expect("media saves");
        window.media.loaded = false;
        window.reload_media();
        assert_eq!(window.media.media.len(), 1);
        assert_eq!(window.media.media[0].link_count, 0);

        let owner = crate::db::media::MediaOwner::Person(person_id);
        window.open_media(owner.clone(), "Media — Ada King".to_string());
        assert_eq!(
            window.media_attach.as_ref().expect("dialog").choices.len(),
            1
        );
        assert!(
            window
                .media_attach
                .as_ref()
                .expect("dialog")
                .attached
                .is_empty()
        );

        window.app.attach_media(&media_id, &owner).expect("attach");
        window.open_media(owner, "Media — Ada King".to_string());
        assert_eq!(
            window.media_attach.as_ref().expect("dialog").attached.len(),
            1
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn media_repair_opens_and_applies_folder_matches() {
        let db_file = temp_path("db");
        import_people(&db_file, "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 TRLR\n");
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let media_id = window
            .app
            .save_media(&crate::db::media::MediaDraft {
                file_path: "missing/photo.jpg".to_string(),
                caption: "Photo".to_string(),
                ..crate::db::media::MediaDraft::default()
            })
            .expect("media saves");
        window.media.loaded = false;
        window.reload_media();
        window.open_media_repair();
        assert!(window.media_repair.open);
        assert_eq!(window.media_repair.missing.len(), 1);

        let media_dir = db_file.with_file_name(format!("repair-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&media_dir).expect("media dir");
        let file = media_dir.join("photo.jpg");
        std::fs::write(&file, b"photo").expect("media file");
        window.apply_media_repair_matches(&[MediaRepairMatch {
            media_id: media_id.clone(),
            old_path: "missing/photo.jpg".to_string(),
            new_path: file.to_string_lossy().to_string(),
        }]);
        assert!(window.media_repair.missing.is_empty());
        let record = window
            .app
            .load_media(&media_id)
            .expect("load")
            .expect("media");
        assert_eq!(record.caption.as_deref(), Some("Photo"));
        assert!(
            window
                .app
                .list_media()
                .expect("media list")
                .iter()
                .all(|media| !media.missing)
        );

        let _ = std::fs::remove_dir_all(media_dir);
        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn builds_photo_tree_and_scrapbook_reports() {
        let db_file = temp_path("db");
        import_people(&db_file, "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 TRLR\n");
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let person_id = window.session.rows.first().expect("person").id.clone();

        let photo_tree = window
            .build_photo_tree_report(&person_id, 3)
            .expect("photo tree report");
        assert_eq!(photo_tree.root_name, "Ada King");
        assert_eq!(photo_tree.people.len(), 1);
        assert_eq!(photo_tree.scene.nodes.len(), 1);
        assert!(photo_tree.scene.nodes[0].bounds.width() > 140.0);
        assert!(photo_tree.scene.nodes[0].bounds.height() > 56.0);

        let media_id = window
            .app
            .save_media(&crate::db::media::MediaDraft {
                file_path: "/tmp/photo.jpg".to_string(),
                caption: "Photo".to_string(),
                ..crate::db::media::MediaDraft::default()
            })
            .expect("media");
        let album_id = window
            .app
            .save_album(&crate::db::albums::AlbumDraft {
                name: "Trip".to_string(),
                ..crate::db::albums::AlbumDraft::default()
            })
            .expect("album");
        window
            .app
            .add_media_to_album(&album_id, &media_id)
            .expect("album media");
        let scrapbook = window
            .build_scrapbook_report(&[album_id])
            .expect("scrapbook report");
        assert_eq!(scrapbook.albums.len(), 1);
        assert_eq!(scrapbook.albums[0].name, "Trip");
        assert_eq!(scrapbook.albums[0].photos.len(), 1);
        assert_eq!(
            scrapbook.albums[0].photos[0].caption.as_deref(),
            Some("Photo")
        );

        let _ = std::fs::remove_file(&db_file);
    }

    fn import_family(db_file: &Path) {
        import_people(
            db_file,
            "0 HEAD\n1 CHAR UTF-8\n\
             0 @I1@ INDI\n1 NAME John /Stone/\n1 SEX M\n1 NOTE Parish register\n1 BIRT\n2 DATE 1810\n2 PLAC London\n1 DEAT\n2 DATE 1880\n2 PLAC Bath\n1 OCCU Teacher\n2 DATE 1840\n2 PLAC London\n\
             0 @I2@ INDI\n1 NAME Ada /King/\n1 SEX F\n1 BIRT\n2 DATE 1815\n2 PLAC London\n\
             0 @I3@ INDI\n1 NAME Bea /Stone/\n1 SEX F\n1 BIRT\n2 DATE 1840\n2 PLAC London\n\
             0 @F1@ FAM\n1 HUSB @I1@\n1 WIFE @I2@\n1 CHIL @I3@\n1 MARR\n2 DATE 1838\n2 PLAC Bath\n\
             0 TRLR\n",
        );
    }

    fn import_descendants(db_file: &Path) {
        import_people(
            db_file,
            "0 HEAD\n1 CHAR UTF-8\n\
             0 @I1@ INDI\n1 NAME John /Stone/\n1 SEX M\n1 BIRT\n2 DATE 1810\n2 PLAC London\n1 DEAT\n2 DATE 1880\n2 PLAC Bath\n\
             0 @I2@ INDI\n1 NAME Ada /King/\n1 SEX F\n1 BIRT\n2 DATE 1815\n2 PLAC London\n\
             0 @I3@ INDI\n1 NAME Bea /Stone/\n1 SEX F\n1 BIRT\n2 DATE 1840\n2 PLAC London\n\
             0 @I4@ INDI\n1 NAME Carl /Stone/\n1 SEX M\n1 BIRT\n2 DATE 1842\n2 PLAC London\n\
             0 @I5@ INDI\n1 NAME Dan /Ward/\n1 SEX M\n1 BIRT\n2 DATE 1838\n2 PLAC Bath\n\
             0 @I6@ INDI\n1 NAME Eve /Ward/\n1 SEX F\n1 BIRT\n2 DATE 1865\n2 PLAC Bath\n\
             0 @I7@ INDI\n1 NAME Fay /Ward/\n1 SEX F\n1 BIRT\n2 DATE 1868\n2 PLAC Bath\n\
             0 @F1@ FAM\n1 HUSB @I1@\n1 WIFE @I2@\n1 CHIL @I3@\n1 CHIL @I4@\n1 MARR\n2 DATE 1838\n2 PLAC Bath\n\
             0 @F2@ FAM\n1 HUSB @I5@\n1 WIFE @I3@\n1 CHIL @I6@\n1 CHIL @I7@\n1 MARR\n2 DATE 1860\n2 PLAC Bath\n\
             0 TRLR\n",
        );
    }

    fn person_id_by_given(window: &TreeWindow, given: &str) -> String {
        window
            .session
            .tree
            .people
            .iter()
            .find(|person| person.given_name == given)
            .expect("person")
            .id
            .clone()
    }

    #[test]
    fn builds_ahnentafel_list_report() {
        let db_file = temp_path("db");
        import_descendants(&db_file);
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let window = TreeWindow::new(app, None);
        let eve = person_id_by_given(&window, "Eve");

        let report = window
            .build_ahnentafel_list_report(&eve, 3)
            .expect("ahnentafel report");
        assert_eq!(report.root_name, "Eve Ward");
        assert_eq!(report.generations, 3);
        let rows: Vec<(u32, usize, &str)> = report
            .entries
            .iter()
            .map(|entry| (entry.number, entry.generation, entry.name.as_str()))
            .collect();
        assert_eq!(
            rows,
            vec![
                (1, 1, "Eve Ward"),
                (2, 2, "Dan Ward"),
                (3, 2, "Bea Stone"),
                (6, 3, "John Stone"),
                (7, 3, "Ada King"),
            ]
        );
        let dan = report
            .entries
            .iter()
            .find(|entry| entry.number == 2)
            .expect("father");
        assert_eq!(dan.marriages[0].spouse, "Bea Stone");
        assert_eq!(dan.marriages[0].date, "1860");
        assert_eq!(dan.marriages[0].place, "Bath");

        let limited = window
            .build_ahnentafel_list_report(&eve, 2)
            .expect("ahnentafel report");
        assert_eq!(limited.entries.len(), 3, "generation three is excluded");

        assert!(window.build_ahnentafel_list_report("missing", 3).is_err());

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn builds_descendant_list_reports() {
        use crate::model::descendant_list::DescendantNumbering;
        use crate::report::descendant_list::DescendantListMode;

        let db_file = temp_path("db");
        import_descendants(&db_file);
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let window = TreeWindow::new(app, None);
        let john = person_id_by_given(&window, "John");
        let eve = person_id_by_given(&window, "Eve");
        let bea = person_id_by_given(&window, "Bea");

        let indented = window
            .build_descendant_list_report(
                &john,
                4,
                DescendantListMode::Indented,
                DescendantNumbering::DAboville,
                Some(&eve),
            )
            .expect("descendant report");
        assert!(
            indented.target_name.is_none(),
            "indented lists ignore a stale direct target"
        );
        let rows: Vec<(&str, &str, usize)> = indented
            .entries
            .iter()
            .map(|entry| (entry.number.as_str(), entry.name.as_str(), entry.depth))
            .collect();
        assert_eq!(
            rows,
            vec![
                ("1", "John Stone", 0),
                ("1.1", "Bea Stone", 1),
                ("1.2", "Carl Stone", 1),
                ("1.1.1", "Eve Ward", 2),
                ("1.1.2", "Fay Ward", 2),
            ]
        );
        assert_eq!(indented.entries[0].marriages[0].spouse, "Ada King");
        assert_eq!(indented.entries[1].marriages[0].spouse, "Dan Ward");
        assert_eq!(indented.entries[4].birth_place, "Bath");

        let henry = window
            .build_descendant_list_report(
                &john,
                4,
                DescendantListMode::Indented,
                DescendantNumbering::Henry,
                None,
            )
            .expect("descendant report");
        let numbers: Vec<&str> = henry
            .entries
            .iter()
            .map(|entry| entry.number.as_str())
            .collect();
        assert_eq!(numbers, ["1", "11", "12", "111", "112"]);

        let direct = window
            .build_descendant_list_report(
                &john,
                4,
                DescendantListMode::Direct,
                DescendantNumbering::DAboville,
                Some(&eve),
            )
            .expect("direct report");
        assert_eq!(direct.target_name.as_deref(), Some("Eve Ward"));
        let numbers: Vec<&str> = direct
            .entries
            .iter()
            .map(|entry| entry.number.as_str())
            .collect();
        assert_eq!(numbers, ["1", "1.1", "1.1.1"]);

        assert!(
            window
                .build_descendant_list_report(
                    &john,
                    4,
                    DescendantListMode::Direct,
                    DescendantNumbering::DAboville,
                    None,
                )
                .is_err()
        );
        assert!(
            window
                .build_descendant_list_report(
                    &bea,
                    4,
                    DescendantListMode::Direct,
                    DescendantNumbering::DAboville,
                    Some(&bea),
                )
                .is_ok(),
            "a person may be the direct-line target of themselves"
        );
        assert!(
            window
                .build_descendant_list_report(
                    &bea,
                    4,
                    DescendantListMode::Direct,
                    DescendantNumbering::DAboville,
                    Some(&john),
                )
                .is_err(),
            "ancestors are not descendants"
        );

        let _ = std::fs::remove_file(&db_file);
    }

    fn import_kinship(db_file: &Path) {
        import_people(
            db_file,
            "0 HEAD\n1 CHAR UTF-8\n\
             0 @I1@ INDI\n1 NAME John /Stone/\n1 SEX M\n1 BIRT\n2 DATE 1810\n2 PLAC London\n1 DEAT\n2 DATE 1880\n2 PLAC Bath\n\
             0 @I2@ INDI\n1 NAME Ada /King/\n1 SEX F\n1 BIRT\n2 DATE 1815\n2 PLAC London\n\
             0 @I3@ INDI\n1 NAME Bea /Stone/\n1 SEX F\n1 BIRT\n2 DATE 1840\n2 PLAC London\n\
             0 @I4@ INDI\n1 NAME Dan /Ward/\n1 SEX M\n\
             0 @I5@ INDI\n1 NAME Eve /Ward/\n1 SEX F\n1 BIRT\n2 DATE 1865\n2 PLAC Bath\n\
             0 @I6@ INDI\n1 NAME Lone /Person/\n1 SEX U\n\
             0 @I7@ INDI\n1 NAME George /Stone/\n1 SEX M\n\
             0 @F1@ FAM\n1 HUSB @I1@\n1 WIFE @I2@\n1 CHIL @I3@\n1 MARR\n2 DATE 1838\n2 PLAC Bath\n\
             0 @F2@ FAM\n1 HUSB @I4@\n1 WIFE @I3@\n1 CHIL @I5@\n1 MARR\n2 DATE 1860\n2 PLAC Bath\n\
             0 @F3@ FAM\n1 HUSB @I7@\n1 CHIL @I1@\n\
             0 TRLR\n",
        );
    }

    #[test]
    fn builds_kinship_reports_for_every_person() {
        let db_file = temp_path("db");
        import_kinship(&db_file);
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let window = TreeWindow::new(app, None);
        let john = person_id_by_given(&window, "John");

        let all = window
            .build_kinship_report(&john, false)
            .expect("kinship report");
        assert_eq!(all.subject_name, "John Stone");
        assert_eq!(all.rows.len(), 6);
        let relationships: Vec<&str> = all
            .rows
            .iter()
            .map(|row| row.relationship.as_str())
            .collect();
        assert!(relationships.contains(&"Wife"));
        assert!(relationships.contains(&"Daughter"));
        assert!(relationships.contains(&"Father"));
        assert!(relationships.contains(&"Granddaughter"));
        assert!(relationships.contains(&"Related by marriage"));
        assert_eq!(
            all.rows.last().map(|row| row.relationship.as_str()),
            Some("Not directly related"),
            "unrelated people sort last"
        );
        let ada = all
            .rows
            .iter()
            .find(|row| row.name == "Ada King")
            .expect("wife row");
        assert_eq!(ada.birth, "1815");
        assert_eq!(ada.birth_place, "London");

        let relatives = window
            .build_kinship_report(&john, true)
            .expect("kinship report");
        assert!(relatives.only_relatives);
        assert_eq!(relatives.rows.len(), 5);
        assert!(
            relatives
                .rows
                .iter()
                .all(|row| row.relationship != "Not directly related")
        );

        assert!(window.build_kinship_report("missing", false).is_err());

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn builds_relationship_report() {
        let db_file = temp_path("db");
        import_kinship(&db_file);
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let window = TreeWindow::new(app, None);
        let john = person_id_by_given(&window, "John");
        let eve = person_id_by_given(&window, "Eve");

        let report = window
            .build_relationship_report(&john, &eve)
            .expect("relationship report");
        assert_eq!(report.from_name, "John Stone");
        assert_eq!(report.to_name, "Eve Ward");
        assert_eq!(report.kinship, "Granddaughter");
        assert_eq!(report.common_ancestor.as_deref(), Some("George Stone"));
        let hops: Vec<(&str, &str)> = report
            .hops
            .iter()
            .map(|hop| (hop.relation.as_str(), hop.person.as_str()))
            .collect();
        assert_eq!(
            hops,
            vec![("child of", "Bea Stone"), ("child of", "Eve Ward")]
        );

        assert!(window.build_relationship_report(&john, "missing").is_err());
        assert!(window.build_relationship_report("missing", &eve).is_err());

        let _ = std::fs::remove_file(&db_file);
    }

    fn import_calendar(db_file: &Path) {
        import_people(
            db_file,
            "0 HEAD\n1 CHAR UTF-8\n\
             0 @I1@ INDI\n1 NAME John /Stone/\n1 SEX M\n1 BIRT\n2 DATE 12 JAN 1810\n2 PLAC London\n1 DEAT\n2 DATE 3 MAR 1880\n2 PLAC Bath\n\
             0 @I2@ INDI\n1 NAME Ada /King/\n1 SEX F\n1 BIRT\n2 DATE 20 DEC 1815\n2 PLAC London\n\
             0 @I3@ INDI\n1 NAME Bea /Stone/\n1 SEX F\n1 BIRT\n2 DATE 15 MAR 1840\n2 PLAC London\n\
             0 @I4@ INDI\n1 NAME Carl /Stone/\n1 SEX M\n1 BIRT\n2 DATE 29 FEB 1844\n2 PLAC London\n\
             0 @I5@ INDI\n1 NAME Year /Only/\n1 SEX U\n1 BIRT\n2 DATE 1850\n\
             0 @F1@ FAM\n1 HUSB @I1@\n1 WIFE @I2@\n1 CHIL @I3@\n1 CHIL @I4@\n1 MARR\n2 DATE 5 JUN 1838\n2 PLAC Bath\n\
             0 TRLR\n",
        );
    }

    #[test]
    fn builds_upcoming_birthday_report() {
        use crate::report::calendar::{CalendarMode, CalendarOrientation};
        let db_file = temp_path("db");
        import_calendar(&db_file);
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let window = TreeWindow::new(app, None);
        let today = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).expect("date");

        let report = window
            .build_calendar_report_at(
                CalendarMode::Birthdays,
                2026,
                today,
                CalendarOrientation::Portrait,
            )
            .expect("birthday report");
        assert_eq!(report.mode, CalendarMode::Birthdays);
        assert!(report.year.is_none());
        assert!(
            report.range_label.contains("1 JAN 2026"),
            "{}",
            report.range_label
        );
        let rows: Vec<(&str, &str, Option<u32>)> = report
            .entries
            .iter()
            .map(|entry| (entry.date.as_str(), entry.names.as_str(), entry.years))
            .collect();
        assert_eq!(
            rows,
            vec![
                ("12 JAN 2026", "John Stone", Some(216)),
                ("28 FEB 2026", "Carl Stone", Some(182)),
                ("15 MAR 2026", "Bea Stone", Some(186)),
                ("20 DEC 2026", "Ada King", Some(211)),
            ]
        );
        assert_eq!(report.entries[0].place, "London");

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn builds_upcoming_anniversary_report() {
        use crate::report::calendar::{CalendarMode, CalendarOrientation};
        let db_file = temp_path("db");
        import_calendar(&db_file);
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let window = TreeWindow::new(app, None);
        let today = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).expect("date");

        let report = window
            .build_calendar_report_at(
                CalendarMode::Anniversaries,
                2026,
                today,
                CalendarOrientation::Portrait,
            )
            .expect("anniversary report");
        assert_eq!(report.entries.len(), 1);
        assert_eq!(report.entries[0].date, "5 JUN 2026");
        assert_eq!(report.entries[0].names, "John Stone & Ada King");
        assert_eq!(report.entries[0].years, Some(188));
        assert_eq!(report.entries[0].place, "Bath");

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn builds_year_calendar_and_skips_undated_events() {
        use crate::model::calendar::CalendarEventKind;
        use crate::report::calendar::{CalendarMode, CalendarOrientation};
        let db_file = temp_path("db");
        import_calendar(&db_file);
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let window = TreeWindow::new(app, None);
        let today = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).expect("date");

        let report = window
            .build_calendar_report_at(
                CalendarMode::Year,
                2026,
                today,
                CalendarOrientation::Portrait,
            )
            .expect("calendar report");
        assert_eq!(report.year, Some(2026));
        assert_eq!(
            report.events.len(),
            6,
            "four births, one death, one marriage"
        );
        assert!(
            report
                .events
                .iter()
                .all(|event| event.people[0] != "Year Only"),
            "year-only dates are skipped"
        );
        assert!(
            report
                .events
                .iter()
                .any(|event| event.kind == CalendarEventKind::Marriage
                    && event.month == 6
                    && event.day == 5)
        );

        let past = window
            .build_calendar_report_at(
                CalendarMode::Year,
                1800,
                today,
                CalendarOrientation::Portrait,
            )
            .expect("calendar report");
        assert!(past.events.is_empty(), "future events are omitted");

        let mid = window
            .build_calendar_report_at(
                CalendarMode::Year,
                1850,
                today,
                CalendarOrientation::Portrait,
            )
            .expect("calendar report");
        assert!(
            mid.events
                .iter()
                .all(|event| event.kind != CalendarEventKind::Death),
            "deaths after the selected year are omitted"
        );

        let _ = std::fs::remove_file(&db_file);
    }

    fn import_timeline(db_file: &Path) {
        import_people(
            db_file,
            "0 HEAD\n1 CHAR UTF-8\n\
             0 @I1@ INDI\n1 NAME John /Stone/\n1 SEX M\n1 BIRT\n2 DATE 12 JAN 1810\n2 PLAC London\n1 DEAT\n2 DATE 3 MAR 1880\n2 PLAC Bath\n1 OCCU Teacher\n2 DATE 1840\n2 PLAC London\n1 OCCU Farmer\n\
             0 @I2@ INDI\n1 NAME Ada /King/\n1 SEX F\n1 BIRT\n2 DATE 20 DEC 1815\n2 PLAC London\n\
             0 @I3@ INDI\n1 NAME Bea /Stone/\n1 SEX F\n1 BIRT\n2 DATE 15 MAR 1840\n2 PLAC London\n\
             0 @F1@ FAM\n1 HUSB @I1@\n1 WIFE @I2@\n1 CHIL @I3@\n1 MARR\n2 DATE 5 JUN 1838\n2 PLAC Bath\n\
             0 TRLR\n",
        );
    }

    #[test]
    fn builds_person_timeline_with_ages_and_undated_facts() {
        use crate::report::timeline::TimelineMode;
        let db_file = temp_path("db");
        import_timeline(&db_file);
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let window = TreeWindow::new(app, None);
        let john = person_id_by_given(&window, "John");

        let report = window
            .build_timeline_report(TimelineMode::Person, Some(&john), None)
            .expect("timeline report");
        assert_eq!(report.subject_name, "John Stone");
        let rows: Vec<(&str, &str)> = report
            .entries
            .iter()
            .map(|entry| (entry.date.as_str(), entry.event.as_str()))
            .collect();
        assert_eq!(
            rows,
            vec![
                ("12 JAN 1810", "Birth"),
                ("5 JUN 1838", "Marriage"),
                ("1840", "Occupation"),
                ("3 MAR 1880", "Death"),
                ("", "Occupation"),
            ]
        );
        assert_eq!(report.entries[1].detail, "Spouse: Ada King");
        assert_eq!(report.entries[2].age.as_deref(), Some("about 30"));
        assert_eq!(report.entries[3].age.as_deref(), Some("70"));
        assert!(report.entries[4].age.is_none());

        assert!(
            window
                .build_timeline_report(TimelineMode::Person, Some("missing"), None)
                .is_err()
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn builds_group_timelines_and_dedupes_shared_events() {
        use crate::db::groups::GroupDraft;
        use crate::model::person_search::PersonSearchCriteria;
        use crate::report::timeline::TimelineMode;
        let db_file = temp_path("db");
        import_timeline(&db_file);
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let john = person_id_by_given(&window, "John");
        let ada = person_id_by_given(&window, "Ada");

        let group = window
            .app
            .save_group(&GroupDraft {
                name: "Stone family".to_string(),
                ..GroupDraft::default()
            })
            .expect("group");
        window.app.add_group_member(&group, &john).expect("john");
        window.app.add_group_member(&group, &ada).expect("ada");
        let report = window
            .build_timeline_report(TimelineMode::Group, None, Some(&group))
            .expect("group timeline");
        assert_eq!(report.subject_name, "Stone family");
        assert_eq!(
            report
                .entries
                .iter()
                .filter(|entry| entry.event == "Birth")
                .count(),
            2
        );
        let marriages: Vec<_> = report
            .entries
            .iter()
            .filter(|entry| entry.event == "Marriage")
            .collect();
        assert_eq!(marriages.len(), 1, "the shared marriage appears once");
        assert!(marriages[0].person.contains("Ada"));
        assert!(marriages[0].person.contains("John"));
        assert!(marriages[0].age.is_none());

        let rule_group = window
            .app
            .save_group(&GroupDraft {
                name: "Stones".to_string(),
                rule: Some(PersonSearchCriteria {
                    name: "Stone".to_string(),
                    ..PersonSearchCriteria::default()
                }),
                ..GroupDraft::default()
            })
            .expect("rule group");
        let report = window
            .build_timeline_report(TimelineMode::Group, None, Some(&rule_group))
            .expect("rule group timeline");
        assert!(
            report
                .entries
                .iter()
                .any(|entry| entry.person.contains("John"))
        );
        assert!(
            report
                .entries
                .iter()
                .any(|entry| entry.person.contains("Bea"))
        );

        assert!(
            window
                .build_timeline_report(TimelineMode::Group, None, Some("missing"))
                .is_err()
        );

        let _ = std::fs::remove_file(&db_file);
    }

    fn import_administrative(db_file: &Path) {
        import_people(
            db_file,
            "0 HEAD\n1 CHAR UTF-8\n\
             0 @I1@ INDI\n1 NAME Ada /King/\n1 SEX F\n1 BIRT\n2 DATE 12 JAN 1815\n2 PLAC London\n1 DEAT\n2 DATE 3 MAR 1852\n2 PLAC Bath\n1 SOUR @S1@\n\
             0 @S1@ SOUR\n1 TITL Parish register\n1 AUTH St Mary\n1 PUBL 1900\n1 REPO @R1@\n\
             0 @R1@ REPO\n1 NAME Archive\n1 ADDR 1 High St\n\
             0 TRLR\n",
        );
    }

    fn statistic_value(
        report: &crate::report::administrative::AdministrativeReport,
        section: &str,
        label: &str,
    ) -> Option<String> {
        match report {
            crate::report::administrative::AdministrativeReport::Statistics {
                sections, ..
            } => sections
                .iter()
                .find(|candidate| candidate.title == section)
                .and_then(|section| {
                    section
                        .rows
                        .iter()
                        .find(|row| row.label == label)
                        .map(|row| row.value.clone())
                }),
            _ => None,
        }
    }

    #[test]
    fn builds_administrative_lists_and_statistics() {
        use crate::report::administrative::AdministrativeMode;
        let db_file = temp_path("db");
        import_administrative(&db_file);
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let window = TreeWindow::new(app, None);

        let places = window
            .build_administrative_report(AdministrativeMode::Places)
            .expect("place list");
        match &places {
            crate::report::administrative::AdministrativeReport::Places { rows, .. } => {
                assert_eq!(rows.len(), 2);
                assert!(
                    rows.iter()
                        .any(|row| row.name == "London" && row.events == 1)
                );
                assert!(rows.iter().any(|row| row.name == "Bath" && row.events == 1));
                assert!(rows.iter().all(|row| row.coordinates.is_empty()));
            }
            _ => panic!("wrong report mode"),
        }

        let sources = window
            .build_administrative_report(AdministrativeMode::Sources)
            .expect("source list");
        match &sources {
            crate::report::administrative::AdministrativeReport::Sources { rows, .. } => {
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0].title, "Parish register");
                assert_eq!(rows[0].author, "St Mary");
                assert_eq!(rows[0].publication, "1900");
                assert!(rows[0].repositories.contains("Archive"));
            }
            _ => panic!("wrong report mode"),
        }

        let repositories = window
            .build_administrative_report(AdministrativeMode::Repositories)
            .expect("repository list");
        match &repositories {
            crate::report::administrative::AdministrativeReport::Repositories { rows, .. } => {
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0].name, "Archive");
                assert_eq!(rows[0].address, "1 High St");
                assert_eq!(rows[0].sources, 1);
            }
            _ => panic!("wrong report mode"),
        }

        let statistics = window
            .build_administrative_report(AdministrativeMode::Statistics)
            .expect("statistics");
        assert_eq!(
            statistic_value(&statistics, "Records", "People").as_deref(),
            Some("1")
        );
        assert_eq!(
            statistic_value(&statistics, "Records", "Places").as_deref(),
            Some("2")
        );
        assert_eq!(
            statistic_value(&statistics, "Records", "Sources").as_deref(),
            Some("1")
        );
        assert_eq!(
            statistic_value(&statistics, "Records", "Repositories").as_deref(),
            Some("1")
        );
        assert_eq!(
            statistic_value(&statistics, "People", "Female").as_deref(),
            Some("1")
        );
        assert_eq!(
            statistic_value(&statistics, "People", "With birth date").as_deref(),
            Some("1")
        );
        assert_eq!(
            statistic_value(&statistics, "People", "Without parents").as_deref(),
            Some("1")
        );
        assert!(
            statistic_value(&statistics, "Event types", "Birth").is_some(),
            "event type rows are present"
        );

        let _ = std::fs::remove_file(&db_file);
    }

    fn import_cleanup(db_file: &Path) {
        import_people(
            db_file,
            "0 HEAD\n1 CHAR UTF-8\n\
             0 @I1@ INDI\n1 NAME Ada /King/\n1 SEX F\n1 BIRT\n2 DATE 1815\n2 PLAC London\n\
             0 @I2@ INDI\n1 NAME Ada /King/\n1 SEX F\n1 BIRT\n2 DATE 1815\n2 PLAC London\n\
             0 @I3@ INDI\n1 NAME Bo /Tester/\n1 SEX M\n\
             0 TRLR\n",
        );
    }

    #[test]
    fn builds_duplicate_and_missing_information_reports() {
        use crate::report::cleanup::CleanupMode;
        let db_file = temp_path("db");
        import_cleanup(&db_file);
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);

        let duplicates = window
            .build_cleanup_report(CleanupMode::Duplicates)
            .expect("duplicate report");
        match &duplicates {
            crate::report::cleanup::CleanupReport::Duplicates { rows, .. } => {
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0].first_name, "Ada King");
                assert_eq!(rows[0].second_name, "Ada King");
                assert!(rows[0].first_vitals.contains("b. 1815"));
                assert!(rows[0].first_vitals.contains("London"));
                assert!(rows[0].score >= 85);
                assert!(rows[0].reasons.contains("Exact"));
            }
            _ => panic!("wrong report mode"),
        }

        let missing = window
            .build_cleanup_report(CleanupMode::MissingInformation)
            .expect("missing-information report");
        match &missing {
            crate::report::cleanup::CleanupReport::MissingInformation { rows, .. } => {
                assert_eq!(rows.len(), 1);
                assert_eq!(rows[0].person, "Bo Tester");
                assert_eq!(rows[0].problem, "Birth date is missing");
                assert_eq!(rows[0].severity, "Warning");
            }
            _ => panic!("wrong report mode"),
        }

        let alerts = crate::model::problems::detect(
            &window.session.tree,
            &window.session.dates,
            &window.session.marriages,
        );
        let key = alerts
            .iter()
            .find(|alert| {
                window
                    .session
                    .tree
                    .people
                    .iter()
                    .any(|person| person.id == alert.person_id && person.given_name == "Bo")
            })
            .expect("Bo problem")
            .key
            .clone();
        window.app.dismiss_problem(&key).expect("dismiss problem");
        let dismissed = window
            .build_cleanup_report(CleanupMode::MissingInformation)
            .expect("missing-information report");
        match &dismissed {
            crate::report::cleanup::CleanupReport::MissingInformation { rows, .. } => {
                assert!(rows.is_empty(), "dismissed alerts are excluded");
            }
            _ => panic!("wrong report mode"),
        }

        let _ = std::fs::remove_file(&db_file);
    }

    fn import_fan(db_file: &Path) {
        import_people(
            db_file,
            "0 HEAD\n1 CHAR UTF-8\n\
             0 @I1@ INDI\n1 NAME Ada /King/\n1 SEX F\n1 BIRT\n2 DATE 1815\n1 DEAT\n2 DATE 1852\n\
             0 @I2@ INDI\n1 NAME John /Stone/\n1 SEX M\n1 BIRT\n2 DATE 1780\n\
             0 @I3@ INDI\n1 NAME Mary /King/\n1 SEX F\n1 BIRT\n2 DATE 1785\n1 DEAT\n2 DATE 1860\n\
             0 @F1@ FAM\n1 HUSB @I2@\n1 WIFE @I3@\n1 CHIL @I1@\n\
             0 TRLR\n",
        );
    }

    #[test]
    fn builds_fan_chart_report() {
        let db_file = temp_path("db");
        import_fan(&db_file);
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let window = TreeWindow::new(app, None);
        let ada = person_id_by_given(&window, "Ada");

        let report = window
            .build_fan_chart_report(&ada, 3, 180.0, 180.0)
            .expect("fan chart");
        assert_eq!(report.root_name, "Ada King");
        assert_eq!(report.generations, 3);
        assert_eq!(report.span_degrees, 180.0);
        assert_eq!(report.start_angle, 180.0);
        assert_eq!(report.people.len(), 3);
        let numbers: Vec<u32> = report.people.iter().map(|person| person.number).collect();
        assert_eq!(numbers, vec![1, 2, 3]);
        let john = report
            .people
            .iter()
            .find(|person| person.number == 2)
            .expect("father");
        assert_eq!(john.name, "John Stone");
        assert_eq!(john.birth_year, Some(1780));
        let mary = report
            .people
            .iter()
            .find(|person| person.number == 3)
            .expect("mother");
        assert_eq!(mary.death_year, Some(1860));

        let deeper = window
            .build_fan_chart_report(&ada, 6, 360.0, 0.0)
            .expect("full fan chart");
        assert_eq!(deeper.people.len(), 3, "unknown grandparents are omitted");
        assert_eq!(deeper.span_degrees, 360.0);

        assert!(
            window
                .build_fan_chart_report("missing", 3, 180.0, 180.0)
                .is_err()
        );

        let _ = std::fs::remove_file(&db_file);
    }

    fn import_hourglass(db_file: &Path) {
        import_people(
            db_file,
            "0 HEAD\n1 CHAR UTF-8\n\
             0 @I1@ INDI\n1 NAME Ada /King/\n1 SEX F\n1 BIRT\n2 DATE 1815\n\
             0 @I2@ INDI\n1 NAME John /Stone/\n1 SEX M\n1 BIRT\n2 DATE 1780\n\
             0 @I3@ INDI\n1 NAME Mary /King/\n1 SEX F\n1 BIRT\n2 DATE 1785\n\
             0 @I4@ INDI\n1 NAME George /Stone/\n1 SEX M\n1 BIRT\n2 DATE 1750\n\
             0 @I5@ INDI\n1 NAME Bo /Ward/\n1 SEX M\n1 BIRT\n2 DATE 1810\n\
             0 @I6@ INDI\n1 NAME Bea /Stone/\n1 SEX F\n1 BIRT\n2 DATE 1840\n\
             0 @F1@ FAM\n1 HUSB @I2@\n1 WIFE @I3@\n1 CHIL @I1@\n\
             0 @F2@ FAM\n1 HUSB @I4@\n1 CHIL @I2@\n\
             0 @F3@ FAM\n1 HUSB @I5@\n1 WIFE @I1@\n1 CHIL @I6@\n\
             0 TRLR\n",
        );
    }

    #[test]
    fn builds_hourglass_and_bow_tie_charts() {
        use crate::report::hourglass::CombinedChartMode;
        let db_file = temp_path("db");
        import_hourglass(&db_file);
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let window = TreeWindow::new(app, None);
        let ada = person_id_by_given(&window, "Ada");

        let hourglass = window
            .build_combined_chart_report(CombinedChartMode::Hourglass, &ada, 3, 3)
            .expect("hourglass chart");
        assert_eq!(hourglass.root_name, "Ada King");
        assert_eq!(hourglass.root_id, ada);
        assert_eq!(hourglass.ancestor_generations, 3);
        assert_eq!(hourglass.descendant_generations, 3);
        let ids: std::collections::HashSet<&str> = hourglass
            .scene
            .nodes
            .iter()
            .map(|node| node.person_id.as_str())
            .collect();
        for expected in ["Ada", "John", "Mary", "George", "Bo", "Bea"] {
            let id = person_id_by_given(&window, expected);
            assert!(ids.contains(id.as_str()), "missing {expected}");
        }
        assert_eq!(hourglass.people.len(), hourglass.scene.nodes.len());
        let john = hourglass
            .people
            .iter()
            .find(|person| person.name == "John Stone")
            .expect("father");
        assert_eq!(john.birth_year, Some(1780));

        let shallow = window
            .build_combined_chart_report(CombinedChartMode::Hourglass, &ada, 2, 3)
            .expect("shallow ancestors");
        assert!(
            !shallow
                .scene
                .nodes
                .iter()
                .any(|node| node.person_id == person_id_by_given(&window, "George")),
            "third ancestor generation is excluded"
        );

        let bow_tie = window
            .build_combined_chart_report(CombinedChartMode::BowTie, &ada, 3, 3)
            .expect("bow-tie chart");
        assert_eq!(bow_tie.mode, CombinedChartMode::BowTie);
        assert_eq!(bow_tie.people.len(), hourglass.people.len());

        assert!(
            window
                .build_combined_chart_report(CombinedChartMode::Hourglass, "missing", 3, 3)
                .is_err()
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn builds_wall_chart_reports_and_loads_background_media() {
        use crate::report::wall_chart::{WallChartMode, WallOrientation, WallPageSize};
        let db_file = temp_path("db");
        import_hourglass(&db_file);
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let ada = person_id_by_given(&window, "Ada");

        let ancestors = window
            .build_wall_chart_report(
                WallChartMode::Ancestors,
                &ada,
                3,
                3,
                WallPageSize::A2,
                WallOrientation::Landscape,
                None,
                0.2,
            )
            .expect("ancestor wall chart");
        assert_eq!(ancestors.mode, WallChartMode::Ancestors);
        assert_eq!(ancestors.root_name, "Ada King");
        assert_eq!(ancestors.generations, 3);
        assert_eq!(ancestors.page_size, WallPageSize::A2);
        assert_eq!(ancestors.orientation, WallOrientation::Landscape);
        assert!(ancestors.background.is_none());
        let ids: std::collections::HashSet<&str> = ancestors
            .scene
            .nodes
            .iter()
            .map(|node| node.person_id.as_str())
            .collect();
        for expected in ["Ada", "John", "Mary", "George"] {
            let id = person_id_by_given(&window, expected);
            assert!(ids.contains(id.as_str()), "missing {expected}");
        }
        assert!(
            ancestors
                .people
                .iter()
                .any(|person| person.birth_year == Some(1780))
        );

        let descendants = window
            .build_wall_chart_report(
                WallChartMode::Descendants,
                &ada,
                3,
                3,
                WallPageSize::A1,
                WallOrientation::Portrait,
                None,
                0.2,
            )
            .expect("descendant wall chart");
        assert_eq!(descendants.mode, WallChartMode::Descendants);
        assert_eq!(descendants.page_size, WallPageSize::A1);
        assert_eq!(descendants.orientation, WallOrientation::Portrait);
        let ids: std::collections::HashSet<&str> = descendants
            .scene
            .nodes
            .iter()
            .map(|node| node.person_id.as_str())
            .collect();
        for expected in ["Ada", "Bo", "Bea"] {
            let id = person_id_by_given(&window, expected);
            assert!(ids.contains(id.as_str()), "missing {expected}");
        }

        let image = temp_path("png");
        image::RgbaImage::from_pixel(2, 2, image::Rgba([10, 20, 30, 255]))
            .save(&image)
            .expect("png writes");
        window
            .app
            .save_media(&crate::db::media::MediaDraft {
                file_path: image.to_string_lossy().into_owned(),
                caption: "Garden".to_string(),
                ..crate::db::media::MediaDraft::default()
            })
            .expect("media");
        window.open_wall_chart();
        assert_eq!(window.reports.wall_chart.media.len(), 1);
        assert_eq!(window.reports.wall_chart.media[0].label, "Garden");
        assert_eq!(window.reports.wall_chart.media[0].path, image);

        let with_background = window
            .build_wall_chart_report(
                WallChartMode::Ancestors,
                &ada,
                3,
                3,
                WallPageSize::A0,
                WallOrientation::Landscape,
                Some(image.clone()),
                0.35,
            )
            .expect("background wall chart");
        assert_eq!(with_background.background.as_deref(), Some(image.as_path()));
        assert!((with_background.background_opacity - 0.35).abs() < f64::EPSILON);

        assert!(
            window
                .build_wall_chart_report(
                    WallChartMode::Ancestors,
                    "missing",
                    3,
                    3,
                    WallPageSize::A2,
                    WallOrientation::Landscape,
                    None,
                    0.2,
                )
                .is_err()
        );

        let _ = std::fs::remove_file(&image);
        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn extracts_standalone_svgs_from_chart_reports() {
        use crate::report::hourglass::CombinedChartMode;
        use crate::report::wall_chart::{WallChartMode, WallOrientation, WallPageSize};
        let db_file = temp_path("db");
        import_fan(&db_file);
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let window = TreeWindow::new(app, None);
        let ada = person_id_by_given(&window, "Ada");

        let fan = window
            .build_fan_chart_report(&ada, 3, 180.0, 180.0)
            .expect("fan chart");
        let svg = crate::report::svg::standalone(&crate::report::fan_chart::render_html(&fan))
            .expect("fan svg");
        assert!(svg.starts_with("<?xml version=\"1.0\""));
        assert!(svg.contains("<svg xmlns=\"http://www.w3.org/2000/svg\""));
        assert!(svg.contains("John Stone"));
        assert!(!svg.contains("<html"));
        let fan_name = crate::report::fan_chart::svg_file_name(&fan.root_name, "20260101");
        assert!(fan_name.ends_with(".svg"));

        let hourglass = window
            .build_combined_chart_report(CombinedChartMode::Hourglass, &ada, 3, 3)
            .expect("hourglass chart");
        let svg =
            crate::report::svg::standalone(&crate::report::hourglass::render_html(&hourglass))
                .expect("hourglass svg");
        assert!(svg.contains("Ada King"));
        assert!(svg.ends_with("</svg>"));

        let wall = window
            .build_wall_chart_report(
                WallChartMode::Ancestors,
                &ada,
                3,
                3,
                WallPageSize::A2,
                WallOrientation::Landscape,
                None,
                0.2,
            )
            .expect("wall chart");
        let svg = crate::report::svg::standalone(&crate::report::wall_chart::render_html(&wall))
            .expect("wall svg");
        assert!(svg.contains("Ada King"));
        assert!(svg.contains("<style type=\"text/css\">"));

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn builds_family_history_books_from_text_and_reports() {
        use crate::db::albums::AlbumDraft;
        use crate::db::groups::GroupDraft;
        use crate::db::media::MediaDraft;
        use crate::model::book::{BookChapter, BookDefinition};
        let db_file = temp_path("db");
        import_family(&db_file);
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let john = person_id_by_given(&window, "John");
        let family = window
            .session
            .tree
            .families
            .first()
            .expect("family")
            .id
            .clone();
        let media = window
            .app
            .save_media(&MediaDraft {
                file_path: "/tmp/book-photo.jpg".to_string(),
                caption: "Photo".to_string(),
                ..MediaDraft::default()
            })
            .expect("media");
        let album = window
            .app
            .save_album(&AlbumDraft {
                name: "Album".to_string(),
                ..AlbumDraft::default()
            })
            .expect("album");
        window
            .app
            .add_media_to_album(&album, &media)
            .expect("album media");
        let group = window
            .app
            .save_group(&GroupDraft {
                name: "Group".to_string(),
                ..GroupDraft::default()
            })
            .expect("group");
        window.app.add_group_member(&group, &john).expect("member");

        let mut book = BookDefinition::new("King family");
        book.subtitle = "A history".to_string();
        book.author = "Ada".to_string();
        book.chapters
            .push(BookChapter::text("Intro", "First paragraph\n\nSecond"));
        book.chapters.push(BookChapter::person("", &john));
        book.chapters.push(BookChapter::family("", &family));
        book.chapters.push(BookChapter::timeline("", &john));
        book.chapters.push(BookChapter::album("", &album));
        book.chapters.push(BookChapter::group("", &group));

        let report = window.build_book_report(&book).expect("book report");
        assert_eq!(report.title, "King family");
        assert_eq!(report.subtitle, "A history");
        assert_eq!(report.chapters.len(), 6);
        assert_eq!(report.chapters[0].title, "Intro");
        assert!(report.chapters[0].body.contains("<p>First paragraph</p>"));
        assert_eq!(report.chapters[1].title, "John Stone");
        assert!(report.chapters[1].styles.contains("vitals"));
        assert!(report.chapters[2].title.contains("John Stone"));
        assert_eq!(report.chapters[3].title, "John Stone");
        assert_eq!(report.chapters[4].title, "Album");
        assert!(report.chapters[4].body.contains("Photo"));
        assert_eq!(report.chapters[5].title, "Group");
        assert!(report.chapters[5].body.contains("John Stone"));

        let html = crate::report::book::render_html(&report);
        assert!(html.contains("King family"));
        assert!(html.contains("Contents"));
        assert!(html.contains("Intro"));
        assert!(html.contains("Album"));

        window
            .app
            .save_books(std::slice::from_ref(&book))
            .expect("save books");
        assert_eq!(window.app.list_books().expect("list books").len(), 1);

        let mut broken = book.clone();
        broken
            .chapters
            .push(BookChapter::album("Missing", "missing"));
        assert!(window.build_book_report(&broken).is_err());

        let _ = std::fs::remove_file(&db_file);
    }

    fn import_website(db_file: &Path) {
        import_people(
            db_file,
            "0 HEAD\n1 CHAR UTF-8\n\
             0 @I1@ INDI\n1 NAME Ada /King/\n1 SEX F\n1 BIRT\n2 DATE 1815\n2 PLAC London\n\
             0 @I2@ INDI\n1 NAME John /Stone/\n1 SEX M\n1 BIRT\n2 DATE 1780\n\
             0 @I3@ INDI\n1 NAME Bea /Stone/\n1 SEX F\n1 BIRT\n2 DATE 1840\n2 PLAC London\n\
             0 @I4@ INDI\n1 NAME Living /Person/\n1 SEX U\n1 BIRT\n2 DATE 2000\n\
             0 @I5@ INDI\n1 NAME Private /Person/\n1 SEX U\n1 BIRT\n2 DATE 1900\n\
             0 @F1@ FAM\n1 HUSB @I2@\n1 WIFE @I1@\n1 CHIL @I3@\n\
             0 TRLR\n",
        );
    }

    #[test]
    fn builds_static_website_with_privacy_and_chart() {
        let db_file = temp_path("db");
        import_website(&db_file);
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let ada = person_id_by_given(&window, "Ada");
        let living = person_id_by_given(&window, "Living");
        let private = person_id_by_given(&window, "Private");
        window
            .app
            .set_person_private(&private, true)
            .expect("private");

        let report = window
            .build_website_report("King site", Some(&ada), true)
            .expect("website report");
        assert_eq!(report.title, "King site");
        assert_eq!(report.people.len(), 4, "private person omitted");
        assert!(report.people.iter().all(|person| person.id != private));
        let living_page = report
            .people
            .iter()
            .find(|person| person.id == living)
            .expect("living person");
        assert!(living_page.living);
        assert!(living_page.birth.is_empty());
        assert!(living_page.facts.is_empty());
        assert!(living_page.notes.is_none());
        assert!(report.chart_svg.is_some());
        assert!(
            !report
                .chart_svg
                .as_deref()
                .unwrap_or_default()
                .contains("Living")
        );

        let dir = std::env::temp_dir().join(format!("stemma-window-site-{}", uuid::Uuid::new_v4()));
        let stats = crate::report::website::write_site(&dir, &report).expect("write site");
        assert!(stats.pages >= 5);
        let search = std::fs::read_to_string(dir.join("search-data.js")).expect("search");
        assert!(search.contains("Ada King"));
        assert!(search.contains("Living Person"));
        assert!(!search.contains("Private Person"));
        let chart = std::fs::read_to_string(dir.join("charts/pedigree.svg")).expect("chart");
        assert!(!chart.contains("Living"));

        let _ = std::fs::remove_dir_all(dir);
        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn builds_pedigree_report() {
        let db_file = temp_path("db");
        import_family(&db_file);
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let window = TreeWindow::new(app, None);

        let husband_id = window
            .session
            .tree
            .people
            .iter()
            .find(|person| person.given_name == "John")
            .expect("husband")
            .id
            .clone();

        let pedigree = window
            .build_pedigree_report(&husband_id, 4, false)
            .expect("pedigree report");
        assert_eq!(pedigree.title, "Pedigree Chart");
        assert_eq!(
            pedigree.layout,
            crate::report::photo_tree::ChartLayout::Pedigree
        );
        assert!(!pedigree.include_photos);
        assert_eq!(pedigree.people.len(), 1);
        assert_eq!(pedigree.people[0].number, Some(1));
        assert_eq!(pedigree.people[0].birth_place, "London");

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn builds_family_sheet_report() {
        let db_file = temp_path("db");
        import_family(&db_file);
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let window = TreeWindow::new(app, None);
        let family_id = window
            .session
            .tree
            .families
            .first()
            .expect("family")
            .id
            .clone();

        let choices = window.family_choices();
        assert_eq!(choices.len(), 1);
        assert!(choices[0].label.contains("John"));
        assert_eq!(choices[0].detail, "1 child");

        let sheet = window
            .build_family_sheet_report(&family_id)
            .expect("family sheet report");
        assert_eq!(sheet.children.len(), 1);
        assert_eq!(sheet.marriage_date, "1838");
        assert_eq!(sheet.marriage_place, "Bath");
        let husband = sheet.husband.as_ref().expect("husband");
        assert_eq!(husband.role, "Husband");
        assert_eq!(husband.birth_place, "London");
        assert!(
            husband
                .facts
                .iter()
                .any(|fact| fact.label == "Occupation" && fact.value == "Teacher"),
            "non-vital facts are included: {:?}",
            husband.facts
        );
        assert_eq!(sheet.children[0].name, "Bea Stone");

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn builds_individual_summary_report() {
        let db_file = temp_path("db");
        import_family(&db_file);
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let window = TreeWindow::new(app, None);
        let husband = window
            .session
            .tree
            .people
            .iter()
            .find(|person| person.given_name == "John")
            .expect("husband");
        let husband_id = husband.id.clone();

        let summary = window
            .build_individual_summary_report(&husband_id, true)
            .expect("summary report");
        assert_eq!(summary.name, "John Stone");
        assert_eq!(summary.birth_place, "London");
        assert_eq!(summary.spouses.len(), 1);
        assert_eq!(summary.spouses[0].marriage_date, "1838");
        assert_eq!(summary.spouses[0].marriage_place, "Bath");
        assert_eq!(summary.children.len(), 1);
        assert_eq!(summary.children[0].name, "Bea Stone");
        assert!(
            summary
                .facts
                .iter()
                .any(|fact| fact.label == "Occupation" && fact.value == "Teacher")
        );
        assert!(
            summary
                .notes
                .as_deref()
                .is_some_and(|notes| notes.contains("Parish register")),
            "notes are included: {:?}",
            summary.notes
        );

        let without_notes = window
            .build_individual_summary_report(&husband_id, false)
            .expect("summary report");
        assert!(without_notes.notes.is_none());

        assert!(
            window
                .build_individual_summary_report("missing", true)
                .is_err()
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn builds_individual_list_report_from_the_visible_rows() {
        let db_file = temp_path("db");
        import_family(&db_file);
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);

        window.watch.filter = "john".to_string();
        window.watch.mark_dirty();
        let list = window
            .build_individual_list_report()
            .expect("individual list report");
        assert_eq!(list.rows.len(), 1);
        assert!(
            list.columns
                .iter()
                .any(|column| column.eq_ignore_ascii_case("given name")),
            "{:?}",
            list.columns
        );
        assert_eq!(list.rows[0][0], "John");
        assert!(list.filter.iter().any(|line| line.contains("john")));

        window.watch.filter = "nobody".to_string();
        window.watch.mark_dirty();
        let list = window
            .build_individual_list_report()
            .expect("individual list report");
        assert!(list.rows.is_empty());
        assert!(window.individual_list_preview().count == 0);

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn media_albums_create_add_move_and_remove() {
        let db_file = temp_path("db");
        import_people(&db_file, "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 TRLR\n");

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let first = window
            .app
            .save_media(&crate::db::media::MediaDraft {
                file_path: "/tmp/one.jpg".to_string(),
                ..crate::db::media::MediaDraft::default()
            })
            .expect("first media");
        let second = window
            .app
            .save_media(&crate::db::media::MediaDraft {
                file_path: "/tmp/two.jpg".to_string(),
                ..crate::db::media::MediaDraft::default()
            })
            .expect("second media");
        window.media.loaded = false;
        window.media.albums_loaded = false;
        window.reload_media();
        window.reload_albums();
        assert_eq!(window.media.media.len(), 2);

        window.apply_media_event(MediaEvent::NewAlbum);
        window.media.album_edit.name = "Trip".to_string();
        let draft = window.media.album_edit.to_draft();
        window.apply_media_event(MediaEvent::SaveAlbum(Box::new(draft)));
        let album_id = window.media.selected_album.clone().expect("album selected");
        assert_eq!(window.media.albums.len(), 1);

        window.apply_media_event(MediaEvent::AddToAlbum {
            album_id: album_id.clone(),
            media_id: first.clone(),
        });
        window.apply_media_event(MediaEvent::AddToAlbum {
            album_id: album_id.clone(),
            media_id: second.clone(),
        });
        assert_eq!(window.media.album_media.len(), 2);
        assert_eq!(window.media.album_media[1].id, second);

        window.apply_media_event(MediaEvent::MoveInAlbum {
            album_id: album_id.clone(),
            media_id: second.clone(),
            before_id: Some(first.clone()),
        });
        assert_eq!(window.media.album_media[0].id, second);

        window.load_media_draft(&first);
        assert_eq!(window.media.media_albums.len(), 1);
        window.apply_media_event(MediaEvent::RemoveFromAlbum {
            album_id: album_id.clone(),
            media_id: first.clone(),
        });
        assert_eq!(window.media.album_media.len(), 1);
        assert!(window.media.media_albums.is_empty());

        window.apply_media_event(MediaEvent::DeleteAlbum(album_id));
        assert!(window.media.albums.is_empty());
        assert_eq!(window.app.list_media().expect("media").len(), 2);

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn associations_load_and_refresh_for_the_selected_person() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n\
             0 @I2@ INDI\n1 NAME Charles /Babbage/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let person_id = window
            .session
            .rows
            .iter()
            .find(|row| row.surname == "King")
            .expect("Ada imported")
            .id
            .clone();
        let associate_id = window
            .session
            .rows
            .iter()
            .find(|row| row.surname == "Babbage")
            .expect("Charles imported")
            .id
            .clone();
        window.app.set_selected_person(Some(person_id.clone()));
        window.sync_associations();
        assert!(window.inspector.associations.is_empty());

        let mut draft = crate::db::associations::AssociationDraft::new(person_id.clone());
        draft.associate_id = associate_id;
        draft.relationship = "Friend".to_string();
        window
            .app
            .save_association(&draft)
            .expect("association saves");
        window.inspector.associations_owner = None;
        window.sync_associations();

        assert_eq!(window.inspector.associations.len(), 1);
        assert_eq!(window.inspector.associations[0].relationship, "Friend");
        assert_eq!(
            window.inspector.associations[0].associate_name,
            "Charles Babbage"
        );

        let id = window.inspector.associations[0].id.clone();
        window
            .app
            .delete_association(&id)
            .expect("association deletes");
        window.inspector.associations_owner = None;
        window.sync_associations();
        assert!(window.inspector.associations.is_empty());

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn notes_open_for_people_and_reload_after_changes() {
        let db_file = temp_path("db");
        import_people(&db_file, "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 TRLR\n");

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let person_id = window.session.rows.first().expect("one person").id.clone();
        let owner = crate::db::notes::NoteOwner::Person(person_id.clone());

        window.open_notes(owner.clone(), "Notes — Ada King".to_string());
        assert!(window.inspector.notes.notes.is_empty());
        assert_eq!(window.inspector.notes.target.as_ref(), Some(&owner));
        assert_eq!(window.inspector.notes.editing, None);
        assert!(window.inspector.notes.draft.is_empty());

        window
            .app
            .add_note(&owner, "First line\nSecond line")
            .expect("note saves");
        window.open_notes(owner.clone(), "Notes — Ada King".to_string());
        assert_eq!(window.inspector.notes.notes.len(), 1);
        assert_eq!(
            window.inspector.notes.notes[0].body,
            "First line\nSecond line"
        );
        let note_id = window.inspector.notes.notes[0].id.clone();
        assert_eq!(
            window.inspector.notes.editing.as_deref(),
            Some(note_id.as_str())
        );
        assert_eq!(window.inspector.notes.draft, "First line\nSecond line");

        window
            .app
            .add_note(&owner, "Second note")
            .expect("second note saves");
        window.open_notes(owner.clone(), "Notes — Ada King".to_string());
        assert_eq!(window.inspector.notes.notes.len(), 2);
        assert_eq!(window.inspector.notes.editing, None);
        assert!(window.inspector.notes.draft.is_empty());
        let second_id = window.inspector.notes.notes[1].id.clone();

        window.app.delete_note(&note_id).expect("note deletes");
        window
            .app
            .delete_note(&second_id)
            .expect("second note deletes");
        assert!(window.app.list_notes(&owner).expect("list").is_empty());

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn citations_view_loads_edits_and_navigates() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let person_id = window.session.rows.first().expect("one person").id.clone();
        let source_id = window
            .app
            .save_source(&SourceDraft {
                title: "Parish Book".to_string(),
                ..SourceDraft::default()
            })
            .expect("source saves");
        let citation_id = window
            .app
            .add_citation(&source_id, &person_id, "BIRTH", Some("12"), None)
            .expect("citation adds");

        window.citations_view.loaded = false;
        window.reload_citations_view();
        assert_eq!(window.citations_view.citations.len(), 1);
        assert_eq!(
            window.citations_view.citations[0].source_title,
            "Parish Book"
        );
        assert_eq!(
            window.citations_view.citations[0].uses[0].owner_label,
            "Johan Ahlberg"
        );

        window.citations_view.select(Some(&citation_id));
        assert_eq!(
            window
                .citations_view
                .draft
                .as_ref()
                .map(|draft| draft.page.as_str()),
            Some("12")
        );
        window.apply_citations_view_event(crate::gui::citations_view::CitationsViewEvent::Save(
            crate::db::citations::CitationEdit {
                id: citation_id.clone(),
                page: Some("14".to_string()),
                data_date: Some("1900".to_string()),
                quality_source: Some(SourceQuality::Original),
                quality_information: None,
                quality_evidence: None,
                quality_certainty: None,
            },
        ));
        assert_eq!(
            window.citations_view.citations[0].page.as_deref(),
            Some("14")
        );
        assert_eq!(
            window
                .citations_view
                .draft
                .as_ref()
                .map(|draft| draft.page.as_str()),
            Some("14")
        );
        assert!(!window.inspector.citations.loaded);
        window.app.set_selected_person(Some(person_id.clone()));
        window.sync_citations();
        assert_eq!(window.inspector.citations.citations[0].page, "14");

        let owner = crate::db::notes::NoteOwner::Citation(citation_id.clone());
        window
            .app
            .add_note(&owner, "Citation note")
            .expect("citation note saves");
        window.reload_notes();
        window.apply_notes_event(crate::gui::notes_view::NotesViewEvent::OpenOwner {
            owner,
            citation_source_id: None,
        });
        assert_eq!(window.view, ViewMode::Citations);
        assert_eq!(
            window.citations_view.selected.as_deref(),
            Some(citation_id.as_str())
        );

        window.apply_citations_view_event(
            crate::gui::citations_view::CitationsViewEvent::OpenSource(source_id.clone()),
        );
        assert_eq!(window.view, ViewMode::Sources);
        assert_eq!(window.sources.selected.as_deref(), Some(source_id.as_str()));

        window.view = ViewMode::Graph;
        window.apply_inspector_action(InspectorAction::OpenSources, &person_id);
        assert_eq!(window.view, ViewMode::Sources);

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn notes_tab_loads_and_opens_the_edit_dialog() {
        let db_file = temp_path("db");
        import_people(&db_file, "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 TRLR\n");

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let person_id = window.session.rows.first().expect("one person").id.clone();
        let owner = crate::db::notes::NoteOwner::Person(person_id.clone());
        window
            .app
            .add_note(&owner, "Research note")
            .expect("note saves");
        window.notes.loaded = false;
        window.reload_notes();
        assert_eq!(window.notes.notes.len(), 1);
        assert_eq!(window.notes.notes[0].owner_label, "Ada King");
        let note_id = window.notes.notes[0].id.clone();

        window.open_notes_for_edit(owner.clone(), "Notes — Ada King".to_string(), &note_id);
        assert_eq!(
            window.inspector.notes.editing.as_deref(),
            Some(note_id.as_str())
        );
        assert_eq!(window.inspector.notes.draft, "Research note");

        window.apply_notes_event(crate::gui::notes_view::NotesViewEvent::OpenOwner {
            owner: owner.clone(),
            citation_source_id: None,
        });
        assert_eq!(window.view, ViewMode::Graph);
        assert_eq!(window.app.selected_person_id(), Some(person_id.as_str()));

        let place_id = window
            .app
            .save_place(&PlaceDraft {
                name: "Uppsala".to_string(),
                ..PlaceDraft::default()
            })
            .expect("place saves");
        let place_owner = crate::db::notes::NoteOwner::Place(place_id.clone());
        window
            .app
            .add_note(&place_owner, "Place note")
            .expect("place note saves");
        window.reload_notes();
        assert_eq!(window.notes.notes.len(), 2);
        window.apply_notes_event(crate::gui::notes_view::NotesViewEvent::OpenOwner {
            owner: place_owner,
            citation_source_id: None,
        });
        assert_eq!(window.view, ViewMode::Places);
        assert_eq!(window.places.selected.as_deref(), Some(place_id.as_str()));

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn inspector_shows_person_notes_and_editor_snapshot() {
        let db_file = temp_path("db");
        import_people(&db_file, "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 TRLR\n");

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let person_id = window.session.rows.first().expect("one person").id.clone();
        let owner = crate::db::notes::NoteOwner::Person(person_id.clone());
        window
            .app
            .add_note(&owner, "Visible note\nSecond line")
            .expect("note saves");
        window.app.set_selected_person(Some(person_id.clone()));
        window.sync_inspector_form();
        window.sync_person_notes();
        assert_eq!(window.inspector.person_notes.len(), 1);
        assert_eq!(
            window.inspector.person_notes[0].body,
            "Visible note\nSecond line"
        );

        window.open_person_editor(&person_id);
        let editor = window
            .inspector
            .person_editor
            .as_ref()
            .expect("editor opens");
        assert_eq!(editor.notes.len(), 1);
        assert_eq!(editor.notes[0].body, "Visible note\nSecond line");
        window.inspector.person_notes.clear();
        window.inspector.person_notes_owner = None;
        window.sync_person_notes();
        assert_eq!(
            window.inspector.person_notes.len(),
            1,
            "invalidated notes reload for the selected person"
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn privacy_toggles_update_the_person_and_facts() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n1 BIRT\n2 DATE 2000\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let person_id = window.session.rows.first().expect("one person").id.clone();
        window.app.set_selected_person(Some(person_id.clone()));
        window.sync_inspector_form();
        let privacy = window
            .inspector
            .person_privacy
            .as_ref()
            .expect("privacy loads");
        assert!(privacy.auto_living);
        assert!(!privacy.private);
        let event_id = privacy.events[0].event_id.clone();

        window.apply_inspector_action(InspectorAction::SetPersonPrivate(true), &person_id);
        assert!(
            window
                .inspector
                .person_privacy
                .as_ref()
                .expect("privacy")
                .private
        );
        window.apply_inspector_action(InspectorAction::SetLivingOverride(Some(false)), &person_id);
        let privacy = window.inspector.person_privacy.as_ref().expect("privacy");
        assert!(privacy.auto_living);
        assert!(!privacy.effective_living);
        window.apply_inspector_action(
            InspectorAction::SetEventPrivate {
                event_id: event_id.clone(),
                private: true,
            },
            &person_id,
        );
        assert!(
            window
                .inspector
                .person_privacy
                .as_ref()
                .expect("privacy")
                .events
                .iter()
                .find(|event| event.event_id == event_id)
                .expect("birth event")
                .private
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn witness_facts_and_the_participant_editor_load() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n1 BIRT\n2 DATE 1850\n2 _WITN @I2@\n3 _ROLE Godparent\n0 @I2@ INDI\n1 NAME Bo /King/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let ada = window
            .session
            .rows
            .iter()
            .find(|row| row.given_name == "Ada")
            .expect("Ada")
            .id
            .clone();
        let bo = window
            .session
            .rows
            .iter()
            .find(|row| row.given_name == "Bo")
            .expect("Bo")
            .id
            .clone();
        let ada_facts = window.inspector.person_facts.get(&ada).expect("Ada facts");
        let birth = ada_facts
            .iter()
            .find(|fact| fact.event_type == "BIRTH")
            .expect("birth with witness");
        assert_eq!(birth.participants.len(), 1);
        assert_eq!(birth.participants[0].role_label, "Godparent");
        let bo_facts = window.inspector.person_facts.get(&bo).expect("Bo facts");
        assert_eq!(bo_facts.len(), 1);
        assert_eq!(bo_facts[0].role.as_deref(), Some("Godparent"));
        assert_eq!(bo_facts[0].principal.as_deref(), Some("Ada King"));

        let event_id = birth.event_id.clone();
        window.app.set_selected_person(Some(ada.clone()));
        window.apply_inspector_action(InspectorAction::EditParticipants(event_id.clone()), &ada);
        let form = window
            .inspector
            .pending_participants
            .as_ref()
            .expect("participant editor opens");
        assert_eq!(form.event_id, event_id);
        assert_eq!(form.roles[0].label, "Godparent");
        assert_eq!(form.participants.len(), 1);

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn imported_facts_load_for_the_inspector() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n1 OCCU Teacher\n2 DATE 1870\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let window = TreeWindow::new(app, None);
        let person_id = window.session.rows.first().expect("one person").id.clone();
        let facts = window
            .inspector
            .person_facts
            .get(&person_id)
            .expect("facts loaded for the person");
        assert_eq!(facts.len(), 1);
        assert_eq!(facts[0].event_type, "OCCUPATION");
        assert_eq!(facts[0].label, "Occupation");
        assert_eq!(facts[0].date.as_deref(), Some("1870"));
        assert_eq!(facts[0].value.as_deref(), Some("Teacher"));

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn place_events_refresh_the_grid_and_inspector() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        window.reload_places();
        assert!(window.places.loaded);

        let person_id = window.session.rows.first().expect("one person").id.clone();
        window.app.set_selected_person(Some(person_id.clone()));
        window.sync_inspector_form();
        window.inspector.form.birth_place = "Uppsala".to_string();
        let details = window.inspector.form.to_details();
        window.edit_person(details);
        window.reload_places();
        assert_eq!(window.places.places.len(), 1);
        assert_eq!(window.places.places[0].event_count, 1);
        let id = window.places.places[0].id.clone();

        window.apply_places_event(PlacesEvent::Select(id.clone()));
        assert_eq!(window.places.usage.len(), 1);
        assert_eq!(window.places.usage[0].event_type, "BIRTH");
        assert_eq!(
            window.places.usage[0].person_name.as_deref(),
            Some("Johan Ahlberg")
        );
        window.app.set_selected_person(None);
        window.view = ViewMode::Places;
        window.apply_places_event(PlacesEvent::SelectPerson(person_id.clone()));
        assert_eq!(window.app.selected_person_id(), Some(person_id.as_str()));
        assert_eq!(window.view, ViewMode::Places);
        window.sync_inspector_form();
        assert_eq!(window.inspector.form.given_name, "Johan");

        window.places.draft.name = "Uppsala, Sweden".to_string();
        let draft = window.places.draft.to_draft().expect("draft parses");
        window.apply_places_event(PlacesEvent::Save(Box::new(draft)));
        assert_eq!(window.places.places.len(), 1);
        assert_eq!(window.places.places[0].name, "Uppsala, Sweden");
        window.sync_inspector_form();
        assert_eq!(
            window.inspector.form.birth_place, "Uppsala, Sweden",
            "the inspector reloads the renamed place"
        );

        window.apply_places_event(PlacesEvent::Delete(id));
        assert!(window.places.places.is_empty());
        assert!(window.places.usage.is_empty());
        assert!(!window.places.editing);
        window.sync_inspector_form();
        assert!(
            window.inspector.form.birth_place.is_empty(),
            "deleting the place clears the event place"
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn place_events_can_be_edited_from_the_usage_row() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n1 BIRT\n2 DATE 12 JAN 1850\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let person_id = window.session.rows.first().expect("one person").id.clone();
        window.app.set_selected_person(Some(person_id.clone()));
        window.sync_inspector_form();
        window.inspector.form.birth_place = "Uppsala".to_string();
        let details = window.inspector.form.to_details();
        window.edit_person(details);
        window.reload_places();

        let place_id = window.places.places[0].id.clone();
        window.apply_places_event(PlacesEvent::Select(place_id.clone()));
        let event_id = window.places.usage[0].event_id.clone();
        window.apply_places_event(PlacesEvent::EditEvent(event_id.clone()));

        let mut editor = window.event_editor.take().expect("event editor opens");
        assert_eq!(editor.draft.date, "12 JAN 1850");
        assert_eq!(editor.event_label, "Birth");
        assert_eq!(editor.place_name.as_deref(), Some("Uppsala"));
        assert_eq!(editor.person_id.as_deref(), Some(person_id.as_str()));
        assert!(!editor.is_dirty());

        editor.draft.date = "3 mar 1851".to_string();
        editor.draft.description = "Moved into the parish".to_string();
        editor.draft.private = true;
        let draft = editor.draft.clone();
        window.apply_event_editor_outcome(editor, EventEditorOutcome::Save(draft));

        assert!(window.event_editor.is_none());
        assert_eq!(window.places.selected.as_deref(), Some(place_id.as_str()));
        assert_eq!(window.places.usage[0].date.as_deref(), Some("3 MAR 1851"));
        let record = window
            .app
            .load_event(&event_id)
            .expect("event loads")
            .expect("event exists");
        assert_eq!(record.description.as_deref(), Some("Moved into the parish"));
        assert!(record.private);
        window.sync_inspector_form();
        assert_eq!(window.inspector.form.birth, "3 MAR 1851");

        window.apply_places_event(PlacesEvent::EditEvent(event_id));
        let editor = window.event_editor.take().expect("editor reopens");
        window.apply_event_editor_outcome(editor, EventEditorOutcome::Cancel);
        assert!(window.event_editor.is_none(), "cancel closes the editor");

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn gazetteer_results_fill_the_place_draft_and_focus_the_map() {
        let db_file = temp_path("db");
        import_people(&db_file, "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 TRLR\n");
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let place_id = window
            .app
            .save_place(&PlaceDraft {
                name: "Old".to_string(),
                ..PlaceDraft::default()
            })
            .expect("place saves");
        window.reload_places();
        window.apply_places_event(PlacesEvent::Select(place_id.clone()));

        let hit = GazetteerHit {
            display_name: "Uppsala, Sweden".to_string(),
            latitude: 59.8586,
            longitude: 17.6389,
            kind: Some("city".to_string()),
            class: Some("place".to_string()),
        };
        window.use_gazetteer_hit(hit.clone());
        assert_eq!(window.view, ViewMode::Places);
        assert_eq!(window.places.draft.id.as_deref(), Some(place_id.as_str()));
        assert_eq!(window.places.draft.name, "Uppsala, Sweden");
        assert_eq!(window.places.draft.latitude, "59.858600");
        assert_eq!(window.places.draft.longitude, "17.638900");
        assert!(window.places.editing);

        window.places.selected = None;
        window.places.editing = false;
        window.use_gazetteer_hit(hit.clone());
        assert_eq!(window.places.draft.id, None);
        assert!(window.places.usage.is_empty());
        assert!(window.places.editing);

        window.show_gazetteer_on_map(hit.clone());
        assert_eq!(window.view, ViewMode::Map);
        assert!(!window.map.needs_fit);
        assert_eq!(window.map.zoom, 12);
        assert!((window.map.center_x - crate::model::map::lon_to_x(17.6389)).abs() < 1e-9);
        assert!((window.map.center_y - crate::model::map::lat_to_y(59.8586)).abs() < 1e-9);

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn map_tab_filters_places_by_group_and_opens_the_place() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 @I2@ INDI\n1 NAME Bo /King/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let ada = window
            .session
            .rows
            .iter()
            .find(|row| row.given_name == "Ada")
            .expect("Ada")
            .id
            .clone();
        let bo = window
            .session
            .rows
            .iter()
            .find(|row| row.given_name == "Bo")
            .expect("Bo")
            .id
            .clone();
        for (person_id, place) in [(&ada, "Uppsala"), (&bo, "Lund")] {
            window.app.set_selected_person(Some(person_id.clone()));
            window.sync_inspector_form();
            window.inspector.form.birth_place = place.to_string();
            let details = window.inspector.form.to_details();
            window.edit_person(details);
        }
        window.reload_places();
        assert_eq!(window.places.places.len(), 2);
        let uppsala = window
            .places
            .places
            .iter()
            .find(|place| place.name == "Uppsala")
            .expect("Uppsala")
            .id
            .clone();
        let lund = window
            .places
            .places
            .iter()
            .find(|place| place.name == "Lund")
            .expect("Lund")
            .id
            .clone();
        for (place_id, latitude, longitude) in [
            (&uppsala, "59.8586", "17.6389"),
            (&lund, "55.7047", "13.1910"),
        ] {
            window.apply_places_event(PlacesEvent::Select(place_id.clone()));
            window.places.draft.latitude = latitude.to_string();
            window.places.draft.longitude = longitude.to_string();
            let draft = window.places.draft.to_draft().expect("coordinate draft");
            window.apply_places_event(PlacesEvent::Save(Box::new(draft)));
        }

        let group_id = window
            .app
            .save_group(&GroupDraft {
                name: "One".to_string(),
                ..GroupDraft::default()
            })
            .expect("group saves");
        window
            .app
            .add_group_member(&group_id, &ada)
            .expect("member added");

        window.reload_map();
        assert_eq!(window.map.places.len(), 2);
        assert_eq!(window.map.groups.len(), 1);
        window.select_map_group(Some(group_id));
        let visible = window.map.visible_ids.as_ref().expect("group filter set");
        assert_eq!(visible.len(), 1);
        assert!(visible.contains(&uppsala));

        window.open_place_from_map(uppsala.clone());
        assert_eq!(window.view, ViewMode::Places);
        assert_eq!(window.places.selected.as_deref(), Some(uppsala.as_str()));
        assert_eq!(window.places.usage.len(), 1);

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn geocode_results_update_place_coordinates() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let id = window
            .app
            .save_place(&PlaceDraft {
                name: "Uppsala".to_string(),
                ..PlaceDraft::default()
            })
            .expect("place saves");
        window.reload_places();
        window.apply_places_event(PlacesEvent::Select(id.clone()));
        window.open_geocode();
        assert_eq!(window.geocode.places.len(), 1);
        assert_eq!(window.geocode.places[0].id, id);

        let result = GeocodeResult {
            place_id: id.clone(),
            place_name: "Uppsala".to_string(),
            query: "uppsala".to_string(),
            outcome: GeocodeOutcome::Found {
                display_name: "Uppsala, Sweden".to_string(),
                latitude: 59.8586,
                longitude: 17.6389,
            },
            cached: false,
        };
        window.geocode.finish(GeocodeReport {
            results: vec![result.clone()],
            cancelled: false,
            error: None,
        });
        window.apply_geocode(vec![result]);

        assert!(!window.geocode.open);
        assert_eq!(window.places.places.len(), 1);
        assert_eq!(window.places.places[0].latitude, Some(59.8586));
        assert_eq!(window.places.places[0].longitude, Some(17.6389));
        assert_eq!(window.places.draft.latitude, "59.8586");
        assert_eq!(window.places.draft.longitude, "17.6389");

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn place_clean_renames_and_merges_from_the_places_tab() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let save = |window: &mut TreeWindow, name: &str| {
            window
                .app
                .save_place(&PlaceDraft {
                    name: name.to_string(),
                    ..PlaceDraft::default()
                })
                .expect("place saves")
        };
        save(&mut window, "PARIS");
        let selected = save(&mut window, "paris");
        window.reload_places();
        window.apply_places_event(PlacesEvent::Select(selected.clone()));

        window.open_place_clean();
        let key = window
            .place_clean
            .components
            .iter()
            .find(|component| component.key == "paris")
            .expect("paris component")
            .key
            .clone();
        window.place_clean.selected.insert(key);
        window.place_clean.refresh_preview();
        assert_eq!(window.place_clean.preview.places.len(), 1);
        let preview = window.place_clean.preview.clone();
        window.apply_place_clean_plan(&preview);

        assert_eq!(window.places.places.len(), 1);
        assert_eq!(window.places.places[0].name, "Paris");
        let keeper = window.places.places[0].id.clone();
        assert_eq!(
            window.places.selected.as_deref(),
            Some(keeper.as_str()),
            "a merged place remaps the selection to the keeper"
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn repository_events_refresh_the_grid_and_editor() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        window.reload_repositories();
        assert!(window.repositories.loaded);
        let source_id = window
            .app
            .save_source(&SourceDraft {
                title: "Parish Book".to_string(),
                ..SourceDraft::default()
            })
            .expect("source saves");

        window.apply_repositories_event(RepositoriesEvent::New);
        window.repositories.draft.name = "Uppsala Archive".to_string();
        window.repositories.draft.address = "Main Street".to_string();
        window.repositories.draft.links = vec![crate::db::repositories::RepositoryLinkDraft {
            source_id: source_id.clone(),
            call_number: "12/34".to_string(),
            media_type: "film".to_string(),
        }];
        let draft = window.repositories.draft.clone();
        window.apply_repositories_event(RepositoriesEvent::Save(Box::new(draft)));

        assert_eq!(window.repositories.repositories.len(), 1);
        assert_eq!(window.repositories.repositories[0].source_count, 1);
        assert_eq!(window.repositories.sources.len(), 1);
        assert_eq!(window.repositories.sources[0].title, "Parish Book");
        let id = window
            .repositories
            .selected
            .clone()
            .expect("the saved repository is selected");
        window.repositories.draft.name = "Renamed Archive".to_string();
        let draft = window.repositories.draft.clone();
        window.apply_repositories_event(RepositoriesEvent::Save(Box::new(draft)));
        assert_eq!(window.repositories.repositories[0].source_count, 1);
        let record = window
            .app
            .load_repository(&id)
            .expect("load")
            .expect("repository exists");
        assert_eq!(record.name, "Renamed Archive");
        assert_eq!(record.links.len(), 1, "metadata saves keep links");

        window.apply_repositories_event(RepositoriesEvent::Delete(id));
        assert!(window.repositories.repositories.is_empty());
        assert!(!window.repositories.editing);
        assert!(matches!(window.app.status(), UiStatus::Success(_)));

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn merging_sources_moves_citations_and_refreshes_the_list() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        window.reload_sources();
        let target_id = window
            .app
            .save_source(&SourceDraft {
                title: "Target".to_string(),
                ..SourceDraft::default()
            })
            .expect("target saves");
        let source_id = window
            .app
            .save_source(&SourceDraft {
                title: "Source".to_string(),
                ..SourceDraft::default()
            })
            .expect("source saves");
        let person_id = window.session.rows.first().expect("one person").id.clone();
        window
            .app
            .add_citation(&source_id, &person_id, "BIRTH", Some("12"), None)
            .expect("citation adds");
        window.sources.selected = Some(source_id.clone());
        window.reload_sources();
        window.sources.merge_open = true;

        window.apply_sources_event(SourcesEvent::Merge {
            source_id,
            target_id: target_id.clone(),
        });

        assert_eq!(window.sources.list.len(), 1);
        assert_eq!(window.sources.selected.as_deref(), Some(target_id.as_str()));
        assert_eq!(window.sources.draft.title, "Target");
        assert!(!window.sources.merge_open);
        assert!(
            !window.inspector.citations.loaded,
            "the inspector reloads citations"
        );
        assert!(matches!(window.app.status(), UiStatus::Success(_)));

        window.app.set_selected_person(Some(person_id.clone()));
        window.sync_citations();
        assert_eq!(window.inspector.citations.citations.len(), 1);
        assert_eq!(
            window.inspector.citations.citations[0].source_title,
            "Target"
        );
        assert_eq!(window.inspector.citations.citations[0].page, "12");

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn deleting_the_selected_person_clears_the_selection() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let person_id = window
            .session
            .rows
            .first()
            .expect("one imported person")
            .id
            .clone();
        window.app.set_selected_person(Some(person_id.clone()));

        window.delete_person(&person_id);

        assert!(window.session.rows.is_empty(), "the row is gone");
        assert_eq!(
            window.app.selected_person_id(),
            None,
            "selection cleared with the person"
        );
        assert!(matches!(window.app.status(), UiStatus::Success(_)));

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn closing_the_inspector_clears_the_selection() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let person_id = window
            .session
            .rows
            .first()
            .expect("one imported person")
            .id
            .clone();
        window.app.set_selected_person(Some(person_id.clone()));
        assert!(window.app.selected_person_id().is_some());

        window.apply_inspector_action(InspectorAction::Close, &person_id);

        assert_eq!(
            window.app.selected_person_id(),
            None,
            "closing the panel clears the selection so it hides"
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn saving_inspector_edits_updates_the_row_and_vitals() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let person_id = window
            .session
            .rows
            .first()
            .expect("one imported person")
            .id
            .clone();
        window.app.set_selected_person(Some(person_id.clone()));
        window.sync_inspector_form();
        assert_eq!(window.inspector.form.given_name, "Johan", "buffer synced");

        window.inspector.form.given_name = "Hans".to_string();
        window.inspector.form.birth = "1870".to_string();
        window.inspector.form.birth_place = "Cuckfield".to_string();
        let details = window.inspector.form.to_details();
        window.edit_person(details);

        let row = window.session.rows.first().expect("the row survived");
        assert_eq!(row.given_name, "Hans");
        assert_eq!(row.birth.as_deref(), Some("1870"), "vitals reloaded");
        let vitals = window
            .session
            .dates
            .get(&person_id)
            .expect("vitals reloaded");
        assert_eq!(
            vitals.birth_place.as_deref(),
            Some("Cuckfield"),
            "places reload with the dates"
        );
        assert!(matches!(window.app.status(), UiStatus::Success(_)));

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn detail_edits_refresh_only_the_changed_person_badges() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n\
             0 @I1@ INDI\n1 NAME Ada /King/\n\
             0 @I2@ INDI\n1 NAME Bo /King/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let id_for = |window: &TreeWindow, given: &str| {
            window
                .session
                .rows
                .iter()
                .find(|row| row.given_name == given)
                .expect("person")
                .id
                .clone()
        };
        let ada = id_for(&window, "Ada");
        let bo = id_for(&window, "Bo");

        window
            .app
            .save_group(&crate::db::groups::GroupDraft {
                name: "Ada branch".to_string(),
                rule: Some(crate::model::person_search::PersonSearchCriteria {
                    name: "Ada".to_string(),
                    ..crate::model::person_search::PersonSearchCriteria::default()
                }),
                ..crate::db::groups::GroupDraft::default()
            })
            .expect("rule group");
        let manual_id = window
            .app
            .save_group(&crate::db::groups::GroupDraft {
                name: "Manual".to_string(),
                ..crate::db::groups::GroupDraft::default()
            })
            .expect("manual group");
        window
            .app
            .add_group_member(&manual_id, &ada)
            .expect("group member");
        let label_id = window
            .app
            .save_label(&crate::db::labels::LabelDraft {
                name: "Brick wall".to_string(),
                color: 0x33aa66,
                ..crate::db::labels::LabelDraft::default()
            })
            .expect("label");
        window
            .app
            .add_label_member(&label_id, &ada)
            .expect("label member");
        window.refresh_person_badges();
        assert_eq!(
            window
                .session
                .person_badges
                .get(&ada)
                .expect("badges")
                .len(),
            3
        );

        window.app.set_selected_person(Some(ada.clone()));
        window.sync_inspector_form();
        window.inspector.form.given_name = "Zoe".to_string();
        let details = window.inspector.form.to_details();
        window.edit_person(details);

        let badges = window.session.person_badges.get(&ada).expect("badges");
        assert!(
            !badges.iter().any(|badge| badge.name == "Ada branch"),
            "the rule no longer matches"
        );
        assert!(badges.iter().any(|badge| badge.name == "Manual"));
        assert!(badges.iter().any(|badge| badge.name == "Brick wall"));
        assert!(
            window
                .session
                .person_badges
                .get(&bo)
                .is_none_or(Vec::is_empty),
            "other people keep their badges"
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn detail_edits_patch_bookmarks_and_defer_couple_rows() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n\
             0 @I1@ INDI\n1 NAME Ada /King/\n\
             0 @I2@ INDI\n1 NAME Charles /Babbage/\n1 SEX M\n\
             0 @F1@ FAM\n1 HUSB @I2@\n1 WIFE @I1@\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let ada = window
            .session
            .rows
            .iter()
            .find(|row| row.given_name == "Ada")
            .expect("Ada")
            .id
            .clone();
        window.toggle_bookmark(&ada);
        assert_eq!(window.session.bookmarks.len(), 1);
        assert!(
            window
                .couple_rows
                .iter()
                .any(|couple| couple.partner2_name.contains("Ada"))
        );

        window.app.set_selected_person(Some(ada.clone()));
        window.sync_inspector_form();
        window.inspector.form.given_name = "Zoe".to_string();
        let details = window.inspector.form.to_details();
        window.edit_person(details);

        assert!(window.session.bookmarks[0].name.contains("Zoe"));
        assert!(window.couple_rows_stale);
        assert!(
            window
                .couple_rows
                .iter()
                .any(|couple| couple.partner2_name.contains("Ada")),
            "couple rows stay stale until the tab opens"
        );

        window.ensure_couple_rows();
        assert!(!window.couple_rows_stale);
        assert!(
            window
                .couple_rows
                .iter()
                .any(|couple| couple.partner2_name.contains("Zoe"))
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn detail_edits_defer_group_member_counts() {
        let db_file = temp_path("db");
        import_people(&db_file, "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 TRLR\n");

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let ada = window.session.rows.first().expect("Ada").id.clone();
        window
            .app
            .save_group(&crate::db::groups::GroupDraft {
                name: "Ada branch".to_string(),
                rule: Some(crate::model::person_search::PersonSearchCriteria {
                    name: "Ada".to_string(),
                    ..crate::model::person_search::PersonSearchCriteria::default()
                }),
                ..crate::db::groups::GroupDraft::default()
            })
            .expect("rule group");
        window.reload_groups();
        let count = |window: &TreeWindow| {
            window
                .research
                .groups
                .groups
                .iter()
                .find(|group| group.name == "Ada branch")
                .expect("group")
                .member_count
        };
        assert_eq!(count(&window), 1);

        window.app.set_selected_person(Some(ada));
        window.sync_inspector_form();
        window.inspector.form.given_name = "Zoe".to_string();
        let details = window.inspector.form.to_details();
        window.edit_person(details);

        assert!(window.research.groups.counts_dirty);
        assert_eq!(count(&window), 1, "the count waits for the Research tab");
        window.refresh_group_member_counts();
        assert!(!window.research.groups.counts_dirty);
        assert_eq!(count(&window), 0);

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn child_relationship_edits_reload_the_session_map() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n\
             0 @I1@ INDI\n1 NAME Parent /One/\n\
             0 @I2@ INDI\n1 NAME Child /One/\n\
             0 @F1@ FAM\n1 HUSB @I1@\n1 CHIL @I2@\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let family_id = window.session.tree.families[0].id.clone();
        let child_id = window
            .session
            .rows
            .iter()
            .find(|row| row.given_name == "Child")
            .expect("child")
            .id
            .clone();

        window
            .app
            .set_child_pedigree(&family_id, &child_id, crate::db::Pedigree::Adopted)
            .expect("pedigree update");
        window.apply_pending_changes();
        assert_eq!(
            window.session.child_pedigrees.get(&(family_id, child_id)),
            Some(&crate::db::Pedigree::Adopted)
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn submitting_a_parent_relation_links_both_people() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let person_id = window
            .session
            .rows
            .first()
            .expect("one imported person")
            .id
            .clone();
        window.app.set_selected_person(Some(person_id.clone()));

        let mut form = RelationForm::new(&person_id, RelationKind::Parent, "Johan Senior");
        form.details.given_name = "Johan Senior".to_string();
        form.details.surname = "Ahlberg".to_string();
        window.submit_relation(form);

        assert_eq!(
            window.session.tree.people.len(),
            2,
            "the parent joined the tree"
        );
        assert_eq!(
            inspector::connections(
                &window.session.tree,
                &person_id,
                &window.session.marriages,
                &window.session.child_pedigrees,
                false
            )
            .parents
            .len(),
            1,
            "the child gained one parent"
        );
        assert!(matches!(window.app.status(), UiStatus::Success(_)));
        assert_eq!(
            window.app.selected_person_id(),
            Some(person_id.as_str()),
            "focus stays on the child"
        );

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn linking_an_existing_person_as_a_spouse_updates_the_tree() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n\
             0 @I2@ INDI\n1 NAME Maria /Ekdahl/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let first = window
            .session
            .rows
            .first()
            .expect("first person")
            .id
            .clone();
        let second = window
            .session
            .rows
            .get(1)
            .expect("second person")
            .id
            .clone();

        window.link_existing_relation(&first, RelationKind::Spouse, &second, ParentRole::Father);

        let linked = window.session.tree.families.iter().any(|family| {
            let couple = [family.husband_id.as_deref(), family.wife_id.as_deref()];
            couple.contains(&Some(first.as_str())) && couple.contains(&Some(second.as_str()))
        });
        assert!(linked, "the two people share a family after linking");
        assert!(matches!(window.app.status(), UiStatus::Success(_)));

        let _ = std::fs::remove_file(&db_file);
    }

    #[test]
    fn focusing_a_person_selects_it_and_recenters_the_view() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Johan /Ahlberg/\n0 TRLR\n",
        );

        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        window.view = ViewMode::People;
        let person_id = window.session.rows.first().expect("one person").id.clone();

        window.focus_person(&person_id);

        assert_eq!(
            window.app.selected_person_id(),
            Some(person_id.as_str()),
            "the relative becomes the selection"
        );
        assert_eq!(window.view, ViewMode::Graph, "the graph opens");
        let node = window
            .canvas
            .scene
            .nodes
            .iter()
            .find(|node| node.person_id == person_id)
            .expect("the node is laid out");
        assert_eq!(
            window.canvas.viewport.pan,
            pan_centering(node.bounds.center(), window.canvas.viewport.zoom),
            "the viewport centres on the node"
        );

        let _ = std::fs::remove_file(&db_file);
    }
    #[test]
    fn editing_a_person_updates_rows_without_moving_the_scene() {
        let db_file = temp_path("db");
        import_people(
            &db_file,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n\
             0 @I2@ INDI\n1 NAME Charles /Babbage/\n0 TRLR\n",
        );
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        let mut window = TreeWindow::new(app, None);
        let id = window.session.rows.first().expect("row").id.clone();
        window.app.set_selected_person(Some(id.clone()));
        let other = window.session.rows.iter().find(|row| row.id != id).cloned();
        let before: Vec<(String, egui::Rect)> = window
            .canvas
            .scene
            .nodes
            .iter()
            .map(|node| (node.person_id.clone(), node.bounds))
            .collect();

        window.media.albums_loaded = true;
        let details = PersonDetails::new("Renamed", "", "Person", "", "U", None, None);
        window.edit_person(details);

        assert!(
            window.media.albums_loaded,
            "a person edit must not invalidate the media tab"
        );
        let after: Vec<(String, egui::Rect)> = window
            .canvas
            .scene
            .nodes
            .iter()
            .map(|node| (node.person_id.clone(), node.bounds))
            .collect();
        assert_eq!(before, after, "editing a profile must not move the canvas");
        let row = window
            .session
            .rows
            .iter()
            .find(|row| row.id == id)
            .expect("row");
        assert_eq!(row.given_name, "Renamed");
        assert_eq!(
            other.as_ref(),
            window.session.rows.iter().find(|row| row.id != id),
            "other rows are left untouched"
        );
        assert!(!window.app.has_pending_changes());

        let _ = std::fs::remove_file(&db_file);
    }
    #[test]
    fn audited_save_requires_explanation_and_logs_the_change() {
        let db_file = temp_path("db");
        import_people(&db_file, "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 TRLR\n");
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        app.set_audit_mode(true).expect("audit mode persists");
        let mut window = TreeWindow::new(app, None);
        window.session.tree_settings.audit_mode = true;
        let id = window.session.rows.first().expect("row").id.clone();
        window.app.set_selected_person(Some(id.clone()));
        window.sync_inspector_form();

        let details = PersonDetails::new("Augusta", "", "King", "", "F", None, None);
        window.edit_person(details.clone());
        let filter = crate::model::audit::AuditFilter::default();
        assert!(
            window
                .app
                .load_audit_logs(&filter, None)
                .expect("logs")
                .0
                .is_empty(),
            "a missing explanation writes nothing"
        );
        assert!(window.inspector.audit.error.is_some());

        window.inspector.audit.explanation = "fixed the given name".to_string();
        window.edit_person(details.clone());
        let (rows, total) = window.app.load_audit_logs(&filter, None).expect("logs");
        assert_eq!(total, 1);
        assert_eq!(rows[0].entity_id, id);
        assert_eq!(rows[0].explanation, "fixed the given name");
        assert_eq!(rows[0].action, "updated");
        assert_eq!(
            window
                .session
                .rows
                .iter()
                .find(|row| row.id == id)
                .expect("row")
                .given_name,
            "Augusta"
        );

        let _ = std::fs::remove_file(&db_file);
    }
    #[test]
    fn audited_save_is_blocked_while_a_job_runs() {
        let db_file = temp_path("db");
        import_people(&db_file, "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n0 TRLR\n");
        let mut app = StemmaApp::new();
        app.activate_tree(&db_file);
        app.set_audit_mode(true).expect("audit mode persists");
        let mut window = TreeWindow::new(app, None);
        window.session.tree_settings.audit_mode = true;
        let id = window.session.rows.first().expect("row").id.clone();
        window.app.set_selected_person(Some(id.clone()));
        window.sync_inspector_form();

        let details = PersonDetails::new("Augusta", "", "King", "", "F", None, None);
        window.inspector.audit.explanation = "fixed the given name".to_string();
        window.app.set_busy_for_test(true);
        window.edit_person(details.clone());

        let filter = crate::model::audit::AuditFilter::default();
        assert!(
            window
                .app
                .load_audit_logs(&filter, None)
                .expect("logs")
                .0
                .is_empty(),
            "saves are refused while a job owns the tree"
        );
        assert!(matches!(
            window.app.status(),
            UiStatus::Error(message) if message == crate::i18n::tr("status.tree_busy")
        ));
        assert_eq!(
            window
                .session
                .rows
                .iter()
                .find(|row| row.id == id)
                .expect("row")
                .given_name,
            "Ada",
            "the profile is untouched"
        );

        window.app.set_busy_for_test(false);
        window.edit_person(details);
        assert_eq!(
            window.app.load_audit_logs(&filter, None).expect("logs").1,
            1,
            "the same save succeeds once the job is done"
        );

        let _ = std::fs::remove_file(&db_file);
    }
}

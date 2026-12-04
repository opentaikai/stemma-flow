//! Tree lifecycle actions, watch list and inspector wiring.

use crate::app;
use crate::app::UiStatus;
use crate::db::dataclean::DataCleanSelection;
use crate::db::find::{FindResults, FindTarget};
use crate::db::groups::GroupSummary;
use crate::db::media::{MediaDraft, MediaOwner};
use crate::db::merge::MergeDraft;
use crate::db::notes::NoteOwner;
use crate::db::people::{ParentRole, PersonDetails};
use crate::db::search_replace::ReplaceSelection;
use crate::db::sources::SourceDraft;
use crate::db::tasks::TaskOwner;
use crate::geocode::GazetteerHit;
use crate::gui::administrative_lists as administrative_lists_ui;
use crate::gui::advanced_search::{self as advanced_search_ui, AdvancedSearchEvent};
use crate::gui::ahnentafel_list as ahnentafel_list_ui;
use crate::gui::associations::{self as associations_dialog, AssociationOutcome};
use crate::gui::associations_view::{self as association_view_ui, AssociationViewEvent};
use crate::gui::audit_report::{self as audit_report_ui, AuditReportEvent};
use crate::gui::calendar_report as calendar_report_ui;
use crate::gui::citations::CitationDraft;
use crate::gui::cleanup_report as cleanup_report_ui;
use crate::gui::couples::{self as couples_ui, CouplesEvent};
use crate::gui::database_tools::{self as database_tools_ui, DatabaseToolsEvent};
use crate::gui::dataclean::{self as dataclean_ui, DataCleanEvent};
use crate::gui::date_calculator;
use crate::gui::descendant_list::{self as descendant_list_ui, DescendantListEvent};
use crate::gui::dialogs;
use crate::gui::event_editor::{self, EventEditorOutcome};
use crate::gui::export_dialog;
use crate::gui::fact_types::{self, FactTypesEvent};
use crate::gui::family_book as family_book_ui;
use crate::gui::family_sheet::{self as family_sheet_ui, FamilyChoice};
use crate::gui::fan_chart as fan_chart_ui;
use crate::gui::file_prompt::{
    self as file_prompt_ui, FilePromptEvent, FilePromptKind, FilePromptRequest,
};
use crate::gui::find_everywhere::{self as find_ui, FindEvent};
use crate::gui::gazetteer::{self as gazetteer_ui, GazetteerEvent};
use crate::gui::geocode::{self as geocode_ui, GeocodeEvent};
use crate::gui::hourglass_chart as hourglass_chart_ui;
use crate::gui::individual_list as individual_list_ui;
use crate::gui::individual_summary::{self as individual_summary_ui, IndividualSummaryEvent};
use crate::gui::inspector;
use crate::gui::inspector::InspectorAction;
use crate::gui::inspector::InspectorForm;
use crate::gui::inspector::NewPersonOutcome;
use crate::gui::inspector::NewPersonState;
use crate::gui::inspector::RelationForm;
use crate::gui::inspector::RelationKind;
use crate::gui::inspector::RelationOutcome;
use crate::gui::kinship_report as kinship_report_ui;
use crate::gui::labels::{self as label_ui, LabelEvent};
use crate::gui::map as map_ui;
use crate::gui::media::{self as media_ui, MediaAttachOutcome, MediaAttachState, MediaEvent};
use crate::gui::media_repair::{self as media_repair_ui, MediaRepairEvent};
use crate::gui::merge as merge_dialog;
use crate::gui::merge::MergeEvent;
use crate::gui::notes::{self as notes_dialog, NotesOutcome};
use crate::gui::pedigree;
use crate::gui::pedigree_chart::{self as pedigree_chart_ui, PedigreeChartEvent};
use crate::gui::person_editor::{EditorPrompt, PersonEditor};
use crate::gui::photo_tree::{self as photo_tree_ui, PhotoTreeEvent};
use crate::gui::place_clean as place_clean_ui;
use crate::gui::places::{self, PlacesEvent};
use crate::gui::print_settings as print_settings_ui;
use crate::gui::problems::ProblemsEvent;
use crate::gui::repositories::{self, RepositoriesEvent};
use crate::gui::research::{self as research_ui, ResearchEvent};
use crate::gui::scrapbook as scrapbook_ui;
use crate::gui::search_replace::{self as search_replace_ui, SearchReplaceEvent};
use crate::gui::share_bundle as share_bundle_ui;
use crate::gui::soundex;
use crate::gui::sources::{self, SourcesEvent};
use crate::gui::tabs;
use crate::gui::tasks::{self as task_ui, TaskAttachOutcome, TaskAttachState, TaskEvent};
use crate::gui::timeline as timeline_ui;
use crate::gui::wall_chart as wall_chart_ui;
use crate::gui::watchlist;
use crate::gui::watchlist::WatchEvent;
use crate::gui::website_export as website_export_ui;
use crate::gui::welcome;
use crate::model::audit::AuditFilter;
use crate::model::dataclean::DataCleanPlan;
use crate::model::geocode::GeocodeResult;
use crate::model::media_repair::MediaRepairMatch;
use crate::model::relationship::Kinship;
use crate::report::research_log::ResearchLogReport;
use eframe::Frame;
use egui::Ui;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::RECENT_TREES_KEY;
use super::RelationshipCache;
use super::loading::{load_error, pan_centering};

use super::TreeWindow;

impl TreeWindow {
    /// Opens the in-app open prompt, which also offers a native Browse button.
    pub(super) fn open_tree(&mut self, _frame: &mut Frame) {
        self.file_prompt.open_tree();
    }

    /// Opens the in-app create prompt, which also offers a native Browse button.
    pub(super) fn create_new_tree(&mut self, _frame: &mut Frame) {
        self.file_prompt.new_tree();
    }

    /// Opens the in-app GEDCOM import prompt for the current tree.
    pub(super) fn import_gedcom(&mut self) {
        self.file_prompt.import_gedcom();
    }

    /// Opens the two-field GEDCOM import prompt for a new tree.
    pub(super) fn import_gedcom_new(&mut self) {
        self.file_prompt.import_new_tree();
    }

    /// Opens the export destination prompt after the privacy options.
    pub(super) fn export_gedcom(&mut self) {
        let default = self
            .app
            .active_db()
            .and_then(Path::parent)
            .map(|directory| directory.join("family_tree.ged"))
            .or_else(|| dirs::document_dir().map(|directory| directory.join("family_tree.ged")))
            .unwrap_or_else(|| PathBuf::from("family_tree.ged"));
        self.file_prompt.export_gedcom(default);
    }

    pub(super) fn show_file_prompt(&mut self, ctx: &egui::Context, frame: &mut Frame) {
        let Some(event) = file_prompt_ui::show(ctx, &mut self.file_prompt) else {
            return;
        };
        match event {
            FilePromptEvent::Request(request) => match request {
                FilePromptRequest::CreateTree(path) => self.create_new_tree_at(path, frame),
                FilePromptRequest::OpenTree(path) => self.open_tree_prompt_at(path, frame),
                FilePromptRequest::ImportGedcom(source) => {
                    self.file_prompt.close();
                    self.app.begin_import(source);
                }
                FilePromptRequest::ImportNewTree { source, target } => {
                    self.file_prompt.close();
                    self.app.begin_import_new(source, target);
                }
                FilePromptRequest::ExportGedcom(destination) => {
                    self.file_prompt.close();
                    self.app
                        .begin_export_with_options(self.export_options, destination);
                }
            },
            FilePromptEvent::BrowsePrimary => self.browse_file_prompt_primary(),
            FilePromptEvent::BrowseSecondary => self.browse_file_prompt_secondary(),
            FilePromptEvent::Cancel => {
                self.file_prompt.close();
                self.app.set_status(UiStatus::Cancelled);
            }
        }
    }

    fn browse_file_prompt_primary(&mut self) {
        let picked = match self.file_prompt.kind() {
            Some(FilePromptKind::NewTree) => dialogs::prompt_new_tree_path(),
            Some(FilePromptKind::OpenTree) => dialogs::pick_tree_open_path(),
            Some(FilePromptKind::ImportGedcom | FilePromptKind::ImportNewTree) => {
                dialogs::pick_gedcom_import_path()
            }
            Some(FilePromptKind::ExportGedcom) => dialogs::prompt_gedcom_export_path(),
            None => None,
        };
        if let Some(path) = picked {
            self.file_prompt.set_primary(path);
        }
    }

    fn browse_file_prompt_secondary(&mut self) {
        if self.file_prompt.kind() == Some(FilePromptKind::ImportNewTree)
            && let Some(path) = dialogs::prompt_new_tree_path()
        {
            self.file_prompt.set_secondary(path);
        }
    }

    fn create_new_tree_at(&mut self, path: PathBuf, frame: &mut Frame) {
        match app::create_tree(&path) {
            Ok(()) => {
                self.file_prompt.close();
                self.app.activate_tree(path.clone());
                self.note_recent(path, frame);
            }
            Err(error) => self.file_prompt.error = Some(error.to_string()),
        }
    }

    fn open_tree_prompt_at(&mut self, path: PathBuf, frame: &mut Frame) {
        if let Some(reason) = load_error(&path) {
            self.file_prompt.error = Some(format!("Cannot open {}: {reason}", path.display()));
            return;
        }
        self.file_prompt.close();
        self.open_tree_at(path, frame);
    }

    /// Opens the tree at `path`, dropping recent entries whose file no
    /// longer loads.
    pub(super) fn open_tree_at(&mut self, path: PathBuf, frame: &mut Frame) {
        if let Some(reason) = load_error(&path) {
            self.app.set_status(UiStatus::Error(format!(
                "Cannot open {}: {reason}",
                path.display()
            )));
            self.recent.retain(|entry| *entry != path);
            self.save_recent(frame);
            return;
        }
        self.app.activate_tree(path.clone());
        self.note_recent(path, frame);
    }

    pub(super) fn note_recent(&mut self, path: PathBuf, frame: &mut Frame) {
        welcome::push_recent(&mut self.recent, path, welcome::RECENT_CAP);
        self.save_recent(frame);
    }

    pub(super) fn save_recent(&mut self, frame: &mut Frame) {
        if let Some(storage) = frame.storage_mut() {
            eframe::set_value(storage, RECENT_TREES_KEY, &self.recent);
        }
    }

    /// Renders the Watch List tab and applies the grid's events.
    pub(super) fn watch_list(&mut self, ui: &mut Ui) {
        let events = watchlist::show(
            ui,
            &mut self.watch,
            &self.rows,
            self.app.selected_person_id(),
            &self.config.people_columns,
            self.tree_settings.root_person_id.as_deref(),
        );
        for event in events {
            self.apply_watch_event(event);
        }
    }

    pub(super) fn apply_watch_event(&mut self, event: WatchEvent) {
        match event {
            WatchEvent::Select(person_id) => self.app.set_selected_person(Some(person_id)),
            WatchEvent::Merge(person_id) => self.open_merge_dialog(Some(person_id)),
            WatchEvent::Edit(person_id) => {
                self.app.set_selected_person(Some(person_id.clone()));
                self.open_person_editor(&person_id);
            }
            WatchEvent::AddPerson => self.add_person(),
            WatchEvent::Delete(person_id) => self.delete_person(&person_id),
            WatchEvent::ColumnsChanged(columns) => {
                self.config.people_columns = columns;
                if let Err(error) = self.config.save() {
                    self.app.set_status(UiStatus::Error(error));
                }
            }
            WatchEvent::SetRoot(person_id) => self.set_root_person(Some(&person_id)),
            WatchEvent::ClearRoot => self.set_root_person(None),
            WatchEvent::OpenAdvancedSearch => {
                self.advanced_search.open_with(self.watch.advanced.as_ref());
            }
            WatchEvent::ClearAdvancedSearch => {
                self.watch.advanced = None;
                self.watch.mark_dirty();
            }
        }
    }

    pub(super) fn show_advanced_search_window(&mut self, ctx: &egui::Context) {
        if !self.advanced_search.open {
            return;
        }
        match advanced_search_ui::show(ctx, &mut self.advanced_search, &self.config.saved_searches)
        {
            Some(AdvancedSearchEvent::Apply(criteria)) => {
                self.watch.advanced = Some(*criteria);
                self.watch.mark_dirty();
                self.advanced_search.open = false;
            }
            Some(AdvancedSearchEvent::Clear) => {
                self.watch.advanced = None;
                self.watch.mark_dirty();
            }
            Some(AdvancedSearchEvent::Save(saved)) => {
                let name = saved.name.clone();
                self.config.upsert_saved_search(*saved);
                self.advanced_search.selected_saved = Some(name.clone());
                match self.config.save() {
                    Ok(()) => self.app.set_status(UiStatus::success_args(
                        "status.search_saved",
                        &[("name", name)],
                    )),
                    Err(error) => self.app.set_status(UiStatus::Error(error)),
                }
            }
            Some(AdvancedSearchEvent::Delete(name)) => self.delete_saved_search(&name),
            None => {}
        }
    }

    fn delete_saved_search(&mut self, name: &str) {
        if !self.config.remove_saved_search(name) {
            return;
        }
        if self
            .advanced_search
            .selected_saved
            .as_deref()
            .is_some_and(|selected| selected.to_lowercase() == name.to_lowercase())
        {
            self.advanced_search.selected_saved = None;
            self.advanced_search.save_name.clear();
        }
        match self.config.save() {
            Ok(()) => self.app.set_status(UiStatus::success_args(
                "status.search_deleted",
                &[("name", name.to_string())],
            )),
            Err(error) => self.app.set_status(UiStatus::Error(error)),
        }
    }

    pub(super) fn show_soundex(&mut self, ctx: &egui::Context) {
        soundex::show(ctx, &mut self.soundex);
    }

    pub(super) fn show_date_calculator(&mut self, ctx: &egui::Context) {
        date_calculator::show(ctx, &mut self.date_calculator);
    }

    pub(super) fn show_find_window(&mut self, ctx: &egui::Context) {
        if !self.find.open {
            return;
        }
        match find_ui::show(ctx, &mut self.find) {
            Some(FindEvent::Search) => self.run_find(),
            Some(FindEvent::Open(target)) => {
                self.find.open = false;
                self.open_find_target(target);
            }
            None => {}
        }
    }

    pub(super) fn show_search_replace_window(&mut self, ctx: &egui::Context) {
        if !self.search_replace.open {
            return;
        }
        match search_replace_ui::show(ctx, &mut self.search_replace) {
            Some(SearchReplaceEvent::Preview(request)) => {
                match self
                    .app
                    .preview_search_replace(&request, self.tree_settings.surname_first)
                {
                    Ok(plan) => self.search_replace.set_plan(plan),
                    Err(error) => self.search_replace.error = Some(error),
                }
            }
            Some(SearchReplaceEvent::Apply(keys)) => {
                let selection = ReplaceSelection { keys };
                match self
                    .app
                    .apply_search_replace(&self.search_replace.plan, &selection)
                {
                    Ok(_) => {
                        let editor_id = self
                            .person_editor
                            .as_ref()
                            .map(|editor| editor.person_id.clone());
                        self.search_replace =
                            crate::gui::search_replace::SearchReplaceState::default();
                        self.inspected = None;
                        self.associations.clear();
                        self.associations_owner = None;
                        self.association_view.loaded = false;
                        self.places.loaded = false;
                        self.names = crate::gui::names::NamesState::default();
                        self.media = crate::gui::media::MediaState::default();
                        self.media_attach = None;
                        self.notes = crate::gui::notes::NotesState::default();
                        self.watch.mark_dirty();
                        self.apply_pending_changes();
                        if let Some(id) = editor_id {
                            self.person_editor = self.build_person_editor(&id);
                        }
                    }
                    Err(error) => self.search_replace.error = Some(error),
                }
            }
            None => {}
        }
    }

    fn run_find(&mut self) {
        let query = self.find.query.trim().to_string();
        if query.is_empty() {
            self.find.submitted_query.clear();
            self.find.results = FindResults::default();
            self.find.searched = false;
            self.find.error = None;
            return;
        }
        match self
            .app
            .find_everywhere(&query, self.tree_settings.surname_first)
        {
            Ok(results) => {
                self.find.submitted_query = query;
                self.find.results = results;
                self.find.searched = true;
                self.find.error = None;
            }
            Err(error) => self.find.error = Some(error),
        }
    }

    fn open_find_target(&mut self, target: FindTarget) {
        match target {
            FindTarget::Person(id) => self.focus_person(&id),
            FindTarget::Family(id) => self.open_couple_family(&id),
            FindTarget::Place(id) => {
                self.tab = tabs::AppTab::Places;
                self.load_place_draft(&id);
            }
            FindTarget::Source(id) => {
                self.tab = tabs::AppTab::Sources;
                self.load_source_draft(&id);
            }
            FindTarget::Repository(id) => {
                self.tab = tabs::AppTab::Repositories;
                self.load_repository_draft(&id);
            }
            FindTarget::Task(id) => {
                self.tab = tabs::AppTab::Research;
                self.research.tab = research_ui::ResearchTab::Tasks;
                self.load_task_draft(&id);
            }
            FindTarget::Group(id) => {
                self.tab = tabs::AppTab::Research;
                self.research.tab = research_ui::ResearchTab::Groups;
                self.load_group_draft(&id);
            }
            FindTarget::Media(id) => {
                self.tab = tabs::AppTab::Media;
                self.load_media_draft(&id);
            }
            FindTarget::FactType(key) => {
                self.tab = tabs::AppTab::FactTypes;
                self.load_fact_type_draft(&key);
            }
        }
    }

    pub(super) fn couples_tab(&mut self, ui: &mut Ui) {
        let events = couples_ui::show(ui, &mut self.couples, &self.couple_rows);
        for event in events {
            match event {
                CouplesEvent::SelectPerson(id) => self.app.set_selected_person(Some(id)),
                CouplesEvent::EditPerson(id) => {
                    self.app.set_selected_person(Some(id.clone()));
                    self.open_person_editor(&id);
                }
                CouplesEvent::OpenFamily(id) => self.open_couple_family(&id),
            }
        }
    }

    pub(super) fn open_couple_family(&mut self, family_id: &str) {
        let Some(family) = self
            .tree
            .families
            .iter()
            .find(|family| family.id == family_id)
        else {
            return;
        };
        let Some(root) = family.husband_id.clone().or_else(|| family.wife_id.clone()) else {
            return;
        };
        self.pedigree.mode = pedigree::GraphMode::Family;
        self.pedigree.family_root_id = Some(root);
        self.pedigree.family_id = Some(family_id.to_string());
        self.tab = tabs::AppTab::Graph;
        self.rebuild_scene_layout();
        self.pending_framing = true;
    }

    pub(super) fn associations_tab(&mut self, ui: &mut Ui) {
        if !self.association_view.loaded {
            match self
                .app
                .list_all_associations(self.tree_settings.surname_first)
            {
                Ok(rows) => {
                    self.association_rows = rows;
                    self.association_view.loaded = true;
                    self.association_view.mark_dirty();
                }
                Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
            }
        }
        let events =
            association_view_ui::show(ui, &mut self.association_view, &self.association_rows);
        for event in events {
            match event {
                AssociationViewEvent::SelectPerson(id) => {
                    self.app.set_selected_person(Some(id));
                }
                AssociationViewEvent::EditPerson(id) => {
                    self.app.set_selected_person(Some(id.clone()));
                    self.open_person_editor(&id);
                }
                AssociationViewEvent::EditAssociation(id) => {
                    if let Some(row) = self.association_rows.iter().find(|row| row.id == id) {
                        self.pending_association = Some(associations_dialog::AssociationForm {
                            id: Some(row.id.clone()),
                            person_id: row.person_id.clone(),
                            editing_label: Some(row.associate_name.clone()),
                            search: String::new(),
                            selected: Some(row.associate_id.clone()),
                            relationship: row.relationship.clone(),
                            error: None,
                        });
                    }
                }
                AssociationViewEvent::Delete(id) => match self.app.delete_association(&id) {
                    Ok(()) => {
                        self.association_view.loaded = false;
                        self.associations_owner = None;
                        self.sync_associations();
                    }
                    Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
                },
            }
        }
    }

    pub(super) fn sources_tab(&mut self, ui: &mut Ui) {
        if !self.sources.loaded {
            self.reload_sources();
        }
        if let Some(event) = sources::show(ui, &mut self.sources) {
            self.apply_sources_event(event);
        }
    }

    pub(super) fn apply_sources_event(&mut self, event: SourcesEvent) {
        match event {
            SourcesEvent::New => self.new_source(),
            SourcesEvent::Select(id) => self.load_source_draft(&id),
            SourcesEvent::Save(draft) => match self.app.save_source(&draft) {
                Ok(id) => {
                    self.sources.selected = Some(id);
                    self.sources.error = None;
                    self.citations.loaded = false;
                    self.repositories.loaded = false;
                    self.reload_sources();
                }
                Err(message) => self.sources.error = Some(message),
            },
            SourcesEvent::Media { source_id, title } => {
                self.open_media(MediaOwner::Source(source_id), title);
            }
            SourcesEvent::Tasks { source_id, title } => {
                self.open_tasks(TaskOwner::Source(source_id), title);
            }
            SourcesEvent::Delete(id) => match self.app.delete_source(&id) {
                Ok(()) => {
                    self.research.tasks.loaded = false;
                    self.sources.selected = None;
                    self.sources.draft = SourceDraft::default();
                    self.sources.merge_open = false;
                    self.sources.merge_target = None;
                    self.citations.loaded = false;
                    self.repositories.loaded = false;
                    self.reload_sources();
                }
                Err(message) => self.sources.error = Some(message),
            },
            SourcesEvent::Merge {
                source_id,
                target_id,
            } => match self.app.merge_sources(&source_id, &target_id) {
                Ok(_) => {
                    self.sources.selected = Some(target_id);
                    self.sources.merge_open = false;
                    self.sources.merge_target = None;
                    self.citations.loaded = false;
                    self.repositories.loaded = false;
                    self.reload_sources();
                }
                Err(message) => self.sources.error = Some(message),
            },
        }
    }

    pub(super) fn places_tab(&mut self, ui: &mut Ui) {
        if !self.places.loaded {
            self.reload_places();
        }
        if let Some(event) = places::show(ui, &mut self.places, self.config.reverse_place_names) {
            self.apply_places_event(event);
        }
    }

    pub(super) fn map_tab(&mut self, ui: &mut Ui) {
        if !self.map.loaded {
            self.reload_map();
        }
        if let Some(event) = map_ui::show(ui, &mut self.map, self.config.allow_online_map_tiles) {
            match event {
                map_ui::MapEvent::SelectPlace(id) => self.open_place_from_map(id),
                map_ui::MapEvent::SelectGroup(id) => self.select_map_group(id),
                map_ui::MapEvent::OpenSettings => self.show_settings = true,
                map_ui::MapEvent::OpenGeocode => self.open_geocode(),
            }
        }
    }

    pub(super) fn reload_map(&mut self) {
        self.map.error = None;
        let places = match self.app.list_places() {
            Ok(places) => places,
            Err(message) => {
                self.map.error = Some(message);
                self.map.loaded = true;
                return;
            }
        };
        let groups = match self.app.list_groups() {
            Ok(mut groups) => {
                for group in &mut groups {
                    if let Some(rule) = &group.rule {
                        group.member_count =
                            crate::gui::groups::rule_members(&self.rows, rule).len() as i64;
                    }
                }
                groups
            }
            Err(message) => {
                self.map.error = Some(message);
                Vec::new()
            }
        };
        let active = self.map.active_group.clone();
        self.map.set_data(places, groups);
        if let Some(id) = active {
            self.select_map_group(Some(id));
        }
    }

    pub(super) fn select_map_group(&mut self, id: Option<String>) {
        self.map.active_group = id.clone();
        let Some(id) = id else {
            self.map.visible_ids = None;
            self.map.needs_fit = true;
            return;
        };
        let Some(group) = self.map.groups.iter().find(|group| group.id == id).cloned() else {
            self.map.active_group = None;
            self.map.visible_ids = None;
            self.map.needs_fit = true;
            return;
        };
        let person_ids: Vec<String> = match &group.rule {
            Some(rule) => crate::gui::groups::rule_members(&self.rows, rule)
                .into_iter()
                .map(|member| member.person_id)
                .collect(),
            None => match self
                .app
                .list_group_members(&group.id, self.tree_settings.surname_first)
            {
                Ok(members) => members.into_iter().map(|member| member.person_id).collect(),
                Err(message) => {
                    self.map.active_group = None;
                    self.map.visible_ids = None;
                    self.map.needs_fit = true;
                    self.map.error = Some(message);
                    return;
                }
            },
        };
        match self.app.place_ids_for_people(&person_ids) {
            Ok(ids) => {
                self.map.visible_ids = Some(ids);
                self.map.needs_fit = true;
                self.map.error = None;
            }
            Err(message) => {
                self.map.active_group = None;
                self.map.visible_ids = None;
                self.map.needs_fit = true;
                self.map.error = Some(message);
            }
        }
    }

    pub(super) fn open_place_from_map(&mut self, id: String) {
        self.places.loaded = false;
        self.places.selected = Some(id);
        self.tab = tabs::AppTab::Places;
        self.reload_places();
    }

    pub(super) fn apply_places_event(&mut self, event: PlacesEvent) {
        match event {
            PlacesEvent::New => {
                self.places.selected = None;
                self.places.draft = places::PlaceEdit::default();
                self.places.usage.clear();
                self.places.editing = true;
                self.places.error = None;
            }
            PlacesEvent::Select(id) => self.load_place_draft(&id),
            PlacesEvent::Save(draft) => match self.app.save_place(&draft) {
                Ok(id) => {
                    self.places.selected = Some(id);
                    self.places.editing = true;
                    self.places.error = None;
                    self.reload_places();
                    self.reload_scene_quiet();
                    self.inspected = None;
                }
                Err(message) => self.places.error = Some(message),
            },
            PlacesEvent::Delete(id) => match self.app.delete_place(&id) {
                Ok(()) => {
                    self.research.tasks.loaded = false;
                    self.places.selected = None;
                    self.places.draft = places::PlaceEdit::default();
                    self.places.usage.clear();
                    self.places.editing = false;
                    self.places.error = None;
                    self.reload_places();
                    self.reload_scene_quiet();
                    self.inspected = None;
                }
                Err(message) => self.places.error = Some(message),
            },
            PlacesEvent::SelectPerson(id) => {
                self.app.set_selected_person(Some(id));
            }
            PlacesEvent::EditEvent(id) => self.open_event_editor(&id),
            PlacesEvent::PlaceClean => self.open_place_clean(),
            PlacesEvent::Geocode => self.open_geocode(),
            PlacesEvent::Gazetteer => self.open_gazetteer(),
            PlacesEvent::Notes { place_id, title } => {
                self.open_notes(NoteOwner::Place(place_id), title);
            }
            PlacesEvent::Media { place_id, title } => {
                self.open_media(MediaOwner::Place(place_id), title);
            }
            PlacesEvent::Tasks { place_id, title } => {
                self.open_tasks(TaskOwner::Place(place_id), title);
            }
        }
    }

    pub(super) fn reload_places(&mut self) {
        match self.app.list_places() {
            Ok(list) => {
                self.places.places = list;
                self.places.loaded = true;
                self.places.error = None;
                if let Some(id) = self.places.selected.clone() {
                    self.load_place_draft(&id);
                }
            }
            Err(message) => {
                self.places.error = Some(message);
                self.places.loaded = true;
            }
        }
    }

    pub(super) fn load_place_draft(&mut self, id: &str) {
        match (
            self.app.load_place(id),
            self.app.place_usage(id, self.tree_settings.surname_first),
        ) {
            (Ok(Some(record)), Ok(usage)) => {
                self.places.selected = Some(id.to_string());
                self.places.draft = places::draft_from_record(&record);
                self.places.usage = usage;
                self.places.editing = true;
                self.places.error = None;
            }
            (Ok(None), _) => {
                self.places.selected = None;
                self.places.draft = places::PlaceEdit::default();
                self.places.usage.clear();
                self.places.editing = false;
            }
            (Err(message), _) | (_, Err(message)) => self.places.error = Some(message),
        }
    }

    fn open_event_editor(&mut self, event_id: &str) {
        match self.app.load_event(event_id) {
            Ok(Some(record)) => {
                self.event_editor = Some(event_editor::EventEditor::from_record(record));
                self.places.error = None;
            }
            Ok(None) => {
                self.places.error = Some(format!("Event {event_id} no longer exists"));
            }
            Err(message) => self.places.error = Some(message),
        }
    }

    pub(super) fn show_event_editor(&mut self, ctx: &egui::Context) {
        let Some(mut editor) = self.event_editor.take() else {
            return;
        };
        match event_editor::show(ctx, &mut editor) {
            None => self.event_editor = Some(editor),
            Some(outcome) => self.apply_event_editor_outcome(editor, outcome),
        }
    }

    pub(super) fn apply_event_editor_outcome(
        &mut self,
        mut editor: event_editor::EventEditor,
        outcome: EventEditorOutcome,
    ) {
        let EventEditorOutcome::Save(draft) = outcome else {
            return;
        };
        match self.app.save_event(&draft) {
            Ok(()) => {
                let person_id = editor.person_id.clone();
                self.reload_places();
                self.reload_scene_quiet();
                self.inspected = None;
                self.refresh_person_editor_after_event(person_id.as_deref());
            }
            Err(message) => {
                editor.error = Some(message);
                self.event_editor = Some(editor);
            }
        }
    }

    /// Rebuilds a clean person editor when its vital dates changed elsewhere.
    fn refresh_person_editor_after_event(&mut self, person_id: Option<&str>) {
        let Some(person_id) = person_id else {
            return;
        };
        let should_refresh = self
            .person_editor
            .as_ref()
            .is_some_and(|editor| editor.person_id == person_id && !editor.is_dirty());
        if should_refresh {
            self.person_editor = self.build_person_editor(person_id);
        }
    }

    pub(super) fn research_tab(&mut self, ui: &mut Ui) {
        if !self.research.tasks.loaded {
            self.reload_tasks();
        }
        if !self.research.groups.loaded {
            self.reload_groups();
        }
        if !self.research.labels.loaded {
            self.reload_labels();
        }
        if !self.research.problems.loaded {
            self.reload_problems();
        }
        if let Some(event) = research_ui::show(
            ui,
            &mut self.research,
            &self.tree.people,
            self.tree_settings.surname_first,
            &self.rows,
        ) {
            self.apply_research_event(event);
        }
    }

    pub(super) fn reload_tasks(&mut self) {
        match (self.app.list_tasks(), self.app.list_task_folders()) {
            (Ok(tasks), Ok(folders)) => {
                self.research.tasks.tasks = tasks;
                self.research.tasks.folders = folders;
                self.research.tasks.loaded = true;
                self.research.tasks.error = None;
                if let Some(id) = self.research.tasks.selected.clone() {
                    self.load_task_draft(&id);
                }
            }
            (Err(message), _) | (_, Err(message)) => {
                self.research.tasks.error = Some(message);
                self.research.tasks.loaded = true;
            }
        }
    }

    pub(super) fn load_task_draft(&mut self, id: &str) {
        match (
            self.app.load_task(id),
            self.app
                .list_task_links(id, self.tree_settings.surname_first),
        ) {
            (Ok(Some(record)), Ok(links)) => {
                self.research.tasks.selected = Some(id.to_string());
                self.research.tasks.draft = task_ui::TaskEdit::from_record(&record);
                self.research.tasks.links = links;
                self.research.tasks.editing = true;
                self.research.tasks.error = None;
            }
            (Ok(None), _) => {
                self.research.tasks.selected = None;
                self.research.tasks.draft = task_ui::TaskEdit::default();
                self.research.tasks.links.clear();
                self.research.tasks.editing = false;
            }
            (Err(message), _) | (_, Err(message)) => {
                self.research.tasks.error = Some(message);
            }
        }
    }

    pub(super) fn reload_groups(&mut self) {
        self.map.loaded = false;
        match self.app.list_groups() {
            Ok(mut groups) => {
                for group in &mut groups {
                    if let Some(rule) = &group.rule {
                        group.member_count =
                            crate::gui::groups::rule_members(&self.rows, rule).len() as i64;
                    }
                }
                self.research.groups.groups = groups;
                self.research.groups.loaded = true;
                self.research.groups.error = None;
                if let Some(id) = self.research.groups.selected.clone() {
                    self.load_group_draft(&id);
                }
            }
            Err(message) => {
                self.research.groups.error = Some(message);
                self.research.groups.loaded = true;
            }
        }
    }

    pub(super) fn load_group_draft(&mut self, id: &str) {
        match self.app.load_group(id) {
            Ok(Some(record)) => {
                let members = self
                    .app
                    .list_group_members(id, self.tree_settings.surname_first)
                    .unwrap_or_default();
                let rule_members = record
                    .rule
                    .as_ref()
                    .map(|rule| crate::gui::groups::rule_members(&self.rows, rule))
                    .unwrap_or_default();
                self.research.groups.selected = Some(id.to_string());
                self.research.groups.draft = task_ui_group_edit(&record);
                self.research.groups.rule_signature = record.rule.clone();
                self.research.groups.rule_members = rule_members;
                self.research.groups.members = members;
                self.research.groups.editing = true;
                self.research.groups.error = None;
            }
            Ok(None) => {
                self.research.groups.selected = None;
                self.research.groups.draft = Default::default();
                self.research.groups.rule_signature = None;
                self.research.groups.rule_members.clear();
                self.research.groups.members.clear();
                self.research.groups.editing = false;
            }
            Err(message) => {
                self.research.groups.error = Some(message);
            }
        }
    }

    fn print_group_roster(&mut self) {
        let Some(path) = self.app.active_db() else {
            self.app
                .set_status(UiStatus::Error("No tree is open".to_string()));
            return;
        };
        if self.research.groups.selected.is_none() {
            return;
        }
        let rule = if self.research.groups.draft.rule_mode {
            match self.research.groups.draft.rule.criteria() {
                Some(criteria) if !criteria.is_empty() => Some(criteria),
                _ => {
                    self.app.set_status(UiStatus::Error(
                        "Fix the group rule before printing".to_string(),
                    ));
                    return;
                }
            }
        } else {
            None
        };
        let members = match &rule {
            Some(criteria) => crate::gui::groups::rule_members(&self.rows, criteria),
            None => self.research.groups.members.clone(),
        };
        let members = members
            .into_iter()
            .map(|member| {
                let row = self.rows.iter().find(|row| row.id == member.person_id);
                crate::report::group_roster::GroupRosterMember {
                    name: member.name,
                    birth: row.and_then(|row| row.birth.clone()).unwrap_or_default(),
                    death: row.and_then(|row| row.death.clone()).unwrap_or_default(),
                    birth_place: row
                        .and_then(|row| row.birth_place.clone())
                        .unwrap_or_default(),
                    death_place: row
                        .and_then(|row| row.death_place.clone())
                        .unwrap_or_default(),
                }
            })
            .collect();
        let report = crate::report::group_roster::GroupRosterReport {
            tree_name: Path::new(path)
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("family_tree")
                .to_string(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            group_name: self.research.groups.draft.name.clone(),
            description: self.research.groups.draft.description.clone(),
            rule,
            members,
        };
        self.app.begin_group_roster_export(report);
    }

    pub(super) fn apply_research_event(&mut self, event: ResearchEvent) {
        match event {
            ResearchEvent::Task(event) => self.apply_task_event(event),
            ResearchEvent::Group(event) => self.apply_group_event(event),
            ResearchEvent::Label(event) => self.apply_label_event(event),
            ResearchEvent::Problem(event) => self.apply_problem_event(event),
        }
    }

    pub(super) fn reload_problems(&mut self) {
        match self.app.list_problem_dismissals() {
            Ok(dismissed) => {
                let alerts =
                    crate::model::problems::detect(&self.tree, &self.dates, &self.marriages);
                self.research.problems.alerts = alerts;
                self.research.problems.dismissed = dismissed;
                self.research.problems.error = None;
                self.research.problems.loaded = true;
            }
            Err(message) => {
                self.research.problems.error = Some(message);
                self.research.problems.loaded = true;
            }
        }
    }

    fn apply_problem_event(&mut self, event: ProblemsEvent) {
        match event {
            ProblemsEvent::SelectPerson(person_id) => {
                self.app.set_selected_person(Some(person_id));
            }
            ProblemsEvent::Dismiss(key) => match self.app.dismiss_problem(&key) {
                Ok(()) => {
                    self.research.problems.dismissed.insert(key);
                    self.research.problems.error = None;
                }
                Err(message) => self.research.problems.error = Some(message),
            },
            ProblemsEvent::Restore(key) => match self.app.restore_problem(&key) {
                Ok(()) => {
                    self.research.problems.dismissed.remove(&key);
                    self.research.problems.error = None;
                }
                Err(message) => self.research.problems.error = Some(message),
            },
            ProblemsEvent::ResetDismissals => match self.app.clear_problem_dismissals() {
                Ok(()) => {
                    self.research.problems.dismissed.clear();
                    self.research.problems.error = None;
                }
                Err(message) => self.research.problems.error = Some(message),
            },
        }
    }

    fn print_research_log(&mut self) {
        let Some(path) = self.app.active_db() else {
            self.app
                .set_status(UiStatus::Error("No tree is open".to_string()));
            return;
        };
        let tasks: Vec<_> = task_ui::filtered_tasks(&self.research.tasks)
            .into_iter()
            .cloned()
            .collect();
        if tasks.is_empty() {
            self.app.set_status(UiStatus::Error(
                "No tasks match the current filters".to_string(),
            ));
            return;
        }
        let tree_name = Path::new(path)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("family_tree")
            .to_string();
        let status_filter = match self.research.tasks.status_filter {
            task_ui::TaskFilter::All => crate::i18n::tr("research_report.filter_all").to_string(),
            task_ui::TaskFilter::Open => crate::i18n::tr("research_report.filter_open").to_string(),
            task_ui::TaskFilter::Done => crate::i18n::tr("research_report.filter_done").to_string(),
        };
        let report = ResearchLogReport {
            tree_name,
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            text_filter: self.research.tasks.filter.clone(),
            status_filter,
            folder_filter: self.research.tasks.folder_filter.clone(),
            tasks,
        };
        self.app.begin_research_log_export(report);
    }

    fn apply_task_event(&mut self, event: TaskEvent) {
        match event {
            TaskEvent::New => {
                self.research.tasks.selected = None;
                self.research.tasks.draft = task_ui::TaskEdit::default();
                self.research.tasks.links.clear();
                self.research.tasks.editing = true;
                self.research.tasks.error = None;
            }
            TaskEvent::Select(id) => self.load_task_draft(&id),
            TaskEvent::Save(draft) => match self.app.save_task(&draft) {
                Ok(id) => {
                    self.research.tasks.selected = Some(id);
                    self.research.tasks.loaded = false;
                    self.reload_tasks();
                }
                Err(message) => self.research.tasks.error = Some(message),
            },
            TaskEvent::Delete(id) => match self.app.delete_task(&id) {
                Ok(()) => {
                    self.research.tasks.selected = None;
                    self.research.tasks.draft = task_ui::TaskEdit::default();
                    self.research.tasks.links.clear();
                    self.research.tasks.editing = false;
                    self.research.tasks.loaded = false;
                    self.reload_tasks();
                }
                Err(message) => self.research.tasks.error = Some(message),
            },
            TaskEvent::Print => self.print_research_log(),
            TaskEvent::Detach {
                owner_type,
                owner_id,
            } => {
                let Some(owner) = task_owner(&owner_type, &owner_id) else {
                    return;
                };
                let Some(task_id) = self.research.tasks.selected.clone() else {
                    return;
                };
                match self.app.detach_task(&task_id, &owner) {
                    Ok(()) => {
                        self.research.tasks.loaded = false;
                        self.load_task_draft(&task_id);
                    }
                    Err(message) => self.research.tasks.error = Some(message),
                }
            }
        }
    }

    pub(super) fn reload_bookmarks(&mut self) {
        match self.app.list_bookmarks(self.tree_settings.surname_first) {
            Ok(bookmarks) => self.bookmarks = bookmarks,
            Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
        }
    }

    pub(super) fn selected_is_bookmarked(&self) -> bool {
        self.app.selected_person_id().is_some_and(|id| {
            self.bookmarks
                .iter()
                .any(|bookmark| bookmark.person_id == id)
        })
    }

    pub(super) fn toggle_selected_bookmark(&mut self) {
        let Some(person_id) = self.app.selected_person_id().map(str::to_string) else {
            return;
        };
        self.toggle_bookmark(&person_id);
    }

    fn toggle_bookmark(&mut self, person_id: &str) {
        match self.app.toggle_bookmark(person_id) {
            Ok(_) => {
                self.reload_bookmarks();
                self.refresh_editor_bookmark(person_id);
            }
            Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
        }
    }

    fn refresh_editor_bookmark(&mut self, person_id: &str) {
        let bookmarked = self
            .bookmarks
            .iter()
            .any(|bookmark| bookmark.person_id == person_id);
        if let Some(editor) = &mut self.person_editor
            && editor.person_id == person_id
        {
            editor.bookmarked = bookmarked;
        }
    }

    pub(super) fn remove_bookmark(&mut self, person_id: &str) {
        match self.app.remove_bookmark(person_id) {
            Ok(()) => {
                self.reload_bookmarks();
                self.refresh_editor_bookmark(person_id);
            }
            Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
        }
    }

    pub(super) fn navigate_back(&mut self) {
        if let Some(person_id) = self.history.back().map(str::to_string) {
            self.pending_history_nav = Some(person_id.clone());
            self.focus_person(&person_id);
        }
    }

    pub(super) fn navigate_forward(&mut self) {
        if let Some(person_id) = self.history.forward().map(str::to_string) {
            self.pending_history_nav = Some(person_id.clone());
            self.focus_person(&person_id);
        }
    }

    pub(super) fn track_history(&mut self) {
        let current = self.app.selected_person_id().map(str::to_string);
        if let Some(pending) = self.pending_history_nav.take()
            && current.as_deref() == Some(pending.as_str())
        {
            return;
        }
        if let Some(person_id) = current {
            self.history.record(person_id);
        }
    }

    pub(super) fn reload_labels(&mut self) {
        match self.app.list_labels() {
            Ok(labels) => {
                self.research.labels.labels = labels;
                self.research.labels.loaded = true;
                self.research.labels.error = None;
                if let Some(id) = self.research.labels.selected.clone() {
                    self.load_label_draft(&id);
                }
            }
            Err(message) => {
                self.research.labels.error = Some(message);
                self.research.labels.loaded = true;
            }
        }
    }

    pub(super) fn load_label_draft(&mut self, id: &str) {
        match self.app.load_label(id) {
            Ok(Some(record)) => {
                let members = self
                    .app
                    .list_label_members(id, self.tree_settings.surname_first)
                    .unwrap_or_default();
                self.research.labels.selected = Some(id.to_string());
                self.research.labels.draft = label_ui::LabelEdit::from_record(&record);
                self.research.labels.members = members;
                self.research.labels.editing = true;
                self.research.labels.error = None;
            }
            Ok(None) => {
                self.research.labels.selected = None;
                self.research.labels.draft = label_ui::LabelEdit::default();
                self.research.labels.members.clear();
                self.research.labels.editing = false;
            }
            Err(message) => self.research.labels.error = Some(message),
        }
    }

    pub(super) fn refresh_person_badges(&mut self) {
        use crate::model::person_badge::BadgeKind;
        let mut map: std::collections::HashMap<
            String,
            Vec<crate::model::person_badge::PersonBadge>,
        > = std::collections::HashMap::new();
        if let Ok(groups) = self.app.list_groups() {
            for group in &groups {
                let members = match &group.rule {
                    Some(rule) => crate::gui::groups::rule_members(&self.rows, rule),
                    None => self
                        .app
                        .list_group_members(&group.id, self.tree_settings.surname_first)
                        .unwrap_or_default(),
                };
                for member in members {
                    map.entry(member.person_id).or_default().push(
                        crate::model::person_badge::PersonBadge {
                            name: group.name.clone(),
                            color: group.color,
                            kind: BadgeKind::Group,
                        },
                    );
                }
            }
        }
        if let Ok(labels) = self.app.list_all_person_labels() {
            for entry in labels {
                map.entry(entry.person_id).or_default().push(
                    crate::model::person_badge::PersonBadge {
                        name: entry.label.name,
                        color: Some(entry.label.color),
                        kind: BadgeKind::Label,
                    },
                );
            }
        }
        for badges in map.values_mut() {
            badges.sort_by_key(crate::model::person_badge::PersonBadge::sort_key);
            let mut seen = std::collections::HashSet::new();
            badges.retain(|badge| seen.insert(badge.name.to_lowercase()));
        }
        for row in &mut self.rows {
            row.badges = map.get(&row.id).cloned().unwrap_or_default();
        }
        self.person_badges = map;
    }

    fn person_group_summaries(&self, person_id: &str) -> Vec<GroupSummary> {
        let mut groups = self
            .app
            .list_groups_for_person(person_id)
            .unwrap_or_default();
        if let Some(row) = self.rows.iter().find(|row| row.id == person_id)
            && let Ok(all_groups) = self.app.list_groups()
        {
            let document = row.search_document();
            for group in all_groups {
                if let Some(rule) = &group.rule
                    && document.matches(rule)
                    && !groups.iter().any(|existing| existing.id == group.id)
                {
                    groups.push(group);
                }
            }
        }
        groups
    }

    fn refresh_editor_memberships(&mut self) {
        let Some(person_id) = self
            .person_editor
            .as_ref()
            .map(|editor| editor.person_id.clone())
        else {
            return;
        };
        let groups = self.person_group_summaries(&person_id);
        let labels = self
            .app
            .list_labels_for_person(&person_id)
            .unwrap_or_default();
        if let Some(editor) = &mut self.person_editor {
            editor.groups = groups;
            editor.labels = labels;
        }
    }

    fn apply_label_event(&mut self, event: LabelEvent) {
        match event {
            LabelEvent::New => {
                self.research.labels.selected = None;
                self.research.labels.draft = label_ui::LabelEdit::default();
                self.research.labels.members.clear();
                self.research.labels.editing = true;
                self.research.labels.error = None;
            }
            LabelEvent::Select(id) => self.load_label_draft(&id),
            LabelEvent::Save(draft) => match self.app.save_label(&draft) {
                Ok(id) => {
                    self.research.labels.selected = Some(id);
                    self.research.labels.loaded = false;
                    self.reload_labels();
                    self.refresh_person_badges();
                    self.refresh_editor_memberships();
                }
                Err(message) => self.research.labels.error = Some(message),
            },
            LabelEvent::Delete(id) => match self.app.delete_label(&id) {
                Ok(()) => {
                    self.research.labels.selected = None;
                    self.research.labels.draft = label_ui::LabelEdit::default();
                    self.research.labels.members.clear();
                    self.research.labels.editing = false;
                    self.research.labels.loaded = false;
                    self.reload_labels();
                    self.refresh_person_badges();
                    self.refresh_editor_memberships();
                }
                Err(message) => self.research.labels.error = Some(message),
            },
            LabelEvent::AddMember(person_id) => {
                let Some(label_id) = self.research.labels.selected.clone() else {
                    return;
                };
                match self.app.add_label_member(&label_id, &person_id) {
                    Ok(()) => {
                        self.research.labels.loaded = false;
                        self.load_label_draft(&label_id);
                        self.refresh_person_badges();
                        self.refresh_editor_memberships();
                    }
                    Err(message) => self.research.labels.error = Some(message),
                }
            }
            LabelEvent::RemoveMember(person_id) => {
                let Some(label_id) = self.research.labels.selected.clone() else {
                    return;
                };
                match self.app.remove_label_member(&label_id, &person_id) {
                    Ok(()) => {
                        self.research.labels.loaded = false;
                        self.load_label_draft(&label_id);
                        self.refresh_person_badges();
                        self.refresh_editor_memberships();
                    }
                    Err(message) => self.research.labels.error = Some(message),
                }
            }
        }
    }

    fn apply_group_event(&mut self, event: crate::gui::groups::GroupEvent) {
        use crate::gui::groups::GroupEvent;
        match event {
            GroupEvent::New => {
                self.research.groups.selected = None;
                self.research.groups.draft = Default::default();
                self.research.groups.members.clear();
                self.research.groups.rule_members.clear();
                self.research.groups.rule_signature = None;
                self.research.groups.editing = true;
                self.research.groups.error = None;
            }
            GroupEvent::Select(id) => self.load_group_draft(&id),
            GroupEvent::Save(draft) => match self.app.save_group(&draft) {
                Ok(id) => {
                    self.research.groups.selected = Some(id);
                    self.research.groups.loaded = false;
                    self.reload_groups();
                    self.refresh_person_badges();
                    self.refresh_editor_memberships();
                }
                Err(message) => self.research.groups.error = Some(message),
            },
            GroupEvent::Delete(id) => match self.app.delete_group(&id) {
                Ok(()) => {
                    self.research.groups.selected = None;
                    self.research.groups.draft = Default::default();
                    self.research.groups.members.clear();
                    self.research.groups.rule_members.clear();
                    self.research.groups.rule_signature = None;
                    self.research.groups.editing = false;
                    self.research.groups.loaded = false;
                    self.reload_groups();
                    self.refresh_person_badges();
                    self.refresh_editor_memberships();
                }
                Err(message) => self.research.groups.error = Some(message),
            },
            GroupEvent::Print => self.print_group_roster(),
            GroupEvent::AddMember(person_id) => {
                let Some(group_id) = self.research.groups.selected.clone() else {
                    return;
                };
                match self.app.add_group_member(&group_id, &person_id) {
                    Ok(()) => {
                        self.research.groups.loaded = false;
                        self.load_group_draft(&group_id);
                        self.refresh_person_badges();
                        self.refresh_editor_memberships();
                    }
                    Err(message) => self.research.groups.error = Some(message),
                }
            }
            GroupEvent::RemoveMember(person_id) => {
                let Some(group_id) = self.research.groups.selected.clone() else {
                    return;
                };
                match self.app.remove_group_member(&group_id, &person_id) {
                    Ok(()) => {
                        self.research.groups.loaded = false;
                        self.load_group_draft(&group_id);
                        self.refresh_person_badges();
                        self.refresh_editor_memberships();
                    }
                    Err(message) => self.research.groups.error = Some(message),
                }
            }
        }
    }

    pub(super) fn open_tasks(&mut self, owner: TaskOwner, title: String) {
        let mut state = TaskAttachState::new(owner, title);
        self.load_task_attach(&mut state);
        self.task_attach = Some(state);
    }

    fn load_task_attach(&self, state: &mut TaskAttachState) {
        match (
            self.app.list_owner_tasks(&state.owner),
            self.app.list_tasks(),
        ) {
            (Ok(attached), Ok(all)) => {
                let attached_ids: std::collections::HashSet<&str> =
                    attached.iter().map(|task| task.id.as_str()).collect();
                state.choices = all
                    .into_iter()
                    .filter(|task| !attached_ids.contains(task.id.as_str()))
                    .collect();
                state.attached = attached;
                state.error = None;
            }
            (Err(message), _) | (_, Err(message)) => state.error = Some(message),
        }
    }

    pub(super) fn show_task_attach(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.task_attach.take() else {
            return;
        };
        match task_ui::show_attach(ctx, &mut state) {
            None => self.task_attach = Some(state),
            Some(TaskAttachOutcome::Close) => {}
            Some(TaskAttachOutcome::Attach(task_id)) => {
                match self.app.attach_task(&task_id, &state.owner) {
                    Ok(()) => {
                        self.research.tasks.loaded = false;
                        self.load_task_attach(&mut state);
                        self.task_attach = Some(state);
                    }
                    Err(message) => {
                        state.error = Some(message);
                        self.task_attach = Some(state);
                    }
                }
            }
            Some(TaskAttachOutcome::Detach(task_id)) => {
                match self.app.detach_task(&task_id, &state.owner) {
                    Ok(()) => {
                        self.research.tasks.loaded = false;
                        self.load_task_attach(&mut state);
                        self.task_attach = Some(state);
                    }
                    Err(message) => {
                        state.error = Some(message);
                        self.task_attach = Some(state);
                    }
                }
            }
        }
    }

    pub(super) fn media_tab(&mut self, ui: &mut Ui) {
        if !self.media.loaded {
            self.reload_media();
        }
        if !self.media.albums_loaded {
            self.reload_albums();
        }
        if let Some(event) = media_ui::show(
            ui,
            &mut self.media,
            &self.tree.people,
            self.tree_settings.surname_first,
            self.app.active_db().and_then(Path::parent),
        ) {
            self.apply_media_event(event);
        }
    }

    pub(super) fn reload_media(&mut self) {
        match self.app.list_media() {
            Ok(list) => {
                self.media.media = list;
                self.media.loaded = true;
                self.media.error = None;
                if let Some(id) = self.media.selected.clone() {
                    self.load_media_draft(&id);
                }
            }
            Err(message) => {
                self.media.error = Some(message);
                self.media.loaded = true;
            }
        }
    }

    pub(super) fn reload_albums(&mut self) {
        match self.app.list_albums(self.tree_settings.surname_first) {
            Ok(list) => {
                self.media.albums = list;
                self.media.albums_loaded = true;
                self.media.album_error = None;
                if self
                    .media
                    .selected_album
                    .as_ref()
                    .is_some_and(|id| !self.media.albums.iter().any(|album| &album.id == id))
                {
                    self.media.selected_album = None;
                    self.media.album_media.clear();
                }
            }
            Err(message) => {
                self.media.album_error = Some(message);
                self.media.albums_loaded = true;
            }
        }
    }

    fn reload_album_media(&mut self) {
        let Some(id) = self.media.selected_album.clone() else {
            self.media.album_media.clear();
            return;
        };
        match self.app.list_album_media(&id) {
            Ok(list) => {
                self.media.album_media = list;
                self.media.album_error = None;
            }
            Err(message) => self.media.album_error = Some(message),
        }
    }

    fn reload_media_albums(&mut self) {
        let Some(id) = self.media.selected.clone() else {
            self.media.media_albums.clear();
            return;
        };
        self.media.media_albums = self
            .app
            .albums_for_media(&id, self.tree_settings.surname_first)
            .unwrap_or_default();
    }

    pub(super) fn load_media_draft(&mut self, id: &str) {
        match (
            self.app.load_media(id),
            self.app
                .list_media_links(id, self.tree_settings.surname_first),
        ) {
            (Ok(Some(record)), Ok(links)) => {
                self.media.selected = Some(id.to_string());
                self.media.draft = media_ui::MediaEdit::from_record(&record);
                self.media.links = links;
                self.media.media_albums = self
                    .app
                    .albums_for_media(id, self.tree_settings.surname_first)
                    .unwrap_or_default();
                self.media.editing = true;
                self.media.error = None;
            }
            (Ok(None), _) => {
                self.media.selected = None;
                self.media.draft = media_ui::MediaEdit::default();
                self.media.links.clear();
                self.media.media_albums.clear();
                self.media.editing = false;
            }
            (Err(message), _) | (_, Err(message)) => self.media.error = Some(message),
        }
    }

    pub(super) fn apply_media_event(&mut self, event: MediaEvent) {
        match event {
            MediaEvent::New => {
                self.media.selected = None;
                self.media.draft = media_ui::MediaEdit::default();
                self.media.links.clear();
                self.media.media_albums.clear();
                self.media.editing = true;
                self.media.error = None;
            }
            MediaEvent::Select(id) => self.load_media_draft(&id),
            MediaEvent::Save(draft) => match self.app.save_media(&draft) {
                Ok(id) => {
                    self.media.selected = Some(id);
                    self.media.loaded = false;
                    self.reload_media();
                }
                Err(message) => self.media.error = Some(message),
            },
            MediaEvent::Delete(id) => match self.app.delete_media(&id) {
                Ok(()) => {
                    self.research.tasks.loaded = false;
                    self.media.selected = None;
                    self.media.draft = media_ui::MediaEdit::default();
                    self.media.links.clear();
                    self.media.media_albums.clear();
                    self.media.editing = false;
                    self.media.loaded = false;
                    self.media.albums_loaded = false;
                    self.reload_media();
                    self.reload_albums();
                    self.reload_album_media();
                }
                Err(message) => self.media.error = Some(message),
            },
            MediaEvent::Browse => {
                if let Some(path) = dialogs::pick_media_path() {
                    let draft = media_draft_for_path(&path);
                    self.media.draft.file_path = draft.file_path;
                    self.media.draft.format = draft.format;
                    if self.media.draft.caption.trim().is_empty() {
                        self.media.draft.caption = draft.caption;
                    }
                }
            }
            MediaEvent::RepairMissing => self.open_media_repair(),
            MediaEvent::SetPortrait {
                person_id,
                media_id,
            } => match self.app.set_portrait(&person_id, Some(&media_id)) {
                Ok(()) => {
                    if let Some(id) = self.media.selected.clone() {
                        self.load_media_draft(&id);
                    }
                }
                Err(message) => self.media.error = Some(message),
            },
            MediaEvent::ClearPortrait { person_id } => {
                match self.app.set_portrait(&person_id, None) {
                    Ok(()) => {
                        if let Some(id) = self.media.selected.clone() {
                            self.load_media_draft(&id);
                        }
                    }
                    Err(message) => self.media.error = Some(message),
                }
            }
            MediaEvent::Tasks { media_id, title } => {
                self.open_tasks(TaskOwner::Media(media_id), title);
            }
            MediaEvent::Detach {
                owner_type,
                owner_id,
            } => {
                let Some(owner) = media_owner(&owner_type, &owner_id) else {
                    return;
                };
                let Some(media_id) = self.media.selected.clone() else {
                    return;
                };
                match self.app.detach_media(&media_id, &owner) {
                    Ok(()) => {
                        self.media.loaded = false;
                        self.load_media_draft(&media_id);
                    }
                    Err(message) => self.media.error = Some(message),
                }
            }
            MediaEvent::SelectAlbum(id) => {
                self.media.selected_album = id;
                self.reload_album_media();
            }
            MediaEvent::NewAlbum => {
                self.media.album_edit = media_ui::AlbumEdit::default();
                self.media.album_form = true;
                self.media.album_confirm_delete = false;
                self.media.album_person_search.clear();
                self.media.album_error = None;
            }
            MediaEvent::EditAlbum(id) => {
                if let Some(album) = self.media.albums.iter().find(|album| album.id == id) {
                    self.media.album_edit = media_ui::AlbumEdit::from_summary(album);
                    self.media.album_form = true;
                    self.media.album_confirm_delete = false;
                    self.media.album_person_search.clear();
                    self.media.album_error = None;
                }
            }
            MediaEvent::SaveAlbum(draft) => match self.app.save_album(&draft) {
                Ok(id) => {
                    self.media.album_form = false;
                    self.media.album_confirm_delete = false;
                    self.media.album_error = None;
                    self.media.selected_album = Some(id);
                    self.media.albums_loaded = false;
                    self.reload_albums();
                    self.reload_album_media();
                    self.reload_media_albums();
                }
                Err(message) => self.media.album_error = Some(message),
            },
            MediaEvent::DeleteAlbum(id) => match self.app.delete_album(&id) {
                Ok(()) => {
                    if self.media.selected_album.as_deref() == Some(id.as_str()) {
                        self.media.selected_album = None;
                        self.media.album_media.clear();
                    }
                    self.media.album_form = false;
                    self.media.album_confirm_delete = false;
                    self.media.album_error = None;
                    self.media.albums_loaded = false;
                    self.reload_albums();
                    self.reload_media_albums();
                }
                Err(message) => self.media.album_error = Some(message),
            },
            MediaEvent::AddToAlbum { album_id, media_id } => {
                match self.app.add_media_to_album(&album_id, &media_id) {
                    Ok(()) => {
                        self.media.albums_loaded = false;
                        self.reload_albums();
                        self.reload_album_media();
                        self.reload_media_albums();
                    }
                    Err(message) => self.media.album_error = Some(message),
                }
            }
            MediaEvent::RemoveFromAlbum { album_id, media_id } => {
                match self.app.remove_media_from_album(&album_id, &media_id) {
                    Ok(()) => {
                        self.media.albums_loaded = false;
                        self.reload_albums();
                        self.reload_album_media();
                        self.reload_media_albums();
                    }
                    Err(message) => self.media.album_error = Some(message),
                }
            }
            MediaEvent::MoveInAlbum {
                album_id,
                media_id,
                before_id,
            } => match self
                .app
                .move_media_in_album(&album_id, &media_id, before_id.as_deref())
            {
                Ok(()) => self.reload_album_media(),
                Err(message) => self.media.album_error = Some(message),
            },
        }
    }

    pub(super) fn open_media_repair(&mut self) {
        match self.app.list_media() {
            Ok(media) => self.media_repair.set_missing(media),
            Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
        }
    }

    pub(super) fn show_media_repair_window(&mut self, ctx: &egui::Context) {
        if !self.media_repair.open {
            return;
        }
        if let Some(event) = media_repair_ui::show(ctx, &mut self.media_repair) {
            match event {
                MediaRepairEvent::Locate(id) => {
                    if let Some(path) = dialogs::pick_media_path() {
                        match self.app.relink_media(&id, &path.to_string_lossy()) {
                            Ok(()) => self.refresh_media_repair(),
                            Err(message) => self.media_repair.error = Some(message),
                        }
                    }
                }
                MediaRepairEvent::Edit(id) => {
                    self.tab = tabs::AppTab::Media;
                    self.media.loaded = false;
                    self.media.selected = Some(id);
                    self.reload_media();
                    self.media_repair.open = false;
                }
                MediaRepairEvent::SearchFolder => {
                    if let Some(folder) = dialogs::pick_folder() {
                        self.media_repair.start_scan(folder);
                    }
                }
                MediaRepairEvent::Apply(matches) => self.apply_media_repair_matches(&matches),
                MediaRepairEvent::Refresh => self.refresh_media_repair(),
            }
        }
    }

    pub(super) fn apply_media_repair_matches(&mut self, matches: &[MediaRepairMatch]) {
        let mut errors = Vec::new();
        for item in matches {
            if let Err(message) = self.app.relink_media(&item.media_id, &item.new_path) {
                errors.push(format!("{}: {message}", item.old_path));
            }
        }
        self.refresh_media_repair();
        if !errors.is_empty() {
            self.media_repair.error = Some(errors.join("; "));
        }
    }

    fn refresh_media_repair(&mut self) {
        match self.app.list_media() {
            Ok(media) => {
                self.media.loaded = false;
                self.reload_media();
                self.reload_album_media();
                self.reload_media_albums();
                self.media_repair.set_missing(media);
            }
            Err(message) => self.media_repair.error = Some(message),
        }
    }

    pub(super) fn open_person_editor(&mut self, person_id: &str) {
        if self
            .person_editor
            .as_ref()
            .is_some_and(|editor| editor.person_id == person_id)
        {
            return;
        }
        if let Some(editor) = self.person_editor.as_mut()
            && editor.is_dirty()
        {
            editor.prompt = Some(EditorPrompt::Switch(person_id.to_string()));
            return;
        }
        if let Some(editor) = self.build_person_editor(person_id) {
            self.person_editor = Some(editor);
        }
    }

    fn build_person_editor(&self, person_id: &str) -> Option<PersonEditor> {
        let person = self
            .tree
            .people
            .iter()
            .find(|person| person.id == person_id)?;
        let saved_form = crate::gui::inspector::InspectorForm::from_person(person, &self.dates);
        let mut form = saved_form.clone();
        let mut audit = crate::gui::audit::AuditDraft::default();
        let mut draft_base = None;
        if let Ok(Some(draft)) = self.app.person_draft(person_id) {
            form = crate::gui::inspector::InspectorForm::from_details(&draft.details);
            audit.stale = draft.stale;
            draft_base = Some(draft.base_payload);
        }
        let mut names = crate::gui::names::NamesState {
            person_id: Some(person_id.to_string()),
            loaded: true,
            ..crate::gui::names::NamesState::default()
        };
        match self.app.alternate_names(person_id) {
            Ok(list) => names.names = list,
            Err(message) => names.error = Some(message),
        }
        let mut citations = crate::gui::citations::CitationsState {
            person_id: Some(person_id.to_string()),
            loaded: true,
            ..crate::gui::citations::CitationsState::default()
        };
        self.fill_editor_citations(&mut citations, person_id);
        let associations = self
            .app
            .list_associations(person_id, self.tree_settings.surname_first)
            .unwrap_or_default();
        let privacy = self.app.person_privacy(person_id).ok().flatten();
        let groups = self.person_group_summaries(person_id);
        let labels = self
            .app
            .list_labels_for_person(person_id)
            .unwrap_or_default();
        Some(PersonEditor {
            person_id: person_id.to_string(),
            saved_form,
            form,
            audit,
            draft_base,
            names,
            citations,
            associations,
            associations_owner: Some(person_id.to_string()),
            privacy,
            groups,
            labels,
            bookmarked: self
                .bookmarks
                .iter()
                .any(|bookmark| bookmark.person_id == person_id),
            prompt: None,
            prompt_error: None,
        })
    }

    fn fill_editor_citations(
        &self,
        citations: &mut crate::gui::citations::CitationsState,
        person_id: &str,
    ) {
        citations.error = None;
        citations.dirty = false;
        citations.pending_delete = None;
        citations.choices.clear();
        citations.choices_source = None;
        match (
            self.app.list_person_citations(person_id),
            self.app.list_sources(),
            self.app.citation_targets(person_id),
        ) {
            (Ok(records), Ok(sources), Ok(targets)) => {
                citations.citations = CitationDraft::from_records(&records);
                citations.sources = sources;
                citations.targets = targets;
                if !citations
                    .targets
                    .iter()
                    .any(|target| target.key == citations.add_target)
                {
                    citations.add_target = citations
                        .targets
                        .first()
                        .map(|target| target.key.clone())
                        .unwrap_or_else(|| "BIRTH".to_string());
                }
                if let Some(source_id) = citations.add_source.as_deref()
                    && !citations
                        .sources
                        .iter()
                        .any(|source| source.id == source_id)
                {
                    citations.add_source = None;
                }
            }
            (Err(message), _, _) | (_, Err(message), _) | (_, _, Err(message)) => {
                citations.error = Some(message);
            }
        }
    }

    fn refresh_editor_names(&self, editor: &mut PersonEditor) {
        match self.app.alternate_names(&editor.person_id) {
            Ok(names) => editor.names.names = names,
            Err(message) => editor.names.error = Some(message),
        }
    }

    fn refresh_editor_associations(&mut self, editor: &mut PersonEditor) {
        match self
            .app
            .list_associations(&editor.person_id, self.tree_settings.surname_first)
        {
            Ok(associations) => editor.associations = associations,
            Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
        }
    }

    fn refresh_editor_privacy(&self, editor: &mut PersonEditor) {
        editor.privacy = self.app.person_privacy(&editor.person_id).ok().flatten();
        editor.groups = self
            .app
            .list_groups_for_person(&editor.person_id)
            .unwrap_or_default();
    }

    fn save_editor_profile(&mut self, editor: &mut PersonEditor) -> Result<(), String> {
        if self.app.is_busy() {
            return Err(crate::i18n::tr("status.tree_busy").to_string());
        }
        let details = editor.form.to_details();
        self.app.edit_person(&editor.person_id, &details)?;
        editor.saved_form = editor.form.clone();
        self.apply_pending_changes();
        self.refresh_editor_privacy(editor);
        Ok(())
    }

    fn resolve_editor_prompt(&mut self, editor: &mut PersonEditor) -> bool {
        let Some(prompt) = editor.prompt.take() else {
            return true;
        };
        match prompt {
            EditorPrompt::Close => false,
            EditorPrompt::Switch(person_id) => match self.build_person_editor(&person_id) {
                Some(next) => {
                    *editor = next;
                    self.app.set_selected_person(Some(person_id));
                    true
                }
                None => false,
            },
        }
    }

    pub(super) fn apply_editor_action(
        &mut self,
        editor: &mut PersonEditor,
        action: InspectorAction,
    ) {
        let person_id = editor.person_id.clone();
        match action {
            InspectorAction::Save(details) => self.commit_editor_profile(editor, &details),
            InspectorAction::SaveDraft(details) => self.save_editor_draft(editor, &details),
            InspectorAction::DiscardDraft => self.discard_editor_draft(editor),
            InspectorAction::Close => editor.prompt = Some(EditorPrompt::Close),
            InspectorAction::OpenEditor => {}
            InspectorAction::SetRoot => self.set_root_person(Some(&person_id)),
            InspectorAction::ClearRoot => self.set_root_person(None),
            InspectorAction::SwitchEditor(target) => {
                if target != person_id {
                    if editor.is_dirty() {
                        editor.prompt = Some(EditorPrompt::Switch(target));
                    } else if let Some(next) = self.build_person_editor(&target) {
                        *editor = next;
                        self.app.set_selected_person(Some(target));
                    }
                }
            }
            InspectorAction::OpenGroups => {
                self.tab = crate::gui::tabs::AppTab::Research;
                self.research.tab = crate::gui::research::ResearchTab::Groups;
            }
            InspectorAction::OpenLabels => {
                self.tab = crate::gui::tabs::AppTab::Research;
                self.research.tab = crate::gui::research::ResearchTab::Labels;
            }
            InspectorAction::ToggleBookmark => self.toggle_bookmark(&person_id),
            InspectorAction::Focus(target) => self.focus_person(&target),
            InspectorAction::AddParentAs(role) => {
                self.open_relation_with_role(&person_id, RelationKind::Parent, role)
            }
            InspectorAction::AddSpouse => self.open_relation(&person_id, RelationKind::Spouse),
            InspectorAction::AddChild => self.open_relation(&person_id, RelationKind::Child),
            InspectorAction::EditParticipants(event_id) => self.open_participants(&event_id),
            InspectorAction::ManageMedia { owner, title } => self.open_media(owner, title),
            InspectorAction::ManageTasks { owner, title } => self.open_tasks(owner, title),
            InspectorAction::OpenNotes { owner, title } => self.open_notes(owner, title),
            InspectorAction::SaveCitations(edits) => {
                let mut failure = None;
                for edit in edits.iter() {
                    if let Err(message) = self.app.save_citation(edit) {
                        failure = Some(message);
                        break;
                    }
                }
                if let Some(message) = failure {
                    editor.citations.error = Some(message);
                } else {
                    self.fill_editor_citations(&mut editor.citations, &person_id);
                }
            }
            InspectorAction::AddCitation {
                source_id,
                target,
                page,
            } => match self
                .app
                .add_citation(&source_id, &person_id, &target, page.as_deref())
            {
                Ok(_) => {
                    editor.citations.add_page.clear();
                    self.fill_editor_citations(&mut editor.citations, &person_id);
                }
                Err(message) => editor.citations.error = Some(message),
            },
            InspectorAction::AttachCitation {
                citation_id,
                target,
            } => match self.app.attach_citation(&citation_id, &person_id, &target) {
                Ok(_) => self.fill_editor_citations(&mut editor.citations, &person_id),
                Err(message) => editor.citations.error = Some(message),
            },
            InspectorAction::DetachCitation {
                citation_id,
                event_id,
            } => match self.app.detach_citation(&citation_id, &event_id) {
                Ok(()) => self.fill_editor_citations(&mut editor.citations, &person_id),
                Err(message) => editor.citations.error = Some(message),
            },
            InspectorAction::DeleteCitation(id) => match self.app.delete_citation(&id) {
                Ok(()) => {
                    editor.citations.pending_delete = None;
                    self.fill_editor_citations(&mut editor.citations, &person_id);
                }
                Err(message) => editor.citations.error = Some(message),
            },
            InspectorAction::LoadCitationChoices(source_id) => {
                editor.citations.add_source = Some(source_id.clone());
                match self.app.source_citations(&source_id) {
                    Ok(choices) => {
                        editor.citations.choices = choices;
                        editor.citations.choices_source = Some(source_id);
                    }
                    Err(message) => editor.citations.error = Some(message),
                }
            }
            InspectorAction::SetPersonPrivate(private) => {
                match self.app.set_person_private(&person_id, private) {
                    Ok(()) => self.refresh_editor_privacy(editor),
                    Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
                }
            }
            InspectorAction::SetLivingOverride(value) => {
                match self.app.set_living_override(&person_id, value) {
                    Ok(()) => self.refresh_editor_privacy(editor),
                    Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
                }
            }
            InspectorAction::SetEventPrivate { event_id, private } => {
                match self.app.set_event_private(&event_id, private) {
                    Ok(()) => self.refresh_editor_privacy(editor),
                    Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
                }
            }
            InspectorAction::SaveAlternateName(draft) => {
                match self.app.save_alternate_name(&person_id, &draft) {
                    Ok(_) => {
                        editor.names.editing = false;
                        editor.names.draft = crate::db::names::AlternateNameDraft::default();
                        self.refresh_editor_names(editor);
                    }
                    Err(message) => editor.names.error = Some(message),
                }
            }
            InspectorAction::DeleteAlternateName(id) => match self.app.delete_alternate_name(&id) {
                Ok(()) => self.refresh_editor_names(editor),
                Err(message) => editor.names.error = Some(message),
            },
            InspectorAction::AddAssociation => {
                self.pending_association =
                    Some(associations_dialog::AssociationForm::new(&person_id));
            }
            InspectorAction::EditAssociation(id) => {
                if let Some(record) = editor.associations.iter().find(|record| record.id == id) {
                    self.pending_association =
                        Some(associations_dialog::AssociationForm::from_record(record));
                }
            }
            InspectorAction::DeleteAssociation(id) => match self.app.delete_association(&id) {
                Ok(()) => self.refresh_editor_associations(editor),
                Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
            },
        }
    }

    pub(super) fn show_person_editor(&mut self, ctx: &egui::Context) {
        let Some(mut editor) = self.person_editor.take() else {
            return;
        };
        let Some(person) = self
            .tree
            .people
            .iter()
            .find(|person| person.id == editor.person_id)
            .cloned()
        else {
            return;
        };
        let person_id = editor.person_id.clone();
        let mut connections = inspector::connections(
            &self.tree,
            &person_id,
            &self.marriages,
            self.tree_settings.surname_first,
        );
        if self.config.reverse_place_names {
            inspector::reverse_marriage_places(&mut connections);
        }
        let facts = self
            .person_facts
            .get(&person_id)
            .cloned()
            .unwrap_or_default();
        let associations = editor.associations.clone();
        let groups = editor.groups.clone();
        let dates = self.dates.get(&person_id).cloned();
        let root_relationship = self
            .root_relationship(&person_id)
            .map(|kinship| kinship.label());
        let is_root = self.tree_settings.root_person_id.as_deref() == Some(person_id.as_str());
        let surname_first = self.tree_settings.surname_first;
        let audit_mode = self.tree_settings.audit_mode;
        let mut action = None;
        let mut open = true;
        egui::Window::new(format!(
            "Edit Person — {}",
            inspector::person_label(&person, surname_first)
        ))
        .id(egui::Id::unique("person_editor_window"))
        .resizable(true)
        .default_width(760.0)
        .default_height(720.0)
        .min_width(620.0)
        .open(&mut open)
        .show(ctx, |ui| {
            action = inspector::show(
                ui,
                Some(&person),
                &mut editor.form,
                dates.as_ref(),
                connections,
                &associations,
                &groups,
                &editor.labels,
                editor.bookmarked,
                &mut editor.citations,
                &facts,
                editor.privacy.as_ref(),
                &mut editor.names,
                root_relationship.as_deref(),
                is_root,
                surname_first,
                true,
                audit_mode,
                &mut editor.audit,
                self.app.is_busy(),
            );
        });
        if !open {
            if editor.is_dirty() {
                editor.prompt = Some(EditorPrompt::Close);
            } else {
                return;
            }
        }
        if let Some(action) = action {
            self.apply_editor_action(&mut editor, action);
        }
        if editor.prompt.is_some() {
            let mut outcome = None;
            egui::Window::new(crate::i18n::tr("editor.unsaved_title"))
                .id(egui::Id::unique("person_editor_prompt"))
                .collapsible(false)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label(crate::i18n::tr("editor.unsaved_hint"));
                    if let Some(error) = &editor.prompt_error {
                        ui.label(
                            egui::RichText::new(error)
                                .color(ui.visuals().error_fg_color)
                                .small(),
                        );
                    }
                    ui.horizontal(|ui| {
                        if ui.button(crate::i18n::tr("editor.save")).clicked() {
                            outcome = Some("save");
                        }
                        if ui.button(crate::i18n::tr("editor.discard")).clicked() {
                            outcome = Some("discard");
                        }
                        if ui.button(crate::i18n::tr("common.cancel")).clicked() {
                            outcome = Some("cancel");
                        }
                    });
                });
            let mut keep = true;
            match outcome {
                Some("save") => match self.save_editor_profile(&mut editor) {
                    Ok(()) => keep = self.resolve_editor_prompt(&mut editor),
                    Err(message) => editor.prompt_error = Some(message),
                },
                Some("discard") => keep = self.resolve_editor_prompt(&mut editor),
                Some("cancel") => {
                    editor.prompt = None;
                    editor.prompt_error = None;
                }
                _ => {}
            }
            if keep {
                self.person_editor = Some(editor);
            }
        } else {
            self.person_editor = Some(editor);
        }
    }

    pub(super) fn root_relationship(&self, person_id: &str) -> Option<Kinship> {
        let root = self.tree_settings.root_person_id.as_deref()?;
        if root == person_id {
            return None;
        }
        let hit = self
            .relationship_cache
            .borrow()
            .as_ref()
            .is_some_and(|cached| {
                cached.tree_revision == self.tree_revision
                    && cached.root_id == root
                    && cached.person_id == person_id
            });
        if !hit {
            let kinship =
                crate::model::relationship::relationship_to_root(&self.tree, root, person_id);
            *self.relationship_cache.borrow_mut() = Some(RelationshipCache {
                root_id: root.to_string(),
                person_id: person_id.to_string(),
                tree_revision: self.tree_revision,
                kinship: kinship.clone(),
            });
            return kinship;
        }
        self.relationship_cache
            .borrow()
            .as_ref()
            .and_then(|cached| cached.kinship.clone())
    }

    pub(super) fn set_root_person(&mut self, person_id: Option<&str>) {
        match self.app.set_root_person(person_id) {
            Ok(()) => {
                self.tree_settings.root_person_id = person_id.map(str::to_string);
                self.reload_rows();
            }
            Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
        }
    }

    pub(super) fn open_relationship_calculator(&mut self) {
        let root = self.tree_settings.root_person_id.as_deref();
        let selected = self.app.selected_person_id();
        self.relationship_calculator.open_prefilled(root, selected);
    }

    pub(super) fn show_relationship_calculator(&mut self, ctx: &egui::Context) {
        if let Some((from, to)) = crate::gui::relationship_calculator::show(
            ctx,
            &mut self.relationship_calculator,
            &self.tree,
            self.tree_settings.surname_first,
        ) {
            match self.build_relationship_report(&from, &to) {
                Ok(report) => self.app.begin_relationship_report_export(report),
                Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
            }
        }
    }

    pub(super) fn open_media(&mut self, owner: MediaOwner, title: String) {
        let mut state = MediaAttachState::new(owner, title);
        self.load_media_attach(&mut state);
        self.media_attach = Some(state);
    }

    fn load_media_attach(&self, state: &mut MediaAttachState) {
        match (
            self.app.list_owner_media(&state.owner),
            self.app.list_media(),
        ) {
            (Ok(attached), Ok(all)) => {
                let attached_ids: std::collections::HashSet<&str> =
                    attached.iter().map(|media| media.id.as_str()).collect();
                state.choices = all
                    .into_iter()
                    .filter(|media| !attached_ids.contains(media.id.as_str()))
                    .collect();
                state.attached = attached;
                state.error = None;
            }
            (Err(message), _) | (_, Err(message)) => state.error = Some(message),
        }
    }

    pub(super) fn show_media_attach(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.media_attach.take() else {
            return;
        };
        let outcome = media_ui::show_attach(ctx, &mut state);
        match outcome {
            None => self.media_attach = Some(state),
            Some(MediaAttachOutcome::Close) => {}
            Some(MediaAttachOutcome::Attach(media_id)) => {
                match self.app.attach_media(&media_id, &state.owner) {
                    Ok(()) => {
                        self.media.loaded = false;
                        self.load_media_attach(&mut state);
                        self.media_attach = Some(state);
                    }
                    Err(message) => {
                        state.error = Some(message);
                        self.media_attach = Some(state);
                    }
                }
            }
            Some(MediaAttachOutcome::Detach(media_id)) => {
                match self.app.detach_media(&media_id, &state.owner) {
                    Ok(()) => {
                        self.media.loaded = false;
                        self.load_media_attach(&mut state);
                        self.media_attach = Some(state);
                    }
                    Err(message) => {
                        state.error = Some(message);
                        self.media_attach = Some(state);
                    }
                }
            }
            Some(MediaAttachOutcome::AddFromFile) => {
                if let Some(path) = dialogs::pick_media_path() {
                    let draft = media_draft_for_path(&path);
                    match self.app.save_media(&draft) {
                        Ok(media_id) => {
                            if let Err(message) = self.app.attach_media(&media_id, &state.owner) {
                                state.error = Some(message);
                            } else {
                                self.media.loaded = false;
                                self.load_media_attach(&mut state);
                            }
                        }
                        Err(message) => state.error = Some(message),
                    }
                }
                self.media_attach = Some(state);
            }
        }
    }

    pub(super) fn fact_types_tab(&mut self, ui: &mut Ui) {
        if !self.fact_types.loaded {
            self.reload_fact_types();
        }
        if let Some(event) = fact_types::show(ui, &mut self.fact_types) {
            self.apply_fact_types_event(event);
        }
    }

    pub(super) fn apply_fact_types_event(&mut self, event: FactTypesEvent) {
        match event {
            FactTypesEvent::New => {
                self.fact_types.selected = None;
                self.fact_types.draft = crate::db::facts::FactTypeDraft::default();
                self.fact_types.builtin = false;
                self.fact_types.auto_tag = true;
                self.fact_types.add_role.clear();
                self.fact_types.editing = true;
                self.fact_types.error = None;
            }
            FactTypesEvent::Select(key) => self.load_fact_type_draft(&key),
            FactTypesEvent::Save(draft) => {
                let result = if self.fact_types.builtin {
                    match draft.key.clone() {
                        Some(key) => self.app.save_fact_roles(&key, &draft.roles).map(|()| key),
                        None => Err("built-in fact type has no key".to_string()),
                    }
                } else {
                    self.app.save_fact_type(&draft)
                };
                match result {
                    Ok(key) => {
                        self.fact_types.selected = Some(key);
                        self.fact_types.editing = true;
                        self.fact_types.error = None;
                        self.reload_fact_types();
                        self.places.loaded = false;
                        self.reload_scene_quiet();
                    }
                    Err(message) => self.fact_types.error = Some(message),
                }
            }
            FactTypesEvent::Delete(key) => match self.app.delete_fact_type(&key) {
                Ok(()) => {
                    self.fact_types.selected = None;
                    self.fact_types.draft = crate::db::facts::FactTypeDraft::default();
                    self.fact_types.editing = false;
                    self.fact_types.error = None;
                    self.reload_fact_types();
                    self.places.loaded = false;
                    self.reload_scene_quiet();
                }
                Err(message) => self.fact_types.error = Some(message),
            },
        }
    }

    pub(super) fn reload_fact_types(&mut self) {
        match self.app.list_fact_types() {
            Ok(types) => {
                self.fact_types.types = types;
                self.fact_types.loaded = true;
                self.fact_types.error = None;
                if let Some(key) = self.fact_types.selected.clone() {
                    self.load_fact_type_draft(&key);
                }
            }
            Err(message) => {
                self.fact_types.error = Some(message);
                self.fact_types.loaded = true;
            }
        }
    }

    pub(super) fn load_fact_type_draft(&mut self, key: &str) {
        match self.app.load_fact_type(key) {
            Ok(Some(record)) => {
                self.fact_types.selected = Some(key.to_string());
                self.fact_types.builtin = record.is_builtin;
                self.fact_types.auto_tag = false;
                self.fact_types.add_role.clear();
                self.fact_types.draft = fact_types::draft_from_record(&record);
                self.fact_types.editing = true;
                self.fact_types.error = None;
            }
            Ok(None) => {
                self.fact_types.selected = None;
                self.fact_types.draft = crate::db::facts::FactTypeDraft::default();
                self.fact_types.builtin = false;
                self.fact_types.editing = false;
            }
            Err(message) => self.fact_types.error = Some(message),
        }
    }

    pub(super) fn repositories_tab(&mut self, ui: &mut Ui) {
        if !self.repositories.loaded {
            self.reload_repositories();
        }
        if let Some(event) = repositories::show(ui, &mut self.repositories) {
            self.apply_repositories_event(event);
        }
    }

    pub(super) fn apply_repositories_event(&mut self, event: RepositoriesEvent) {
        match event {
            RepositoriesEvent::New => {
                self.repositories.selected = None;
                self.repositories.draft = crate::db::repositories::RepositoryDraft::default();
                self.repositories.add_source = None;
                self.repositories.add_call_number.clear();
                self.repositories.add_media_type.clear();
                self.repositories.editing = true;
                self.repositories.error = None;
            }
            RepositoriesEvent::Select(id) => self.load_repository_draft(&id),
            RepositoriesEvent::Save(draft) => match self.app.save_repository(&draft) {
                Ok(id) => {
                    self.repositories.selected = Some(id);
                    self.repositories.add_source = None;
                    self.repositories.add_call_number.clear();
                    self.repositories.add_media_type.clear();
                    self.repositories.editing = true;
                    self.repositories.error = None;
                    self.reload_repositories();
                }
                Err(message) => self.repositories.error = Some(message),
            },
            RepositoriesEvent::Delete(id) => match self.app.delete_repository(&id) {
                Ok(()) => {
                    self.repositories.selected = None;
                    self.repositories.draft = crate::db::repositories::RepositoryDraft::default();
                    self.repositories.editing = false;
                    self.repositories.error = None;
                    self.reload_repositories();
                }
                Err(message) => self.repositories.error = Some(message),
            },
        }
    }

    pub(super) fn reload_repositories(&mut self) {
        match (self.app.list_repositories(), self.app.list_sources()) {
            (Ok(list), Ok(sources)) => {
                self.repositories.repositories = list;
                self.repositories.sources = sources;
                self.repositories.loaded = true;
                self.repositories.error = None;
                if let Some(id) = self.repositories.selected.clone() {
                    self.load_repository_draft(&id);
                }
            }
            (Err(message), _) | (_, Err(message)) => {
                self.repositories.error = Some(message);
                self.repositories.loaded = true;
            }
        }
    }

    pub(super) fn load_repository_draft(&mut self, id: &str) {
        match self.app.load_repository(id) {
            Ok(Some(record)) => {
                self.repositories.selected = Some(id.to_string());
                self.repositories.draft = repositories::draft_from_record(&record);
                self.repositories.add_source = None;
                self.repositories.add_call_number.clear();
                self.repositories.add_media_type.clear();
                self.repositories.editing = true;
                self.repositories.error = None;
            }
            Ok(None) => {
                self.repositories.selected = None;
                self.repositories.draft = crate::db::repositories::RepositoryDraft::default();
                self.repositories.editing = false;
            }
            Err(message) => self.repositories.error = Some(message),
        }
    }

    pub(super) fn reload_sources(&mut self) {
        let templates = self.app.source_templates();
        let list = self.app.list_sources();
        match (templates, list) {
            (Ok(templates), Ok(list)) => {
                self.sources.templates = templates;
                self.sources.list = list;
                self.sources.loaded = true;
                self.sources.error = None;
                if let Some(id) = self.sources.selected.clone() {
                    self.load_source_draft(&id);
                }
            }
            (Err(message), _) | (_, Err(message)) => {
                self.sources.error = Some(message);
                self.sources.loaded = true;
            }
        }
    }

    pub(super) fn load_source_draft(&mut self, id: &str) {
        self.sources.merge_open = false;
        self.sources.merge_target = None;
        match self.app.load_source(id) {
            Ok(Some(record)) => {
                self.sources.selected = Some(id.to_string());
                self.sources.draft = SourceDraft::from_record(&record);
                self.sources.preview.clear();
            }
            Ok(None) => {
                self.sources.selected = None;
                self.sources.draft = SourceDraft::default();
            }
            Err(message) => self.sources.error = Some(message),
        }
    }

    pub(super) fn new_source(&mut self) {
        self.sources.selected = None;
        self.sources.merge_open = false;
        self.sources.merge_target = None;
        let template_key = self
            .sources
            .templates
            .first()
            .map(|template| template.key.clone());
        self.sources.draft = SourceDraft {
            template_key,
            ..SourceDraft::default()
        };
        self.sources.preview.clear();
        self.sources.error = None;
    }

    pub(super) fn open_database_tools(&mut self) {
        if self.app.active_db().is_some() {
            self.db_tools.open_with();
        }
    }

    pub(super) fn show_database_tools(&mut self, ctx: &egui::Context) {
        if !self.db_tools.open {
            return;
        }
        if let Some(result) = self.app.take_maintenance_result() {
            self.db_tools.result = Some(result);
            self.db_tools.error = None;
        }
        if let Some(error) = self.app.take_maintenance_error() {
            self.db_tools.result = None;
            self.db_tools.error = Some(error);
        }
        let size = self
            .app
            .active_db()
            .map(crate::db::maintenance::database_size)
            .unwrap_or(0);
        if let Some(event) = database_tools_ui::show(
            ctx,
            &mut self.db_tools,
            self.app.active_db(),
            size,
            self.app.is_busy(),
        ) {
            match event {
                DatabaseToolsEvent::Run { kind, backup_first } => {
                    self.db_tools.result = None;
                    self.db_tools.error = None;
                    self.app.begin_maintenance(kind, backup_first);
                }
            }
        }
    }

    pub(super) fn open_data_clean(&mut self) {
        match self.app.data_clean_plan() {
            Ok(plan) => self.data_clean.set_plan(plan),
            Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
        }
    }

    pub(super) fn show_data_clean_window(&mut self, ctx: &egui::Context) {
        if !self.data_clean.open {
            return;
        }
        if let Some(DataCleanEvent { names, places }) =
            dataclean_ui::show(ctx, &mut self.data_clean)
        {
            let selection = DataCleanSelection { names, places };
            match self.app.apply_data_clean(&self.data_clean.plan, &selection) {
                Ok(_) => {
                    let editor_id = self
                        .person_editor
                        .as_ref()
                        .map(|editor| editor.person_id.clone());
                    self.data_clean = dataclean_ui::DataCleanState::default();
                    self.inspected = None;
                    self.associations.clear();
                    self.associations_owner = None;
                    self.places.loaded = false;
                    self.names = crate::gui::names::NamesState::default();
                    self.watch.mark_dirty();
                    self.apply_pending_changes();
                    if let Some(id) = editor_id {
                        let next = self.build_person_editor(&id);
                        self.person_editor = next;
                    }
                }
                Err(message) => self.data_clean.error = Some(message),
            }
        }
    }

    pub(super) fn open_place_clean(&mut self) {
        match self.app.list_places() {
            Ok(places) => self.place_clean.set_places(places),
            Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
        }
    }

    pub(super) fn show_place_clean_window(&mut self, ctx: &egui::Context) {
        if !self.place_clean.open {
            return;
        }
        if let Some(plan) = place_clean_ui::show(ctx, &mut self.place_clean) {
            self.apply_place_clean_plan(&plan);
        }
        if !self.place_clean.open {
            self.place_clean = place_clean_ui::PlaceCleanState::default();
        }
    }

    pub(super) fn apply_place_clean_plan(&mut self, plan: &DataCleanPlan) {
        let selection = DataCleanSelection::select_all(plan);
        match self.app.apply_place_clean(plan, &selection) {
            Ok(_) => {
                let selected = self.places.selected.clone().map(|id| {
                    plan.places
                        .iter()
                        .find(|cleanup| cleanup.keep_id == id || cleanup.merged_ids.contains(&id))
                        .map(|cleanup| cleanup.keep_id.clone())
                        .unwrap_or(id)
                });
                self.place_clean = place_clean_ui::PlaceCleanState::default();
                self.places.selected = selected;
                self.places.loaded = false;
                self.inspected = None;
                self.reload_places();
                self.apply_pending_changes();
                self.refresh_clean_person_editor();
            }
            Err(message) => {
                self.place_clean.error = Some(message);
                self.place_clean.open = true;
            }
        }
    }

    /// Rebuilds a clean person editor after place names changed.
    fn refresh_clean_person_editor(&mut self) {
        let Some(editor) = self.person_editor.as_ref() else {
            return;
        };
        if editor.is_dirty() {
            return;
        }
        let person_id = editor.person_id.clone();
        self.person_editor = self.build_person_editor(&person_id);
    }

    pub(super) fn open_geocode(&mut self) {
        if self.geocode.running {
            self.geocode.open = true;
            return;
        }
        match self.app.list_places() {
            Ok(places) => self.geocode.set_places(places),
            Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
        }
    }

    pub(super) fn show_geocode_window(&mut self, ctx: &egui::Context) {
        if let Some((done, total)) = self.app.geocode_progress() {
            self.geocode.progress = Some((done, total));
        }
        if let Some(report) = self.app.take_geocode_report() {
            self.geocode.finish(report);
        }
        if !self.geocode.open {
            return;
        }
        if let Some(event) =
            geocode_ui::show(ctx, &mut self.geocode, self.config.allow_online_geocoding)
        {
            match event {
                GeocodeEvent::Start(requests) => {
                    if let Err(message) = self.app.begin_geocode(requests) {
                        self.geocode.running = false;
                        self.geocode.error = Some(message);
                    }
                }
                GeocodeEvent::Cancel => self.app.cancel_geocode(),
                GeocodeEvent::Apply(results) => self.apply_geocode(results),
                GeocodeEvent::ClearCache => {
                    if let Err(message) = self.app.clear_geocode_cache() {
                        self.geocode.error = Some(message);
                    }
                }
                GeocodeEvent::OpenSettings => self.show_settings = true,
            }
        }
        if !self.geocode.open && self.geocode.running {
            self.app.cancel_geocode();
        }
    }

    pub(super) fn apply_geocode(&mut self, results: Vec<GeocodeResult>) {
        match self.app.apply_geocode_results(&results) {
            Ok(_) => {
                self.geocode = geocode_ui::GeocodeState::default();
                self.places.loaded = false;
                self.map.loaded = false;
                self.reload_places();
            }
            Err(message) => self.geocode.error = Some(message),
        }
    }

    pub(super) fn open_gazetteer(&mut self) {
        let query = self.places.draft.name.trim().to_string();
        self.gazetteer.open_with_query(&query);
    }

    pub(super) fn show_gazetteer_window(&mut self, ctx: &egui::Context) {
        if !self.gazetteer.open {
            return;
        }
        if let Some(event) =
            gazetteer_ui::show(ctx, &mut self.gazetteer, self.config.allow_online_geocoding)
        {
            match event {
                GazetteerEvent::UsePlace(hit) => self.use_gazetteer_hit(hit),
                GazetteerEvent::ShowOnMap(hit) => self.show_gazetteer_on_map(hit),
                GazetteerEvent::OpenSettings => self.show_settings = true,
            }
        }
    }

    pub(super) fn use_gazetteer_hit(&mut self, hit: GazetteerHit) {
        if self.places.selected.is_none() {
            self.places.draft = places::PlaceEdit::default();
            self.places.usage.clear();
        }
        self.places.draft.name = hit.display_name;
        self.places.draft.latitude = format!("{:.6}", hit.latitude);
        self.places.draft.longitude = format!("{:.6}", hit.longitude);
        self.places.editing = true;
        self.places.error = None;
        self.tab = tabs::AppTab::Places;
    }

    pub(super) fn show_gazetteer_on_map(&mut self, hit: GazetteerHit) {
        self.map.active_group = None;
        self.map.visible_ids = None;
        self.map.loaded = false;
        self.reload_map();
        self.map.focus(hit.latitude, hit.longitude, 12);
        self.tab = tabs::AppTab::Map;
    }

    pub(super) fn open_photo_tree(&mut self) {
        let root = self
            .app
            .selected_person_id()
            .map(str::to_string)
            .or_else(|| self.tree_settings.root_person_id.clone())
            .or_else(|| self.tree.people.first().map(|person| person.id.clone()));
        self.photo_tree.open_with(root);
    }

    fn export_chart_svg(&mut self, html: String, name: impl FnOnce(&str) -> String) {
        let timestamp = match crate::backup::timestamp_suffix() {
            Ok(timestamp) => timestamp,
            Err(error) => {
                self.app.set_status(UiStatus::Error(error.to_string()));
                return;
            }
        };
        let default_name = name(&timestamp);
        match crate::report::svg::standalone(&html) {
            Ok(svg) => self.app.begin_svg_export(default_name, svg),
            Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
        }
    }

    pub(super) fn show_photo_tree_window(&mut self, ctx: &egui::Context) {
        if !self.photo_tree.open {
            return;
        }
        if let Some(event) = photo_tree_ui::show(
            ctx,
            &mut self.photo_tree,
            &self.tree.people,
            self.tree_settings.surname_first,
        ) {
            let PhotoTreeEvent {
                root_id,
                generations,
                svg,
            } = event;
            match self.build_photo_tree_report(&root_id, generations) {
                Ok(report) => {
                    if svg {
                        self.export_chart_svg(
                            crate::report::photo_tree::render_html(&report),
                            |timestamp| {
                                crate::report::photo_tree::svg_file_name(
                                    &report.root_name,
                                    timestamp,
                                )
                            },
                        );
                    } else {
                        self.app.begin_photo_tree_export(report);
                    }
                }
                Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
            }
        }
    }

    pub(super) fn build_photo_tree_report(
        &self,
        root_id: &str,
        generations: usize,
    ) -> Result<crate::report::photo_tree::PhotoTreeReport, String> {
        let root = self
            .tree
            .people
            .iter()
            .find(|person| person.id == root_id)
            .ok_or_else(|| "root person not found".to_string())?;
        let scene = crate::gui::layout::build_pedigree_scene(
            &self.tree,
            root_id,
            generations,
            self.tree_settings.surname_first,
        );
        let portraits = self.app.portrait_paths().unwrap_or_default();
        let people = scene
            .nodes
            .iter()
            .filter_map(|node| {
                let person = self
                    .tree
                    .people
                    .iter()
                    .find(|person| person.id == node.person_id)?;
                let dates = self.dates.get(&person.id);
                Some(crate::report::photo_tree::PhotoTreePerson {
                    person_id: person.id.clone(),
                    name: inspector::person_label(person, self.tree_settings.surname_first),
                    number: None,
                    birth: dates
                        .and_then(|dates| dates.birth.clone())
                        .unwrap_or_default(),
                    birth_place: dates
                        .and_then(|dates| dates.birth_place.clone())
                        .unwrap_or_default(),
                    death: dates
                        .and_then(|dates| dates.death.clone())
                        .unwrap_or_default(),
                    death_place: dates
                        .and_then(|dates| dates.death_place.clone())
                        .unwrap_or_default(),
                    photo: portraits.get(&person.id).cloned(),
                })
            })
            .collect();
        Ok(crate::report::photo_tree::PhotoTreeReport {
            title: "Photo Tree".to_string(),
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            root_name: inspector::person_label(root, self.tree_settings.surname_first),
            generations,
            scene,
            people,
            show_places: false,
            include_photos: true,
        })
    }

    pub(super) fn open_scrapbook(&mut self) {
        match self.app.list_albums(self.tree_settings.surname_first) {
            Ok(albums) => self.scrapbook.open_with(albums),
            Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
        }
    }

    pub(super) fn show_scrapbook_window(&mut self, ctx: &egui::Context) {
        if !self.scrapbook.open {
            return;
        }
        if let Some(ids) = scrapbook_ui::show(ctx, &mut self.scrapbook) {
            match self.build_scrapbook_report(&ids) {
                Ok(report) => self.app.begin_scrapbook_export(report),
                Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
            }
        }
    }

    pub(super) fn build_scrapbook_report(
        &self,
        album_ids: &[String],
    ) -> Result<crate::report::scrapbook::ScrapbookReport, String> {
        let albums = self.app.list_albums(self.tree_settings.surname_first)?;
        let selected: std::collections::HashSet<&str> =
            album_ids.iter().map(String::as_str).collect();
        let mut sections = Vec::new();
        for album in albums
            .iter()
            .filter(|album| selected.contains(album.id.as_str()))
        {
            let media = self.app.list_album_media(&album.id)?;
            let photos = media
                .into_iter()
                .map(|media| crate::report::scrapbook::ScrapbookPhoto {
                    path: media.resolved_path,
                    caption: media.caption,
                    format: media.format,
                    missing: media.missing,
                })
                .collect();
            sections.push(crate::report::scrapbook::ScrapbookAlbum {
                name: album.name.clone(),
                description: album.description.clone(),
                person_name: album.person_name.clone(),
                photos,
            });
        }
        if sections.is_empty() {
            return Err("select at least one album".to_string());
        }
        Ok(crate::report::scrapbook::ScrapbookReport {
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            albums: sections,
        })
    }

    pub(super) fn open_pedigree_chart(&mut self) {
        let root = self
            .app
            .selected_person_id()
            .map(str::to_string)
            .or_else(|| self.tree_settings.root_person_id.clone())
            .or_else(|| self.tree.people.first().map(|person| person.id.clone()));
        self.pedigree_chart.open_with(root);
    }

    pub(super) fn show_pedigree_chart_window(&mut self, ctx: &egui::Context) {
        if !self.pedigree_chart.open {
            return;
        }
        if let Some(event) = pedigree_chart_ui::show(
            ctx,
            &mut self.pedigree_chart,
            &self.tree.people,
            self.tree_settings.surname_first,
        ) {
            let PedigreeChartEvent {
                root_id,
                generations,
                include_photos,
                svg,
            } = event;
            match self.build_pedigree_report(&root_id, generations, include_photos) {
                Ok(report) => {
                    if svg {
                        self.export_chart_svg(
                            crate::report::pedigree::render_html(&report),
                            |timestamp| {
                                crate::report::pedigree::svg_file_name(&report.root_name, timestamp)
                            },
                        );
                    } else {
                        self.app.begin_pedigree_export(report);
                    }
                }
                Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
            }
        }
    }

    pub(super) fn build_pedigree_report(
        &self,
        root_id: &str,
        generations: usize,
        include_photos: bool,
    ) -> Result<crate::report::pedigree::PedigreeReport, String> {
        let root = self
            .tree
            .people
            .iter()
            .find(|person| person.id == root_id)
            .ok_or_else(|| "root person not found".to_string())?;
        let scene = crate::gui::layout::build_pedigree_scene(
            &self.tree,
            root_id,
            generations,
            self.tree_settings.surname_first,
        );
        let numbers = crate::model::pedigree::ahnentafel_numbers(&self.tree, root_id);
        let portraits = if include_photos {
            self.app.portrait_paths().unwrap_or_default()
        } else {
            HashMap::new()
        };
        let people = scene
            .nodes
            .iter()
            .filter_map(|node| {
                let person = self
                    .tree
                    .people
                    .iter()
                    .find(|person| person.id == node.person_id)?;
                let dates = self.dates.get(&person.id);
                Some(crate::report::pedigree::PedigreePerson {
                    person_id: person.id.clone(),
                    name: inspector::person_label(person, self.tree_settings.surname_first),
                    number: numbers.get(&person.id).copied(),
                    birth: dates
                        .and_then(|dates| dates.birth.clone())
                        .unwrap_or_default(),
                    birth_place: dates
                        .and_then(|dates| dates.birth_place.clone())
                        .unwrap_or_default(),
                    death: dates
                        .and_then(|dates| dates.death.clone())
                        .unwrap_or_default(),
                    death_place: dates
                        .and_then(|dates| dates.death_place.clone())
                        .unwrap_or_default(),
                    photo: portraits.get(&person.id).cloned(),
                })
            })
            .collect();
        Ok(crate::report::pedigree::PedigreeReport {
            title: crate::report::pedigree::TITLE.to_string(),
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            root_name: inspector::person_label(root, self.tree_settings.surname_first),
            generations,
            scene,
            people,
            show_places: true,
            include_photos,
        })
    }

    pub(super) fn open_family_sheet(&mut self) {
        self.family_sheet.open_with(self.family_choices());
    }

    pub(super) fn family_choices(&self) -> Vec<FamilyChoice> {
        self.tree
            .families
            .iter()
            .map(|family| {
                let partners: Vec<String> =
                    [family.husband_id.as_deref(), family.wife_id.as_deref()]
                        .into_iter()
                        .flatten()
                        .filter_map(|id| self.tree.people.iter().find(|person| person.id == id))
                        .map(|person| {
                            inspector::person_label(person, self.tree_settings.surname_first)
                        })
                        .collect();
                let label = if partners.is_empty() {
                    "Unnamed family".to_string()
                } else {
                    partners.join(" & ")
                };
                let children = self
                    .tree
                    .child_links
                    .iter()
                    .filter(|(family_id, _)| family_id == &family.id)
                    .count();
                let detail = match children {
                    1 => "1 child".to_string(),
                    count => format!("{count} children"),
                };
                FamilyChoice {
                    id: family.id.clone(),
                    label,
                    detail,
                }
            })
            .collect()
    }

    pub(super) fn show_family_sheet_window(&mut self, ctx: &egui::Context) {
        if !self.family_sheet.open {
            return;
        }
        if let Some(family_id) = family_sheet_ui::show(ctx, &mut self.family_sheet) {
            match self.build_family_sheet_report(&family_id) {
                Ok(report) => self.app.begin_family_sheet_export(report),
                Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
            }
        }
    }

    pub(super) fn build_family_sheet_report(
        &self,
        family_id: &str,
    ) -> Result<crate::report::family_group::FamilyGroupSheetReport, String> {
        let family = self
            .tree
            .families
            .iter()
            .find(|family| family.id == family_id)
            .ok_or_else(|| "family not found".to_string())?;
        let portraits = self.app.portrait_paths().unwrap_or_default();
        let husband = family
            .husband_id
            .as_deref()
            .and_then(|id| self.sheet_person("Husband", id, &portraits));
        let wife = family
            .wife_id
            .as_deref()
            .and_then(|id| self.sheet_person("Wife", id, &portraits));
        let family_label = match (&husband, &wife) {
            (Some(husband), Some(wife)) => format!("{} & {}", husband.name, wife.name),
            (Some(husband), None) => husband.name.clone(),
            (None, Some(wife)) => wife.name.clone(),
            (None, None) => "Unnamed family".to_string(),
        };
        let children = self
            .tree
            .child_links
            .iter()
            .filter(|(candidate, _)| candidate == family_id)
            .filter_map(|(_, child_id)| {
                let person = self
                    .tree
                    .people
                    .iter()
                    .find(|person| &person.id == child_id)?;
                let dates = self.dates.get(&person.id);
                Some(crate::report::family_group::FamilySheetChild {
                    person_id: person.id.clone(),
                    name: inspector::person_label(person, self.tree_settings.surname_first),
                    birth: dates
                        .and_then(|dates| dates.birth.clone())
                        .unwrap_or_default(),
                    birth_place: dates
                        .and_then(|dates| dates.birth_place.clone())
                        .unwrap_or_default(),
                    death: dates
                        .and_then(|dates| dates.death.clone())
                        .unwrap_or_default(),
                    death_place: dates
                        .and_then(|dates| dates.death_place.clone())
                        .unwrap_or_default(),
                })
            })
            .collect();
        let marriage = self.marriages.get(family_id);
        Ok(crate::report::family_group::FamilyGroupSheetReport {
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            family_label,
            husband,
            wife,
            marriage_date: marriage
                .and_then(|marriage| marriage.date.clone())
                .unwrap_or_default(),
            marriage_place: marriage
                .and_then(|marriage| marriage.place.clone())
                .unwrap_or_default(),
            children,
        })
    }

    fn sheet_person(
        &self,
        role: &str,
        person_id: &str,
        portraits: &HashMap<String, PathBuf>,
    ) -> Option<crate::report::family_group::FamilySheetPerson> {
        let person = self
            .tree
            .people
            .iter()
            .find(|person| person.id == person_id)?;
        let dates = self.dates.get(person_id);
        let facts = self
            .person_facts
            .get(person_id)
            .map(|facts| {
                facts
                    .iter()
                    .map(|fact| crate::report::family_group::FamilySheetFact {
                        label: fact.label.clone(),
                        date: fact.date.clone().unwrap_or_default(),
                        place: fact.place.clone().unwrap_or_default(),
                        value: fact.value.clone().unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(crate::report::family_group::FamilySheetPerson {
            role: role.to_string(),
            person_id: person.id.clone(),
            name: inspector::person_label(person, self.tree_settings.surname_first),
            birth: dates
                .and_then(|dates| dates.birth.clone())
                .unwrap_or_default(),
            birth_place: dates
                .and_then(|dates| dates.birth_place.clone())
                .unwrap_or_default(),
            death: dates
                .and_then(|dates| dates.death.clone())
                .unwrap_or_default(),
            death_place: dates
                .and_then(|dates| dates.death_place.clone())
                .unwrap_or_default(),
            parents: self.parent_names(person_id),
            facts,
            photo: portraits.get(person_id).cloned(),
        })
    }

    fn parent_names(&self, person_id: &str) -> Vec<String> {
        let mut names = Vec::new();
        for (family_id, child_id) in &self.tree.child_links {
            if child_id != person_id {
                continue;
            }
            let Some(family) = self
                .tree
                .families
                .iter()
                .find(|family| &family.id == family_id)
            else {
                continue;
            };
            for parent_id in [family.husband_id.as_deref(), family.wife_id.as_deref()]
                .into_iter()
                .flatten()
            {
                let Some(parent) = self
                    .tree
                    .people
                    .iter()
                    .find(|person| person.id == parent_id)
                else {
                    continue;
                };
                let name = inspector::person_label(parent, self.tree_settings.surname_first);
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        names
    }

    pub(super) fn open_individual_summary(&mut self) {
        let person = self
            .app
            .selected_person_id()
            .map(str::to_string)
            .or_else(|| self.tree_settings.root_person_id.clone())
            .or_else(|| self.tree.people.first().map(|person| person.id.clone()));
        self.individual_summary.open_with(person);
    }

    pub(super) fn show_individual_summary_window(&mut self, ctx: &egui::Context) {
        if !self.individual_summary.open {
            return;
        }
        if let Some(event) = individual_summary_ui::show(
            ctx,
            &mut self.individual_summary,
            &self.tree.people,
            self.tree_settings.surname_first,
        ) {
            let IndividualSummaryEvent {
                person_id,
                include_notes,
            } = event;
            match self.build_individual_summary_report(&person_id, include_notes) {
                Ok(report) => self.app.begin_individual_summary_export(report),
                Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
            }
        }
    }

    pub(super) fn build_individual_summary_report(
        &self,
        person_id: &str,
        include_notes: bool,
    ) -> Result<crate::report::individual_summary::IndividualSummaryReport, String> {
        let person = self
            .tree
            .people
            .iter()
            .find(|person| person.id == person_id)
            .ok_or_else(|| "person not found".to_string())?;
        let dates = self.dates.get(person_id);
        let links = inspector::connections(
            &self.tree,
            person_id,
            &self.marriages,
            self.tree_settings.surname_first,
        );
        let portrait = self
            .app
            .portrait_paths()
            .ok()
            .and_then(|portraits| portraits.get(person_id).cloned());
        let notes = include_notes
            .then(|| {
                self.rows
                    .iter()
                    .find(|row| row.id == person_id)
                    .map(|row| row.notes_text.clone())
            })
            .flatten()
            .filter(|notes| !notes.trim().is_empty());
        let facts = self
            .person_facts
            .get(person_id)
            .map(|facts| {
                facts
                    .iter()
                    .map(|fact| crate::report::individual_summary::SummaryFact {
                        label: fact.label.clone(),
                        date: fact.date.clone().unwrap_or_default(),
                        place: fact.place.clone().unwrap_or_default(),
                        value: fact.value.clone().unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let relatives = |items: &[inspector::Relative]| {
            items
                .iter()
                .map(|relative| self.summary_relative(relative))
                .collect()
        };
        Ok(crate::report::individual_summary::IndividualSummaryReport {
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            name: inspector::person_label(person, self.tree_settings.surname_first),
            photo: portrait,
            birth: dates
                .and_then(|dates| dates.birth.clone())
                .unwrap_or_default(),
            birth_place: dates
                .and_then(|dates| dates.birth_place.clone())
                .unwrap_or_default(),
            death: dates
                .and_then(|dates| dates.death.clone())
                .unwrap_or_default(),
            death_place: dates
                .and_then(|dates| dates.death_place.clone())
                .unwrap_or_default(),
            notes,
            facts,
            parents: relatives(&links.parents),
            spouses: relatives(&links.spouses),
            children: relatives(&links.children),
        })
    }

    fn summary_relative(
        &self,
        relative: &inspector::Relative,
    ) -> crate::report::individual_summary::SummaryRelative {
        let dates = self.dates.get(&relative.id);
        crate::report::individual_summary::SummaryRelative {
            name: relative.label.clone(),
            birth: dates
                .and_then(|dates| dates.birth.clone())
                .unwrap_or_default(),
            death: dates
                .and_then(|dates| dates.death.clone())
                .unwrap_or_default(),
            marriage_date: relative
                .marriage
                .as_ref()
                .and_then(|marriage| marriage.date.clone())
                .unwrap_or_default(),
            marriage_place: relative
                .marriage
                .as_ref()
                .and_then(|marriage| marriage.place.clone())
                .unwrap_or_default(),
        }
    }

    pub(super) fn open_individual_list(&mut self) {
        self.watch.mark_dirty();
        self.individual_list.open = true;
    }

    pub(super) fn individual_list_preview(&mut self) -> individual_list_ui::IndividualListPreview {
        let count = self.watch.visible(&self.rows).len();
        individual_list_ui::IndividualListPreview {
            count,
            columns: self.visible_people_columns().len(),
            filter: self.individual_list_filter(),
        }
    }

    pub(super) fn show_individual_list_window(&mut self, ctx: &egui::Context) {
        if !self.individual_list.open {
            return;
        }
        let preview = self.individual_list_preview();
        if individual_list_ui::show(ctx, &mut self.individual_list, &preview).is_some() {
            match self.build_individual_list_report() {
                Ok(report) => self.app.begin_individual_list_export(report),
                Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
            }
        }
    }

    pub(super) fn build_individual_list_report(
        &mut self,
    ) -> Result<crate::report::individual_list::IndividualListReport, String> {
        let columns = self.visible_people_columns();
        if columns.is_empty() {
            return Err("enable at least one people column".to_string());
        }
        let headings = columns
            .iter()
            .map(|column| crate::i18n::tr(column.label_key()).to_string())
            .collect();
        let rows = self
            .watch
            .visible(&self.rows)
            .into_iter()
            .map(|row| {
                columns
                    .iter()
                    .map(|column| crate::gui::watchlist::cell_value(row, *column))
                    .collect()
            })
            .collect();
        Ok(crate::report::individual_list::IndividualListReport {
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            filter: self.individual_list_filter(),
            columns: headings,
            rows,
        })
    }

    fn visible_people_columns(&self) -> Vec<crate::model::people_columns::PeopleColumn> {
        let mut columns: Vec<_> = self
            .config
            .people_columns
            .iter()
            .filter(|column| column.visible)
            .map(|column| column.column)
            .collect();
        if columns.is_empty() {
            columns = crate::model::people_columns::default_columns()
                .into_iter()
                .filter(|column| column.visible)
                .map(|column| column.column)
                .collect();
        }
        columns
    }

    fn individual_list_filter(&self) -> Vec<String> {
        let mut lines = Vec::new();
        let filter = self.watch.filter.trim();
        if !filter.is_empty() {
            lines.push(format!("Filter: {filter}"));
        }
        if let Some(criteria) = &self.watch.advanced {
            lines.extend(crate::model::person_search::describe_criteria(criteria));
        }
        lines
    }

    pub(super) fn open_ahnentafel_list(&mut self) {
        let root = self
            .app
            .selected_person_id()
            .map(str::to_string)
            .or_else(|| self.tree_settings.root_person_id.clone())
            .or_else(|| self.tree.people.first().map(|person| person.id.clone()));
        self.ahnentafel_list.open_with(root);
    }

    pub(super) fn show_ahnentafel_list_window(&mut self, ctx: &egui::Context) {
        if !self.ahnentafel_list.open {
            return;
        }
        if let Some(event) = ahnentafel_list_ui::show(
            ctx,
            &mut self.ahnentafel_list,
            &self.tree.people,
            self.tree_settings.surname_first,
        ) {
            match self.build_ahnentafel_list_report(&event.root_id, event.generations) {
                Ok(report) => self.app.begin_ahnentafel_list_export(report),
                Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
            }
        }
    }

    pub(super) fn build_ahnentafel_list_report(
        &self,
        root_id: &str,
        generations: usize,
    ) -> Result<crate::report::ahnentafel_list::AhnentafelListReport, String> {
        let root = self
            .tree
            .people
            .iter()
            .find(|person| person.id == root_id)
            .ok_or_else(|| "root person not found".to_string())?;
        let numbers = crate::model::pedigree::ahnentafel_numbers(&self.tree, root_id);
        let limit = 1u32.checked_shl(generations as u32).unwrap_or(u32::MAX);
        let mut entries: Vec<_> = self
            .tree
            .people
            .iter()
            .filter_map(|person| {
                let number = *numbers.get(&person.id)?;
                if number >= limit {
                    return None;
                }
                let dates = self.dates.get(&person.id);
                Some(crate::report::ahnentafel_list::AhnentafelEntry {
                    number,
                    generation: (u32::BITS - number.leading_zeros()) as usize,
                    name: inspector::person_label(person, self.tree_settings.surname_first),
                    birth: dates
                        .and_then(|dates| dates.birth.clone())
                        .unwrap_or_default(),
                    birth_place: dates
                        .and_then(|dates| dates.birth_place.clone())
                        .unwrap_or_default(),
                    death: dates
                        .and_then(|dates| dates.death.clone())
                        .unwrap_or_default(),
                    death_place: dates
                        .and_then(|dates| dates.death_place.clone())
                        .unwrap_or_default(),
                    marriages: self.list_marriages(&person.id),
                })
            })
            .collect();
        entries.sort_by_key(|entry| entry.number);
        Ok(crate::report::ahnentafel_list::AhnentafelListReport {
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            root_name: inspector::person_label(root, self.tree_settings.surname_first),
            generations,
            entries,
        })
    }

    pub(super) fn open_descendant_list(&mut self) {
        let root = self
            .app
            .selected_person_id()
            .map(str::to_string)
            .or_else(|| self.tree_settings.root_person_id.clone())
            .or_else(|| self.tree.people.first().map(|person| person.id.clone()));
        self.descendant_list.open_with(root);
    }

    pub(super) fn show_descendant_list_window(&mut self, ctx: &egui::Context) {
        if !self.descendant_list.open {
            return;
        }
        let targets: Vec<crate::db::Person> = if self.descendant_list.mode
            == crate::report::descendant_list::DescendantListMode::Direct
        {
            self.descendant_list
                .root_id
                .as_deref()
                .map(|root_id| {
                    crate::model::descendant_list::descendant_targets(&self.tree, root_id)
                        .into_iter()
                        .filter_map(|id| {
                            self.tree
                                .people
                                .iter()
                                .find(|person| person.id == id)
                                .cloned()
                        })
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        if let Some(event) = descendant_list_ui::show(
            ctx,
            &mut self.descendant_list,
            &self.tree.people,
            &targets,
            self.tree_settings.surname_first,
        ) {
            let DescendantListEvent {
                root_id,
                generations,
                mode,
                numbering,
                target_id,
            } = event;
            match self.build_descendant_list_report(
                &root_id,
                generations,
                mode,
                numbering,
                target_id.as_deref(),
            ) {
                Ok(report) => self.app.begin_descendant_list_export(report),
                Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
            }
        }
    }

    pub(super) fn build_descendant_list_report(
        &self,
        root_id: &str,
        generations: usize,
        mode: crate::report::descendant_list::DescendantListMode,
        numbering: crate::model::descendant_list::DescendantNumbering,
        target_id: Option<&str>,
    ) -> Result<crate::report::descendant_list::DescendantListReport, String> {
        use crate::report::descendant_list::DescendantListMode;
        let root = self
            .tree
            .people
            .iter()
            .find(|person| person.id == root_id)
            .ok_or_else(|| "root person not found".to_string())?;
        let numbers = match mode {
            DescendantListMode::Indented => crate::model::descendant_list::descendant_entries(
                &self.tree,
                root_id,
                generations,
                numbering,
            ),
            DescendantListMode::Direct => {
                let target_id = target_id.ok_or_else(|| "select a descendant".to_string())?;
                crate::model::descendant_list::direct_line(
                    &self.tree, root_id, target_id, numbering,
                )
                .ok_or_else(|| "selected person is not a descendant of the root".to_string())?
            }
        };
        let target_name = (mode == DescendantListMode::Direct)
            .then(|| {
                target_id
                    .and_then(|id| self.tree.people.iter().find(|person| person.id == id))
                    .map(|person| inspector::person_label(person, self.tree_settings.surname_first))
            })
            .flatten();
        let entries = numbers
            .into_iter()
            .filter_map(|entry| {
                let person = self
                    .tree
                    .people
                    .iter()
                    .find(|person| person.id == entry.person_id)?;
                let dates = self.dates.get(&person.id);
                Some(crate::report::descendant_list::DescendantEntry {
                    number: entry.number,
                    depth: entry.depth,
                    name: inspector::person_label(person, self.tree_settings.surname_first),
                    birth: dates
                        .and_then(|dates| dates.birth.clone())
                        .unwrap_or_default(),
                    birth_place: dates
                        .and_then(|dates| dates.birth_place.clone())
                        .unwrap_or_default(),
                    death: dates
                        .and_then(|dates| dates.death.clone())
                        .unwrap_or_default(),
                    death_place: dates
                        .and_then(|dates| dates.death_place.clone())
                        .unwrap_or_default(),
                    marriages: self.list_marriages(&person.id),
                })
            })
            .collect();
        Ok(crate::report::descendant_list::DescendantListReport {
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            root_name: inspector::person_label(root, self.tree_settings.surname_first),
            target_name,
            generations,
            mode,
            numbering,
            entries,
        })
    }

    /// Marriage lines for list reports: one per spouse family.
    fn list_marriages(&self, person_id: &str) -> Vec<crate::report::list_entry::ListMarriage> {
        let mut marriages = Vec::new();
        for family in &self.tree.families {
            let is_spouse = family.husband_id.as_deref() == Some(person_id)
                || family.wife_id.as_deref() == Some(person_id);
            if !is_spouse {
                continue;
            }
            let other_id = if family.husband_id.as_deref() == Some(person_id) {
                family.wife_id.as_deref()
            } else {
                family.husband_id.as_deref()
            };
            let Some(spouse) = other_id.and_then(|id| {
                self.tree
                    .people
                    .iter()
                    .find(|person| person.id == id)
                    .map(|person| inspector::person_label(person, self.tree_settings.surname_first))
            }) else {
                continue;
            };
            let info = self.marriages.get(&family.id);
            marriages.push(crate::report::list_entry::ListMarriage {
                spouse,
                date: info.and_then(|info| info.date.clone()).unwrap_or_default(),
                place: info.and_then(|info| info.place.clone()).unwrap_or_default(),
            });
        }
        marriages
    }

    pub(super) fn open_kinship_report(&mut self) {
        let subject = self
            .app
            .selected_person_id()
            .map(str::to_string)
            .or_else(|| self.tree_settings.root_person_id.clone())
            .or_else(|| self.tree.people.first().map(|person| person.id.clone()));
        self.kinship_report.open_with(subject);
    }

    pub(super) fn show_kinship_report_window(&mut self, ctx: &egui::Context) {
        if !self.kinship_report.open {
            return;
        }
        if let Some(event) = kinship_report_ui::show(
            ctx,
            &mut self.kinship_report,
            &self.tree.people,
            self.tree_settings.surname_first,
        ) {
            match self.build_kinship_report(&event.subject_id, event.only_relatives) {
                Ok(report) => self.app.begin_kinship_report_export(report),
                Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
            }
        }
    }

    pub(super) fn build_kinship_report(
        &self,
        subject_id: &str,
        only_relatives: bool,
    ) -> Result<crate::report::kinship::KinshipReport, String> {
        let subject = self
            .tree
            .people
            .iter()
            .find(|person| person.id == subject_id)
            .ok_or_else(|| "subject person not found".to_string())?;
        let mut rows: Vec<(bool, String, crate::report::kinship::KinshipRow)> = Vec::new();
        for person in &self.tree.people {
            if person.id == subject_id {
                continue;
            }
            let Some(kinship) = crate::model::relationship::relationship_to_root(
                &self.tree, subject_id, &person.id,
            ) else {
                continue;
            };
            let unrelated = matches!(kinship, crate::model::relationship::Kinship::Unrelated);
            if only_relatives && unrelated {
                continue;
            }
            let relationship = kinship.label();
            let dates = self.dates.get(&person.id);
            rows.push((
                unrelated,
                relationship.clone(),
                crate::report::kinship::KinshipRow {
                    name: inspector::person_label(person, self.tree_settings.surname_first),
                    relationship,
                    birth: dates
                        .and_then(|dates| dates.birth.clone())
                        .unwrap_or_default(),
                    birth_place: dates
                        .and_then(|dates| dates.birth_place.clone())
                        .unwrap_or_default(),
                    death: dates
                        .and_then(|dates| dates.death.clone())
                        .unwrap_or_default(),
                    death_place: dates
                        .and_then(|dates| dates.death_place.clone())
                        .unwrap_or_default(),
                },
            ));
        }
        rows.sort_by(|left, right| {
            left.0
                .cmp(&right.0)
                .then_with(|| left.1.to_lowercase().cmp(&right.1.to_lowercase()))
                .then_with(|| left.2.name.to_lowercase().cmp(&right.2.name.to_lowercase()))
        });
        Ok(crate::report::kinship::KinshipReport {
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            subject_name: inspector::person_label(subject, self.tree_settings.surname_first),
            only_relatives,
            rows: rows.into_iter().map(|(_, _, row)| row).collect(),
        })
    }

    pub(super) fn build_relationship_report(
        &self,
        from_id: &str,
        to_id: &str,
    ) -> Result<crate::report::relationship::RelationshipReport, String> {
        use crate::model::relationship::PathKind;
        let from = self
            .tree
            .people
            .iter()
            .find(|person| person.id == from_id)
            .ok_or_else(|| "first person not found".to_string())?;
        let to = self
            .tree
            .people
            .iter()
            .find(|person| person.id == to_id)
            .ok_or_else(|| "second person not found".to_string())?;
        let result = crate::model::relationship::relationship_between(&self.tree, from_id, to_id)
            .ok_or_else(|| "no relationship result".to_string())?;
        let hops = result
            .path
            .iter()
            .map(|step| crate::report::relationship::RelationshipHop {
                relation: crate::i18n::tr(match step.kind {
                    PathKind::Parent => "calculator.parent_step",
                    PathKind::Child => "calculator.child_step",
                    PathKind::Spouse => "calculator.spouse_step",
                })
                .to_string(),
                person: self
                    .tree
                    .people
                    .iter()
                    .find(|person| person.id == step.to_person_id)
                    .map(|person| inspector::person_label(person, self.tree_settings.surname_first))
                    .unwrap_or_default(),
            })
            .collect();
        let common_ancestor = result
            .common_ancestor
            .as_deref()
            .and_then(|id| self.tree.people.iter().find(|person| person.id == id))
            .map(|person| inspector::person_label(person, self.tree_settings.surname_first));
        Ok(crate::report::relationship::RelationshipReport {
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            from_name: inspector::person_label(from, self.tree_settings.surname_first),
            to_name: inspector::person_label(to, self.tree_settings.surname_first),
            kinship: result.kinship.label(),
            common_ancestor,
            hops,
        })
    }

    pub(super) fn open_calendar_report(&mut self) {
        self.calendar_report.open_with();
    }

    pub(super) fn show_calendar_report_window(&mut self, ctx: &egui::Context) {
        if !self.calendar_report.open {
            return;
        }
        if let Some(event) = calendar_report_ui::show(ctx, &mut self.calendar_report) {
            match self.build_calendar_report(event.mode, event.year) {
                Ok(report) => self.app.begin_calendar_report_export(report),
                Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
            }
        }
    }

    pub(super) fn build_calendar_report(
        &self,
        mode: crate::report::calendar::CalendarMode,
        year: i32,
    ) -> Result<crate::report::calendar::CalendarReport, String> {
        let today = crate::model::date_calc::to_naive(&crate::model::date_calc::today())
            .ok_or_else(|| "today is out of range".to_string())?;
        self.build_calendar_report_at(mode, year, today)
    }

    pub(super) fn build_calendar_report_at(
        &self,
        mode: crate::report::calendar::CalendarMode,
        year: i32,
        today: chrono::NaiveDate,
    ) -> Result<crate::report::calendar::CalendarReport, String> {
        use crate::model::calendar::{CalendarEventKind, upcoming};
        use crate::report::calendar::{CalendarEntry, CalendarMode};
        let events = self.calendar_events();
        let range_label = match mode {
            CalendarMode::Year => format!("Year {year}"),
            _ => format!(
                "Upcoming 12 months from {}",
                crate::model::date::format_parts(crate::model::date_calc::from_naive(today))
            ),
        };
        let (entries, year_events) = match mode {
            CalendarMode::Birthdays | CalendarMode::Anniversaries => {
                let kind = match mode {
                    CalendarMode::Birthdays => CalendarEventKind::Birth,
                    _ => CalendarEventKind::Marriage,
                };
                let filtered: Vec<_> = events
                    .into_iter()
                    .filter(|event| event.kind == kind)
                    .collect();
                let entries = upcoming(&filtered, today, 12)
                    .into_iter()
                    .filter_map(|(occurrence, index)| {
                        let event = filtered.get(index)?;
                        Some(CalendarEntry {
                            date: crate::model::date::format_parts(
                                crate::model::date_calc::from_naive(occurrence),
                            ),
                            names: event.people.join(" & "),
                            years: Some(event.years_at(occurrence)),
                            place: event.place.clone(),
                        })
                    })
                    .collect();
                (entries, Vec::new())
            }
            CalendarMode::Year => {
                let mut year_events: Vec<_> = events
                    .into_iter()
                    .filter(|event| event.year <= year)
                    .collect();
                year_events.sort_by(|left, right| {
                    left.month
                        .cmp(&right.month)
                        .then_with(|| left.day.cmp(&right.day))
                        .then_with(|| left.kind.rank().cmp(&right.kind.rank()))
                        .then_with(|| {
                            left.people
                                .join(" ")
                                .to_lowercase()
                                .cmp(&right.people.join(" ").to_lowercase())
                        })
                });
                (Vec::new(), year_events)
            }
        };
        Ok(crate::report::calendar::CalendarReport {
            mode,
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            range_label,
            year: (mode == CalendarMode::Year).then_some(year),
            entries,
            events: year_events,
        })
    }

    fn calendar_events(&self) -> Vec<crate::model::calendar::CalendarEvent> {
        use crate::model::calendar::{CalendarEvent, CalendarEventKind};
        let mut events = Vec::new();
        for person in &self.tree.people {
            let name = inspector::person_label(person, self.tree_settings.surname_first);
            let dates = self.dates.get(&person.id);
            if let Some(parts) = dates
                .and_then(|dates| dates.birth.as_deref())
                .and_then(exact_calendar_date)
            {
                events.push(CalendarEvent {
                    kind: CalendarEventKind::Birth,
                    month: parts.month.unwrap_or(1),
                    day: parts.day.unwrap_or(1),
                    year: parts.year,
                    people: vec![name.clone()],
                    place: dates
                        .and_then(|dates| dates.birth_place.clone())
                        .unwrap_or_default(),
                });
            }
            if let Some(parts) = dates
                .and_then(|dates| dates.death.as_deref())
                .and_then(exact_calendar_date)
            {
                events.push(CalendarEvent {
                    kind: CalendarEventKind::Death,
                    month: parts.month.unwrap_or(1),
                    day: parts.day.unwrap_or(1),
                    year: parts.year,
                    people: vec![name],
                    place: dates
                        .and_then(|dates| dates.death_place.clone())
                        .unwrap_or_default(),
                });
            }
        }
        for family in &self.tree.families {
            let Some(info) = self.marriages.get(&family.id) else {
                continue;
            };
            let Some(parts) = info.date.as_deref().and_then(exact_calendar_date) else {
                continue;
            };
            let people: Vec<String> = [family.husband_id.as_deref(), family.wife_id.as_deref()]
                .into_iter()
                .flatten()
                .filter_map(|id| self.tree.people.iter().find(|person| person.id == id))
                .map(|person| inspector::person_label(person, self.tree_settings.surname_first))
                .collect();
            if people.is_empty() {
                continue;
            }
            events.push(CalendarEvent {
                kind: CalendarEventKind::Marriage,
                month: parts.month.unwrap_or(1),
                day: parts.day.unwrap_or(1),
                year: parts.year,
                people,
                place: info.place.clone().unwrap_or_default(),
            });
        }
        events
    }

    pub(super) fn open_timeline(&mut self) {
        let groups = self.app.list_groups().unwrap_or_else(|message| {
            self.app.set_status(UiStatus::Error(message));
            Vec::new()
        });
        let person = self
            .app
            .selected_person_id()
            .map(str::to_string)
            .or_else(|| self.tree_settings.root_person_id.clone())
            .or_else(|| self.tree.people.first().map(|person| person.id.clone()));
        self.timeline.open_with(person, groups);
    }

    pub(super) fn show_timeline_window(&mut self, ctx: &egui::Context) {
        if !self.timeline.open {
            return;
        }
        if let Some(event) = timeline_ui::show(
            ctx,
            &mut self.timeline,
            &self.tree.people,
            self.tree_settings.surname_first,
        ) {
            match self.build_timeline_report(
                event.mode,
                event.person_id.as_deref(),
                event.group_id.as_deref(),
            ) {
                Ok(report) => self.app.begin_timeline_export(report),
                Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
            }
        }
    }

    pub(super) fn build_timeline_report(
        &self,
        mode: crate::report::timeline::TimelineMode,
        person_id: Option<&str>,
        group_id: Option<&str>,
    ) -> Result<crate::report::timeline::TimelineReport, String> {
        use crate::report::timeline::TimelineMode;
        let (subject_name, member_ids) = match mode {
            TimelineMode::Person => {
                let person_id = person_id.ok_or_else(|| "select a person".to_string())?;
                let person = self
                    .tree
                    .people
                    .iter()
                    .find(|person| person.id == person_id)
                    .ok_or_else(|| "person not found".to_string())?;
                (
                    inspector::person_label(person, self.tree_settings.surname_first),
                    vec![person.id.clone()],
                )
            }
            TimelineMode::Group => {
                let group_id = group_id.ok_or_else(|| "select a group".to_string())?;
                let groups = self.app.list_groups()?;
                let group = groups
                    .iter()
                    .find(|group| group.id == group_id)
                    .ok_or_else(|| "group not found".to_string())?;
                let member_ids = match &group.rule {
                    Some(rule) => crate::gui::groups::rule_members(&self.rows, rule)
                        .into_iter()
                        .map(|member| member.person_id)
                        .collect(),
                    None => self
                        .app
                        .list_group_members(&group.id, self.tree_settings.surname_first)?
                        .into_iter()
                        .map(|member| member.person_id)
                        .collect(),
                };
                (group.name.clone(), member_ids)
            }
        };
        Ok(crate::report::timeline::TimelineReport {
            mode,
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            subject_name,
            entries: self.timeline_entries(&member_ids, mode),
        })
    }

    fn timeline_entries(
        &self,
        member_ids: &[String],
        mode: crate::report::timeline::TimelineMode,
    ) -> Vec<crate::report::timeline::TimelineEntry> {
        use crate::report::timeline::{TimelineEntry, TimelineMode};
        let merge = mode == TimelineMode::Group;
        let mut entries = Vec::new();
        let mut index = HashMap::new();
        for person_id in member_ids {
            let Some(person) = self
                .tree
                .people
                .iter()
                .find(|person| person.id == *person_id)
            else {
                continue;
            };
            let name = inspector::person_label(person, self.tree_settings.surname_first);
            let dates = self.dates.get(person_id);
            let birth = dates.and_then(|dates| dates.birth.clone());
            if let Some(date) = dates.and_then(|dates| dates.birth.clone()) {
                push_timeline(
                    &mut entries,
                    &mut index,
                    format!("birth:{person_id}"),
                    TimelineEntry {
                        date,
                        person: name.clone(),
                        event: "Birth".to_string(),
                        detail: String::new(),
                        place: dates
                            .and_then(|dates| dates.birth_place.clone())
                            .unwrap_or_default(),
                        age: None,
                    },
                    merge,
                );
            }
            if let Some(date) = dates.and_then(|dates| dates.death.clone()) {
                push_timeline(
                    &mut entries,
                    &mut index,
                    format!("death:{person_id}"),
                    TimelineEntry {
                        age: timeline_age(birth.as_deref(), &date),
                        date,
                        person: name.clone(),
                        event: "Death".to_string(),
                        detail: String::new(),
                        place: dates
                            .and_then(|dates| dates.death_place.clone())
                            .unwrap_or_default(),
                    },
                    merge,
                );
            }
            for family in &self.tree.families {
                let is_spouse = family.husband_id.as_deref() == Some(person_id.as_str())
                    || family.wife_id.as_deref() == Some(person_id.as_str());
                if !is_spouse {
                    continue;
                }
                let other_id = if family.husband_id.as_deref() == Some(person_id.as_str()) {
                    family.wife_id.as_deref()
                } else {
                    family.husband_id.as_deref()
                };
                let spouse = other_id
                    .and_then(|id| {
                        self.tree
                            .people
                            .iter()
                            .find(|person| person.id == id)
                            .map(|person| {
                                inspector::person_label(person, self.tree_settings.surname_first)
                            })
                    })
                    .unwrap_or_default();
                let info = self.marriages.get(&family.id);
                let date = info.and_then(|info| info.date.clone()).unwrap_or_default();
                let detail = if spouse.is_empty() {
                    String::new()
                } else {
                    format!("Spouse: {spouse}")
                };
                push_timeline(
                    &mut entries,
                    &mut index,
                    format!("family:{}", family.id),
                    TimelineEntry {
                        age: timeline_age(birth.as_deref(), &date),
                        date,
                        person: name.clone(),
                        event: "Marriage".to_string(),
                        detail,
                        place: info.and_then(|info| info.place.clone()).unwrap_or_default(),
                    },
                    merge,
                );
            }
            for fact in self.person_facts.get(person_id).into_iter().flatten() {
                let date = fact.date.clone().unwrap_or_default();
                push_timeline(
                    &mut entries,
                    &mut index,
                    format!("event:{}", fact.event_id),
                    TimelineEntry {
                        age: timeline_age(birth.as_deref(), &date),
                        date,
                        person: name.clone(),
                        event: fact.label.clone(),
                        detail: fact_detail(fact),
                        place: fact.place.clone().unwrap_or_default(),
                    },
                    merge,
                );
            }
        }
        entries.sort_by(|left, right| {
            let left_key = crate::model::timeline::date_sort_key(&left.date);
            let right_key = crate::model::timeline::date_sort_key(&right.date);
            match (left_key, right_key) {
                (Some(left_key), Some(right_key)) => left_key.cmp(&right_key),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            }
            .then_with(|| left.event.to_lowercase().cmp(&right.event.to_lowercase()))
            .then_with(|| left.person.to_lowercase().cmp(&right.person.to_lowercase()))
        });
        entries
    }

    pub(super) fn open_administrative_lists(&mut self) {
        self.administrative_lists.open_with();
    }

    pub(super) fn show_administrative_lists_window(&mut self, ctx: &egui::Context) {
        if !self.administrative_lists.open {
            return;
        }
        if let Some(mode) = administrative_lists_ui::show(ctx, &mut self.administrative_lists) {
            match self.build_administrative_report(mode) {
                Ok(report) => self.app.begin_administrative_list_export(report),
                Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
            }
        }
    }

    pub(super) fn build_administrative_report(
        &self,
        mode: crate::report::administrative::AdministrativeMode,
    ) -> Result<crate::report::administrative::AdministrativeReport, String> {
        use crate::report::administrative::AdministrativeReport;
        let tree_name = self.tree_name();
        let generated_at =
            crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string());
        match mode {
            crate::report::administrative::AdministrativeMode::Places => {
                let rows = self
                    .app
                    .list_places()?
                    .into_iter()
                    .map(|place| crate::report::administrative::PlaceRow {
                        name: place.name,
                        events: place.event_count,
                        coordinates: coordinates_text(place.latitude, place.longitude),
                    })
                    .collect();
                Ok(AdministrativeReport::Places {
                    tree_name,
                    generated_at,
                    rows,
                })
            }
            crate::report::administrative::AdministrativeMode::Sources => {
                let rows = self
                    .app
                    .list_source_overviews()?
                    .into_iter()
                    .map(|source| crate::report::administrative::SourceRow {
                        title: source.title,
                        author: source.author.unwrap_or_default(),
                        publication: source.publication.unwrap_or_default(),
                        citations: source.citation_count,
                        repositories: source.repositories,
                    })
                    .collect();
                Ok(AdministrativeReport::Sources {
                    tree_name,
                    generated_at,
                    rows,
                })
            }
            crate::report::administrative::AdministrativeMode::Repositories => {
                let rows = self
                    .app
                    .list_repositories()?
                    .into_iter()
                    .map(|repository| crate::report::administrative::RepositoryRow {
                        name: repository.name,
                        address: repository.address.unwrap_or_default(),
                        sources: repository.source_count,
                    })
                    .collect();
                Ok(AdministrativeReport::Repositories {
                    tree_name,
                    generated_at,
                    rows,
                })
            }
            crate::report::administrative::AdministrativeMode::Statistics => {
                let stats = self.app.tree_statistics()?;
                Ok(AdministrativeReport::Statistics {
                    tree_name,
                    generated_at,
                    sections: self.statistics_sections(&stats),
                })
            }
        }
    }

    fn statistics_sections(
        &self,
        stats: &crate::db::statistics::TreeStatistics,
    ) -> Vec<crate::report::administrative::StatisticSection> {
        use crate::report::administrative::{StatisticRow, StatisticSection};
        let metric = |label: &str, value: i64| StatisticRow {
            label: label.to_string(),
            value: value.to_string(),
        };
        let records = StatisticSection {
            title: "Records".to_string(),
            rows: vec![
                metric("People", stats.people),
                metric("Families", stats.families),
                metric("Child links", stats.children),
                metric("Events", stats.events),
                metric("Places", stats.places),
                metric("Sources", stats.sources),
                metric("Citations", stats.citations),
                metric("Repositories", stats.repositories),
                metric("Media", stats.media),
                metric("Notes", stats.notes),
                metric("Tasks", stats.tasks),
                metric("Groups", stats.groups),
                metric("Labels", stats.labels),
                metric("Albums", stats.albums),
                metric("Associations", stats.associations),
                metric("Bookmarks", stats.bookmarks),
            ],
        };

        let mut males = 0i64;
        let mut females = 0i64;
        let mut unknown = 0i64;
        let mut birth_date = 0i64;
        let mut birth_place = 0i64;
        let mut death_date = 0i64;
        let mut death_place = 0i64;
        let mut no_parents = 0i64;
        let mut no_spouses = 0i64;
        let mut no_children = 0i64;
        let parented: std::collections::HashSet<&str> = self
            .tree
            .child_links
            .iter()
            .map(|(_, child)| child.as_str())
            .collect();
        let mut spoused: std::collections::HashSet<&str> = std::collections::HashSet::new();
        let mut with_children: std::collections::HashSet<&str> = std::collections::HashSet::new();
        for family in &self.tree.families {
            for spouse in [family.husband_id.as_deref(), family.wife_id.as_deref()]
                .into_iter()
                .flatten()
            {
                spoused.insert(spouse);
            }
        }
        for (family_id, _) in &self.tree.child_links {
            let Some(family) = self
                .tree
                .families
                .iter()
                .find(|family| &family.id == family_id)
            else {
                continue;
            };
            for spouse in [family.husband_id.as_deref(), family.wife_id.as_deref()]
                .into_iter()
                .flatten()
            {
                with_children.insert(spouse);
            }
        }
        for person in &self.tree.people {
            match person.gender.as_str() {
                "M" => males += 1,
                "F" => females += 1,
                _ => unknown += 1,
            }
            let dates = self.dates.get(&person.id);
            if dates
                .and_then(|dates| dates.birth.as_deref())
                .is_some_and(|value| !value.trim().is_empty())
            {
                birth_date += 1;
            }
            if dates
                .and_then(|dates| dates.birth_place.as_deref())
                .is_some_and(|value| !value.trim().is_empty())
            {
                birth_place += 1;
            }
            if dates
                .and_then(|dates| dates.death.as_deref())
                .is_some_and(|value| !value.trim().is_empty())
            {
                death_date += 1;
            }
            if dates
                .and_then(|dates| dates.death_place.as_deref())
                .is_some_and(|value| !value.trim().is_empty())
            {
                death_place += 1;
            }
            if !parented.contains(person.id.as_str()) {
                no_parents += 1;
            }
            if !spoused.contains(person.id.as_str()) {
                no_spouses += 1;
            }
            if !with_children.contains(person.id.as_str()) {
                no_children += 1;
            }
        }
        let people = StatisticSection {
            title: "People".to_string(),
            rows: vec![
                metric("Total people", stats.people),
                metric("Male", males),
                metric("Female", females),
                metric("Unknown gender", unknown),
                metric("With birth date", birth_date),
                metric("With birth place", birth_place),
                metric("With death date", death_date),
                metric("With death place", death_place),
                metric("Without parents", no_parents),
                metric("Without spouse", no_spouses),
                metric("Without children", no_children),
            ],
        };
        let event_types = StatisticSection {
            title: "Event types".to_string(),
            rows: stats
                .event_types
                .iter()
                .map(|(label, count)| StatisticRow {
                    label: label.clone(),
                    value: count.to_string(),
                })
                .collect(),
        };
        vec![records, people, event_types]
    }

    pub(super) fn open_cleanup_reports(&mut self) {
        self.cleanup_report.open_with();
    }

    pub(super) fn show_cleanup_report_window(&mut self, ctx: &egui::Context) {
        if !self.cleanup_report.open {
            return;
        }
        if let Some(mode) = cleanup_report_ui::show(ctx, &mut self.cleanup_report) {
            match self.build_cleanup_report(mode) {
                Ok(report) => self.app.begin_cleanup_report_export(report),
                Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
            }
        }
    }

    pub(super) fn open_audit_report(&mut self) {
        self.audit_report.open = true;
        self.reload_audit_report();
    }

    pub(super) fn show_audit_report(&mut self, ctx: &egui::Context) {
        if !self.audit_report.open {
            return;
        }
        match audit_report_ui::show(ctx, &mut self.audit_report) {
            Some(AuditReportEvent::Apply(filter)) => self.load_audit_report(filter),
            Some(AuditReportEvent::Export(filter, format)) => {
                let tree_name = self.tree_name();
                self.app.begin_audit_log_export(filter, tree_name, format);
            }
            None => {}
        }
    }

    fn reload_audit_report(&mut self) {
        match self.audit_report.filter() {
            Ok(filter) => self.load_audit_report(filter),
            Err(error) => self.audit_report.error = Some(error.to_string()),
        }
    }

    fn load_audit_report(&mut self, filter: AuditFilter) {
        match self
            .app
            .load_audit_logs(&filter, crate::gui::audit_report::preview_limit())
        {
            Ok((rows, total)) => {
                self.audit_report.rows = rows;
                self.audit_report.total = total;
                self.audit_report.error = None;
            }
            Err(error) => self.audit_report.error = Some(error.to_string()),
        }
    }

    pub(super) fn build_cleanup_report(
        &self,
        mode: crate::report::cleanup::CleanupMode,
    ) -> Result<crate::report::cleanup::CleanupReport, String> {
        use crate::report::cleanup::{CleanupMode, CleanupReport};
        let tree_name = self.tree_name();
        let generated_at =
            crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string());
        match mode {
            CleanupMode::Duplicates => {
                let rows = crate::model::duplicates::find_all_duplicates(&self.tree, &self.dates)
                    .into_iter()
                    .map(|pair| {
                        let (first_name, first_vitals) = self.cleanup_person(&pair.first_id);
                        let (second_name, second_vitals) = self.cleanup_person(&pair.second_id);
                        crate::report::cleanup::DuplicateRow {
                            first_name,
                            first_vitals,
                            second_name,
                            second_vitals,
                            score: pair.score,
                            reasons: pair
                                .reasons
                                .iter()
                                .map(|reason| reason.label())
                                .collect::<Vec<_>>()
                                .join(", "),
                        }
                    })
                    .collect();
                Ok(CleanupReport::Duplicates {
                    tree_name,
                    generated_at,
                    rows,
                })
            }
            CleanupMode::MissingInformation => {
                let dismissed = self.app.list_problem_dismissals()?;
                let alerts =
                    crate::model::problems::detect(&self.tree, &self.dates, &self.marriages);
                let mut rows: Vec<(
                    crate::model::problems::ProblemSeverity,
                    String,
                    crate::report::cleanup::MissingRow,
                )> = alerts
                    .into_iter()
                    .filter(|alert| !dismissed.contains(&alert.key))
                    .map(|alert| {
                        let person = self
                            .tree
                            .people
                            .iter()
                            .find(|person| person.id == alert.person_id)
                            .map(|person| {
                                inspector::person_label(person, self.tree_settings.surname_first)
                            })
                            .unwrap_or_default();
                        let related = alert
                            .related_person_id
                            .as_deref()
                            .and_then(|id| self.tree.people.iter().find(|person| person.id == id))
                            .map(|person| {
                                inspector::person_label(person, self.tree_settings.surname_first)
                            })
                            .unwrap_or_default();
                        (
                            alert.severity,
                            person.to_lowercase(),
                            crate::report::cleanup::MissingRow {
                                person,
                                problem: crate::i18n::tr(alert.kind.label_key()).to_string(),
                                severity: crate::i18n::tr(alert.severity.label_key()).to_string(),
                                details: alert.details.join(" \u{00b7} "),
                                related,
                            },
                        )
                    })
                    .collect();
                rows.sort_by(|left, right| {
                    left.0
                        .cmp(&right.0)
                        .then_with(|| left.1.cmp(&right.1))
                        .then_with(|| left.2.problem.cmp(&right.2.problem))
                });
                Ok(CleanupReport::MissingInformation {
                    tree_name,
                    generated_at,
                    rows: rows.into_iter().map(|(_, _, row)| row).collect(),
                })
            }
        }
    }

    fn cleanup_person(&self, person_id: &str) -> (String, String) {
        let Some(person) = self
            .tree
            .people
            .iter()
            .find(|person| person.id == person_id)
        else {
            return (String::new(), String::new());
        };
        let name = inspector::person_label(person, self.tree_settings.surname_first);
        let dates = self.dates.get(person_id);
        let mut parts = Vec::new();
        if let Some(date) = dates.and_then(|dates| dates.birth.as_deref()) {
            let place = dates
                .and_then(|dates| dates.birth_place.as_deref())
                .unwrap_or_default();
            parts.push(format!(
                "b. {}",
                crate::report::list_entry::event_cell(date, place)
            ));
        }
        if let Some(date) = dates.and_then(|dates| dates.death.as_deref()) {
            let place = dates
                .and_then(|dates| dates.death_place.as_deref())
                .unwrap_or_default();
            parts.push(format!(
                "d. {}",
                crate::report::list_entry::event_cell(date, place)
            ));
        }
        (name, parts.join(" \u{00b7} "))
    }

    pub(super) fn open_fan_chart(&mut self) {
        let root = self
            .app
            .selected_person_id()
            .map(str::to_string)
            .or_else(|| self.tree_settings.root_person_id.clone())
            .or_else(|| self.tree.people.first().map(|person| person.id.clone()));
        self.fan_chart.open_with(root);
    }

    pub(super) fn show_fan_chart_window(&mut self, ctx: &egui::Context) {
        if !self.fan_chart.open {
            return;
        }
        if let Some(event) = fan_chart_ui::show(
            ctx,
            &mut self.fan_chart,
            &self.tree.people,
            self.tree_settings.surname_first,
        ) {
            match self.build_fan_chart_report(
                &event.root_id,
                event.generations,
                event.span_degrees,
                event.start_angle,
            ) {
                Ok(report) => {
                    if event.svg {
                        self.export_chart_svg(
                            crate::report::fan_chart::render_html(&report),
                            |timestamp| {
                                crate::report::fan_chart::svg_file_name(
                                    &report.root_name,
                                    timestamp,
                                )
                            },
                        );
                    } else {
                        self.app.begin_fan_chart_export(report);
                    }
                }
                Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
            }
        }
    }

    pub(super) fn build_fan_chart_report(
        &self,
        root_id: &str,
        generations: usize,
        span_degrees: f64,
        start_angle: f64,
    ) -> Result<crate::report::fan_chart::FanChartReport, String> {
        use crate::report::fan_chart::{FanChartPerson, FanChartReport};
        let root = self
            .tree
            .people
            .iter()
            .find(|person| person.id == root_id)
            .ok_or_else(|| "root person not found".to_string())?;
        let numbers = crate::model::pedigree::ahnentafel_numbers(&self.tree, root_id);
        let limit = 1u32.checked_shl(generations as u32).unwrap_or(u32::MAX);
        let people = self
            .tree
            .people
            .iter()
            .filter_map(|person| {
                let number = *numbers.get(&person.id)?;
                if number >= limit {
                    return None;
                }
                let dates = self.dates.get(&person.id);
                Some(FanChartPerson {
                    number,
                    name: inspector::person_label(person, self.tree_settings.surname_first),
                    short_name: crate::model::name::short_name(
                        &person.given_name,
                        &person.surname,
                        self.tree_settings.surname_first,
                    ),
                    surname: person.surname.trim().to_string(),
                    birth_year: crate::model::person_search::year_of(
                        dates.and_then(|dates| dates.birth.as_deref()),
                    ),
                    death_year: crate::model::person_search::year_of(
                        dates.and_then(|dates| dates.death.as_deref()),
                    ),
                })
            })
            .collect();
        Ok(FanChartReport {
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            root_name: inspector::person_label(root, self.tree_settings.surname_first),
            generations,
            span_degrees,
            start_angle,
            people,
        })
    }

    pub(super) fn open_hourglass_chart(&mut self) {
        let root = self
            .app
            .selected_person_id()
            .map(str::to_string)
            .or_else(|| self.tree_settings.root_person_id.clone())
            .or_else(|| self.tree.people.first().map(|person| person.id.clone()));
        self.hourglass_chart.open_with(root);
    }

    pub(super) fn show_hourglass_chart_window(&mut self, ctx: &egui::Context) {
        if !self.hourglass_chart.open {
            return;
        }
        if let Some(event) = hourglass_chart_ui::show(
            ctx,
            &mut self.hourglass_chart,
            &self.tree.people,
            self.tree_settings.surname_first,
        ) {
            match self.build_combined_chart_report(
                event.mode,
                &event.root_id,
                event.ancestor_generations,
                event.descendant_generations,
            ) {
                Ok(report) => {
                    if event.svg {
                        self.export_chart_svg(
                            crate::report::hourglass::render_html(&report),
                            |timestamp| {
                                crate::report::hourglass::svg_file_name(
                                    report.mode,
                                    &report.root_name,
                                    timestamp,
                                )
                            },
                        );
                    } else {
                        self.app.begin_combined_chart_export(report);
                    }
                }
                Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
            }
        }
    }

    pub(super) fn build_combined_chart_report(
        &self,
        mode: crate::report::hourglass::CombinedChartMode,
        root_id: &str,
        ancestor_generations: usize,
        descendant_generations: usize,
    ) -> Result<crate::report::hourglass::CombinedChartReport, String> {
        use crate::report::hourglass::{CombinedChartReport, CombinedPerson};
        let root = self
            .tree
            .people
            .iter()
            .find(|person| person.id == root_id)
            .ok_or_else(|| "root person not found".to_string())?;
        let combined = crate::model::hourglass::combined_tree(
            &self.tree,
            root_id,
            ancestor_generations,
            descendant_generations,
        );
        let scene = crate::gui::layout::build_scene(&combined, self.tree_settings.surname_first);
        let people = scene
            .nodes
            .iter()
            .filter_map(|node| {
                let person = self
                    .tree
                    .people
                    .iter()
                    .find(|person| person.id == node.person_id)?;
                let dates = self.dates.get(&person.id);
                Some(CombinedPerson {
                    person_id: person.id.clone(),
                    name: inspector::person_label(person, self.tree_settings.surname_first),
                    birth_year: crate::model::person_search::year_of(
                        dates.and_then(|dates| dates.birth.as_deref()),
                    ),
                    death_year: crate::model::person_search::year_of(
                        dates.and_then(|dates| dates.death.as_deref()),
                    ),
                })
            })
            .collect();
        Ok(CombinedChartReport {
            mode,
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            root_id: root.id.clone(),
            root_name: inspector::person_label(root, self.tree_settings.surname_first),
            ancestor_generations,
            descendant_generations,
            scene,
            people,
        })
    }

    pub(super) fn open_wall_chart(&mut self) {
        let media = match self.app.list_media() {
            Ok(media) => media
                .into_iter()
                .filter(|media| {
                    !media.missing
                        && crate::db::media::is_image_path(
                            &media.file_path,
                            media.format.as_deref(),
                        )
                })
                .map(|media| wall_chart_ui::WallMediaChoice {
                    label: media
                        .caption
                        .as_deref()
                        .map(str::trim)
                        .filter(|caption| !caption.is_empty())
                        .map(str::to_string)
                        .unwrap_or_else(|| crate::report::html::display_name(&media.resolved_path)),
                    path: media.resolved_path,
                })
                .collect(),
            Err(message) => {
                self.app.set_status(UiStatus::Error(message));
                Vec::new()
            }
        };
        let root = self
            .app
            .selected_person_id()
            .map(str::to_string)
            .or_else(|| self.tree_settings.root_person_id.clone())
            .or_else(|| self.tree.people.first().map(|person| person.id.clone()));
        self.wall_chart.open_with(root, media);
    }

    pub(super) fn show_wall_chart_window(&mut self, ctx: &egui::Context) {
        if !self.wall_chart.open {
            return;
        }
        if let Some(event) = wall_chart_ui::show(
            ctx,
            &mut self.wall_chart,
            &self.tree.people,
            self.tree_settings.surname_first,
        ) {
            match self.build_wall_chart_report(
                event.mode,
                &event.root_id,
                event.ancestor_generations,
                event.descendant_generations,
                event.page_size,
                event.orientation,
                event.background,
                event.background_opacity,
            ) {
                Ok(report) => {
                    if event.svg {
                        self.export_chart_svg(
                            crate::report::wall_chart::render_html(&report),
                            |timestamp| {
                                crate::report::wall_chart::svg_file_name(
                                    report.mode,
                                    &report.root_name,
                                    timestamp,
                                )
                            },
                        );
                    } else {
                        self.app.begin_wall_chart_export(report);
                    }
                }
                Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn build_wall_chart_report(
        &self,
        mode: crate::report::wall_chart::WallChartMode,
        root_id: &str,
        ancestor_generations: usize,
        descendant_generations: usize,
        page_size: crate::report::wall_chart::WallPageSize,
        orientation: crate::report::wall_chart::WallOrientation,
        background: Option<PathBuf>,
        background_opacity: f64,
    ) -> Result<crate::report::wall_chart::WallChartReport, String> {
        use crate::report::wall_chart::{WallChartMode, WallChartPerson, WallChartReport};
        let root = self
            .tree
            .people
            .iter()
            .find(|person| person.id == root_id)
            .ok_or_else(|| "root person not found".to_string())?;
        let (scene, generations) = match mode {
            WallChartMode::Ancestors => (
                crate::gui::layout::build_pedigree_scene(
                    &self.tree,
                    root_id,
                    ancestor_generations,
                    self.tree_settings.surname_first,
                ),
                ancestor_generations,
            ),
            WallChartMode::Descendants => {
                let filtered = crate::model::descendant_view::descendant_tree(
                    &self.tree,
                    root_id,
                    descendant_generations,
                );
                (
                    crate::gui::layout::build_scene(&filtered, self.tree_settings.surname_first),
                    descendant_generations,
                )
            }
        };
        let people = scene
            .nodes
            .iter()
            .filter_map(|node| {
                let person = self
                    .tree
                    .people
                    .iter()
                    .find(|person| person.id == node.person_id)?;
                let dates = self.dates.get(&person.id);
                Some(WallChartPerson {
                    person_id: person.id.clone(),
                    name: inspector::person_label(person, self.tree_settings.surname_first),
                    birth_year: crate::model::person_search::year_of(
                        dates.and_then(|dates| dates.birth.as_deref()),
                    ),
                    death_year: crate::model::person_search::year_of(
                        dates.and_then(|dates| dates.death.as_deref()),
                    ),
                })
            })
            .collect();
        Ok(WallChartReport {
            mode,
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            root_id: root.id.clone(),
            root_name: inspector::person_label(root, self.tree_settings.surname_first),
            generations,
            scene,
            people,
            background,
            background_opacity,
            page_size,
            orientation,
        })
    }

    pub(super) fn open_print_settings(&mut self) {
        self.print_settings.open_with(
            self.config.print_profiles.clone(),
            self.config.report_format,
        );
    }

    pub(super) fn show_print_settings_window(&mut self, ctx: &egui::Context) {
        if !self.print_settings.open {
            return;
        }
        if let Some(result) = print_settings_ui::show(ctx, &mut self.print_settings) {
            self.config.print_profiles = result.profiles;
            self.config.report_format = result.report_format;
            self.app
                .set_print_profiles(self.config.print_profiles.clone());
            self.app.set_report_format(self.config.report_format);
            if let Err(error) = self.config.save() {
                self.app.set_status(UiStatus::Error(error));
            }
        }
    }

    pub(super) fn open_family_book(&mut self) {
        let books = match self.app.list_books() {
            Ok(books) => books,
            Err(error) => {
                self.app.set_status(UiStatus::Error(error.to_string()));
                return;
            }
        };
        let albums = match self.app.list_albums(self.tree_settings.surname_first) {
            Ok(albums) => albums,
            Err(message) => {
                self.app.set_status(UiStatus::Error(message));
                Vec::new()
            }
        };
        let groups = match self.app.list_groups() {
            Ok(groups) => groups,
            Err(message) => {
                self.app.set_status(UiStatus::Error(message));
                Vec::new()
            }
        };
        let families =
            self.tree
                .families
                .iter()
                .map(|family| {
                    let partners: Vec<String> =
                        [family.husband_id.as_deref(), family.wife_id.as_deref()]
                            .into_iter()
                            .flatten()
                            .filter_map(|id| {
                                self.tree.people.iter().find(|person| person.id == id).map(
                                    |person| {
                                        inspector::person_label(
                                            person,
                                            self.tree_settings.surname_first,
                                        )
                                    },
                                )
                            })
                            .collect();
                    let label = if partners.is_empty() {
                        "Family".to_string()
                    } else {
                        partners.join(" & ")
                    };
                    (family.id.clone(), label)
                })
                .collect();
        self.family_book.open_with(books, albums, groups, families);
    }

    pub(super) fn show_family_book_window(&mut self, ctx: &egui::Context) {
        if !self.family_book.open {
            return;
        }
        if let Some(outcome) = family_book_ui::show(
            ctx,
            &mut self.family_book,
            &self.tree.people,
            self.tree_settings.surname_first,
        ) {
            if let Err(error) = self.app.save_books(&outcome.books) {
                self.app.set_status(UiStatus::Error(error.to_string()));
                return;
            }
            match outcome.export {
                Some(book) => match self.build_book_report(&book) {
                    Ok(report) => self.app.begin_book_export(report),
                    Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
                },
                None => self.app.set_status(UiStatus::success("status.books_saved")),
            }
        }
    }

    pub(super) fn build_book_report(
        &self,
        book: &crate::model::book::BookDefinition,
    ) -> Result<crate::report::book::BookReport, String> {
        use crate::model::book::BookChapter;
        use crate::report::book::{BookChapterContent, BookReport};
        let albums = self.app.list_albums(self.tree_settings.surname_first)?;
        let groups = self.app.list_groups()?;
        let mut chapters = Vec::new();
        for (index, chapter) in book.chapters.iter().enumerate() {
            let (default_title, body, styles) = match chapter {
                BookChapter::Text { body, .. } => (
                    format!("Chapter {}", index + 1),
                    text_chapter_html(body),
                    String::new(),
                ),
                BookChapter::Person { person_id, .. } => {
                    let report = self.build_individual_summary_report(person_id, true)?;
                    let (body, styles) = crate::report::book::fragment(
                        &crate::report::individual_summary::render_html(&report),
                    );
                    (report.name.clone(), body, styles)
                }
                BookChapter::Family { family_id, .. } => {
                    let report = self.build_family_sheet_report(family_id)?;
                    let (body, styles) = crate::report::book::fragment(
                        &crate::report::family_group::render_html(&report),
                    );
                    (report.family_label.clone(), body, styles)
                }
                BookChapter::Timeline { person_id, .. } => {
                    let report = self.build_timeline_report(
                        crate::report::timeline::TimelineMode::Person,
                        Some(person_id),
                        None,
                    )?;
                    let (body, styles) = crate::report::book::fragment(
                        &crate::report::timeline::render_html(&report),
                    );
                    (report.subject_name.clone(), body, styles)
                }
                BookChapter::Album { album_id, .. } => {
                    let album = albums
                        .iter()
                        .find(|album| &album.id == album_id)
                        .ok_or_else(|| format!("chapter {}: photo album not found", index + 1))?;
                    let report = self.build_scrapbook_report(std::slice::from_ref(album_id))?;
                    let (body, styles) = crate::report::book::fragment(
                        &crate::report::scrapbook::render_html(&report),
                    );
                    (album.name.clone(), body, styles)
                }
                BookChapter::Group { group_id, .. } => {
                    let group = groups
                        .iter()
                        .find(|group| &group.id == group_id)
                        .ok_or_else(|| format!("chapter {}: group not found", index + 1))?;
                    let report = self.build_group_roster_report(group_id)?;
                    let (body, styles) = crate::report::book::fragment(
                        &crate::report::group_roster::render_html(&report),
                    );
                    (group.name.clone(), body, styles)
                }
            };
            let title = if chapter.title().trim().is_empty() {
                default_title
            } else {
                chapter.title().trim().to_string()
            };
            chapters.push(BookChapterContent {
                title,
                body,
                styles,
            });
        }
        Ok(BookReport {
            title: book.title.clone(),
            subtitle: book.subtitle.clone(),
            author: book.author.clone(),
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            chapters,
        })
    }

    fn build_group_roster_report(
        &self,
        group_id: &str,
    ) -> Result<crate::report::group_roster::GroupRosterReport, String> {
        let groups = self.app.list_groups()?;
        let group = groups
            .iter()
            .find(|group| group.id == group_id)
            .ok_or_else(|| "group not found".to_string())?;
        let members = match &group.rule {
            Some(rule) => crate::gui::groups::rule_members(&self.rows, rule),
            None => self
                .app
                .list_group_members(group_id, self.tree_settings.surname_first)?,
        };
        let members = members
            .into_iter()
            .map(|member| {
                let row = self.rows.iter().find(|row| row.id == member.person_id);
                crate::report::group_roster::GroupRosterMember {
                    name: member.name,
                    birth: row.and_then(|row| row.birth.clone()).unwrap_or_default(),
                    death: row.and_then(|row| row.death.clone()).unwrap_or_default(),
                    birth_place: row
                        .and_then(|row| row.birth_place.clone())
                        .unwrap_or_default(),
                    death_place: row
                        .and_then(|row| row.death_place.clone())
                        .unwrap_or_default(),
                }
            })
            .collect();
        Ok(crate::report::group_roster::GroupRosterReport {
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            group_name: group.name.clone(),
            description: group.description.clone().unwrap_or_default(),
            rule: group.rule.clone(),
            members,
        })
    }

    pub(super) fn open_website_export(&mut self) {
        let root = self
            .app
            .selected_person_id()
            .map(str::to_string)
            .or_else(|| self.tree_settings.root_person_id.clone())
            .or_else(|| self.tree.people.first().map(|person| person.id.clone()));
        self.website_export.open_with(self.tree_name(), root);
    }

    pub(super) fn show_website_export_window(&mut self, ctx: &egui::Context) {
        if !self.website_export.open {
            return;
        }
        if let Some(event) = website_export_ui::show(
            ctx,
            &mut self.website_export,
            &self.tree.people,
            self.tree_settings.surname_first,
        ) {
            match self.build_website_report(
                &event.title,
                event.root_id.as_deref(),
                event.include_chart,
            ) {
                Ok(report) => self.app.begin_website_export(report),
                Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
            }
        }
    }

    pub(super) fn build_website_report(
        &self,
        title: &str,
        root_id: Option<&str>,
        include_chart: bool,
    ) -> Result<crate::report::website::WebsiteReport, String> {
        use crate::report::website::{
            SiteFact, SiteFamily, SiteLink, SiteMedia, SitePerson, SitePlace, SiteRepository,
            SiteSource, SiteUsage, WebsiteReport,
        };
        let privacy = self.app.privacy_snapshot()?;
        let hidden: std::collections::HashSet<&str> = privacy
            .iter()
            .filter(|(_, state)| state.private)
            .map(|(id, _)| id.as_str())
            .collect();
        let visible: std::collections::HashSet<&str> = self
            .tree
            .people
            .iter()
            .map(|person| person.id.as_str())
            .filter(|id| !hidden.contains(id))
            .collect();
        let living: std::collections::HashSet<&str> = privacy
            .iter()
            .filter(|(id, state)| state.living && !hidden.contains(id.as_str()))
            .map(|(id, _)| id.as_str())
            .collect();
        let link = |id: &str| -> Option<SiteLink> {
            if hidden.contains(id) {
                return None;
            }
            self.tree
                .people
                .iter()
                .find(|person| person.id == id)
                .map(|person| SiteLink {
                    id: person.id.clone(),
                    name: inspector::person_label(person, self.tree_settings.surname_first),
                })
        };

        let mut people = Vec::new();
        for person in &self.tree.people {
            if hidden.contains(person.id.as_str()) {
                continue;
            }
            let dates = self.dates.get(&person.id);
            let is_living = living.contains(person.id.as_str());
            let connections = inspector::connections(
                &self.tree,
                &person.id,
                &self.marriages,
                self.tree_settings.surname_first,
            );
            let relatives = |items: &[inspector::Relative]| -> Vec<SiteLink> {
                items
                    .iter()
                    .filter_map(|relative| link(&relative.id))
                    .collect()
            };
            let facts = if is_living {
                Vec::new()
            } else {
                self.person_facts
                    .get(&person.id)
                    .map(|facts| {
                        facts
                            .iter()
                            .map(|fact| SiteFact {
                                label: fact.label.clone(),
                                date: fact.date.clone().unwrap_or_default(),
                                place: fact.place.clone().unwrap_or_default(),
                                value: fact.value.clone().unwrap_or_default(),
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            };
            let notes = if is_living {
                None
            } else {
                self.rows
                    .iter()
                    .find(|row| row.id == person.id)
                    .map(|row| row.notes_text.clone())
                    .filter(|notes| !notes.trim().is_empty())
            };
            people.push(SitePerson {
                id: person.id.clone(),
                name: inspector::person_label(person, self.tree_settings.surname_first),
                surname: person.surname.clone(),
                birth: if is_living {
                    String::new()
                } else {
                    dates
                        .and_then(|dates| dates.birth.clone())
                        .unwrap_or_default()
                },
                birth_place: if is_living {
                    String::new()
                } else {
                    dates
                        .and_then(|dates| dates.birth_place.clone())
                        .unwrap_or_default()
                },
                death: if is_living {
                    String::new()
                } else {
                    dates
                        .and_then(|dates| dates.death.clone())
                        .unwrap_or_default()
                },
                death_place: if is_living {
                    String::new()
                } else {
                    dates
                        .and_then(|dates| dates.death_place.clone())
                        .unwrap_or_default()
                },
                living: is_living,
                facts,
                parents: relatives(&connections.parents),
                spouses: relatives(&connections.spouses),
                children: relatives(&connections.children),
                notes,
                families: connections
                    .families
                    .iter()
                    .map(|family| SiteLink {
                        id: family.id.clone(),
                        name: family.label.clone(),
                    })
                    .collect(),
            });
        }

        let mut families = Vec::new();
        let mut family_living = std::collections::HashSet::new();
        for family in &self.tree.families {
            let husband = family.husband_id.as_deref().and_then(&link);
            let wife = family.wife_id.as_deref().and_then(&link);
            let children: Vec<SiteLink> = self
                .tree
                .child_links
                .iter()
                .filter(|(family_id, _)| family_id == &family.id)
                .filter_map(|(_, child_id)| link(child_id))
                .collect();
            if husband.is_none() && wife.is_none() && children.is_empty() {
                continue;
            }
            let has_living = [family.husband_id.as_deref(), family.wife_id.as_deref()]
                .into_iter()
                .flatten()
                .any(|id| living.contains(id));
            if has_living {
                family_living.insert(family.id.as_str());
            }
            let label = match (&husband, &wife) {
                (Some(husband), Some(wife)) => format!("{} & {}", husband.name, wife.name),
                (Some(husband), None) => husband.name.clone(),
                (None, Some(wife)) => wife.name.clone(),
                (None, None) => "Family".to_string(),
            };
            let marriage = if has_living {
                None
            } else {
                self.marriages.get(&family.id)
            };
            families.push(SiteFamily {
                id: family.id.clone(),
                label,
                husband,
                wife,
                marriage_date: marriage
                    .and_then(|marriage| marriage.date.clone())
                    .unwrap_or_default(),
                marriage_place: marriage
                    .and_then(|marriage| marriage.place.clone())
                    .unwrap_or_default(),
                children,
            });
        }

        let mut places = Vec::new();
        for place in self.app.list_places()? {
            let mut usages = Vec::new();
            for usage in self
                .app
                .place_usage(&place.id, self.tree_settings.surname_first)?
            {
                let person = usage
                    .person_id
                    .as_deref()
                    .filter(|id| !living.contains(*id))
                    .and_then(&link);
                let family = usage.family_id.as_deref().and_then(|id| {
                    if family_living.contains(id) {
                        return None;
                    }
                    families
                        .iter()
                        .find(|family| family.id == id)
                        .map(|family| SiteLink {
                            id: family.id.clone(),
                            name: family.label.clone(),
                        })
                });
                if person.is_none() && family.is_none() {
                    continue;
                }
                usages.push(SiteUsage {
                    label: usage.event_label.clone(),
                    date: usage.date.clone().unwrap_or_default(),
                    person,
                    family,
                });
            }
            places.push(SitePlace {
                id: place.id.clone(),
                name: place.name,
                notes: place.notes,
                coordinates: coordinates_text(place.latitude, place.longitude),
                usages,
            });
        }

        let sources: Vec<SiteSource> = self
            .app
            .list_source_overviews()?
            .into_iter()
            .map(|source| SiteSource {
                id: source.id,
                title: source.title,
                author: source.author.unwrap_or_default(),
                publication: source.publication.unwrap_or_default(),
                citations: source.citation_count,
                repositories: source.repositories,
            })
            .collect();

        let mut repositories = Vec::new();
        for repository in self.app.list_repositories()? {
            let source_titles = self
                .app
                .load_repository(&repository.id)
                .ok()
                .flatten()
                .map(|record| {
                    record
                        .links
                        .into_iter()
                        .map(|source_link| source_link.source_title)
                        .collect()
                })
                .unwrap_or_default();
            repositories.push(SiteRepository {
                id: repository.id,
                name: repository.name,
                address: repository.address.unwrap_or_default(),
                source_titles,
            });
        }

        let mut media = Vec::new();
        for item in self.app.list_media()? {
            if item.missing {
                continue;
            }
            let links = self
                .app
                .list_media_links(&item.id, self.tree_settings.surname_first)
                .unwrap_or_default();
            let allowed = links.is_empty()
                || links.iter().any(|link| {
                    link.owner_type == "person"
                        && visible.contains(link.owner_id.as_str())
                        && !living.contains(link.owner_id.as_str())
                });
            if !allowed {
                continue;
            }
            let image = crate::db::media::is_image_path(&item.file_path, item.format.as_deref());
            media.push(SiteMedia {
                id: item.id,
                source: item.resolved_path,
                caption: item.caption.unwrap_or_default(),
                format: item.format.unwrap_or_default(),
                image,
            });
        }

        let chart_root = if include_chart {
            root_id.filter(|root| visible.contains(root) && !living.contains(root))
        } else {
            None
        };
        let chart_svg = if let Some(root) = chart_root {
            let report = self.build_pedigree_report(root, 5, false)?;
            let mut report = report;
            report.people.retain(|person| {
                !hidden.contains(person.person_id.as_str())
                    && !living.contains(person.person_id.as_str())
            });
            crate::report::svg::standalone(&crate::report::pedigree::render_html(&report)).ok()
        } else {
            None
        };

        Ok(WebsiteReport {
            title: title.to_string(),
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            people,
            families,
            places,
            sources,
            repositories,
            media,
            chart_svg,
        })
    }

    pub(super) fn open_share_bundle(&mut self) {
        let name = self
            .app
            .active_db()
            .and_then(Path::file_stem)
            .and_then(|stem| stem.to_str())
            .unwrap_or("family_tree")
            .to_string();
        self.share_bundle.open_with(name);
    }

    pub(super) fn show_share_bundle_window(&mut self, ctx: &egui::Context) {
        if !self.share_bundle.open {
            return;
        }
        if let Some(request) = share_bundle_ui::show(ctx, &mut self.share_bundle) {
            self.app
                .begin_share_bundle(request.name, request.include_audit);
        }
    }

    fn tree_name(&self) -> String {
        self.app
            .active_db()
            .and_then(Path::file_stem)
            .and_then(|stem| stem.to_str())
            .unwrap_or("family_tree")
            .to_string()
    }

    pub(super) fn open_merge_dialog(&mut self, keep: Option<String>) {
        self.merge.open_with(keep);
    }

    /// Loads comparisons on demand and dispatches the merge confirmation.
    pub(super) fn show_merge_window(&mut self, ctx: &egui::Context) {
        if !self.merge.open {
            return;
        }
        if let (Some(keep), Some(merge)) = (self.merge.keep.clone(), self.merge.merge.clone()) {
            if keep == merge {
                self.merge.clear_preview();
                self.merge.error = Some(crate::i18n::tr("merge.blocked_same").to_string());
            } else if self.merge.preview_pair.as_ref() != Some(&(keep.clone(), merge.clone())) {
                match self.app.preview_people_merge(&keep, &merge) {
                    Ok(preview) => self.merge.set_preview(preview),
                    Err(message) => {
                        self.merge.clear_preview();
                        self.merge.error = Some(message);
                    }
                }
            }
        } else {
            self.merge.clear_preview();
        }

        let event = merge_dialog::show(
            ctx,
            &mut self.merge,
            &self.tree,
            self.tree_settings.surname_first,
        );
        if let Some(MergeEvent::Confirm(draft)) = event {
            self.apply_merge(&draft);
        }
        if !self.merge.open {
            self.merge = merge_dialog::MergeState::default();
        }
    }

    pub(super) fn apply_merge(&mut self, draft: &MergeDraft) {
        let editor_needs_reload = self.person_editor.as_ref().is_some_and(|editor| {
            editor.person_id == draft.keep_id || editor.person_id == draft.merge_id
        });
        if let Some(editor) = self.person_editor.as_ref()
            && editor.is_dirty()
            && (editor.person_id == draft.keep_id || editor.person_id == draft.merge_id)
        {
            self.merge.error = Some(crate::i18n::tr("merge.editor_dirty").to_string());
            self.merge.confirm = false;
            return;
        }
        match self.app.merge_people(draft) {
            Ok(report) => {
                let keep_id = draft.keep_id.clone();
                self.app.set_selected_person(Some(keep_id.clone()));
                self.merge = merge_dialog::MergeState::default();
                self.inspected = None;
                self.associations.clear();
                self.associations_owner = None;
                self.places.loaded = false;
                self.research.tasks.loaded = false;
                self.research.groups.loaded = false;
                self.names = crate::gui::names::NamesState::default();
                self.citations = crate::gui::citations::CitationsState::default();
                self.apply_pending_changes();
                if editor_needs_reload {
                    let next = self.build_person_editor(&keep_id);
                    self.person_editor = next;
                }
                self.app.set_status(UiStatus::success_args(
                    "status.duplicate_merged",
                    &[
                        ("facts", report.events_moved.to_string()),
                        ("families", report.families_merged.to_string()),
                    ],
                ));
            }
            Err(message) => {
                self.merge.error = Some(message);
                self.merge.confirm = false;
            }
        }
    }

    /// Opens the New Person dialog with duplicate suggestions.
    pub(super) fn add_person(&mut self) {
        self.pending_new_person = Some(NewPersonState::default());
    }

    pub(super) fn show_new_person_window(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.pending_new_person.take() else {
            return;
        };
        match inspector::new_person_window(
            ctx,
            &mut state,
            &self.tree,
            &self.dates,
            self.tree_settings.surname_first,
        ) {
            None => self.pending_new_person = Some(state),
            Some(NewPersonOutcome::Cancel) => {}
            Some(NewPersonOutcome::Submit(details)) => self.submit_new_person(&details),
            Some(NewPersonOutcome::CreateBlank) => self.create_blank_person(),
            Some(NewPersonOutcome::SelectExisting(person_id)) => self.focus_person(&person_id),
        }
    }

    /// Inserts the details entered in the New Person dialog.
    pub(super) fn submit_new_person(&mut self, details: &PersonDetails) {
        match self.app.add_person(details) {
            Ok(person_id) => {
                self.app.set_selected_person(Some(person_id));
                self.apply_pending_changes();
            }
            Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
        }
    }

    /// Fast path: inserts an unnamed person and focuses it for editing.
    pub(super) fn create_blank_person(&mut self) {
        match self.app.add_person(&PersonDetails::unnamed()) {
            Ok(person_id) => {
                self.app.set_selected_person(Some(person_id));
                self.apply_pending_changes();
            }
            Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
        }
    }

    pub(super) fn delete_person(&mut self, person_id: &str) {
        match self.app.delete_person(person_id) {
            Ok(()) => {
                self.places.loaded = false;
                self.research.tasks.loaded = false;
                self.research.groups.loaded = false;
                self.apply_pending_changes();
            }
            Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
        }
    }

    /// Renders the inspector side panel for the selected person.
    pub(super) fn person_inspector(&mut self, ui: &mut Ui) {
        self.sync_inspector_form();
        self.sync_citations();
        self.sync_alternate_names();
        self.sync_associations();
        let Some(person_id) = self.app.selected_person_id() else {
            return;
        };
        let root_relationship = self
            .root_relationship(person_id)
            .map(|kinship| kinship.label());
        let person = self
            .tree
            .people
            .iter()
            .find(|person| person.id == person_id);
        let mut connections = inspector::connections(
            &self.tree,
            person_id,
            &self.marriages,
            self.tree_settings.surname_first,
        );
        if self.config.reverse_place_names {
            inspector::reverse_marriage_places(&mut connections);
        }
        let associations = &self.associations;
        let is_root = self.tree_settings.root_person_id.as_deref() == Some(person_id);
        let audit_mode = self.tree_settings.audit_mode;
        let facts = self
            .person_facts
            .get(person_id)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let bookmarked = self.selected_is_bookmarked();
        let action = inspector::show(
            ui,
            person,
            &mut self.inspector,
            self.dates.get(person_id),
            connections,
            associations,
            &[],
            &[],
            bookmarked,
            &mut self.citations,
            facts,
            self.person_privacy.as_ref(),
            &mut self.names,
            root_relationship.as_deref(),
            is_root,
            self.tree_settings.surname_first,
            false,
            audit_mode,
            &mut self.inspector_audit,
            self.app.is_busy(),
        );
        if let Some(action) = action {
            let person_id = person_id.to_string();
            self.apply_inspector_action(action, &person_id);
        }
    }

    /// Applies an action emitted by the inspector for `person_id`.
    pub(super) fn apply_inspector_action(&mut self, action: InspectorAction, person_id: &str) {
        match action {
            InspectorAction::Save(details) => self.edit_person(&details),
            InspectorAction::SaveDraft(details) => self.save_inspector_draft(&details),
            InspectorAction::DiscardDraft => self.discard_inspector_draft(),
            InspectorAction::AddParentAs(role) => {
                self.open_relation_with_role(person_id, RelationKind::Parent, role)
            }
            InspectorAction::AddSpouse => self.open_relation(person_id, RelationKind::Spouse),
            InspectorAction::AddChild => self.open_relation(person_id, RelationKind::Child),
            InspectorAction::OpenEditor => self.open_person_editor(person_id),
            InspectorAction::SetRoot => self.set_root_person(Some(person_id)),
            InspectorAction::ClearRoot => self.set_root_person(None),
            InspectorAction::SwitchEditor(target) => self.open_person_editor(&target),
            InspectorAction::OpenGroups => {
                self.tab = tabs::AppTab::Research;
                self.research.tab = crate::gui::research::ResearchTab::Groups;
            }
            InspectorAction::OpenLabels => {
                self.tab = tabs::AppTab::Research;
                self.research.tab = crate::gui::research::ResearchTab::Labels;
            }
            InspectorAction::ToggleBookmark => self.toggle_bookmark(person_id),
            InspectorAction::Focus(target) => self.focus_person(&target),
            InspectorAction::Close => self.app.set_selected_person(None),
            InspectorAction::SaveCitations(edits) => {
                let mut failure = None;
                for edit in edits.iter() {
                    if let Err(message) = self.app.save_citation(edit) {
                        failure = Some(message);
                        break;
                    }
                }
                if let Some(message) = failure {
                    self.citations.error = Some(message);
                } else {
                    self.citations.dirty = false;
                    self.citations.loaded = false;
                }
            }
            InspectorAction::AddCitation {
                source_id,
                target,
                page,
            } => match self
                .app
                .add_citation(&source_id, person_id, &target, page.as_deref())
            {
                Ok(_) => {
                    self.citations.add_page.clear();
                    self.citations.loaded = false;
                }
                Err(message) => self.citations.error = Some(message),
            },
            InspectorAction::AttachCitation {
                citation_id,
                target,
            } => match self.app.attach_citation(&citation_id, person_id, &target) {
                Ok(_) => self.citations.loaded = false,
                Err(message) => self.citations.error = Some(message),
            },
            InspectorAction::DetachCitation {
                citation_id,
                event_id,
            } => match self.app.detach_citation(&citation_id, &event_id) {
                Ok(()) => self.citations.loaded = false,
                Err(message) => self.citations.error = Some(message),
            },
            InspectorAction::DeleteCitation(id) => match self.app.delete_citation(&id) {
                Ok(()) => {
                    self.research.tasks.loaded = false;
                    self.citations.pending_delete = None;
                    self.citations.loaded = false;
                }
                Err(message) => self.citations.error = Some(message),
            },
            InspectorAction::LoadCitationChoices(source_id) => {
                self.citations.add_source = Some(source_id);
                self.load_citation_choices();
            }
            InspectorAction::EditParticipants(event_id) => self.open_participants(&event_id),
            InspectorAction::SetPersonPrivate(private) => {
                match self.app.set_person_private(person_id, private) {
                    Ok(()) => self.reload_person_privacy(),
                    Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
                }
            }
            InspectorAction::SetLivingOverride(value) => {
                match self.app.set_living_override(person_id, value) {
                    Ok(()) => self.reload_person_privacy(),
                    Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
                }
            }
            InspectorAction::SetEventPrivate { event_id, private } => {
                match self.app.set_event_private(&event_id, private) {
                    Ok(()) => self.reload_person_privacy(),
                    Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
                }
            }
            InspectorAction::AddAssociation => {
                self.pending_association =
                    Some(associations_dialog::AssociationForm::new(person_id));
            }
            InspectorAction::EditAssociation(id) => {
                if let Some(record) = self.associations.iter().find(|record| record.id == id) {
                    self.pending_association =
                        Some(associations_dialog::AssociationForm::from_record(record));
                }
            }
            InspectorAction::DeleteAssociation(id) => match self.app.delete_association(&id) {
                Ok(()) => {
                    self.associations_owner = None;
                    self.sync_associations();
                }
                Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
            },
            InspectorAction::ManageMedia { owner, title } => self.open_media(owner, title),
            InspectorAction::ManageTasks { owner, title } => self.open_tasks(owner, title),
            InspectorAction::OpenNotes { owner, title } => self.open_notes(owner, title),
            InspectorAction::SaveAlternateName(draft) => {
                match self.app.save_alternate_name(person_id, &draft) {
                    Ok(_) => {
                        self.names.loaded = false;
                        self.names.editing = false;
                        self.names.draft = crate::db::names::AlternateNameDraft::default();
                    }
                    Err(message) => self.names.error = Some(message),
                }
            }
            InspectorAction::DeleteAlternateName(id) => match self.app.delete_alternate_name(&id) {
                Ok(()) => self.names.loaded = false,
                Err(message) => self.names.error = Some(message),
            },
        }
    }

    pub(super) fn open_notes(&mut self, owner: NoteOwner, title: String) {
        match self.app.list_notes(&owner) {
            Ok(notes) => self.notes.open(owner, title, notes),
            Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
        }
    }

    pub(super) fn show_notes(&mut self, ctx: &egui::Context) {
        let Some(outcome) = notes_dialog::show(ctx, &mut self.notes) else {
            return;
        };
        let Some(owner) = self.notes.target.clone() else {
            return;
        };
        let result = match outcome {
            NotesOutcome::Save { id, body } => match id {
                Some(id) => self.app.update_note(&id, &body),
                None => self.app.add_note(&owner, &body),
            },
            NotesOutcome::Delete(id) => self.app.delete_note(&id),
        };
        match result {
            Ok(()) => {
                self.notes.finish_edit();
                match self.app.list_notes(&owner) {
                    Ok(notes) => self.notes.replace_notes(notes),
                    Err(message) => self.notes.error = Some(message),
                }
                match owner {
                    NoteOwner::Place(_) => self.places.loaded = false,
                    NoteOwner::Citation(_) => self.citations.loaded = false,
                    NoteOwner::Event(_) => self.reload_scene_quiet(),
                    NoteOwner::Person(_) | NoteOwner::Family(_) => {}
                }
            }
            Err(message) => self.notes.error = Some(message),
        }
    }

    pub(super) fn sync_associations(&mut self) {
        let current = self.app.selected_person_id().map(str::to_string);
        if self.associations_owner == current {
            return;
        }
        self.associations_owner = current.clone();
        let Some(person_id) = current else {
            self.associations.clear();
            return;
        };
        match self
            .app
            .list_associations(&person_id, self.tree_settings.surname_first)
        {
            Ok(associations) => self.associations = associations,
            Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
        }
    }

    pub(super) fn show_association_window(&mut self, ctx: &egui::Context) {
        let Some(mut form) = self.pending_association.take() else {
            return;
        };
        match associations_dialog::show(
            ctx,
            &mut form,
            &self.tree,
            self.tree_settings.surname_first,
        ) {
            None => self.pending_association = Some(form),
            Some(AssociationOutcome::Cancel) => {}
            Some(AssociationOutcome::Save(draft)) => match self.app.save_association(&draft) {
                Ok(_) => {
                    self.associations_owner = None;
                    self.association_view.loaded = false;
                    self.sync_associations();
                }
                Err(message) => {
                    form.error = Some(message);
                    self.pending_association = Some(form);
                }
            },
        }
    }

    pub(super) fn sync_alternate_names(&mut self) {
        let current = self.app.selected_person_id().map(str::to_string);
        if self.names.loaded && self.names.person_id == current {
            return;
        }
        self.names.person_id = current.clone();
        self.names.loaded = true;
        self.names.error = None;
        let Some(person_id) = current else {
            self.names.names.clear();
            return;
        };
        match self.app.alternate_names(&person_id) {
            Ok(names) => self.names.names = names,
            Err(message) => self.names.error = Some(message),
        }
    }

    pub(super) fn reload_person_privacy(&mut self) {
        self.person_privacy = if let Some(id) = self.inspected.as_deref() {
            match self.app.person_privacy(id) {
                Ok(privacy) => privacy,
                Err(message) => {
                    self.app.set_status(UiStatus::Error(message));
                    None
                }
            }
        } else {
            None
        };
    }

    pub(super) fn open_participants(&mut self, event_id: &str) {
        match self
            .app
            .load_event_context(event_id, self.tree_settings.surname_first)
        {
            Ok(Some(context)) => {
                self.pending_participants = Some(inspector::ParticipantForm::from_context(context));
            }
            Ok(None) => self
                .app
                .set_status(UiStatus::Error(format!("no event with id {event_id}"))),
            Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
        }
    }

    pub(super) fn show_export_dialog(&mut self, ctx: &egui::Context) {
        if !self.show_export {
            return;
        }
        if export_dialog::show(ctx, &mut self.export_options, &mut self.show_export) == Some(true) {
            self.export_gedcom();
        }
    }

    pub(super) fn show_participant_window(&mut self, ctx: &egui::Context) {
        let Some(mut form) = self.pending_participants.take() else {
            return;
        };
        match inspector::participant_window(
            ctx,
            &mut form,
            &self.tree,
            self.tree_settings.surname_first,
        ) {
            None => self.pending_participants = Some(form),
            Some(inspector::ParticipantOutcome::Cancel) => {}
            Some(inspector::ParticipantOutcome::Save {
                event_id,
                participants,
            }) => match self.app.save_event_participants(&event_id, &participants) {
                Ok(()) => self.reload_scene_quiet(),
                Err(message) => {
                    form.error = Some(message);
                    self.pending_participants = Some(form);
                }
            },
        }
    }

    /// Loads citations, sources and attachment targets for the selected person.
    pub(super) fn sync_citations(&mut self) {
        let current = self.app.selected_person_id().map(str::to_string);
        if self.citations.loaded && self.citations.person_id == current {
            return;
        }
        self.citations.person_id = current.clone();
        self.citations.loaded = true;
        self.citations.error = None;
        self.citations.dirty = false;
        self.citations.pending_delete = None;
        self.citations.choices.clear();
        self.citations.choices_source = None;
        let Some(person_id) = current else {
            self.citations.citations.clear();
            self.citations.sources.clear();
            self.citations.targets.clear();
            return;
        };
        match (
            self.app.list_person_citations(&person_id),
            self.app.list_sources(),
            self.app.citation_targets(&person_id),
        ) {
            (Ok(citations), Ok(sources), Ok(targets)) => {
                self.citations.citations = CitationDraft::from_records(&citations);
                self.citations.sources = sources;
                self.citations.targets = targets;
                if !self
                    .citations
                    .targets
                    .iter()
                    .any(|target| target.key == self.citations.add_target)
                {
                    self.citations.add_target = self
                        .citations
                        .targets
                        .first()
                        .map(|target| target.key.clone())
                        .unwrap_or_else(|| "BIRTH".to_string());
                }
                if let Some(source_id) = self.citations.add_source.as_deref()
                    && !self
                        .citations
                        .sources
                        .iter()
                        .any(|source| source.id == source_id)
                {
                    self.citations.add_source = None;
                }
                self.load_citation_choices();
            }
            (Err(message), _, _) | (_, Err(message), _) | (_, _, Err(message)) => {
                self.citations.error = Some(message);
            }
        }
    }

    /// Loads the citations of the source selected for reuse.
    pub(super) fn load_citation_choices(&mut self) {
        let Some(source_id) = self.citations.add_source.clone() else {
            self.citations.choices.clear();
            self.citations.choices_source = None;
            return;
        };
        match self.app.source_citations(&source_id) {
            Ok(choices) => {
                self.citations.choices = choices;
                self.citations.choices_source = Some(source_id);
            }
            Err(message) => {
                self.citations.choices.clear();
                self.citations.choices_source = None;
                self.citations.error = Some(message);
            }
        }
    }

    /// Selects `person_id`, jumps to the graph and centres the viewport
    /// on its node, so a relative click always lands on the right place.
    pub(super) fn focus_person(&mut self, person_id: &str) {
        self.app.set_selected_person(Some(person_id.to_string()));
        self.tab = tabs::AppTab::Graph;
        if let Some(node) = self
            .scene
            .nodes
            .iter()
            .find(|node| node.person_id == person_id)
        {
            self.viewport.pan = pan_centering(node.bounds.center(), self.viewport.zoom);
        }
    }

    /// Refills the buffer whenever the selection changes.
    pub(super) fn sync_inspector_form(&mut self) {
        let selected = self.app.selected_person_id().map(str::to_string);
        if selected == self.inspected {
            return;
        }
        self.inspected = selected;
        let person = self.inspected.as_ref().and_then(|person_id| {
            self.tree
                .people
                .iter()
                .find(|person| person.id == *person_id)
        });
        self.inspector = person
            .map(|person| InspectorForm::from_person(person, &self.dates))
            .unwrap_or_default();
        self.inspector_audit = crate::gui::audit::AuditDraft::default();
        self.inspector_draft_base = None;
        if let Some(person_id) = self.inspected.clone()
            && let Ok(Some(draft)) = self.app.person_draft(&person_id)
        {
            self.inspector = InspectorForm::from_details(&draft.details);
            self.inspector_audit.stale = draft.stale;
            self.inspector_draft_base = Some(draft.base_payload);
        }
        self.reload_person_privacy();
    }

    /// Persists the buffered profile through the app layer.
    pub(super) fn edit_person(&mut self, details: &PersonDetails) {
        if self.app.is_busy() {
            self.app.set_status(UiStatus::Error(
                crate::i18n::tr("status.tree_busy").to_string(),
            ));
            return;
        }
        let Some(person_id) = self.app.selected_person_id().map(str::to_string) else {
            return;
        };
        if self.tree_settings.audit_mode {
            let input = self
                .inspector_audit
                .input(self.config.researcher_name.clone());
            if !input.can_commit() {
                self.inspector_audit.error =
                    Some(crate::i18n::tr("audit.explanation_required").to_string());
                return;
            }
            let expected = self.inspector_draft_base.clone();
            match self
                .app
                .edit_person_audited(&person_id, details, input, expected)
            {
                Ok(()) => {
                    self.inspector_audit.clear();
                    self.inspector_draft_base = None;
                    self.places.loaded = false;
                    self.apply_pending_changes();
                    self.reload_person_privacy();
                }
                Err(error) => {
                    let message = error.to_string();
                    self.inspector_audit.error = Some(message.clone());
                    self.app.set_status(UiStatus::Error(message));
                }
            }
            return;
        }
        match self.app.edit_person(&person_id, details) {
            Ok(()) => {
                self.inspector_audit.clear();
                self.inspector_draft_base = None;
                self.places.loaded = false;
                self.apply_pending_changes();
                self.reload_person_privacy();
            }
            Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
        }
    }

    fn commit_editor_profile(&mut self, editor: &mut PersonEditor, details: &PersonDetails) {
        let person_id = editor.person_id.clone();
        let result = if self.tree_settings.audit_mode {
            let input = editor.audit.input(self.config.researcher_name.clone());
            if !input.can_commit() {
                editor.audit.error =
                    Some(crate::i18n::tr("audit.explanation_required").to_string());
                return;
            }
            self.app
                .edit_person_audited(&person_id, details, input, editor.draft_base.clone())
        } else {
            self.app.edit_person(&person_id, details)
        };
        match result {
            Ok(()) => {
                editor.saved_form = editor.form.clone();
                editor.audit.clear();
                editor.draft_base = None;
                self.places.loaded = false;
                self.apply_pending_changes();
                self.refresh_editor_privacy(editor);
            }
            Err(error) => {
                let message = error.to_string();
                editor.audit.error = Some(message.clone());
                self.app.set_status(UiStatus::Error(message));
            }
        }
    }

    fn save_editor_draft(&mut self, editor: &mut PersonEditor, details: &PersonDetails) {
        let person_id = editor.person_id.clone();
        match self.app.save_person_draft(&person_id, details) {
            Ok(()) => {
                editor.audit.error = None;
                if let Ok(Some(draft)) = self.app.person_draft(&person_id) {
                    editor.draft_base = Some(draft.base_payload);
                    editor.audit.stale = draft.stale;
                }
                self.app.set_status(UiStatus::success("status.draft_saved"));
            }
            Err(error) => {
                let message = error.to_string();
                editor.audit.error = Some(message.clone());
                self.app.set_status(UiStatus::Error(message));
            }
        }
    }

    fn discard_editor_draft(&mut self, editor: &mut PersonEditor) {
        let person_id = editor.person_id.clone();
        match self.app.delete_person_draft(&person_id) {
            Ok(()) => {
                if let Some(person) = self
                    .tree
                    .people
                    .iter()
                    .find(|person| person.id == person_id)
                {
                    editor.form =
                        crate::gui::inspector::InspectorForm::from_person(person, &self.dates);
                    editor.saved_form = editor.form.clone();
                }
                editor.audit.clear();
                editor.draft_base = None;
                self.app
                    .set_status(UiStatus::success("status.draft_discarded"));
            }
            Err(error) => {
                let message = error.to_string();
                editor.audit.error = Some(message.clone());
                self.app.set_status(UiStatus::Error(message));
            }
        }
    }

    fn save_inspector_draft(&mut self, details: &PersonDetails) {
        if self.app.is_busy() {
            self.app.set_status(UiStatus::Error(
                crate::i18n::tr("status.tree_busy").to_string(),
            ));
            return;
        }
        let Some(person_id) = self.app.selected_person_id().map(str::to_string) else {
            return;
        };
        match self.app.save_person_draft(&person_id, details) {
            Ok(()) => {
                self.inspector_audit.error = None;
                if let Ok(Some(draft)) = self.app.person_draft(&person_id) {
                    self.inspector_draft_base = Some(draft.base_payload);
                    self.inspector_audit.stale = draft.stale;
                }
                self.app.set_status(UiStatus::success("status.draft_saved"));
            }
            Err(error) => {
                let message = error.to_string();
                self.inspector_audit.error = Some(message.clone());
                self.app.set_status(UiStatus::Error(message));
            }
        }
    }

    fn discard_inspector_draft(&mut self) {
        let Some(person_id) = self.app.selected_person_id().map(str::to_string) else {
            return;
        };
        match self.app.delete_person_draft(&person_id) {
            Ok(()) => {
                if let Some(person) = self
                    .tree
                    .people
                    .iter()
                    .find(|person| person.id == person_id)
                {
                    self.inspector =
                        crate::gui::inspector::InspectorForm::from_person(person, &self.dates);
                }
                self.inspector_audit.clear();
                self.inspector_draft_base = None;
                self.app
                    .set_status(UiStatus::success("status.draft_discarded"));
            }
            Err(error) => {
                let message = error.to_string();
                self.inspector_audit.error = Some(message.clone());
                self.app.set_status(UiStatus::Error(message));
            }
        }
    }

    /// Applies the surname-first preference to the active tree and refreshes
    /// every label derived from person names.
    pub(super) fn set_surname_first(&mut self, surname_first: bool) {
        match self.app.set_surname_first(surname_first) {
            Ok(()) => {
                self.tree_settings.surname_first = surname_first;
                self.associations_owner = None;
                self.places.loaded = false;
                self.research.tasks.loaded = false;
                self.research.groups.loaded = false;
                self.pending_participants = None;
                self.reload_scene_quiet();
            }
            Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
        }
    }

    pub(super) fn open_relation(&mut self, target: &str, kind: RelationKind) {
        let target_label = self
            .tree
            .people
            .iter()
            .find(|person| person.id == target)
            .map(|person| inspector::person_label(person, self.tree_settings.surname_first))
            .unwrap_or_else(|| "(unnamed)".to_string());
        self.pending_relation = Some(RelationForm::new(target, kind, &target_label));
    }

    pub(super) fn open_relation_with_role(
        &mut self,
        target: &str,
        kind: RelationKind,
        role: crate::db::people::ParentRole,
    ) {
        let target_label = self
            .tree
            .people
            .iter()
            .find(|person| person.id == target)
            .map(|person| inspector::person_label(person, self.tree_settings.surname_first))
            .unwrap_or_else(|| "(unnamed)".to_string());
        self.pending_relation = Some(inspector::RelationForm::new_with_role(
            target,
            kind,
            &target_label,
            role,
        ));
    }

    pub(super) fn show_relation_window(&mut self, ctx: &egui::Context) {
        let Some(mut form) = self.pending_relation.take() else {
            return;
        };
        match inspector::relation_window(
            ctx,
            &mut form,
            &self.tree,
            &self.dates,
            self.tree_settings.surname_first,
        ) {
            None => self.pending_relation = Some(form),
            Some(RelationOutcome::Cancel) => {}
            Some(RelationOutcome::Submit) => self.submit_relation(form),
            Some(RelationOutcome::Link(person_id)) => {
                self.link_existing_relation(&form.target, form.kind, &person_id, form.role);
            }
        }
    }

    pub(super) fn submit_relation(&mut self, form: RelationForm) {
        let details = form.details.to_details();
        let result = match form.kind {
            RelationKind::Parent => self.app.add_parent(&form.target, form.role, &details),
            RelationKind::Spouse => self.app.add_spouse(&form.target, &details),
            RelationKind::Child => self.app.add_child(&form.target, &details),
        };
        match result {
            Ok(_) => self.apply_pending_changes(),
            Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
        }
    }

    /// Links an existing person as the target's parent, spouse or child.
    pub(super) fn link_existing_relation(
        &mut self,
        target: &str,
        kind: RelationKind,
        person_id: &str,
        role: ParentRole,
    ) {
        let result = match kind {
            RelationKind::Parent => self.app.link_existing_parent(target, person_id, role),
            RelationKind::Spouse => self.app.link_existing_spouse(target, person_id),
            RelationKind::Child => self.app.link_existing_child(target, person_id),
        };
        match result {
            Ok(()) => self.apply_pending_changes(),
            Err(error) => self.app.set_status(UiStatus::Error(error.to_string())),
        }
    }
}

fn media_owner(owner_type: &str, id: &str) -> Option<MediaOwner> {
    match owner_type {
        "person" => Some(MediaOwner::Person(id.to_string())),
        "family" => Some(MediaOwner::Family(id.to_string())),
        "fact" => Some(MediaOwner::Event(id.to_string())),
        "source" => Some(MediaOwner::Source(id.to_string())),
        "place" => Some(MediaOwner::Place(id.to_string())),
        _ => None,
    }
}

fn media_draft_for_path(path: &std::path::Path) -> MediaDraft {
    MediaDraft {
        id: None,
        file_path: path.to_string_lossy().to_string(),
        format: path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase(),
        caption: path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default()
            .to_string(),
        notes: String::new(),
    }
}

fn task_owner(owner_type: &str, id: &str) -> Option<TaskOwner> {
    match owner_type {
        "person" => Some(TaskOwner::Person(id.to_string())),
        "family" => Some(TaskOwner::Family(id.to_string())),
        "fact" => Some(TaskOwner::Event(id.to_string())),
        "source" => Some(TaskOwner::Source(id.to_string())),
        "citation" => Some(TaskOwner::Citation(id.to_string())),
        "place" => Some(TaskOwner::Place(id.to_string())),
        "media" => Some(TaskOwner::Media(id.to_string())),
        _ => None,
    }
}

fn task_ui_group_edit(record: &crate::db::groups::GroupRecord) -> crate::gui::groups::GroupEdit {
    crate::gui::groups::GroupEdit::from_record(record)
}

/// Parses a full day/month/year date for calendar events.
fn exact_calendar_date(value: &str) -> Option<crate::model::date::DateParts> {
    let canonical = crate::model::date::canonicalize(value).ok()?;
    crate::model::date::exact_parts(&canonical)
        .filter(|parts| parts.month.is_some() && parts.day.is_some())
}

fn push_timeline(
    entries: &mut Vec<crate::report::timeline::TimelineEntry>,
    index: &mut HashMap<String, usize>,
    key: String,
    entry: crate::report::timeline::TimelineEntry,
    merge: bool,
) {
    if merge {
        if let Some(&existing) = index.get(&key) {
            let current = &mut entries[existing];
            if !current.person.split(" & ").any(|name| name == entry.person) {
                current.person = format!("{} & {}", current.person, entry.person);
            }
            current.age = None;
            return;
        }
        index.insert(key, entries.len());
    }
    entries.push(entry);
}

fn timeline_age(birth: Option<&str>, date: &str) -> Option<String> {
    if date.trim().is_empty() {
        return None;
    }
    crate::model::age::age_at(birth, Some(date)).map(|age| age.to_string())
}

fn fact_detail(fact: &crate::db::facts::PersonFact) -> String {
    let mut parts = Vec::new();
    if let Some(value) = fact
        .value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        parts.push(value.to_string());
    }
    if let Some(role) = fact
        .role
        .as_deref()
        .map(str::trim)
        .filter(|role| !role.is_empty())
    {
        parts.push(format!("Role: {role}"));
    }
    if let Some(principal) = fact
        .principal
        .as_deref()
        .map(str::trim)
        .filter(|principal| !principal.is_empty())
    {
        parts.push(format!("Principal: {principal}"));
    }
    if !fact.participants.is_empty() {
        parts.push(format!(
            "Participants: {}",
            fact.participants
                .iter()
                .map(|participant| format!(
                    "{} ({})",
                    participant.person_name, participant.role_label
                ))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    parts.join(" \u{00b7} ")
}

fn coordinates_text(latitude: Option<f64>, longitude: Option<f64>) -> String {
    match (latitude, longitude) {
        (Some(latitude), Some(longitude)) => format!("{latitude:.4}, {longitude:.4}"),
        (Some(latitude), None) => format!("{latitude:.4}"),
        (None, Some(longitude)) => format!("{longitude:.4}"),
        (None, None) => String::new(),
    }
}

fn text_chapter_html(body: &str) -> String {
    body.split("\n\n")
        .map(str::trim)
        .filter(|paragraph| !paragraph.is_empty())
        .map(|paragraph| {
            format!(
                "<p>{}</p>",
                crate::report::html::escape_html(paragraph).replace('\n', "<br>")
            )
        })
        .collect()
}

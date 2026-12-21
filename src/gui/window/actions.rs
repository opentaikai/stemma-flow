//! Tree lifecycle actions, tabs and feature wiring.

use crate::app;
use crate::app::UiStatus;
use crate::db::dataclean::DataCleanSelection;
use crate::db::find::{FindResults, FindTarget};
use crate::db::focused::FocusedMode;
use crate::db::groups::GroupSummary;
use crate::db::media::{MediaDraft, MediaOwner};
use crate::db::merge::MergeDraft;
use crate::db::notes::NoteOwner;
use crate::db::people::PersonDetails;
use crate::db::people_page::PeoplePageRequest;
use crate::db::records::page_request;
use crate::db::search_replace::ReplaceSelection;
use crate::db::sources::SourceDraft;
use crate::db::tasks::TaskOwner;
use crate::geocode::GazetteerHit;
use crate::gui::advanced_search::{self as advanced_search_ui, AdvancedSearchEvent};
use crate::gui::associations::{self as associations_dialog};
use crate::gui::associations_view::{self as association_view_ui, AssociationViewEvent};
use crate::gui::citations_view::{self as citations_view_ui, CitationsViewEvent};
use crate::gui::couples::{self as couples_ui, CouplesEvent};
use crate::gui::database_tools::{self as database_tools_ui, DatabaseToolsEvent};
use crate::gui::dataclean::{self as dataclean_ui, DataCleanEvent};
use crate::gui::date_calculator;
use crate::gui::dialogs;
use crate::gui::event_comparison;
use crate::gui::event_editor::{self, EventEditorOutcome};
use crate::gui::events::{self as events_ui, EventsEvent};
use crate::gui::export_dialog;
use crate::gui::fact_types::{self, FactTypesEvent};
use crate::gui::file_prompt::{
    self as file_prompt_ui, FilePromptEvent, FilePromptKind, FilePromptRequest,
};
use crate::gui::find_everywhere::{self as find_ui, FindEvent};
use crate::gui::gazetteer::{self as gazetteer_ui, GazetteerEvent};
use crate::gui::geocode::{self as geocode_ui, GeocodeEvent};
use crate::gui::inspector;
use crate::gui::inspector::NewPersonOutcome;
use crate::gui::inspector::NewPersonState;
use crate::gui::labels::{self as label_ui, LabelEvent};
use crate::gui::layout::{build_pedigree_scene, build_scene};
use crate::gui::lds as lds_ui;
use crate::gui::map as map_ui;
use crate::gui::media::{self as media_ui, MediaAttachOutcome, MediaAttachState, MediaEvent};
use crate::gui::media_repair::{self as media_repair_ui, MediaRepairEvent};
use crate::gui::merge as merge_dialog;
use crate::gui::merge::MergeEvent;
use crate::gui::notes_view::{self as notes_view_ui, NotesViewEvent};
use crate::gui::pedigree;
use crate::gui::place_clean as place_clean_ui;
use crate::gui::places::{self, PlacesEvent};
use crate::gui::problems::ProblemsEvent;
use crate::gui::repositories::{self, RepositoriesEvent};
use crate::gui::research::{self as research_ui, ResearchEvent};
use crate::gui::search_replace::{self as search_replace_ui, SearchReplaceEvent};
use crate::gui::semantic_check::{self as semantic_check_ui, SemanticCheckEvent};
use crate::gui::soundex;
use crate::gui::sources::{self, SourcesEvent};
use crate::gui::tasks::{self as task_ui, TaskAttachOutcome, TaskAttachState, TaskEvent};
use crate::gui::view_mode::ViewMode;
use crate::gui::watchlist;
use crate::gui::watchlist::WatchEvent;
use crate::gui::welcome;
use crate::model::dataclean::DataCleanPlan;
use crate::model::geocode::GeocodeResult;
use crate::model::media_repair::MediaRepairMatch;
use crate::model::relationship::Kinship;
use crate::report::research_log::ResearchLogReport;
use eframe::Frame;
use egui::{Align, Layout, Ui};
use std::path::{Path, PathBuf};

use super::RECENT_TREES_KEY;
use super::RelationshipCache;
use super::focused_graph::{self, FocusedGraphAction, FocusedGraphState};
use super::large_jobs::LargeTreeResponse;
use super::large_tree::{LargeTreeAction, LargeTreePreview, LargeTreeView};
use super::loading::{load_error, pan_centering};
use super::paged_people::{self, PAGE_SIZE};
use super::records_browser::{self, RecordsAction};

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
            FilePromptEvent::Request(request) => {
                let FilePromptRequest {
                    kind,
                    primary,
                    secondary,
                } = request;
                match kind {
                    FilePromptKind::NewTree => self.create_new_tree_at(primary, frame),
                    FilePromptKind::OpenTree => self.open_tree_prompt_at(primary, frame),
                    FilePromptKind::ImportGedcom => {
                        self.file_prompt.close();
                        self.app.begin_import(primary);
                    }
                    FilePromptKind::ImportNewTree => {
                        let Some(target) = secondary else {
                            return;
                        };
                        self.file_prompt.close();
                        self.app.begin_import_new(primary, target);
                    }
                    FilePromptKind::ExportGedcom => {
                        self.file_prompt.close();
                        self.app
                            .begin_export_with_options(self.export_options, primary);
                    }
                }
            }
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
            Err(error) => self.file_prompt.error = Some(super::error_text(&error)),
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

    /// Moves a tree activated by a background job into the recent list.
    pub(super) fn apply_pending_recent(&mut self) -> bool {
        let Some(path) = self.app.take_pending_recent_path() else {
            return false;
        };
        welcome::push_recent(&mut self.recent, path, welcome::RECENT_CAP);
        true
    }

    pub(super) fn save_recent(&mut self, frame: &mut Frame) {
        if let Some(storage) = frame.storage_mut() {
            eframe::set_value(storage, RECENT_TREES_KEY, &self.recent);
        }
    }

    /// Renders whichever large-tree view is active.
    pub(super) fn large_tree_view(&mut self, ui: &mut Ui) {
        let view = match self.large_tree.as_ref() {
            Some(state) => state.view,
            None => return,
        };
        match view {
            LargeTreeView::Overview => self.large_tree_landing(ui),
            LargeTreeView::People => self.large_tree_people(ui),
            LargeTreeView::Records => self.records_view(ui),
            LargeTreeView::Graph => self.focused_graph_view(ui),
        }
    }

    /// Renders the search-first landing view used above the scale threshold.
    pub(super) fn large_tree_landing(&mut self, ui: &mut Ui) {
        let action = match self.large_tree.as_mut() {
            Some(state) => super::large_tree::show(ui, state),
            None => return,
        };
        match action {
            Some(LargeTreeAction::Search) => self.run_large_tree_search(),
            Some(LargeTreeAction::CancelSearch) => {
                self.large_jobs.cancel_search();
                if let Some(state) = self.large_tree.as_mut() {
                    state.search_token = None;
                    state.search_phase = None;
                    state.search_progress = None;
                }
            }
            Some(LargeTreeAction::BrowsePeople) => {
                if let Some(state) = self.large_tree.as_mut() {
                    state.view = LargeTreeView::People;
                    state.people.dirty = true;
                }
            }
            Some(LargeTreeAction::BrowseRecords) => {
                if let Some(state) = self.large_tree.as_mut() {
                    state.view = LargeTreeView::Records;
                    state.records.dirty = true;
                }
            }
            Some(LargeTreeAction::OpenPerson(person_id)) => {
                self.open_large_tree_person(&person_id);
            }
            Some(LargeTreeAction::OpenGraph(person_id)) => {
                let name = self
                    .large_tree
                    .as_ref()
                    .and_then(|state| state.preview.as_ref())
                    .filter(|preview| preview.person_id == person_id)
                    .map(|preview| preview.name.clone())
                    .unwrap_or_default();
                self.open_focused_graph(&person_id, name);
            }
            None => {}
        }
    }

    /// Renders the SQL-backed People page and handles its actions.
    pub(super) fn large_tree_people(&mut self, ui: &mut Ui) {
        self.ensure_paged_people();
        let action = match self.large_tree.as_mut() {
            Some(state) => paged_people::show(ui, &mut state.people),
            None => return,
        };
        match action {
            Some(paged_people::PagedPeopleAction::OpenPerson(person_id)) => {
                if let Some(state) = self.large_tree.as_mut() {
                    state.view = LargeTreeView::Overview;
                }
                self.open_large_tree_person(&person_id);
            }
            Some(paged_people::PagedPeopleAction::BackToOverview) => {
                if let Some(state) = self.large_tree.as_mut() {
                    state.view = LargeTreeView::Overview;
                }
            }
            Some(paged_people::PagedPeopleAction::Cancel) => {
                self.large_jobs.cancel_people();
                if let Some(state) = self.large_tree.as_mut() {
                    state.people.token = None;
                    state.people.loading = false;
                }
            }
            None => {}
        }
    }

    /// Dispatches the current People page when the view is dirty.
    pub(super) fn ensure_paged_people(&mut self) {
        let Some(path) = self.app.active_db().map(Path::to_path_buf) else {
            return;
        };
        let request = {
            let Some(state) = self.large_tree.as_ref() else {
                return;
            };
            if !state.people.dirty {
                return;
            }
            let after = state
                .people
                .cursors
                .get(state.people.page)
                .cloned()
                .flatten();
            PeoplePageRequest {
                filter: state.people.submitted_query.clone(),
                sort: state.people.sort,
                ascending: state.people.ascending,
                after,
                limit: PAGE_SIZE,
            }
        };
        match self.large_jobs.begin_people_page(&path, request) {
            Ok(token) => {
                if let Some(state) = self.large_tree.as_mut() {
                    state.people.token = Some(token);
                    state.people.loading = true;
                    state.people.dirty = false;
                    state.people.error = None;
                }
            }
            Err(error) => {
                if let Some(state) = self.large_tree.as_mut() {
                    state.people.token = None;
                    state.people.loading = false;
                    state.people.dirty = false;
                    state.people.error = Some(error);
                }
            }
        }
    }

    /// Dispatches the current global record page when dirty.
    pub(super) fn ensure_records_page(&mut self) {
        let Some(path) = self.app.active_db().map(Path::to_path_buf) else {
            return;
        };
        let request = {
            let Some(state) = self.large_tree.as_ref() else {
                return;
            };
            if !state.records.dirty {
                return;
            }
            let after = state
                .records
                .cursors
                .get(state.records.page)
                .copied()
                .flatten();
            page_request(state.records.kind, &state.records.submitted_filter, after)
        };
        match self.large_jobs.begin_records_page(&path, request) {
            Ok(token) => {
                if let Some(state) = self.large_tree.as_mut() {
                    state.records.token = Some(token);
                    state.records.loading = true;
                    state.records.dirty = false;
                    state.records.error = None;
                }
            }
            Err(error) => {
                if let Some(state) = self.large_tree.as_mut() {
                    state.records.token = None;
                    state.records.loading = false;
                    state.records.dirty = false;
                    state.records.error = Some(error);
                }
            }
        }
    }

    /// Renders the paged global record lists.
    pub(super) fn records_view(&mut self, ui: &mut Ui) {
        self.ensure_records_page();
        let action = match self.large_tree.as_mut() {
            Some(state) => records_browser::show(ui, &mut state.records),
            None => return,
        };
        match action {
            Some(RecordsAction::BackToOverview) => {
                if let Some(state) = self.large_tree.as_mut() {
                    state.view = LargeTreeView::Overview;
                }
            }
            Some(RecordsAction::Cancel) => {
                self.large_jobs.cancel_records();
                if let Some(state) = self.large_tree.as_mut() {
                    state.records.token = None;
                    state.records.loading = false;
                }
            }
            None => {}
        }
    }

    pub(super) fn open_focused_graph(&mut self, person_id: &str, name: String) {
        if let Some(state) = self.large_tree.as_mut() {
            state.graph = Some(FocusedGraphState::new(person_id.to_string(), name));
            state.view = LargeTreeView::Graph;
        }
    }

    /// Renders the focused graph and applies its actions.
    pub(super) fn focused_graph_view(&mut self, ui: &mut Ui) {
        self.ensure_focused_graph();
        self.ensure_focused_context();
        let surname_first = self.session.tree_settings.surname_first;
        let root_person_id = self.session.tree_settings.root_person_id.clone();
        let action = match self.large_tree.as_mut() {
            Some(state) => match state.graph.as_mut() {
                Some(graph) => {
                    focused_graph::show(ui, graph, surname_first, root_person_id.as_deref())
                }
                None => {
                    state.view = LargeTreeView::Overview;
                    return;
                }
            },
            None => return,
        };
        match action {
            Some(FocusedGraphAction::Back) => {
                if let Some(state) = self.large_tree.as_mut() {
                    state.view = LargeTreeView::Overview;
                }
            }
            Some(FocusedGraphAction::Cancel) => {
                self.large_jobs.cancel_focused();
                self.large_jobs.cancel_context();
                if let Some(graph) = self
                    .large_tree
                    .as_mut()
                    .and_then(|state| state.graph.as_mut())
                {
                    graph.tree_token = None;
                    graph.context_token = None;
                    graph.loading = false;
                    graph.context_loading = false;
                    graph.dirty = false;
                    graph.context_dirty = false;
                }
            }
            Some(FocusedGraphAction::SelectPerson(person_id)) => {
                if let Some(graph) = self
                    .large_tree
                    .as_mut()
                    .and_then(|state| state.graph.as_mut())
                {
                    graph.selected = Some(person_id);
                    graph.context = None;
                    graph.context_dirty = true;
                }
                self.ensure_focused_context();
            }
            Some(FocusedGraphAction::SetRoot { person_id, name }) => {
                if let Some(graph) = self
                    .large_tree
                    .as_mut()
                    .and_then(|state| state.graph.as_mut())
                {
                    graph.root_id = person_id.clone();
                    graph.root_name = name;
                    graph.selected = Some(person_id);
                    graph.dirty = true;
                    graph.context = None;
                    graph.context_dirty = true;
                }
                self.ensure_focused_graph();
                self.ensure_focused_context();
            }
            None => {}
        }
    }

    /// Dispatches the focused subset load when needed.
    pub(super) fn ensure_focused_graph(&mut self) {
        let Some(path) = self.app.active_db().map(Path::to_path_buf) else {
            return;
        };
        let (root_id, mode, generations) = {
            let Some(graph) = self
                .large_tree
                .as_ref()
                .and_then(|state| state.graph.as_ref())
            else {
                return;
            };
            if !graph.dirty {
                return;
            }
            (graph.root_id.clone(), graph.mode, graph.generations)
        };
        match self
            .large_jobs
            .begin_focused_tree(&path, root_id, mode, generations)
        {
            Ok(token) => {
                if let Some(graph) = self
                    .large_tree
                    .as_mut()
                    .and_then(|state| state.graph.as_mut())
                {
                    graph.tree_token = Some(token);
                    graph.loading = true;
                    graph.dirty = false;
                    graph.error = None;
                }
            }
            Err(error) => {
                if let Some(graph) = self
                    .large_tree
                    .as_mut()
                    .and_then(|state| state.graph.as_mut())
                {
                    graph.tree_token = None;
                    graph.loading = false;
                    graph.dirty = false;
                    graph.error = Some(error);
                }
            }
        }
    }

    /// Dispatches the selected person's immediate relatives when needed.
    pub(super) fn ensure_focused_context(&mut self) {
        let Some(path) = self.app.active_db().map(Path::to_path_buf) else {
            return;
        };
        let selected = {
            let Some(graph) = self
                .large_tree
                .as_ref()
                .and_then(|state| state.graph.as_ref())
            else {
                return;
            };
            if !graph.context_dirty {
                return;
            }
            graph.selected.clone()
        };
        let Some(person_id) = selected else {
            if let Some(graph) = self
                .large_tree
                .as_mut()
                .and_then(|state| state.graph.as_mut())
            {
                graph.context = None;
                graph.context_loading = false;
                graph.context_dirty = false;
            }
            return;
        };
        let surname_first = self.session.tree_settings.surname_first;
        match self
            .large_jobs
            .begin_person_context(&path, person_id, surname_first)
        {
            Ok(token) => {
                if let Some(graph) = self
                    .large_tree
                    .as_mut()
                    .and_then(|state| state.graph.as_mut())
                {
                    graph.context_token = Some(token);
                    graph.context_loading = true;
                    graph.context_dirty = false;
                    graph.error = None;
                }
            }
            Err(error) => {
                if let Some(graph) = self
                    .large_tree
                    .as_mut()
                    .and_then(|state| state.graph.as_mut())
                {
                    graph.context_token = None;
                    graph.context_loading = false;
                    graph.context_dirty = false;
                    graph.error = Some(error);
                }
            }
        }
    }

    /// Applies completed large-tree worker responses.
    pub(super) fn poll_large_tree_jobs(&mut self) {
        let responses = self.large_jobs.poll();
        if responses.is_empty() {
            return;
        }
        let surname_first = self.session.tree_settings.surname_first;
        let mut reload_context = false;
        for response in responses {
            match response {
                LargeTreeResponse::SearchProgress {
                    token,
                    phase,
                    done,
                    total,
                } => {
                    if let Some(state) = self.large_tree.as_mut()
                        && state.search_token == Some(token)
                    {
                        state.search_phase = Some(phase);
                        state.search_progress = Some((done, total));
                    }
                }
                LargeTreeResponse::Search { token, result } => {
                    let Some(state) = self.large_tree.as_mut() else {
                        continue;
                    };
                    if state.search_token != Some(token) {
                        continue;
                    }
                    match result {
                        Ok(results) => {
                            state.results = results;
                            state.searched = true;
                            state.preview = None;
                            state.error = None;
                        }
                        Err(error) => state.error = Some(error),
                    }
                    state.search_token = None;
                    state.search_phase = None;
                    state.search_progress = None;
                }
                LargeTreeResponse::PeoplePage { token, result } => {
                    let Some(state) = self.large_tree.as_mut() else {
                        continue;
                    };
                    if state.people.token != Some(token) {
                        continue;
                    }
                    state.people.token = None;
                    state.people.loading = false;
                    match result {
                        Ok((page, vitals)) => {
                            state.people.rows = page
                                .people
                                .iter()
                                .map(|person| {
                                    watchlist::person_row(
                                        person,
                                        vitals.get(&person.id),
                                        None,
                                        &[],
                                        None,
                                        surname_first,
                                        None,
                                    )
                                })
                                .collect();
                            state.people.total = page.total;
                            state.people.next = page.next;
                            state.people.error = None;
                        }
                        Err(error) => state.people.error = Some(error),
                    }
                }
                LargeTreeResponse::FocusedTree { token, result } => {
                    let Some(state) = self.large_tree.as_mut() else {
                        continue;
                    };
                    let Some(graph) = state.graph.as_mut() else {
                        continue;
                    };
                    if graph.tree_token != Some(token) {
                        continue;
                    }
                    graph.tree_token = None;
                    graph.loading = false;
                    match result {
                        Ok(tree) => {
                            let scene = match graph.mode {
                                FocusedMode::Pedigree => build_pedigree_scene(
                                    &tree,
                                    &graph.root_id,
                                    graph.generations,
                                    surname_first,
                                ),
                                FocusedMode::Family | FocusedMode::Descendants => {
                                    build_scene(&tree, surname_first)
                                }
                            };
                            graph.tree = tree;
                            graph.canvas.replace_scene(scene);
                            graph.canvas.pending_framing = true;
                            graph.error = None;
                            if graph.selected.as_deref().is_none_or(|id| {
                                !graph.tree.people.iter().any(|person| person.id == id)
                            }) {
                                graph.selected = Some(graph.root_id.clone());
                                graph.context_dirty = true;
                            }
                            reload_context |= graph.context_dirty;
                        }
                        Err(error) => graph.error = Some(error),
                    }
                }
                LargeTreeResponse::RecordsPage { token, result } => {
                    let Some(state) = self.large_tree.as_mut() else {
                        continue;
                    };
                    if state.records.token != Some(token) {
                        continue;
                    }
                    state.records.token = None;
                    state.records.loading = false;
                    match result {
                        Ok(page) => {
                            state.records.rows = page.rows;
                            state.records.total = page.total;
                            state.records.next = page.next;
                            state.records.error = None;
                        }
                        Err(error) => state.records.error = Some(error),
                    }
                }
                LargeTreeResponse::PersonContext { token, result } => {
                    let Some(state) = self.large_tree.as_mut() else {
                        continue;
                    };
                    let Some(graph) = state.graph.as_mut() else {
                        continue;
                    };
                    if graph.context_token != Some(token) {
                        continue;
                    }
                    graph.context_token = None;
                    graph.context_loading = false;
                    match *result {
                        Ok(Some(context)) => {
                            if graph.selected.as_deref() == Some(context.person.id.as_str()) {
                                if graph.root_id == context.person.id {
                                    graph.root_name = crate::model::name::format_name(
                                        &context.person.name_prefix,
                                        &context.person.given_name,
                                        &context.person.middle_name,
                                        &context.person.surname,
                                        &context.person.name_suffix,
                                        surname_first,
                                    );
                                }
                                graph.context = Some(context);
                                graph.error = None;
                            }
                        }
                        Ok(None) => graph.context = None,
                        Err(error) => graph.error = Some(error),
                    }
                }
                LargeTreeResponse::Cancelled { token } => {
                    if let Some(state) = self.large_tree.as_mut() {
                        if state.search_token == Some(token) {
                            state.search_token = None;
                            state.search_phase = None;
                            state.search_progress = None;
                        }
                        if state.people.token == Some(token) {
                            state.people.token = None;
                            state.people.loading = false;
                        }
                        if state.records.token == Some(token) {
                            state.records.token = None;
                            state.records.loading = false;
                        }
                        if let Some(graph) = state.graph.as_mut() {
                            if graph.tree_token == Some(token) {
                                graph.tree_token = None;
                                graph.loading = false;
                                graph.dirty = false;
                            }
                            if graph.context_token == Some(token) {
                                graph.context_token = None;
                                graph.context_loading = false;
                                graph.context_dirty = false;
                            }
                        }
                    }
                }
            }
        }
        if reload_context {
            self.ensure_focused_context();
        }
    }

    pub(super) fn run_large_tree_search(&mut self) {
        let Some(state) = self.large_tree.as_ref() else {
            return;
        };
        let query = state.query.trim().to_string();
        if query.is_empty() {
            self.large_jobs.cancel_search();
            if let Some(state) = self.large_tree.as_mut() {
                state.submitted_query.clear();
                state.results = FindResults::default();
                state.searched = false;
                state.search_token = None;
                state.search_phase = None;
                state.search_progress = None;
                state.error = None;
            }
            return;
        }
        let Some(path) = self.app.active_db().map(Path::to_path_buf) else {
            return;
        };
        let surname_first = self.session.tree_settings.surname_first;
        self.large_jobs.cancel_search();
        match self
            .large_jobs
            .begin_search(&path, query.clone(), surname_first)
        {
            Ok(token) => {
                if let Some(state) = self.large_tree.as_mut() {
                    state.submitted_query = query;
                    state.search_token = Some(token);
                    state.search_phase = None;
                    state.search_progress = None;
                    state.error = None;
                }
            }
            Err(error) => {
                if let Some(state) = self.large_tree.as_mut() {
                    state.search_token = None;
                    state.search_phase = None;
                    state.search_progress = None;
                    state.error = Some(error);
                }
            }
        }
    }

    pub(super) fn open_large_tree_person(&mut self, person_id: &str) {
        let loaded = self.app.with_conn(|conn| {
            let person = crate::db::people::load_person(conn, person_id)?
                .ok_or_else(|| crate::db::DbError::not_found("person", person_id))?;
            let details = crate::db::people::load_person_details(conn, person_id)?
                .ok_or_else(|| crate::db::DbError::not_found("person", person_id))?;
            Ok((person, details))
        });
        match loaded {
            Ok((person, details)) => {
                let name = crate::model::name::format_name(
                    &person.name_prefix,
                    &person.given_name,
                    &person.middle_name,
                    &person.surname,
                    &person.name_suffix,
                    self.session.tree_settings.surname_first,
                );
                if let Some(state) = self.large_tree.as_mut() {
                    state.preview = Some(LargeTreePreview {
                        person_id: person_id.to_string(),
                        name: if name.is_empty() {
                            person_id.to_string()
                        } else {
                            name
                        },
                        details,
                    });
                    state.error = None;
                }
            }
            Err(error) => {
                if let Some(state) = self.large_tree.as_mut() {
                    state.error = Some(super::error_text(&error));
                }
            }
        }
    }

    /// Renders a secondary reference view in the collapsible right drawer.
    pub(super) fn secondary_drawer(&mut self, ui: &mut Ui, view: ViewMode) {
        let mut collapse = false;
        ui.horizontal(|ui| {
            ui.heading(crate::i18n::tr(view.label_key()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .button("×")
                    .on_hover_text(crate::i18n::tr("view_mode.collapse_drawer"))
                    .clicked()
                {
                    collapse = true;
                }
            });
        });
        if collapse {
            self.view = ViewMode::Graph;
            return;
        }
        ui.separator();
        match view {
            ViewMode::Couples => self.couples_tab(ui),
            ViewMode::Associations => self.associations_tab(ui),
            ViewMode::Places => self.places_tab(ui),
            ViewMode::Events => self.events_tab(ui),
            ViewMode::Research => self.research_tab(ui),
            ViewMode::Notes => self.notes_tab(ui),
            ViewMode::Citations => self.citations_tab(ui),
            ViewMode::Sources => self.sources_tab(ui),
            ViewMode::Repositories => self.repositories_tab(ui),
            ViewMode::FactTypes => self.fact_types_tab(ui),
            ViewMode::Graph | ViewMode::People | ViewMode::Map | ViewMode::Media => {}
        }
    }

    /// Renders the Watch List tab and applies the grid's events.
    pub(super) fn watch_list(&mut self, ui: &mut Ui) {
        let events = watchlist::show(
            ui,
            &mut self.watch,
            &self.session.rows,
            self.app.selected_person_id(),
            &self.config.people_columns,
            self.session.tree_settings.root_person_id.as_deref(),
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
                let before = crate::model::people_columns::column_visible(
                    &self.config.people_columns,
                    crate::model::people_columns::PeopleColumn::RelationshipToRoot,
                );
                self.config.people_columns = columns;
                let after = crate::model::people_columns::column_visible(
                    &self.config.people_columns,
                    crate::model::people_columns::PeopleColumn::RelationshipToRoot,
                );
                if let Err(error) = self.config.save() {
                    self.app.set_status(UiStatus::Error(error));
                }
                if before != after {
                    self.recompute_rows();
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
                    .preview_search_replace(&request, self.session.tree_settings.surname_first)
                {
                    Ok(plan) => self.search_replace.set_plan(plan),
                    Err(error) => self.search_replace.error = Some(super::error_text(&error)),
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
                            .inspector
                            .person_editor
                            .as_ref()
                            .map(|editor| editor.person_id.clone());
                        self.search_replace =
                            crate::gui::search_replace::SearchReplaceState::default();
                        self.inspector.inspected = None;
                        self.inspector.associations.clear();
                        self.inspector.associations_owner = None;
                        self.inspector.person_notes_owner = None;
                        self.association_view.loaded = false;
                        self.places.loaded = false;
                        self.notes.loaded = false;
                        self.citations_view.loaded = false;
                        self.inspector.names = crate::gui::names::NamesState::default();
                        self.media = crate::gui::media::MediaState::default();
                        self.media_attach = None;
                        self.inspector.notes = crate::gui::notes::NotesState::default();
                        self.watch.mark_dirty();
                        self.apply_pending_changes();
                        if let Some(id) = editor_id {
                            self.inspector.person_editor = self.build_person_editor(&id);
                        }
                    }
                    Err(error) => self.search_replace.error = Some(super::error_text(&error)),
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
            .find_everywhere(&query, self.session.tree_settings.surname_first)
        {
            Ok(results) => {
                self.find.submitted_query = query;
                self.find.results = results;
                self.find.searched = true;
                self.find.error = None;
            }
            Err(error) => self.find.error = Some(super::error_text(&error)),
        }
    }

    fn open_find_target(&mut self, target: FindTarget) {
        match target {
            FindTarget::Person(id) => self.focus_person(&id),
            FindTarget::Family(id) => self.open_couple_family(&id),
            FindTarget::Place(id) => {
                self.view = ViewMode::Places;
                self.load_place_draft(&id);
            }
            FindTarget::Source(id) => {
                self.view = ViewMode::Sources;
                self.load_source_draft(&id);
            }
            FindTarget::Repository(id) => {
                self.view = ViewMode::Repositories;
                self.load_repository_draft(&id);
            }
            FindTarget::Task(id) => {
                self.view = ViewMode::Research;
                self.research.tab = research_ui::ResearchTab::Tasks;
                self.load_task_draft(&id);
            }
            FindTarget::Group(id) => {
                self.view = ViewMode::Research;
                self.research.tab = research_ui::ResearchTab::Groups;
                self.load_group_draft(&id);
            }
            FindTarget::Media(id) => {
                self.view = ViewMode::Media;
                self.load_media_draft(&id);
            }
            FindTarget::FactType(key) => {
                self.view = ViewMode::FactTypes;
                self.load_fact_type_draft(&key);
            }
        }
    }

    /// Rebuilds the couple list lazily after a person detail edit.
    pub(super) fn ensure_couple_rows(&mut self) {
        if !self.couple_rows_stale {
            return;
        }
        self.couple_rows = crate::model::couples::couples(
            &self.session.tree,
            &self.session.marriages,
            self.session.tree_settings.surname_first,
        );
        self.couple_rows_stale = false;
        self.couples.mark_dirty();
    }

    pub(super) fn couples_tab(&mut self, ui: &mut Ui) {
        self.ensure_couple_rows();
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
            .session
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
        self.view = ViewMode::Graph;
        self.rebuild_scene_layout();
        self.canvas.pending_framing = true;
    }

    pub(super) fn associations_tab(&mut self, ui: &mut Ui) {
        if !self.association_view.loaded {
            match self
                .app
                .list_all_associations(self.session.tree_settings.surname_first)
            {
                Ok(rows) => {
                    self.association_rows = rows;
                    self.association_view.loaded = true;
                    self.association_view.mark_dirty();
                }
                Err(error) => self.app.set_status(super::error_status(error)),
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
                        self.inspector.pending_association =
                            Some(associations_dialog::AssociationForm {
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
                        self.inspector.associations_owner = None;
                        self.sync_associations();
                    }
                    Err(error) => self.app.set_status(super::error_status(error)),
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
                    self.inspector.citations.loaded = false;
                    self.citations_view.loaded = false;
                    self.repositories.loaded = false;
                    self.reload_sources();
                }
                Err(error) => self.sources.error = Some(super::error_text(&error)),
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
                    self.inspector.citations.loaded = false;
                    self.citations_view.loaded = false;
                    self.repositories.loaded = false;
                    self.reload_sources();
                }
                Err(error) => self.sources.error = Some(super::error_text(&error)),
            },
            SourcesEvent::Merge {
                source_id,
                target_id,
            } => match self.app.merge_sources(&source_id, &target_id) {
                Ok(_) => {
                    self.sources.selected = Some(target_id);
                    self.sources.merge_open = false;
                    self.sources.merge_target = None;
                    self.inspector.citations.loaded = false;
                    self.citations_view.loaded = false;
                    self.repositories.loaded = false;
                    self.reload_sources();
                }
                Err(error) => self.sources.error = Some(super::error_text(&error)),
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

    pub(super) fn events_tab(&mut self, ui: &mut Ui) {
        if !self.events.loaded {
            self.reload_events();
        }
        if let Some(event) = events_ui::show(
            ui,
            &mut self.events,
            &self.session.tree,
            self.session.tree_settings.surname_first,
        ) {
            self.apply_events_event(event);
        }
    }

    pub(super) fn notes_tab(&mut self, ui: &mut Ui) {
        if !self.notes.loaded {
            self.reload_notes();
        }
        if let Some(event) = notes_view_ui::show(ui, &mut self.notes) {
            self.apply_notes_event(event);
        }
    }

    pub(super) fn reload_notes(&mut self) {
        match self
            .app
            .list_all_notes(self.session.tree_settings.surname_first)
        {
            Ok(notes) => {
                self.notes.notes = notes;
                self.notes.loaded = true;
                self.notes.error = None;
            }
            Err(error) => {
                self.notes.error = Some(super::error_text(&error));
                self.notes.loaded = true;
            }
        }
    }

    pub(super) fn citations_tab(&mut self, ui: &mut Ui) {
        if !self.citations_view.loaded {
            self.reload_citations_view();
        }
        if let Some(event) = citations_view_ui::show(ui, &mut self.citations_view) {
            self.apply_citations_view_event(event);
        }
    }

    pub(super) fn reload_citations_view(&mut self) {
        match self
            .app
            .list_all_citations(self.session.tree_settings.surname_first)
        {
            Ok(citations) => {
                self.citations_view.citations = citations;
                self.citations_view.loaded = true;
                self.citations_view.error = None;
                self.citations_view.sync_selection();
            }
            Err(error) => {
                self.citations_view.error = Some(super::error_text(&error));
                self.citations_view.loaded = true;
            }
        }
    }

    pub(super) fn apply_citations_view_event(&mut self, event: CitationsViewEvent) {
        match event {
            CitationsViewEvent::Save(edit) => match self.app.save_citation(&edit) {
                Ok(()) => {
                    self.inspector.citations.loaded = false;
                    if let Some(mut editor) = self.inspector.person_editor.take() {
                        let person_id = editor.person_id.clone();
                        self.fill_editor_citations(&mut editor.citations, &person_id);
                        self.inspector.person_editor = Some(editor);
                    }
                    self.citations_view.dirty = false;
                    self.citations_view.error = None;
                    self.reload_citations_view();
                }
                Err(error) => {
                    self.citations_view.error = Some(super::error_text(&error));
                }
            },
            CitationsViewEvent::OpenSource(source_id) => {
                self.view = ViewMode::Sources;
                self.load_source_draft(&source_id);
            }
            CitationsViewEvent::OpenPerson(person_id) => self.focus_person(&person_id),
            CitationsViewEvent::OpenFamily(family_id) => self.open_couple_family(&family_id),
            CitationsViewEvent::OpenEvent(event_id) => self.open_event_editor(&event_id),
            CitationsViewEvent::Notes { citation_id, title } => {
                self.open_notes(NoteOwner::Citation(citation_id), title);
            }
            CitationsViewEvent::Tasks { citation_id, title } => {
                self.open_tasks(TaskOwner::Citation(citation_id), title);
            }
        }
    }

    pub(super) fn apply_notes_event(&mut self, event: NotesViewEvent) {
        match event {
            NotesViewEvent::OpenOwner { owner, .. } => match owner {
                NoteOwner::Person(id) => self.focus_person(&id),
                NoteOwner::Family(id) => self.open_couple_family(&id),
                NoteOwner::Event(id) => self.open_event_editor(&id),
                NoteOwner::Citation(id) => {
                    self.citations_view.select(Some(&id));
                    self.view = ViewMode::Citations;
                }
                NoteOwner::Place(id) => {
                    self.view = ViewMode::Places;
                    self.load_place_draft(&id);
                }
            },
            NotesViewEvent::EditNote {
                owner,
                note_id,
                owner_label,
            } => {
                let title =
                    crate::i18n::tr_args("inspector.notes_title", &[("label", owner_label)]);
                self.open_notes_for_edit(owner, title, &note_id);
            }
        }
    }

    pub(super) fn reload_events(&mut self) {
        match self.app.list_events() {
            Ok(events) => {
                self.events.events = events;
                self.events.loaded = true;
                self.events.error = None;
            }
            Err(error) => {
                self.events.error = Some(super::error_text(&error));
                self.events.loaded = true;
            }
        }
    }

    pub(super) fn apply_events_event(&mut self, event: EventsEvent) {
        match event {
            EventsEvent::SelectPerson(person_id) => {
                self.app.set_selected_person(Some(person_id));
            }
            EventsEvent::SelectPlace(place_id) => {
                self.places.selected = Some(place_id);
                self.places.loaded = false;
                self.view = ViewMode::Places;
            }
        }
    }

    pub(super) fn reload_map(&mut self) {
        self.map.error = None;
        let places = match self.app.list_places() {
            Ok(places) => places,
            Err(error) => {
                self.map.error = Some(super::error_text(&error));
                self.map.loaded = true;
                return;
            }
        };
        let groups = match self.app.list_groups() {
            Ok(mut groups) => {
                for group in &mut groups {
                    if let Some(rule) = &group.rule {
                        group.member_count =
                            crate::gui::groups::rule_members(&self.session.rows, rule).len() as i64;
                    }
                }
                groups
            }
            Err(error) => {
                self.map.error = Some(super::error_text(&error));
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
            Some(rule) => crate::gui::groups::rule_members(&self.session.rows, rule)
                .into_iter()
                .map(|member| member.person_id)
                .collect(),
            None => match self
                .app
                .list_group_members(&group.id, self.session.tree_settings.surname_first)
            {
                Ok(members) => members.into_iter().map(|member| member.person_id).collect(),
                Err(error) => {
                    self.map.active_group = None;
                    self.map.visible_ids = None;
                    self.map.needs_fit = true;
                    self.map.error = Some(super::error_text(&error));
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
            Err(error) => {
                self.map.active_group = None;
                self.map.visible_ids = None;
                self.map.needs_fit = true;
                self.map.error = Some(super::error_text(&error));
            }
        }
    }

    pub(super) fn open_place_from_map(&mut self, id: String) {
        self.places.loaded = false;
        self.places.selected = Some(id);
        self.view = ViewMode::Places;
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
                    self.apply_pending_changes();
                    self.inspector.inspected = None;
                }
                Err(error) => self.places.error = Some(super::error_text(&error)),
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
                    self.apply_pending_changes();
                    self.inspector.inspected = None;
                }
                Err(error) => self.places.error = Some(super::error_text(&error)),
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
            Err(error) => {
                self.places.error = Some(super::error_text(&error));
                self.places.loaded = true;
            }
        }
    }

    pub(super) fn load_place_draft(&mut self, id: &str) {
        match (
            self.app.load_place(id),
            self.app
                .place_usage(id, self.session.tree_settings.surname_first),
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
            (Err(error), _) | (_, Err(error)) => {
                self.places.error = Some(super::error_text(&error))
            }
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
            Err(error) => self.places.error = Some(super::error_text(&error)),
        }
    }

    pub(super) fn open_lds_ordinances(&mut self, person_id: &str) {
        let title = self
            .session
            .tree
            .people
            .iter()
            .find(|person| person.id == person_id)
            .map(|person| {
                crate::gui::inspector::person_label(
                    person,
                    self.session.tree_settings.surname_first,
                )
            })
            .unwrap_or_else(|| person_id.to_string());
        match self.app.load_lds_ordinances(person_id) {
            Ok(ordinances) => {
                let (parents, spouses) = lds_ui::family_choices(
                    &self.session.tree,
                    person_id,
                    self.session.tree_settings.surname_first,
                );
                self.lds = Some(lds_ui::LdsOrdinanceState::open(
                    person_id.to_string(),
                    title,
                    ordinances,
                    parents,
                    spouses,
                ));
            }
            Err(error) => self.app.set_status(super::error_status(error)),
        }
    }

    pub(super) fn show_lds_ordinances(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.lds.take() else {
            return;
        };
        let event = lds_ui::show(
            ctx,
            &mut state,
            &self.session.tree,
            self.session.tree_settings.surname_first,
        );
        let mut keep = true;
        match event {
            Some(lds_ui::LdsEvent::Save(draft)) => {
                match self.app.save_lds_ordinance(&state.person_id, &draft) {
                    Ok(_) => self.reload_lds_ordinances(&mut state),
                    Err(error) => state.error = Some(super::error_text(&error)),
                }
            }
            Some(lds_ui::LdsEvent::Delete(id)) => {
                match self.app.delete_lds_ordinance(&state.person_id, &id) {
                    Ok(()) => self.reload_lds_ordinances(&mut state),
                    Err(error) => state.error = Some(super::error_text(&error)),
                }
            }
            Some(lds_ui::LdsEvent::Close) => keep = false,
            None => {}
        }
        if keep {
            self.lds = Some(state);
        }
    }

    fn reload_lds_ordinances(&self, state: &mut lds_ui::LdsOrdinanceState) {
        match self.app.load_lds_ordinances(&state.person_id) {
            Ok(ordinances) => {
                let (parents, spouses) = lds_ui::family_choices(
                    &self.session.tree,
                    &state.person_id,
                    self.session.tree_settings.surname_first,
                );
                state.set_data(ordinances, parents, spouses);
            }
            Err(error) => state.error = Some(super::error_text(&error)),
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
                self.apply_pending_changes();
                self.inspector.inspected = None;
                self.refresh_person_editor_after_event(person_id.as_deref());
            }
            Err(error) => {
                editor.error = Some(super::error_text(&error));
                self.event_editor = Some(editor);
            }
        }
    }

    pub(super) fn research_tab(&mut self, ui: &mut Ui) {
        if !self.research.tasks.loaded {
            self.reload_tasks();
        }
        if !self.research.groups.loaded {
            self.reload_groups();
        } else if self.research.groups.counts_dirty {
            self.refresh_group_member_counts();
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
            &self.session.tree.people,
            self.session.tree_settings.surname_first,
            &self.session.rows,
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
            (Err(error), _) | (_, Err(error)) => {
                self.research.tasks.error = Some(super::error_text(&error));
                self.research.tasks.loaded = true;
            }
        }
    }

    pub(super) fn load_task_draft(&mut self, id: &str) {
        match (
            self.app.load_task(id),
            self.app
                .list_task_links(id, self.session.tree_settings.surname_first),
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
            (Err(error), _) | (_, Err(error)) => {
                self.research.tasks.error = Some(super::error_text(&error));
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
                            crate::gui::groups::rule_members(&self.session.rows, rule).len() as i64;
                    }
                }
                self.research.groups.groups = groups;
                self.research.groups.loaded = true;
                self.research.groups.counts_dirty = false;
                self.research.groups.error = None;
                if let Some(id) = self.research.groups.selected.clone() {
                    self.load_group_draft(&id);
                }
            }
            Err(error) => {
                self.research.groups.error = Some(super::error_text(&error));
                self.research.groups.loaded = true;
            }
        }
    }

    pub(super) fn load_group_draft(&mut self, id: &str) {
        match self.app.load_group(id) {
            Ok(Some(record)) => {
                let members = self
                    .app
                    .list_group_members(id, self.session.tree_settings.surname_first)
                    .unwrap_or_default();
                let rule_members = record
                    .rule
                    .as_ref()
                    .map(|rule| crate::gui::groups::rule_members(&self.session.rows, rule))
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
            Err(error) => {
                self.research.groups.error = Some(super::error_text(&error));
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
            Some(criteria) => crate::gui::groups::rule_members(&self.session.rows, criteria),
            None => self.research.groups.members.clone(),
        };
        let members = members
            .into_iter()
            .map(|member| {
                let row = self
                    .session
                    .rows
                    .iter()
                    .find(|row| row.id == member.person_id);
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
            generated_at: crate::backup::timestamp_text(),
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
                let alerts = crate::model::problems::detect(
                    &self.session.tree,
                    &self.session.dates,
                    &self.session.marriages,
                );
                self.research.problems.alerts = alerts;
                self.research.problems.dismissed = dismissed;
                self.research.problems.error = None;
                self.research.problems.loaded = true;
            }
            Err(error) => {
                self.research.problems.error = Some(super::error_text(&error));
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
                Err(error) => self.research.problems.error = Some(super::error_text(&error)),
            },
            ProblemsEvent::Restore(key) => match self.app.restore_problem(&key) {
                Ok(()) => {
                    self.research.problems.dismissed.remove(&key);
                    self.research.problems.error = None;
                }
                Err(error) => self.research.problems.error = Some(super::error_text(&error)),
            },
            ProblemsEvent::ResetDismissals => match self.app.clear_problem_dismissals() {
                Ok(()) => {
                    self.research.problems.dismissed.clear();
                    self.research.problems.error = None;
                }
                Err(error) => self.research.problems.error = Some(super::error_text(&error)),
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
            generated_at: crate::backup::timestamp_text(),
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
                Err(error) => self.research.tasks.error = Some(super::error_text(&error)),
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
                Err(error) => self.research.tasks.error = Some(super::error_text(&error)),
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
                    Err(error) => self.research.tasks.error = Some(super::error_text(&error)),
                }
            }
        }
    }

    pub(super) fn reload_bookmarks(&mut self) {
        match self
            .app
            .list_bookmarks(self.session.tree_settings.surname_first)
        {
            Ok(bookmarks) => self.session.bookmarks = bookmarks,
            Err(error) => self.app.set_status(super::error_status(error)),
        }
    }

    pub(super) fn selected_is_bookmarked(&self) -> bool {
        self.app.selected_person_id().is_some_and(|id| {
            self.session
                .bookmarks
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

    pub(super) fn toggle_bookmark(&mut self, person_id: &str) {
        match self.app.toggle_bookmark(person_id) {
            Ok(_) => {
                self.reload_bookmarks();
                self.refresh_editor_bookmark(person_id);
            }
            Err(error) => self.app.set_status(super::error_status(error)),
        }
    }

    pub(super) fn remove_bookmark(&mut self, person_id: &str) {
        match self.app.remove_bookmark(person_id) {
            Ok(()) => {
                self.reload_bookmarks();
                self.refresh_editor_bookmark(person_id);
            }
            Err(error) => self.app.set_status(super::error_status(error)),
        }
    }

    pub(super) fn navigate_back(&mut self) {
        if let Some(person_id) = self.session.history.back().map(str::to_string) {
            self.session.pending_history_nav = Some(person_id.clone());
            self.focus_person(&person_id);
        }
    }

    pub(super) fn navigate_forward(&mut self) {
        if let Some(person_id) = self.session.history.forward().map(str::to_string) {
            self.session.pending_history_nav = Some(person_id.clone());
            self.focus_person(&person_id);
        }
    }

    pub(super) fn track_history(&mut self) {
        let current = self.app.selected_person_id().map(str::to_string);
        if let Some(pending) = self.session.pending_history_nav.take()
            && current.as_deref() == Some(pending.as_str())
        {
            return;
        }
        if let Some(person_id) = current {
            self.session.history.record(person_id);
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
            Err(error) => {
                self.research.labels.error = Some(super::error_text(&error));
                self.research.labels.loaded = true;
            }
        }
    }

    pub(super) fn load_label_draft(&mut self, id: &str) {
        match self.app.load_label(id) {
            Ok(Some(record)) => {
                let members = self
                    .app
                    .list_label_members(id, self.session.tree_settings.surname_first)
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
            Err(error) => self.research.labels.error = Some(super::error_text(&error)),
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
                    Some(rule) => crate::gui::groups::rule_members(&self.session.rows, rule),
                    None => self
                        .app
                        .list_group_members(&group.id, self.session.tree_settings.surname_first)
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
        for row in &mut self.session.rows {
            row.badges = map.get(&row.id).cloned().unwrap_or_default();
        }
        self.session.person_badges = map;
    }

    /// Recomputes badges for the people that changed without rebuilding the
    /// whole map or re-listing every group.
    pub(super) fn refresh_person_badges_for(&mut self, ids: &std::collections::BTreeSet<String>) {
        use crate::model::person_badge::{BadgeKind, PersonBadge};
        if ids.is_empty() {
            return;
        }
        let groups = self.app.list_groups().unwrap_or_default();
        for id in ids {
            let mut badges: Vec<PersonBadge> = {
                let Some(row) = self.session.row(id) else {
                    continue;
                };
                let document = row.search_document();
                let mut badges = Vec::new();
                // Rule groups badge their matches; manual groups list their
                // stored members. Manual membership in a rule group is not a
                // badge, matching the full rebuild.
                if let Ok(manual) = self.app.list_groups_for_person(id) {
                    for group in manual.into_iter().filter(|group| group.rule.is_none()) {
                        badges.push(PersonBadge {
                            name: group.name,
                            color: group.color,
                            kind: BadgeKind::Group,
                        });
                    }
                }
                for group in &groups {
                    if let Some(rule) = &group.rule
                        && document.matches(rule)
                    {
                        badges.push(PersonBadge {
                            name: group.name.clone(),
                            color: group.color,
                            kind: BadgeKind::Group,
                        });
                    }
                }
                if let Ok(labels) = self.app.list_labels_for_person(id) {
                    for label in labels {
                        badges.push(PersonBadge {
                            name: label.name,
                            color: Some(label.color),
                            kind: BadgeKind::Label,
                        });
                    }
                }
                badges
            };
            badges.sort_by_key(PersonBadge::sort_key);
            let mut seen = std::collections::HashSet::new();
            badges.retain(|badge| seen.insert(badge.name.to_lowercase()));
            self.session
                .person_badges
                .insert(id.clone(), badges.clone());
            if let Some(row) = self.session.row_mut(id) {
                row.badges = badges;
            }
        }
    }

    pub(super) fn person_group_summaries(&self, person_id: &str) -> Vec<GroupSummary> {
        let mut groups = self
            .app
            .list_groups_for_person(person_id)
            .unwrap_or_default();
        if let Some(row) = self.session.rows.iter().find(|row| row.id == person_id)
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
                Err(error) => self.research.labels.error = Some(super::error_text(&error)),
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
                Err(error) => self.research.labels.error = Some(super::error_text(&error)),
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
                    Err(error) => self.research.labels.error = Some(super::error_text(&error)),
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
                    Err(error) => self.research.labels.error = Some(super::error_text(&error)),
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
                Err(error) => self.research.groups.error = Some(super::error_text(&error)),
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
                Err(error) => self.research.groups.error = Some(super::error_text(&error)),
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
                    Err(error) => self.research.groups.error = Some(super::error_text(&error)),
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
                    Err(error) => self.research.groups.error = Some(super::error_text(&error)),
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
            (Err(error), _) | (_, Err(error)) => state.error = Some(super::error_text(&error)),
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
                    Err(error) => {
                        state.error = Some(super::error_text(&error));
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
                    Err(error) => {
                        state.error = Some(super::error_text(&error));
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
            &self.session.tree.people,
            self.session.tree_settings.surname_first,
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
            Err(error) => {
                self.media.error = Some(super::error_text(&error));
                self.media.loaded = true;
            }
        }
    }

    pub(super) fn reload_albums(&mut self) {
        match self
            .app
            .list_albums(self.session.tree_settings.surname_first)
        {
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
            Err(error) => {
                self.media.album_error = Some(super::error_text(&error));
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
            Err(error) => self.media.album_error = Some(super::error_text(&error)),
        }
    }

    fn reload_media_albums(&mut self) {
        let Some(id) = self.media.selected.clone() else {
            self.media.media_albums.clear();
            return;
        };
        self.media.media_albums = self
            .app
            .albums_for_media(&id, self.session.tree_settings.surname_first)
            .unwrap_or_default();
    }

    pub(super) fn load_media_draft(&mut self, id: &str) {
        match (
            self.app.load_media(id),
            self.app
                .list_media_links(id, self.session.tree_settings.surname_first),
        ) {
            (Ok(Some(record)), Ok(links)) => {
                self.media.selected = Some(id.to_string());
                self.media.draft = media_ui::MediaEdit::from_record(&record);
                self.media.links = links;
                self.media.media_albums = self
                    .app
                    .albums_for_media(id, self.session.tree_settings.surname_first)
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
            (Err(error), _) | (_, Err(error)) => self.media.error = Some(super::error_text(&error)),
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
            MediaEvent::Save {
                draft,
                copy_into_tree,
            } => match self.app.save_media_with_storage(&draft, copy_into_tree) {
                Ok(id) => {
                    self.media.selected = Some(id);
                    self.media.loaded = false;
                    self.reload_media();
                }
                Err(error) => self.media.error = Some(super::error_text(&error)),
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
                Err(error) => self.media.error = Some(super::error_text(&error)),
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
                Err(error) => self.media.error = Some(super::error_text(&error)),
            },
            MediaEvent::ClearPortrait { person_id } => {
                match self.app.set_portrait(&person_id, None) {
                    Ok(()) => {
                        if let Some(id) = self.media.selected.clone() {
                            self.load_media_draft(&id);
                        }
                    }
                    Err(error) => self.media.error = Some(super::error_text(&error)),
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
                    Err(error) => self.media.error = Some(super::error_text(&error)),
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
                Err(error) => self.media.album_error = Some(super::error_text(&error)),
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
                Err(error) => self.media.album_error = Some(super::error_text(&error)),
            },
            MediaEvent::AddToAlbum { album_id, media_id } => {
                match self.app.add_media_to_album(&album_id, &media_id) {
                    Ok(()) => {
                        self.media.albums_loaded = false;
                        self.reload_albums();
                        self.reload_album_media();
                        self.reload_media_albums();
                    }
                    Err(error) => self.media.album_error = Some(super::error_text(&error)),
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
                    Err(error) => self.media.album_error = Some(super::error_text(&error)),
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
                Err(error) => self.media.album_error = Some(super::error_text(&error)),
            },
        }
    }

    pub(super) fn open_media_repair(&mut self) {
        match self.app.list_media() {
            Ok(media) => self.media_repair.set_missing(media),
            Err(error) => self.app.set_status(super::error_status(error)),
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
                            Err(error) => self.media_repair.error = Some(super::error_text(&error)),
                        }
                    }
                }
                MediaRepairEvent::Edit(id) => {
                    self.view = ViewMode::Media;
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
            if let Err(error) = self.app.relink_media(&item.media_id, &item.new_path) {
                errors.push(format!("{}: {}", item.old_path, super::error_text(&error)));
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
            Err(error) => self.media_repair.error = Some(super::error_text(&error)),
        }
    }

    pub(super) fn root_relationship(&self, person_id: &str) -> Option<Kinship> {
        let root = self.session.tree_settings.root_person_id.as_deref()?;
        if root == person_id {
            return None;
        }
        let hit = self
            .session
            .relationship_cache
            .borrow()
            .as_ref()
            .is_some_and(|cached| {
                cached.tree_revision == self.session.tree_revision
                    && cached.root_id == root
                    && cached.person_id == person_id
            });
        if !hit {
            let kinship = crate::model::relationship::relationship_to_root(
                &self.session.tree,
                root,
                person_id,
            );
            *self.session.relationship_cache.borrow_mut() = Some(RelationshipCache {
                root_id: root.to_string(),
                person_id: person_id.to_string(),
                tree_revision: self.session.tree_revision,
                kinship: kinship.clone(),
            });
            return kinship;
        }
        self.session
            .relationship_cache
            .borrow()
            .as_ref()
            .and_then(|cached| cached.kinship.clone())
    }

    pub(super) fn set_root_person(&mut self, person_id: Option<&str>) {
        match self.app.set_root_person(person_id) {
            Ok(()) => {
                self.session.tree_settings.root_person_id = person_id.map(str::to_string);
                if self.pedigree.mode == pedigree::GraphMode::Focal {
                    self.pedigree.focal_id = person_id.map(str::to_string);
                    self.pedigree.expanded.clear();
                    self.rebuild_scene_layout();
                    self.canvas.pending_framing = true;
                }
                self.reload_rows();
            }
            Err(error) => self.app.set_status(super::error_status(error)),
        }
    }

    pub(super) fn open_relationship_calculator(&mut self) {
        let root = self.session.tree_settings.root_person_id.as_deref();
        let selected = self.app.selected_person_id();
        self.relationship_calculator.open_prefilled(root, selected);
    }

    pub(super) fn show_relationship_calculator(&mut self, ctx: &egui::Context) {
        if let Some((from, to)) = crate::gui::relationship_calculator::show(
            ctx,
            &mut self.relationship_calculator,
            &self.session.tree,
            self.session.tree_settings.surname_first,
        ) {
            match self.build_relationship_report(&from, &to) {
                Ok(report) => self.app.begin_relationship_report_export(report),
                Err(error) => self.app.set_status(super::error_status(error)),
            }
        }
    }

    pub(super) fn open_event_comparison(&mut self) {
        let root = self.session.tree_settings.root_person_id.as_deref();
        let selected = self.app.selected_person_id();
        self.event_comparison.open_prefilled(root, selected);
    }

    /// Loads the two event lists when the selected pair changes.
    pub(super) fn sync_event_comparison(&mut self) {
        if !self.event_comparison.open {
            return;
        }
        let left = self.event_comparison.left.clone();
        let right = self.event_comparison.right.clone();
        let (Some(left), Some(right)) = (left, right) else {
            self.event_comparison.left_events.clear();
            self.event_comparison.right_events.clear();
            self.event_comparison.loaded_pair = None;
            self.event_comparison.error = None;
            return;
        };
        if left == right {
            self.event_comparison.left_events.clear();
            self.event_comparison.right_events.clear();
            self.event_comparison.loaded_pair = None;
            self.event_comparison.error = None;
            return;
        }
        if self.event_comparison.loaded_pair.as_ref() == Some(&(left.clone(), right.clone())) {
            return;
        }
        match (
            self.app.load_person_events(&left),
            self.app.load_person_events(&right),
        ) {
            (Ok(left_events), Ok(right_events)) => {
                self.event_comparison.left_events = left_events;
                self.event_comparison.right_events = right_events;
                self.event_comparison.loaded_pair = Some((left, right));
                self.event_comparison.error = None;
            }
            (Err(error), _) | (_, Err(error)) => {
                self.event_comparison.left_events.clear();
                self.event_comparison.right_events.clear();
                self.event_comparison.loaded_pair = None;
                self.event_comparison.error = Some(super::error_text(&error));
            }
        }
    }

    pub(super) fn show_event_comparison(&mut self, ctx: &egui::Context) {
        if !self.event_comparison.open {
            return;
        }
        self.sync_event_comparison();
        event_comparison::show(
            ctx,
            &mut self.event_comparison,
            &self.session.tree,
            self.session.tree_settings.surname_first,
        );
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
            (Err(error), _) | (_, Err(error)) => state.error = Some(super::error_text(&error)),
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
                    Err(error) => {
                        state.error = Some(super::error_text(&error));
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
                    Err(error) => {
                        state.error = Some(super::error_text(&error));
                        self.media_attach = Some(state);
                    }
                }
            }
            Some(MediaAttachOutcome::AddFromFile { copy_into_tree }) => {
                if let Some(path) = dialogs::pick_media_path() {
                    let draft = media_draft_for_path(&path);
                    match self.app.save_media_with_storage(&draft, copy_into_tree) {
                        Ok(media_id) => {
                            if let Err(error) = self.app.attach_media(&media_id, &state.owner) {
                                state.error = Some(super::error_text(&error));
                            } else {
                                self.media.loaded = false;
                                self.load_media_attach(&mut state);
                            }
                        }
                        Err(error) => state.error = Some(super::error_text(&error)),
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
                        None => Err(crate::error::AppError::validation(
                            "built-in fact type has no key",
                        )),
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
                        self.apply_pending_changes();
                    }
                    Err(error) => self.fact_types.error = Some(super::error_text(&error)),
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
                    self.apply_pending_changes();
                }
                Err(error) => self.fact_types.error = Some(super::error_text(&error)),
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
            Err(error) => {
                self.fact_types.error = Some(super::error_text(&error));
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
            Err(error) => self.fact_types.error = Some(super::error_text(&error)),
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
                Err(error) => self.repositories.error = Some(super::error_text(&error)),
            },
            RepositoriesEvent::Delete(id) => match self.app.delete_repository(&id) {
                Ok(()) => {
                    self.repositories.selected = None;
                    self.repositories.draft = crate::db::repositories::RepositoryDraft::default();
                    self.repositories.editing = false;
                    self.repositories.error = None;
                    self.reload_repositories();
                }
                Err(error) => self.repositories.error = Some(super::error_text(&error)),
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
            (Err(error), _) => {
                self.repositories.error = Some(super::error_text(&error));
                self.repositories.loaded = true;
            }
            (_, Err(error)) => {
                self.repositories.error = Some(super::error_text(&error));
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
            Err(error) => self.repositories.error = Some(super::error_text(&error)),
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
            (Err(error), _) | (_, Err(error)) => {
                self.sources.error = Some(super::error_text(&error));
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
            Err(error) => self.sources.error = Some(super::error_text(&error)),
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
                DatabaseToolsEvent::OpenSemantic => self.open_semantic_check(),
            }
        }
    }

    pub(super) fn open_semantic_check(&mut self) {
        self.semantic_check.open();
        self.app.begin_semantic_check();
    }

    pub(super) fn show_semantic_check(&mut self, ctx: &egui::Context) {
        if !self.semantic_check.open {
            return;
        }
        if let Some(report) = self.app.take_semantic_report() {
            self.semantic_check.report = Some(report);
            self.semantic_check.scanning = false;
            self.semantic_check.repairing = false;
            self.semantic_check.error = None;
        }
        if let Some((result, backup)) = self.app.take_semantic_repair() {
            self.semantic_check.report = Some(result.report_after.clone());
            self.semantic_check.result = Some((result, backup));
            self.semantic_check.scanning = false;
            self.semantic_check.repairing = false;
            self.semantic_check.error = None;
        }
        if let Some(error) = self.app.take_semantic_error() {
            self.semantic_check.error = Some(error);
            self.semantic_check.scanning = false;
            self.semantic_check.repairing = false;
        }
        if !self.app.is_busy() {
            self.semantic_check.scanning = false;
            self.semantic_check.repairing = false;
        }
        if let Some(event) = semantic_check_ui::show(ctx, &mut self.semantic_check) {
            match event {
                SemanticCheckEvent::Scan => {
                    self.semantic_check.report = None;
                    self.semantic_check.result = None;
                    self.semantic_check.selection.clear();
                    self.semantic_check.scanning = true;
                    self.semantic_check.error = None;
                    self.app.begin_semantic_check();
                }
                SemanticCheckEvent::Repair(categories) => {
                    self.semantic_check.repairing = true;
                    self.semantic_check.result = None;
                    self.semantic_check.error = None;
                    self.app.begin_semantic_repair(categories);
                }
            }
        }
    }

    pub(super) fn open_data_clean(&mut self) {
        match self.app.data_clean_plan() {
            Ok(plan) => self.data_clean.set_plan(plan),
            Err(error) => self.app.set_status(super::error_status(error)),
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
                        .inspector
                        .person_editor
                        .as_ref()
                        .map(|editor| editor.person_id.clone());
                    self.data_clean = dataclean_ui::DataCleanState::default();
                    self.inspector.inspected = None;
                    self.inspector.associations.clear();
                    self.inspector.associations_owner = None;
                    self.inspector.person_notes_owner = None;
                    self.places.loaded = false;
                    self.inspector.names = crate::gui::names::NamesState::default();
                    self.watch.mark_dirty();
                    self.apply_pending_changes();
                    if let Some(id) = editor_id {
                        let next = self.build_person_editor(&id);
                        self.inspector.person_editor = next;
                    }
                }
                Err(error) => self.data_clean.error = Some(super::error_text(&error)),
            }
        }
    }

    pub(super) fn open_place_clean(&mut self) {
        match self.app.list_places() {
            Ok(places) => self.place_clean.set_places(places),
            Err(error) => self.app.set_status(super::error_status(error)),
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
                self.inspector.inspected = None;
                self.reload_places();
                self.apply_pending_changes();
                self.refresh_clean_person_editor();
            }
            Err(error) => {
                self.place_clean.error = Some(super::error_text(&error));
                self.place_clean.open = true;
            }
        }
    }

    pub(super) fn open_geocode(&mut self) {
        if self.geocode.running {
            self.geocode.open = true;
            return;
        }
        match self.app.list_places() {
            Ok(places) => self.geocode.set_places(places),
            Err(error) => self.app.set_status(super::error_status(error)),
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
                    if let Err(error) = self.app.begin_geocode(requests) {
                        self.geocode.running = false;
                        self.geocode.error = Some(super::error_text(&error));
                    }
                }
                GeocodeEvent::Cancel => self.app.cancel_geocode(),
                GeocodeEvent::Apply(results) => self.apply_geocode(results),
                GeocodeEvent::ClearCache => {
                    if let Err(error) = self.app.clear_geocode_cache() {
                        self.geocode.error = Some(super::error_text(&error));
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
            Err(error) => self.geocode.error = Some(super::error_text(&error)),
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
        self.view = ViewMode::Places;
    }

    pub(super) fn show_gazetteer_on_map(&mut self, hit: GazetteerHit) {
        self.map.active_group = None;
        self.map.visible_ids = None;
        self.map.loaded = false;
        self.reload_map();
        self.map.focus(hit.latitude, hit.longitude, 12);
        self.view = ViewMode::Map;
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
                    Err(error) => {
                        self.merge.clear_preview();
                        self.merge.error = Some(super::error_text(&error));
                    }
                }
            }
        } else {
            self.merge.clear_preview();
        }

        let event = merge_dialog::show(
            ctx,
            &mut self.merge,
            &self.session.tree,
            self.session.tree_settings.surname_first,
        );
        if let Some(MergeEvent::Confirm(draft)) = event {
            self.apply_merge(&draft);
        }
        if !self.merge.open {
            self.merge = merge_dialog::MergeState::default();
        }
    }

    pub(super) fn apply_merge(&mut self, draft: &MergeDraft) {
        let editor_needs_reload = self.inspector.person_editor.as_ref().is_some_and(|editor| {
            editor.person_id == draft.keep_id || editor.person_id == draft.merge_id
        });
        if let Some(editor) = self.inspector.person_editor.as_ref()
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
                self.inspector.inspected = None;
                self.inspector.associations.clear();
                self.inspector.associations_owner = None;
                self.inspector.person_notes_owner = None;
                self.places.loaded = false;
                self.notes.loaded = false;
                self.citations_view.loaded = false;
                self.research.tasks.loaded = false;
                self.research.groups.loaded = false;
                self.inspector.names = crate::gui::names::NamesState::default();
                self.inspector.citations = crate::gui::citations::CitationsState::default();
                self.apply_pending_changes();
                if editor_needs_reload {
                    let next = self.build_person_editor(&keep_id);
                    self.inspector.person_editor = next;
                }
                self.app.set_status(UiStatus::success_args(
                    "status.duplicate_merged",
                    &[
                        ("facts", report.events_moved.to_string()),
                        ("families", report.families_merged.to_string()),
                    ],
                ));
            }
            Err(error) => {
                self.merge.error = Some(super::error_text(&error));
                self.merge.confirm = false;
            }
        }
    }

    /// Opens the New Person dialog with duplicate suggestions.
    pub(super) fn add_person(&mut self) {
        self.inspector.pending_new_person = Some(NewPersonState::default());
    }

    pub(super) fn show_new_person_window(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.inspector.pending_new_person.take() else {
            return;
        };
        match inspector::new_person_window(
            ctx,
            &mut state,
            &self.session.tree,
            &self.session.dates,
            self.session.tree_settings.surname_first,
        ) {
            None => self.inspector.pending_new_person = Some(state),
            Some(NewPersonOutcome::Cancel) => {}
            Some(NewPersonOutcome::Submit(details)) => self.submit_new_person(*details),
            Some(NewPersonOutcome::CreateBlank) => self.create_blank_person(),
            Some(NewPersonOutcome::SelectExisting(person_id)) => self.focus_person(&person_id),
        }
    }

    /// Inserts the details entered in the New Person dialog.
    pub(super) fn submit_new_person(&mut self, details: PersonDetails) {
        match self.app.add_person(details) {
            Ok(person_id) => {
                self.app.set_selected_person(Some(person_id));
                self.apply_pending_changes();
            }
            Err(error) => self.app.set_status(super::error_status(error)),
        }
    }

    /// Fast path: inserts an unnamed person and focuses it for editing.
    pub(super) fn create_blank_person(&mut self) {
        match self.app.add_person(PersonDetails::unnamed()) {
            Ok(person_id) => {
                self.app.set_selected_person(Some(person_id));
                self.apply_pending_changes();
            }
            Err(error) => self.app.set_status(super::error_status(error)),
        }
    }

    pub(super) fn delete_person(&mut self, person_id: &str) {
        match self.app.delete_person(person_id) {
            Ok(()) => {
                self.places.loaded = false;
                self.notes.loaded = false;
                self.citations_view.loaded = false;
                self.research.tasks.loaded = false;
                self.research.groups.loaded = false;
                self.apply_pending_changes();
            }
            Err(error) => self.app.set_status(super::error_status(error)),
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

    /// Selects `person_id`, jumps to the graph and centres the viewport
    /// on its node, so a relative click always lands on the right place.
    pub(super) fn focus_person(&mut self, person_id: &str) {
        self.app.set_selected_person(Some(person_id.to_string()));
        self.view = ViewMode::Graph;
        if let Some(node) = self
            .canvas
            .scene
            .nodes
            .iter()
            .find(|node| node.person_id == person_id)
        {
            self.canvas.viewport.pan =
                pan_centering(node.bounds.center(), self.canvas.viewport.zoom);
            return;
        }
        if self.pedigree.mode == pedigree::GraphMode::Focal {
            self.pedigree.focal_id = Some(person_id.to_string());
            self.pedigree.expanded.clear();
            self.rebuild_scene_layout();
            if let Some(node) = self
                .canvas
                .scene
                .nodes
                .iter()
                .find(|node| node.person_id == person_id)
            {
                self.canvas.viewport.pan =
                    pan_centering(node.bounds.center(), self.canvas.viewport.zoom);
            }
        }
    }

    /// Applies the surname-first preference to the active tree and refreshes
    /// every label derived from person names.
    pub(super) fn set_surname_first(&mut self, surname_first: bool) {
        match self.app.set_surname_first(surname_first) {
            Ok(()) => {
                self.session.tree_settings.surname_first = surname_first;
                self.inspector.associations_owner = None;
                self.places.loaded = false;
                self.notes.loaded = false;
                self.citations_view.loaded = false;
                self.research.tasks.loaded = false;
                self.research.groups.loaded = false;
                self.inspector.pending_participants = None;
                self.reload_scene_quiet();
            }
            Err(error) => self.app.set_status(super::error_status(error)),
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

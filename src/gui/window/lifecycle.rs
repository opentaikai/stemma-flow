//! Scene reload, framing and the interactive canvas.

use crate::app::UiStatus;
use crate::db;
use crate::db::FamilyTree;
use crate::db::MarriageInfo;
use crate::db::facts::PersonFact;
use crate::db::people::{PersonExtras, VitalDates};
use crate::db::settings::TreeSettings;
use crate::gui::canvas_hud::{self, HudAction};
use crate::gui::connectors::paint_connectors;
use crate::gui::inspector;
use crate::gui::layout::build_pedigree_scene;
use crate::gui::layout::{self, BranchToggle};
use crate::gui::nodes::{NodeLod, hit_test, hit_test_toggle, node_lod, paint_nodes, toggle_rect};
use crate::gui::pedigree;
use crate::gui::theme;
use crate::gui::watchlist;
use crate::model::descendant_view::descendant_tree;
use crate::model::family_view::{candidate_families, family_tree};
use crate::model::graph_focus::focal_graph;
use crate::model::people_columns::{PeopleColumn, column_visible};
use crate::model::relationship::RelationshipIndex;
use crate::model::tree_scale::TreeScale;
use egui::Align2;
use egui::FontId;
use egui::PointerButton;
use egui::Sense;
use egui::Ui;
use egui::Vec2;
use rusqlite::Connection;
use std::collections::HashMap;
use std::path::Path;

use super::{HINT_COLOR, HINT_TEXT};

use super::TreeWindow;

#[derive(Default)]
struct LoadedData {
    tree: FamilyTree,
    child_pedigrees: HashMap<(String, String), crate::db::Pedigree>,
    dates: HashMap<String, VitalDates>,
    extras: HashMap<String, PersonExtras>,
    marriages: HashMap<String, MarriageInfo>,
    facts: HashMap<String, Vec<PersonFact>>,
    settings: TreeSettings,
}

fn load_scene_data(conn: &Connection) -> Result<LoadedData, db::DbError> {
    let tree = db::load_family_tree(conn)?;
    let child_pedigrees = db::people::load_child_pedigrees(conn)?;
    let dates = db::people::load_vital_dates(conn)?;
    let marriages = db::load_marriage_details(conn)?;
    let mut settings = db::settings::load_tree_settings(conn)?;
    if let Some(root) = settings.root_person_id.as_deref()
        && !tree.people.iter().any(|person| person.id == root)
    {
        let _ = db::settings::set_root_person(conn, None);
        settings.root_person_id = None;
    }
    let extras = db::people::load_person_extras(conn)?;
    let facts = db::facts::load_person_facts(conn, settings.surname_first)?;
    Ok(LoadedData {
        tree,
        child_pedigrees,
        dates,
        extras,
        marriages,
        facts,
        settings,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CanvasClick {
    Select(Option<String>),
    Edit(String),
}

fn canvas_click_action(
    double_clicked: bool,
    clicked: bool,
    hit: Option<&str>,
) -> Option<CanvasClick> {
    if double_clicked {
        return hit.map(|person_id| CanvasClick::Edit(person_id.to_string()));
    }
    clicked.then(|| CanvasClick::Select(hit.map(str::to_string)))
}

impl TreeWindow {
    /// Applies pending tree changes and reloads when the active tree switches.
    pub(super) fn sync_scene(&mut self) {
        let active = self.app.active_db().map(Path::to_path_buf);
        if active != self.session.seen_db {
            self.reload_scene();
            let _ = self.app.take_changes();
            return;
        }
        self.apply_pending_changes();
    }

    /// Drains the app's change set and refreshes only what changed.
    pub(super) fn apply_pending_changes(&mut self) {
        let changes = self.app.take_changes();
        if changes.tree {
            self.reload_scene();
        } else if changes.rows {
            self.reload_rows();
        } else if !changes.people.is_empty() {
            self.refresh_people(changes.people);
        }
    }

    /// One-shot startup apply of the persisted theme/zoom settings.
    pub(super) fn apply_pending_config(&mut self, ctx: &egui::Context) {
        if self.pending_apply {
            theme::apply_config_to_ctx(ctx, &self.config);
            self.pending_apply = false;
        }
    }

    /// Reloads the scene without re-centring the viewport, so edits keep
    /// the user's current pan and zoom.
    pub(super) fn reload_scene_quiet(&mut self) {
        self.reload_rows();
    }

    /// Reloads row data without rebuilding the canvas layout.
    pub(super) fn reload_rows(&mut self) {
        self.reload_data(false);
    }

    /// Rebuilds the people grid rows from the loaded tree data.
    pub(super) fn recompute_rows(&mut self) {
        if self.large_tree.is_some() {
            return;
        }
        let include_relationships = column_visible(
            &self.config.people_columns,
            PeopleColumn::RelationshipToRoot,
        );
        self.session.rows = watchlist::rows(
            &self.session.tree,
            &self.session.dates,
            &self.session.extras,
            &self.inspector.person_facts,
            self.session.tree_settings.root_person_id.as_deref(),
            self.session.tree_settings.surname_first,
            include_relationships,
        );
        self.session.rebuild_row_index();
        self.watch.mark_dirty();
    }

    /// Refreshes only the changed people, leaving the canvas geometry intact.
    pub(super) fn refresh_people(&mut self, ids: std::collections::BTreeSet<String>) {
        if ids.is_empty() {
            return;
        }
        if self.large_tree.is_some() {
            self.reload_scene();
            return;
        }
        let loaded = self.app.with_conn(|conn| {
            ids.iter()
                .map(|id| {
                    let person = crate::db::people::load_person(conn, id)?
                        .ok_or_else(|| db::DbError::not_found("person", id))?;
                    let vitals = crate::db::people::load_vital_dates_for(conn, id)?;
                    Ok((person, vitals))
                })
                .collect::<Result<Vec<_>, db::DbError>>()
        });
        let loaded = match loaded {
            Ok(loaded) => loaded,
            Err(error) => {
                self.app.set_status(UiStatus::Error(error.to_string()));
                self.reload_rows();
                return;
            }
        };
        let root_id = self.session.tree_settings.root_person_id.clone();
        let surname_first = self.session.tree_settings.surname_first;
        let mut changed = Vec::with_capacity(loaded.len());
        for (person, vitals) in loaded {
            if let Some(slot) = self.session.person_mut(&person.id) {
                *slot = person.clone();
            }
            self.session.dates.insert(person.id.clone(), vitals);
            changed.push(person);
        }
        // Build the relationship index after the mutations so it borrows the
        // updated tree.
        let include_relationships = column_visible(
            &self.config.people_columns,
            PeopleColumn::RelationshipToRoot,
        );
        let relationships = root_id
            .as_deref()
            .filter(|_| include_relationships)
            .map(|_| RelationshipIndex::new(&self.session.tree));
        let mut refreshed = Vec::with_capacity(changed.len());
        for person in &changed {
            refreshed.push(watchlist::person_row(
                person,
                self.session.dates.get(&person.id),
                self.session.extras.get(&person.id),
                self.inspector
                    .person_facts
                    .get(&person.id)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]),
                root_id.as_deref(),
                surname_first,
                relationships.as_ref(),
            ));
        }
        for row in refreshed {
            if let Some(slot) = self.session.row_mut(&row.id) {
                *slot = row;
            } else {
                self.session.push_row(row);
            }
        }
        self.couple_rows_stale = true;
        self.couples.mark_dirty();
        self.watch.mark_dirty();
        self.refresh_person_badges_for(&ids);
        self.refresh_bookmarks_for(&ids, surname_first);
        self.research.groups.counts_dirty = true;
        self.research.problems.loaded = false;
        self.places.loaded = false;
        self.map.loaded = false;
        self.reload_person_privacy();
        self.session.tree_revision = self.session.tree_revision.wrapping_add(1);
        *self.session.relationship_cache.borrow_mut() = None;
        layout::relabel_scene_people(&mut self.canvas.scene, &changed, surname_first);
        layout::set_scene_lifespans_for(&mut self.canvas.scene, &ids, &self.session.dates);
    }

    /// Updates bookmark display names for the people that changed.
    fn refresh_bookmarks_for(
        &mut self,
        ids: &std::collections::BTreeSet<String>,
        surname_first: bool,
    ) {
        if self.session.bookmarks.is_empty() {
            return;
        }
        let names: HashMap<String, String> = ids
            .iter()
            .filter_map(|id| {
                self.session
                    .person(id)
                    .map(|person| (id.clone(), inspector::person_label(person, surname_first)))
            })
            .collect();
        for bookmark in &mut self.session.bookmarks {
            if let Some(name) = names.get(&bookmark.person_id) {
                bookmark.name = name.clone();
            }
        }
    }

    pub(super) fn refresh_group_member_counts(&mut self) {
        if self.research.groups.loaded {
            for group in &mut self.research.groups.groups {
                if let Some(rule) = &group.rule {
                    group.member_count =
                        crate::gui::groups::rule_members(&self.session.rows, rule).len() as i64;
                }
            }
            self.research.groups.rule_signature = None;
        }
        self.research.groups.counts_dirty = false;
    }

    /// Loads people, families, vitals and dates from the active database,
    /// refreshes the watch-list rows and queues a re-centre of the viewport.
    pub(super) fn reload_scene(&mut self) {
        self.reload_data(true);
        self.canvas.pending_framing = self.large_tree.is_none();
    }

    fn reload_data(&mut self, layout_changed: bool) {
        let active = self.app.active_db().map(Path::to_path_buf);
        let switched = self.session.seen_db != active;
        if switched || layout_changed {
            self.large_jobs.cancel_all();
            self.clear_large_job_tokens();
        }
        if let Some(path) = active.as_deref() {
            let scale = match self.app.with_conn(|conn| Ok(db::tree_scale(conn)?)) {
                Ok(scale) => scale,
                Err(error) => {
                    self.app.set_status(UiStatus::Error(format!(
                        "Could not load {}: {error}",
                        path.display()
                    )));
                    self.session.seen_db = active;
                    return;
                }
            };
            if self.large_tree_policy.is_large(scale) {
                self.enter_large_tree(scale, switched);
                return;
            }
        }
        self.large_tree = None;
        let data = match active.as_deref() {
            Some(path) => match self.app.with_conn(load_scene_data) {
                Ok(data) => data,
                Err(error) => {
                    self.app.set_status(UiStatus::Error(format!(
                        "Could not load {}: {error}",
                        path.display()
                    )));
                    self.session.seen_db = active;
                    return;
                }
            },
            None => LoadedData::default(),
        };
        self.session.tree_revision = self.session.tree_revision.wrapping_add(1);
        let LoadedData {
            tree,
            child_pedigrees,
            dates,
            extras,
            marriages,
            facts,
            settings,
        } = data;
        self.session.tree = tree;
        self.session.child_pedigrees = child_pedigrees;
        self.session.rebuild_person_index();
        self.session.dates = dates;
        self.session.extras = extras;
        self.session.marriages = marriages;
        self.inspector.person_facts = facts;
        self.session.tree_settings = settings;
        self.recompute_rows();
        self.couple_rows = crate::model::couples::couples(
            &self.session.tree,
            &self.session.marriages,
            self.session.tree_settings.surname_first,
        );
        self.couple_rows_stale = false;
        self.couples.mark_dirty();
        self.map.loaded = false;
        self.events.loaded = false;
        self.notes.loaded = false;
        self.citations_view.loaded = false;
        self.inspector.person_notes_owner = None;
        self.media.albums_loaded = false;
        self.refresh_person_badges();
        self.reload_bookmarks();
        let ids: std::collections::HashSet<String> = self
            .session
            .tree
            .people
            .iter()
            .map(|person| person.id.clone())
            .collect();
        self.session
            .history
            .retain_existing(|person_id| ids.contains(person_id));
        self.watch.mark_dirty();
        self.research.problems.loaded = false;
        self.refresh_group_member_counts();
        self.session.seen_db = self.app.active_db().map(Path::to_path_buf);
        if switched {
            self.reset_tree_views();
        } else {
            self.places.loaded = false;
            self.fact_types.loaded = false;
            self.repositories.loaded = false;
            self.reload_person_privacy();
        }
        if layout_changed || switched {
            self.rebuild_scene_layout();
        } else {
            layout::relabel_scene(
                &mut self.canvas.scene,
                &self.session.tree,
                self.session.tree_settings.surname_first,
            );
            layout::set_scene_lifespans(&mut self.canvas.scene, &self.session.dates);
        }
    }

    /// Clears loading flags after worker cancellation.
    fn clear_large_job_tokens(&mut self) {
        if let Some(state) = self.large_tree.as_mut() {
            state.search_token = None;
            state.search_phase = None;
            state.search_progress = None;
            state.people.token = None;
            state.people.loading = false;
            state.records.token = None;
            state.records.loading = false;
            if let Some(graph) = state.graph.as_mut() {
                graph.tree_token = None;
                graph.context_token = None;
                graph.loading = false;
                graph.context_loading = false;
            }
        }
    }

    /// Drops the loaded tree and switches to the search-first landing view.
    fn enter_large_tree(&mut self, scale: TreeScale, switched: bool) {
        let was_large = self.large_tree.is_some();
        let active = self.app.active_db().map(Path::to_path_buf);
        let settings = self
            .app
            .with_conn(db::settings::load_tree_settings)
            .unwrap_or_default();
        let bookmarks = self
            .app
            .with_conn(|conn| db::bookmarks::list_bookmarks(conn, settings.surname_first))
            .unwrap_or_default();
        self.session.tree_settings = settings;
        self.session.tree_revision = self.session.tree_revision.wrapping_add(1);
        self.session.seen_db = active;
        let root_person_id = self.session.tree_settings.root_person_id.clone();

        if was_large && !switched {
            if let Some(state) = self.large_tree.as_mut() {
                state.scale = scale;
                state.root_person_id = root_person_id;
                state.bookmarks = bookmarks;
                state.people.dirty = true;
                state.records.dirty = true;
                if let Some(graph) = state.graph.as_mut() {
                    graph.dirty = true;
                    graph.context_dirty = true;
                }
            }
            return;
        }

        let mut large_tree = super::large_tree::LargeTreeState::new(scale, root_person_id);
        large_tree.bookmarks = bookmarks;
        self.large_tree = Some(large_tree);
        self.app.set_selected_person(None);
        self.session.tree = FamilyTree::default();
        self.session.child_pedigrees.clear();
        self.session.rebuild_person_index();
        self.session.dates.clear();
        self.session.extras.clear();
        self.session.marriages.clear();
        self.session.rows.clear();
        self.session.rebuild_row_index();
        self.session.person_badges.clear();
        self.session.bookmarks.clear();
        self.session.history.clear();
        self.session.pending_history_nav = None;
        self.inspector.person_facts.clear();
        self.couple_rows.clear();
        self.couple_rows_stale = false;
        self.couples.mark_dirty();
        *self.session.relationship_cache.borrow_mut() = None;
        self.canvas.replace_scene(super::loading::empty_scene());
        self.canvas.pending_framing = false;
        self.reset_tree_views();
        self.watch.mark_dirty();
    }

    /// Clears per-tree dialogs and caches after switching databases.
    fn reset_tree_views(&mut self) {
        self.pedigree = crate::gui::pedigree::PedigreeState::default();
        self.places = crate::gui::places::PlacesState::default();
        self.map = crate::gui::map::MapState::default();
        self.fact_types = crate::gui::fact_types::FactTypesState::default();
        self.sources = crate::gui::sources::SourcesState::default();
        self.repositories = crate::gui::repositories::RepositoriesState::default();
        self.event_editor = None;
        self.merge = crate::gui::merge::MergeState::default();
        self.db_tools = crate::gui::database_tools::DatabaseToolsState::default();
        self.data_clean = crate::gui::dataclean::DataCleanState::default();
        self.place_clean = crate::gui::place_clean::PlaceCleanState::default();
        self.geocode = crate::gui::geocode::GeocodeState::default();
        self.gazetteer = crate::gui::gazetteer::GazetteerState::default();
        self.advanced_search = crate::gui::advanced_search::AdvancedSearchState::default();
        self.find = crate::gui::find_everywhere::FindState::default();
        self.search_replace = crate::gui::search_replace::SearchReplaceState::default();
        self.session.history.clear();
        self.session.pending_history_nav = None;
        self.session.bookmarks.clear();
        self.watch.advanced = None;
        self.inspector.reset();
        self.reports.reset();
        self.media = crate::gui::media::MediaState::default();
        self.notes = crate::gui::notes_view::NotesViewState::default();
        self.citations_view = crate::gui::citations_view::CitationsViewState::default();
        self.media_repair = crate::gui::media_repair::MediaRepairState::default();
        self.media_attach = None;
        self.research = crate::gui::research::ResearchState::default();
        self.task_attach = None;
    }

    fn ensure_focal_root(&mut self) -> Option<String> {
        let current = self
            .pedigree
            .focal_id
            .clone()
            .filter(|id| self.session.person(id).is_some());
        if current.is_some() {
            self.pedigree.focal_id = current.clone();
            return current;
        }
        let root = self
            .session
            .tree_settings
            .root_person_id
            .clone()
            .filter(|id| self.session.person(id).is_some());
        let selected = self
            .app
            .selected_person_id()
            .map(str::to_string)
            .filter(|id| self.session.person(id).is_some());
        let first = self
            .session
            .tree
            .people
            .first()
            .map(|person| person.id.clone());
        let focal = root.or(selected).or(first);
        self.pedigree.focal_id = focal.clone();
        focal
    }

    fn current_focus_person(&self) -> Option<String> {
        match self.pedigree.mode {
            pedigree::GraphMode::Focal => self
                .pedigree
                .focal_id
                .clone()
                .or_else(|| self.session.tree_settings.root_person_id.clone())
                .or_else(|| self.app.selected_person_id().map(str::to_string)),
            pedigree::GraphMode::Pedigree => self.pedigree.root_id.clone(),
            pedigree::GraphMode::Family => self.pedigree.family_root_id.clone(),
            pedigree::GraphMode::Descendants => self.pedigree.descendant_root_id.clone(),
            pedigree::GraphMode::All => self
                .session
                .tree_settings
                .root_person_id
                .clone()
                .or_else(|| self.app.selected_person_id().map(str::to_string)),
        }
    }

    /// Rebuilds the canvas scene for the active graph mode or focal filter.
    pub(super) fn rebuild_scene_layout(&mut self) {
        let surname_first = self.session.tree_settings.surname_first;
        let mut scene = match self.pedigree.mode {
            pedigree::GraphMode::Focal => match self.ensure_focal_root() {
                Some(focal) => {
                    let graph = focal_graph(
                        &self.session.tree,
                        &focal,
                        self.pedigree.focal_depth.levels(),
                        &self.pedigree.expanded,
                    );
                    let mut scene = layout::build_scene(&graph.tree, surname_first);
                    for node in &mut scene.nodes {
                        if graph.expanded.contains(&node.person_id) {
                            node.branch_toggle = Some(BranchToggle::Collapse);
                        } else if let Some(hidden) = graph.hidden_relatives.get(&node.person_id) {
                            node.branch_toggle = Some(BranchToggle::Expand(*hidden));
                        }
                    }
                    scene
                }
                None => super::loading::empty_scene(),
            },
            pedigree::GraphMode::All => layout::build_scene(&self.session.tree, surname_first),
            pedigree::GraphMode::Pedigree => match self.pedigree.root_id.as_deref() {
                Some(root)
                    if self
                        .session
                        .tree
                        .people
                        .iter()
                        .any(|person| person.id == root) =>
                {
                    build_pedigree_scene(
                        &self.session.tree,
                        root,
                        self.pedigree.generations.levels(),
                        surname_first,
                    )
                }
                _ => super::loading::empty_scene(),
            },
            pedigree::GraphMode::Family => match self.pedigree.family_root_id.as_deref() {
                Some(root)
                    if self
                        .session
                        .tree
                        .people
                        .iter()
                        .any(|person| person.id == root) =>
                {
                    let candidates = candidate_families(&self.session.tree, root);
                    if self
                        .pedigree
                        .family_id
                        .as_deref()
                        .is_none_or(|id| !candidates.iter().any(|family| family.id == id))
                    {
                        self.pedigree.family_id =
                            candidates.first().map(|family| family.id.clone());
                    }
                    let filtered =
                        family_tree(&self.session.tree, root, self.pedigree.family_id.as_deref());
                    layout::build_scene(&filtered, surname_first)
                }
                _ => super::loading::empty_scene(),
            },
            pedigree::GraphMode::Descendants => match self.pedigree.descendant_root_id.as_deref() {
                Some(root)
                    if self
                        .session
                        .tree
                        .people
                        .iter()
                        .any(|person| person.id == root) =>
                {
                    let filtered = descendant_tree(
                        &self.session.tree,
                        root,
                        self.pedigree.descendant_generations.levels(),
                    );
                    layout::build_scene(&filtered, surname_first)
                }
                _ => super::loading::empty_scene(),
            },
        };
        layout::set_scene_lifespans(&mut scene, &self.session.dates);
        self.canvas.replace_scene(scene);
    }

    pub(super) fn canvas(&mut self, ui: &mut Ui) {
        let selected = self.app.selected_person_id().map(str::to_string);
        let surname_first = self.session.tree_settings.surname_first;
        let person_label = |id: &str| {
            self.session
                .person(id)
                .map(|person| inspector::person_label(person, surname_first))
        };
        let focal_root_label = self.pedigree.focal_id.as_deref().and_then(person_label);
        let pedigree_root_label = self.pedigree.root_id.as_deref().and_then(person_label);
        let family_root_label = self
            .pedigree
            .family_root_id
            .as_deref()
            .and_then(person_label);
        let descendant_root_label = self
            .pedigree
            .descendant_root_id
            .as_deref()
            .and_then(person_label);
        let family_options: Vec<(String, String)> = self
            .pedigree
            .family_root_id
            .as_deref()
            .map(|root| {
                candidate_families(&self.session.tree, root)
                    .into_iter()
                    .map(|family| {
                        let label = if family.husband_id.as_deref() == Some(root)
                            || family.wife_id.as_deref() == Some(root)
                        {
                            let other = if family.husband_id.as_deref() == Some(root) {
                                family.wife_id.as_deref()
                            } else {
                                family.husband_id.as_deref()
                            };
                            other
                                .and_then(person_label)
                                .map(|name| crate::i18n::tr_args("family.with", &[("name", name)]))
                                .unwrap_or_else(|| crate::i18n::tr("family.family").to_string())
                        } else {
                            let parents = [family.husband_id.as_deref(), family.wife_id.as_deref()]
                                .into_iter()
                                .flatten()
                                .filter_map(person_label)
                                .collect::<Vec<_>>();
                            crate::i18n::tr_args(
                                "family.parents",
                                &[("names", parents.join(" & "))],
                            )
                        };
                        (family.id.clone(), label)
                    })
                    .collect()
            })
            .unwrap_or_default();
        if pedigree::show_toolbar(
            ui,
            &mut self.pedigree,
            selected.as_deref(),
            pedigree::GraphRootLabels {
                focal: focal_root_label.as_deref(),
                pedigree: pedigree_root_label.as_deref(),
                family: family_root_label.as_deref(),
                descendant: descendant_root_label.as_deref(),
            },
            &family_options,
        ) {
            self.rebuild_scene_layout();
            self.canvas.pending_framing = true;
        }
        ui.separator();
        let (response, painter) =
            ui.allocate_painter(ui.available_size_before_wrap(), Sense::click_and_drag());
        let viewport_rect = response.rect;
        if viewport_rect.width() <= 0.0 || viewport_rect.height() <= 0.0 {
            return;
        }

        if self.canvas.pending_framing {
            self.canvas.fit_scene(viewport_rect);
            self.canvas.pending_framing = false;
        }

        let palette = theme::canvas_palette(ui.visuals().dark_mode);
        painter.rect_filled(viewport_rect, 0.0, palette.background);

        let focus_id = self.current_focus_person();
        let center_available = focus_id.as_deref().is_some_and(|id| {
            self.canvas
                .scene
                .nodes
                .iter()
                .any(|node| node.person_id == id)
        });
        let hud_depth = if self.pedigree.mode == pedigree::GraphMode::All {
            None
        } else {
            Some(self.pedigree.focal_depth)
        };
        let hud = canvas_hud::show(ui, viewport_rect, hud_depth, center_available);
        let mut layout_changed = false;
        match hud.action {
            Some(HudAction::ZoomIn) => {
                self.canvas
                    .viewport
                    .zoom_at(1.25, viewport_rect.center(), viewport_rect);
            }
            Some(HudAction::ZoomOut) => {
                self.canvas
                    .viewport
                    .zoom_at(0.8, viewport_rect.center(), viewport_rect);
            }
            Some(HudAction::FitToScreen) => self.canvas.fit_scene(viewport_rect),
            Some(HudAction::CenterOnRoot) => {
                if let Some(id) = focus_id.as_deref()
                    && let Some(node) = self
                        .canvas
                        .scene
                        .nodes
                        .iter()
                        .find(|node| node.person_id == id)
                {
                    self.canvas.viewport.pan = super::loading::pan_centering(
                        node.bounds.center(),
                        self.canvas.viewport.zoom,
                    );
                }
            }
            Some(HudAction::FocusDepth(depth)) => {
                self.pedigree.mode = pedigree::GraphMode::Focal;
                self.pedigree.focal_depth = depth;
                self.pedigree.expanded.clear();
                layout_changed = true;
            }
            Some(HudAction::ShowAll) => {
                self.pedigree.mode = pedigree::GraphMode::All;
                self.pedigree.expanded.clear();
                layout_changed = true;
            }
            None => {}
        }
        if layout_changed {
            self.rebuild_scene_layout();
            self.canvas.fit_scene(viewport_rect);
            self.canvas.pending_framing = false;
        }
        let pointer_over_hud = ui
            .input(|input| input.pointer.hover_pos())
            .is_some_and(|pos| hud.rect.contains(pos));

        let (scroll_y, pointer_pos) =
            ui.input(|input| (input.smooth_scroll_delta.y, input.pointer.hover_pos()));
        if response.hovered()
            && !pointer_over_hud
            && let Some(cursor) = pointer_pos
        {
            self.canvas
                .viewport
                .apply_scroll_y(scroll_y, cursor, viewport_rect);
        }

        if !pointer_over_hud
            && response.drag_started_by(PointerButton::Primary)
            && let Some(pos) = response.interact_pointer_pos()
        {
            let canvas_pos = self.canvas.viewport.screen_to_canvas(pos, viewport_rect);
            self.canvas.drag_started_on_node = hit_test(&self.canvas.scene, canvas_pos).is_some();
        }

        let pointer_delta = ui.input(|input| input.pointer.delta());
        let pans = !pointer_over_hud
            && ((response.dragged_by(PointerButton::Primary) && !self.canvas.drag_started_on_node)
                || response.dragged_by(PointerButton::Middle));
        if pans && pointer_delta != Vec2::ZERO {
            self.canvas.viewport.pan_by(pointer_delta);
        }

        let lod = node_lod(self.canvas.viewport.zoom);
        let toggle_hit = if !pointer_over_hud && lod != NodeLod::CardsOnly {
            response.interact_pointer_pos().and_then(|pos| {
                let canvas_pos = self.canvas.viewport.screen_to_canvas(pos, viewport_rect);
                hit_test_toggle(&self.canvas.scene, canvas_pos)
                    .map(|node| (node.person_id.clone(), node.branch_toggle))
            })
        } else {
            None
        };
        if response.clicked()
            && let Some((person_id, toggle)) = toggle_hit
        {
            match toggle {
                Some(BranchToggle::Expand(_)) => {
                    self.pedigree.expanded.insert(person_id);
                }
                Some(BranchToggle::Collapse) => {
                    self.pedigree.expanded.remove(&person_id);
                }
                None => {}
            }
            self.rebuild_scene_layout();
        } else {
            let hit = if pointer_over_hud {
                None
            } else {
                response.interact_pointer_pos().and_then(|pos| {
                    let canvas_pos = self.canvas.viewport.screen_to_canvas(pos, viewport_rect);
                    hit_test(&self.canvas.scene, canvas_pos).map(|node| node.person_id.clone())
                })
            };
            match canvas_click_action(
                response.double_clicked(),
                response.clicked(),
                hit.as_deref(),
            ) {
                Some(CanvasClick::Edit(person_id)) => {
                    self.app.set_selected_person(Some(person_id.clone()));
                    self.open_person_editor(&person_id);
                }
                Some(CanvasClick::Select(person_id)) => self.app.set_selected_person(person_id),
                None => {}
            }
        }

        if !pointer_over_hud
            && !response.dragged()
            && !ui.input(|input| input.pointer.any_down())
            && let Some(pointer) = ui.input(|input| input.pointer.hover_pos())
            && viewport_rect.contains(pointer)
        {
            let canvas_pos = self
                .canvas
                .viewport
                .screen_to_canvas(pointer, viewport_rect);
            if let Some(node) = hit_test(&self.canvas.scene, canvas_pos) {
                let hover_toggle = lod != NodeLod::CardsOnly
                    && toggle_rect(node).is_some_and(|rect| rect.contains(canvas_pos));
                let tooltip_id = response.id.with(("node_tooltip", node.person_id.as_str()));
                egui::Tooltip::always_open(
                    ui.ctx().clone(),
                    response.layer_id,
                    tooltip_id,
                    egui::PopupAnchor::Pointer,
                )
                .show(|ui| {
                    if hover_toggle {
                        match node.branch_toggle {
                            Some(BranchToggle::Expand(count)) => {
                                ui.label(crate::i18n::tr_args(
                                    "canvas.show_more",
                                    &[("count", count.to_string())],
                                ));
                            }
                            Some(BranchToggle::Collapse) => {
                                ui.label(crate::i18n::tr("canvas.collapse_branch"));
                            }
                            None => {}
                        }
                    } else {
                        ui.label(egui::RichText::new(&node.display_name).strong());
                        if self.session.tree_settings.root_person_id.as_deref()
                            == Some(node.person_id.as_str())
                        {
                            ui.label(
                                egui::RichText::new(crate::i18n::tr("root.badge"))
                                    .color(palette.root_accent)
                                    .strong(),
                            );
                        }
                        if let Some(lifespan) = node.lifespan.as_deref() {
                            ui.label(egui::RichText::new(lifespan).weak());
                        }
                    }
                });
            }
        }

        paint_connectors(
            &painter,
            &self.canvas.connectors,
            &self.canvas.viewport,
            viewport_rect,
            palette.connector,
        );
        paint_nodes(
            &painter,
            &self.canvas.scene,
            &self.canvas.viewport,
            viewport_rect,
            crate::gui::nodes::NodeHighlights {
                selected: self.app.selected_person_id(),
                root: self.session.tree_settings.root_person_id.as_deref(),
            },
            &self.session.person_badges,
            &palette,
        );

        if self.canvas.scene.nodes.is_empty() {
            let hint = match self.pedigree.mode {
                pedigree::GraphMode::Focal => crate::i18n::tr("pedigree.no_root"),
                pedigree::GraphMode::Pedigree => crate::i18n::tr("pedigree.no_root"),
                pedigree::GraphMode::Family => crate::i18n::tr("family.no_root"),
                pedigree::GraphMode::Descendants => crate::i18n::tr("descendants.no_root"),
                pedigree::GraphMode::All => HINT_TEXT,
            };
            painter.text(
                viewport_rect.center(),
                Align2::CENTER_CENTER,
                hint,
                FontId::proportional(16.0),
                HINT_COLOR,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_click_edits_a_hit_node_and_suppresses_single_selection() {
        assert_eq!(
            canvas_click_action(true, true, Some("p1")),
            Some(CanvasClick::Edit("p1".to_string()))
        );
        assert_eq!(canvas_click_action(true, false, None), None);
    }

    #[test]
    fn single_click_still_selects_or_clears() {
        assert_eq!(
            canvas_click_action(false, true, Some("p1")),
            Some(CanvasClick::Select(Some("p1".to_string())))
        );
        assert_eq!(
            canvas_click_action(false, true, None),
            Some(CanvasClick::Select(None))
        );
        assert_eq!(canvas_click_action(false, false, Some("p1")), None);
    }
}

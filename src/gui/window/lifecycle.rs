//! Scene reload, framing and the interactive canvas.

use crate::app::UiStatus;
use crate::db;
use crate::db::FamilyTree;
use crate::db::MarriageInfo;
use crate::db::facts::PersonFact;
use crate::db::people::{PersonExtras, VitalDates};
use crate::db::settings::TreeSettings;
use crate::gui::connectors::{ConnectorCache, paint_connectors};
use crate::gui::inspector;
use crate::gui::layout;
use crate::gui::layout::build_pedigree_scene;
use crate::gui::nodes::hit_test;
use crate::gui::nodes::paint_nodes;
use crate::gui::pedigree;
use crate::gui::theme;
use crate::gui::watchlist;
use crate::model::descendant_view::descendant_tree;
use crate::model::family_view::{candidate_families, family_tree};
use egui::Align2;
use egui::FontId;
use egui::PointerButton;
use egui::Rect;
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
    dates: HashMap<String, VitalDates>,
    extras: HashMap<String, PersonExtras>,
    marriages: HashMap<String, MarriageInfo>,
    facts: HashMap<String, Vec<PersonFact>>,
    settings: TreeSettings,
}

fn load_scene_data(conn: &Connection) -> Result<LoadedData, String> {
    let tree = db::load_family_tree(conn).map_err(|error| error.to_string())?;
    let dates = db::people::load_vital_dates(conn).map_err(|error| error.to_string())?;
    let marriages = db::load_marriage_details(conn).map_err(|error| error.to_string())?;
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
        if active != self.seen_db {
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

    /// Refreshes only the changed people, leaving the canvas geometry intact.
    pub(super) fn refresh_people(&mut self, ids: std::collections::BTreeSet<String>) {
        if ids.is_empty() {
            return;
        }
        let loaded = self.app.with_conn(|conn| {
            ids.iter()
                .map(|id| {
                    let person = crate::db::people::load_person(conn, id)
                        .map_err(|error| error.to_string())?
                        .ok_or_else(|| format!("no person with id {id}"))?;
                    let vitals = crate::db::people::load_vital_dates_for(conn, id)
                        .map_err(|error| error.to_string())?;
                    Ok((person, vitals))
                })
                .collect::<Result<Vec<_>, String>>()
        });
        let loaded = match loaded {
            Ok(loaded) => loaded,
            Err(message) => {
                self.app.set_status(UiStatus::Error(message));
                self.reload_rows();
                return;
            }
        };
        let root_id = self.tree_settings.root_person_id.clone();
        let surname_first = self.tree_settings.surname_first;
        let mut refreshed = Vec::with_capacity(loaded.len());
        for (person, vitals) in loaded {
            if let Some(slot) = self
                .tree
                .people
                .iter_mut()
                .find(|slot| slot.id == person.id)
            {
                *slot = person.clone();
            }
            self.dates.insert(person.id.clone(), vitals);
            refreshed.push(watchlist::person_row(
                &self.tree,
                &person,
                self.dates.get(&person.id),
                self.extras.get(&person.id),
                self.person_facts
                    .get(&person.id)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]),
                root_id.as_deref(),
                surname_first,
            ));
        }
        for row in refreshed {
            if let Some(slot) = self.rows.iter_mut().find(|existing| existing.id == row.id) {
                *slot = row;
            } else {
                self.rows.push(row);
            }
        }
        self.couple_rows =
            crate::model::couples::couples(&self.tree, &self.marriages, surname_first);
        self.couples.mark_dirty();
        self.watch.mark_dirty();
        self.refresh_person_badges();
        self.reload_bookmarks();
        self.refresh_group_member_counts();
        self.research.problems.loaded = false;
        self.places.loaded = false;
        self.map.loaded = false;
        self.reload_person_privacy();
        self.tree_revision = self.tree_revision.wrapping_add(1);
        *self.relationship_cache.borrow_mut() = None;
        layout::relabel_scene(&mut self.scene, &self.tree, surname_first);
    }

    fn refresh_group_member_counts(&mut self) {
        if self.research.groups.loaded {
            for group in &mut self.research.groups.groups {
                if let Some(rule) = &group.rule {
                    group.member_count =
                        crate::gui::groups::rule_members(&self.rows, rule).len() as i64;
                }
            }
            self.research.groups.rule_signature = None;
        }
    }

    /// Loads people, families, vitals and dates from the active database,
    /// refreshes the watch-list rows and queues a re-centre of the viewport.
    pub(super) fn reload_scene(&mut self) {
        self.reload_data(true);
        self.pending_framing = true;
    }

    fn reload_data(&mut self, layout_changed: bool) {
        let active = self.app.active_db().map(Path::to_path_buf);
        let switched = self.seen_db != active;
        let data = match active.as_deref() {
            Some(path) => match self.app.with_conn(load_scene_data) {
                Ok(data) => data,
                Err(message) => {
                    self.app.set_status(UiStatus::Error(format!(
                        "Could not load {}: {message}",
                        path.display()
                    )));
                    self.seen_db = active;
                    return;
                }
            },
            None => LoadedData::default(),
        };
        self.tree_revision = self.tree_revision.wrapping_add(1);
        let LoadedData {
            tree,
            dates,
            extras,
            marriages,
            facts,
            settings,
        } = data;
        self.tree = tree;
        self.dates = dates;
        self.extras = extras;
        self.marriages = marriages;
        self.person_facts = facts;
        self.tree_settings = settings;
        self.rows = watchlist::rows(
            &self.tree,
            &self.dates,
            &self.extras,
            &self.person_facts,
            self.tree_settings.root_person_id.as_deref(),
            self.tree_settings.surname_first,
        );
        self.couple_rows = crate::model::couples::couples(
            &self.tree,
            &self.marriages,
            self.tree_settings.surname_first,
        );
        self.couples.mark_dirty();
        self.map.loaded = false;
        self.media.albums_loaded = false;
        self.refresh_person_badges();
        self.reload_bookmarks();
        let ids: std::collections::HashSet<String> = self
            .tree
            .people
            .iter()
            .map(|person| person.id.clone())
            .collect();
        self.history
            .retain_existing(|person_id| ids.contains(person_id));
        self.watch.mark_dirty();
        self.research.problems.loaded = false;
        self.refresh_group_member_counts();
        self.seen_db = self.app.active_db().map(Path::to_path_buf);
        if switched {
            self.places = crate::gui::places::PlacesState::default();
            self.map = crate::gui::map::MapState::default();
            self.names = crate::gui::names::NamesState::default();
            self.fact_types = crate::gui::fact_types::FactTypesState::default();
            self.sources = crate::gui::sources::SourcesState::default();
            self.citations = crate::gui::citations::CitationsState::default();
            self.repositories = crate::gui::repositories::RepositoriesState::default();
            self.pending_participants = None;
            self.pending_new_person = None;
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
            self.history.clear();
            self.pending_history_nav = None;
            self.bookmarks.clear();
            self.watch.advanced = None;
            self.person_privacy = None;
            self.notes = crate::gui::notes::NotesState::default();
            self.person_editor = None;
            self.photo_tree = crate::gui::photo_tree::PhotoTreeState::default();
            self.scrapbook = crate::gui::scrapbook::ScrapbookState::default();
            self.pedigree_chart = crate::gui::pedigree_chart::PedigreeChartState::default();
            self.family_sheet = crate::gui::family_sheet::FamilySheetState::default();
            self.family_book = crate::gui::family_book::FamilyBookState::default();
            self.website_export = crate::gui::website_export::WebsiteExportState::default();
            self.share_bundle = crate::gui::share_bundle::ShareBundleState::default();
            self.individual_summary =
                crate::gui::individual_summary::IndividualSummaryState::default();
            self.individual_list = crate::gui::individual_list::IndividualListState::default();
            self.ahnentafel_list = crate::gui::ahnentafel_list::AhnentafelListState::default();
            self.descendant_list = crate::gui::descendant_list::DescendantListState::default();
            self.kinship_report = crate::gui::kinship_report::KinshipReportState::default();
            self.calendar_report = crate::gui::calendar_report::CalendarReportState::default();
            self.timeline = crate::gui::timeline::TimelineState::default();
            self.administrative_lists =
                crate::gui::administrative_lists::AdministrativeListsState::default();
            self.cleanup_report = crate::gui::cleanup_report::CleanupReportState::default();
            self.audit_report = crate::gui::audit_report::AuditReportState::default();
            self.fan_chart = crate::gui::fan_chart::FanChartState::default();
            self.hourglass_chart = crate::gui::hourglass_chart::HourglassChartState::default();
            self.associations.clear();
            self.associations_owner = None;
            self.pending_association = None;
            self.media = crate::gui::media::MediaState::default();
            self.media_repair = crate::gui::media_repair::MediaRepairState::default();
            self.media_attach = None;
            self.research = crate::gui::research::ResearchState::default();
            self.task_attach = None;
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
                &mut self.scene,
                &self.tree,
                self.tree_settings.surname_first,
            );
        }
    }

    /// Rebuilds the canvas scene for the active All or Pedigree mode.
    pub(super) fn rebuild_scene_layout(&mut self) {
        let surname_first = self.tree_settings.surname_first;
        match self.pedigree.mode {
            pedigree::GraphMode::All => {
                let scene = layout::build_scene(&self.tree, surname_first);
                self.replace_scene(scene);
            }
            pedigree::GraphMode::Pedigree => match self.pedigree.root_id.as_deref() {
                Some(root) if self.tree.people.iter().any(|person| person.id == root) => {
                    let scene = build_pedigree_scene(
                        &self.tree,
                        root,
                        self.pedigree.generations.levels(),
                        surname_first,
                    );
                    self.replace_scene(scene);
                }
                _ => self.replace_scene(super::loading::empty_scene()),
            },
            pedigree::GraphMode::Family => match self.pedigree.family_root_id.as_deref() {
                Some(root) if self.tree.people.iter().any(|person| person.id == root) => {
                    let candidates = candidate_families(&self.tree, root);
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
                        family_tree(&self.tree, root, self.pedigree.family_id.as_deref());
                    let scene = layout::build_scene(&filtered, surname_first);
                    self.replace_scene(scene);
                }
                _ => self.replace_scene(super::loading::empty_scene()),
            },
            pedigree::GraphMode::Descendants => match self.pedigree.descendant_root_id.as_deref() {
                Some(root) if self.tree.people.iter().any(|person| person.id == root) => {
                    let filtered = descendant_tree(
                        &self.tree,
                        root,
                        self.pedigree.descendant_generations.levels(),
                    );
                    let scene = layout::build_scene(&filtered, surname_first);
                    self.replace_scene(scene);
                }
                _ => self.replace_scene(super::loading::empty_scene()),
            },
        }
    }

    fn replace_scene(&mut self, mut scene: crate::gui::layout::TreeScene) {
        self.connectors = ConnectorCache::new(&scene);
        if let Some(bounds) = self.connectors.bounds() {
            scene.bounds = scene.bounds.union(bounds);
        }
        self.scene = scene;
    }

    /// Scales and centres the whole loaded scene inside `viewport_rect`
    /// once per reload, so even a very wide tree opens fully visible
    /// instead of showing a small slice at 1:1.
    pub(super) fn fit_scene(&mut self, viewport_rect: Rect) {
        self.viewport.fit_to(self.scene.bounds, viewport_rect);
    }

    pub(super) fn canvas(&mut self, ui: &mut Ui) {
        let selected = self.app.selected_person_id().map(str::to_string);
        let surname_first = self.tree_settings.surname_first;
        let person_label = |id: &str| {
            self.tree
                .people
                .iter()
                .find(|person| person.id == id)
                .map(|person| inspector::person_label(person, surname_first))
        };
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
                candidate_families(&self.tree, root)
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
            pedigree_root_label.as_deref(),
            family_root_label.as_deref(),
            &family_options,
            descendant_root_label.as_deref(),
        ) {
            self.rebuild_scene_layout();
            self.pending_framing = true;
        }
        ui.separator();
        let (response, painter) =
            ui.allocate_painter(ui.available_size_before_wrap(), Sense::click_and_drag());
        let viewport_rect = response.rect;
        if viewport_rect.width() <= 0.0 || viewport_rect.height() <= 0.0 {
            return;
        }

        if self.pending_framing {
            self.fit_scene(viewport_rect);
            self.pending_framing = false;
        }

        let (scroll_y, pointer_pos) =
            ui.input(|i| (i.smooth_scroll_delta.y, i.pointer.hover_pos()));
        if response.hovered()
            && let Some(cursor) = pointer_pos
        {
            self.viewport
                .apply_scroll_y(scroll_y, cursor, viewport_rect);
        }

        if response.drag_started_by(PointerButton::Primary)
            && let Some(pos) = response.interact_pointer_pos()
        {
            let canvas_pos = self.viewport.screen_to_canvas(pos, viewport_rect);
            self.drag_started_on_node = hit_test(&self.scene, canvas_pos).is_some();
        }

        let pointer_delta = ui.input(|i| i.pointer.delta());
        let pans = (response.dragged_by(PointerButton::Primary) && !self.drag_started_on_node)
            || response.dragged_by(PointerButton::Middle);
        if pans && pointer_delta != Vec2::ZERO {
            self.viewport.pan_by(pointer_delta);
        }

        let hit = response.interact_pointer_pos().and_then(|pos| {
            let canvas_pos = self.viewport.screen_to_canvas(pos, viewport_rect);
            hit_test(&self.scene, canvas_pos).map(|node| node.person_id.clone())
        });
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

        paint_connectors(&painter, &self.connectors, &self.viewport, viewport_rect);
        paint_nodes(
            &painter,
            &self.scene,
            &self.viewport,
            viewport_rect,
            self.app.selected_person_id(),
            &self.person_badges,
        );

        if self.scene.nodes.is_empty() {
            let hint = match self.pedigree.mode {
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

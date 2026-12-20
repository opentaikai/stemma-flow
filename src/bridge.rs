//! Public service facade for embedding the Stemma Flow backend in a Tauri shell.
//!
//! The egui window keeps its own private state and direct `StemmaApp` access.
//! This module exposes a small serializable API for the experimental Tauri +
//! Svelte frontend without making the internal application modules public.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::app::{self, StemmaApp, UiStatus};
use crate::config::{self, AppConfig};
use crate::connections::{Relative, connections as person_connections, person_label};
use crate::connectors;
use crate::db::focused::{self, FocusedMode};
use crate::db::notes::NoteOwner;
use crate::db::people::{self, PersonDetails};
use crate::db::people_page::{self, PeopleCursor, PeoplePageRequest, PeopleSort};
use crate::db::settings as settings_store;
use crate::error::AppError;
use crate::i18n;
use crate::layout;
use crate::model::tree_scale::LargeTreePolicy;

const RECENT_TREES_CAP: usize = 8;
const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
const ISSUES_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/issues");
const LICENSE_NAME: &str = env!("CARGO_PKG_LICENSE");
const LICENSE_URL: &str = "https://www.apache.org/licenses/LICENSE-2.0";

/// Localized status-bar state exposed to the frontend.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct JobStatusDto {
    pub kind: String,
    pub text: String,
    pub is_error: bool,
}

/// Summary of the active tree shown in the toolbar and welcome screen.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TreeSummaryDto {
    pub path: String,
    pub people: i64,
    pub families: i64,
    pub events: i64,
    pub large: bool,
    pub surname_first: bool,
    pub root_person_id: Option<String>,
}

/// One bookmarked person shown in the menu bar.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BookmarkDto {
    pub person_id: String,
    pub name: String,
}

/// Initial state returned when the frontend boots or refreshes its shell.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BootstrapDto {
    pub version: String,
    pub repository: String,
    pub issues_url: String,
    pub license_name: String,
    pub license_url: String,
    pub config: AppConfig,
    pub recent_trees: Vec<String>,
    pub bookmarks: Vec<BookmarkDto>,
    pub active_tree: Option<TreeSummaryDto>,
    pub selected_person_id: Option<String>,
    pub warnings: Vec<String>,
    pub status: JobStatusDto,
    pub busy: bool,
    pub import_progress: Option<usize>,
}

/// Poll result for background jobs and tree change notifications.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PollDto {
    pub changed: bool,
    pub tree_changed: bool,
    pub rows_changed: bool,
    pub people_changed: Vec<String>,
    pub busy: bool,
    pub status: JobStatusDto,
    pub import_progress: Option<usize>,
    pub active_tree: Option<TreeSummaryDto>,
    pub selected_person_id: Option<String>,
}

/// Axis-aligned rectangle in canvas coordinates.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct RectDto {
    pub min_x: f32,
    pub min_y: f32,
    pub max_x: f32,
    pub max_y: f32,
}

/// One person node in the graph scene.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GraphNodeDto {
    pub person_id: String,
    pub display_name: String,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// One child anchor attached to a family union.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GraphChildDto {
    pub person_id: String,
    pub x: f32,
    pub y: f32,
}

/// One family union and its connector anchors.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GraphUnionDto {
    pub family_id: String,
    pub parents: Vec<String>,
    pub spouse_line: Option<[[f32; 2]; 2]>,
    pub union: [f32; 2],
    pub trunk_y: f32,
    pub trunk_lane: u32,
    pub parent_rank_y: f32,
    pub children: Vec<GraphChildDto>,
}

/// One straight connector segment in canvas coordinates.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GraphSegmentDto {
    pub from: [f32; 2],
    pub to: [f32; 2],
}

/// Serializable graph scene for the Canvas 2D frontend.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GraphSceneDto {
    pub nodes: Vec<GraphNodeDto>,
    pub unions: Vec<GraphUnionDto>,
    pub connectors: Vec<GraphSegmentDto>,
    pub bounds: RectDto,
    pub total_people: i64,
    pub total_families: i64,
    pub total_events: i64,
    pub truncated: bool,
}

/// Cursor for the paged people list.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PeopleCursorDto {
    pub keys: Vec<String>,
    pub id: String,
}

impl From<&PeopleCursor> for PeopleCursorDto {
    fn from(cursor: &PeopleCursor) -> Self {
        Self {
            keys: cursor.keys.clone(),
            id: cursor.id.clone(),
        }
    }
}

impl From<&PeopleCursorDto> for PeopleCursor {
    fn from(cursor: &PeopleCursorDto) -> Self {
        Self {
            keys: cursor.keys.clone(),
            id: cursor.id.clone(),
        }
    }
}

/// Request for one page of people.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct PeoplePageRequestDto {
    pub filter: String,
    pub sort: String,
    pub ascending: bool,
    pub after: Option<PeopleCursorDto>,
    pub limit: usize,
}

impl Default for PeoplePageRequestDto {
    fn default() -> Self {
        Self {
            filter: String::new(),
            sort: "surname".to_string(),
            ascending: true,
            after: None,
            limit: 100,
        }
    }
}

/// One people-list row with vital dates attached.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PersonSummaryDto {
    pub id: String,
    pub display_name: String,
    pub given_name: String,
    pub middle_name: String,
    pub surname: String,
    pub nickname: String,
    pub name_prefix: String,
    pub name_suffix: String,
    pub gender: String,
    pub birth: Option<String>,
    pub birth_place: Option<String>,
    pub death: Option<String>,
    pub death_place: Option<String>,
}

/// One page of people plus the next cursor.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PeoplePageDto {
    pub people: Vec<PersonSummaryDto>,
    pub total: usize,
    pub next: Option<PeopleCursorDto>,
}

/// One relative row in the person inspector.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RelatedPersonDto {
    pub id: String,
    pub label: String,
    pub family_id: Option<String>,
    pub pedigree: Option<String>,
    pub marriage_date: Option<String>,
    pub marriage_place: Option<String>,
}

/// One family row in the person inspector.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FamilyLinkDto {
    pub id: String,
    pub label: String,
}

/// Relationship groups for a selected person.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct RelationshipsDto {
    pub parents: Vec<RelatedPersonDto>,
    pub siblings: Vec<RelatedPersonDto>,
    pub spouses: Vec<RelatedPersonDto>,
    pub children: Vec<RelatedPersonDto>,
    pub families: Vec<FamilyLinkDto>,
}

/// Alternate name shown in the inspector.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AlternateNameDto {
    pub id: String,
    pub name_type: String,
    pub display_name: String,
}

/// Note preview shown in the inspector.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NoteDto {
    pub id: String,
    pub body: String,
}

/// Privacy summary shown in the inspector.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PersonPrivacyDto {
    pub private: bool,
    pub living_override: Option<bool>,
    pub auto_living: bool,
    pub effective_living: bool,
}

/// Full editable state for the selected person.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PersonInspectorDto {
    pub id: String,
    pub display_name: String,
    pub details: PersonDetails,
    pub relationships: RelationshipsDto,
    pub alternate_names: Vec<AlternateNameDto>,
    pub notes: Vec<NoteDto>,
    pub privacy: Option<PersonPrivacyDto>,
    pub bookmarked: bool,
    pub is_root: bool,
    pub surname_first: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct PersistedUiState {
    recent_trees: Vec<String>,
}

/// Backend service owned by the Tauri shell.
pub struct AppService {
    app: StemmaApp,
    config: AppConfig,
    recent_trees: Vec<String>,
    config_path: Option<PathBuf>,
    state_path: Option<PathBuf>,
    warnings: Vec<String>,
    graph_cache: Option<GraphSceneDto>,
}

impl AppService {
    /// Loads the persisted config and recent trees, reopening the last tree
    /// when it still loads.
    pub fn load() -> Self {
        let loaded = AppConfig::load_with_warning();
        let state_path = default_state_path();
        let recent = load_recent(state_path.as_deref());
        let mut service = Self::new(loaded.config, recent, config::config_path(), state_path);
        if let Some(warning) = loaded.warning {
            service.warnings.push(warning.message());
        }
        service.reopen_last_tree();
        service
    }

    /// Creates a service with explicit paths. Tests use temporary paths so
    /// they never touch the user's real configuration or recent-tree file.
    pub fn new(
        config: AppConfig,
        recent_trees: Vec<String>,
        config_path: Option<PathBuf>,
        state_path: Option<PathBuf>,
    ) -> Self {
        let mut service = Self {
            app: StemmaApp::new(),
            config,
            recent_trees,
            config_path,
            state_path,
            warnings: Vec::new(),
            graph_cache: None,
        };
        service.apply_config();
        service
    }

    fn apply_config(&mut self) {
        i18n::set_language(&self.config.language);
        self.app
            .set_print_profiles(self.config.print_profiles.clone());
        self.app.set_report_format(self.config.report_format);
    }

    fn reopen_last_tree(&mut self) {
        let Some(last) = self.recent_trees.first().cloned() else {
            return;
        };
        let path = PathBuf::from(&last);
        if validate_tree(&path).is_ok() {
            self.app.activate_tree(path);
        } else {
            self.recent_trees.remove(0);
            self.persist_recent();
        }
    }

    /// Returns the initial shell state.
    pub fn bootstrap(&mut self) -> Result<BootstrapDto, String> {
        let bookmarks = self.list_bookmarks()?;
        Ok(BootstrapDto {
            version: env!("CARGO_PKG_VERSION").to_string(),
            repository: REPOSITORY.to_string(),
            issues_url: ISSUES_URL.to_string(),
            license_name: LICENSE_NAME.to_string(),
            license_url: LICENSE_URL.to_string(),
            config: self.config.clone(),
            recent_trees: self.recent_trees.clone(),
            bookmarks,
            active_tree: self.tree_summary(),
            selected_person_id: self.app.selected_person_id().map(str::to_string),
            warnings: self.warnings.clone(),
            status: status_dto(self.app.status()),
            busy: self.app.is_busy(),
            import_progress: self.app.import_progress(),
        })
    }

    /// Opens an existing tree after validating its schema.
    pub fn open_tree(&mut self, path: &str) -> Result<BootstrapDto, String> {
        let path = PathBuf::from(path);
        validate_tree(&path)?;
        self.app.activate_tree(path.clone());
        self.note_recent(path);
        self.graph_cache = None;
        self.bootstrap()
    }

    /// Creates a new tree database and makes it active.
    pub fn create_tree(&mut self, path: &str) -> Result<BootstrapDto, String> {
        let path = PathBuf::from(path);
        app::create_tree(&path).map_err(app_error)?;
        self.app.activate_tree(path.clone());
        self.note_recent(path);
        self.graph_cache = None;
        self.bootstrap()
    }

    /// Closes the active tree and returns to the welcome screen.
    pub fn close_tree(&mut self) -> Result<BootstrapDto, String> {
        self.app.close_tree();
        self.graph_cache = None;
        self.bootstrap()
    }

    /// Loads the graph scene for the active tree, caching it until the tree
    /// changes. Large trees return a focused neighbourhood around the
    /// selection or root instead of materialising the whole graph.
    pub fn graph_scene(&mut self) -> Result<GraphSceneDto, String> {
        if let Some(cache) = &self.graph_cache {
            return Ok(cache.clone());
        }
        if self.app.active_db().is_none() {
            return Err("No tree is open".to_string());
        }
        let selected = self.app.selected_person_id().map(str::to_string);
        let loaded = self.app.with_conn(|conn| {
            let scale = crate::db::tree_scale(conn)?;
            let settings = settings_store::load_tree_settings(conn)?;
            let policy = LargeTreePolicy::default();
            let truncated = policy.is_large(scale);
            let tree = if truncated {
                let focus = selected.or(settings.root_person_id.clone());
                match focus {
                    Some(focus) => {
                        focused::load_focused_tree(conn, &focus, FocusedMode::Family, 1)?
                    }
                    None => crate::db::FamilyTree::default(),
                }
            } else {
                crate::db::load_family_tree(conn)?
            };
            let scene = layout::build_scene(&tree, settings.surname_first);
            Ok((scene, scale, truncated))
        });
        let (scene, scale, truncated) = loaded.map_err(app_error)?;
        let connectors = connectors::build_segments(&scene);
        let dto = GraphSceneDto {
            nodes: scene
                .nodes
                .iter()
                .map(|node| GraphNodeDto {
                    person_id: node.person_id.clone(),
                    display_name: node.display_name.clone(),
                    x: node.bounds.min.x,
                    y: node.bounds.min.y,
                    width: node.bounds.width(),
                    height: node.bounds.height(),
                })
                .collect(),
            unions: scene
                .unions
                .iter()
                .map(|union| GraphUnionDto {
                    family_id: union.family_id.clone(),
                    parents: union.parents.clone(),
                    spouse_line: union.spouse_line.map(|[a, b]| [[a.x, a.y], [b.x, b.y]]),
                    union: [union.union.x, union.union.y],
                    trunk_y: union.trunk_y,
                    trunk_lane: union.trunk_lane,
                    parent_rank_y: union.parent_rank_y,
                    children: union
                        .children
                        .iter()
                        .map(|(person_id, point)| GraphChildDto {
                            person_id: person_id.clone(),
                            x: point.x,
                            y: point.y,
                        })
                        .collect(),
                })
                .collect(),
            connectors: connectors
                .iter()
                .map(|[from, to]| GraphSegmentDto {
                    from: [from.x, from.y],
                    to: [to.x, to.y],
                })
                .collect(),
            bounds: RectDto {
                min_x: scene.bounds.min.x,
                min_y: scene.bounds.min.y,
                max_x: scene.bounds.max.x,
                max_y: scene.bounds.max.y,
            },
            total_people: scale.people,
            total_families: scale.families,
            total_events: scale.events,
            truncated,
        };
        self.graph_cache = Some(dto.clone());
        Ok(dto)
    }

    /// Loads one page of the people list.
    pub fn people_page(&mut self, request: PeoplePageRequestDto) -> Result<PeoplePageDto, String> {
        let sort = match request.sort.as_str() {
            "gender" => PeopleSort::Gender,
            "updated_at" | "updatedAt" => PeopleSort::UpdatedAt,
            _ => PeopleSort::Surname,
        };
        let db_request = PeoplePageRequest {
            filter: request.filter,
            sort,
            ascending: request.ascending,
            after: request.after.as_ref().map(PeopleCursor::from),
            limit: request.limit,
        };
        let page = self
            .app
            .with_conn(|conn| {
                let settings = settings_store::load_tree_settings(conn)?;
                let page = people_page::load_people_page(conn, &db_request)?;
                let ids: Vec<String> = page.people.iter().map(|person| person.id.clone()).collect();
                let vitals = people::load_vital_dates_for_ids(conn, &ids)?;
                let rows = page
                    .people
                    .iter()
                    .map(|person| {
                        let vital = vitals.get(&person.id);
                        PersonSummaryDto {
                            id: person.id.clone(),
                            display_name: person_label(person, settings.surname_first),
                            given_name: person.given_name.clone(),
                            middle_name: person.middle_name.clone(),
                            surname: person.surname.clone(),
                            nickname: person.nickname.clone(),
                            name_prefix: person.name_prefix.clone(),
                            name_suffix: person.name_suffix.clone(),
                            gender: person.gender.clone(),
                            birth: vital.and_then(|vital| vital.birth.clone()),
                            birth_place: vital.and_then(|vital| vital.birth_place.clone()),
                            death: vital.and_then(|vital| vital.death.clone()),
                            death_place: vital.and_then(|vital| vital.death_place.clone()),
                        }
                    })
                    .collect();
                Ok(PeoplePageDto {
                    people: rows,
                    total: page.total,
                    next: page.next.as_ref().map(PeopleCursorDto::from),
                })
            })
            .map_err(app_error)?;
        Ok(page)
    }

    /// Selects a person and returns their inspector data when present.
    pub fn select_person(
        &mut self,
        person: Option<String>,
    ) -> Result<Option<PersonInspectorDto>, String> {
        self.app.set_selected_person(person.clone());
        self.graph_cache = None;
        match person {
            Some(person) => self.person_inspector(&person).map(Some),
            None => Ok(None),
        }
    }

    /// Loads the inspector state for one person.
    pub fn person_inspector(&mut self, person: &str) -> Result<PersonInspectorDto, String> {
        let loaded = self
            .app
            .with_conn(|conn| {
                let settings = settings_store::load_tree_settings(conn)?;
                let Some(record) = people::load_person(conn, person)? else {
                    return Err(crate::db::DbError::not_found("person", person));
                };
                let details = people::load_person_details(conn, person)?
                    .ok_or_else(|| crate::db::DbError::not_found("person", person))?;
                let tree = crate::db::load_family_tree(conn)?;
                let marriages = crate::db::load_marriage_details(conn)?;
                let pedigrees = people::load_child_pedigrees(conn)?;
                let connections = person_connections(
                    &tree,
                    person,
                    &marriages,
                    &pedigrees,
                    settings.surname_first,
                );
                let alternate_names = crate::db::names::list_alternate_names(conn, person)?;
                let notes =
                    crate::db::notes::list_notes(conn, &NoteOwner::Person(person.to_string()))?;
                let privacy = crate::db::privacy::load_person_privacy(
                    conn,
                    person,
                    crate::db::privacy::current_year(conn)?,
                    crate::db::privacy::DEFAULT_LIVING_AGE,
                )?;
                let bookmarked =
                    crate::db::bookmarks::list_bookmarks(conn, settings.surname_first)?
                        .iter()
                        .any(|bookmark| bookmark.person_id == person);
                let to_related = |relative: &Relative| RelatedPersonDto {
                    id: relative.id.clone(),
                    label: relative.label.clone(),
                    family_id: relative.family_id.clone(),
                    pedigree: relative.pedigree.map(|value| value.as_str().to_string()),
                    marriage_date: relative
                        .marriage
                        .as_ref()
                        .and_then(|marriage| marriage.date.clone()),
                    marriage_place: relative
                        .marriage
                        .as_ref()
                        .and_then(|marriage| marriage.place.clone()),
                };
                Ok(PersonInspectorDto {
                    id: record.id.clone(),
                    display_name: person_label(&record, settings.surname_first),
                    details,
                    relationships: RelationshipsDto {
                        parents: connections.parents.iter().map(to_related).collect(),
                        siblings: connections.siblings.iter().map(to_related).collect(),
                        spouses: connections.spouses.iter().map(to_related).collect(),
                        children: connections.children.iter().map(to_related).collect(),
                        families: connections
                            .families
                            .iter()
                            .map(|family| FamilyLinkDto {
                                id: family.id.clone(),
                                label: family.label.clone(),
                            })
                            .collect(),
                    },
                    alternate_names: alternate_names
                        .iter()
                        .map(|name| AlternateNameDto {
                            id: name.id.clone(),
                            name_type: name.name_type.clone(),
                            display_name: name.display_name(settings.surname_first),
                        })
                        .collect(),
                    notes: notes
                        .iter()
                        .map(|note| NoteDto {
                            id: note.id.clone(),
                            body: note.body.clone(),
                        })
                        .collect(),
                    privacy: privacy.map(|privacy| PersonPrivacyDto {
                        private: privacy.private,
                        living_override: privacy.living_override,
                        auto_living: privacy.auto_living,
                        effective_living: privacy.effective_living,
                    }),
                    bookmarked,
                    is_root: settings.root_person_id.as_deref() == Some(person),
                    surname_first: settings.surname_first,
                })
            })
            .map_err(app_error)?;
        Ok(loaded)
    }

    /// Saves profile and vital fields for one person.
    pub fn save_person(
        &mut self,
        person: &str,
        details: PersonDetails,
    ) -> Result<PersonInspectorDto, String> {
        self.app.edit_person(person, details).map_err(app_error)?;
        self.graph_cache = None;
        self.person_inspector(person)
    }

    /// Adds a person and returns their inspector state.
    pub fn add_person(&mut self, details: PersonDetails) -> Result<PersonInspectorDto, String> {
        let id = self.app.add_person(details).map_err(app_error)?;
        self.graph_cache = None;
        self.person_inspector(&id)
    }

    /// Sets or clears the tree root person.
    pub fn set_root(&mut self, person: Option<String>) -> Result<BootstrapDto, String> {
        self.app
            .set_root_person(person.as_deref())
            .map_err(app_error)?;
        self.graph_cache = None;
        self.bootstrap()
    }

    /// Lists bookmarks in insertion order for the menu bar.
    pub fn list_bookmarks(&mut self) -> Result<Vec<BookmarkDto>, String> {
        if self.app.active_db().is_none() {
            return Ok(Vec::new());
        }
        self.app
            .with_conn(|conn| {
                let settings = settings_store::load_tree_settings(conn)?;
                let bookmarks = crate::db::bookmarks::list_bookmarks(conn, settings.surname_first)?;
                Ok(bookmarks
                    .into_iter()
                    .map(|bookmark| BookmarkDto {
                        person_id: bookmark.person_id,
                        name: bookmark.name,
                    })
                    .collect())
            })
            .map_err(app_error)
    }

    /// Toggles a bookmark and returns the refreshed inspector state.
    pub fn toggle_bookmark(&mut self, person: &str) -> Result<PersonInspectorDto, String> {
        self.app.toggle_bookmark(person).map_err(app_error)?;
        self.person_inspector(person)
    }

    /// Removes a bookmark and returns the remaining bookmarks.
    pub fn remove_bookmark(&mut self, person: &str) -> Result<Vec<BookmarkDto>, String> {
        self.app.remove_bookmark(person).map_err(app_error)?;
        self.list_bookmarks()
    }

    /// Updates persisted UI preferences and saves `config.toml`.
    pub fn set_config(&mut self, mut config: AppConfig) -> Result<BootstrapDto, String> {
        config.sanitize();
        if let Some(path) = &self.config_path {
            config.save_to(path)?;
        }
        self.config = config;
        self.apply_config();
        self.bootstrap()
    }

    /// Switches the interface language and persists it.
    pub fn set_language(&mut self, language: &str) -> Result<BootstrapDto, String> {
        if !i18n::is_supported(language) {
            return Err(format!("unsupported language code: {language}"));
        }
        let mut config = self.config.clone();
        config.language = language.to_string();
        self.set_config(config)
    }

    /// Updates the active tree's surname-first display preference.
    pub fn set_surname_first(&mut self, enabled: bool) -> Result<BootstrapDto, String> {
        self.app.set_surname_first(enabled).map_err(app_error)?;
        self.graph_cache = None;
        self.bootstrap()
    }

    /// Starts a GEDCOM import into the active tree.
    pub fn start_import(&mut self, source: &str) -> Result<BootstrapDto, String> {
        if self.app.active_db().is_none() {
            return Err("No tree is open".to_string());
        }
        if self.app.is_busy() {
            return Err("A background job is already running".to_string());
        }
        self.app.begin_import(PathBuf::from(source));
        self.bootstrap()
    }

    /// Starts a GEDCOM import into a new tree and activates it when finished.
    pub fn start_import_new(&mut self, source: &str, target: &str) -> Result<BootstrapDto, String> {
        if self.app.is_busy() {
            return Err("A background job is already running".to_string());
        }
        self.app
            .begin_import_new(PathBuf::from(source), PathBuf::from(target));
        self.bootstrap()
    }

    /// Requests cancellation of the running GEDCOM import.
    pub fn cancel_import(&mut self) -> Result<BootstrapDto, String> {
        self.app.cancel_import();
        self.bootstrap()
    }

    /// Drains background job events and reports tree changes.
    pub fn poll(&mut self) -> Result<PollDto, String> {
        let previous_active = self.app.active_db().map(Path::to_path_buf);
        let polled = self.app.poll();
        let changes = self.app.take_changes();
        let current_active = self.app.active_db().map(Path::to_path_buf);
        let active_changed = current_active != previous_active;
        if active_changed {
            if let Some(path) = current_active.clone() {
                self.note_recent(path);
            }
            self.graph_cache = None;
        } else if changes.tree {
            self.graph_cache = None;
        }
        if polled && let Some(path) = self.app.take_restored_path() {
            self.note_recent(path);
        }
        let people_changed: Vec<String> = changes.people.into_iter().collect();
        let changed =
            polled || active_changed || changes.tree || changes.rows || !people_changed.is_empty();
        Ok(PollDto {
            changed,
            tree_changed: active_changed || changes.tree,
            rows_changed: changes.rows,
            people_changed,
            busy: self.app.is_busy(),
            status: status_dto(self.app.status()),
            import_progress: self.app.import_progress(),
            active_tree: self.tree_summary(),
            selected_person_id: self.app.selected_person_id().map(str::to_string),
        })
    }

    fn tree_summary(&self) -> Option<TreeSummaryDto> {
        let path = self.app.active_db()?.to_string_lossy().to_string();
        let summary = self
            .app
            .with_conn(|conn| {
                let scale = crate::db::tree_scale(conn)?;
                let settings = settings_store::load_tree_settings(conn)?;
                Ok((scale, settings))
            })
            .ok()?;
        let (scale, settings) = summary;
        Some(TreeSummaryDto {
            path,
            people: scale.people,
            families: scale.families,
            events: scale.events,
            large: LargeTreePolicy::default().is_large(scale),
            surname_first: settings.surname_first,
            root_person_id: settings.root_person_id,
        })
    }

    fn note_recent(&mut self, path: PathBuf) {
        let text = path.to_string_lossy().to_string();
        self.recent_trees.retain(|entry| entry != &text);
        self.recent_trees.insert(0, text);
        self.recent_trees.truncate(RECENT_TREES_CAP);
        self.persist_recent();
    }

    fn persist_recent(&mut self) {
        let Some(path) = &self.state_path else {
            return;
        };
        let state = PersistedUiState {
            recent_trees: self.recent_trees.clone(),
        };
        if let Err(error) = write_json_state(path, &state) {
            self.warnings.push(error);
        }
    }
}

fn status_dto(status: &UiStatus) -> JobStatusDto {
    let kind = match status {
        UiStatus::Idle => "idle",
        UiStatus::Running(_) => "running",
        UiStatus::Success(_) => "success",
        UiStatus::Job(_) => "job",
        UiStatus::Cancelled => "cancelled",
        UiStatus::Error(_) => "error",
    };
    let is_error = matches!(status, UiStatus::Error(_))
        || matches!(status, UiStatus::Job(outcome) if outcome.is_error());
    JobStatusDto {
        kind: kind.to_string(),
        text: app::status_text::status_text(status),
        is_error,
    }
}

fn app_error(error: AppError) -> String {
    if error.is_lock() {
        i18n::tr("status.database_busy").to_string()
    } else {
        error.to_string()
    }
}

fn default_state_path() -> Option<PathBuf> {
    Some(
        dirs::config_dir()?
            .join("stemma-flow")
            .join("ui-state.json"),
    )
}

fn load_recent(path: Option<&Path>) -> Vec<String> {
    let Some(path) = path else {
        return Vec::new();
    };
    let Ok(text) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<PersistedUiState>(&text)
        .map(|state| state.recent_trees)
        .unwrap_or_default()
}

fn write_json_state(path: &Path, state: &PersistedUiState) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "UI state path has no parent directory".to_string())?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let text = serde_json::to_string_pretty(state).map_err(|error| error.to_string())?;
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, text).map_err(|error| error.to_string())?;
    fs::rename(&temp, path).map_err(|error| error.to_string())
}

fn validate_tree(path: &Path) -> Result<(), String> {
    let conn = crate::db::open_connection(path).map_err(|error| error.to_string())?;
    let is_tree = conn
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'people'",
            [],
            |_| Ok(()),
        )
        .is_ok();
    if !is_tree {
        return Err("it has no people table".to_string());
    }
    let _ = crate::db::init_db(&conn);
    crate::db::validate_tree(&conn).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Person;
    use std::thread;
    use std::time::{Duration, Instant};

    fn assert_send<T: Send>() {}

    #[test]
    fn service_is_send() {
        assert_send::<AppService>();
    }

    fn temp_path(dir: &Path, name: &str) -> String {
        dir.join(name).to_string_lossy().to_string()
    }

    fn details(given: &str, surname: &str) -> PersonDetails {
        PersonDetails {
            given_name: given.to_string(),
            middle_name: String::new(),
            surname: surname.to_string(),
            nickname: String::new(),
            name_prefix: String::new(),
            name_suffix: String::new(),
            gender: "U".to_string(),
            birth_date: Some("1 JAN 1900".to_string()),
            birth_place: Some("London".to_string()),
            death_date: None,
            death_place: None,
        }
    }

    #[test]
    fn service_round_trips_tree_person_scene_and_config() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|error| error.to_string())?;
        let tree_path = temp_path(dir.path(), "tree.db");
        let config_path = dir.path().join("config.toml");
        let state_path = dir.path().join("ui-state.json");
        let service = AppService::new(
            AppConfig::default(),
            Vec::new(),
            Some(config_path.clone()),
            Some(state_path.clone()),
        );
        let mut service = service;
        let boot = service.create_tree(&tree_path)?;
        assert_eq!(boot.active_tree.as_ref().map(|tree| tree.people), Some(0));
        assert!(state_path.exists(), "recent tree state must be persisted");

        let person = service.add_person(details("Ada", "King"))?;
        assert_eq!(person.display_name, "Ada King");
        assert_eq!(person.relationships.parents.len(), 0);

        let scene = service.graph_scene()?;
        assert_eq!(scene.nodes.len(), 1);
        assert_eq!(scene.nodes[0].person_id, person.id);

        let page = service.people_page(PeoplePageRequestDto::default())?;
        assert_eq!(page.total, 1);
        assert_eq!(page.people[0].display_name, "Ada King");

        let updated = service.save_person(&person.id, details("Ada", "Lovelace"))?;
        assert_eq!(updated.display_name, "Ada Lovelace");

        let bookmarked = service.toggle_bookmark(&person.id)?;
        assert!(bookmarked.bookmarked);
        let bookmarks = service.list_bookmarks()?;
        assert_eq!(bookmarks.len(), 1);
        assert_eq!(bookmarks[0].person_id, person.id);
        assert!(service.bootstrap()?.repository.starts_with("https://"));
        let after_remove = service.remove_bookmark(&person.id)?;
        assert!(after_remove.is_empty());
        let rooted = service.set_root(Some(person.id.clone()))?;
        assert_eq!(
            rooted
                .active_tree
                .as_ref()
                .and_then(|tree| tree.root_person_id.as_deref()),
            Some(person.id.as_str())
        );

        let mut config = service.bootstrap()?.config;
        config.font_size = 20.0;
        let boot = service.set_config(config)?;
        assert_eq!(boot.config.font_size, 20.0);
        assert!(config_path.exists(), "config.toml must be saved");
        assert!(service.set_language("not-a-language").is_err());

        let reopened = AppService::new(
            AppConfig::default(),
            vec![tree_path.clone()],
            Some(config_path),
            Some(state_path),
        );
        assert_eq!(reopened.recent_trees, vec![tree_path]);
        Ok(())
    }

    #[test]
    fn import_job_runs_and_activates_new_tree() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|error| error.to_string())?;
        let source = dir.path().join("sample.ged");
        let target = temp_path(dir.path(), "imported.db");
        std::fs::write(
            &source,
            "0 HEAD\n\
0 @I1@ INDI\n\
1 NAME Ada /King/\n\
1 SEX F\n\
1 FAMS @F1@\n\
0 @I2@ INDI\n\
1 NAME Charles /King/\n\
1 SEX M\n\
1 FAMS @F1@\n\
0 @I3@ INDI\n\
1 NAME Elsie /King/\n\
1 SEX F\n\
1 FAMC @F1@\n\
0 @F1@ FAM\n\
1 HUSB @I2@\n\
1 WIFE @I1@\n\
1 CHIL @I3@\n\
0 TRLR\n",
        )
        .map_err(|error| error.to_string())?;
        let mut service = AppService::new(
            AppConfig::default(),
            Vec::new(),
            Some(dir.path().join("config.toml")),
            Some(dir.path().join("ui-state.json")),
        );
        let boot = service.start_import_new(&source.to_string_lossy(), &target)?;
        assert!(boot.busy);
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut active = None;
        while Instant::now() < deadline {
            let poll = service.poll()?;
            if !poll.busy {
                active = poll.active_tree;
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let active = active.ok_or_else(|| "import job did not finish".to_string())?;
        assert_eq!(active.people, 3);
        let page = service.people_page(PeoplePageRequestDto::default())?;
        assert_eq!(page.total, 3);
        let ada = page
            .people
            .iter()
            .find(|person| person.display_name == "Ada King")
            .ok_or_else(|| "Ada must be listed".to_string())?;
        let inspector = service.person_inspector(&ada.id)?;
        assert_eq!(inspector.relationships.spouses.len(), 1);
        assert_eq!(inspector.relationships.children.len(), 1);
        let scene = service.graph_scene()?;
        assert_eq!(scene.nodes.len(), 3);
        assert!(!scene.connectors.is_empty());
        Ok(())
    }

    #[test]
    fn open_tree_rejects_unrelated_database() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|error| error.to_string())?;
        let path = temp_path(dir.path(), "not-a-tree.db");
        let conn = rusqlite::Connection::open(&path).map_err(|error| error.to_string())?;
        conn.execute_batch("CREATE TABLE unrelated (id INTEGER)")
            .map_err(|error| error.to_string())?;
        drop(conn);
        let mut service = AppService::new(AppConfig::default(), Vec::new(), None, None);
        assert!(service.open_tree(&path).is_err());
        Ok(())
    }

    #[test]
    fn add_person_accepts_serialized_details() {
        let details = details("Ada", "King");
        let json = serde_json::to_string(&details).expect("serialize details");
        let decoded: PersonDetails = serde_json::from_str(&json).expect("deserialize details");
        assert_eq!(decoded, details);
        let person = Person::new("Ada", "King", "F");
        assert_eq!(person.given_name, "Ada");
    }
}

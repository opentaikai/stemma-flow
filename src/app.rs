//! Application façade: shared state, status and the background job channel.
//!
//! Concern-specific actions live in the `app` submodules. Native file dialogs
//! and file I/O run on a spawned worker thread so the egui render loop stays
//! responsive; results travel back through an `mpsc` channel that
//! [`StemmaApp::poll`] drains every frame.

mod cleanup;
mod events;
mod import_export;
mod job_runner;
mod job_steps;
mod jobs;
mod lds;
mod media;
mod persons;
mod records;
mod report_jobs;
mod reports;
mod settings;
mod tree_context;

pub(crate) use import_export::{
    create_tree, perform_export_with_progress, perform_import_with_progress,
};
#[cfg(test)]
pub(crate) use import_export::{perform_export, perform_import};

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rusqlite::Connection;

use crate::backup::{BackupReport, RestoreReport};
use crate::db::maintenance::{MaintenanceKind, MaintenanceReport};
use crate::db::semantic::{SemanticCategory, SemanticRepairResult, SemanticReport};
use crate::error::AppError;
use crate::gedcom::{ExportOptions, ImportReport};
use crate::model::audit::{AuditExportFormat, AuditFilter};
use crate::model::geocode::{GeocodeReport, GeocodeRequest};
use crate::model::print_profile::{PrintProfiles, ReportKind};
use crate::model::report_format::ReportFormat;
use crate::report::website::WebsiteReport;

use report_jobs::ReportPayload;

/// Outcome of a background import/export job.
#[derive(Debug)]
pub(crate) enum JobEvent {
    Imported(ImportReport),
    /// A freshly created tree database finished importing; the UI should
    /// make it the active tree.
    TreeReady {
        report: ImportReport,
        path: PathBuf,
    },
    Exported {
        bytes: usize,
        path: PathBuf,
    },
    BackedUp {
        path: PathBuf,
        report: BackupReport,
    },
    Restored {
        path: PathBuf,
        report: RestoreReport,
    },
    Cancelled,
    Maintenance {
        report: MaintenanceReport,
        backup_path: Option<PathBuf>,
    },
    ReportExported {
        kind: ReportKind,
        path: PathBuf,
        bytes: usize,
        count: usize,
    },
    AuditLogExported {
        rows: usize,
    },
    SvgExported {
        path: PathBuf,
        bytes: usize,
    },
    WebsiteExported {
        path: PathBuf,
        pages: usize,
        media: usize,
        bytes: usize,
    },
    ShareBundleExported {
        path: PathBuf,
        media: usize,
        total_bytes: u64,
        database_bytes: u64,
    },
    GeocodeProgress {
        done: usize,
        total: usize,
    },
    ImportProgress {
        records: usize,
    },
    ExportProgress {
        done: usize,
        total: usize,
    },
    Geocoded(Box<GeocodeReport>),
    SemanticChecked(Box<SemanticReport>),
    SemanticRepaired {
        result: Box<SemanticRepairResult>,
        backup_path: Option<PathBuf>,
    },
    Failed(String),
}

/// Completed maintenance plus an optional backup created first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MaintenanceResult {
    pub report: MaintenanceReport,
    pub backup_path: Option<PathBuf>,
}

/// Structured completion data for a background job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum JobOutcome {
    Imported {
        people: usize,
        families: usize,
        events: usize,
        citations: usize,
        participants: usize,
        warnings: usize,
    },
    ExportedGedcom {
        path: PathBuf,
        bytes: usize,
    },
    BackedUp {
        path: PathBuf,
        media_included: usize,
        media_missing: usize,
    },
    Restored {
        path: PathBuf,
        media_missing: usize,
    },
    Maintenance {
        kind: MaintenanceKind,
        healthy: bool,
        issues: usize,
        foreign_keys: usize,
        indexes_rebuilt: i64,
        size_before: u64,
        size_after: u64,
    },
    ReportExported {
        kind: ReportKind,
        path: PathBuf,
        bytes: usize,
        count: usize,
    },
    SvgExported {
        path: PathBuf,
        bytes: usize,
    },
    WebsiteExported {
        path: PathBuf,
        bytes: usize,
        pages: usize,
        media: usize,
    },
    ShareBundleExported {
        path: PathBuf,
        media: usize,
        total_bytes: u64,
        database_bytes: u64,
    },
    Geocoded {
        found: usize,
    },
}

impl JobOutcome {
    /// Whether this completion should be shown as an error.
    pub(crate) fn is_error(&self) -> bool {
        matches!(
            self,
            Self::Maintenance {
                kind: MaintenanceKind::Integrity,
                healthy: false,
                ..
            }
        )
    }
}

/// Short-running background-job phase shown in the status bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunningJob {
    Importing,
    Exporting,
    ChoosingBackupDestination,
    ChoosingRestoreSource,
    RunningMaintenance,
    CheckingSemantics,
    RepairingSemantics,
    ChoosingReportDestination,
    ChoosingSvgDestination,
    ChoosingWebsiteDestination,
    ChoosingShareBundleDestination,
    Geocoding,
}

/// Localized status text for a completed synchronous action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StatusMessage {
    pub(crate) key: &'static str,
    pub(crate) args: Vec<(&'static str, String)>,
    pub(crate) plural: Option<i64>,
}

/// Presentation state derived from the most recent job event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UiStatus {
    Idle,
    Running(RunningJob),
    Success(StatusMessage),
    Job(JobOutcome),
    Cancelled,
    Error(String),
}

impl UiStatus {
    pub(crate) fn success(key: &'static str) -> Self {
        Self::Success(StatusMessage {
            key,
            args: Vec::new(),
            plural: None,
        })
    }

    pub(crate) fn success_args(key: &'static str, args: &[(&'static str, String)]) -> Self {
        Self::Success(StatusMessage {
            key,
            args: args.to_vec(),
            plural: None,
        })
    }

    pub(crate) fn success_plural(key: &'static str, count: i64) -> Self {
        Self::Success(StatusMessage {
            key,
            args: Vec::new(),
            plural: Some(count),
        })
    }
}

enum Job {
    /// Stream a GEDCOM file into the already active tree.
    Import {
        source: PathBuf,
        cancel: Arc<AtomicBool>,
    },
    /// Import a source file into a fresh target database.
    ImportNew {
        source: PathBuf,
        target: PathBuf,
        cancel: Arc<AtomicBool>,
    },
    Export {
        options: ExportOptions,
        dest: PathBuf,
        cancel: Arc<AtomicBool>,
    },
    Backup,
    Restore,
    Maintenance {
        kind: MaintenanceKind,
        backup_first: bool,
    },
    SemanticCheck,
    SemanticRepair {
        selection: Vec<SemanticCategory>,
        backup_first: bool,
    },
    Report {
        payload: ReportPayload,
    },
    AuditLog {
        filter: AuditFilter,
        tree_name: String,
        format: AuditExportFormat,
    },
    Website(Box<WebsiteReport>),
    ShareBundle {
        name: String,
        include_audit: bool,
    },
    Svg {
        default_name: String,
        svg: String,
    },
    Geocode {
        requests: Vec<GeocodeRequest>,
        cancel: Arc<AtomicBool>,
    },
}

/// The tree data that changed since the UI last refreshed.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Changes {
    /// People, families or links changed; the canvas must re-lay out.
    pub tree: bool,
    /// Row data changed without moving the canvas.
    pub rows: bool,
    /// Individual people whose detail data changed.
    pub people: BTreeSet<String>,
}

impl Changes {
    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        !self.tree && !self.rows && self.people.is_empty()
    }
}

/// Application state shared between the UI shell and job workers.
pub struct StemmaApp {
    tree: tree_context::TreeContext,
    jobs: job_runner::JobRunner,
}

impl StemmaApp {
    /// Starts without an active tree; the welcome dashboard shows until
    /// [`Self::activate_tree`] or a background import opens one.
    pub fn new() -> Self {
        Self {
            tree: tree_context::TreeContext::default(),
            jobs: job_runner::JobRunner::default(),
        }
    }

    /// Updates the per-report print profiles used by background writers.
    pub(crate) fn set_print_profiles(&mut self, profiles: PrintProfiles) {
        self.jobs.print_profiles = profiles;
    }

    /// Updates the preferred report output format.
    pub(crate) fn set_report_format(&mut self, format: ReportFormat) {
        self.jobs.report_format = format;
    }

    pub(crate) fn is_busy(&self) -> bool {
        self.jobs.busy
    }

    /// Marks the app busy from tests that exercise the save gate without
    /// starting a real background job.
    #[cfg(test)]
    pub(crate) fn set_busy_for_test(&mut self, busy: bool) {
        self.jobs.busy = busy;
    }

    pub(crate) fn status(&self) -> &UiStatus {
        &self.jobs.status
    }

    /// Overwrites the presentation status, e.g. when an inline action is
    /// cancelled before any background job starts.
    pub(crate) fn set_status(&mut self, status: UiStatus) {
        self.jobs.status = status;
    }

    /// The tree database currently open, if any.
    pub(crate) fn active_db(&self) -> Option<&Path> {
        self.tree.active_db()
    }

    /// Makes `path` the active tree and clears any stale selection.
    pub(crate) fn activate_tree(&mut self, path: impl Into<PathBuf>) {
        self.tree.activate_tree(path);
    }

    /// Unloads the active tree so the welcome dashboard takes over.
    pub(crate) fn close_tree(&mut self) {
        self.tree.close_tree();
    }

    /// Person under the most recent canvas click, if any.
    pub(crate) fn selected_person_id(&self) -> Option<&str> {
        self.tree.selected_person_id()
    }

    /// Records the canvas selection; `None` clears it.
    pub(crate) fn set_selected_person(&mut self, person_id: Option<String>) {
        self.tree.set_selected_person(person_id);
    }

    /// Drains the changes accumulated since the last UI refresh.
    pub(crate) fn take_changes(&mut self) -> Changes {
        self.tree.take_changes()
    }

    /// Whether any tree or row data changed since the last refresh.
    #[cfg(test)]
    pub(crate) fn has_pending_changes(&self) -> bool {
        self.tree.has_pending_changes()
    }

    /// Runs `f` with shared access to the active tree's UI-thread connection.
    pub(crate) fn with_conn<T>(
        &self,
        f: impl FnOnce(&Connection) -> Result<T, crate::db::DbError>,
    ) -> Result<T, AppError> {
        self.tree.with_conn(f)
    }
}

impl Default for StemmaApp {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use crate::db::albums::AlbumDraft;
    use crate::db::dataclean::DataCleanSelection;
    use crate::db::events::PlaceEventDraft;
    use crate::db::facts::FactTypeDraft;
    use crate::db::media::{MediaDraft, MediaOwner};
    use crate::db::people::PersonDetails;
    use crate::db::places::PlaceDraft;
    use crate::db::repositories::RepositoryDraft;
    use crate::db::search_replace::ReplaceSelection;
    use crate::model::search_replace::ReplaceRequest;
    use std::sync::mpsc::channel;

    const SAMPLE: &str = "\
0 HEAD
1 SOUR TEST
0 @I1@ INDI
1 NAME Johan /Ahlberg/
1 SEX M
1 FAMS @F1@
0 @I2@ INDI
1 NAME Maria /Ekdahl/
1 SEX F
1 FAMS @F1@
0 @I3@ INDI
1 NAME Elsa /Ahlberg/
1 SEX F
1 FAMC @F1@
0 @F1@ FAM
1 HUSB @I1@
1 WIFE @I2@
1 CHIL @I3@
0 TRLR
";

    fn temp_path(extension: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "stemma-flow-{}.{}",
            uuid::Uuid::new_v4(),
            extension
        ))
    }

    #[test]
    fn exported_file_imports_into_identical_connections() -> Result<(), AppError> {
        let source = temp_path("ged");
        let seed_db = temp_path("db");
        let export_db = temp_path("db");
        let export_file = temp_path("ged");

        std::fs::write(&source, SAMPLE)?;
        let report = perform_import(&seed_db, &source)?;
        assert_eq!((report.people, report.families), (3, 1));

        perform_export(
            &seed_db,
            &export_file,
            &ExportOptions {
                include_living: true,
                include_private: true,
                write_markers: false,
                ..ExportOptions::default()
            },
        )?;
        let reimported = perform_import(&export_db, &export_file)?;
        assert_eq!(
            (
                reimported.people,
                reimported.families,
                reimported.child_links
            ),
            (3, 1, 1),
            "connections must be restored from the exported file"
        );

        let original = connections_of(&seed_db)?;
        let restored = connections_of(&export_db)?;
        assert_eq!(
            original, restored,
            "parent/child and spouse links must match exactly"
        );

        let second_export = temp_path("ged");
        perform_export(
            &export_db,
            &second_export,
            &ExportOptions {
                include_living: true,
                include_private: true,
                write_markers: false,
                ..ExportOptions::default()
            },
        )?;
        let first = std::fs::read(&export_file)?;
        let again = std::fs::read(&second_export)?;
        assert_eq!(first, again, "re-export must be byte identical");

        for path in [&source, &seed_db, &export_db, &export_file, &second_export] {
            let _ = std::fs::remove_file(path);
        }
        Ok(())
    }

    #[test]
    fn failed_import_reports_error_without_panic() {
        let missing = temp_path("db");
        let result = perform_import(&missing, Path::new("/nonexistent/file.ged"));
        assert!(result.is_err(), "missing input file must fail cleanly");
        let _ = std::fs::remove_file(missing);
    }

    #[test]
    fn poll_applies_events_and_tracks_changes() {
        let mut app = StemmaApp::new();
        assert!(!app.poll(), "without a channel there is nothing to apply");
        assert!(!app.has_pending_changes());
        assert_eq!(app.selected_person_id(), None);
        assert_eq!(app.active_db(), None, "starts without a tree");

        app.activate_tree("stemma-flow.db");
        assert_eq!(app.active_db(), Some(Path::new("stemma-flow.db")));
        assert!(
            !app.has_pending_changes(),
            "opening a tree does not rewrite data"
        );

        let (tx, rx) = channel();
        app.jobs.rx = Some(rx);
        let _ = tx.send(JobEvent::Imported(ImportReport {
            people: 2,
            families: 1,
            child_links: 1,
            events: 0,
            citations: 0,
            participants: 0,
            source_version: None,
            warnings: Vec::new(),
        }));
        assert!(app.poll(), "queued events must be applied");
        assert!(app.has_pending_changes(), "imports mark the tree changed");
        assert!(matches!(app.take_changes(), Changes { tree: true, .. }));
        assert!(!app.poll(), "a drained channel applies nothing");

        app.set_selected_person(Some("i1".to_string()));
        assert_eq!(app.selected_person_id(), Some("i1"));
        app.close_tree();
        assert_eq!(app.active_db(), None, "closing returns to the dashboard");
        assert_eq!(app.selected_person_id(), None, "closing clears selection");
    }

    #[test]
    fn event_writes_mark_scene_rows() -> Result<(), AppError> {
        let source = temp_path("ged");
        let db = temp_path("db");
        std::fs::write(
            &source,
            "0 HEAD\n0 @I1@ INDI\n1 NAME Ada /King/\n1 BIRT\n2 DATE 1 JAN 1900\n0 TRLR\n",
        )?;
        perform_import(&db, &source)?;

        let mut app = StemmaApp::new();
        app.activate_tree(&db);
        assert!(!app.has_pending_changes());

        app.save_place(&PlaceDraft {
            name: "Uppsala".to_string(),
            ..PlaceDraft::default()
        })?;
        assert!(matches!(app.take_changes(), Changes { rows: true, .. }));

        let event_id: String = app.with_conn(|conn| {
            Ok(conn.query_row("SELECT id FROM events LIMIT 1", [], |row| row.get(0))?)
        })?;
        app.save_event(&PlaceEventDraft {
            id: event_id,
            date: "2 JAN 1900".to_string(),
            ..PlaceEventDraft::default()
        })?;
        assert!(matches!(app.take_changes(), Changes { rows: true, .. }));

        app.save_fact_type(&FactTypeDraft {
            label: "Heirloom".to_string(),
            category: "Other".to_string(),
            gedcom_tag: "_HEIR".to_string(),
            ..FactTypeDraft::default()
        })?;
        assert!(matches!(app.take_changes(), Changes { rows: true, .. }));

        app.save_repository(&RepositoryDraft {
            name: "Archive".to_string(),
            ..RepositoryDraft::default()
        })?;
        assert!(matches!(app.take_changes(), Changes { rows: true, .. }));

        let _ = std::fs::remove_file(&source);
        let _ = std::fs::remove_file(&db);
        Ok(())
    }

    #[test]
    fn poll_recovers_from_a_crashed_background_job() {
        let mut app = StemmaApp::new();
        app.jobs.busy = true;
        let (tx, rx) = channel();
        app.jobs.rx = Some(rx);
        drop(tx);

        assert!(app.poll(), "the failure updates the UI state");
        assert!(!app.is_busy());
        assert!(matches!(
            app.status(),
            UiStatus::Error(message) if message.contains("ended unexpectedly")
        ));
        assert!(app.jobs.rx.is_none(), "the dead receiver is dropped");
        assert!(!app.poll(), "a cleared channel applies nothing");
    }

    #[test]
    fn poll_clears_a_finished_channel_without_overwriting_success() {
        let mut app = StemmaApp::new();
        app.jobs.busy = true;
        let (tx, rx) = channel();
        app.jobs.rx = Some(rx);
        tx.send(JobEvent::Cancelled).expect("send terminal event");
        drop(tx);

        assert!(app.poll());
        assert_eq!(app.status(), &UiStatus::Cancelled);
        assert!(!app.is_busy());
        assert!(app.jobs.rx.is_none(), "the finished receiver is dropped");
    }

    #[test]
    fn poll_clears_geocode_state_when_a_running_job_disconnects() {
        let mut app = StemmaApp::new();
        app.jobs.busy = true;
        app.jobs.geocode_cancel = Some(Arc::new(AtomicBool::new(false)));
        app.jobs.geocode_progress = Some((0, 2));
        let (tx, rx) = channel();
        app.jobs.rx = Some(rx);
        drop(tx);

        assert!(app.poll());
        assert!(!app.is_busy());
        assert_eq!(app.geocode_progress(), None);
        assert!(app.jobs.geocode_cancel.is_none());
        assert!(
            app.take_geocode_report()
                .is_some_and(|report| report.error.is_some()),
            "the disconnected job reports an error"
        );
    }

    #[test]
    fn tree_ready_event_activates_the_new_database() {
        let mut app = StemmaApp::new();
        app.jobs.busy = true;
        app.apply_event(JobEvent::TreeReady {
            report: ImportReport {
                people: 4,
                families: 1,
                child_links: 2,
                events: 0,
                citations: 0,
                participants: 0,
                source_version: None,
                warnings: Vec::new(),
            },
            path: PathBuf::from("/tmp/fresh.db"),
        });
        assert_eq!(app.active_db(), Some(Path::new("/tmp/fresh.db")));
        assert!(
            matches!(app.take_changes(), Changes { tree: true, .. }),
            "the fresh import marks the scene stale"
        );
        assert!(matches!(
            app.status(),
            UiStatus::Job(JobOutcome::Imported { people: 4, .. })
        ));
        assert_eq!(
            app.take_pending_recent_path(),
            Some(PathBuf::from("/tmp/fresh.db"))
        );
        assert_eq!(
            app.take_pending_recent_path(),
            None,
            "the imported path is consumed once"
        );
    }

    #[test]
    fn begin_without_an_active_tree_is_a_noop() {
        let mut app = StemmaApp::new();
        app.begin_import(PathBuf::from("missing.ged"));
        app.begin_export_with_options(ExportOptions::default(), PathBuf::from("missing.ged"));
        assert!(!app.is_busy(), "jobs need an open tree");
        assert_eq!(app.status(), &UiStatus::Idle);
    }

    #[test]
    fn create_tree_initialises_an_empty_schema() -> Result<(), AppError> {
        let path = temp_path("db");
        create_tree(&path)?;
        let conn = db::open_connection(&path)?;
        let tree = db::load_family_tree(&conn)?;
        assert!(tree.people.is_empty(), "a fresh tree has no people");
        assert!(tree.families.is_empty(), "a fresh tree has no families");
        let _ = std::fs::remove_file(path);
        Ok(())
    }

    #[test]
    fn find_everywhere_opens_the_active_tree() -> Result<(), AppError> {
        let path = temp_path("db");
        create_tree(&path)?;
        let mut app = StemmaApp::new();
        app.activate_tree(&path);
        app.add_person(PersonDetails::new("Ada", "", "King", "", "F", None, None))?;

        let results = app.find_everywhere("Ada", false)?;
        let people = results
            .groups
            .iter()
            .find(|group| group.kind == crate::db::find::FindKind::Person)
            .expect("person hit");
        assert!(people.hits[0].title.contains("Ada"));
        let _ = std::fs::remove_file(path);
        Ok(())
    }

    #[test]
    fn apply_event_drives_status_transitions() {
        let mut app = StemmaApp::new();
        assert_eq!(app.status(), &UiStatus::Idle);
        assert!(!app.is_busy());

        app.jobs.busy = true;
        app.apply_event(JobEvent::Imported(ImportReport {
            people: 3,
            families: 1,
            child_links: 1,
            events: 0,
            citations: 0,
            participants: 0,
            source_version: None,
            warnings: Vec::new(),
        }));
        assert!(!app.is_busy());
        assert!(matches!(
            app.status(),
            UiStatus::Job(JobOutcome::Imported { people: 3, .. })
        ));

        app.jobs.busy = true;
        app.apply_event(JobEvent::Cancelled);
        assert!(!app.is_busy());
        assert_eq!(app.status(), &UiStatus::Cancelled);

        app.jobs.busy = true;
        app.apply_event(JobEvent::Failed("disk full".to_string()));
        assert_eq!(app.status(), &UiStatus::Error("disk full".to_string()));
    }

    #[test]
    fn geocode_progress_keeps_the_job_running_until_the_report_arrives() {
        let mut app = StemmaApp::new();
        app.jobs.busy = true;
        app.jobs.geocode_cancel = Some(Arc::new(AtomicBool::new(false)));
        app.jobs.geocode_progress = Some((0, 2));

        app.apply_event(JobEvent::GeocodeProgress { done: 1, total: 2 });
        assert!(app.is_busy(), "progress events do not finish the job");
        assert_eq!(app.geocode_progress(), Some((1, 2)));

        app.apply_event(JobEvent::Geocoded(Box::default()));
        assert!(!app.is_busy());
        assert_eq!(app.geocode_progress(), None);
        assert!(app.take_geocode_report().is_some());
        assert!(
            app.take_geocode_report().is_none(),
            "the report is consumed once"
        );
    }

    #[test]
    fn import_and_export_progress_events_do_not_finish_the_job() {
        let mut app = StemmaApp::new();
        app.jobs.busy = true;
        app.apply_event(JobEvent::ImportProgress { records: 42 });
        assert!(app.is_busy());
        assert_eq!(app.import_progress(), Some(42));

        app.apply_event(JobEvent::ExportProgress { done: 3, total: 10 });
        assert!(app.is_busy());
        assert_eq!(app.export_progress(), Some((3, 10)));

        app.apply_event(JobEvent::Cancelled);
        assert!(!app.is_busy());
        assert_eq!(app.import_progress(), None);
        assert_eq!(app.export_progress(), None);
    }

    #[test]
    fn relinking_media_preserves_links_and_albums() -> Result<(), AppError> {
        let db_path = temp_path("db");
        create_tree(&db_path)?;
        let mut app = StemmaApp::new();
        app.activate_tree(&db_path);

        let place_id = app.save_place(&PlaceDraft {
            name: "Uppsala".to_string(),
            ..PlaceDraft::default()
        })?;
        let media_id = app.save_media(&MediaDraft {
            file_path: "missing/photo.jpg".to_string(),
            caption: "Photo".to_string(),
            ..MediaDraft::default()
        })?;
        app.attach_media(&media_id, &MediaOwner::Place(place_id))?;
        let album_id = app.save_album(&AlbumDraft {
            name: "Trip".to_string(),
            ..AlbumDraft::default()
        })?;
        app.add_media_to_album(&album_id, &media_id)?;

        let media_dir = db_path.with_file_name(format!("media-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&media_dir)?;
        let file = media_dir.join("photo.jpg");
        std::fs::write(&file, b"photo")?;
        app.relink_media(&media_id, &file.to_string_lossy())?;

        let record = app.load_media(&media_id)?.expect("media exists");
        assert_eq!(record.caption.as_deref(), Some("Photo"));
        assert_eq!(app.list_media_links(&media_id, false)?.len(), 1);
        assert_eq!(app.albums_for_media(&media_id, false)?.len(), 1);
        let media = app.list_media()?;
        assert_eq!(media.len(), 1);
        assert!(!media[0].missing);
        assert!(media[0].resolved_path.is_file());

        let _ = std::fs::remove_dir_all(media_dir);
        let _ = std::fs::remove_file(&db_path);
        Ok(())
    }

    #[test]
    fn data_clean_preview_and_apply_update_names() -> Result<(), AppError> {
        let path = temp_path("db");
        create_tree(&path)?;
        let mut app = StemmaApp::new();
        app.activate_tree(&path);
        app.add_person(PersonDetails::new("ADA", "", "KING", "", "F", None, None))?;

        let plan = app.data_clean_plan()?;
        assert_eq!(plan.names.len(), 1);
        let selection = DataCleanSelection::select_all(&plan);
        let report = app.apply_data_clean(&plan, &selection)?;
        assert_eq!(report.names_changed, 1);
        let conn = db::open_connection(&path)?;
        let tree = db::load_family_tree(&conn)?;
        assert_eq!(tree.people[0].given_name, "Ada");
        assert_eq!(tree.people[0].surname, "King");
        let _ = std::fs::remove_file(path);
        Ok(())
    }

    #[test]
    fn search_replace_preview_and_apply_update_names() -> Result<(), AppError> {
        let path = temp_path("db");
        create_tree(&path)?;
        let mut app = StemmaApp::new();
        app.activate_tree(&path);
        app.add_person(PersonDetails::new("Ann", "", "King", "", "F", None, None))?;

        let request = ReplaceRequest {
            find: "Ann".to_string(),
            replace: "Jane".to_string(),
            match_case: true,
            names: true,
            places: false,
            notes: false,
            filenames: false,
        };
        let plan = app.preview_search_replace(&request, false)?;
        assert_eq!(plan.changes.len(), 1);
        let report = app.apply_search_replace(&plan, &ReplaceSelection::select_all(&plan))?;
        assert_eq!(report.names, 1);

        let conn = db::open_connection(&path)?;
        let tree = db::load_family_tree(&conn)?;
        assert_eq!(tree.people[0].given_name, "Jane");
        let _ = std::fs::remove_file(path);
        Ok(())
    }

    #[test]
    fn maintenance_events_store_results_and_clear_the_block() {
        let mut app = StemmaApp::new();
        app.jobs.maintenance = true;
        app.jobs.busy = true;
        app.apply_event(JobEvent::Maintenance {
            report: MaintenanceReport {
                kind: MaintenanceKind::Compress,
                healthy: true,
                issues: Vec::new(),
                foreign_key_violations: 0,
                indexes_rebuilt: 0,
                page_count: 10,
                freelist_count: 0,
                size_before: 4096,
                size_after: 2048,
                duration_ms: 3,
            },
            backup_path: Some(PathBuf::from("/tmp/tree-backup.zip")),
        });
        assert!(!app.is_busy());
        assert!(!app.is_maintenance());
        assert!(matches!(
            app.status(),
            UiStatus::Job(JobOutcome::Maintenance {
                kind: MaintenanceKind::Compress,
                healthy: true,
                size_before: 4096,
                size_after: 2048,
                ..
            })
        ));
        let result = app.take_maintenance_result().expect("result");
        assert_eq!(result.report.kind, MaintenanceKind::Compress);
        assert_eq!(
            result.backup_path,
            Some(PathBuf::from("/tmp/tree-backup.zip"))
        );
        assert_eq!(app.take_maintenance_result(), None);

        app.jobs.maintenance = true;
        app.jobs.busy = true;
        app.apply_event(JobEvent::Maintenance {
            report: MaintenanceReport {
                kind: MaintenanceKind::Integrity,
                healthy: false,
                issues: vec!["bad page".to_string()],
                foreign_key_violations: 1,
                indexes_rebuilt: 0,
                page_count: 10,
                freelist_count: 0,
                size_before: 4096,
                size_after: 4096,
                duration_ms: 2,
            },
            backup_path: None,
        });
        assert!(matches!(
            app.status(),
            UiStatus::Job(JobOutcome::Maintenance {
                kind: MaintenanceKind::Integrity,
                healthy: false,
                issues: 1,
                foreign_keys: 1,
                ..
            })
        ));

        app.jobs.maintenance = true;
        app.jobs.busy = true;
        app.apply_event(JobEvent::Failed("database is locked".to_string()));
        assert_eq!(
            app.take_maintenance_error().as_deref(),
            Some("database is locked")
        );

        app.begin_maintenance(MaintenanceKind::Integrity, false);
        assert!(!app.is_maintenance(), "maintenance needs an open tree");
    }

    #[test]
    fn semantic_events_store_results_and_clear_the_block() {
        let mut app = StemmaApp::new();
        app.jobs.semantic = true;
        app.jobs.maintenance = true;
        app.jobs.busy = true;
        app.apply_event(JobEvent::SemanticChecked(Box::default()));
        assert!(!app.is_busy());
        assert!(!app.is_maintenance());
        assert!(app.take_semantic_report().is_some());

        app.jobs.semantic = true;
        app.jobs.maintenance = true;
        app.jobs.busy = true;
        app.apply_event(JobEvent::SemanticRepaired {
            result: Box::new(crate::db::semantic::SemanticRepairResult {
                fixed: 2,
                skipped: 1,
                report_after: crate::db::semantic::SemanticReport::default(),
                duration_ms: 3,
            }),
            backup_path: Some(PathBuf::from("/tmp/tree-backup.zip")),
        });
        assert!(!app.is_busy());
        let (result, backup) = app.take_semantic_repair().expect("result");
        assert_eq!(result.fixed, 2);
        assert_eq!(result.skipped, 1);
        assert_eq!(backup, Some(PathBuf::from("/tmp/tree-backup.zip")));

        app.jobs.semantic = true;
        app.jobs.maintenance = true;
        app.jobs.busy = true;
        app.apply_event(JobEvent::Failed("database is locked".to_string()));
        assert_eq!(
            app.take_semantic_error().as_deref(),
            Some("database is locked")
        );
    }

    #[test]
    fn research_log_export_event_reports_success() {
        let mut app = StemmaApp::new();
        app.jobs.busy = true;
        app.apply_event(JobEvent::ReportExported {
            kind: ReportKind::ResearchLog,
            path: PathBuf::from("/tmp/research-log.html"),
            bytes: 2048,
            count: 4,
        });
        assert!(!app.is_busy());
        assert!(matches!(
            app.status(),
            UiStatus::Job(JobOutcome::ReportExported {
                kind: ReportKind::ResearchLog,
                bytes: 2048,
                count: 4,
                ..
            })
        ));
    }

    #[test]
    fn group_roster_export_event_reports_success() {
        let mut app = StemmaApp::new();
        app.jobs.busy = true;
        app.apply_event(JobEvent::ReportExported {
            kind: ReportKind::GroupRoster,
            path: PathBuf::from("/tmp/group-roster.html"),
            bytes: 2048,
            count: 3,
        });
        assert!(!app.is_busy());
        assert!(matches!(
            app.status(),
            UiStatus::Job(JobOutcome::ReportExported {
                kind: ReportKind::GroupRoster,
                bytes: 2048,
                count: 3,
                ..
            })
        ));
    }

    #[test]
    fn backup_and_restore_events_update_status_and_active_tree() {
        let mut app = StemmaApp::new();
        app.jobs.busy = true;
        app.apply_event(JobEvent::BackedUp {
            path: PathBuf::from("/tmp/tree-backup.zip"),
            report: BackupReport {
                media_included: 2,
                media_missing: vec!["/tmp/missing.jpg".to_string()],
                database_bytes: 1024,
            },
        });
        assert!(matches!(
            app.status(),
            UiStatus::Job(JobOutcome::BackedUp {
                media_included: 2,
                media_missing: 1,
                ..
            })
        ));

        app.jobs.busy = true;
        app.apply_event(JobEvent::Restored {
            path: PathBuf::from("/tmp/restored.db"),
            report: RestoreReport {
                media_restored: 2,
                media_missing: 0,
            },
        });
        assert!(!app.is_busy());
        assert_eq!(app.active_db(), Some(Path::new("/tmp/restored.db")));
        assert!(matches!(
            app.status(),
            UiStatus::Job(JobOutcome::Restored {
                media_missing: 0,
                ..
            })
        ));
        assert_eq!(
            app.take_pending_recent_path(),
            Some(PathBuf::from("/tmp/restored.db"))
        );
        assert_eq!(
            app.take_pending_recent_path(),
            None,
            "recent path is consumed once"
        );
    }

    #[test]
    fn share_bundle_event_reports_total_and_database_bytes() {
        let mut app = StemmaApp::new();
        app.jobs.busy = true;
        app.apply_event(JobEvent::ShareBundleExported {
            path: PathBuf::from("/tmp/Family-share-20260101"),
            media: 3,
            total_bytes: 4096,
            database_bytes: 1024,
        });
        assert!(!app.is_busy());
        assert!(matches!(
            app.status(),
            UiStatus::Job(JobOutcome::ShareBundleExported {
                media: 3,
                total_bytes: 4096,
                database_bytes: 1024,
                ..
            })
        ));
    }

    #[test]
    fn import_events_count_warnings_and_expose_the_report_once() {
        let mut app = StemmaApp::new();
        app.jobs.busy = true;
        app.apply_event(JobEvent::Imported(ImportReport {
            people: 5,
            families: 2,
            child_links: 0,
            events: 3,
            citations: 1,
            participants: 0,
            source_version: None,
            warnings: vec!["Line 6: ignored".to_string(), "Line 9: ignored".to_string()],
        }));

        match app.status() {
            UiStatus::Job(JobOutcome::Imported {
                people: 5,
                warnings: 2,
                ..
            }) => {}
            other => panic!("expected import outcome, got {other:?}"),
        }

        let report = app
            .take_new_import_report()
            .expect("the report waits for the UI");
        assert_eq!(report.warnings.len(), 2);
        assert!(
            app.take_new_import_report().is_none(),
            "the take is one-shot"
        );
    }

    /// Renders the family links as names so two databases with freshly
    /// generated UUIDs can be compared structurally.
    fn connections_of(db_path: &Path) -> Result<String, AppError> {
        let conn = db::open_connection(db_path)?;
        let spouses: String = conn
            .query_row(
                "SELECT GROUP_CONCAT(COALESCE(h.given_name, '-') || '<>' || COALESCE(w.given_name, '-'))
                 FROM families f
                 LEFT JOIN people h ON h.id = f.husband_id
                 LEFT JOIN people w ON w.id = f.wife_id",
                [],
                |row| row.get(0),
            )
            ?;
        let children: String = conn.query_row(
            "SELECT GROUP_CONCAT(p.given_name)
                 FROM family_children fc
                 JOIN people p ON p.id = fc.child_id",
            [],
            |row| row.get(0),
        )?;
        Ok(format!("{spouses}|{children}"))
    }
}

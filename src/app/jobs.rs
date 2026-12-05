//! Background job runner and event application.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, TryRecvError, channel};
use std::thread;
use std::time::{Duration, Instant};

use crate::backup::{self, BackupReport, RestoreReport};
use crate::db;
use crate::db::maintenance::{self as maintenance_store, MaintenanceKind, MaintenanceReport};
use crate::gedcom::{ExportOptions, ImportReport};
use crate::geocode;
use crate::gui::dialogs;
use crate::model::audit::AuditExportFormat;
use crate::model::geocode::{GeocodeReport, GeocodeRequest, GeocodeResult};
use crate::model::print_profile::{PrintProfiles, ReportKind};
use crate::model::report_format::ReportFormat;
use crate::report::audit::{self as audit_report, AuditReport};
use crate::report::group_roster::{self};
use crate::report::research_log::{self};

use super::{
    Job, JobEvent, JobOutcome, MaintenanceResult, RunningJob, StemmaApp, UiStatus, perform_export,
    perform_import,
};

impl StemmaApp {
    /// Streams `source` into the active tree on a worker thread.
    pub fn begin_import(&mut self, source: PathBuf) {
        if self.active_db.is_none() {
            return;
        }
        self.begin(Job::Import { source }, self.active_db.clone());
    }

    /// Imports `source` into a brand-new `target` database on a worker thread;
    /// the resulting tree becomes active.
    pub fn begin_import_new(&mut self, source: PathBuf, target: PathBuf) {
        self.begin(Job::ImportNew { source, target }, None);
    }

    /// Runs a database maintenance operation on a worker thread.
    pub fn begin_maintenance(&mut self, kind: MaintenanceKind, backup_first: bool) {
        if self.active_db.is_none() || self.busy {
            return;
        }
        self.maintenance = true;
        self.begin(
            Job::Maintenance { kind, backup_first },
            self.active_db.clone(),
        );
    }

    /// Whether a maintenance operation is blocking normal editing.
    pub fn is_maintenance(&self) -> bool {
        self.maintenance
    }

    /// Returns the last maintenance result exactly once.
    pub fn take_maintenance_result(&mut self) -> Option<MaintenanceResult> {
        self.maintenance_result.take()
    }

    /// Returns a maintenance failure exactly once for the tools dialog.
    pub fn take_maintenance_error(&mut self) -> Option<String> {
        self.maintenance_error.take()
    }

    /// Starts a cache-first place geocoding batch.
    pub fn begin_geocode(&mut self, requests: Vec<GeocodeRequest>) -> Result<(), String> {
        if self.busy {
            return Err("Another operation is running".to_string());
        }
        if self.active_db.is_none() {
            return Err("No tree is open".to_string());
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.geocode_cancel = Some(cancel.clone());
        self.geocode_progress = Some((0, requests.len()));
        self.geocode_report = None;
        self.begin(Job::Geocode { requests, cancel }, self.active_db.clone());
        Ok(())
    }

    /// Requests cancellation of the running geocoding batch.
    pub fn cancel_geocode(&mut self) {
        if let Some(cancel) = &self.geocode_cancel {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Reports the latest geocoding progress as `(done, total)`.
    pub fn geocode_progress(&self) -> Option<(usize, usize)> {
        self.geocode_progress
    }

    /// Returns a completed geocoding report exactly once.
    pub fn take_geocode_report(&mut self) -> Option<GeocodeReport> {
        self.geocode_report.take()
    }

    /// Removes every cached geocoding result from the active tree.
    pub fn clear_geocode_cache(&mut self) -> Result<usize, String> {
        let conn = self.conn()?;
        let removed = db::geocode_cache::clear(&conn)?;
        drop(conn);
        self.set_status(UiStatus::success_plural(
            "status.geocode_cache_cleared",
            removed as i64,
        ));
        Ok(removed)
    }

    /// Writes coordinates from approved geocoding results.
    pub fn apply_geocode_results(&mut self, results: &[GeocodeResult]) -> Result<usize, String> {
        let mut conn = self.conn_mut()?;
        let tx = db::write_transaction(&mut conn).map_err(|error| error.to_string())?;
        let mut changed = 0;
        for result in results {
            if let Some((latitude, longitude)) = result.coordinates() {
                db::places::set_coordinates(&tx, &result.place_id, latitude, longitude)?;
                changed += 1;
            }
        }
        tx.commit().map_err(|error| error.to_string())?;
        drop(conn);
        self.set_status(UiStatus::success_plural(
            "status.coordinates_updated",
            changed as i64,
        ));
        Ok(changed)
    }

    /// Writes a timestamped backup archive of the active tree and its media.
    pub fn begin_backup(&mut self) {
        if self.active_db.is_none() {
            return;
        }
        self.begin(Job::Backup, self.active_db.clone());
    }

    /// Opens a backup archive in a new tree on a worker thread.
    pub fn begin_restore(&mut self) {
        self.begin(Job::Restore, None);
    }

    /// Writes the active database as GEDCOM to `dest` on a worker thread.
    pub fn begin_export_with_options(&mut self, options: ExportOptions, dest: PathBuf) {
        if self.active_db.is_none() {
            return;
        }
        self.begin(Job::Export { options, dest }, self.active_db.clone());
    }

    pub(super) fn begin(&mut self, job: Job, db_path: Option<PathBuf>) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.status = UiStatus::Running(match job {
            Job::Import { .. } | Job::ImportNew { .. } => RunningJob::Importing,
            Job::Export { .. } => RunningJob::Exporting,
            Job::Backup => RunningJob::ChoosingBackupDestination,
            Job::Restore => RunningJob::ChoosingRestoreSource,
            Job::Maintenance { .. } => RunningJob::RunningMaintenance,
            Job::ResearchLog(_)
            | Job::AuditLog { .. }
            | Job::GroupRoster(_)
            | Job::PhotoTree(_)
            | Job::Scrapbook(_)
            | Job::Pedigree(_)
            | Job::FamilySheet(_)
            | Job::IndividualSummary(_)
            | Job::IndividualList(_)
            | Job::AhnentafelList(_)
            | Job::DescendantList(_)
            | Job::KinshipReport(_)
            | Job::RelationshipReport(_)
            | Job::CalendarReport(_)
            | Job::Timeline(_)
            | Job::AdministrativeList(_)
            | Job::CleanupReport(_)
            | Job::FanChart(_)
            | Job::CombinedChart(_)
            | Job::WallChart(_)
            | Job::Book(_) => RunningJob::ChoosingReportDestination,
            Job::Svg { .. } => RunningJob::ChoosingSvgDestination,
            Job::Website(_) => RunningJob::ChoosingWebsiteDestination,
            Job::ShareBundle { .. } => RunningJob::ChoosingShareBundleDestination,
            Job::Geocode { .. } => RunningJob::Geocoding,
        });
        let (tx, rx) = channel();
        self.rx = Some(rx);
        let print_profiles = self.print_profiles.clone();
        let report_format = self.report_format;
        thread::spawn(move || job.run(db_path, &tx, &print_profiles, report_format));
    }

    /// Applies every job event that arrived since the last frame.
    ///
    /// Returns `true` when at least one event was applied.
    pub fn poll(&mut self) -> bool {
        let Some(rx) = self.rx.take() else {
            return false;
        };
        let mut applied = false;
        loop {
            match rx.try_recv() {
                Ok(event) => {
                    self.apply_event(event);
                    applied = true;
                }
                Err(TryRecvError::Empty) => {
                    self.rx = Some(rx);
                    return applied;
                }
                Err(TryRecvError::Disconnected) => {
                    if self.busy {
                        self.apply_event(JobEvent::Failed(
                            "Background job ended unexpectedly".to_string(),
                        ));
                        applied = true;
                    }
                    return applied;
                }
            }
        }
    }

    /// Applies a single job event to the presentation state.
    pub fn apply_event(&mut self, event: JobEvent) {
        if let JobEvent::GeocodeProgress { done, total } = event {
            self.geocode_progress = Some((done, total));
            return;
        }
        let was_maintenance = self.maintenance;
        let was_geocoding = self.geocode_cancel.is_some();
        self.busy = false;
        self.maintenance = false;
        self.status = match event {
            JobEvent::Imported(report) => self.apply_imported(report),
            JobEvent::TreeReady { report, path } => self.apply_tree_ready(report, path),
            JobEvent::Exported { bytes, path } => {
                UiStatus::Job(JobOutcome::ExportedGedcom { path, bytes })
            }
            JobEvent::BackedUp { path, report } => self.apply_backed_up(path, report),
            JobEvent::Restored { path, report } => self.apply_restored(path, report),
            JobEvent::Maintenance {
                report,
                backup_path,
            } => self.apply_maintenance(report, backup_path),
            JobEvent::ResearchLogExported { path, bytes, tasks } => {
                report_status(ReportKind::ResearchLog, path, bytes, tasks)
            }
            JobEvent::AuditLogExported {
                path: _,
                bytes: _,
                rows,
            } => UiStatus::success_args("status.audit_log_exported", &[("rows", rows.to_string())]),
            JobEvent::GroupRosterExported {
                path,
                bytes,
                members,
            } => report_status(ReportKind::GroupRoster, path, bytes, members),
            JobEvent::PhotoTreeExported {
                path,
                bytes,
                people,
            } => report_status(ReportKind::PhotoTree, path, bytes, people),
            JobEvent::ScrapbookExported {
                path,
                bytes,
                albums,
            } => report_status(ReportKind::Scrapbook, path, bytes, albums),
            JobEvent::PedigreeExported {
                path,
                bytes,
                people,
            } => report_status(ReportKind::PedigreeChart, path, bytes, people),
            JobEvent::FamilySheetExported {
                path,
                bytes,
                children,
            } => report_status(ReportKind::FamilyGroupSheet, path, bytes, children),
            JobEvent::IndividualSummaryExported { path, bytes, facts } => {
                report_status(ReportKind::IndividualSummary, path, bytes, facts)
            }
            JobEvent::IndividualListExported {
                path,
                bytes,
                people,
            } => report_status(ReportKind::IndividualList, path, bytes, people),
            JobEvent::AhnentafelListExported {
                path,
                bytes,
                people,
            } => report_status(ReportKind::AhnentafelList, path, bytes, people),
            JobEvent::DescendantListExported {
                path,
                bytes,
                people,
            } => report_status(ReportKind::DescendantList, path, bytes, people),
            JobEvent::KinshipReportExported {
                path,
                bytes,
                people,
            } => report_status(ReportKind::KinshipReport, path, bytes, people),
            JobEvent::RelationshipReportExported { path, bytes, steps } => {
                report_status(ReportKind::RelationshipReport, path, bytes, steps)
            }
            JobEvent::CalendarReportExported {
                path,
                bytes,
                events,
            } => report_status(ReportKind::CalendarReports, path, bytes, events),
            JobEvent::TimelineExported {
                path,
                bytes,
                entries,
            } => report_status(ReportKind::TimelineReport, path, bytes, entries),
            JobEvent::AdministrativeListExported { path, bytes, rows } => {
                report_status(ReportKind::AdministrativeLists, path, bytes, rows)
            }
            JobEvent::CleanupReportExported { path, bytes, rows } => {
                report_status(ReportKind::CleanupReports, path, bytes, rows)
            }
            JobEvent::FanChartExported {
                path,
                bytes,
                people,
            } => report_status(ReportKind::FanChart, path, bytes, people),
            JobEvent::CombinedChartExported {
                path,
                bytes,
                people,
            } => report_status(ReportKind::HourglassChart, path, bytes, people),
            JobEvent::WallChartExported {
                path,
                bytes,
                people,
            } => report_status(ReportKind::WallChart, path, bytes, people),
            JobEvent::SvgExported { path, bytes } => {
                UiStatus::Job(JobOutcome::SvgExported { path, bytes })
            }
            JobEvent::BookExported {
                path,
                bytes,
                chapters,
            } => report_status(ReportKind::FamilyHistoryBook, path, bytes, chapters),
            JobEvent::WebsiteExported {
                path,
                pages,
                media,
                bytes,
            } => UiStatus::Job(JobOutcome::WebsiteExported {
                path,
                pages,
                media,
                bytes,
            }),
            JobEvent::ShareBundleExported {
                path,
                media,
                total_bytes,
                database_bytes,
            } => UiStatus::Job(JobOutcome::ShareBundleExported {
                path,
                media,
                total_bytes,
                database_bytes,
            }),
            JobEvent::Geocoded(report) => self.apply_geocoded(*report),
            // Already returned above; this arm keeps the match exhaustive.
            JobEvent::GeocodeProgress { .. } => return,
            JobEvent::Cancelled => {
                if was_geocoding {
                    self.geocode_progress = None;
                    self.geocode_cancel = None;
                    self.geocode_report = Some(GeocodeReport {
                        results: Vec::new(),
                        cancelled: true,
                        error: None,
                    });
                }
                UiStatus::Cancelled
            }
            JobEvent::Failed(message) => {
                if was_maintenance {
                    self.maintenance_error = Some(message.clone());
                }
                if was_geocoding {
                    self.geocode_progress = None;
                    self.geocode_cancel = None;
                    self.geocode_report = Some(GeocodeReport {
                        results: Vec::new(),
                        cancelled: false,
                        error: Some(message.clone()),
                    });
                }
                UiStatus::Error(message)
            }
        };
    }

    fn apply_imported(&mut self, report: ImportReport) -> UiStatus {
        self.mark_tree_changed();
        let outcome = import_outcome(&report);
        self.new_import_report = Some(report);
        UiStatus::Job(outcome)
    }

    fn apply_tree_ready(&mut self, report: ImportReport, path: PathBuf) -> UiStatus {
        self.activate_tree(path);
        self.mark_tree_changed();
        let outcome = import_outcome(&report);
        self.new_import_report = Some(report);
        UiStatus::Job(outcome)
    }

    fn apply_backed_up(&mut self, path: PathBuf, report: BackupReport) -> UiStatus {
        UiStatus::Job(JobOutcome::BackedUp {
            path,
            media_included: report.media_included,
            media_missing: report.media_missing.len(),
        })
    }

    fn apply_restored(&mut self, path: PathBuf, report: RestoreReport) -> UiStatus {
        self.activate_tree(path.clone());
        self.mark_tree_changed();
        self.restored_path = Some(path.clone());
        UiStatus::Job(JobOutcome::Restored {
            path,
            media_missing: report.media_missing,
        })
    }

    fn apply_maintenance(
        &mut self,
        report: MaintenanceReport,
        backup_path: Option<PathBuf>,
    ) -> UiStatus {
        let outcome = JobOutcome::Maintenance {
            kind: report.kind,
            healthy: report.healthy,
            issues: report.issues.len(),
            foreign_keys: report.foreign_key_violations,
            indexes_rebuilt: report.indexes_rebuilt,
            size_before: report.size_before,
            size_after: report.size_after,
        };
        self.maintenance_result = Some(MaintenanceResult {
            report,
            backup_path,
        });
        self.maintenance_error = None;
        UiStatus::Job(outcome)
    }

    fn apply_geocoded(&mut self, report: GeocodeReport) -> UiStatus {
        let found = report.found_count();
        let error = report.error.clone();
        let cancelled = report.cancelled;
        self.geocode_progress = None;
        self.geocode_cancel = None;
        self.geocode_report = Some(report);
        if let Some(error) = error {
            UiStatus::Error(error)
        } else if cancelled {
            UiStatus::Cancelled
        } else {
            UiStatus::Job(JobOutcome::Geocoded { found })
        }
    }

    /// Returns the path of a tree restored since the last UI pass.
    pub fn take_restored_path(&mut self) -> Option<PathBuf> {
        self.restored_path.take()
    }

    /// Returns the latest import's report exactly once so the UI can open
    /// the report window when it carries warnings.
    pub fn take_new_import_report(&mut self) -> Option<ImportReport> {
        self.new_import_report.take()
    }
}

/// Typed status-bar outcome for a finished import.
fn import_outcome(report: &ImportReport) -> JobOutcome {
    JobOutcome::Imported {
        people: report.people,
        families: report.families,
        events: report.events,
        citations: report.citations,
        participants: report.participants,
        warnings: report.warnings.len(),
    }
}

fn report_status(kind: ReportKind, path: PathBuf, bytes: usize, count: usize) -> UiStatus {
    UiStatus::Job(JobOutcome::ReportExported {
        kind,
        path,
        bytes,
        count,
    })
}

impl Job {
    fn run(
        self,
        db_path: Option<PathBuf>,
        tx: &Sender<JobEvent>,
        print_profiles: &PrintProfiles,
        report_format: ReportFormat,
    ) {
        crate::report::print::set_profiles(print_profiles.clone());
        let language = crate::i18n::current_language();
        let event =
            crate::i18n::with_language(&language, || self.run_with(db_path, tx, report_format));
        let _ = tx.send(event);
    }

    fn run_with(
        self,
        db_path: Option<PathBuf>,
        tx: &Sender<JobEvent>,
        report_format: ReportFormat,
    ) -> JobEvent {
        match self {
            Job::Import { source } => {
                let Some(db_path) = db_path else {
                    return JobEvent::Failed("No tree is open".to_string());
                };
                match perform_import(&db_path, &source) {
                    Ok(report) => JobEvent::Imported(report),
                    Err(message) => JobEvent::Failed(message),
                }
            }
            Job::ImportNew { source, target } => match perform_import(&target, &source) {
                Ok(report) => JobEvent::TreeReady {
                    report,
                    path: target,
                },
                Err(message) => JobEvent::Failed(message),
            },
            Job::Export { options, dest } => {
                let Some(db_path) = db_path else {
                    return JobEvent::Failed("No tree is open".to_string());
                };
                match perform_export(&db_path, &dest, &options) {
                    Ok(bytes) => JobEvent::Exported { bytes, path: dest },
                    Err(message) => JobEvent::Failed(message),
                }
            }
            Job::Backup => {
                let Some(db_path) = db_path else {
                    return JobEvent::Failed("No tree is open".to_string());
                };
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                let default_name = backup::backup_file_name(&db_path, &timestamp);
                let directory = db_path.parent();
                match dialogs::prompt_backup_path(&default_name, directory) {
                    None => JobEvent::Cancelled,
                    Some(dest) => match backup::backup_tree(&db_path, &dest) {
                        Ok(report) => JobEvent::BackedUp { path: dest, report },
                        Err(message) => JobEvent::Failed(message),
                    },
                }
            }
            Job::Restore => {
                let Some(archive) = dialogs::pick_backup_restore_path() else {
                    return JobEvent::Cancelled;
                };
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                let default_name = backup::restore_file_name(&archive, &timestamp);
                let directory = archive.parent();
                match dialogs::prompt_restore_target(&default_name, directory) {
                    None => JobEvent::Cancelled,
                    Some(dest) => match backup::restore_backup(&archive, &dest) {
                        Ok(report) => JobEvent::Restored { path: dest, report },
                        Err(message) => JobEvent::Failed(message),
                    },
                }
            }
            Job::ResearchLog(report) => {
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                let default_name = research_log::file_name(&report.tree_name, &timestamp);
                let directory = db_path.as_deref().and_then(Path::parent);
                match dialogs::prompt_report_path(&default_name, directory, report_format) {
                    None => JobEvent::Cancelled,
                    Some(dest) => match research_log::write_html(&dest, &report) {
                        Ok(bytes) => JobEvent::ResearchLogExported {
                            path: dest,
                            bytes,
                            tasks: report.tasks.len(),
                        },
                        Err(message) => JobEvent::Failed(message),
                    },
                }
            }
            Job::AuditLog {
                filter,
                tree_name,
                format,
            } => {
                let Some(db_path) = db_path else {
                    return JobEvent::Failed("No tree is open".to_string());
                };
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                let default_name = audit_report::file_name(&tree_name, &timestamp);
                let directory = db_path.parent();
                let path = match format {
                    AuditExportFormat::Csv => dialogs::prompt_csv_path(&default_name, directory),
                    AuditExportFormat::Html | AuditExportFormat::Pdf => {
                        let report_format = if format == AuditExportFormat::Pdf {
                            ReportFormat::Pdf
                        } else {
                            ReportFormat::Html
                        };
                        dialogs::prompt_report_path(&default_name, directory, report_format)
                    }
                };
                let Some(dest) = path else {
                    return JobEvent::Cancelled;
                };
                let conn = match db::open_connection(&db_path) {
                    Ok(conn) => conn,
                    Err(error) => return JobEvent::Failed(error.to_string()),
                };
                let rows = match db::audit::list(&conn, &filter, None) {
                    Ok(rows) => rows,
                    Err(error) => return JobEvent::Failed(error.to_string()),
                };
                let report = AuditReport {
                    tree_name,
                    generated_at: backup::timestamp_text()
                        .unwrap_or_else(|_| "unknown".to_string()),
                    filter,
                    rows,
                };
                let result = match format {
                    AuditExportFormat::Csv => audit_report::write_csv(&dest, &report),
                    AuditExportFormat::Html | AuditExportFormat::Pdf => {
                        let html = audit_report::render_html(&report);
                        crate::report::output::write(&dest, &html)
                    }
                };
                match result {
                    Ok(bytes) => JobEvent::AuditLogExported {
                        path: dest,
                        bytes,
                        rows: report.rows.len(),
                    },
                    Err(message) => JobEvent::Failed(message),
                }
            }
            Job::GroupRoster(report) => {
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                let default_name = group_roster::file_name(&report.group_name, &timestamp);
                let directory = db_path.as_deref().and_then(Path::parent);
                match dialogs::prompt_report_path(&default_name, directory, report_format) {
                    None => JobEvent::Cancelled,
                    Some(dest) => match group_roster::write_html(&dest, &report) {
                        Ok(bytes) => JobEvent::GroupRosterExported {
                            path: dest,
                            bytes,
                            members: report.members.len(),
                        },
                        Err(message) => JobEvent::Failed(message),
                    },
                }
            }
            Job::Geocode { requests, cancel } => {
                let Some(db_path) = db_path else {
                    return JobEvent::Failed("No tree is open".to_string());
                };
                let conn = match db::open_connection(&db_path) {
                    Ok(conn) => conn,
                    Err(error) => return JobEvent::Failed(error.to_string()),
                };
                let agent = geocode::agent();
                let mut last_request: Option<Instant> = None;
                let report = geocode::run_batch(
                    &conn,
                    &requests,
                    &cancel,
                    |query| {
                        if let Some(last) = last_request {
                            let elapsed = last.elapsed();
                            if elapsed < Duration::from_secs(1) {
                                thread::sleep(Duration::from_secs(1) - elapsed);
                            }
                        }
                        let result = geocode::lookup(&agent, query);
                        last_request = Some(Instant::now());
                        result
                    },
                    |done, total| {
                        let _ = tx.send(JobEvent::GeocodeProgress { done, total });
                    },
                );
                JobEvent::Geocoded(Box::new(report))
            }
            Job::PhotoTree(report) => {
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                let default_name =
                    crate::report::photo_tree::file_name(&report.root_name, &timestamp);
                let directory = db_path.as_deref().and_then(Path::parent);
                match dialogs::prompt_report_path(&default_name, directory, report_format) {
                    None => JobEvent::Cancelled,
                    Some(dest) => match crate::report::photo_tree::write_html(&dest, &report) {
                        Ok(bytes) => JobEvent::PhotoTreeExported {
                            path: dest,
                            bytes,
                            people: report.people.len(),
                        },
                        Err(message) => JobEvent::Failed(message),
                    },
                }
            }
            Job::Scrapbook(report) => {
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                let default_name =
                    crate::report::scrapbook::file_name(&report.tree_name, &timestamp);
                let directory = db_path.as_deref().and_then(Path::parent);
                match dialogs::prompt_report_path(&default_name, directory, report_format) {
                    None => JobEvent::Cancelled,
                    Some(dest) => match crate::report::scrapbook::write_html(&dest, &report) {
                        Ok(bytes) => JobEvent::ScrapbookExported {
                            path: dest,
                            bytes,
                            albums: report.albums.len(),
                        },
                        Err(message) => JobEvent::Failed(message),
                    },
                }
            }
            Job::Pedigree(report) => {
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                let default_name =
                    crate::report::pedigree::file_name(&report.root_name, &timestamp);
                let directory = db_path.as_deref().and_then(Path::parent);
                match dialogs::prompt_report_path(&default_name, directory, report_format) {
                    None => JobEvent::Cancelled,
                    Some(dest) => match crate::report::pedigree::write_html(&dest, &report) {
                        Ok(bytes) => JobEvent::PedigreeExported {
                            path: dest,
                            bytes,
                            people: report.people.len(),
                        },
                        Err(message) => JobEvent::Failed(message),
                    },
                }
            }
            Job::FamilySheet(report) => {
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                let default_name =
                    crate::report::family_group::file_name(&report.family_label, &timestamp);
                let directory = db_path.as_deref().and_then(Path::parent);
                match dialogs::prompt_report_path(&default_name, directory, report_format) {
                    None => JobEvent::Cancelled,
                    Some(dest) => match crate::report::family_group::write_html(&dest, &report) {
                        Ok(bytes) => JobEvent::FamilySheetExported {
                            path: dest,
                            bytes,
                            children: report.children.len(),
                        },
                        Err(message) => JobEvent::Failed(message),
                    },
                }
            }
            Job::IndividualSummary(report) => {
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                let default_name =
                    crate::report::individual_summary::file_name(&report.name, &timestamp);
                let directory = db_path.as_deref().and_then(Path::parent);
                match dialogs::prompt_report_path(&default_name, directory, report_format) {
                    None => JobEvent::Cancelled,
                    Some(dest) => {
                        match crate::report::individual_summary::write_html(&dest, &report) {
                            Ok(bytes) => JobEvent::IndividualSummaryExported {
                                path: dest,
                                bytes,
                                facts: report.facts.len(),
                            },
                            Err(message) => JobEvent::Failed(message),
                        }
                    }
                }
            }
            Job::AhnentafelList(report) => {
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                let default_name =
                    crate::report::ahnentafel_list::file_name(&report.root_name, &timestamp);
                let directory = db_path.as_deref().and_then(Path::parent);
                match dialogs::prompt_report_path(&default_name, directory, report_format) {
                    None => JobEvent::Cancelled,
                    Some(dest) => {
                        match crate::report::ahnentafel_list::write_html(&dest, &report) {
                            Ok(bytes) => JobEvent::AhnentafelListExported {
                                path: dest,
                                bytes,
                                people: report.entries.len(),
                            },
                            Err(message) => JobEvent::Failed(message),
                        }
                    }
                }
            }
            Job::DescendantList(report) => {
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                let default_name =
                    crate::report::descendant_list::file_name(&report.root_name, &timestamp);
                let directory = db_path.as_deref().and_then(Path::parent);
                match dialogs::prompt_report_path(&default_name, directory, report_format) {
                    None => JobEvent::Cancelled,
                    Some(dest) => {
                        match crate::report::descendant_list::write_html(&dest, &report) {
                            Ok(bytes) => JobEvent::DescendantListExported {
                                path: dest,
                                bytes,
                                people: report.entries.len(),
                            },
                            Err(message) => JobEvent::Failed(message),
                        }
                    }
                }
            }
            Job::IndividualList(report) => {
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                let default_name = crate::report::individual_list::file_name(&timestamp);
                let directory = db_path.as_deref().and_then(Path::parent);
                match dialogs::prompt_report_path(&default_name, directory, report_format) {
                    None => JobEvent::Cancelled,
                    Some(dest) => {
                        match crate::report::individual_list::write_html(&dest, &report) {
                            Ok(bytes) => JobEvent::IndividualListExported {
                                path: dest,
                                bytes,
                                people: report.rows.len(),
                            },
                            Err(message) => JobEvent::Failed(message),
                        }
                    }
                }
            }
            Job::KinshipReport(report) => {
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                let default_name =
                    crate::report::kinship::file_name(&report.subject_name, &timestamp);
                let directory = db_path.as_deref().and_then(Path::parent);
                match dialogs::prompt_report_path(&default_name, directory, report_format) {
                    None => JobEvent::Cancelled,
                    Some(dest) => match crate::report::kinship::write_html(&dest, &report) {
                        Ok(bytes) => JobEvent::KinshipReportExported {
                            path: dest,
                            bytes,
                            people: report.rows.len(),
                        },
                        Err(message) => JobEvent::Failed(message),
                    },
                }
            }
            Job::RelationshipReport(report) => {
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                let default_name = crate::report::relationship::file_name(
                    &report.from_name,
                    &report.to_name,
                    &timestamp,
                );
                let directory = db_path.as_deref().and_then(Path::parent);
                match dialogs::prompt_report_path(&default_name, directory, report_format) {
                    None => JobEvent::Cancelled,
                    Some(dest) => match crate::report::relationship::write_html(&dest, &report) {
                        Ok(bytes) => JobEvent::RelationshipReportExported {
                            path: dest,
                            bytes,
                            steps: report.hops.len(),
                        },
                        Err(message) => JobEvent::Failed(message),
                    },
                }
            }
            Job::CalendarReport(report) => {
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                let default_name =
                    crate::report::calendar::file_name(report.mode, report.year, &timestamp);
                let directory = db_path.as_deref().and_then(Path::parent);
                match dialogs::prompt_report_path(&default_name, directory, report_format) {
                    None => JobEvent::Cancelled,
                    Some(dest) => match crate::report::calendar::write_html(&dest, &report) {
                        Ok(bytes) => {
                            let events = match report.mode {
                                crate::report::calendar::CalendarMode::Year => report.events.len(),
                                _ => report.entries.len(),
                            };
                            JobEvent::CalendarReportExported {
                                path: dest,
                                bytes,
                                events,
                            }
                        }
                        Err(message) => JobEvent::Failed(message),
                    },
                }
            }
            Job::Timeline(report) => {
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                let default_name =
                    crate::report::timeline::file_name(&report.subject_name, &timestamp);
                let directory = db_path.as_deref().and_then(Path::parent);
                match dialogs::prompt_report_path(&default_name, directory, report_format) {
                    None => JobEvent::Cancelled,
                    Some(dest) => match crate::report::timeline::write_html(&dest, &report) {
                        Ok(bytes) => JobEvent::TimelineExported {
                            path: dest,
                            bytes,
                            entries: report.entries.len(),
                        },
                        Err(message) => JobEvent::Failed(message),
                    },
                }
            }
            Job::AdministrativeList(report) => {
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                let default_name = report.file_name(&timestamp);
                let directory = db_path.as_deref().and_then(Path::parent);
                match dialogs::prompt_report_path(&default_name, directory, report_format) {
                    None => JobEvent::Cancelled,
                    Some(dest) => match report.write_html(&dest) {
                        Ok(bytes) => JobEvent::AdministrativeListExported {
                            path: dest,
                            bytes,
                            rows: report.row_count(),
                        },
                        Err(message) => JobEvent::Failed(message),
                    },
                }
            }
            Job::CleanupReport(report) => {
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                let default_name = report.file_name(&timestamp);
                let directory = db_path.as_deref().and_then(Path::parent);
                match dialogs::prompt_report_path(&default_name, directory, report_format) {
                    None => JobEvent::Cancelled,
                    Some(dest) => match report.write_html(&dest) {
                        Ok(bytes) => JobEvent::CleanupReportExported {
                            path: dest,
                            bytes,
                            rows: report.row_count(),
                        },
                        Err(message) => JobEvent::Failed(message),
                    },
                }
            }
            Job::FanChart(report) => {
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                let default_name =
                    crate::report::fan_chart::file_name(&report.root_name, &timestamp);
                let directory = db_path.as_deref().and_then(Path::parent);
                match dialogs::prompt_report_path(&default_name, directory, report_format) {
                    None => JobEvent::Cancelled,
                    Some(dest) => match crate::report::fan_chart::write_html(&dest, &report) {
                        Ok(bytes) => JobEvent::FanChartExported {
                            path: dest,
                            bytes,
                            people: report.people.len(),
                        },
                        Err(message) => JobEvent::Failed(message),
                    },
                }
            }
            Job::CombinedChart(report) => {
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                let default_name =
                    crate::report::hourglass::file_name(report.mode, &report.root_name, &timestamp);
                let directory = db_path.as_deref().and_then(Path::parent);
                match dialogs::prompt_report_path(&default_name, directory, report_format) {
                    None => JobEvent::Cancelled,
                    Some(dest) => match crate::report::hourglass::write_html(&dest, &report) {
                        Ok(bytes) => JobEvent::CombinedChartExported {
                            path: dest,
                            bytes,
                            people: report.people.len(),
                        },
                        Err(message) => JobEvent::Failed(message),
                    },
                }
            }
            Job::WallChart(report) => {
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                let default_name = crate::report::wall_chart::file_name(
                    report.mode,
                    &report.root_name,
                    &timestamp,
                );
                let directory = db_path.as_deref().and_then(Path::parent);
                match dialogs::prompt_report_path(&default_name, directory, report_format) {
                    None => JobEvent::Cancelled,
                    Some(dest) => match crate::report::wall_chart::write_html(&dest, &report) {
                        Ok(bytes) => JobEvent::WallChartExported {
                            path: dest,
                            bytes,
                            people: report.people.len(),
                        },
                        Err(message) => JobEvent::Failed(message),
                    },
                }
            }
            Job::ShareBundle {
                name,
                include_audit,
            } => {
                let Some(db_path) = db_path else {
                    return JobEvent::Failed("No tree is open".to_string());
                };
                let Some(parent) = dialogs::pick_folder() else {
                    return JobEvent::Cancelled;
                };
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                match backup::share_folder(&db_path, &parent, &name, &timestamp, include_audit) {
                    Ok(report) => {
                        let _ = open::that_detached(&report.path);
                        JobEvent::ShareBundleExported {
                            path: report.path,
                            media: report.media_included,
                            total_bytes: report.total_bytes,
                            database_bytes: report.database_bytes,
                        }
                    }
                    Err(message) => JobEvent::Failed(message),
                }
            }
            Job::Website(report) => {
                let Some(folder) = dialogs::pick_folder() else {
                    return JobEvent::Cancelled;
                };
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                let directory = folder.join(format!("family-website-{timestamp}"));
                match crate::report::website::write_site(&directory, &report) {
                    Ok(stats) => {
                        let _ = open::that_detached(directory.join("index.html"));
                        JobEvent::WebsiteExported {
                            path: directory,
                            pages: stats.pages,
                            media: stats.media,
                            bytes: stats.bytes,
                        }
                    }
                    Err(message) => JobEvent::Failed(message),
                }
            }
            Job::Book(report) => {
                let timestamp = match backup::timestamp_suffix() {
                    Ok(timestamp) => timestamp,
                    Err(message) => return JobEvent::Failed(message),
                };
                let default_name = crate::report::book::file_name(&report.title, &timestamp);
                let directory = db_path.as_deref().and_then(Path::parent);
                match dialogs::prompt_report_path(&default_name, directory, report_format) {
                    None => JobEvent::Cancelled,
                    Some(dest) => match crate::report::book::write_html(&dest, &report) {
                        Ok(bytes) => JobEvent::BookExported {
                            path: dest,
                            bytes,
                            chapters: report.chapters.len(),
                        },
                        Err(message) => JobEvent::Failed(message),
                    },
                }
            }
            Job::Svg { default_name, svg } => {
                let directory = db_path.as_deref().and_then(Path::parent);
                match dialogs::prompt_svg_path(&default_name, directory) {
                    None => JobEvent::Cancelled,
                    Some(dest) => match std::fs::write(&dest, svg.as_bytes()) {
                        Ok(()) => JobEvent::SvgExported {
                            path: dest,
                            bytes: svg.len(),
                        },
                        Err(error) => JobEvent::Failed(error.to_string()),
                    },
                }
            }
            Job::Maintenance { kind, backup_first } => {
                let Some(db_path) = db_path else {
                    return JobEvent::Failed("No tree is open".to_string());
                };
                let mut backup_path = None;
                if backup_first {
                    let timestamp = match backup::timestamp_suffix() {
                        Ok(timestamp) => timestamp,
                        Err(message) => return JobEvent::Failed(message),
                    };
                    let default_name = backup::backup_file_name(&db_path, &timestamp);
                    let Some(dest) = dialogs::prompt_backup_path(&default_name, db_path.parent())
                    else {
                        return JobEvent::Cancelled;
                    };
                    if let Err(message) = backup::backup_tree(&db_path, &dest) {
                        return JobEvent::Failed(message);
                    }
                    backup_path = Some(dest);
                }
                match maintenance_store::run(&db_path, kind) {
                    Ok(report) => JobEvent::Maintenance {
                        report,
                        backup_path,
                    },
                    Err(message) => JobEvent::Failed(message),
                }
            }
        }
    }
}

//! Background job runner and event application.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, TryRecvError};

use crate::backup::{BackupReport, RestoreReport};
use crate::db;
use crate::db::maintenance::{MaintenanceKind, MaintenanceReport};
use crate::db::semantic::{SemanticCategory, SemanticRepairResult, SemanticReport};
use crate::gedcom::{ExportOptions, ImportReport};
use crate::model::geocode::{GeocodeReport, GeocodeRequest, GeocodeResult};
use crate::model::print_profile::{PrintProfiles, ReportKind};
use crate::model::report_format::ReportFormat;

use super::job_steps;
use super::{Job, JobEvent, JobOutcome, MaintenanceResult, StemmaApp, UiStatus};
use crate::error::AppError;

impl StemmaApp {
    /// Streams `source` into the active tree on a worker thread.
    pub(crate) fn begin_import(&mut self, source: PathBuf) {
        if self.tree.active_db.is_none() || self.jobs.busy {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.jobs.import_cancel = Some(cancel.clone());
        self.jobs.import_progress = None;
        self.jobs
            .begin(Job::Import { source, cancel }, self.tree.active_db.clone());
    }

    /// Imports `source` into a brand-new `target` database on a worker thread;
    /// the resulting tree becomes active.
    pub(crate) fn begin_import_new(&mut self, source: PathBuf, target: PathBuf) {
        if self.jobs.busy {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.jobs.import_cancel = Some(cancel.clone());
        self.jobs.import_progress = None;
        self.jobs.begin(
            Job::ImportNew {
                source,
                target,
                cancel,
            },
            None,
        );
    }

    /// Runs a database maintenance operation on a worker thread.
    pub(crate) fn begin_maintenance(&mut self, kind: MaintenanceKind, backup_first: bool) {
        if self.tree.active_db.is_none() || self.jobs.busy {
            return;
        }
        self.jobs.maintenance = true;
        self.jobs.begin(
            Job::Maintenance { kind, backup_first },
            self.tree.active_db.clone(),
        );
    }

    /// Whether a maintenance operation is blocking normal editing.
    pub(crate) fn is_maintenance(&self) -> bool {
        self.jobs.maintenance
    }

    /// Returns the last maintenance result exactly once.
    pub(crate) fn take_maintenance_result(&mut self) -> Option<MaintenanceResult> {
        self.jobs.maintenance_result.take()
    }

    /// Returns a maintenance failure exactly once for the tools dialog.
    pub(crate) fn take_maintenance_error(&mut self) -> Option<String> {
        self.jobs.maintenance_error.take()
    }

    /// Starts a read-only semantic database scan on a worker thread.
    pub(crate) fn begin_semantic_check(&mut self) {
        if self.tree.active_db.is_none() || self.jobs.busy {
            return;
        }
        self.jobs.semantic_report = None;
        self.jobs.semantic_repair = None;
        self.jobs.semantic_error = None;
        self.jobs
            .begin(Job::SemanticCheck, self.tree.active_db.clone());
    }

    /// Applies selected semantic repairs after creating a mandatory backup.
    pub(crate) fn begin_semantic_repair(&mut self, selection: Vec<SemanticCategory>) {
        if self.tree.active_db.is_none() || self.jobs.busy {
            return;
        }
        self.jobs.semantic_repair = None;
        self.jobs.semantic_error = None;
        self.jobs.begin(
            Job::SemanticRepair {
                selection,
                backup_first: true,
            },
            self.tree.active_db.clone(),
        );
    }

    /// Returns the latest semantic scan exactly once.
    pub(crate) fn take_semantic_report(&mut self) -> Option<SemanticReport> {
        self.jobs.semantic_report.take()
    }

    /// Returns the latest semantic repair result and its backup path once.
    pub(crate) fn take_semantic_repair(
        &mut self,
    ) -> Option<(SemanticRepairResult, Option<PathBuf>)> {
        self.jobs.semantic_repair.take()
    }

    /// Returns a semantic job failure exactly once.
    pub(crate) fn take_semantic_error(&mut self) -> Option<String> {
        self.jobs.semantic_error.take()
    }

    /// Starts a cache-first place geocoding batch.
    pub(crate) fn begin_geocode(&mut self, requests: Vec<GeocodeRequest>) -> Result<(), AppError> {
        if self.jobs.busy {
            return Err(AppError::JobBusy);
        }
        if self.tree.active_db.is_none() {
            return Err(AppError::NoTree);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.jobs.geocode_cancel = Some(cancel.clone());
        self.jobs.geocode_progress = Some((0, requests.len()));
        self.jobs.geocode_report = None;
        self.jobs.begin(
            Job::Geocode { requests, cancel },
            self.tree.active_db.clone(),
        );
        Ok(())
    }

    /// Requests cancellation of the running geocoding batch.
    pub(crate) fn cancel_geocode(&mut self) {
        if let Some(cancel) = &self.jobs.geocode_cancel {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Reports the latest geocoding progress as `(done, total)`.
    pub(crate) fn geocode_progress(&self) -> Option<(usize, usize)> {
        self.jobs.geocode_progress
    }

    /// Returns a completed geocoding report exactly once.
    pub(crate) fn take_geocode_report(&mut self) -> Option<GeocodeReport> {
        self.jobs.geocode_report.take()
    }

    /// Removes every cached geocoding result from the active tree.
    pub(crate) fn clear_geocode_cache(&mut self) -> Result<usize, AppError> {
        let conn = self.tree.conn()?;
        let removed = db::geocode_cache::clear(&conn)?;
        drop(conn);
        self.set_status(UiStatus::success_plural(
            "status.geocode_cache_cleared",
            removed as i64,
        ));
        Ok(removed)
    }

    /// Writes coordinates from approved geocoding results.
    pub(crate) fn apply_geocode_results(
        &mut self,
        results: &[GeocodeResult],
    ) -> Result<usize, AppError> {
        let mut conn = self.tree.conn_mut()?;
        let tx = db::write_transaction(&mut conn)?;
        let mut changed = 0;
        for result in results {
            if let Some((latitude, longitude)) = result.coordinates() {
                db::places::set_coordinates(&tx, &result.place_id, latitude, longitude)?;
                changed += 1;
            }
        }
        tx.commit()?;
        drop(conn);
        self.set_status(UiStatus::success_plural(
            "status.coordinates_updated",
            changed as i64,
        ));
        Ok(changed)
    }

    /// Writes a timestamped backup archive of the active tree and its media.
    pub(crate) fn begin_backup(&mut self) {
        if self.tree.active_db.is_none() {
            return;
        }
        self.jobs.begin(Job::Backup, self.tree.active_db.clone());
    }

    /// Opens a backup archive in a new tree on a worker thread.
    pub(crate) fn begin_restore(&mut self) {
        self.jobs.begin(Job::Restore, None);
    }

    /// Writes the active database as GEDCOM to `dest` on a worker thread.
    pub(crate) fn begin_export_with_options(&mut self, options: ExportOptions, dest: PathBuf) {
        if self.tree.active_db.is_none() || self.jobs.busy {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.jobs.export_cancel = Some(cancel.clone());
        self.jobs.export_progress = None;
        self.jobs.begin(
            Job::Export {
                options,
                dest,
                cancel,
            },
            self.tree.active_db.clone(),
        );
    }

    /// Requests cancellation of the running GEDCOM import.
    pub(crate) fn cancel_import(&mut self) {
        if let Some(cancel) = &self.jobs.import_cancel {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Requests cancellation of the running GEDCOM export.
    pub(crate) fn cancel_export(&mut self) {
        if let Some(cancel) = &self.jobs.export_cancel {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Records processed by the running import.
    pub(crate) fn import_progress(&self) -> Option<usize> {
        self.jobs.import_progress
    }

    /// Visible people processed by the running export.
    pub(crate) fn export_progress(&self) -> Option<(usize, usize)> {
        self.jobs.export_progress
    }

    /// Applies every job event that arrived since the last frame.
    ///
    /// Returns `true` when at least one event was applied.
    pub(crate) fn poll(&mut self) -> bool {
        let Some(rx) = self.jobs.rx.take() else {
            return false;
        };
        let mut applied = false;
        loop {
            match rx.try_recv() {
                Ok(JobEvent::ImportProgress { records }) => {
                    self.jobs.import_progress = Some(records);
                    applied = true;
                }
                Ok(JobEvent::ExportProgress { done, total }) => {
                    self.jobs.export_progress = Some((done, total));
                    applied = true;
                }
                Ok(event) => {
                    self.apply_event(event);
                    applied = true;
                }
                Err(TryRecvError::Empty) => {
                    self.jobs.rx = Some(rx);
                    return applied;
                }
                Err(TryRecvError::Disconnected) => {
                    if self.jobs.busy {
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
    pub(crate) fn apply_event(&mut self, event: JobEvent) {
        match event {
            JobEvent::GeocodeProgress { done, total } => {
                self.jobs.geocode_progress = Some((done, total));
                return;
            }
            JobEvent::ImportProgress { records } => {
                self.jobs.import_progress = Some(records);
                return;
            }
            JobEvent::ExportProgress { done, total } => {
                self.jobs.export_progress = Some((done, total));
                return;
            }
            _ => {}
        }
        let was_maintenance = self.jobs.maintenance;
        let was_geocoding = self.jobs.geocode_cancel.is_some();
        let was_semantic = self.jobs.semantic;
        self.jobs.import_progress = None;
        self.jobs.export_progress = None;
        self.jobs.import_cancel = None;
        self.jobs.export_cancel = None;
        self.jobs.busy = false;
        self.jobs.maintenance = false;
        self.jobs.semantic = false;
        self.jobs.status = match event {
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
            JobEvent::SemanticChecked(report) => {
                let total = report.total;
                let repairable = report.repairable;
                self.jobs.semantic_report = Some(*report);
                self.jobs.semantic_error = None;
                UiStatus::success_args(
                    "status.semantic_checked",
                    &[
                        ("issues", total.to_string()),
                        ("repairable", repairable.to_string()),
                    ],
                )
            }
            JobEvent::SemanticRepaired {
                result,
                backup_path,
            } => {
                let fixed = result.fixed;
                let skipped = result.skipped;
                let remaining = result.report_after.total;
                self.jobs.semantic_repair = Some((*result, backup_path));
                self.jobs.semantic_error = None;
                self.tree.mark_tree_changed();
                UiStatus::success_args(
                    "status.semantic_repaired",
                    &[
                        ("fixed", fixed.to_string()),
                        ("skipped", skipped.to_string()),
                        ("remaining", remaining.to_string()),
                    ],
                )
            }
            JobEvent::ReportExported {
                kind,
                path,
                bytes,
                count,
            } => report_status(kind, path, bytes, count),
            JobEvent::AuditLogExported { rows } => {
                UiStatus::success_args("status.audit_log_exported", &[("rows", rows.to_string())])
            }
            JobEvent::SvgExported { path, bytes } => {
                UiStatus::Job(JobOutcome::SvgExported { path, bytes })
            }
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
                    self.jobs.geocode_progress = None;
                    self.jobs.geocode_cancel = None;
                    self.jobs.geocode_report = Some(GeocodeReport {
                        results: Vec::new(),
                        cancelled: true,
                        error: None,
                    });
                }
                UiStatus::Cancelled
            }
            JobEvent::Failed(message) => {
                if was_maintenance && !was_semantic {
                    self.jobs.maintenance_error = Some(message.clone());
                }
                if was_semantic {
                    self.jobs.semantic_error = Some(message.clone());
                }
                if was_geocoding {
                    self.jobs.geocode_progress = None;
                    self.jobs.geocode_cancel = None;
                    self.jobs.geocode_report = Some(GeocodeReport {
                        results: Vec::new(),
                        cancelled: false,
                        error: Some(message.clone()),
                    });
                }
                UiStatus::Error(message)
            }
            JobEvent::ImportProgress { .. } | JobEvent::ExportProgress { .. } => UiStatus::Idle,
        };
    }

    fn apply_imported(&mut self, report: ImportReport) -> UiStatus {
        self.tree.mark_tree_changed();
        let outcome = import_outcome(&report);
        self.tree.new_import_report = Some(report);
        UiStatus::Job(outcome)
    }

    fn apply_tree_ready(&mut self, report: ImportReport, path: PathBuf) -> UiStatus {
        self.activate_tree(path.clone());
        self.tree.mark_tree_changed();
        self.tree.pending_recent_path = Some(path);
        let outcome = import_outcome(&report);
        self.tree.new_import_report = Some(report);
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
        self.tree.mark_tree_changed();
        self.tree.pending_recent_path = Some(path.clone());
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
        self.jobs.maintenance_result = Some(MaintenanceResult {
            report,
            backup_path,
        });
        self.jobs.maintenance_error = None;
        UiStatus::Job(outcome)
    }

    fn apply_geocoded(&mut self, report: GeocodeReport) -> UiStatus {
        let found = report.found_count();
        let error = report.error.clone();
        let cancelled = report.cancelled;
        self.jobs.geocode_progress = None;
        self.jobs.geocode_cancel = None;
        self.jobs.geocode_report = Some(report);
        if let Some(error) = error {
            UiStatus::Error(error)
        } else if cancelled {
            UiStatus::Cancelled
        } else {
            UiStatus::Job(JobOutcome::Geocoded { found })
        }
    }

    /// Returns the path of a newly activated tree since the last UI pass.
    pub(crate) fn take_pending_recent_path(&mut self) -> Option<PathBuf> {
        self.tree.pending_recent_path.take()
    }

    /// Returns the latest import's report exactly once so the UI can open
    /// the report window when it carries warnings.
    pub(crate) fn take_new_import_report(&mut self) -> Option<ImportReport> {
        self.tree.new_import_report.take()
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
    pub(super) fn run(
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
            Job::Import { source, cancel } => job_steps::run_import(db_path, source, cancel, tx),
            Job::ImportNew {
                source,
                target,
                cancel,
            } => job_steps::run_import_new(source, target, cancel, tx),
            Job::Export {
                options,
                dest,
                cancel,
            } => job_steps::run_export(db_path, options, dest, cancel, tx),
            Job::Backup => job_steps::run_backup(db_path),
            Job::Restore => job_steps::run_restore(),
            Job::Report { payload } => job_steps::run_report(payload, db_path, report_format),
            Job::AuditLog {
                filter,
                tree_name,
                format,
            } => job_steps::run_audit_log(db_path, filter, tree_name, format),
            Job::Geocode { requests, cancel } => {
                job_steps::run_geocode(db_path, requests, cancel, tx)
            }
            Job::ShareBundle {
                name,
                include_audit,
            } => job_steps::run_share_bundle(db_path, name, include_audit),
            Job::Website(report) => job_steps::run_website(report),
            Job::Svg { default_name, svg } => job_steps::run_svg(db_path, default_name, svg),
            Job::Maintenance { kind, backup_first } => {
                job_steps::run_maintenance(db_path, kind, backup_first)
            }
            Job::SemanticCheck => job_steps::run_semantic_check(db_path),
            Job::SemanticRepair {
                selection,
                backup_first,
            } => job_steps::run_semantic_repair(db_path, selection, backup_first),
        }
    }
}

//! Individual background job steps.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};

use crate::backup;
use crate::db;
use crate::db::maintenance::{self as maintenance_store, MaintenanceKind};
use crate::db::semantic::{self as semantic_store, SemanticCategory};
use crate::gedcom::ExportOptions;
use crate::geocode;
use crate::gui::dialogs;
use crate::model::audit::{AuditExportFormat, AuditFilter};
use crate::model::geocode::GeocodeRequest;
use crate::model::report_format::ReportFormat;
use crate::report::audit::{self as audit_report, AuditReport};
use crate::report::website::WebsiteReport;

use super::report_jobs::ReportPayload;
use super::{JobEvent, perform_export_with_progress, perform_import_with_progress};
use crate::error::AppError;

pub(super) fn run_import(
    db_path: Option<PathBuf>,
    source: PathBuf,
    cancel: Arc<AtomicBool>,
    tx: &Sender<JobEvent>,
) -> JobEvent {
    let Some(db_path) = db_path else {
        return JobEvent::Failed("No tree is open".to_string());
    };
    let progress_tx = tx.clone();
    match perform_import_with_progress(&db_path, &source, move |records| {
        let _ = progress_tx.send(JobEvent::ImportProgress { records });
        !cancel.load(std::sync::atomic::Ordering::Relaxed)
    }) {
        Ok(report) => JobEvent::Imported(report),
        Err(AppError::Cancelled) => JobEvent::Cancelled,
        Err(error) => JobEvent::Failed(error.to_string()),
    }
}

pub(super) fn run_import_new(
    source: PathBuf,
    target: PathBuf,
    cancel: Arc<AtomicBool>,
    tx: &Sender<JobEvent>,
) -> JobEvent {
    let progress_tx = tx.clone();
    match perform_import_with_progress(&target, &source, move |records| {
        let _ = progress_tx.send(JobEvent::ImportProgress { records });
        !cancel.load(std::sync::atomic::Ordering::Relaxed)
    }) {
        Ok(report) => JobEvent::TreeReady {
            report,
            path: target,
        },
        Err(AppError::Cancelled) => JobEvent::Cancelled,
        Err(error) => JobEvent::Failed(error.to_string()),
    }
}

pub(super) fn run_export(
    db_path: Option<PathBuf>,
    options: ExportOptions,
    dest: PathBuf,
    cancel: Arc<AtomicBool>,
    tx: &Sender<JobEvent>,
) -> JobEvent {
    let Some(db_path) = db_path else {
        return JobEvent::Failed("No tree is open".to_string());
    };
    let progress_tx = tx.clone();
    match perform_export_with_progress(&db_path, &dest, &options, move |done, total| {
        let _ = progress_tx.send(JobEvent::ExportProgress { done, total });
        !cancel.load(std::sync::atomic::Ordering::Relaxed)
    }) {
        Ok(bytes) => JobEvent::Exported { bytes, path: dest },
        Err(AppError::Cancelled) => JobEvent::Cancelled,
        Err(error) => JobEvent::Failed(error.to_string()),
    }
}

pub(super) fn run_backup(db_path: Option<PathBuf>) -> JobEvent {
    let Some(db_path) = db_path else {
        return JobEvent::Failed("No tree is open".to_string());
    };
    let timestamp = backup::timestamp_suffix();
    let default_name = backup::backup_file_name(&db_path, &timestamp);
    let directory = db_path.parent();
    match dialogs::prompt_backup_path(&default_name, directory) {
        None => JobEvent::Cancelled,
        Some(dest) => match backup::backup_tree(&db_path, &dest) {
            Ok(report) => JobEvent::BackedUp { path: dest, report },
            Err(error) => JobEvent::Failed(error.to_string()),
        },
    }
}

pub(super) fn run_restore() -> JobEvent {
    let Some(archive) = dialogs::pick_backup_restore_path() else {
        return JobEvent::Cancelled;
    };
    let timestamp = backup::timestamp_suffix();
    let default_name = backup::restore_file_name(&archive, &timestamp);
    let directory = archive.parent();
    match dialogs::prompt_restore_target(&default_name, directory) {
        None => JobEvent::Cancelled,
        Some(dest) => match backup::restore_backup(&archive, &dest) {
            Ok(report) => JobEvent::Restored { path: dest, report },
            Err(error) => JobEvent::Failed(error.to_string()),
        },
    }
}

pub(super) fn run_audit_log(
    db_path: Option<PathBuf>,
    filter: AuditFilter,
    tree_name: String,
    format: AuditExportFormat,
) -> JobEvent {
    let Some(db_path) = db_path else {
        return JobEvent::Failed("No tree is open".to_string());
    };
    let timestamp = backup::timestamp_suffix();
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
        generated_at: backup::timestamp_text(),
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
        Ok(_) => JobEvent::AuditLogExported {
            rows: report.rows.len(),
        },
        Err(error) => JobEvent::Failed(error.to_string()),
    }
}

pub(super) fn run_geocode(
    db_path: Option<PathBuf>,
    requests: Vec<GeocodeRequest>,
    cancel: Arc<AtomicBool>,
    tx: &Sender<JobEvent>,
) -> JobEvent {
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

pub(super) fn run_share_bundle(
    db_path: Option<PathBuf>,
    name: String,
    include_audit: bool,
) -> JobEvent {
    let Some(db_path) = db_path else {
        return JobEvent::Failed("No tree is open".to_string());
    };
    let Some(parent) = dialogs::pick_folder() else {
        return JobEvent::Cancelled;
    };
    let timestamp = backup::timestamp_suffix();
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
        Err(error) => JobEvent::Failed(error.to_string()),
    }
}

pub(super) fn run_website(report: Box<WebsiteReport>) -> JobEvent {
    let Some(folder) = dialogs::pick_folder() else {
        return JobEvent::Cancelled;
    };
    let timestamp = backup::timestamp_suffix();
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
        Err(error) => JobEvent::Failed(error.to_string()),
    }
}

pub(super) fn run_svg(db_path: Option<PathBuf>, default_name: String, svg: String) -> JobEvent {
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

pub(super) fn run_maintenance(
    db_path: Option<PathBuf>,
    kind: MaintenanceKind,
    backup_first: bool,
) -> JobEvent {
    let Some(db_path) = db_path else {
        return JobEvent::Failed("No tree is open".to_string());
    };
    let backup_path = if backup_first {
        match prompt_and_backup(&db_path) {
            Ok(path) => Some(path),
            Err(event) => return event,
        }
    } else {
        None
    };
    match maintenance_store::run(&db_path, kind) {
        Ok(report) => JobEvent::Maintenance {
            report,
            backup_path,
        },
        Err(error) => JobEvent::Failed(error.to_string()),
    }
}

pub(super) fn run_semantic_check(db_path: Option<PathBuf>) -> JobEvent {
    let Some(db_path) = db_path else {
        return JobEvent::Failed("No tree is open".to_string());
    };
    let conn = match db::open_connection(&db_path) {
        Ok(conn) => conn,
        Err(error) => return JobEvent::Failed(error.to_string()),
    };
    match semantic_store::scan(&conn) {
        Ok(report) => JobEvent::SemanticChecked(Box::new(report)),
        Err(error) => JobEvent::Failed(error.to_string()),
    }
}

pub(super) fn run_semantic_repair(
    db_path: Option<PathBuf>,
    selection: Vec<SemanticCategory>,
    backup_first: bool,
) -> JobEvent {
    let Some(db_path) = db_path else {
        return JobEvent::Failed("No tree is open".to_string());
    };
    let backup_path = if backup_first {
        match prompt_and_backup(&db_path) {
            Ok(path) => Some(path),
            Err(event) => return event,
        }
    } else {
        None
    };
    let mut conn = match db::open_connection(&db_path) {
        Ok(conn) => conn,
        Err(error) => return JobEvent::Failed(error.to_string()),
    };
    let selection: HashSet<SemanticCategory> = selection.into_iter().collect();
    match semantic_store::repair(&mut conn, &selection) {
        Ok(result) => JobEvent::SemanticRepaired {
            result: Box::new(result),
            backup_path,
        },
        Err(error) => JobEvent::Failed(error.to_string()),
    }
}

fn prompt_and_backup(db_path: &Path) -> Result<PathBuf, JobEvent> {
    let timestamp = backup::timestamp_suffix();
    let default_name = backup::backup_file_name(db_path, &timestamp);
    let Some(dest) = dialogs::prompt_backup_path(&default_name, db_path.parent()) else {
        return Err(JobEvent::Cancelled);
    };
    if let Err(error) = backup::backup_tree(db_path, &dest) {
        return Err(JobEvent::Failed(error.to_string()));
    }
    Ok(dest)
}

pub(super) fn run_report(
    payload: ReportPayload,
    db_path: Option<PathBuf>,
    report_format: ReportFormat,
) -> JobEvent {
    let timestamp = backup::timestamp_suffix();
    let default_name = payload.file_name(&timestamp);
    let directory = db_path.as_deref().and_then(Path::parent);
    match dialogs::prompt_report_path(&default_name, directory, report_format) {
        None => JobEvent::Cancelled,
        Some(dest) => match payload.write(&dest) {
            Ok(bytes) => JobEvent::ReportExported {
                kind: payload.kind(),
                path: dest,
                bytes,
                count: payload.count(),
            },
            Err(error) => JobEvent::Failed(error.to_string()),
        },
    }
}

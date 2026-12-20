//! Localized status-bar text shared by the egui and Tauri shells.

use crate::app::{JobOutcome, RunningJob, StatusMessage, UiStatus};
use crate::db::maintenance::MaintenanceKind;
use crate::i18n::{tr, tr_args, trn_args};
use crate::model::print_profile::ReportKind;

/// Localized text for a status-bar state.
pub(crate) fn status_text(status: &UiStatus) -> String {
    match status {
        UiStatus::Idle => tr("status.ready").to_string(),
        UiStatus::Running(job) => running_text(*job).to_string(),
        UiStatus::Success(message) => status_message_text(message),
        UiStatus::Job(outcome) => job_outcome_text(outcome),
        UiStatus::Cancelled => tr("status.cancelled").to_string(),
        UiStatus::Error(message) => message.clone(),
    }
}

pub(crate) fn status_message_text(message: &StatusMessage) -> String {
    match message.plural {
        Some(count) => trn_args(message.key, count, &message.args),
        None => tr_args(message.key, &message.args),
    }
}

pub(crate) fn running_text(job: RunningJob) -> &'static str {
    tr(match job {
        RunningJob::Importing => "running.importing",
        RunningJob::Exporting => "running.exporting",
        RunningJob::ChoosingBackupDestination => "running.choosing_backup_destination",
        RunningJob::ChoosingRestoreSource => "running.choosing_restore_source",
        RunningJob::RunningMaintenance => "running.running_maintenance",
        RunningJob::CheckingSemantics => "running.checking_semantics",
        RunningJob::RepairingSemantics => "running.repairing_semantics",
        RunningJob::ChoosingReportDestination => "running.choosing_report_destination",
        RunningJob::ChoosingSvgDestination => "running.choosing_svg_destination",
        RunningJob::ChoosingWebsiteDestination => "running.choosing_website_destination",
        RunningJob::ChoosingShareBundleDestination => "running.choosing_share_bundle_destination",
        RunningJob::Geocoding => "running.geocoding",
    })
}

fn report_status_key(kind: ReportKind) -> &'static str {
    match kind {
        ReportKind::ResearchLog => "status.exported_tasks",
        ReportKind::GroupRoster => "status.exported_members",
        ReportKind::PhotoTree
        | ReportKind::IndividualList
        | ReportKind::FanChart
        | ReportKind::HourglassChart
        | ReportKind::WallChart => "status.exported_people",
        ReportKind::Scrapbook => "status.exported_albums",
        ReportKind::PedigreeChart | ReportKind::AhnentafelList => "status.exported_ancestors",
        ReportKind::FamilyGroupSheet => "status.exported_children",
        ReportKind::IndividualSummary => "status.exported_facts",
        ReportKind::DescendantList => "status.exported_descendants",
        ReportKind::KinshipReport => "status.exported_kinship",
        ReportKind::RelationshipReport => "status.exported_steps",
        ReportKind::CalendarReports | ReportKind::TimelineReport => "status.exported_events",
        ReportKind::AdministrativeLists | ReportKind::CleanupReports => "status.exported_rows",
        ReportKind::FamilyHistoryBook => "status.exported_chapters",
    }
}

pub(crate) fn job_outcome_text(outcome: &JobOutcome) -> String {
    match outcome {
        JobOutcome::Imported {
            people,
            families,
            events,
            citations,
            participants,
            warnings,
        } => tr_args(
            "status.imported",
            &[
                ("people", people.to_string()),
                ("families", families.to_string()),
                ("events", events.to_string()),
                ("citations", citations.to_string()),
                ("participants", participants.to_string()),
                ("warnings", warnings.to_string()),
            ],
        ),
        JobOutcome::ExportedGedcom { path, bytes } => tr_args(
            "status.exported_gedcom",
            &[
                ("bytes", bytes.to_string()),
                ("path", path.display().to_string()),
            ],
        ),
        JobOutcome::BackedUp {
            path,
            media_included,
            media_missing,
        } => {
            let path = path.display().to_string();
            let media = media_included.to_string();
            match media_missing {
                0 => tr_args("status.backed_up", &[("media", media), ("path", path)]),
                1 => tr_args(
                    "status.backed_up_missing_one",
                    &[("media", media), ("path", path)],
                ),
                count => tr_args(
                    "status.backed_up_missing_other",
                    &[
                        ("media", media),
                        ("path", path),
                        ("missing", count.to_string()),
                    ],
                ),
            }
        }
        JobOutcome::Restored {
            path,
            media_missing,
        } => {
            let path = path.display().to_string();
            match media_missing {
                0 => tr_args("status.restored", &[("path", path)]),
                1 => tr_args("status.restored_missing_one", &[("path", path)]),
                count => tr_args(
                    "status.restored_missing_other",
                    &[("path", path), ("missing", count.to_string())],
                ),
            }
        }
        JobOutcome::Maintenance {
            kind,
            healthy,
            issues,
            foreign_keys,
            indexes_rebuilt,
            size_before,
            size_after,
        } => match kind {
            MaintenanceKind::Integrity if !healthy => tr_args(
                "status.integrity_failed",
                &[
                    ("issues", issues.to_string()),
                    ("foreign_keys", foreign_keys.to_string()),
                ],
            ),
            MaintenanceKind::Integrity => tr("status.integrity_passed").to_string(),
            MaintenanceKind::RebuildIndexes => tr_args(
                "status.indexes_rebuilt",
                &[("count", indexes_rebuilt.to_string())],
            ),
            MaintenanceKind::Compress => tr_args(
                "status.compressed",
                &[
                    ("before", size_before.to_string()),
                    ("after", size_after.to_string()),
                ],
            ),
        },
        JobOutcome::ReportExported {
            kind,
            path,
            bytes,
            count,
        } => tr_args(
            report_status_key(*kind),
            &[
                ("count", count.to_string()),
                ("bytes", bytes.to_string()),
                ("path", path.display().to_string()),
            ],
        ),
        JobOutcome::SvgExported { path, bytes } => tr_args(
            "status.exported_svg",
            &[
                ("bytes", bytes.to_string()),
                ("path", path.display().to_string()),
            ],
        ),
        JobOutcome::WebsiteExported {
            path,
            bytes,
            pages,
            media,
        } => tr_args(
            "status.exported_website",
            &[
                ("pages", pages.to_string()),
                ("media", media.to_string()),
                ("bytes", bytes.to_string()),
                ("path", path.display().to_string()),
            ],
        ),
        JobOutcome::ShareBundleExported {
            path,
            media,
            total_bytes,
            database_bytes,
        } => tr_args(
            "status.shared_bundle",
            &[
                ("media", media.to_string()),
                ("total_bytes", total_bytes.to_string()),
                ("database_bytes", database_bytes.to_string()),
                ("path", path.display().to_string()),
            ],
        ),
        JobOutcome::Geocoded { found } => {
            tr_args("status.geocoded", &[("count", found.to_string())])
        }
    }
}

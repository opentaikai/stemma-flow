//! Background job channel, busy/status and maintenance/geocode state.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use crate::model::geocode::GeocodeReport;
use crate::model::print_profile::PrintProfiles;
use crate::model::report_format::ReportFormat;

use super::{Job, JobEvent, MaintenanceResult, RunningJob, UiStatus};

/// Owns the worker channel and the presentation state it drives.
pub(super) struct JobRunner {
    pub(super) busy: bool,
    pub(super) status: UiStatus,
    pub(super) rx: Option<Receiver<JobEvent>>,
    pub(super) maintenance: bool,
    pub(super) maintenance_result: Option<MaintenanceResult>,
    pub(super) maintenance_error: Option<String>,
    pub(super) geocode_progress: Option<(usize, usize)>,
    pub(super) geocode_cancel: Option<Arc<AtomicBool>>,
    pub(super) geocode_report: Option<GeocodeReport>,
    pub(super) print_profiles: PrintProfiles,
    pub(super) report_format: ReportFormat,
}

impl Default for JobRunner {
    fn default() -> Self {
        Self {
            busy: false,
            status: UiStatus::Idle,
            rx: None,
            maintenance: false,
            maintenance_result: None,
            maintenance_error: None,
            geocode_progress: None,
            geocode_cancel: None,
            geocode_report: None,
            print_profiles: PrintProfiles::default(),
            report_format: ReportFormat::Html,
        }
    }
}

impl JobRunner {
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
}

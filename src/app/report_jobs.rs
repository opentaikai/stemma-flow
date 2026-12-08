//! Report payloads and their background export details.

use std::path::Path;

use crate::error::AppError;
use crate::model::print_profile::ReportKind;
use crate::report::administrative::AdministrativeReport;
use crate::report::ahnentafel_list::AhnentafelListReport;
use crate::report::book::BookReport;
use crate::report::calendar::CalendarReport;
use crate::report::cleanup::CleanupReport;
use crate::report::descendant_list::DescendantListReport;
use crate::report::family_group::FamilyGroupSheetReport;
use crate::report::fan_chart::FanChartReport;
use crate::report::group_roster::GroupRosterReport;
use crate::report::hourglass::CombinedChartReport;
use crate::report::individual_list::IndividualListReport;
use crate::report::individual_summary::IndividualSummaryReport;
use crate::report::kinship::KinshipReport;
use crate::report::pedigree::PedigreeReport;
use crate::report::photo_tree::PhotoTreeReport;
use crate::report::relationship::RelationshipReport;
use crate::report::research_log::ResearchLogReport;
use crate::report::scrapbook::ScrapbookReport;
use crate::report::timeline::TimelineReport;
use crate::report::wall_chart::WallChartReport;
use crate::report::{
    ahnentafel_list, book, calendar, descendant_list, family_group, fan_chart, group_roster,
    hourglass, individual_list, individual_summary, kinship, pedigree, photo_tree, relationship,
    research_log, scrapbook, timeline, wall_chart,
};

/// One generated report ready to be written on a worker thread.
///
/// This is the single report-specific dispatch point: the job, completion
/// event, status outcome and worker step all carry this payload or its
/// `ReportKind`. GUI code uses the typed `begin_*_export` constructors.
pub(super) enum ReportPayload {
    ResearchLog(Box<ResearchLogReport>),
    GroupRoster(Box<GroupRosterReport>),
    PhotoTree(Box<PhotoTreeReport>),
    Scrapbook(Box<ScrapbookReport>),
    Pedigree(Box<PedigreeReport>),
    FamilySheet(Box<FamilyGroupSheetReport>),
    IndividualSummary(Box<IndividualSummaryReport>),
    IndividualList(Box<IndividualListReport>),
    AhnentafelList(Box<AhnentafelListReport>),
    DescendantList(Box<DescendantListReport>),
    KinshipReport(Box<KinshipReport>),
    RelationshipReport(Box<RelationshipReport>),
    CalendarReport(Box<CalendarReport>),
    Timeline(Box<TimelineReport>),
    AdministrativeList(Box<AdministrativeReport>),
    CleanupReport(Box<CleanupReport>),
    FanChart(Box<FanChartReport>),
    CombinedChart(Box<CombinedChartReport>),
    WallChart(Box<WallChartReport>),
    Book(Box<BookReport>),
}

impl ReportPayload {
    /// Default timestamped file name for this report.
    pub(super) fn file_name(&self, timestamp: &str) -> String {
        match self {
            Self::ResearchLog(report) => research_log::file_name(&report.tree_name, timestamp),
            Self::GroupRoster(report) => group_roster::file_name(&report.group_name, timestamp),
            Self::PhotoTree(report) => photo_tree::file_name(&report.root_name, timestamp),
            Self::Scrapbook(report) => scrapbook::file_name(&report.tree_name, timestamp),
            Self::Pedigree(report) => pedigree::file_name(&report.root_name, timestamp),
            Self::FamilySheet(report) => family_group::file_name(&report.family_label, timestamp),
            Self::IndividualSummary(report) => {
                individual_summary::file_name(&report.name, timestamp)
            }
            Self::IndividualList(_) => individual_list::file_name(timestamp),
            Self::AhnentafelList(report) => {
                ahnentafel_list::file_name(&report.root_name, timestamp)
            }
            Self::DescendantList(report) => {
                descendant_list::file_name(&report.root_name, timestamp)
            }
            Self::KinshipReport(report) => kinship::file_name(&report.subject_name, timestamp),
            Self::RelationshipReport(report) => {
                relationship::file_name(&report.from_name, &report.to_name, timestamp)
            }
            Self::CalendarReport(report) => {
                calendar::file_name(report.mode, report.year, timestamp)
            }
            Self::Timeline(report) => timeline::file_name(&report.subject_name, timestamp),
            Self::AdministrativeList(report) => report.file_name(timestamp),
            Self::CleanupReport(report) => report.file_name(timestamp),
            Self::FanChart(report) => fan_chart::file_name(&report.root_name, timestamp),
            Self::CombinedChart(report) => {
                hourglass::file_name(report.mode, &report.root_name, timestamp)
            }
            Self::WallChart(report) => {
                wall_chart::file_name(report.mode, &report.root_name, timestamp)
            }
            Self::Book(report) => book::file_name(&report.title, timestamp),
        }
    }

    /// Writes the report and returns the number of bytes written.
    pub(super) fn write(&self, path: &Path) -> Result<usize, AppError> {
        let written = match self {
            Self::ResearchLog(report) => research_log::write_html(path, report),
            Self::GroupRoster(report) => group_roster::write_html(path, report),
            Self::PhotoTree(report) => photo_tree::write_html(path, report),
            Self::Scrapbook(report) => scrapbook::write_html(path, report),
            Self::Pedigree(report) => pedigree::write_html(path, report),
            Self::FamilySheet(report) => family_group::write_html(path, report),
            Self::IndividualSummary(report) => individual_summary::write_html(path, report),
            Self::IndividualList(report) => individual_list::write_html(path, report),
            Self::AhnentafelList(report) => ahnentafel_list::write_html(path, report),
            Self::DescendantList(report) => descendant_list::write_html(path, report),
            Self::KinshipReport(report) => kinship::write_html(path, report),
            Self::RelationshipReport(report) => relationship::write_html(path, report),
            Self::CalendarReport(report) => calendar::write_html(path, report),
            Self::Timeline(report) => timeline::write_html(path, report),
            Self::AdministrativeList(report) => report.write_html(path),
            Self::CleanupReport(report) => report.write_html(path),
            Self::FanChart(report) => fan_chart::write_html(path, report),
            Self::CombinedChart(report) => hourglass::write_html(path, report),
            Self::WallChart(report) => wall_chart::write_html(path, report),
            Self::Book(report) => book::write_html(path, report),
        };
        written.map_err(AppError::Unavailable)
    }

    /// Report identity used by the generic completion event and status bar.
    pub(super) fn kind(&self) -> ReportKind {
        match self {
            Self::ResearchLog(_) => ReportKind::ResearchLog,
            Self::GroupRoster(_) => ReportKind::GroupRoster,
            Self::PhotoTree(_) => ReportKind::PhotoTree,
            Self::Scrapbook(_) => ReportKind::Scrapbook,
            Self::Pedigree(_) => ReportKind::PedigreeChart,
            Self::FamilySheet(_) => ReportKind::FamilyGroupSheet,
            Self::IndividualSummary(_) => ReportKind::IndividualSummary,
            Self::IndividualList(_) => ReportKind::IndividualList,
            Self::AhnentafelList(_) => ReportKind::AhnentafelList,
            Self::DescendantList(_) => ReportKind::DescendantList,
            Self::KinshipReport(_) => ReportKind::KinshipReport,
            Self::RelationshipReport(_) => ReportKind::RelationshipReport,
            Self::CalendarReport(_) => ReportKind::CalendarReports,
            Self::Timeline(_) => ReportKind::TimelineReport,
            Self::AdministrativeList(_) => ReportKind::AdministrativeLists,
            Self::CleanupReport(_) => ReportKind::CleanupReports,
            Self::FanChart(_) => ReportKind::FanChart,
            Self::CombinedChart(_) => ReportKind::HourglassChart,
            Self::WallChart(_) => ReportKind::WallChart,
            Self::Book(_) => ReportKind::FamilyHistoryBook,
        }
    }

    /// Number of records shown in the completion status.
    pub(super) fn count(&self) -> usize {
        match self {
            Self::ResearchLog(report) => report.tasks.len(),
            Self::GroupRoster(report) => report.members.len(),
            Self::PhotoTree(report) => report.people.len(),
            Self::Scrapbook(report) => report.albums.len(),
            Self::Pedigree(report) => report.people.len(),
            Self::FamilySheet(report) => report.children.len(),
            Self::IndividualSummary(report) => report.facts.len(),
            Self::IndividualList(report) => report.rows.len(),
            Self::AhnentafelList(report) => report.entries.len(),
            Self::DescendantList(report) => report.entries.len(),
            Self::KinshipReport(report) => report.rows.len(),
            Self::RelationshipReport(report) => report.hops.len(),
            Self::CalendarReport(report) => match report.mode {
                crate::report::calendar::CalendarMode::Year => report.events.len(),
                _ => report.entries.len(),
            },
            Self::Timeline(report) => report.entries.len(),
            Self::AdministrativeList(report) => report.row_count(),
            Self::CleanupReport(report) => report.row_count(),
            Self::FanChart(report) => report.people.len(),
            Self::CombinedChart(report) => report.people.len(),
            Self::WallChart(report) => report.people.len(),
            Self::Book(report) => report.chapters.len(),
        }
    }
}

#[cfg(test)]
mod tests;

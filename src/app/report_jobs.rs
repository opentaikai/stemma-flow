//! Report payloads and their background export details.

use std::path::{Path, PathBuf};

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

use super::JobEvent;

/// One generated report ready to be written on a worker thread.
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
    pub(super) fn write(&self, path: &Path) -> Result<usize, String> {
        match self {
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
        }
    }

    /// Completion event for a written report.
    pub(super) fn event(&self, path: PathBuf, bytes: usize) -> JobEvent {
        match self {
            Self::ResearchLog(report) => JobEvent::ResearchLogExported {
                path,
                bytes,
                tasks: report.tasks.len(),
            },
            Self::GroupRoster(report) => JobEvent::GroupRosterExported {
                path,
                bytes,
                members: report.members.len(),
            },
            Self::PhotoTree(report) => JobEvent::PhotoTreeExported {
                path,
                bytes,
                people: report.people.len(),
            },
            Self::Scrapbook(report) => JobEvent::ScrapbookExported {
                path,
                bytes,
                albums: report.albums.len(),
            },
            Self::Pedigree(report) => JobEvent::PedigreeExported {
                path,
                bytes,
                people: report.people.len(),
            },
            Self::FamilySheet(report) => JobEvent::FamilySheetExported {
                path,
                bytes,
                children: report.children.len(),
            },
            Self::IndividualSummary(report) => JobEvent::IndividualSummaryExported {
                path,
                bytes,
                facts: report.facts.len(),
            },
            Self::IndividualList(report) => JobEvent::IndividualListExported {
                path,
                bytes,
                people: report.rows.len(),
            },
            Self::AhnentafelList(report) => JobEvent::AhnentafelListExported {
                path,
                bytes,
                people: report.entries.len(),
            },
            Self::DescendantList(report) => JobEvent::DescendantListExported {
                path,
                bytes,
                people: report.entries.len(),
            },
            Self::KinshipReport(report) => JobEvent::KinshipReportExported {
                path,
                bytes,
                people: report.rows.len(),
            },
            Self::RelationshipReport(report) => JobEvent::RelationshipReportExported {
                path,
                bytes,
                steps: report.hops.len(),
            },
            Self::CalendarReport(report) => {
                let events = match report.mode {
                    crate::report::calendar::CalendarMode::Year => report.events.len(),
                    _ => report.entries.len(),
                };
                JobEvent::CalendarReportExported {
                    path,
                    bytes,
                    events,
                }
            }
            Self::Timeline(report) => JobEvent::TimelineExported {
                path,
                bytes,
                entries: report.entries.len(),
            },
            Self::AdministrativeList(report) => JobEvent::AdministrativeListExported {
                path,
                bytes,
                rows: report.row_count(),
            },
            Self::CleanupReport(report) => JobEvent::CleanupReportExported {
                path,
                bytes,
                rows: report.row_count(),
            },
            Self::FanChart(report) => JobEvent::FanChartExported {
                path,
                bytes,
                people: report.people.len(),
            },
            Self::CombinedChart(report) => JobEvent::CombinedChartExported {
                path,
                bytes,
                people: report.people.len(),
            },
            Self::WallChart(report) => JobEvent::WallChartExported {
                path,
                bytes,
                people: report.people.len(),
            },
            Self::Book(report) => JobEvent::BookExported {
                path,
                bytes,
                chapters: report.chapters.len(),
            },
        }
    }
}

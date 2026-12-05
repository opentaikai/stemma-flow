//! Background report export starters.

use crate::model::audit::{AuditExportFormat, AuditFilter};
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
use crate::report::website::WebsiteReport;

use super::report_jobs::ReportPayload;
use super::{Job, StemmaApp};

impl StemmaApp {
    /// Writes a print-ready HTML research log on a worker thread.
    pub(crate) fn begin_research_log_export(&mut self, report: ResearchLogReport) {
        self.jobs.begin(
            Job::Report {
                payload: ReportPayload::ResearchLog(Box::new(report)),
            },
            self.tree.active_db.clone(),
        );
    }

    /// Writes the filtered change history as HTML, PDF or CSV on a worker thread.
    pub(crate) fn begin_audit_log_export(
        &mut self,
        filter: AuditFilter,
        tree_name: String,
        format: AuditExportFormat,
    ) {
        self.jobs.begin(
            Job::AuditLog {
                filter,
                tree_name,
                format,
            },
            self.tree.active_db.clone(),
        );
    }

    /// Writes a print-ready HTML group roster on a worker thread.
    pub(crate) fn begin_group_roster_export(&mut self, report: GroupRosterReport) {
        self.jobs.begin(
            Job::Report {
                payload: ReportPayload::GroupRoster(Box::new(report)),
            },
            self.tree.active_db.clone(),
        );
    }

    /// Writes a print-ready photo tree on a worker thread.
    pub(crate) fn begin_photo_tree_export(&mut self, report: PhotoTreeReport) {
        self.jobs.begin(
            Job::Report {
                payload: ReportPayload::PhotoTree(Box::new(report)),
            },
            self.tree.active_db.clone(),
        );
    }

    /// Writes a print-ready scrapbook on a worker thread.
    pub(crate) fn begin_scrapbook_export(&mut self, report: ScrapbookReport) {
        self.jobs.begin(
            Job::Report {
                payload: ReportPayload::Scrapbook(Box::new(report)),
            },
            self.tree.active_db.clone(),
        );
    }

    /// Writes a print-ready pedigree chart on a worker thread.
    pub(crate) fn begin_pedigree_export(&mut self, report: PedigreeReport) {
        self.jobs.begin(
            Job::Report {
                payload: ReportPayload::Pedigree(Box::new(report)),
            },
            self.tree.active_db.clone(),
        );
    }

    /// Writes a print-ready family group sheet on a worker thread.
    pub(crate) fn begin_family_sheet_export(&mut self, report: FamilyGroupSheetReport) {
        self.jobs.begin(
            Job::Report {
                payload: ReportPayload::FamilySheet(Box::new(report)),
            },
            self.tree.active_db.clone(),
        );
    }

    /// Writes a print-ready individual summary on a worker thread.
    pub(crate) fn begin_individual_summary_export(&mut self, report: IndividualSummaryReport) {
        self.jobs.begin(
            Job::Report {
                payload: ReportPayload::IndividualSummary(Box::new(report)),
            },
            self.tree.active_db.clone(),
        );
    }

    /// Writes a print-ready individual list on a worker thread.
    pub(crate) fn begin_individual_list_export(&mut self, report: IndividualListReport) {
        self.jobs.begin(
            Job::Report {
                payload: ReportPayload::IndividualList(Box::new(report)),
            },
            self.tree.active_db.clone(),
        );
    }

    /// Writes a print-ready Ahnentafel list on a worker thread.
    pub(crate) fn begin_ahnentafel_list_export(&mut self, report: AhnentafelListReport) {
        self.jobs.begin(
            Job::Report {
                payload: ReportPayload::AhnentafelList(Box::new(report)),
            },
            self.tree.active_db.clone(),
        );
    }

    /// Writes a print-ready descendant list on a worker thread.
    pub(crate) fn begin_descendant_list_export(&mut self, report: DescendantListReport) {
        self.jobs.begin(
            Job::Report {
                payload: ReportPayload::DescendantList(Box::new(report)),
            },
            self.tree.active_db.clone(),
        );
    }

    /// Writes a print-ready kinship report on a worker thread.
    pub(crate) fn begin_kinship_report_export(&mut self, report: KinshipReport) {
        self.jobs.begin(
            Job::Report {
                payload: ReportPayload::KinshipReport(Box::new(report)),
            },
            self.tree.active_db.clone(),
        );
    }

    /// Writes a print-ready relationship report on a worker thread.
    pub(crate) fn begin_relationship_report_export(&mut self, report: RelationshipReport) {
        self.jobs.begin(
            Job::Report {
                payload: ReportPayload::RelationshipReport(Box::new(report)),
            },
            self.tree.active_db.clone(),
        );
    }

    /// Writes a print-ready calendar report on a worker thread.
    pub(crate) fn begin_calendar_report_export(&mut self, report: CalendarReport) {
        self.jobs.begin(
            Job::Report {
                payload: ReportPayload::CalendarReport(Box::new(report)),
            },
            self.tree.active_db.clone(),
        );
    }

    /// Writes a print-ready timeline on a worker thread.
    pub(crate) fn begin_timeline_export(&mut self, report: TimelineReport) {
        self.jobs.begin(
            Job::Report {
                payload: ReportPayload::Timeline(Box::new(report)),
            },
            self.tree.active_db.clone(),
        );
    }

    /// Writes a print-ready administrative list on a worker thread.
    pub(crate) fn begin_administrative_list_export(&mut self, report: AdministrativeReport) {
        self.jobs.begin(
            Job::Report {
                payload: ReportPayload::AdministrativeList(Box::new(report)),
            },
            self.tree.active_db.clone(),
        );
    }

    /// Writes a print-ready duplicate or missing-information report.
    pub(crate) fn begin_cleanup_report_export(&mut self, report: CleanupReport) {
        self.jobs.begin(
            Job::Report {
                payload: ReportPayload::CleanupReport(Box::new(report)),
            },
            self.tree.active_db.clone(),
        );
    }

    /// Writes a print-ready fan chart on a worker thread.
    pub(crate) fn begin_fan_chart_export(&mut self, report: FanChartReport) {
        self.jobs.begin(
            Job::Report {
                payload: ReportPayload::FanChart(Box::new(report)),
            },
            self.tree.active_db.clone(),
        );
    }

    /// Writes a print-ready hourglass or bow-tie chart on a worker thread.
    pub(crate) fn begin_combined_chart_export(&mut self, report: CombinedChartReport) {
        self.jobs.begin(
            Job::Report {
                payload: ReportPayload::CombinedChart(Box::new(report)),
            },
            self.tree.active_db.clone(),
        );
    }

    /// Writes a print-ready ancestor or descendant wall chart.
    pub(crate) fn begin_wall_chart_export(&mut self, report: WallChartReport) {
        self.jobs.begin(
            Job::Report {
                payload: ReportPayload::WallChart(Box::new(report)),
            },
            self.tree.active_db.clone(),
        );
    }

    /// Writes a standalone SVG chart on a worker thread.
    pub(crate) fn begin_svg_export(&mut self, default_name: String, svg: String) {
        self.jobs
            .begin(Job::Svg { default_name, svg }, self.tree.active_db.clone());
    }

    /// Writes a print-ready family history book on a worker thread.
    pub(crate) fn begin_book_export(&mut self, report: BookReport) {
        self.jobs.begin(
            Job::Report {
                payload: ReportPayload::Book(Box::new(report)),
            },
            self.tree.active_db.clone(),
        );
    }

    /// Writes a static family website on a worker thread.
    pub(crate) fn begin_website_export(&mut self, report: WebsiteReport) {
        self.jobs
            .begin(Job::Website(Box::new(report)), self.tree.active_db.clone());
    }

    /// Writes a portable folder share bundle on a worker thread.
    pub(crate) fn begin_share_bundle(&mut self, name: String, include_audit: bool) {
        self.jobs.begin(
            Job::ShareBundle {
                name,
                include_audit,
            },
            self.tree.active_db.clone(),
        );
    }
}

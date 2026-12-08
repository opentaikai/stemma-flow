use crate::gui::layout::TreeScene;
use crate::model::calendar::{CalendarEvent, CalendarEventKind};
use crate::model::descendant_list::DescendantNumbering;
use crate::model::print_profile::ReportKind;
use crate::report::administrative::AdministrativeReport;
use crate::report::ahnentafel_list::AhnentafelListReport;
use crate::report::book::BookReport;
use crate::report::calendar::{CalendarEntry, CalendarMode, CalendarOrientation, CalendarReport};
use crate::report::cleanup::CleanupReport;
use crate::report::descendant_list::{DescendantListMode, DescendantListReport};
use crate::report::family_group::FamilyGroupSheetReport;
use crate::report::fan_chart::{FanChartPerson, FanChartReport};
use crate::report::group_roster::GroupRosterReport;
use crate::report::hourglass::{CombinedChartMode, CombinedChartReport, CombinedPerson};
use crate::report::individual_list::IndividualListReport;
use crate::report::individual_summary::IndividualSummaryReport;
use crate::report::kinship::KinshipReport;
use crate::report::photo_tree::{ChartLayout, PhotoTreeReport};
use crate::report::relationship::{RelationshipHop, RelationshipReport};
use crate::report::research_log::ResearchLogReport;
use crate::report::scrapbook::ScrapbookReport;
use crate::report::timeline::{TimelineMode, TimelineReport};
use crate::report::wall_chart::{
    WallChartMode, WallChartPerson, WallChartReport, WallOrientation, WallPageSize,
};

use super::ReportPayload;

fn text(value: &str) -> String {
    value.to_string()
}

fn empty_scene() -> TreeScene {
    TreeScene {
        nodes: Vec::new(),
        unions: Vec::new(),
        bounds: egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(0.0, 0.0)),
    }
}

fn research_log() -> ResearchLogReport {
    ResearchLogReport {
        tree_name: text("tree"),
        generated_at: text("now"),
        text_filter: String::new(),
        status_filter: String::new(),
        folder_filter: None,
        tasks: Vec::new(),
    }
}

fn group_roster() -> GroupRosterReport {
    GroupRosterReport {
        tree_name: text("tree"),
        generated_at: text("now"),
        group_name: text("group"),
        description: String::new(),
        rule: None,
        members: Vec::new(),
    }
}

fn photo_tree() -> PhotoTreeReport {
    PhotoTreeReport {
        title: text("photo"),
        tree_name: text("tree"),
        generated_at: text("now"),
        root_name: text("root"),
        generations: 4,
        scene: empty_scene(),
        people: Vec::new(),
        layout: ChartLayout::PhotoTree,
        include_photos: false,
    }
}

fn pedigree() -> PhotoTreeReport {
    PhotoTreeReport {
        title: text("pedigree"),
        layout: ChartLayout::Pedigree,
        ..photo_tree()
    }
}

fn scrapbook() -> ScrapbookReport {
    ScrapbookReport {
        tree_name: text("tree"),
        generated_at: text("now"),
        albums: Vec::new(),
    }
}

fn family_sheet() -> FamilyGroupSheetReport {
    FamilyGroupSheetReport {
        tree_name: text("tree"),
        generated_at: text("now"),
        family_label: text("family"),
        husband: None,
        wife: None,
        marriage_date: String::new(),
        marriage_place: String::new(),
        children: Vec::new(),
    }
}

fn individual_summary() -> IndividualSummaryReport {
    IndividualSummaryReport {
        tree_name: text("tree"),
        generated_at: text("now"),
        name: text("Ada"),
        photo: None,
        birth: String::new(),
        birth_place: String::new(),
        death: String::new(),
        death_place: String::new(),
        notes: None,
        facts: Vec::new(),
        parents: Vec::new(),
        spouses: Vec::new(),
        children: Vec::new(),
    }
}

fn individual_list(rows: usize) -> IndividualListReport {
    IndividualListReport {
        tree_name: text("tree"),
        generated_at: text("now"),
        filter: Vec::new(),
        columns: Vec::new(),
        rows: vec![vec![text("Ada")]; rows],
    }
}

fn ahnentafel_list() -> AhnentafelListReport {
    AhnentafelListReport {
        tree_name: text("tree"),
        generated_at: text("now"),
        root_name: text("root"),
        generations: 4,
        entries: Vec::new(),
    }
}

fn descendant_list() -> DescendantListReport {
    DescendantListReport {
        tree_name: text("tree"),
        generated_at: text("now"),
        root_name: text("root"),
        target_name: None,
        generations: 4,
        mode: DescendantListMode::Indented,
        numbering: DescendantNumbering::DAboville,
        entries: Vec::new(),
    }
}

fn kinship() -> KinshipReport {
    KinshipReport {
        tree_name: text("tree"),
        generated_at: text("now"),
        subject_name: text("root"),
        only_relatives: false,
        rows: Vec::new(),
    }
}

fn relationship(hops: usize) -> RelationshipReport {
    RelationshipReport {
        tree_name: text("tree"),
        generated_at: text("now"),
        from_name: text("ada"),
        to_name: text("bo"),
        kinship: text("cousin"),
        common_ancestor: None,
        hops: vec![
            RelationshipHop {
                relation: text("parent of"),
                person: text("bo"),
            };
            hops
        ],
    }
}

fn calendar(
    mode: CalendarMode,
    year: Option<i32>,
    entries: usize,
    events: usize,
) -> CalendarReport {
    CalendarReport {
        mode,
        tree_name: text("tree"),
        generated_at: text("now"),
        range_label: String::new(),
        year,
        orientation: CalendarOrientation::Portrait,
        entries: vec![
            CalendarEntry {
                date: text("1 JAN"),
                names: text("Ada"),
                years: Some(2000),
                place: String::new(),
            };
            entries
        ],
        events: vec![
            CalendarEvent {
                kind: CalendarEventKind::Birth,
                month: 1,
                day: 1,
                year: 2000,
                people: vec![text("Ada")],
                place: String::new(),
            };
            events
        ],
    }
}

fn timeline() -> TimelineReport {
    TimelineReport {
        mode: TimelineMode::Person,
        tree_name: text("tree"),
        generated_at: text("now"),
        subject_name: text("root"),
        entries: Vec::new(),
    }
}

fn administrative() -> AdministrativeReport {
    AdministrativeReport::Places {
        tree_name: text("tree"),
        generated_at: text("now"),
        rows: Vec::new(),
    }
}

fn cleanup() -> CleanupReport {
    CleanupReport::Duplicates {
        tree_name: text("tree"),
        generated_at: text("now"),
        rows: Vec::new(),
    }
}

fn fan_chart(people: usize) -> FanChartReport {
    FanChartReport {
        tree_name: text("tree"),
        generated_at: text("now"),
        root_name: text("root"),
        generations: 5,
        span_degrees: 180.0,
        start_angle: 180.0,
        people: vec![
            FanChartPerson {
                number: 1,
                name: text("Ada"),
                short_name: text("A. Ada"),
                surname: text("Ada"),
                birth_year: Some(2000),
                death_year: None,
            };
            people
        ],
    }
}

fn combined_chart(mode: CombinedChartMode, people: usize) -> CombinedChartReport {
    CombinedChartReport {
        mode,
        tree_name: text("tree"),
        generated_at: text("now"),
        root_id: text("root"),
        root_name: text("root"),
        ancestor_generations: 3,
        descendant_generations: 3,
        scene: empty_scene(),
        people: vec![
            CombinedPerson {
                person_id: text("root"),
                name: text("Ada"),
                birth_year: Some(2000),
                death_year: None,
            };
            people
        ],
    }
}

fn wall_chart(mode: WallChartMode, people: usize) -> WallChartReport {
    WallChartReport {
        mode,
        tree_name: text("tree"),
        generated_at: text("now"),
        root_id: text("root"),
        root_name: text("root"),
        generations: 5,
        scene: empty_scene(),
        people: vec![
            WallChartPerson {
                person_id: text("root"),
                name: text("Ada"),
                birth_year: Some(2000),
                death_year: None,
            };
            people
        ],
        background: None,
        background_opacity: 0.0,
        page_size: WallPageSize::A2,
        orientation: WallOrientation::Landscape,
    }
}

fn book() -> BookReport {
    BookReport {
        title: text("book"),
        subtitle: String::new(),
        author: String::new(),
        tree_name: text("tree"),
        generated_at: text("now"),
        chapters: Vec::new(),
    }
}

fn payloads() -> Vec<(ReportPayload, ReportKind)> {
    vec![
        (
            ReportPayload::ResearchLog(Box::new(research_log())),
            ReportKind::ResearchLog,
        ),
        (
            ReportPayload::GroupRoster(Box::new(group_roster())),
            ReportKind::GroupRoster,
        ),
        (
            ReportPayload::PhotoTree(Box::new(photo_tree())),
            ReportKind::PhotoTree,
        ),
        (
            ReportPayload::Scrapbook(Box::new(scrapbook())),
            ReportKind::Scrapbook,
        ),
        (
            ReportPayload::Pedigree(Box::new(pedigree())),
            ReportKind::PedigreeChart,
        ),
        (
            ReportPayload::FamilySheet(Box::new(family_sheet())),
            ReportKind::FamilyGroupSheet,
        ),
        (
            ReportPayload::IndividualSummary(Box::new(individual_summary())),
            ReportKind::IndividualSummary,
        ),
        (
            ReportPayload::IndividualList(Box::new(individual_list(0))),
            ReportKind::IndividualList,
        ),
        (
            ReportPayload::AhnentafelList(Box::new(ahnentafel_list())),
            ReportKind::AhnentafelList,
        ),
        (
            ReportPayload::DescendantList(Box::new(descendant_list())),
            ReportKind::DescendantList,
        ),
        (
            ReportPayload::KinshipReport(Box::new(kinship())),
            ReportKind::KinshipReport,
        ),
        (
            ReportPayload::RelationshipReport(Box::new(relationship(0))),
            ReportKind::RelationshipReport,
        ),
        (
            ReportPayload::CalendarReport(Box::new(calendar(CalendarMode::Birthdays, None, 0, 0))),
            ReportKind::CalendarReports,
        ),
        (
            ReportPayload::Timeline(Box::new(timeline())),
            ReportKind::TimelineReport,
        ),
        (
            ReportPayload::AdministrativeList(Box::new(administrative())),
            ReportKind::AdministrativeLists,
        ),
        (
            ReportPayload::CleanupReport(Box::new(cleanup())),
            ReportKind::CleanupReports,
        ),
        (
            ReportPayload::FanChart(Box::new(fan_chart(0))),
            ReportKind::FanChart,
        ),
        (
            ReportPayload::CombinedChart(Box::new(combined_chart(CombinedChartMode::Hourglass, 0))),
            ReportKind::HourglassChart,
        ),
        (
            ReportPayload::WallChart(Box::new(wall_chart(WallChartMode::Ancestors, 0))),
            ReportKind::WallChart,
        ),
        (
            ReportPayload::Book(Box::new(book())),
            ReportKind::FamilyHistoryBook,
        ),
    ]
}

#[test]
fn kinds_and_default_names_cover_every_payload() {
    for (payload, expected) in payloads() {
        assert_eq!(payload.kind(), expected);
        assert!(
            !payload.file_name("20260101").is_empty(),
            "{expected:?} must have a default file name"
        );
    }
}

#[test]
fn payloads_cover_every_report_kind() {
    let mut kinds: Vec<ReportKind> = payloads().into_iter().map(|(_, kind)| kind).collect();
    kinds.sort_unstable();

    let mut expected = ReportKind::ALL.to_vec();
    expected.sort_unstable();

    assert_eq!(kinds, expected);
}

#[test]
fn individual_list_uses_plain_name_and_row_count() {
    let payload = ReportPayload::IndividualList(Box::new(individual_list(2)));
    assert_eq!(payload.count(), 2);
    assert_eq!(
        payload.file_name("20260101"),
        "individual-list-20260101.html"
    );
}

#[test]
fn calendar_name_and_count_follow_mode() {
    let birthdays =
        ReportPayload::CalendarReport(Box::new(calendar(CalendarMode::Birthdays, None, 2, 0)));
    assert_eq!(birthdays.count(), 2);
    assert_eq!(birthdays.file_name("20260101"), "birthdays-20260101.html");

    let year =
        ReportPayload::CalendarReport(Box::new(calendar(CalendarMode::Year, Some(2026), 0, 1)));
    assert_eq!(year.count(), 1);
    assert_eq!(year.file_name("20260101"), "calendar-2026-20260101.html");
}

#[test]
fn relationship_uses_both_names_and_hop_count() {
    let payload = ReportPayload::RelationshipReport(Box::new(relationship(2)));
    assert_eq!(payload.count(), 2);
    assert_eq!(
        payload.file_name("20260101"),
        "relationship-ada-bo-20260101.html"
    );
}

#[test]
fn chart_names_use_mode_prefixes_and_people_count() {
    let bow_tie =
        ReportPayload::CombinedChart(Box::new(combined_chart(CombinedChartMode::BowTie, 2)));
    assert_eq!(bow_tie.count(), 2);
    assert_eq!(bow_tie.file_name("20260101"), "bow-tie-root-20260101.html");

    let wall = ReportPayload::WallChart(Box::new(wall_chart(WallChartMode::Descendants, 2)));
    assert_eq!(wall.count(), 2);
    assert_eq!(
        wall.file_name("20260101"),
        "wall-chart-descendants-root-20260101.html"
    );

    let fan = ReportPayload::FanChart(Box::new(fan_chart(1)));
    assert_eq!(fan.count(), 1);
    assert_eq!(fan.file_name("20260101"), "fan-chart-root-20260101.html");
}

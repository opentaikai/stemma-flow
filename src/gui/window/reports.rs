//! Report dialogs and report builders.

use crate::app::UiStatus;
use crate::error::AppError;
use crate::gui::administrative_lists as administrative_lists_ui;
use crate::gui::administrative_lists::AdministrativeListsState;
use crate::gui::ahnentafel_list as ahnentafel_list_ui;
use crate::gui::ahnentafel_list::AhnentafelListState;
use crate::gui::audit_report::AuditReportState;
use crate::gui::audit_report::{self as audit_report_ui, AuditReportEvent};
use crate::gui::calendar_report as calendar_report_ui;
use crate::gui::calendar_report::CalendarReportState;
use crate::gui::cleanup_report as cleanup_report_ui;
use crate::gui::cleanup_report::CleanupReportState;
use crate::gui::descendant_list::DescendantListState;
use crate::gui::descendant_list::{self as descendant_list_ui, DescendantListEvent};
use crate::gui::family_book as family_book_ui;
use crate::gui::family_book::FamilyBookState;
use crate::gui::family_sheet::FamilySheetState;
use crate::gui::family_sheet::{self as family_sheet_ui, FamilyChoice};
use crate::gui::fan_chart as fan_chart_ui;
use crate::gui::fan_chart::FanChartState;
use crate::gui::hourglass_chart as hourglass_chart_ui;
use crate::gui::hourglass_chart::HourglassChartState;
use crate::gui::individual_list as individual_list_ui;
use crate::gui::individual_list::IndividualListState;
use crate::gui::individual_summary::IndividualSummaryState;
use crate::gui::individual_summary::{self as individual_summary_ui, IndividualSummaryEvent};
use crate::gui::inspector;
use crate::gui::kinship_report as kinship_report_ui;
use crate::gui::kinship_report::KinshipReportState;
use crate::gui::pedigree_chart::PedigreeChartState;
use crate::gui::pedigree_chart::{self as pedigree_chart_ui, PedigreeChartEvent};
use crate::gui::photo_tree::PhotoTreeState;
use crate::gui::photo_tree::{self as photo_tree_ui, PhotoTreeEvent};
use crate::gui::print_settings as print_settings_ui;
use crate::gui::scrapbook as scrapbook_ui;
use crate::gui::scrapbook::ScrapbookState;
use crate::gui::share_bundle as share_bundle_ui;
use crate::gui::share_bundle::ShareBundleState;
use crate::gui::timeline as timeline_ui;
use crate::gui::timeline::TimelineState;
use crate::gui::wall_chart as wall_chart_ui;
use crate::gui::wall_chart::WallChartState;
use crate::gui::website_export as website_export_ui;
use crate::gui::website_export::WebsiteExportState;
use crate::model::audit::AuditFilter;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::TreeWindow;

/// Per-tree report dialogs. All of them are closed when the active tree changes.
#[derive(Default)]
pub(in crate::gui) struct ReportCenter {
    pub(super) photo_tree: PhotoTreeState,
    pub(super) scrapbook: ScrapbookState,
    pub(super) pedigree_chart: PedigreeChartState,
    pub(super) family_sheet: FamilySheetState,
    pub(super) family_book: FamilyBookState,
    pub(super) website_export: WebsiteExportState,
    pub(super) share_bundle: ShareBundleState,
    pub(super) individual_summary: IndividualSummaryState,
    pub(super) individual_list: IndividualListState,
    pub(super) ahnentafel_list: AhnentafelListState,
    pub(super) descendant_list: DescendantListState,
    pub(super) kinship_report: KinshipReportState,
    pub(super) calendar_report: CalendarReportState,
    pub(super) timeline: TimelineState,
    pub(super) administrative_lists: AdministrativeListsState,
    pub(super) cleanup_report: CleanupReportState,
    pub(super) audit_report: AuditReportState,
    pub(super) fan_chart: FanChartState,
    pub(super) hourglass_chart: HourglassChartState,
    pub(super) wall_chart: WallChartState,
}

impl ReportCenter {
    /// Closes every per-tree report dialog when the active tree changes.
    pub(super) fn reset(&mut self) {
        *self = Self::default();
    }
}

impl TreeWindow {
    /// Picks the person a report should start from: the current selection,
    /// then the pinned root, then the first person in the tree.
    fn default_report_root(&self) -> Option<String> {
        self.app
            .selected_person_id()
            .map(str::to_string)
            .or_else(|| self.session.tree_settings.root_person_id.clone())
            .or_else(|| {
                self.session
                    .tree
                    .people
                    .first()
                    .map(|person| person.id.clone())
            })
    }

    pub(super) fn open_photo_tree(&mut self) {
        let root = self.default_report_root();
        self.reports.photo_tree.open_with(root);
    }

    fn export_chart_svg(&mut self, html: String, name: impl FnOnce(&str) -> String) {
        let timestamp = match crate::backup::timestamp_suffix() {
            Ok(timestamp) => timestamp,
            Err(error) => {
                self.app.set_status(super::error_status(error));
                return;
            }
        };
        let default_name = name(&timestamp);
        match crate::report::svg::standalone(&html) {
            Ok(svg) => self.app.begin_svg_export(default_name, svg),
            Err(error) => self.app.set_status(UiStatus::Error(error)),
        }
    }

    pub(super) fn show_photo_tree_window(&mut self, ctx: &egui::Context) {
        if !self.reports.photo_tree.open {
            return;
        }
        if let Some(event) = photo_tree_ui::show(
            ctx,
            &mut self.reports.photo_tree,
            &self.session.tree.people,
            self.session.tree_settings.surname_first,
        ) {
            let PhotoTreeEvent {
                root_id,
                generations,
                svg,
            } = event;
            match self.build_photo_tree_report(&root_id, generations) {
                Ok(report) => {
                    if svg {
                        self.export_chart_svg(
                            crate::report::photo_tree::render_html(&report),
                            |timestamp| {
                                crate::report::photo_tree::svg_file_name(
                                    &report.root_name,
                                    timestamp,
                                )
                            },
                        );
                    } else {
                        self.app.begin_photo_tree_export(report);
                    }
                }
                Err(error) => self.app.set_status(super::error_status(error)),
            }
        }
    }

    pub(super) fn build_photo_tree_report(
        &self,
        root_id: &str,
        generations: usize,
    ) -> Result<crate::report::photo_tree::PhotoTreeReport, AppError> {
        let root = self
            .session
            .tree
            .people
            .iter()
            .find(|person| person.id == root_id)
            .ok_or_else(|| AppError::validation("root person not found"))?;
        let mut scene = crate::gui::layout::build_pedigree_scene(
            &self.session.tree,
            root_id,
            generations,
            self.session.tree_settings.surname_first,
        );
        let portraits = self.app.portrait_paths().unwrap_or_default();
        let people: Vec<crate::report::photo_tree::PhotoTreePerson> = scene
            .nodes
            .iter()
            .filter_map(|node| {
                let person = self
                    .session
                    .tree
                    .people
                    .iter()
                    .find(|person| person.id == node.person_id)?;
                let dates = self.session.dates.get(&person.id);
                Some(crate::report::photo_tree::PhotoTreePerson {
                    person_id: person.id.clone(),
                    name: inspector::person_label(person, self.session.tree_settings.surname_first),
                    number: None,
                    birth: dates
                        .and_then(|dates| dates.birth.clone())
                        .unwrap_or_default(),
                    birth_place: dates
                        .and_then(|dates| dates.birth_place.clone())
                        .unwrap_or_default(),
                    death: dates
                        .and_then(|dates| dates.death.clone())
                        .unwrap_or_default(),
                    death_place: dates
                        .and_then(|dates| dates.death_place.clone())
                        .unwrap_or_default(),
                    photo: portraits.get(&person.id).cloned(),
                })
            })
            .collect();
        let metrics = crate::report::photo_tree::metrics(&people);
        crate::gui::layout::scale_scene(
            &mut scene,
            metrics.card_width / crate::gui::layout::NODE_W,
            metrics.card_height / crate::gui::layout::NODE_H,
        );
        Ok(crate::report::photo_tree::PhotoTreeReport {
            title: "Photo Tree".to_string(),
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            root_name: inspector::person_label(root, self.session.tree_settings.surname_first),
            generations,
            scene,
            people,
            layout: crate::report::photo_tree::ChartLayout::PhotoTree,
            include_photos: true,
        })
    }

    pub(super) fn open_scrapbook(&mut self) {
        match self
            .app
            .list_albums(self.session.tree_settings.surname_first)
        {
            Ok(albums) => self.reports.scrapbook.open_with(albums),
            Err(error) => self.app.set_status(super::error_status(error)),
        }
    }

    pub(super) fn show_scrapbook_window(&mut self, ctx: &egui::Context) {
        if !self.reports.scrapbook.open {
            return;
        }
        if let Some(ids) = scrapbook_ui::show(ctx, &mut self.reports.scrapbook) {
            match self.build_scrapbook_report(&ids) {
                Ok(report) => self.app.begin_scrapbook_export(report),
                Err(error) => self.app.set_status(super::error_status(error)),
            }
        }
    }

    pub(super) fn build_scrapbook_report(
        &self,
        album_ids: &[String],
    ) -> Result<crate::report::scrapbook::ScrapbookReport, AppError> {
        let albums = self
            .app
            .list_albums(self.session.tree_settings.surname_first)?;
        let selected: std::collections::HashSet<&str> =
            album_ids.iter().map(String::as_str).collect();
        let mut sections = Vec::new();
        for album in albums
            .iter()
            .filter(|album| selected.contains(album.id.as_str()))
        {
            let media = self.app.list_album_media(&album.id)?;
            let photos = media
                .into_iter()
                .map(|media| crate::report::scrapbook::ScrapbookPhoto {
                    path: media.resolved_path,
                    caption: media.caption,
                    format: media.format,
                    missing: media.missing,
                })
                .collect();
            sections.push(crate::report::scrapbook::ScrapbookAlbum {
                name: album.name.clone(),
                description: album.description.clone(),
                person_name: album.person_name.clone(),
                photos,
            });
        }
        if sections.is_empty() {
            return Err(AppError::validation("select at least one album"));
        }
        Ok(crate::report::scrapbook::ScrapbookReport {
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            albums: sections,
        })
    }

    pub(super) fn open_pedigree_chart(&mut self) {
        let root = self.default_report_root();
        self.reports.pedigree_chart.open_with(root);
    }

    pub(super) fn show_pedigree_chart_window(&mut self, ctx: &egui::Context) {
        if !self.reports.pedigree_chart.open {
            return;
        }
        if let Some(event) = pedigree_chart_ui::show(
            ctx,
            &mut self.reports.pedigree_chart,
            &self.session.tree.people,
            self.session.tree_settings.surname_first,
        ) {
            let PedigreeChartEvent {
                root_id,
                generations,
                include_photos,
                svg,
            } = event;
            match self.build_pedigree_report(&root_id, generations, include_photos) {
                Ok(report) => {
                    if svg {
                        self.export_chart_svg(
                            crate::report::pedigree::render_html(&report),
                            |timestamp| {
                                crate::report::pedigree::svg_file_name(&report.root_name, timestamp)
                            },
                        );
                    } else {
                        self.app.begin_pedigree_export(report);
                    }
                }
                Err(error) => self.app.set_status(super::error_status(error)),
            }
        }
    }

    pub(super) fn build_pedigree_report(
        &self,
        root_id: &str,
        generations: usize,
        include_photos: bool,
    ) -> Result<crate::report::pedigree::PedigreeReport, AppError> {
        let root = self
            .session
            .tree
            .people
            .iter()
            .find(|person| person.id == root_id)
            .ok_or_else(|| AppError::validation("root person not found"))?;
        let scene = crate::gui::layout::build_pedigree_scene(
            &self.session.tree,
            root_id,
            generations,
            self.session.tree_settings.surname_first,
        );
        let numbers = crate::model::pedigree::ahnentafel_numbers(&self.session.tree, root_id);
        let portraits = if include_photos {
            self.app.portrait_paths().unwrap_or_default()
        } else {
            HashMap::new()
        };
        let people = scene
            .nodes
            .iter()
            .filter_map(|node| {
                let person = self
                    .session
                    .tree
                    .people
                    .iter()
                    .find(|person| person.id == node.person_id)?;
                let dates = self.session.dates.get(&person.id);
                Some(crate::report::pedigree::PedigreePerson {
                    person_id: person.id.clone(),
                    name: inspector::person_label(person, self.session.tree_settings.surname_first),
                    number: numbers.get(&person.id).copied(),
                    birth: dates
                        .and_then(|dates| dates.birth.clone())
                        .unwrap_or_default(),
                    birth_place: dates
                        .and_then(|dates| dates.birth_place.clone())
                        .unwrap_or_default(),
                    death: dates
                        .and_then(|dates| dates.death.clone())
                        .unwrap_or_default(),
                    death_place: dates
                        .and_then(|dates| dates.death_place.clone())
                        .unwrap_or_default(),
                    photo: portraits.get(&person.id).cloned(),
                })
            })
            .collect();
        Ok(crate::report::pedigree::PedigreeReport {
            title: crate::report::pedigree::TITLE.to_string(),
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            root_name: inspector::person_label(root, self.session.tree_settings.surname_first),
            generations,
            scene,
            people,
            layout: crate::report::photo_tree::ChartLayout::Pedigree,
            include_photos,
        })
    }

    pub(super) fn open_family_sheet(&mut self) {
        self.reports.family_sheet.open_with(self.family_choices());
    }

    pub(super) fn family_choices(&self) -> Vec<FamilyChoice> {
        self.session
            .tree
            .families
            .iter()
            .map(|family| {
                let partners: Vec<String> =
                    [family.husband_id.as_deref(), family.wife_id.as_deref()]
                        .into_iter()
                        .flatten()
                        .filter_map(|id| {
                            self.session
                                .tree
                                .people
                                .iter()
                                .find(|person| person.id == id)
                        })
                        .map(|person| {
                            inspector::person_label(
                                person,
                                self.session.tree_settings.surname_first,
                            )
                        })
                        .collect();
                let label = if partners.is_empty() {
                    "Unnamed family".to_string()
                } else {
                    partners.join(" & ")
                };
                let children = self
                    .session
                    .tree
                    .child_links
                    .iter()
                    .filter(|(family_id, _)| family_id == &family.id)
                    .count();
                let detail = match children {
                    1 => "1 child".to_string(),
                    count => format!("{count} children"),
                };
                FamilyChoice {
                    id: family.id.clone(),
                    label,
                    detail,
                }
            })
            .collect()
    }

    pub(super) fn show_family_sheet_window(&mut self, ctx: &egui::Context) {
        if !self.reports.family_sheet.open {
            return;
        }
        if let Some(family_id) = family_sheet_ui::show(ctx, &mut self.reports.family_sheet) {
            match self.build_family_sheet_report(&family_id) {
                Ok(report) => self.app.begin_family_sheet_export(report),
                Err(error) => self.app.set_status(super::error_status(error)),
            }
        }
    }

    pub(super) fn build_family_sheet_report(
        &self,
        family_id: &str,
    ) -> Result<crate::report::family_group::FamilyGroupSheetReport, AppError> {
        let family = self
            .session
            .tree
            .families
            .iter()
            .find(|family| family.id == family_id)
            .ok_or_else(|| AppError::validation("family not found"))?;
        let portraits = self.app.portrait_paths().unwrap_or_default();
        let husband = family
            .husband_id
            .as_deref()
            .and_then(|id| self.sheet_person("Husband", id, &portraits));
        let wife = family
            .wife_id
            .as_deref()
            .and_then(|id| self.sheet_person("Wife", id, &portraits));
        let family_label = match (&husband, &wife) {
            (Some(husband), Some(wife)) => format!("{} & {}", husband.name, wife.name),
            (Some(husband), None) => husband.name.clone(),
            (None, Some(wife)) => wife.name.clone(),
            (None, None) => "Unnamed family".to_string(),
        };
        let children = self
            .session
            .tree
            .child_links
            .iter()
            .filter(|(candidate, _)| candidate == family_id)
            .filter_map(|(_, child_id)| {
                let person = self
                    .session
                    .tree
                    .people
                    .iter()
                    .find(|person| &person.id == child_id)?;
                let dates = self.session.dates.get(&person.id);
                Some(crate::report::family_group::FamilySheetChild {
                    person_id: person.id.clone(),
                    name: inspector::person_label(person, self.session.tree_settings.surname_first),
                    birth: dates
                        .and_then(|dates| dates.birth.clone())
                        .unwrap_or_default(),
                    birth_place: dates
                        .and_then(|dates| dates.birth_place.clone())
                        .unwrap_or_default(),
                    death: dates
                        .and_then(|dates| dates.death.clone())
                        .unwrap_or_default(),
                    death_place: dates
                        .and_then(|dates| dates.death_place.clone())
                        .unwrap_or_default(),
                })
            })
            .collect();
        let marriage = self.session.marriages.get(family_id);
        Ok(crate::report::family_group::FamilyGroupSheetReport {
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            family_label,
            husband,
            wife,
            marriage_date: marriage
                .and_then(|marriage| marriage.date.clone())
                .unwrap_or_default(),
            marriage_place: marriage
                .and_then(|marriage| marriage.place.clone())
                .unwrap_or_default(),
            children,
        })
    }

    fn sheet_person(
        &self,
        role: &str,
        person_id: &str,
        portraits: &HashMap<String, PathBuf>,
    ) -> Option<crate::report::family_group::FamilySheetPerson> {
        let person = self
            .session
            .tree
            .people
            .iter()
            .find(|person| person.id == person_id)?;
        let dates = self.session.dates.get(person_id);
        let facts = self
            .inspector
            .person_facts
            .get(person_id)
            .map(|facts| {
                facts
                    .iter()
                    .map(|fact| crate::report::family_group::FamilySheetFact {
                        label: fact.label.clone(),
                        date: fact.date.clone().unwrap_or_default(),
                        place: fact.place.clone().unwrap_or_default(),
                        value: fact.value.clone().unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Some(crate::report::family_group::FamilySheetPerson {
            role: role.to_string(),
            person_id: person.id.clone(),
            name: inspector::person_label(person, self.session.tree_settings.surname_first),
            birth: dates
                .and_then(|dates| dates.birth.clone())
                .unwrap_or_default(),
            birth_place: dates
                .and_then(|dates| dates.birth_place.clone())
                .unwrap_or_default(),
            death: dates
                .and_then(|dates| dates.death.clone())
                .unwrap_or_default(),
            death_place: dates
                .and_then(|dates| dates.death_place.clone())
                .unwrap_or_default(),
            parents: self.parent_names(person_id),
            facts,
            photo: portraits.get(person_id).cloned(),
        })
    }

    fn parent_names(&self, person_id: &str) -> Vec<String> {
        let mut names = Vec::new();
        for (family_id, child_id) in &self.session.tree.child_links {
            if child_id != person_id {
                continue;
            }
            let Some(family) = self
                .session
                .tree
                .families
                .iter()
                .find(|family| &family.id == family_id)
            else {
                continue;
            };
            for parent_id in [family.husband_id.as_deref(), family.wife_id.as_deref()]
                .into_iter()
                .flatten()
            {
                let Some(parent) = self
                    .session
                    .tree
                    .people
                    .iter()
                    .find(|person| person.id == parent_id)
                else {
                    continue;
                };
                let name =
                    inspector::person_label(parent, self.session.tree_settings.surname_first);
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        names
    }

    pub(super) fn open_individual_summary(&mut self) {
        let person = self.default_report_root();
        self.reports.individual_summary.open_with(person);
    }

    pub(super) fn show_individual_summary_window(&mut self, ctx: &egui::Context) {
        if !self.reports.individual_summary.open {
            return;
        }
        if let Some(event) = individual_summary_ui::show(
            ctx,
            &mut self.reports.individual_summary,
            &self.session.tree.people,
            self.session.tree_settings.surname_first,
        ) {
            let IndividualSummaryEvent {
                person_id,
                include_notes,
            } = event;
            match self.build_individual_summary_report(&person_id, include_notes) {
                Ok(report) => self.app.begin_individual_summary_export(report),
                Err(error) => self.app.set_status(super::error_status(error)),
            }
        }
    }

    pub(super) fn build_individual_summary_report(
        &self,
        person_id: &str,
        include_notes: bool,
    ) -> Result<crate::report::individual_summary::IndividualSummaryReport, AppError> {
        let person = self
            .session
            .tree
            .people
            .iter()
            .find(|person| person.id == person_id)
            .ok_or_else(|| AppError::validation("person not found"))?;
        let dates = self.session.dates.get(person_id);
        let links = inspector::connections(
            &self.session.tree,
            person_id,
            &self.session.marriages,
            self.session.tree_settings.surname_first,
        );
        let portrait = self
            .app
            .portrait_paths()
            .ok()
            .and_then(|portraits| portraits.get(person_id).cloned());
        let notes = include_notes
            .then(|| {
                self.session
                    .rows
                    .iter()
                    .find(|row| row.id == person_id)
                    .map(|row| row.notes_text.clone())
            })
            .flatten()
            .filter(|notes| !notes.trim().is_empty());
        let facts = self
            .inspector
            .person_facts
            .get(person_id)
            .map(|facts| {
                facts
                    .iter()
                    .map(|fact| crate::report::individual_summary::SummaryFact {
                        label: fact.label.clone(),
                        date: fact.date.clone().unwrap_or_default(),
                        place: fact.place.clone().unwrap_or_default(),
                        value: fact.value.clone().unwrap_or_default(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let relatives = |items: &[inspector::Relative]| {
            items
                .iter()
                .map(|relative| self.summary_relative(relative))
                .collect()
        };
        Ok(crate::report::individual_summary::IndividualSummaryReport {
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            name: inspector::person_label(person, self.session.tree_settings.surname_first),
            photo: portrait,
            birth: dates
                .and_then(|dates| dates.birth.clone())
                .unwrap_or_default(),
            birth_place: dates
                .and_then(|dates| dates.birth_place.clone())
                .unwrap_or_default(),
            death: dates
                .and_then(|dates| dates.death.clone())
                .unwrap_or_default(),
            death_place: dates
                .and_then(|dates| dates.death_place.clone())
                .unwrap_or_default(),
            notes,
            facts,
            parents: relatives(&links.parents),
            spouses: relatives(&links.spouses),
            children: relatives(&links.children),
        })
    }

    fn summary_relative(
        &self,
        relative: &inspector::Relative,
    ) -> crate::report::individual_summary::SummaryRelative {
        let dates = self.session.dates.get(&relative.id);
        crate::report::individual_summary::SummaryRelative {
            name: relative.label.clone(),
            birth: dates
                .and_then(|dates| dates.birth.clone())
                .unwrap_or_default(),
            death: dates
                .and_then(|dates| dates.death.clone())
                .unwrap_or_default(),
            marriage_date: relative
                .marriage
                .as_ref()
                .and_then(|marriage| marriage.date.clone())
                .unwrap_or_default(),
            marriage_place: relative
                .marriage
                .as_ref()
                .and_then(|marriage| marriage.place.clone())
                .unwrap_or_default(),
        }
    }

    pub(super) fn open_individual_list(&mut self) {
        self.watch.mark_dirty();
        self.reports.individual_list.open = true;
    }

    pub(super) fn individual_list_preview(&mut self) -> individual_list_ui::IndividualListPreview {
        let count = self.watch.visible(&self.session.rows).len();
        individual_list_ui::IndividualListPreview {
            count,
            columns: self.visible_people_columns().len(),
            filter: self.individual_list_filter(),
        }
    }

    pub(super) fn show_individual_list_window(&mut self, ctx: &egui::Context) {
        if !self.reports.individual_list.open {
            return;
        }
        let preview = self.individual_list_preview();
        if individual_list_ui::show(ctx, &mut self.reports.individual_list, &preview).is_some() {
            match self.build_individual_list_report() {
                Ok(report) => self.app.begin_individual_list_export(report),
                Err(error) => self.app.set_status(super::error_status(error)),
            }
        }
    }

    pub(super) fn build_individual_list_report(
        &mut self,
    ) -> Result<crate::report::individual_list::IndividualListReport, AppError> {
        let columns = self.visible_people_columns();
        if columns.is_empty() {
            return Err(AppError::validation("enable at least one people column"));
        }
        let headings = columns
            .iter()
            .map(|column| crate::i18n::tr(column.label_key()).to_string())
            .collect();
        let rows = self
            .watch
            .visible(&self.session.rows)
            .into_iter()
            .map(|row| {
                columns
                    .iter()
                    .map(|column| crate::gui::watchlist::cell_value(row, *column))
                    .collect()
            })
            .collect();
        Ok(crate::report::individual_list::IndividualListReport {
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            filter: self.individual_list_filter(),
            columns: headings,
            rows,
        })
    }

    fn visible_people_columns(&self) -> Vec<crate::model::people_columns::PeopleColumn> {
        let mut columns: Vec<_> = self
            .config
            .people_columns
            .iter()
            .filter(|column| column.visible)
            .map(|column| column.column)
            .collect();
        if columns.is_empty() {
            columns = crate::model::people_columns::default_columns()
                .into_iter()
                .filter(|column| column.visible)
                .map(|column| column.column)
                .collect();
        }
        columns
    }

    fn individual_list_filter(&self) -> Vec<String> {
        let mut lines = Vec::new();
        let filter = self.watch.filter.trim();
        if !filter.is_empty() {
            lines.push(format!("Filter: {filter}"));
        }
        if let Some(criteria) = &self.watch.advanced {
            lines.extend(crate::model::person_search::describe_criteria(criteria));
        }
        lines
    }

    pub(super) fn open_ahnentafel_list(&mut self) {
        let root = self.default_report_root();
        self.reports.ahnentafel_list.open_with(root);
    }

    pub(super) fn show_ahnentafel_list_window(&mut self, ctx: &egui::Context) {
        if !self.reports.ahnentafel_list.open {
            return;
        }
        if let Some(event) = ahnentafel_list_ui::show(
            ctx,
            &mut self.reports.ahnentafel_list,
            &self.session.tree.people,
            self.session.tree_settings.surname_first,
        ) {
            match self.build_ahnentafel_list_report(&event.root_id, event.generations) {
                Ok(report) => self.app.begin_ahnentafel_list_export(report),
                Err(error) => self.app.set_status(super::error_status(error)),
            }
        }
    }

    pub(super) fn build_ahnentafel_list_report(
        &self,
        root_id: &str,
        generations: usize,
    ) -> Result<crate::report::ahnentafel_list::AhnentafelListReport, AppError> {
        let root = self
            .session
            .tree
            .people
            .iter()
            .find(|person| person.id == root_id)
            .ok_or_else(|| AppError::validation("root person not found"))?;
        let numbers = crate::model::pedigree::ahnentafel_numbers(&self.session.tree, root_id);
        let limit = 1u32.checked_shl(generations as u32).unwrap_or(u32::MAX);
        let mut entries: Vec<_> = self
            .session
            .tree
            .people
            .iter()
            .filter_map(|person| {
                let number = *numbers.get(&person.id)?;
                if number >= limit {
                    return None;
                }
                let dates = self.session.dates.get(&person.id);
                Some(crate::report::ahnentafel_list::AhnentafelEntry {
                    number,
                    generation: (u32::BITS - number.leading_zeros()) as usize,
                    name: inspector::person_label(person, self.session.tree_settings.surname_first),
                    birth: dates
                        .and_then(|dates| dates.birth.clone())
                        .unwrap_or_default(),
                    birth_place: dates
                        .and_then(|dates| dates.birth_place.clone())
                        .unwrap_or_default(),
                    death: dates
                        .and_then(|dates| dates.death.clone())
                        .unwrap_or_default(),
                    death_place: dates
                        .and_then(|dates| dates.death_place.clone())
                        .unwrap_or_default(),
                    marriages: self.list_marriages(&person.id),
                })
            })
            .collect();
        entries.sort_by_key(|entry| entry.number);
        Ok(crate::report::ahnentafel_list::AhnentafelListReport {
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            root_name: inspector::person_label(root, self.session.tree_settings.surname_first),
            generations,
            entries,
        })
    }

    pub(super) fn open_descendant_list(&mut self) {
        let root = self.default_report_root();
        self.reports.descendant_list.open_with(root);
    }

    pub(super) fn show_descendant_list_window(&mut self, ctx: &egui::Context) {
        if !self.reports.descendant_list.open {
            return;
        }
        let targets: Vec<crate::db::Person> = if self.reports.descendant_list.mode
            == crate::report::descendant_list::DescendantListMode::Direct
        {
            self.reports
                .descendant_list
                .root_id
                .as_deref()
                .map(|root_id| {
                    crate::model::descendant_list::descendant_targets(&self.session.tree, root_id)
                        .into_iter()
                        .filter_map(|id| {
                            self.session
                                .tree
                                .people
                                .iter()
                                .find(|person| person.id == id)
                                .cloned()
                        })
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        if let Some(event) = descendant_list_ui::show(
            ctx,
            &mut self.reports.descendant_list,
            &self.session.tree.people,
            &targets,
            self.session.tree_settings.surname_first,
        ) {
            let DescendantListEvent {
                root_id,
                generations,
                mode,
                numbering,
                target_id,
            } = event;
            match self.build_descendant_list_report(
                &root_id,
                generations,
                mode,
                numbering,
                target_id.as_deref(),
            ) {
                Ok(report) => self.app.begin_descendant_list_export(report),
                Err(error) => self.app.set_status(super::error_status(error)),
            }
        }
    }

    pub(super) fn build_descendant_list_report(
        &self,
        root_id: &str,
        generations: usize,
        mode: crate::report::descendant_list::DescendantListMode,
        numbering: crate::model::descendant_list::DescendantNumbering,
        target_id: Option<&str>,
    ) -> Result<crate::report::descendant_list::DescendantListReport, AppError> {
        use crate::report::descendant_list::DescendantListMode;
        let root = self
            .session
            .tree
            .people
            .iter()
            .find(|person| person.id == root_id)
            .ok_or_else(|| AppError::validation("root person not found"))?;
        let numbers = match mode {
            DescendantListMode::Indented => crate::model::descendant_list::descendant_entries(
                &self.session.tree,
                root_id,
                generations,
                numbering,
            ),
            DescendantListMode::Direct => {
                let target_id =
                    target_id.ok_or_else(|| AppError::validation("select a descendant"))?;
                crate::model::descendant_list::direct_line(
                    &self.session.tree,
                    root_id,
                    target_id,
                    numbering,
                )
                .ok_or_else(|| {
                    AppError::validation("selected person is not a descendant of the root")
                })?
            }
        };
        let target_name = (mode == DescendantListMode::Direct)
            .then(|| {
                target_id
                    .and_then(|id| {
                        self.session
                            .tree
                            .people
                            .iter()
                            .find(|person| person.id == id)
                    })
                    .map(|person| {
                        inspector::person_label(person, self.session.tree_settings.surname_first)
                    })
            })
            .flatten();
        let entries = numbers
            .into_iter()
            .filter_map(|entry| {
                let person = self
                    .session
                    .tree
                    .people
                    .iter()
                    .find(|person| person.id == entry.person_id)?;
                let dates = self.session.dates.get(&person.id);
                Some(crate::report::descendant_list::DescendantEntry {
                    number: entry.number,
                    depth: entry.depth,
                    name: inspector::person_label(person, self.session.tree_settings.surname_first),
                    birth: dates
                        .and_then(|dates| dates.birth.clone())
                        .unwrap_or_default(),
                    birth_place: dates
                        .and_then(|dates| dates.birth_place.clone())
                        .unwrap_or_default(),
                    death: dates
                        .and_then(|dates| dates.death.clone())
                        .unwrap_or_default(),
                    death_place: dates
                        .and_then(|dates| dates.death_place.clone())
                        .unwrap_or_default(),
                    marriages: self.list_marriages(&person.id),
                })
            })
            .collect();
        Ok(crate::report::descendant_list::DescendantListReport {
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            root_name: inspector::person_label(root, self.session.tree_settings.surname_first),
            target_name,
            generations,
            mode,
            numbering,
            entries,
        })
    }

    /// Marriage lines for list reports: one per spouse family.
    fn list_marriages(&self, person_id: &str) -> Vec<crate::report::list_entry::ListMarriage> {
        let mut marriages = Vec::new();
        for family in &self.session.tree.families {
            let is_spouse = family.husband_id.as_deref() == Some(person_id)
                || family.wife_id.as_deref() == Some(person_id);
            if !is_spouse {
                continue;
            }
            let other_id = if family.husband_id.as_deref() == Some(person_id) {
                family.wife_id.as_deref()
            } else {
                family.husband_id.as_deref()
            };
            let Some(spouse) = other_id.and_then(|id| {
                self.session
                    .tree
                    .people
                    .iter()
                    .find(|person| person.id == id)
                    .map(|person| {
                        inspector::person_label(person, self.session.tree_settings.surname_first)
                    })
            }) else {
                continue;
            };
            let info = self.session.marriages.get(&family.id);
            marriages.push(crate::report::list_entry::ListMarriage {
                spouse,
                date: info.and_then(|info| info.date.clone()).unwrap_or_default(),
                place: info.and_then(|info| info.place.clone()).unwrap_or_default(),
            });
        }
        marriages
    }

    pub(super) fn open_kinship_report(&mut self) {
        let subject = self.default_report_root();
        self.reports.kinship_report.open_with(subject);
    }

    pub(super) fn show_kinship_report_window(&mut self, ctx: &egui::Context) {
        if !self.reports.kinship_report.open {
            return;
        }
        if let Some(event) = kinship_report_ui::show(
            ctx,
            &mut self.reports.kinship_report,
            &self.session.tree.people,
            self.session.tree_settings.surname_first,
        ) {
            match self.build_kinship_report(&event.subject_id, event.only_relatives) {
                Ok(report) => self.app.begin_kinship_report_export(report),
                Err(error) => self.app.set_status(super::error_status(error)),
            }
        }
    }

    pub(super) fn build_kinship_report(
        &self,
        subject_id: &str,
        only_relatives: bool,
    ) -> Result<crate::report::kinship::KinshipReport, AppError> {
        let subject = self
            .session
            .tree
            .people
            .iter()
            .find(|person| person.id == subject_id)
            .ok_or_else(|| AppError::validation("subject person not found"))?;
        let mut rows: Vec<(bool, String, crate::report::kinship::KinshipRow)> = Vec::new();
        for person in &self.session.tree.people {
            if person.id == subject_id {
                continue;
            }
            let Some(kinship) = crate::model::relationship::relationship_to_root(
                &self.session.tree,
                subject_id,
                &person.id,
            ) else {
                continue;
            };
            let unrelated = matches!(kinship, crate::model::relationship::Kinship::Unrelated);
            if only_relatives && unrelated {
                continue;
            }
            let relationship = kinship.label();
            let dates = self.session.dates.get(&person.id);
            rows.push((
                unrelated,
                relationship.clone(),
                crate::report::kinship::KinshipRow {
                    name: inspector::person_label(person, self.session.tree_settings.surname_first),
                    relationship,
                    birth: dates
                        .and_then(|dates| dates.birth.clone())
                        .unwrap_or_default(),
                    birth_place: dates
                        .and_then(|dates| dates.birth_place.clone())
                        .unwrap_or_default(),
                    death: dates
                        .and_then(|dates| dates.death.clone())
                        .unwrap_or_default(),
                    death_place: dates
                        .and_then(|dates| dates.death_place.clone())
                        .unwrap_or_default(),
                },
            ));
        }
        rows.sort_by(|left, right| {
            left.0
                .cmp(&right.0)
                .then_with(|| left.1.to_lowercase().cmp(&right.1.to_lowercase()))
                .then_with(|| left.2.name.to_lowercase().cmp(&right.2.name.to_lowercase()))
        });
        Ok(crate::report::kinship::KinshipReport {
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            subject_name: inspector::person_label(
                subject,
                self.session.tree_settings.surname_first,
            ),
            only_relatives,
            rows: rows.into_iter().map(|(_, _, row)| row).collect(),
        })
    }

    pub(super) fn build_relationship_report(
        &self,
        from_id: &str,
        to_id: &str,
    ) -> Result<crate::report::relationship::RelationshipReport, AppError> {
        use crate::model::relationship::PathKind;
        let from = self
            .session
            .tree
            .people
            .iter()
            .find(|person| person.id == from_id)
            .ok_or_else(|| AppError::validation("first person not found"))?;
        let to = self
            .session
            .tree
            .people
            .iter()
            .find(|person| person.id == to_id)
            .ok_or_else(|| AppError::validation("second person not found"))?;
        let result =
            crate::model::relationship::relationship_between(&self.session.tree, from_id, to_id)
                .ok_or_else(|| AppError::validation("no relationship result"))?;
        let hops = result
            .path
            .iter()
            .map(|step| crate::report::relationship::RelationshipHop {
                relation: crate::i18n::tr(match step.kind {
                    PathKind::Parent => "calculator.parent_step",
                    PathKind::Child => "calculator.child_step",
                    PathKind::Spouse => "calculator.spouse_step",
                })
                .to_string(),
                person: self
                    .session
                    .tree
                    .people
                    .iter()
                    .find(|person| person.id == step.to_person_id)
                    .map(|person| {
                        inspector::person_label(person, self.session.tree_settings.surname_first)
                    })
                    .unwrap_or_default(),
            })
            .collect();
        let common_ancestor = result
            .common_ancestor
            .as_deref()
            .and_then(|id| {
                self.session
                    .tree
                    .people
                    .iter()
                    .find(|person| person.id == id)
            })
            .map(|person| {
                inspector::person_label(person, self.session.tree_settings.surname_first)
            });
        Ok(crate::report::relationship::RelationshipReport {
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            from_name: inspector::person_label(from, self.session.tree_settings.surname_first),
            to_name: inspector::person_label(to, self.session.tree_settings.surname_first),
            kinship: result.kinship.label(),
            common_ancestor,
            hops,
        })
    }

    pub(super) fn open_calendar_report(&mut self) {
        self.reports.calendar_report.open_with();
    }

    pub(super) fn show_calendar_report_window(&mut self, ctx: &egui::Context) {
        if !self.reports.calendar_report.open {
            return;
        }
        if let Some(event) = calendar_report_ui::show(ctx, &mut self.reports.calendar_report) {
            match self.build_calendar_report(event.mode, event.year, event.orientation) {
                Ok(report) => self.app.begin_calendar_report_export(report),
                Err(error) => self.app.set_status(super::error_status(error)),
            }
        }
    }

    pub(super) fn build_calendar_report(
        &self,
        mode: crate::report::calendar::CalendarMode,
        year: i32,
        orientation: crate::report::calendar::CalendarOrientation,
    ) -> Result<crate::report::calendar::CalendarReport, AppError> {
        let today = crate::model::date_calc::to_naive(&crate::model::date_calc::today())
            .ok_or_else(|| AppError::validation("today is out of range"))?;
        self.build_calendar_report_at(mode, year, today, orientation)
    }

    pub(super) fn build_calendar_report_at(
        &self,
        mode: crate::report::calendar::CalendarMode,
        year: i32,
        today: chrono::NaiveDate,
        orientation: crate::report::calendar::CalendarOrientation,
    ) -> Result<crate::report::calendar::CalendarReport, AppError> {
        use crate::model::calendar::{CalendarEventKind, upcoming};
        use crate::report::calendar::{CalendarEntry, CalendarMode};
        let events = self.calendar_events();
        let range_label = match mode {
            CalendarMode::Year => format!("Year {year}"),
            _ => format!(
                "Upcoming 12 months from {}",
                crate::model::date::format_parts(crate::model::date_calc::from_naive(today))
            ),
        };
        let (entries, year_events) = match mode {
            CalendarMode::Birthdays | CalendarMode::Anniversaries => {
                let kind = match mode {
                    CalendarMode::Birthdays => CalendarEventKind::Birth,
                    _ => CalendarEventKind::Marriage,
                };
                let filtered: Vec<_> = events
                    .into_iter()
                    .filter(|event| event.kind == kind)
                    .collect();
                let entries = upcoming(&filtered, today, 12)
                    .into_iter()
                    .filter_map(|(occurrence, index)| {
                        let event = filtered.get(index)?;
                        Some(CalendarEntry {
                            date: crate::model::date::format_parts(
                                crate::model::date_calc::from_naive(occurrence),
                            ),
                            names: event.people.join(" & "),
                            years: Some(event.years_at(occurrence)),
                            place: event.place.clone(),
                        })
                    })
                    .collect();
                (entries, Vec::new())
            }
            CalendarMode::Year => {
                let mut year_events: Vec<_> = events
                    .into_iter()
                    .filter(|event| event.year <= year)
                    .collect();
                year_events.sort_by(|left, right| {
                    left.month
                        .cmp(&right.month)
                        .then_with(|| left.day.cmp(&right.day))
                        .then_with(|| left.kind.rank().cmp(&right.kind.rank()))
                        .then_with(|| {
                            left.people
                                .join(" ")
                                .to_lowercase()
                                .cmp(&right.people.join(" ").to_lowercase())
                        })
                });
                (Vec::new(), year_events)
            }
        };
        Ok(crate::report::calendar::CalendarReport {
            mode,
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            range_label,
            year: (mode == CalendarMode::Year).then_some(year),
            orientation,
            entries,
            events: year_events,
        })
    }

    fn calendar_events(&self) -> Vec<crate::model::calendar::CalendarEvent> {
        use crate::model::calendar::{CalendarEvent, CalendarEventKind};
        let mut events = Vec::new();
        for person in &self.session.tree.people {
            let name = inspector::person_label(person, self.session.tree_settings.surname_first);
            let dates = self.session.dates.get(&person.id);
            if let Some(parts) = dates
                .and_then(|dates| dates.birth.as_deref())
                .and_then(exact_calendar_date)
            {
                events.push(CalendarEvent {
                    kind: CalendarEventKind::Birth,
                    month: parts.month.unwrap_or(1),
                    day: parts.day.unwrap_or(1),
                    year: parts.year,
                    people: vec![name.clone()],
                    place: dates
                        .and_then(|dates| dates.birth_place.clone())
                        .unwrap_or_default(),
                });
            }
            if let Some(parts) = dates
                .and_then(|dates| dates.death.as_deref())
                .and_then(exact_calendar_date)
            {
                events.push(CalendarEvent {
                    kind: CalendarEventKind::Death,
                    month: parts.month.unwrap_or(1),
                    day: parts.day.unwrap_or(1),
                    year: parts.year,
                    people: vec![name],
                    place: dates
                        .and_then(|dates| dates.death_place.clone())
                        .unwrap_or_default(),
                });
            }
        }
        for family in &self.session.tree.families {
            let Some(info) = self.session.marriages.get(&family.id) else {
                continue;
            };
            let Some(parts) = info.date.as_deref().and_then(exact_calendar_date) else {
                continue;
            };
            let people: Vec<String> = [family.husband_id.as_deref(), family.wife_id.as_deref()]
                .into_iter()
                .flatten()
                .filter_map(|id| {
                    self.session
                        .tree
                        .people
                        .iter()
                        .find(|person| person.id == id)
                })
                .map(|person| {
                    inspector::person_label(person, self.session.tree_settings.surname_first)
                })
                .collect();
            if people.is_empty() {
                continue;
            }
            events.push(CalendarEvent {
                kind: CalendarEventKind::Marriage,
                month: parts.month.unwrap_or(1),
                day: parts.day.unwrap_or(1),
                year: parts.year,
                people,
                place: info.place.clone().unwrap_or_default(),
            });
        }
        events
    }

    pub(super) fn open_timeline(&mut self) {
        let groups = self.app.list_groups().unwrap_or_else(|error| {
            self.app.set_status(super::error_status(error));
            Vec::new()
        });
        let person = self.default_report_root();
        self.reports.timeline.open_with(person, groups);
    }

    pub(super) fn show_timeline_window(&mut self, ctx: &egui::Context) {
        if !self.reports.timeline.open {
            return;
        }
        if let Some(event) = timeline_ui::show(
            ctx,
            &mut self.reports.timeline,
            &self.session.tree.people,
            self.session.tree_settings.surname_first,
        ) {
            match self.build_timeline_report(
                event.mode,
                event.person_id.as_deref(),
                event.group_id.as_deref(),
            ) {
                Ok(report) => self.app.begin_timeline_export(report),
                Err(error) => self.app.set_status(super::error_status(error)),
            }
        }
    }

    pub(super) fn build_timeline_report(
        &self,
        mode: crate::report::timeline::TimelineMode,
        person_id: Option<&str>,
        group_id: Option<&str>,
    ) -> Result<crate::report::timeline::TimelineReport, AppError> {
        use crate::report::timeline::TimelineMode;
        let (subject_name, member_ids) = match mode {
            TimelineMode::Person => {
                let person_id = person_id.ok_or_else(|| AppError::validation("select a person"))?;
                let person = self
                    .session
                    .tree
                    .people
                    .iter()
                    .find(|person| person.id == person_id)
                    .ok_or_else(|| AppError::validation("person not found"))?;
                (
                    inspector::person_label(person, self.session.tree_settings.surname_first),
                    vec![person.id.clone()],
                )
            }
            TimelineMode::Group => {
                let group_id = group_id.ok_or_else(|| AppError::validation("select a group"))?;
                let groups = self.app.list_groups()?;
                let group = groups
                    .iter()
                    .find(|group| group.id == group_id)
                    .ok_or_else(|| AppError::validation("group not found"))?;
                let member_ids = match &group.rule {
                    Some(rule) => crate::gui::groups::rule_members(&self.session.rows, rule)
                        .into_iter()
                        .map(|member| member.person_id)
                        .collect(),
                    None => self
                        .app
                        .list_group_members(&group.id, self.session.tree_settings.surname_first)?
                        .into_iter()
                        .map(|member| member.person_id)
                        .collect(),
                };
                (group.name.clone(), member_ids)
            }
        };
        Ok(crate::report::timeline::TimelineReport {
            mode,
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            subject_name,
            entries: self.timeline_entries(&member_ids, mode),
        })
    }

    fn timeline_entries(
        &self,
        member_ids: &[String],
        mode: crate::report::timeline::TimelineMode,
    ) -> Vec<crate::report::timeline::TimelineEntry> {
        use crate::report::timeline::{TimelineEntry, TimelineMode};
        let merge = mode == TimelineMode::Group;
        let mut entries = Vec::new();
        let mut index = HashMap::new();
        for person_id in member_ids {
            let Some(person) = self
                .session
                .tree
                .people
                .iter()
                .find(|person| person.id == *person_id)
            else {
                continue;
            };
            let name = inspector::person_label(person, self.session.tree_settings.surname_first);
            let dates = self.session.dates.get(person_id);
            let birth = dates.and_then(|dates| dates.birth.clone());
            if let Some(date) = dates.and_then(|dates| dates.birth.clone()) {
                push_timeline(
                    &mut entries,
                    &mut index,
                    format!("birth:{person_id}"),
                    TimelineEntry {
                        date,
                        person: name.clone(),
                        event: "Birth".to_string(),
                        detail: String::new(),
                        place: dates
                            .and_then(|dates| dates.birth_place.clone())
                            .unwrap_or_default(),
                        age: None,
                    },
                    merge,
                );
            }
            if let Some(date) = dates.and_then(|dates| dates.death.clone()) {
                push_timeline(
                    &mut entries,
                    &mut index,
                    format!("death:{person_id}"),
                    TimelineEntry {
                        age: timeline_age(birth.as_deref(), &date),
                        date,
                        person: name.clone(),
                        event: "Death".to_string(),
                        detail: String::new(),
                        place: dates
                            .and_then(|dates| dates.death_place.clone())
                            .unwrap_or_default(),
                    },
                    merge,
                );
            }
            for family in &self.session.tree.families {
                let is_spouse = family.husband_id.as_deref() == Some(person_id.as_str())
                    || family.wife_id.as_deref() == Some(person_id.as_str());
                if !is_spouse {
                    continue;
                }
                let other_id = if family.husband_id.as_deref() == Some(person_id.as_str()) {
                    family.wife_id.as_deref()
                } else {
                    family.husband_id.as_deref()
                };
                let spouse = other_id
                    .and_then(|id| {
                        self.session
                            .tree
                            .people
                            .iter()
                            .find(|person| person.id == id)
                            .map(|person| {
                                inspector::person_label(
                                    person,
                                    self.session.tree_settings.surname_first,
                                )
                            })
                    })
                    .unwrap_or_default();
                let info = self.session.marriages.get(&family.id);
                let date = info.and_then(|info| info.date.clone()).unwrap_or_default();
                let detail = if spouse.is_empty() {
                    String::new()
                } else {
                    format!("Spouse: {spouse}")
                };
                push_timeline(
                    &mut entries,
                    &mut index,
                    format!("family:{}", family.id),
                    TimelineEntry {
                        age: timeline_age(birth.as_deref(), &date),
                        date,
                        person: name.clone(),
                        event: "Marriage".to_string(),
                        detail,
                        place: info.and_then(|info| info.place.clone()).unwrap_or_default(),
                    },
                    merge,
                );
            }
            for fact in self
                .inspector
                .person_facts
                .get(person_id)
                .into_iter()
                .flatten()
            {
                let date = fact.date.clone().unwrap_or_default();
                push_timeline(
                    &mut entries,
                    &mut index,
                    format!("event:{}", fact.event_id),
                    TimelineEntry {
                        age: timeline_age(birth.as_deref(), &date),
                        date,
                        person: name.clone(),
                        event: fact.label.clone(),
                        detail: fact_detail(fact),
                        place: fact.place.clone().unwrap_or_default(),
                    },
                    merge,
                );
            }
        }
        entries.sort_by(|left, right| {
            let left_key = crate::model::timeline::date_sort_key(&left.date);
            let right_key = crate::model::timeline::date_sort_key(&right.date);
            match (left_key, right_key) {
                (Some(left_key), Some(right_key)) => left_key.cmp(&right_key),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            }
            .then_with(|| left.event.to_lowercase().cmp(&right.event.to_lowercase()))
            .then_with(|| left.person.to_lowercase().cmp(&right.person.to_lowercase()))
        });
        entries
    }

    pub(super) fn open_administrative_lists(&mut self) {
        self.reports.administrative_lists.open_with();
    }

    pub(super) fn show_administrative_lists_window(&mut self, ctx: &egui::Context) {
        if !self.reports.administrative_lists.open {
            return;
        }
        if let Some(mode) =
            administrative_lists_ui::show(ctx, &mut self.reports.administrative_lists)
        {
            match self.build_administrative_report(mode) {
                Ok(report) => self.app.begin_administrative_list_export(report),
                Err(error) => self.app.set_status(super::error_status(error)),
            }
        }
    }

    pub(super) fn build_administrative_report(
        &self,
        mode: crate::report::administrative::AdministrativeMode,
    ) -> Result<crate::report::administrative::AdministrativeReport, AppError> {
        use crate::report::administrative::AdministrativeReport;
        let tree_name = self.tree_name();
        let generated_at =
            crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string());
        match mode {
            crate::report::administrative::AdministrativeMode::Places => {
                let rows = self
                    .app
                    .list_places()?
                    .into_iter()
                    .map(|place| crate::report::administrative::PlaceRow {
                        name: place.name,
                        events: place.event_count,
                        coordinates: coordinates_text(place.latitude, place.longitude),
                    })
                    .collect();
                Ok(AdministrativeReport::Places {
                    tree_name,
                    generated_at,
                    rows,
                })
            }
            crate::report::administrative::AdministrativeMode::Sources => {
                let rows = self
                    .app
                    .list_source_overviews()?
                    .into_iter()
                    .map(|source| crate::report::administrative::SourceRow {
                        title: source.title,
                        author: source.author.unwrap_or_default(),
                        publication: source.publication.unwrap_or_default(),
                        citations: source.citation_count,
                        repositories: source.repositories,
                    })
                    .collect();
                Ok(AdministrativeReport::Sources {
                    tree_name,
                    generated_at,
                    rows,
                })
            }
            crate::report::administrative::AdministrativeMode::Repositories => {
                let rows = self
                    .app
                    .list_repositories()?
                    .into_iter()
                    .map(|repository| crate::report::administrative::RepositoryRow {
                        name: repository.name,
                        address: repository.address.unwrap_or_default(),
                        sources: repository.source_count,
                    })
                    .collect();
                Ok(AdministrativeReport::Repositories {
                    tree_name,
                    generated_at,
                    rows,
                })
            }
            crate::report::administrative::AdministrativeMode::Statistics => {
                let stats = self.app.tree_statistics()?;
                Ok(AdministrativeReport::Statistics {
                    tree_name,
                    generated_at,
                    sections: self.statistics_sections(&stats),
                })
            }
        }
    }

    fn statistics_sections(
        &self,
        stats: &crate::db::statistics::TreeStatistics,
    ) -> Vec<crate::report::administrative::StatisticSection> {
        use crate::report::administrative::{StatisticRow, StatisticSection};
        let metric = |label: &str, value: i64| StatisticRow {
            label: label.to_string(),
            value: value.to_string(),
        };
        let records = StatisticSection {
            title: "Records".to_string(),
            rows: vec![
                metric("People", stats.people),
                metric("Families", stats.families),
                metric("Child links", stats.children),
                metric("Events", stats.events),
                metric("Places", stats.places),
                metric("Sources", stats.sources),
                metric("Citations", stats.citations),
                metric("Repositories", stats.repositories),
                metric("Media", stats.media),
                metric("Notes", stats.notes),
                metric("Tasks", stats.tasks),
                metric("Groups", stats.groups),
                metric("Labels", stats.labels),
                metric("Albums", stats.albums),
                metric("Associations", stats.associations),
                metric("Bookmarks", stats.bookmarks),
            ],
        };

        let mut males = 0i64;
        let mut females = 0i64;
        let mut unknown = 0i64;
        let mut birth_date = 0i64;
        let mut birth_place = 0i64;
        let mut death_date = 0i64;
        let mut death_place = 0i64;
        let mut no_parents = 0i64;
        let mut no_spouses = 0i64;
        let mut no_children = 0i64;
        let parented: std::collections::HashSet<&str> = self
            .session
            .tree
            .child_links
            .iter()
            .map(|(_, child)| child.as_str())
            .collect();
        let mut spoused: std::collections::HashSet<&str> = std::collections::HashSet::new();
        let mut with_children: std::collections::HashSet<&str> = std::collections::HashSet::new();
        for family in &self.session.tree.families {
            for spouse in [family.husband_id.as_deref(), family.wife_id.as_deref()]
                .into_iter()
                .flatten()
            {
                spoused.insert(spouse);
            }
        }
        for (family_id, _) in &self.session.tree.child_links {
            let Some(family) = self
                .session
                .tree
                .families
                .iter()
                .find(|family| &family.id == family_id)
            else {
                continue;
            };
            for spouse in [family.husband_id.as_deref(), family.wife_id.as_deref()]
                .into_iter()
                .flatten()
            {
                with_children.insert(spouse);
            }
        }
        for person in &self.session.tree.people {
            match person.gender.as_str() {
                "M" => males += 1,
                "F" => females += 1,
                _ => unknown += 1,
            }
            let dates = self.session.dates.get(&person.id);
            if dates
                .and_then(|dates| dates.birth.as_deref())
                .is_some_and(|value| !value.trim().is_empty())
            {
                birth_date += 1;
            }
            if dates
                .and_then(|dates| dates.birth_place.as_deref())
                .is_some_and(|value| !value.trim().is_empty())
            {
                birth_place += 1;
            }
            if dates
                .and_then(|dates| dates.death.as_deref())
                .is_some_and(|value| !value.trim().is_empty())
            {
                death_date += 1;
            }
            if dates
                .and_then(|dates| dates.death_place.as_deref())
                .is_some_and(|value| !value.trim().is_empty())
            {
                death_place += 1;
            }
            if !parented.contains(person.id.as_str()) {
                no_parents += 1;
            }
            if !spoused.contains(person.id.as_str()) {
                no_spouses += 1;
            }
            if !with_children.contains(person.id.as_str()) {
                no_children += 1;
            }
        }
        let people = StatisticSection {
            title: "People".to_string(),
            rows: vec![
                metric("Total people", stats.people),
                metric("Male", males),
                metric("Female", females),
                metric("Unknown gender", unknown),
                metric("With birth date", birth_date),
                metric("With birth place", birth_place),
                metric("With death date", death_date),
                metric("With death place", death_place),
                metric("Without parents", no_parents),
                metric("Without spouse", no_spouses),
                metric("Without children", no_children),
            ],
        };
        let event_types = StatisticSection {
            title: "Event types".to_string(),
            rows: stats
                .event_types
                .iter()
                .map(|(label, count)| StatisticRow {
                    label: label.clone(),
                    value: count.to_string(),
                })
                .collect(),
        };
        vec![records, people, event_types]
    }

    pub(super) fn open_cleanup_reports(&mut self) {
        self.reports.cleanup_report.open_with();
    }

    pub(super) fn show_cleanup_report_window(&mut self, ctx: &egui::Context) {
        if !self.reports.cleanup_report.open {
            return;
        }
        if let Some(mode) = cleanup_report_ui::show(ctx, &mut self.reports.cleanup_report) {
            match self.build_cleanup_report(mode) {
                Ok(report) => self.app.begin_cleanup_report_export(report),
                Err(error) => self.app.set_status(super::error_status(error)),
            }
        }
    }

    pub(super) fn open_audit_report(&mut self) {
        self.reports.audit_report.open = true;
        self.reload_audit_report();
    }

    pub(super) fn show_audit_report(&mut self, ctx: &egui::Context) {
        if !self.reports.audit_report.open {
            return;
        }
        match audit_report_ui::show(ctx, &mut self.reports.audit_report) {
            Some(AuditReportEvent::Apply(filter)) => self.load_audit_report(filter),
            Some(AuditReportEvent::Export(filter, format)) => {
                let tree_name = self.tree_name();
                self.app.begin_audit_log_export(filter, tree_name, format);
            }
            None => {}
        }
    }

    fn reload_audit_report(&mut self) {
        match self.reports.audit_report.filter() {
            Ok(filter) => self.load_audit_report(filter),
            Err(error) => self.reports.audit_report.error = Some(error.to_string()),
        }
    }

    fn load_audit_report(&mut self, filter: AuditFilter) {
        match self
            .app
            .load_audit_logs(&filter, crate::gui::audit_report::preview_limit())
        {
            Ok((rows, total)) => {
                self.reports.audit_report.rows = rows;
                self.reports.audit_report.total = total;
                self.reports.audit_report.error = None;
            }
            Err(error) => self.reports.audit_report.error = Some(super::error_text(&error)),
        }
    }

    pub(super) fn build_cleanup_report(
        &self,
        mode: crate::report::cleanup::CleanupMode,
    ) -> Result<crate::report::cleanup::CleanupReport, AppError> {
        use crate::report::cleanup::{CleanupMode, CleanupReport};
        let tree_name = self.tree_name();
        let generated_at =
            crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string());
        match mode {
            CleanupMode::Duplicates => {
                let rows = crate::model::duplicates::find_all_duplicates(
                    &self.session.tree,
                    &self.session.dates,
                )
                .into_iter()
                .map(|pair| {
                    let (first_name, first_vitals) = self.cleanup_person(&pair.first_id);
                    let (second_name, second_vitals) = self.cleanup_person(&pair.second_id);
                    crate::report::cleanup::DuplicateRow {
                        first_name,
                        first_vitals,
                        second_name,
                        second_vitals,
                        score: pair.score,
                        reasons: pair
                            .reasons
                            .iter()
                            .map(|reason| reason.label())
                            .collect::<Vec<_>>()
                            .join(", "),
                    }
                })
                .collect();
                Ok(CleanupReport::Duplicates {
                    tree_name,
                    generated_at,
                    rows,
                })
            }
            CleanupMode::MissingInformation => {
                let dismissed = self.app.list_problem_dismissals()?;
                let alerts = crate::model::problems::detect(
                    &self.session.tree,
                    &self.session.dates,
                    &self.session.marriages,
                );
                let mut rows: Vec<(
                    crate::model::problems::ProblemSeverity,
                    String,
                    crate::report::cleanup::MissingRow,
                )> = alerts
                    .into_iter()
                    .filter(|alert| !dismissed.contains(&alert.key))
                    .map(|alert| {
                        let person = self
                            .session
                            .tree
                            .people
                            .iter()
                            .find(|person| person.id == alert.person_id)
                            .map(|person| {
                                inspector::person_label(
                                    person,
                                    self.session.tree_settings.surname_first,
                                )
                            })
                            .unwrap_or_default();
                        let related = alert
                            .related_person_id
                            .as_deref()
                            .and_then(|id| {
                                self.session
                                    .tree
                                    .people
                                    .iter()
                                    .find(|person| person.id == id)
                            })
                            .map(|person| {
                                inspector::person_label(
                                    person,
                                    self.session.tree_settings.surname_first,
                                )
                            })
                            .unwrap_or_default();
                        (
                            alert.severity,
                            person.to_lowercase(),
                            crate::report::cleanup::MissingRow {
                                person,
                                problem: crate::i18n::tr(alert.kind.label_key()).to_string(),
                                severity: crate::i18n::tr(alert.severity.label_key()).to_string(),
                                details: alert.details.join(" \u{00b7} "),
                                related,
                            },
                        )
                    })
                    .collect();
                rows.sort_by(|left, right| {
                    left.0
                        .cmp(&right.0)
                        .then_with(|| left.1.cmp(&right.1))
                        .then_with(|| left.2.problem.cmp(&right.2.problem))
                });
                Ok(CleanupReport::MissingInformation {
                    tree_name,
                    generated_at,
                    rows: rows.into_iter().map(|(_, _, row)| row).collect(),
                })
            }
        }
    }

    fn cleanup_person(&self, person_id: &str) -> (String, String) {
        let Some(person) = self
            .session
            .tree
            .people
            .iter()
            .find(|person| person.id == person_id)
        else {
            return (String::new(), String::new());
        };
        let name = inspector::person_label(person, self.session.tree_settings.surname_first);
        let dates = self.session.dates.get(person_id);
        let mut parts = Vec::new();
        if let Some(date) = dates.and_then(|dates| dates.birth.as_deref()) {
            let place = dates
                .and_then(|dates| dates.birth_place.as_deref())
                .unwrap_or_default();
            parts.push(format!(
                "b. {}",
                crate::report::list_entry::event_cell(date, place)
            ));
        }
        if let Some(date) = dates.and_then(|dates| dates.death.as_deref()) {
            let place = dates
                .and_then(|dates| dates.death_place.as_deref())
                .unwrap_or_default();
            parts.push(format!(
                "d. {}",
                crate::report::list_entry::event_cell(date, place)
            ));
        }
        (name, parts.join(" \u{00b7} "))
    }

    pub(super) fn open_fan_chart(&mut self) {
        let root = self.default_report_root();
        self.reports.fan_chart.open_with(root);
    }

    pub(super) fn show_fan_chart_window(&mut self, ctx: &egui::Context) {
        if !self.reports.fan_chart.open {
            return;
        }
        if let Some(event) = fan_chart_ui::show(
            ctx,
            &mut self.reports.fan_chart,
            &self.session.tree.people,
            self.session.tree_settings.surname_first,
        ) {
            match self.build_fan_chart_report(
                &event.root_id,
                event.generations,
                event.span_degrees,
                event.start_angle,
            ) {
                Ok(report) => {
                    if event.svg {
                        self.export_chart_svg(
                            crate::report::fan_chart::render_html(&report),
                            |timestamp| {
                                crate::report::fan_chart::svg_file_name(
                                    &report.root_name,
                                    timestamp,
                                )
                            },
                        );
                    } else {
                        self.app.begin_fan_chart_export(report);
                    }
                }
                Err(error) => self.app.set_status(super::error_status(error)),
            }
        }
    }

    pub(super) fn build_fan_chart_report(
        &self,
        root_id: &str,
        generations: usize,
        span_degrees: f64,
        start_angle: f64,
    ) -> Result<crate::report::fan_chart::FanChartReport, AppError> {
        use crate::report::fan_chart::{FanChartPerson, FanChartReport};
        let root = self
            .session
            .tree
            .people
            .iter()
            .find(|person| person.id == root_id)
            .ok_or_else(|| AppError::validation("root person not found"))?;
        let numbers = crate::model::pedigree::ahnentafel_numbers(&self.session.tree, root_id);
        let limit = 1u32.checked_shl(generations as u32).unwrap_or(u32::MAX);
        let people = self
            .session
            .tree
            .people
            .iter()
            .filter_map(|person| {
                let number = *numbers.get(&person.id)?;
                if number >= limit {
                    return None;
                }
                let dates = self.session.dates.get(&person.id);
                Some(FanChartPerson {
                    number,
                    name: inspector::person_label(person, self.session.tree_settings.surname_first),
                    short_name: crate::model::name::short_name(
                        &person.given_name,
                        &person.surname,
                        self.session.tree_settings.surname_first,
                    ),
                    surname: person.surname.trim().to_string(),
                    birth_year: crate::model::person_search::year_of(
                        dates.and_then(|dates| dates.birth.as_deref()),
                    ),
                    death_year: crate::model::person_search::year_of(
                        dates.and_then(|dates| dates.death.as_deref()),
                    ),
                })
            })
            .collect();
        Ok(FanChartReport {
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            root_name: inspector::person_label(root, self.session.tree_settings.surname_first),
            generations,
            span_degrees,
            start_angle,
            people,
        })
    }

    pub(super) fn open_hourglass_chart(&mut self) {
        let root = self.default_report_root();
        self.reports.hourglass_chart.open_with(root);
    }

    pub(super) fn show_hourglass_chart_window(&mut self, ctx: &egui::Context) {
        if !self.reports.hourglass_chart.open {
            return;
        }
        if let Some(event) = hourglass_chart_ui::show(
            ctx,
            &mut self.reports.hourglass_chart,
            &self.session.tree.people,
            self.session.tree_settings.surname_first,
        ) {
            match self.build_combined_chart_report(
                event.mode,
                &event.root_id,
                event.ancestor_generations,
                event.descendant_generations,
            ) {
                Ok(report) => {
                    if event.svg {
                        self.export_chart_svg(
                            crate::report::hourglass::render_html(&report),
                            |timestamp| {
                                crate::report::hourglass::svg_file_name(
                                    report.mode,
                                    &report.root_name,
                                    timestamp,
                                )
                            },
                        );
                    } else {
                        self.app.begin_combined_chart_export(report);
                    }
                }
                Err(error) => self.app.set_status(super::error_status(error)),
            }
        }
    }

    pub(super) fn build_combined_chart_report(
        &self,
        mode: crate::report::hourglass::CombinedChartMode,
        root_id: &str,
        ancestor_generations: usize,
        descendant_generations: usize,
    ) -> Result<crate::report::hourglass::CombinedChartReport, AppError> {
        use crate::report::hourglass::{CombinedChartReport, CombinedPerson};
        let root = self
            .session
            .tree
            .people
            .iter()
            .find(|person| person.id == root_id)
            .ok_or_else(|| AppError::validation("root person not found"))?;
        let combined = crate::model::hourglass::combined_tree(
            &self.session.tree,
            root_id,
            ancestor_generations,
            descendant_generations,
        );
        let scene =
            crate::gui::layout::build_scene(&combined, self.session.tree_settings.surname_first);
        let people = scene
            .nodes
            .iter()
            .filter_map(|node| {
                let person = self
                    .session
                    .tree
                    .people
                    .iter()
                    .find(|person| person.id == node.person_id)?;
                let dates = self.session.dates.get(&person.id);
                Some(CombinedPerson {
                    person_id: person.id.clone(),
                    name: inspector::person_label(person, self.session.tree_settings.surname_first),
                    birth_year: crate::model::person_search::year_of(
                        dates.and_then(|dates| dates.birth.as_deref()),
                    ),
                    death_year: crate::model::person_search::year_of(
                        dates.and_then(|dates| dates.death.as_deref()),
                    ),
                })
            })
            .collect();
        Ok(CombinedChartReport {
            mode,
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            root_id: root.id.clone(),
            root_name: inspector::person_label(root, self.session.tree_settings.surname_first),
            ancestor_generations,
            descendant_generations,
            scene,
            people,
        })
    }

    pub(super) fn open_wall_chart(&mut self) {
        let media = match self.app.list_media() {
            Ok(media) => media
                .into_iter()
                .filter(|media| {
                    !media.missing
                        && crate::db::media::is_image_path(
                            &media.file_path,
                            media.format.as_deref(),
                        )
                })
                .map(|media| wall_chart_ui::WallMediaChoice {
                    label: media
                        .caption
                        .as_deref()
                        .map(str::trim)
                        .filter(|caption| !caption.is_empty())
                        .map(str::to_string)
                        .unwrap_or_else(|| crate::report::html::display_name(&media.resolved_path)),
                    path: media.resolved_path,
                })
                .collect(),
            Err(error) => {
                self.app.set_status(super::error_status(error));
                Vec::new()
            }
        };
        let root = self.default_report_root();
        self.reports.wall_chart.open_with(root, media);
    }

    pub(super) fn show_wall_chart_window(&mut self, ctx: &egui::Context) {
        if !self.reports.wall_chart.open {
            return;
        }
        if let Some(event) = wall_chart_ui::show(
            ctx,
            &mut self.reports.wall_chart,
            &self.session.tree.people,
            self.session.tree_settings.surname_first,
        ) {
            match self.build_wall_chart_report(
                event.mode,
                &event.root_id,
                event.ancestor_generations,
                event.descendant_generations,
                event.page_size,
                event.orientation,
                event.background,
                event.background_opacity,
            ) {
                Ok(report) => {
                    if event.svg {
                        self.export_chart_svg(
                            crate::report::wall_chart::render_html(&report),
                            |timestamp| {
                                crate::report::wall_chart::svg_file_name(
                                    report.mode,
                                    &report.root_name,
                                    timestamp,
                                )
                            },
                        );
                    } else {
                        self.app.begin_wall_chart_export(report);
                    }
                }
                Err(error) => self.app.set_status(super::error_status(error)),
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn build_wall_chart_report(
        &self,
        mode: crate::report::wall_chart::WallChartMode,
        root_id: &str,
        ancestor_generations: usize,
        descendant_generations: usize,
        page_size: crate::report::wall_chart::WallPageSize,
        orientation: crate::report::wall_chart::WallOrientation,
        background: Option<PathBuf>,
        background_opacity: f64,
    ) -> Result<crate::report::wall_chart::WallChartReport, AppError> {
        use crate::report::wall_chart::{WallChartMode, WallChartPerson, WallChartReport};
        let root = self
            .session
            .tree
            .people
            .iter()
            .find(|person| person.id == root_id)
            .ok_or_else(|| AppError::validation("root person not found"))?;
        let (scene, generations) = match mode {
            WallChartMode::Ancestors => (
                crate::gui::layout::build_pedigree_scene(
                    &self.session.tree,
                    root_id,
                    ancestor_generations,
                    self.session.tree_settings.surname_first,
                ),
                ancestor_generations,
            ),
            WallChartMode::Descendants => {
                let filtered = crate::model::descendant_view::descendant_tree(
                    &self.session.tree,
                    root_id,
                    descendant_generations,
                );
                (
                    crate::gui::layout::build_scene(
                        &filtered,
                        self.session.tree_settings.surname_first,
                    ),
                    descendant_generations,
                )
            }
        };
        let people = scene
            .nodes
            .iter()
            .filter_map(|node| {
                let person = self
                    .session
                    .tree
                    .people
                    .iter()
                    .find(|person| person.id == node.person_id)?;
                let dates = self.session.dates.get(&person.id);
                Some(WallChartPerson {
                    person_id: person.id.clone(),
                    name: inspector::person_label(person, self.session.tree_settings.surname_first),
                    birth_year: crate::model::person_search::year_of(
                        dates.and_then(|dates| dates.birth.as_deref()),
                    ),
                    death_year: crate::model::person_search::year_of(
                        dates.and_then(|dates| dates.death.as_deref()),
                    ),
                })
            })
            .collect();
        Ok(WallChartReport {
            mode,
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            root_id: root.id.clone(),
            root_name: inspector::person_label(root, self.session.tree_settings.surname_first),
            generations,
            scene,
            people,
            background,
            background_opacity,
            page_size,
            orientation,
        })
    }

    pub(super) fn open_print_settings(&mut self) {
        self.print_settings.open_with(
            self.config.print_profiles.clone(),
            self.config.report_format,
        );
    }

    pub(super) fn show_print_settings_window(&mut self, ctx: &egui::Context) {
        if !self.print_settings.open {
            return;
        }
        if let Some(result) = print_settings_ui::show(ctx, &mut self.print_settings) {
            self.config.print_profiles = result.profiles;
            self.config.report_format = result.report_format;
            self.app
                .set_print_profiles(self.config.print_profiles.clone());
            self.app.set_report_format(self.config.report_format);
            if let Err(error) = self.config.save() {
                self.app.set_status(UiStatus::Error(error));
            }
        }
    }

    pub(super) fn open_family_book(&mut self) {
        let books = match self.app.list_books() {
            Ok(books) => books,
            Err(error) => {
                self.app.set_status(super::error_status(error));
                return;
            }
        };
        let albums = match self
            .app
            .list_albums(self.session.tree_settings.surname_first)
        {
            Ok(albums) => albums,
            Err(error) => {
                self.app.set_status(super::error_status(error));
                Vec::new()
            }
        };
        let groups = match self.app.list_groups() {
            Ok(groups) => groups,
            Err(error) => {
                self.app.set_status(super::error_status(error));
                Vec::new()
            }
        };
        let families = self
            .session
            .tree
            .families
            .iter()
            .map(|family| {
                let partners: Vec<String> =
                    [family.husband_id.as_deref(), family.wife_id.as_deref()]
                        .into_iter()
                        .flatten()
                        .filter_map(|id| {
                            self.session
                                .tree
                                .people
                                .iter()
                                .find(|person| person.id == id)
                                .map(|person| {
                                    inspector::person_label(
                                        person,
                                        self.session.tree_settings.surname_first,
                                    )
                                })
                        })
                        .collect();
                let label = if partners.is_empty() {
                    "Family".to_string()
                } else {
                    partners.join(" & ")
                };
                (family.id.clone(), label)
            })
            .collect();
        self.reports
            .family_book
            .open_with(books, albums, groups, families);
    }

    pub(super) fn show_family_book_window(&mut self, ctx: &egui::Context) {
        if !self.reports.family_book.open {
            return;
        }
        if let Some(outcome) = family_book_ui::show(
            ctx,
            &mut self.reports.family_book,
            &self.session.tree.people,
            self.session.tree_settings.surname_first,
        ) {
            if let Err(error) = self.app.save_books(&outcome.books) {
                self.app.set_status(super::error_status(error));
                return;
            }
            match outcome.export {
                Some(book) => match self.build_book_report(&book) {
                    Ok(report) => self.app.begin_book_export(report),
                    Err(error) => self.app.set_status(super::error_status(error)),
                },
                None => self.app.set_status(UiStatus::success("status.books_saved")),
            }
        }
    }

    pub(super) fn build_book_report(
        &self,
        book: &crate::model::book::BookDefinition,
    ) -> Result<crate::report::book::BookReport, AppError> {
        use crate::model::book::BookChapter;
        use crate::report::book::{BookChapterContent, BookReport};
        let albums = self
            .app
            .list_albums(self.session.tree_settings.surname_first)?;
        let groups = self.app.list_groups()?;
        let mut chapters = Vec::new();
        for (index, chapter) in book.chapters.iter().enumerate() {
            let (default_title, body, styles) = match chapter {
                BookChapter::Text { body, .. } => (
                    format!("Chapter {}", index + 1),
                    text_chapter_html(body),
                    String::new(),
                ),
                BookChapter::Person { person_id, .. } => {
                    let report = self.build_individual_summary_report(person_id, true)?;
                    let (body, styles) = crate::report::book::fragment(
                        &crate::report::individual_summary::render_html(&report),
                    );
                    (report.name.clone(), body, styles)
                }
                BookChapter::Family { family_id, .. } => {
                    let report = self.build_family_sheet_report(family_id)?;
                    let (body, styles) = crate::report::book::fragment(
                        &crate::report::family_group::render_html(&report),
                    );
                    (report.family_label.clone(), body, styles)
                }
                BookChapter::Timeline { person_id, .. } => {
                    let report = self.build_timeline_report(
                        crate::report::timeline::TimelineMode::Person,
                        Some(person_id),
                        None,
                    )?;
                    let (body, styles) = crate::report::book::fragment(
                        &crate::report::timeline::render_html(&report),
                    );
                    (report.subject_name.clone(), body, styles)
                }
                BookChapter::Album { album_id, .. } => {
                    let album = albums
                        .iter()
                        .find(|album| &album.id == album_id)
                        .ok_or_else(|| {
                            AppError::validation(format!(
                                "chapter {}: photo album not found",
                                index + 1
                            ))
                        })?;
                    let report = self.build_scrapbook_report(std::slice::from_ref(album_id))?;
                    let (body, styles) = crate::report::book::fragment(
                        &crate::report::scrapbook::render_html(&report),
                    );
                    (album.name.clone(), body, styles)
                }
                BookChapter::Group { group_id, .. } => {
                    let group = groups
                        .iter()
                        .find(|group| &group.id == group_id)
                        .ok_or_else(|| {
                            AppError::validation(format!("chapter {}: group not found", index + 1))
                        })?;
                    let report = self.build_group_roster_report(group_id)?;
                    let (body, styles) = crate::report::book::fragment(
                        &crate::report::group_roster::render_html(&report),
                    );
                    (group.name.clone(), body, styles)
                }
            };
            let title = if chapter.title().trim().is_empty() {
                default_title
            } else {
                chapter.title().trim().to_string()
            };
            chapters.push(BookChapterContent {
                title,
                body,
                styles,
            });
        }
        Ok(BookReport {
            title: book.title.clone(),
            subtitle: book.subtitle.clone(),
            author: book.author.clone(),
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            chapters,
        })
    }

    fn build_group_roster_report(
        &self,
        group_id: &str,
    ) -> Result<crate::report::group_roster::GroupRosterReport, AppError> {
        let groups = self.app.list_groups()?;
        let group = groups
            .iter()
            .find(|group| group.id == group_id)
            .ok_or_else(|| AppError::validation("group not found"))?;
        let members = match &group.rule {
            Some(rule) => crate::gui::groups::rule_members(&self.session.rows, rule),
            None => self
                .app
                .list_group_members(group_id, self.session.tree_settings.surname_first)?,
        };
        let members = members
            .into_iter()
            .map(|member| {
                let row = self
                    .session
                    .rows
                    .iter()
                    .find(|row| row.id == member.person_id);
                crate::report::group_roster::GroupRosterMember {
                    name: member.name,
                    birth: row.and_then(|row| row.birth.clone()).unwrap_or_default(),
                    death: row.and_then(|row| row.death.clone()).unwrap_or_default(),
                    birth_place: row
                        .and_then(|row| row.birth_place.clone())
                        .unwrap_or_default(),
                    death_place: row
                        .and_then(|row| row.death_place.clone())
                        .unwrap_or_default(),
                }
            })
            .collect();
        Ok(crate::report::group_roster::GroupRosterReport {
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            group_name: group.name.clone(),
            description: group.description.clone().unwrap_or_default(),
            rule: group.rule.clone(),
            members,
        })
    }

    pub(super) fn open_website_export(&mut self) {
        let root = self.default_report_root();
        self.reports
            .website_export
            .open_with(self.tree_name(), root);
    }

    pub(super) fn show_website_export_window(&mut self, ctx: &egui::Context) {
        if !self.reports.website_export.open {
            return;
        }
        if let Some(event) = website_export_ui::show(
            ctx,
            &mut self.reports.website_export,
            &self.session.tree.people,
            self.session.tree_settings.surname_first,
        ) {
            match self.build_website_report(
                &event.title,
                event.root_id.as_deref(),
                event.include_chart,
            ) {
                Ok(report) => self.app.begin_website_export(report),
                Err(error) => self.app.set_status(super::error_status(error)),
            }
        }
    }

    pub(super) fn build_website_report(
        &self,
        title: &str,
        root_id: Option<&str>,
        include_chart: bool,
    ) -> Result<crate::report::website::WebsiteReport, AppError> {
        use crate::report::website::{
            SiteFact, SiteFamily, SiteLink, SiteMedia, SitePerson, SitePlace, SiteRepository,
            SiteSource, SiteUsage, WebsiteReport,
        };
        let privacy = self.app.privacy_snapshot()?;
        let hidden: std::collections::HashSet<&str> = privacy
            .iter()
            .filter(|(_, state)| state.private)
            .map(|(id, _)| id.as_str())
            .collect();
        let visible: std::collections::HashSet<&str> = self
            .session
            .tree
            .people
            .iter()
            .map(|person| person.id.as_str())
            .filter(|id| !hidden.contains(id))
            .collect();
        let living: std::collections::HashSet<&str> = privacy
            .iter()
            .filter(|(id, state)| state.living && !hidden.contains(id.as_str()))
            .map(|(id, _)| id.as_str())
            .collect();
        let link = |id: &str| -> Option<SiteLink> {
            if hidden.contains(id) {
                return None;
            }
            self.session
                .tree
                .people
                .iter()
                .find(|person| person.id == id)
                .map(|person| SiteLink {
                    id: person.id.clone(),
                    name: inspector::person_label(person, self.session.tree_settings.surname_first),
                })
        };

        let mut people = Vec::new();
        for person in &self.session.tree.people {
            if hidden.contains(person.id.as_str()) {
                continue;
            }
            let dates = self.session.dates.get(&person.id);
            let is_living = living.contains(person.id.as_str());
            let connections = inspector::connections(
                &self.session.tree,
                &person.id,
                &self.session.marriages,
                self.session.tree_settings.surname_first,
            );
            let relatives = |items: &[inspector::Relative]| -> Vec<SiteLink> {
                items
                    .iter()
                    .filter_map(|relative| link(&relative.id))
                    .collect()
            };
            let facts = if is_living {
                Vec::new()
            } else {
                self.inspector
                    .person_facts
                    .get(&person.id)
                    .map(|facts| {
                        facts
                            .iter()
                            .map(|fact| SiteFact {
                                label: fact.label.clone(),
                                date: fact.date.clone().unwrap_or_default(),
                                place: fact.place.clone().unwrap_or_default(),
                                value: fact.value.clone().unwrap_or_default(),
                            })
                            .collect()
                    })
                    .unwrap_or_default()
            };
            let notes = if is_living {
                None
            } else {
                self.session
                    .rows
                    .iter()
                    .find(|row| row.id == person.id)
                    .map(|row| row.notes_text.clone())
                    .filter(|notes| !notes.trim().is_empty())
            };
            people.push(SitePerson {
                id: person.id.clone(),
                name: inspector::person_label(person, self.session.tree_settings.surname_first),
                surname: person.surname.clone(),
                birth: if is_living {
                    String::new()
                } else {
                    dates
                        .and_then(|dates| dates.birth.clone())
                        .unwrap_or_default()
                },
                birth_place: if is_living {
                    String::new()
                } else {
                    dates
                        .and_then(|dates| dates.birth_place.clone())
                        .unwrap_or_default()
                },
                death: if is_living {
                    String::new()
                } else {
                    dates
                        .and_then(|dates| dates.death.clone())
                        .unwrap_or_default()
                },
                death_place: if is_living {
                    String::new()
                } else {
                    dates
                        .and_then(|dates| dates.death_place.clone())
                        .unwrap_or_default()
                },
                living: is_living,
                facts,
                parents: relatives(&connections.parents),
                spouses: relatives(&connections.spouses),
                children: relatives(&connections.children),
                notes,
                families: connections
                    .families
                    .iter()
                    .map(|family| SiteLink {
                        id: family.id.clone(),
                        name: family.label.clone(),
                    })
                    .collect(),
            });
        }

        let mut families = Vec::new();
        let mut family_living = std::collections::HashSet::new();
        for family in &self.session.tree.families {
            let husband = family.husband_id.as_deref().and_then(&link);
            let wife = family.wife_id.as_deref().and_then(&link);
            let children: Vec<SiteLink> = self
                .session
                .tree
                .child_links
                .iter()
                .filter(|(family_id, _)| family_id == &family.id)
                .filter_map(|(_, child_id)| link(child_id))
                .collect();
            if husband.is_none() && wife.is_none() && children.is_empty() {
                continue;
            }
            let has_living = [family.husband_id.as_deref(), family.wife_id.as_deref()]
                .into_iter()
                .flatten()
                .any(|id| living.contains(id));
            if has_living {
                family_living.insert(family.id.as_str());
            }
            let label = match (&husband, &wife) {
                (Some(husband), Some(wife)) => format!("{} & {}", husband.name, wife.name),
                (Some(husband), None) => husband.name.clone(),
                (None, Some(wife)) => wife.name.clone(),
                (None, None) => "Family".to_string(),
            };
            let marriage = if has_living {
                None
            } else {
                self.session.marriages.get(&family.id)
            };
            families.push(SiteFamily {
                id: family.id.clone(),
                label,
                husband,
                wife,
                marriage_date: marriage
                    .and_then(|marriage| marriage.date.clone())
                    .unwrap_or_default(),
                marriage_place: marriage
                    .and_then(|marriage| marriage.place.clone())
                    .unwrap_or_default(),
                children,
            });
        }

        let mut places = Vec::new();
        for place in self.app.list_places()? {
            let mut usages = Vec::new();
            for usage in self
                .app
                .place_usage(&place.id, self.session.tree_settings.surname_first)?
            {
                let person = usage
                    .person_id
                    .as_deref()
                    .filter(|id| !living.contains(*id))
                    .and_then(&link);
                let family = usage.family_id.as_deref().and_then(|id| {
                    if family_living.contains(id) {
                        return None;
                    }
                    families
                        .iter()
                        .find(|family| family.id == id)
                        .map(|family| SiteLink {
                            id: family.id.clone(),
                            name: family.label.clone(),
                        })
                });
                if person.is_none() && family.is_none() {
                    continue;
                }
                usages.push(SiteUsage {
                    label: usage.event_label.clone(),
                    date: usage.date.clone().unwrap_or_default(),
                    person,
                    family,
                });
            }
            places.push(SitePlace {
                id: place.id.clone(),
                name: place.name,
                notes: place.notes,
                coordinates: coordinates_text(place.latitude, place.longitude),
                usages,
            });
        }

        let sources: Vec<SiteSource> = self
            .app
            .list_source_overviews()?
            .into_iter()
            .map(|source| SiteSource {
                id: source.id,
                title: source.title,
                author: source.author.unwrap_or_default(),
                publication: source.publication.unwrap_or_default(),
                citations: source.citation_count,
                repositories: source.repositories,
            })
            .collect();

        let mut repositories = Vec::new();
        for repository in self.app.list_repositories()? {
            let source_titles = self
                .app
                .load_repository(&repository.id)
                .ok()
                .flatten()
                .map(|record| {
                    record
                        .links
                        .into_iter()
                        .map(|source_link| source_link.source_title)
                        .collect()
                })
                .unwrap_or_default();
            repositories.push(SiteRepository {
                id: repository.id,
                name: repository.name,
                address: repository.address.unwrap_or_default(),
                source_titles,
            });
        }

        let mut media = Vec::new();
        for item in self.app.list_media()? {
            if item.missing {
                continue;
            }
            let links = self
                .app
                .list_media_links(&item.id, self.session.tree_settings.surname_first)
                .unwrap_or_default();
            let allowed = links.is_empty()
                || links.iter().any(|link| {
                    link.owner_type == "person"
                        && visible.contains(link.owner_id.as_str())
                        && !living.contains(link.owner_id.as_str())
                });
            if !allowed {
                continue;
            }
            let image = crate::db::media::is_image_path(&item.file_path, item.format.as_deref());
            media.push(SiteMedia {
                id: item.id,
                source: item.resolved_path,
                caption: item.caption.unwrap_or_default(),
                format: item.format.unwrap_or_default(),
                image,
            });
        }

        let chart_root = if include_chart {
            root_id.filter(|root| visible.contains(root) && !living.contains(root))
        } else {
            None
        };
        let chart_svg = if let Some(root) = chart_root {
            let report = self.build_pedigree_report(root, 5, false)?;
            let mut report = report;
            report.people.retain(|person| {
                !hidden.contains(person.person_id.as_str())
                    && !living.contains(person.person_id.as_str())
            });
            crate::report::svg::standalone(&crate::report::pedigree::render_html(&report)).ok()
        } else {
            None
        };

        Ok(WebsiteReport {
            title: title.to_string(),
            tree_name: self.tree_name(),
            generated_at: crate::backup::timestamp_text().unwrap_or_else(|_| "unknown".to_string()),
            people,
            families,
            places,
            sources,
            repositories,
            media,
            chart_svg,
        })
    }

    pub(super) fn open_share_bundle(&mut self) {
        let name = self
            .app
            .active_db()
            .and_then(Path::file_stem)
            .and_then(|stem| stem.to_str())
            .unwrap_or("family_tree")
            .to_string();
        self.reports.share_bundle.open_with(name);
    }

    pub(super) fn show_share_bundle_window(&mut self, ctx: &egui::Context) {
        if !self.reports.share_bundle.open {
            return;
        }
        if let Some(request) = share_bundle_ui::show(ctx, &mut self.reports.share_bundle) {
            self.app
                .begin_share_bundle(request.name, request.include_audit);
        }
    }

    fn tree_name(&self) -> String {
        self.app
            .active_db()
            .and_then(Path::file_stem)
            .and_then(|stem| stem.to_str())
            .unwrap_or("family_tree")
            .to_string()
    }
}

/// Parses a full day/month/year date for calendar events.
fn exact_calendar_date(value: &str) -> Option<crate::model::date::DateParts> {
    let canonical = crate::model::date::canonicalize(value).ok()?;
    crate::model::date::exact_parts(&canonical)
        .filter(|parts| parts.month.is_some() && parts.day.is_some())
}

fn push_timeline(
    entries: &mut Vec<crate::report::timeline::TimelineEntry>,
    index: &mut HashMap<String, usize>,
    key: String,
    entry: crate::report::timeline::TimelineEntry,
    merge: bool,
) {
    if merge {
        if let Some(&existing) = index.get(&key) {
            let current = &mut entries[existing];
            if !current.person.split(" & ").any(|name| name == entry.person) {
                current.person = format!("{} & {}", current.person, entry.person);
            }
            current.age = None;
            return;
        }
        index.insert(key, entries.len());
    }
    entries.push(entry);
}

fn timeline_age(birth: Option<&str>, date: &str) -> Option<String> {
    if date.trim().is_empty() {
        return None;
    }
    crate::model::age::age_at(birth, Some(date)).map(|age| age.to_string())
}

fn fact_detail(fact: &crate::db::facts::PersonFact) -> String {
    let mut parts = Vec::new();
    if let Some(value) = fact
        .value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        parts.push(value.to_string());
    }
    if let Some(role) = fact
        .role
        .as_deref()
        .map(str::trim)
        .filter(|role| !role.is_empty())
    {
        parts.push(format!("Role: {role}"));
    }
    if let Some(principal) = fact
        .principal
        .as_deref()
        .map(str::trim)
        .filter(|principal| !principal.is_empty())
    {
        parts.push(format!("Principal: {principal}"));
    }
    if !fact.participants.is_empty() {
        parts.push(format!(
            "Participants: {}",
            fact.participants
                .iter()
                .map(|participant| format!(
                    "{} ({})",
                    participant.person_name, participant.role_label
                ))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    parts.join(" \u{00b7} ")
}

fn coordinates_text(latitude: Option<f64>, longitude: Option<f64>) -> String {
    match (latitude, longitude) {
        (Some(latitude), Some(longitude)) => format!("{latitude:.4}, {longitude:.4}"),
        (Some(latitude), None) => format!("{latitude:.4}"),
        (None, Some(longitude)) => format!("{longitude:.4}"),
        (None, None) => String::new(),
    }
}

fn text_chapter_html(body: &str) -> String {
    body.split("\n\n")
        .map(str::trim)
        .filter(|paragraph| !paragraph.is_empty())
        .map(|paragraph| {
            format!(
                "<p>{}</p>",
                crate::report::html::escape_html(paragraph).replace('\n', "<br>")
            )
        })
        .collect()
}

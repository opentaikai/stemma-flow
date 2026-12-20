//! Rendering the inspector panel: framed cards and the profile editors.

use crate::gui::citations::CitationsState;
use crate::gui::names::NamesState;

use egui::{RichText, Ui};

use crate::db::Person;
use crate::db::associations::AssociationRecord;
use crate::db::facts::PersonFact;
use crate::db::groups::GroupSummary;
use crate::db::labels::LabelSummary;
use crate::db::notes::Note;
use crate::db::people::VitalDates;
use crate::db::privacy::PersonPrivacy;
use crate::i18n::tr;

use super::InspectorAction;
use super::connections::Connections;
use super::form::InspectorForm;

mod cards;
mod details;
mod editors;
mod footer;
mod relationships;

pub use editors::field_editors;
pub(crate) use editors::field_row;

use cards::{
    associations_card, citations_card, families_card, groups_card, labels_card, media_card,
    notes_card,
};
use details::{facts_card, privacy_card};
use editors::{names_card, profile_card, vitals_card};
use footer::{audit_footer, footer};
use relationships::relationships_card;

/// Read-only person data consumed by the inspector panel.
pub struct InspectorContext<'a> {
    pub person: Option<&'a Person>,
    pub dates: Option<&'a VitalDates>,
    pub connections: Connections,
    pub associations: &'a [AssociationRecord],
    pub groups: &'a [GroupSummary],
    pub labels: &'a [LabelSummary],
    pub bookmarked: bool,
    pub facts: &'a [PersonFact],
    pub notes: &'a [Note],
    pub privacy: Option<&'a PersonPrivacy>,
    pub root_relationship: Option<&'a str>,
    pub is_root: bool,
    pub surname_first: bool,
    pub editor_mode: bool,
    pub audit_mode: bool,
    pub busy: bool,
}

/// Whether the inspector footer can save the current form.
fn can_save(form: &InspectorForm, busy: bool) -> bool {
    form.has_name() && form.dates_valid() && !busy
}

/// Draws the inspector body and returns the action to apply, if any.
pub fn show(
    ui: &mut Ui,
    form: &mut InspectorForm,
    citations: &mut CitationsState,
    names: &mut NamesState,
    audit: &mut crate::gui::audit::AuditDraft,
    ctx: &InspectorContext<'_>,
) -> Option<InspectorAction> {
    let Some(person) = ctx.person else {
        ui.label(RichText::new(tr("inspector.not_found")).weak());
        return None;
    };

    let mut action = None;
    let can_save = can_save(form, ctx.busy);
    if ctx.audit_mode {
        action = action
            .take()
            .or(audit_footer(ui, form, audit, can_save, ctx.editor_mode));
    }
    let footer_height = if ctx.audit_mode {
        0.0
    } else {
        ui.spacing().interact_size.y + ui.spacing().item_spacing.y * 5.0
    };
    let body_height = (ui.available_height() - footer_height).max(120.0);
    let body_width = ui.available_width();
    egui::ScrollArea::vertical()
        .id_salt("person_inspector_body")
        .auto_shrink([true, false])
        .max_width(body_width)
        .max_height(body_height)
        .show(ui, |ui| {
            action = action.take().or(profile_card(ui, person, form, ctx));
            action = action.take().or(names_card(ui, names, ctx.surname_first));
            action = action.take().or(vitals_card(ui, form, ctx.dates));
            let spouse_family_ids: std::collections::HashSet<&str> = ctx
                .connections
                .spouses
                .iter()
                .filter_map(|relative| relative.family_id.as_deref())
                .collect();
            let remaining_families: Vec<_> = ctx
                .connections
                .families
                .iter()
                .filter(|family| !spouse_family_ids.contains(family.id.as_str()))
                .cloned()
                .collect();
            if !remaining_families.is_empty() {
                action = action.take().or(families_card(ui, &remaining_families));
            }
            action = action.take().or(associations_card(ui, ctx.associations));
            if !ctx.groups.is_empty() {
                action = action.take().or(groups_card(ui, ctx.groups));
            }
            if !ctx.labels.is_empty() {
                action = action.take().or(labels_card(ui, ctx.labels));
            }
            action = action.take().or(facts_card(ui, ctx.facts, &form.birth));
            if let Some(privacy) = ctx.privacy {
                action = action.take().or(privacy_card(ui, privacy));
            }
            action = action.take().or(citations_card(ui, citations));
            action = action.take().or(relationships_card(
                ui,
                &ctx.connections,
                &form.birth,
                ctx.editor_mode,
            ));
            action = action.take().or(media_card(ui, person, ctx.surname_first));
            action = action
                .take()
                .or(notes_card(ui, person, ctx.surname_first, ctx.notes));
        });
    if !ctx.audit_mode {
        action = action
            .take()
            .or(footer(ui, form, can_save, ctx.editor_mode));
    }
    action
}

pub(super) fn card_frame(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    let frame = egui::Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(6.0)
        .inner_margin(egui::Margin::symmetric(16, 12));
    let inner_width = (ui.available_width() - frame.total_margin().sum().x).max(0.0);
    frame.show(ui, |ui| {
        ui.set_width(inner_width);
        body(ui);
    });
    ui.add_space(4.0);
}

/// Returns whether trailing controls fit beside a title of at least
/// `min_title_width` points. The controls are measured in an invisible child
/// so they can be laid out for real without guessing their width.
pub(crate) fn trailing_controls_fit<R>(
    ui: &mut Ui,
    min_title_width: f32,
    add_controls: &mut impl FnMut(&mut Ui) -> R,
) -> bool {
    let height = ui.spacing().interact_size.y;
    let rect = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(10_000.0, height));
    let mut measure_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(("__trailing_controls_measure", ui.next_auto_id()))
            .invisible()
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let _ = add_controls(&mut measure_ui);
    let controls_width = measure_ui.min_rect().width();
    let gap = if controls_width > 0.0 {
        ui.spacing().item_spacing.x
    } else {
        0.0
    };
    controls_width + gap + min_title_width <= ui.available_width()
}

pub(super) fn header_row(
    ui: &mut Ui,
    title: RichText,
    mut header: impl FnMut(&mut Ui) -> Option<InspectorAction>,
) -> Option<InspectorAction> {
    let inline = trailing_controls_fit(ui, 48.0, &mut |ui| {
        let _ = header(ui);
    });
    let mut action = None;
    if inline {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                action = header(ui);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(title).truncate());
                });
            });
        });
    } else {
        ui.horizontal(|ui| {
            ui.add(egui::Label::new(title).truncate());
        });
        ui.horizontal_wrapped(|ui| {
            action = header(ui);
        });
    }
    action
}

fn card_header_row(
    ui: &mut Ui,
    title: &str,
    header: impl FnMut(&mut Ui) -> Option<InspectorAction>,
) -> Option<InspectorAction> {
    header_row(ui, RichText::new(title).strong(), header)
}

pub(super) fn card(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    card_frame(ui, |ui| {
        let _ = card_header_row(ui, title, |_| None);
        ui.add_space(2.0);
        body(ui);
    });
}

pub(super) fn card_with_action(
    ui: &mut Ui,
    title: &str,
    header: impl FnMut(&mut Ui) -> Option<InspectorAction>,
    body: impl FnOnce(&mut Ui) -> Option<InspectorAction>,
) -> Option<InspectorAction> {
    let mut action = None;
    card_frame(ui, |ui| {
        action = action.take().or(card_header_row(ui, title, header));
        ui.add_space(2.0);
        action = action.take().or(body(ui));
    });
    action
}

pub(super) fn card_action(
    ui: &mut Ui,
    title: &str,
    header: impl FnMut(&mut Ui) -> Option<InspectorAction>,
) -> Option<InspectorAction> {
    let mut action = None;
    card_frame(ui, |ui| {
        action = card_header_row(ui, title, header);
    });
    action
}

#[cfg(test)]
mod tests;

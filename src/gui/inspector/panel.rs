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

use cards::{
    associations_card, citations_card, families_card, groups_card, header_card, labels_card,
    media_card, notes_card,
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
    if !ctx.editor_mode {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                // U+00D7 is guaranteed by the bundled Latin font. System
                // font fallback may also cover U+2715 (✕) when available.
                if ui
                    .small_button("×")
                    .on_hover_text(tr("inspector.close_hint"))
                    .clicked()
                {
                    action = Some(InspectorAction::Close);
                }
            });
        });
    }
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
    egui::ScrollArea::vertical()
        .id_salt("person_inspector_body")
        .auto_shrink([false, false])
        .max_height(body_height)
        .show(ui, |ui| {
            action = action.take().or(header_card(ui, person, ctx));
            profile_card(ui, form);
            action = action.take().or(names_card(ui, names, ctx.surname_first));
            action = action.take().or(vitals_card(ui, form, ctx.dates));
            if !ctx.connections.families.is_empty() {
                action = action
                    .take()
                    .or(families_card(ui, &ctx.connections.families));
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

pub(super) fn card(ui: &mut Ui, title: &str, body: impl FnOnce(&mut Ui)) {
    egui::Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .stroke(ui.visuals().widgets.noninteractive.bg_stroke)
        .corner_radius(4.0)
        .inner_margin(8)
        .show(ui, |ui| {
            ui.label(RichText::new(title).strong());
            ui.add_space(2.0);
            body(ui);
        });
}

#[cfg(test)]
mod tests;

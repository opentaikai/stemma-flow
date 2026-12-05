//! Audit save panel and inspector footer.

use egui::{RichText, Ui};

use crate::i18n::tr;

use super::super::ACCENT;
use super::super::InspectorAction;
use super::super::form::InspectorForm;

pub(super) fn audit_footer(
    ui: &mut Ui,
    form: &mut InspectorForm,
    audit: &mut crate::gui::audit::AuditDraft,
    can_save: bool,
    editor_mode: bool,
) -> Option<InspectorAction> {
    let mut action = None;
    egui::Panel::bottom("audit_save_panel").show(ui, |ui| {
        egui::ScrollArea::vertical()
            .id_salt("audit_save_panel_scroll")
            .max_height(320.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                if let Some(choice) = crate::gui::audit::save_panel(ui, audit, can_save) {
                    action = Some(match choice {
                        crate::gui::audit::AuditChoice::SaveDraft => {
                            InspectorAction::SaveDraft(Box::new(form.to_details()))
                        }
                        crate::gui::audit::AuditChoice::Commit => {
                            InspectorAction::Save(Box::new(form.to_details()))
                        }
                        crate::gui::audit::AuditChoice::DiscardDraft => {
                            InspectorAction::DiscardDraft
                        }
                    });
                }
            });
        if !editor_mode && ui.button(tr("editor.open")).clicked() {
            action = Some(InspectorAction::OpenEditor);
        }
    });
    action
}

pub(super) fn footer(
    ui: &mut Ui,
    form: &mut InspectorForm,
    can_save: bool,
    editor_mode: bool,
) -> Option<InspectorAction> {
    let mut action = None;
    ui.separator();
    if ui
        .add_enabled(
            can_save,
            egui::Button::new(RichText::new(tr("inspector.save_changes")).strong()).fill(ACCENT),
        )
        .clicked()
    {
        action = Some(InspectorAction::Save(Box::new(form.to_details())));
    }
    if !editor_mode && ui.button(tr("editor.open")).clicked() {
        action = Some(InspectorAction::OpenEditor);
    }
    action
}

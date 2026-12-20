//! Reusable save-audit panel: explanation field, presets and save choices.

use egui::{Color32, RichText, Ui};

use crate::i18n::tr;
use crate::model::audit::{AUDIT_CATEGORIES, AuditInput};

const ACCENT: Color32 = Color32::from_rgb(59, 130, 246);

/// Buffered explanation state for one editor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuditDraft {
    pub explanation: String,
    pub category: Option<String>,
    pub error: Option<String>,
    /// The live record changed after the stored draft was created.
    pub stale: bool,
}

impl AuditDraft {
    pub fn can_commit(&self) -> bool {
        !self.stale && (!self.explanation.trim().is_empty() || self.category.is_some())
    }

    pub fn input(&self, user_id: String) -> AuditInput {
        AuditInput {
            user_id,
            explanation: self.explanation.clone(),
            category: self.category.clone(),
        }
    }

    pub fn clear(&mut self) {
        self.explanation.clear();
        self.category = None;
        self.error = None;
        self.stale = false;
    }

    pub fn toggle_category(&mut self, key: &str) {
        if self.category.as_deref() == Some(key) {
            self.category = None;
        } else {
            self.category = Some(key.to_string());
        }
    }
}

/// What the user chose in the audit panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditChoice {
    SaveDraft,
    Commit,
    DiscardDraft,
}

/// Draws the explanation field, presets and save buttons.
pub fn save_panel(ui: &mut Ui, draft: &mut AuditDraft, can_save: bool) -> Option<AuditChoice> {
    let mut choice = None;
    ui.separator();
    if draft.stale {
        ui.add(
            egui::Label::new(
                RichText::new(tr("audit.stale_draft"))
                    .color(ui.visuals().warn_fg_color)
                    .small(),
            )
            .wrap(),
        );
        if ui.button(tr("audit.discard_draft")).clicked() {
            choice = Some(AuditChoice::DiscardDraft);
        }
    }
    ui.label(RichText::new(tr("audit.explanation_label")).strong());
    ui.add(
        egui::TextEdit::multiline(&mut draft.explanation)
            .hint_text(tr("audit.explanation_hint"))
            .desired_rows(2)
            .desired_width(f32::INFINITY),
    );
    ui.horizontal_wrapped(|ui| {
        for (key, label) in AUDIT_CATEGORIES {
            let selected = draft.category.as_deref() == Some(key);
            if ui.selectable_label(selected, tr(label)).clicked() {
                draft.toggle_category(key);
            }
        }
    });
    if let Some(error) = &draft.error {
        ui.add(
            egui::Label::new(
                RichText::new(error)
                    .color(ui.visuals().error_fg_color)
                    .small(),
            )
            .wrap(),
        );
    }
    let commit = can_save && draft.can_commit();
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(can_save, egui::Button::new(tr("audit.save_draft")))
            .clicked()
        {
            choice = Some(AuditChoice::SaveDraft);
        }
        if ui
            .add_enabled(
                commit,
                egui::Button::new(RichText::new(tr("audit.full_save")).strong()).fill(ACCENT),
            )
            .clicked()
        {
            choice = Some(AuditChoice::Commit);
        }
    });
    choice
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commit_requires_text_or_category_and_a_fresh_base() {
        let mut draft = AuditDraft::default();
        assert!(!draft.can_commit());
        draft.toggle_category("typos");
        assert!(draft.can_commit());
        draft.stale = true;
        assert!(!draft.can_commit());
        draft.stale = false;
        draft.toggle_category("typos");
        draft.explanation = "  fixed  ".to_string();
        assert!(draft.can_commit());
        assert_eq!(draft.input("Ada".into()).explanation, "  fixed  ");
    }
}

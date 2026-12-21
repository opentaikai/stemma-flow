//! Floating canvas navigation HUD.

use egui::{Align2, Area, Button, ComboBox, Frame, Id, Order, Rect, RichText, Stroke, Ui, vec2};

use crate::gui::pedigree::FocalDepth;
use crate::i18n::tr;

/// Action requested by the floating canvas HUD.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudAction {
    ZoomIn,
    ZoomOut,
    FitToScreen,
    CenterOnRoot,
    FocusDepth(FocalDepth),
    ShowAll,
}

/// Result of drawing the HUD, including its screen rect for pointer guarding.
#[derive(Debug, Clone, Copy)]
pub struct HudOutput {
    pub action: Option<HudAction>,
    pub rect: Rect,
}

/// Draws the compact corner overlay inside `viewport_rect`.
pub fn show(
    ui: &mut Ui,
    viewport_rect: Rect,
    focus_depth: Option<FocalDepth>,
    center_available: bool,
) -> HudOutput {
    let mut action = None;
    let response = Area::new(Id::unique("canvas_hud"))
        .order(Order::Foreground)
        .pivot(Align2::RIGHT_BOTTOM)
        .fixed_pos(viewport_rect.right_bottom() - vec2(12.0, 12.0))
        .show(ui.ctx(), |ui| {
            Frame::new()
                .fill(ui.visuals().window_fill)
                .stroke(Stroke::new(
                    1.0,
                    ui.visuals().widgets.noninteractive.bg_stroke.color,
                ))
                .corner_radius(8)
                .inner_margin(6)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if ui.button("+").on_hover_text(tr("canvas.zoom_in")).clicked() {
                            action = Some(HudAction::ZoomIn);
                        }
                        if ui
                            .button("−")
                            .on_hover_text(tr("canvas.zoom_out"))
                            .clicked()
                        {
                            action = Some(HudAction::ZoomOut);
                        }
                        if ui
                            .button(tr("canvas.fit_button"))
                            .on_hover_text(tr("canvas.fit_to_screen"))
                            .clicked()
                        {
                            action = Some(HudAction::FitToScreen);
                        }
                        if ui
                            .add_enabled(center_available, Button::new(tr("canvas.center_button")))
                            .on_hover_text(tr("canvas.center_on_root"))
                            .clicked()
                        {
                            action = Some(HudAction::CenterOnRoot);
                        }
                        if let Some(depth) = focus_depth {
                            ui.separator();
                            ui.label(RichText::new(tr("canvas.focus_depth")).weak().small());
                            let mut selected_depth = Some(depth);
                            let mut show_all = false;
                            let selected_text = match selected_depth {
                                Some(value) => value.label().to_string(),
                                None => tr("canvas.all").to_string(),
                            };
                            ComboBox::from_id_salt("canvas_focus_depth")
                                .selected_text(selected_text)
                                .show_ui(ui, |ui| {
                                    for option in FocalDepth::OPTIONS {
                                        if ui
                                            .selectable_value(
                                                &mut selected_depth,
                                                Some(option),
                                                option.label(),
                                            )
                                            .changed()
                                        {
                                            action = Some(HudAction::FocusDepth(option));
                                        }
                                    }
                                    if ui
                                        .selectable_label(
                                            selected_depth.is_none(),
                                            tr("canvas.all"),
                                        )
                                        .clicked()
                                    {
                                        show_all = true;
                                    }
                                });
                            if show_all {
                                action = Some(HudAction::ShowAll);
                            }
                        }
                    });
                });
        });
    HudOutput {
        action,
        rect: response.response.rect,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, RawInput};

    #[test]
    fn hud_renders_headless() {
        let ctx = Context::default();
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            let hud = show(
                ui,
                Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 600.0)),
                Some(FocalDepth::Three),
                true,
            );
            assert!(hud.action.is_none());
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }
}

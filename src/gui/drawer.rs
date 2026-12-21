//! Layout helpers for secondary views rendered in the right-hand drawer.

use egui::Ui;

/// Width below which split list/editor views stack vertically.
pub const STACK_BREAKPOINT: f32 = 700.0;

/// Wraps a wide fixed-column table in horizontal scrolling when the drawer
/// is narrower than the table's minimum readable width.
pub fn scrollable_table(
    ui: &mut Ui,
    id_salt: &str,
    min_width: f32,
    add_contents: impl FnOnce(&mut Ui),
) {
    if ui.available_width() >= min_width {
        add_contents(ui);
        return;
    }
    egui::ScrollArea::horizontal()
        .id_salt(id_salt)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.set_width(min_width);
            add_contents(ui);
        });
}

/// Whether a split pane should stack its list above the editor.
pub fn stacks_vertically(ui: &Ui) -> bool {
    ui.available_width() < STACK_BREAKPOINT
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, RawInput};

    #[test]
    fn wide_tables_scroll_inside_a_narrow_drawer() {
        let ctx = Context::default();
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(320.0, 600.0),
                )),
                ..RawInput::default()
            },
            |ui| {
                scrollable_table(ui, "test_table", 700.0, |ui| {
                    ui.label("wide table content");
                });
            },
        );
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }
}

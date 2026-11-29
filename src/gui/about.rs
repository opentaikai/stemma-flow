//! Application-level About dialog.

use egui::{Context, Grid, Modal, RichText};

use crate::i18n::{tr, tr_args};

/// The project's issue tracker, opened by Help > Report a Bug.
pub const ISSUES_URL: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/issues");

const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
const LICENSE_NAME: &str = env!("CARGO_PKG_LICENSE");
const LICENSE_URL: &str = "https://www.apache.org/licenses/LICENSE-2.0";
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Renders the About modal while `open` is true.
pub fn show(ctx: &Context, open: &mut bool) {
    if !*open {
        return;
    }
    let mut close = false;
    let modal = Modal::new(egui::Id::unique("about_modal")).show(ctx, |ui| {
        ui.set_min_width(360.0);
        ui.heading(tr("about.title"));
        ui.add_space(4.0);
        ui.label(
            RichText::new(tr_args(
                "about.version",
                &[("version", VERSION.to_string())],
            ))
            .weak(),
        );
        ui.add_space(12.0);
        Grid::new("about_details")
            .num_columns(2)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                ui.label(tr("about.project"));
                ui.hyperlink_to(REPOSITORY, REPOSITORY);
                ui.end_row();
                ui.label(tr("about.license"));
                ui.hyperlink_to(LICENSE_NAME, LICENSE_URL);
                ui.end_row();
            });
        ui.add_space(16.0);
        ui.separator();
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.button(tr("menu.report_bug")).clicked() {
                ui.ctx().open_url(egui::OpenUrl::same_tab(ISSUES_URL));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(tr("common.close")).clicked() {
                    close = true;
                }
            });
        });
    });
    if close || modal.should_close() {
        *open = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constants_point_at_the_project() {
        assert!(ISSUES_URL.starts_with("https://"));
        assert!(ISSUES_URL.ends_with("/issues"));
        assert!(!REPOSITORY.is_empty());
        assert!(!LICENSE_NAME.is_empty());
    }

    #[test]
    fn renders_headless_without_closing_itself() {
        let ctx = Context::default();
        let mut open = true;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            show(ui.ctx(), &mut open);
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
        assert!(open, "rendering alone must not dismiss the modal");
    }
}

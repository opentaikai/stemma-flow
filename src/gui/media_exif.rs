//! EXIF metadata section for the media editor.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use egui::{RichText, Ui};

use crate::i18n::{tr, tr_args};
use crate::model::exif::{self, ExifEditable, ExifSummary, ExifUpdate};

/// A pending metadata write or cleanup action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExifAction {
    Save,
    RemoveGps,
    ClearAll,
}

/// State of the EXIF section for the selected media file.
#[derive(Default)]
pub struct MediaExifState {
    loaded_path: Option<PathBuf>,
    pub summary: Option<ExifSummary>,
    pub draft: ExifEditable,
    pub error: Option<String>,
    pub status: Option<String>,
    pub pending: Option<ExifAction>,
    saving: bool,
    result: Option<Receiver<Result<ExifSummary, String>>>,
    save_path: Option<PathBuf>,
}

impl MediaExifState {
    fn reload(&mut self, path: Option<&Path>) {
        let path = path.map(Path::to_path_buf);
        if self.loaded_path == path {
            return;
        }
        self.loaded_path = path.clone();
        self.summary = None;
        self.draft = ExifEditable::default();
        self.error = None;
        self.status = None;
        self.pending = None;
        let Some(path) = path else {
            return;
        };
        match exif::read(&path) {
            Ok(summary) => {
                self.draft = summary.editable.clone();
                self.summary = Some(summary);
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn poll_save(&mut self) -> Option<PathBuf> {
        let result = self.result.take()?;
        let current = self.save_path.as_deref() == self.loaded_path.as_deref();
        match result.try_recv() {
            Ok(Ok(summary)) => {
                let saved_path = self.save_path.take();
                if current {
                    self.draft = summary.editable.clone();
                    self.summary = Some(summary);
                }
                self.saving = false;
                self.status = Some(tr("media_exif.saved").to_string());
                saved_path
            }
            Ok(Err(error)) => {
                if current {
                    self.error = Some(error);
                }
                self.save_path = None;
                self.saving = false;
                None
            }
            Err(TryRecvError::Empty) => {
                self.result = Some(result);
                None
            }
            Err(TryRecvError::Disconnected) => {
                if current {
                    self.error = Some(tr("media_exif.save_failed").to_string());
                }
                self.save_path = None;
                self.saving = false;
                None
            }
        }
    }

    fn start_action(&mut self, path: &Path, action: ExifAction) {
        let update = if action == ExifAction::Save {
            if !exif::valid_datetime(&self.draft.date_time_original) {
                self.error = Some(tr("media_exif.invalid_date").to_string());
                return;
            }
            let Some(summary) = self.summary.as_ref() else {
                return;
            };
            let update = ExifUpdate::changed_from(summary, &self.draft);
            if update.is_empty() {
                self.pending = None;
                return;
            }
            Some(update)
        } else {
            None
        };

        let path = path.to_path_buf();
        let save_path = path.clone();
        let (sender, receiver) = mpsc::channel();
        let spawned = thread::Builder::new()
            .name("media-exif-write".to_string())
            .spawn(move || {
                let result = match action {
                    ExifAction::Save => {
                        let Some(update) = update.as_ref() else {
                            return;
                        };
                        exif::write(&path, update)
                    }
                    ExifAction::RemoveGps => exif::remove_gps(&path),
                    ExifAction::ClearAll => exif::clear_metadata(&path),
                };
                let _ = sender.send(result.map_err(|error| error.to_string()));
            });
        match spawned {
            Ok(_) => {
                self.result = Some(receiver);
                self.save_path = Some(save_path);
                self.saving = true;
                self.pending = None;
                self.error = None;
                self.status = None;
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }
}

/// Draws the EXIF section. Returns the saved path when the thumbnail cache should
/// be invalidated.
pub fn show(ui: &mut Ui, state: &mut MediaExifState, path: Option<&Path>) -> Option<PathBuf> {
    state.reload(path);
    let saved = state.poll_save();
    let Some(path) = path else {
        ui.label(RichText::new(tr("media_exif.choose_file")).weak().small());
        return saved;
    };

    ui.separator();
    egui::CollapsingHeader::new(tr("media_exif.title"))
        .default_open(false)
        .show(ui, |ui| {
            if ui.small_button(tr("media_exif.reload")).clicked() {
                state.loaded_path = None;
                state.reload(Some(path));
            }
            if let Some(error) = &state.error {
                ui.label(
                    RichText::new(error)
                        .color(ui.visuals().error_fg_color)
                        .small(),
                );
            }
            if let Some(status) = &state.status {
                ui.label(RichText::new(status).weak().small());
            }
            let Some(summary) = state.summary.clone() else {
                ui.label(RichText::new(tr("media_exif.reading")).weak().small());
                return;
            };

            if summary.has_gps {
                ui.label(
                    RichText::new(tr("media_exif.gps_warning"))
                        .color(egui::Color32::from_rgb(217, 119, 6))
                        .small(),
                );
            }
            if let Some(note) = &summary.note {
                ui.label(RichText::new(note).weak().small());
            }

            if summary.writable {
                egui::Grid::new("media_exif_fields")
                    .num_columns(2)
                    .spacing([10.0, 6.0])
                    .show(ui, |ui| {
                        ui.label(tr("media_exif.description"));
                        ui.text_edit_singleline(&mut state.draft.description);
                        ui.end_row();
                        ui.label(tr("media_exif.artist"));
                        ui.text_edit_singleline(&mut state.draft.artist);
                        ui.end_row();
                        ui.label(tr("media_exif.copyright"));
                        ui.text_edit_singleline(&mut state.draft.copyright);
                        ui.end_row();
                        ui.label(tr("media_exif.date_taken"));
                        ui.text_edit_singleline(&mut state.draft.date_time_original);
                        ui.end_row();
                    });
                let dirty = state.draft != summary.editable;
                ui.label(RichText::new(tr("media_exif.write_warning")).weak().small());
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            dirty && !state.saving,
                            egui::Button::new(tr("media_exif.save")),
                        )
                        .clicked()
                    {
                        state.pending = Some(ExifAction::Save);
                    }
                    if summary.has_gps
                        && ui
                            .add_enabled(
                                !state.saving,
                                egui::Button::new(tr("media_exif.remove_gps")),
                            )
                            .clicked()
                    {
                        state.pending = Some(ExifAction::RemoveGps);
                    }
                    if !summary.fields.is_empty()
                        && ui
                            .add_enabled(
                                !state.saving,
                                egui::Button::new(tr("media_exif.remove_all")),
                            )
                            .clicked()
                    {
                        state.pending = Some(ExifAction::ClearAll);
                    }
                });
                if state.saving {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(tr("media_exif.saving"));
                    });
                }
                if let Some(action) = state.pending {
                    let backup = exif::backup_path(path);
                    let prompt = match action {
                        ExifAction::Save => tr("media_exif.confirm"),
                        ExifAction::RemoveGps => tr("media_exif.confirm_remove_gps"),
                        ExifAction::ClearAll => tr("media_exif.confirm_remove_all"),
                    };
                    let confirm = match action {
                        ExifAction::Save => tr("media_exif.confirm"),
                        ExifAction::RemoveGps => tr("media_exif.remove_gps_confirm"),
                        ExifAction::ClearAll => tr("media_exif.remove_all_confirm"),
                    };
                    ui.separator();
                    ui.label(RichText::new(prompt).strong());
                    ui.label(
                        RichText::new(tr_args(
                            "media_exif.backup_hint",
                            &[("path", backup.display().to_string())],
                        ))
                        .weak()
                        .small(),
                    );
                    ui.horizontal(|ui| {
                        if ui.button(confirm).clicked() {
                            state.start_action(path, action);
                        }
                        if ui.button(tr("common.cancel")).clicked() {
                            state.pending = None;
                        }
                    });
                }
            } else {
                ui.label(
                    RichText::new(tr("media_exif.read_only"))
                        .color(egui::Color32::from_rgb(217, 119, 6))
                        .small(),
                );
            }

            if !summary.fields.is_empty() {
                egui::CollapsingHeader::new(tr("media_exif.all_tags"))
                    .default_open(false)
                    .show(ui, |ui| {
                        for field in &summary.fields {
                            ui.label(
                                RichText::new(format!(
                                    "{} / {}: {}",
                                    field.ifd, field.tag, field.value
                                ))
                                .small(),
                            );
                        }
                    });
            }
        });
    saved
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, RawInput};

    #[test]
    fn exif_section_renders_without_a_file() {
        let ctx = Context::default();
        let mut state = MediaExifState::default();
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            assert!(show(ui, &mut state, None).is_none());
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
        assert!(state.summary.is_none());
    }
}

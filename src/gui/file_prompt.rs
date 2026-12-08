//! In-app path prompts for tree and GEDCOM file actions.

use std::path::PathBuf;

use egui::{Context, Key, Modal, RichText, TextEdit};

use crate::i18n::tr;

/// Which file action the prompt is collecting paths for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilePromptKind {
    NewTree,
    OpenTree,
    ImportGedcom,
    ImportNewTree,
    ExportGedcom,
}

impl FilePromptKind {
    fn title_key(self) -> &'static str {
        match self {
            Self::NewTree => "file_prompt.new_tree_title",
            Self::OpenTree => "file_prompt.open_tree_title",
            Self::ImportGedcom => "file_prompt.import_title",
            Self::ImportNewTree => "file_prompt.import_new_title",
            Self::ExportGedcom => "file_prompt.export_title",
        }
    }

    fn hint_key(self) -> &'static str {
        match self {
            Self::NewTree => "file_prompt.new_tree_hint",
            Self::OpenTree => "file_prompt.open_tree_hint",
            Self::ImportGedcom => "file_prompt.import_hint",
            Self::ImportNewTree => "file_prompt.import_new_hint",
            Self::ExportGedcom => "file_prompt.export_hint",
        }
    }

    fn submit_key(self) -> &'static str {
        match self {
            Self::NewTree => "file_prompt.create",
            Self::OpenTree => "file_prompt.open",
            Self::ImportGedcom | Self::ImportNewTree => "file_prompt.import",
            Self::ExportGedcom => "file_prompt.export",
        }
    }

    fn primary_label_key(self) -> &'static str {
        match self {
            Self::NewTree | Self::OpenTree => "file_prompt.database_path",
            Self::ImportGedcom | Self::ImportNewTree => "file_prompt.gedcom_file",
            Self::ExportGedcom => "file_prompt.destination",
        }
    }

    fn primary_hint(self) -> &'static str {
        match self {
            Self::NewTree | Self::OpenTree => "family_tree.db",
            Self::ImportGedcom | Self::ImportNewTree => "family.ged",
            Self::ExportGedcom => "family_tree.ged",
        }
    }

    fn has_secondary(self) -> bool {
        self == Self::ImportNewTree
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum FocusField {
    #[default]
    None,
    Primary,
    Secondary,
}

/// State for the file path modal.
#[derive(Debug, Clone, Default)]
pub struct FilePrompt {
    kind: Option<FilePromptKind>,
    primary: String,
    secondary: String,
    pub error: Option<String>,
    focus: FocusField,
}

impl FilePrompt {
    pub fn new_tree(&mut self) {
        self.begin(
            FilePromptKind::NewTree,
            default_database_path(),
            String::new(),
        );
    }

    pub fn open_tree(&mut self) {
        self.begin(FilePromptKind::OpenTree, String::new(), String::new());
    }

    pub fn import_gedcom(&mut self) {
        self.begin(FilePromptKind::ImportGedcom, String::new(), String::new());
    }

    pub fn import_new_tree(&mut self) {
        self.begin(
            FilePromptKind::ImportNewTree,
            String::new(),
            default_database_path(),
        );
    }

    pub fn export_gedcom(&mut self, default_path: PathBuf) {
        self.begin(
            FilePromptKind::ExportGedcom,
            default_path.to_string_lossy().into_owned(),
            String::new(),
        );
    }

    pub fn close(&mut self) {
        self.kind = None;
        self.error = None;
        self.focus = FocusField::None;
    }

    pub fn kind(&self) -> Option<FilePromptKind> {
        self.kind
    }

    pub fn set_primary(&mut self, path: PathBuf) {
        self.primary = path.to_string_lossy().into_owned();
        self.error = None;
        self.focus = if self.kind.is_some_and(FilePromptKind::has_secondary) {
            FocusField::Secondary
        } else {
            FocusField::Primary
        };
    }

    pub fn set_secondary(&mut self, path: PathBuf) {
        self.secondary = path.to_string_lossy().into_owned();
        self.error = None;
        self.focus = FocusField::Secondary;
    }

    fn begin(&mut self, kind: FilePromptKind, primary: String, secondary: String) {
        self.kind = Some(kind);
        self.primary = primary;
        self.secondary = secondary;
        self.error = None;
        self.focus = FocusField::Primary;
    }

    /// Validates the fields and turns them into a request.
    pub fn request(&self) -> Result<FilePromptRequest, String> {
        let kind = self
            .kind
            .ok_or_else(|| tr("file_prompt.path_required").to_string())?;
        let primary = self.primary.trim();
        if primary.is_empty() {
            return Err(tr("file_prompt.path_required").to_string());
        }
        let primary = PathBuf::from(primary);

        match kind {
            FilePromptKind::NewTree => {
                if primary.exists() {
                    Err(tr("file_prompt.target_exists").to_string())
                } else {
                    Ok(FilePromptRequest {
                        kind,
                        primary,
                        secondary: None,
                    })
                }
            }
            FilePromptKind::OpenTree => Ok(FilePromptRequest {
                kind,
                primary,
                secondary: None,
            }),
            FilePromptKind::ImportGedcom => {
                if primary.is_file() {
                    Ok(FilePromptRequest {
                        kind,
                        primary,
                        secondary: None,
                    })
                } else {
                    Err(tr("file_prompt.source_missing").to_string())
                }
            }
            FilePromptKind::ImportNewTree => {
                if !primary.is_file() {
                    return Err(tr("file_prompt.source_missing").to_string());
                }
                let secondary = self.secondary.trim();
                if secondary.is_empty() {
                    return Err(tr("file_prompt.target_required").to_string());
                }
                let target = PathBuf::from(secondary);
                if target.exists() {
                    return Err(tr("file_prompt.target_exists").to_string());
                }
                Ok(FilePromptRequest {
                    kind,
                    primary,
                    secondary: Some(target),
                })
            }
            FilePromptKind::ExportGedcom => Ok(FilePromptRequest {
                kind,
                primary,
                secondary: None,
            }),
        }
    }
}

fn default_database_path() -> String {
    dirs::document_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join("family_tree.db")
        .to_string_lossy()
        .into_owned()
}

/// A validated file action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePromptRequest {
    pub kind: FilePromptKind,
    pub primary: PathBuf,
    /// Target path for `ImportNewTree`; unused for the other modes.
    pub secondary: Option<PathBuf>,
}

/// What the modal asks the window to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilePromptEvent {
    Request(FilePromptRequest),
    BrowsePrimary,
    BrowseSecondary,
    Cancel,
}

/// Draws the modal while a kind is selected.
pub fn show(ctx: &Context, prompt: &mut FilePrompt) -> Option<FilePromptEvent> {
    let kind = prompt.kind?;
    let mut event = None;
    let modal = Modal::new(egui::Id::unique("file_prompt_modal")).show(ctx, |ui| {
        ui.set_min_width(560.0);
        ui.heading(tr(kind.title_key()));
        ui.label(RichText::new(tr(kind.hint_key())).weak().small());
        ui.add_space(8.0);

        ui.label(tr(kind.primary_label_key()));
        let mut primary_enter = false;
        ui.horizontal(|ui| {
            let width = (ui.available_width() - 92.0).max(160.0);
            let response = ui.add(
                TextEdit::singleline(&mut prompt.primary)
                    .desired_width(width)
                    .hint_text(kind.primary_hint()),
            );
            if prompt.focus == FocusField::Primary {
                response.request_focus();
                prompt.focus = FocusField::None;
            }
            primary_enter =
                response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            if ui.button(tr("file_prompt.browse")).clicked() {
                event = Some(FilePromptEvent::BrowsePrimary);
            }
        });

        let mut secondary_enter = false;
        if kind.has_secondary() {
            ui.add_space(6.0);
            ui.label(tr("file_prompt.new_tree_path"));
            ui.horizontal(|ui| {
                let width = (ui.available_width() - 92.0).max(160.0);
                let response = ui.add(
                    TextEdit::singleline(&mut prompt.secondary)
                        .desired_width(width)
                        .hint_text("family_tree.db"),
                );
                if prompt.focus == FocusField::Secondary {
                    response.request_focus();
                    prompt.focus = FocusField::None;
                }
                secondary_enter =
                    response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
                if ui.button(tr("file_prompt.browse")).clicked() {
                    event = Some(FilePromptEvent::BrowseSecondary);
                }
            });
        }

        if let Some(error) = &prompt.error {
            ui.label(
                RichText::new(error)
                    .color(ui.visuals().error_fg_color)
                    .small(),
            );
        }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(tr("common.cancel")).clicked() {
                    event = Some(FilePromptEvent::Cancel);
                }
                let submit = ui.add(egui::Button::new(
                    RichText::new(tr(kind.submit_key())).strong(),
                ));
                let entered = (primary_enter || secondary_enter) && event.is_none();
                if (submit.clicked() || entered) && event.is_none() {
                    match prompt.request() {
                        Ok(request) => {
                            prompt.error = None;
                            event = Some(FilePromptEvent::Request(request));
                        }
                        Err(message) => prompt.error = Some(message),
                    }
                }
            });
        });
    });
    if event.is_none() && modal.should_close() {
        event = Some(FilePromptEvent::Cancel);
    }
    event
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_tree_prefills_a_database_path() {
        let mut prompt = FilePrompt::default();
        prompt.new_tree();
        assert_eq!(prompt.kind(), Some(FilePromptKind::NewTree));
        assert_eq!(
            std::path::Path::new(&prompt.primary)
                .file_name()
                .and_then(|name| name.to_str()),
            Some("family_tree.db")
        );
    }

    #[test]
    fn open_tree_starts_with_an_empty_path() {
        let mut prompt = FilePrompt::default();
        prompt.open_tree();
        assert_eq!(prompt.kind(), Some(FilePromptKind::OpenTree));
        assert!(prompt.request().is_err());
    }

    #[test]
    fn import_new_requires_an_existing_source_and_a_new_target() {
        let mut prompt = FilePrompt::default();
        prompt.import_new_tree();
        assert!(prompt.request().is_err(), "blank source is rejected");

        let source =
            std::env::temp_dir().join(format!("stemma-prompt-{}.ged", uuid::Uuid::new_v4()));
        let target =
            std::env::temp_dir().join(format!("stemma-prompt-{}.db", uuid::Uuid::new_v4()));
        std::fs::write(&source, "0 HEAD\n0 TRLR\n").expect("write source");
        prompt.set_primary(source.clone());
        prompt.set_secondary(target);
        assert!(
            prompt.request().is_ok(),
            "an existing source and a new target are accepted"
        );

        prompt.set_secondary(source.clone());
        assert!(prompt.request().is_err(), "an existing target is rejected");
        let _ = std::fs::remove_file(source);
    }

    #[test]
    fn import_new_request_carries_source_and_target() {
        let mut prompt = FilePrompt::default();
        prompt.import_new_tree();
        let source =
            std::env::temp_dir().join(format!("stemma-prompt-{}.ged", uuid::Uuid::new_v4()));
        let target =
            std::env::temp_dir().join(format!("stemma-prompt-{}.db", uuid::Uuid::new_v4()));
        std::fs::write(&source, "0 HEAD\n0 TRLR\n").expect("write source");
        prompt.set_primary(source.clone());
        prompt.set_secondary(target.clone());

        let request = prompt.request().expect("valid import-new request");
        assert_eq!(request.kind, FilePromptKind::ImportNewTree);
        assert_eq!(request.primary, source);
        assert_eq!(request.secondary, Some(target));
        let _ = std::fs::remove_file(source);
    }

    #[test]
    fn import_gedcom_requires_an_existing_file() {
        let mut prompt = FilePrompt::default();
        prompt.import_gedcom();
        assert!(prompt.request().is_err());
        let missing = std::env::temp_dir().join("definitely-missing-stemma.ged");
        prompt.set_primary(missing);
        assert!(prompt.request().is_err());
    }

    #[test]
    fn renders_import_new_headless() {
        let ctx = Context::default();
        let mut prompt = FilePrompt::default();
        prompt.import_new_tree();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = show(ui.ctx(), &mut prompt);
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }
}

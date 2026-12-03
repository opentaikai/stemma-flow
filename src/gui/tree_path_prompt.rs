//! In-app path prompt for creating or opening a tree without native dialogs.

use std::path::PathBuf;

use egui::{Context, Key, Modal, RichText, TextEdit};

use crate::i18n::tr;

/// Whether the prompt creates a new tree or opens an existing one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreePathMode {
    New,
    Open,
}

impl TreePathMode {
    fn title_key(self) -> &'static str {
        match self {
            Self::New => "tree_path.new_title",
            Self::Open => "tree_path.open_title",
        }
    }

    fn submit_key(self) -> &'static str {
        match self {
            Self::New => "tree_path.create",
            Self::Open => "tree_path.open",
        }
    }
}

/// State for the create/open tree path modal.
#[derive(Debug, Clone, Default)]
pub struct TreePathPrompt {
    mode: Option<TreePathMode>,
    path: String,
    pub error: Option<String>,
    focus: bool,
}

impl TreePathPrompt {
    pub fn new_tree(&mut self) {
        self.mode = Some(TreePathMode::New);
        self.path = default_database_path();
        self.error = None;
        self.focus = true;
    }

    pub fn open_tree(&mut self) {
        self.mode = Some(TreePathMode::Open);
        self.path.clear();
        self.error = None;
        self.focus = true;
    }

    pub fn close(&mut self) {
        self.mode = None;
        self.error = None;
        self.focus = false;
    }

    pub fn mode(&self) -> Option<TreePathMode> {
        self.mode
    }

    pub fn set_path(&mut self, path: PathBuf) {
        self.path = path.to_string_lossy().into_owned();
        self.error = None;
    }

    /// Parses the path field, rejecting blank input.
    pub fn requested_path(&self) -> Result<PathBuf, &'static str> {
        let path = self.path.trim();
        if path.is_empty() {
            Err("tree_path.path_required")
        } else {
            Ok(PathBuf::from(path))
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

/// What the modal asks the window to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreePathEvent {
    Create(PathBuf),
    Open(PathBuf),
    Browse,
    Cancel,
}

/// Draws the modal while a mode is selected.
pub fn show(ctx: &Context, prompt: &mut TreePathPrompt) -> Option<TreePathEvent> {
    let mode = prompt.mode?;
    let mut event = None;
    let modal = Modal::new(egui::Id::unique("tree_path_prompt")).show(ctx, |ui| {
        ui.set_min_width(520.0);
        ui.heading(tr(mode.title_key()));
        ui.label(RichText::new(tr("tree_path.hint")).weak().small());
        ui.add_space(8.0);
        ui.label(tr("tree_path.path"));
        let response = ui.add(
            TextEdit::singleline(&mut prompt.path)
                .desired_width(f32::INFINITY)
                .hint_text("family_tree.db"),
        );
        if prompt.focus {
            response.request_focus();
            prompt.focus = false;
        }
        let submitted = response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        if let Some(error) = &prompt.error {
            ui.label(
                RichText::new(error)
                    .color(ui.visuals().error_fg_color)
                    .small(),
            );
        }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if ui.button(tr("tree_path.browse")).clicked() {
                event = Some(TreePathEvent::Browse);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(tr("common.cancel")).clicked() {
                    event = Some(TreePathEvent::Cancel);
                }
                let submit = ui.add(egui::Button::new(
                    RichText::new(tr(mode.submit_key())).strong(),
                ));
                if (submit.clicked() || (submitted && event.is_none())) && event.is_none() {
                    match prompt.requested_path() {
                        Ok(path) => {
                            prompt.error = None;
                            event = Some(match mode {
                                TreePathMode::New => TreePathEvent::Create(path),
                                TreePathMode::Open => TreePathEvent::Open(path),
                            });
                        }
                        Err(key) => prompt.error = Some(tr(key).to_string()),
                    }
                }
            });
        });
    });
    if event.is_none() && modal.should_close() {
        event = Some(TreePathEvent::Cancel);
    }
    event
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_tree_prefills_a_database_path() {
        let mut prompt = TreePathPrompt::default();
        prompt.new_tree();
        assert_eq!(prompt.mode(), Some(TreePathMode::New));
        let path = prompt.requested_path().expect("default path");
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some("family_tree.db")
        );
    }

    #[test]
    fn open_tree_starts_with_an_empty_path() {
        let mut prompt = TreePathPrompt::default();
        prompt.open_tree();
        assert_eq!(prompt.mode(), Some(TreePathMode::Open));
        assert!(prompt.requested_path().is_err());
    }

    #[test]
    fn blank_paths_are_rejected() {
        let mut prompt = TreePathPrompt::default();
        prompt.new_tree();
        prompt.path = "   ".to_string();
        assert_eq!(prompt.requested_path(), Err("tree_path.path_required"));
    }

    #[test]
    fn renders_headless() {
        let ctx = Context::default();
        let mut prompt = TreePathPrompt::default();
        prompt.new_tree();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = show(ui.ctx(), &mut prompt);
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
    }
}

//! Centered command palette for jumping between workspace views.

use egui::{Align2, Context, Key, Modifiers, RichText, ScrollArea, TextEdit, Window};

use crate::gui::view_mode::{ALL_VIEWS, ViewMode};
use crate::i18n::tr;

/// Whether the global palette shortcut was pressed this frame.
pub fn toggle_shortcut(ctx: &Context) -> bool {
    ctx.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::K))
}

/// Returns all views matching `query` case-insensitively.
pub fn filtered_views(query: &str) -> Vec<ViewMode> {
    let needle = query.trim().to_lowercase();
    ALL_VIEWS
        .into_iter()
        .filter(|view| {
            if needle.is_empty() {
                return true;
            }
            let label = view.label().to_lowercase();
            let kind = tr(view.kind().label_key()).to_lowercase();
            label.contains(&needle) || kind.contains(&needle)
        })
        .collect()
}

/// Persistent palette open/query state.
#[derive(Debug, Default)]
pub struct CommandPaletteState {
    open: bool,
    query: String,
    focus_pending: bool,
}

impl CommandPaletteState {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open(&mut self) {
        self.open = true;
        self.query.clear();
        self.focus_pending = true;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.query.clear();
        self.focus_pending = false;
    }

    pub fn toggle(&mut self) {
        if self.open {
            self.close();
        } else {
            self.open();
        }
    }

    /// Draws the palette and returns the chosen view, if any.
    pub fn show(&mut self, ctx: &Context) -> Option<ViewMode> {
        if !self.open {
            return None;
        }
        let mut chosen = None;
        let close = ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
        let results = filtered_views(&self.query);
        Window::new(tr("command_palette.title"))
            .id(egui::Id::unique("command_palette"))
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .collapsible(false)
            .resizable(false)
            .title_bar(false)
            .show(ctx, |ui| {
                ui.set_width(420.0);
                let response = ui.add(
                    TextEdit::singleline(&mut self.query)
                        .hint_text(tr("command_palette.hint"))
                        .desired_width(f32::INFINITY),
                );
                if self.focus_pending {
                    response.request_focus();
                    self.focus_pending = false;
                }
                ui.separator();
                if results.is_empty() {
                    ui.label(RichText::new(tr("command_palette.empty")).weak());
                    return;
                }
                ScrollArea::vertical()
                    .id_salt("command_palette_results")
                    .max_height(320.0)
                    .show(ui, |ui| {
                        for view in &results {
                            let text =
                                format!("{}  ·  {}", view.label(), tr(view.kind().label_key()));
                            if ui
                                .add(
                                    egui::Button::new(text)
                                        .frame(false)
                                        .min_size(egui::vec2(0.0, 24.0)),
                                )
                                .clicked()
                            {
                                chosen = Some(*view);
                            }
                        }
                    });
                if chosen.is_none()
                    && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter))
                {
                    chosen = results.first().copied();
                }
            });
        if let Some(view) = chosen {
            self.close();
            return Some(view);
        }
        if close {
            self.close();
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, RawInput};

    #[test]
    fn filtering_is_case_insensitive_and_matches_kind() {
        let all = filtered_views("");
        assert_eq!(all.len(), 14);
        let matches = filtered_views("CITATIONS");
        assert!(matches.contains(&ViewMode::Citations));
        assert!(matches.iter().all(|view| view == &ViewMode::Citations));
        let drawers = filtered_views("drawer");
        assert_eq!(drawers.len(), 10);
        assert!(drawers.iter().all(|view| view.is_drawer()));
        assert!(filtered_views("no such view").is_empty());
    }

    #[test]
    fn shortcut_toggles_the_palette_state() {
        let mut state = CommandPaletteState::default();
        assert!(!state.is_open());
        state.toggle();
        assert!(state.is_open());
        state.toggle();
        assert!(!state.is_open());
    }

    #[test]
    fn shortcut_event_is_consumed() {
        let ctx = Context::default();
        let mut triggered = false;
        let input = RawInput {
            events: vec![Event::Key {
                key: Key::K,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            }],
            ..RawInput::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            triggered = toggle_shortcut(ui.ctx());
        });
        output.textures_delta.clear();
        assert!(triggered);
    }

    #[test]
    fn palette_focuses_input_and_enter_selects_the_first_view() {
        let ctx = Context::default();
        let mut state = CommandPaletteState::default();
        state.open();
        let mut output = ctx.run_ui(RawInput::default(), |_ui| {
            let _ = state.show(&ctx);
        });
        output.textures_delta.clear();
        assert!(ctx.memory(|memory| memory.focused().is_some()));

        let mut chosen = None;
        let input = RawInput {
            events: vec![Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }],
            ..RawInput::default()
        };
        let mut output = ctx.run_ui(input, |_ui| {
            chosen = state.show(&ctx);
        });
        output.textures_delta.clear();
        assert_eq!(chosen, Some(ViewMode::Graph));
        assert!(!state.is_open());
    }

    #[test]
    fn escape_closes_the_palette() {
        let ctx = Context::default();
        let mut state = CommandPaletteState::default();
        state.open();
        let mut output = ctx.run_ui(
            RawInput {
                events: vec![Event::Key {
                    key: Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
                ..RawInput::default()
            },
            |_ui| {},
        );
        output.textures_delta.clear();
        assert!(state.show(&ctx).is_none());
        assert!(!state.is_open());
    }
}

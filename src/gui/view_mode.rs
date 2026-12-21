//! Unified workspace view modes and the primary toolbar controls.

use egui::vec2;
use egui::{Align, Button, Color32, CornerRadius, Layout, Response, RichText, Stroke, Ui};

use crate::i18n::{tr, tr_args};

/// Every view available in the normal workspace.
///
/// Primary modes fill the central workspace. Secondary modes open as a
/// reference drawer while the graph stays mounted in the central panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ViewMode {
    #[default]
    Graph,
    People,
    Map,
    Media,
    Couples,
    Associations,
    Places,
    Events,
    Research,
    Notes,
    Citations,
    Sources,
    Repositories,
    FactTypes,
}

/// How a view is presented in the workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewKind {
    Mode,
    Drawer,
}

impl ViewKind {
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Mode => "view_mode.kind_mode",
            Self::Drawer => "view_mode.kind_drawer",
        }
    }
}

/// One weak-headed group inside the `More` dropdown.
#[derive(Debug, Clone, Copy)]
pub struct DrawerViewGroup {
    pub label_key: &'static str,
    pub views: &'static [ViewMode],
}

pub const PRIMARY_VIEWS: [ViewMode; 4] = [
    ViewMode::Graph,
    ViewMode::People,
    ViewMode::Map,
    ViewMode::Media,
];

pub const DRAWER_VIEW_GROUPS: [DrawerViewGroup; 4] = [
    DrawerViewGroup {
        label_key: "view_mode.group_relationships",
        views: &[ViewMode::Couples, ViewMode::Associations],
    },
    DrawerViewGroup {
        label_key: "view_mode.group_context",
        views: &[ViewMode::Places, ViewMode::Events],
    },
    DrawerViewGroup {
        label_key: "view_mode.group_evidence",
        views: &[
            ViewMode::Research,
            ViewMode::Notes,
            ViewMode::Citations,
            ViewMode::Sources,
            ViewMode::Repositories,
        ],
    },
    DrawerViewGroup {
        label_key: "view_mode.group_schema",
        views: &[ViewMode::FactTypes],
    },
];

pub const ALL_VIEWS: [ViewMode; 14] = [
    ViewMode::Graph,
    ViewMode::People,
    ViewMode::Map,
    ViewMode::Media,
    ViewMode::Couples,
    ViewMode::Associations,
    ViewMode::Places,
    ViewMode::Events,
    ViewMode::Research,
    ViewMode::Notes,
    ViewMode::Citations,
    ViewMode::Sources,
    ViewMode::Repositories,
    ViewMode::FactTypes,
];

impl ViewMode {
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Graph => "view_mode.graph",
            Self::People => "tabs.people",
            Self::Map => "tabs.map",
            Self::Media => "tabs.media",
            Self::Couples => "tabs.couples",
            Self::Associations => "tabs.associations",
            Self::Places => "tabs.places",
            Self::Events => "tabs.events",
            Self::Research => "tabs.research",
            Self::Notes => "tabs.notes",
            Self::Citations => "tabs.citations",
            Self::Sources => "tabs.sources",
            Self::Repositories => "tabs.repositories",
            Self::FactTypes => "tabs.fact_types",
        }
    }

    pub fn label(self) -> String {
        tr(self.label_key()).to_string()
    }

    pub fn kind(self) -> ViewKind {
        if self.is_primary() {
            ViewKind::Mode
        } else {
            ViewKind::Drawer
        }
    }

    pub fn is_primary(self) -> bool {
        matches!(self, Self::Graph | Self::People | Self::Map | Self::Media)
    }

    pub fn is_drawer(self) -> bool {
        !self.is_primary()
    }

    /// Primary tab that should look selected while this view is active.
    pub fn primary_background(self) -> Self {
        if self.is_primary() { self } else { Self::Graph }
    }
}

/// Label for the secondary drawer menu trigger.
pub fn more_label(active: ViewMode) -> String {
    if active.is_drawer() {
        tr_args(
            "view_mode.more_active",
            &[("name", active.label().to_string())],
        )
    } else {
        tr("view_mode.more").to_string()
    }
}

fn pill_button(ui: &mut Ui, label: &str, selected: bool) -> Response {
    let visuals = ui.visuals();
    let (fill, text_color, stroke) = if selected {
        (
            visuals.selection.bg_fill,
            Color32::WHITE,
            Stroke::new(1.0, visuals.selection.bg_fill),
        )
    } else {
        (
            Color32::TRANSPARENT,
            visuals.text_color(),
            Stroke::new(1.0, visuals.widgets.noninteractive.bg_stroke.color),
        )
    };
    ui.add(
        Button::new(RichText::new(label).color(text_color))
            .fill(fill)
            .stroke(stroke)
            .corner_radius(CornerRadius::same(14))
            .min_size(vec2(0.0, 26.0)),
    )
}

/// Draws the four primary mode pills. Returns true when the active view changed.
pub fn primary_buttons(ui: &mut Ui, active: &mut ViewMode) -> bool {
    let mut changed = false;
    let selected_primary = active.primary_background();
    for view in PRIMARY_VIEWS {
        let response = pill_button(ui, &view.label(), view == selected_primary);
        if response.clicked() {
            *active = view;
            changed = true;
        }
    }
    changed
}

/// Draws the grouped `More` drawer menu. Returns true when a drawer was chosen.
pub fn more_menu(ui: &mut Ui, active: &mut ViewMode) -> bool {
    let label = more_label(*active);
    let text = if active.is_drawer() {
        RichText::new(label).color(ui.visuals().selection.bg_fill)
    } else {
        RichText::new(label)
    };
    let mut chosen = None;
    ui.menu_button(text, |ui| {
        for (index, group) in DRAWER_VIEW_GROUPS.iter().enumerate() {
            if index > 0 {
                ui.separator();
            }
            ui.label(RichText::new(tr(group.label_key)).weak().small());
            for &view in group.views {
                if ui.selectable_label(*active == view, view.label()).clicked() {
                    chosen = Some(view);
                    ui.close();
                }
            }
        }
    });
    if let Some(view) = chosen {
        *active = view;
        true
    } else {
        false
    }
}

/// Compact right-aligned command palette trigger.
pub fn search_button(ui: &mut Ui) -> bool {
    ui.add(
        Button::new(RichText::new(tr("view_mode.search")).weak())
            .corner_radius(CornerRadius::same(6)),
    )
    .on_hover_text(tr("view_mode.search_tooltip"))
    .clicked()
}

/// Draws a horizontal row with primary tabs and the drawer menu.
pub fn show_buttons(ui: &mut Ui, active: &mut ViewMode) -> bool {
    let mut changed = primary_buttons(ui, active);
    changed |= more_menu(ui, active);
    changed
}

/// Lays out the right-hand search button inside the current toolbar row.
pub fn right_cluster(ui: &mut Ui) -> bool {
    ui.with_layout(Layout::right_to_left(Align::Center), search_button)
        .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, RawInput};

    #[test]
    fn primary_and_drawer_views_are_partitioned() {
        assert_eq!(PRIMARY_VIEWS.len(), 4);
        assert_eq!(ALL_VIEWS.len(), 14);
        assert_eq!(ALL_VIEWS.iter().filter(|view| view.is_drawer()).count(), 10);
        assert!(ViewMode::default().is_primary());
        assert!(ViewMode::Citations.is_drawer());
        assert_eq!(ViewMode::Citations.primary_background(), ViewMode::Graph);
    }

    #[test]
    fn drawer_groups_cover_every_secondary_view_once() {
        let grouped: Vec<ViewMode> = DRAWER_VIEW_GROUPS
            .iter()
            .flat_map(|group| group.views.iter().copied())
            .collect();
        assert_eq!(grouped.len(), 10);
        for view in ALL_VIEWS.into_iter().filter(|view| view.is_drawer()) {
            assert_eq!(
                grouped
                    .iter()
                    .filter(|candidate| **candidate == view)
                    .count(),
                1,
                "{view:?} must appear in exactly one group"
            );
        }
    }

    #[test]
    fn more_label_reflects_the_active_drawer() {
        assert_eq!(more_label(ViewMode::Graph), "More");
        assert_eq!(more_label(ViewMode::FactTypes), "More: Fact Types");
    }

    #[test]
    fn toolbar_renders_headless() {
        let ctx = Context::default();
        let mut active = ViewMode::Graph;
        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            show_buttons(ui, &mut active);
            right_cluster(ui);
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty());
        assert_eq!(active, ViewMode::Graph);
    }
}

//! Canvas viewport, scene and transient drag state.

use egui::Rect;

use crate::gui::canvas::ViewportState;
use crate::gui::connectors::ConnectorCache;
use crate::gui::layout::TreeScene;

use super::loading::empty_scene;

/// Viewport, scene and transient drag state for the graph canvas.
pub(in crate::gui) struct CanvasState {
    pub(super) viewport: ViewportState,
    pub(super) scene: TreeScene,
    pub(super) connectors: ConnectorCache,
    pub(super) pending_framing: bool,
    pub(super) drag_started_on_node: bool,
}

impl Default for CanvasState {
    fn default() -> Self {
        Self {
            viewport: ViewportState::default(),
            scene: empty_scene(),
            connectors: ConnectorCache::default(),
            pending_framing: false,
            drag_started_on_node: false,
        }
    }
}

impl CanvasState {
    /// Replaces the scene and widens its bounds to include the connectors.
    pub(super) fn replace_scene(&mut self, mut scene: TreeScene) {
        self.connectors = ConnectorCache::new(&scene);
        if let Some(bounds) = self.connectors.bounds() {
            scene.bounds = scene.bounds.union(bounds);
        }
        self.scene = scene;
    }

    /// Scales and centres the whole scene inside `viewport_rect`.
    pub(super) fn fit_scene(&mut self, viewport_rect: Rect) {
        self.viewport.fit_to(self.scene.bounds, viewport_rect);
    }
}

//! Orthogonal family connector painting.

use egui::{Color32, Painter, Rect, Stroke};

use crate::connectors::ConnectorCache;
use crate::gui::canvas::ViewportState;

const LINE_COLOR: Color32 = Color32::from_gray(140);
const BASE_WIDTH: f32 = 1.5;
const MIN_WIDTH: f32 = 1.0;

/// Paints every on-screen connector with a zoom-scaled stroke; segments
/// leaving the viewport are culled before hitting the painter.
pub fn paint_connectors(
    painter: &Painter,
    cache: &ConnectorCache,
    viewport: &ViewportState,
    viewport_rect: Rect,
) {
    let stroke = Stroke::new((BASE_WIDTH * viewport.zoom).max(MIN_WIDTH), LINE_COLOR);
    for (segment, bounds) in cache.segments() {
        if !viewport.is_visible(bounds, viewport_rect) {
            continue;
        }
        let [start, end] = segment;
        painter.line_segment(
            [
                viewport.canvas_to_screen(start, viewport_rect),
                viewport.canvas_to_screen(end, viewport_rect),
            ],
            stroke,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{TreeScene, UnionGeom, V_GAP};
    use egui::{Context, RawInput};
    use emath::{Pos2, Rect, vec2};

    fn union(
        spouse_line: Option<[Pos2; 2]>,
        union: Pos2,
        trunk_y: f32,
        children: Vec<Pos2>,
    ) -> UnionGeom {
        UnionGeom {
            family_id: "f1".to_string(),
            parents: Vec::new(),
            spouse_line,
            union,
            trunk_y,
            trunk_lane: 0,
            parent_rank_y: trunk_y - V_GAP * 0.5,
            children: children
                .into_iter()
                .enumerate()
                .map(|(index, anchor)| (format!("c{index}"), anchor))
                .collect(),
        }
    }

    fn connection_scene() -> TreeScene {
        TreeScene {
            nodes: Vec::new(),
            unions: vec![union(
                Some([Pos2::new(0.0, 0.0), Pos2::new(60.0, 0.0)]),
                Pos2::new(30.0, 0.0),
                100.0,
                vec![Pos2::new(30.0, 200.0)],
            )],
            bounds: Rect::from_min_size(Pos2::ZERO, vec2(100.0, 260.0)),
        }
    }

    #[test]
    fn painted_connectors_survive_a_headless_frame() {
        let ctx = Context::default();
        let scene = connection_scene();
        let viewport = ViewportState::default();
        let viewport_rect = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));

        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            paint_connectors(
                ui.painter(),
                &ConnectorCache::new(&scene),
                &viewport,
                viewport_rect,
            );
        });
        assert!(!output.shapes.is_empty(), "connectors are painted");
        output.textures_delta.clear();

        let mut panned = viewport;
        panned.pan = vec2(50_000.0, 0.0);
        let mut culled = ctx.run_ui(RawInput::default(), |ui| {
            paint_connectors(
                ui.painter(),
                &ConnectorCache::new(&scene),
                &panned,
                viewport_rect,
            );
        });
        culled.textures_delta.clear();
        assert!(
            culled.shapes.is_empty(),
            "segments off-screen must be culled"
        );
    }
}

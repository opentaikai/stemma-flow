//! Person node painting and pointer hit testing.

use std::collections::HashMap;

use egui::text::{LayoutJob, TextWrapping};
use egui::{Align2, Color32, CornerRadius, FontId, Painter, Pos2, Rect, Stroke, StrokeKind, vec2};

use crate::model::person_badge::PersonBadge;

use super::canvas::ViewportState;
use super::layout::{BranchToggle, NodeGeom, TreeScene};
use super::theme::CanvasPalette;

const SELECTED_BORDER: Color32 = Color32::from_rgb(59, 130, 246);
const CORNER: CornerRadius = CornerRadius::same(8);
const SELECTION_WIDTH: f32 = 2.0;
const BORDER_WIDTH: f32 = 1.0;
const NAME_FONT_BASE: f32 = 13.0;
const NAME_FONT_MIN: f32 = 7.0;
const NAME_FONT_MAX: f32 = 24.0;
const LIFESPAN_FONT_BASE: f32 = 10.0;
const TOGGLE_SIZE: f32 = 20.0;
const TOGGLE_MARGIN: f32 = 5.0;

/// Below this zoom, cards are drawn without text or badges.
pub const LOD_CARDS_ONLY_ZOOM: f32 = 0.30;
/// At and above this zoom, full card details are shown.
pub const LOD_FULL_ZOOM: f32 = 0.72;

/// Level of detail used when painting nodes at the current zoom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NodeLod {
    CardsOnly,
    Compact,
    Full,
}

pub fn node_lod(zoom: f32) -> NodeLod {
    if zoom < LOD_CARDS_ONLY_ZOOM {
        NodeLod::CardsOnly
    } else if zoom < LOD_FULL_ZOOM {
        NodeLod::Compact
    } else {
        NodeLod::Full
    }
}

/// Canvas-space rectangle of a node's branch disclosure control.
pub fn toggle_rect(node: &NodeGeom) -> Option<Rect> {
    node.branch_toggle.map(|_| {
        let size = TOGGLE_SIZE.min(node.bounds.width() * 0.35);
        Rect::from_min_size(
            Pos2::new(
                node.bounds.max.x - size - TOGGLE_MARGIN,
                node.bounds.min.y + TOGGLE_MARGIN,
            ),
            vec2(size, size),
        )
    })
}

/// Finds the topmost node containing `canvas_pos` (the node painted last
/// wins) for selection clicks.
pub fn hit_test(scene: &TreeScene, canvas_pos: Pos2) -> Option<&NodeGeom> {
    scene
        .nodes
        .iter()
        .rev()
        .find(|node| node.bounds.contains(canvas_pos))
}

/// Finds the topmost branch disclosure control containing `canvas_pos`.
pub fn hit_test_toggle(scene: &TreeScene, canvas_pos: Pos2) -> Option<&NodeGeom> {
    scene
        .nodes
        .iter()
        .rev()
        .find(|node| toggle_rect(node).is_some_and(|rect| rect.contains(canvas_pos)))
}

fn truncated_galley(
    painter: &Painter,
    text: &str,
    font_id: FontId,
    color: Color32,
    max_width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_string(), font_id, color);
    job.wrap = TextWrapping::truncate_at_width(max_width.max(0.0));
    painter.layout_job(job)
}

fn wrapped_name_galley(
    painter: &Painter,
    text: &str,
    font_id: FontId,
    color: Color32,
    max_width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = LayoutJob::simple_singleline(text.to_string(), font_id, color);
    job.wrap = TextWrapping {
        max_width: max_width.max(0.0),
        max_rows: 2,
        break_anywhere: false,
        overflow_character: Some('…'),
    };
    painter.layout_job(job)
}

/// Highlighted person IDs passed to the node painter.
#[derive(Debug, Clone, Copy, Default)]
pub struct NodeHighlights<'a> {
    pub selected: Option<&'a str>,
    pub root: Option<&'a str>,
}

/// Paints every on-screen node: rounded card, subtle border/shadow, optional
/// lifespan and badges, and branch controls. Off-screen nodes are culled
/// before any text layout happens.
pub fn paint_nodes(
    painter: &Painter,
    scene: &TreeScene,
    viewport: &ViewportState,
    viewport_rect: Rect,
    highlights: NodeHighlights<'_>,
    badges: &HashMap<String, Vec<PersonBadge>>,
    palette: &CanvasPalette,
) {
    let lod = node_lod(viewport.zoom);
    let name_font =
        FontId::proportional((NAME_FONT_BASE * viewport.zoom).clamp(NAME_FONT_MIN, NAME_FONT_MAX));
    let lifespan_font =
        FontId::proportional((LIFESPAN_FONT_BASE * viewport.zoom).clamp(NAME_FONT_MIN, 14.0));
    let chip_font = FontId::proportional((10.0 * viewport.zoom).clamp(8.0, 14.0));

    for node in &scene.nodes {
        if !viewport.is_visible(node.bounds, viewport_rect) {
            continue;
        }
        let screen_rect = viewport.screen_rect(node.bounds, viewport_rect);
        let corner = CORNER;

        let shadow_rect = screen_rect.translate(vec2(0.0, (2.0 * viewport.zoom).clamp(0.5, 3.0)));
        painter.rect_filled(shadow_rect, corner, palette.node_shadow);
        painter.rect_filled(screen_rect, corner, palette.node_fill);

        let colored: Vec<&PersonBadge> = badges
            .get(&node.person_id)
            .into_iter()
            .flatten()
            .filter(|badge| badge.color.is_some())
            .collect();
        if lod != NodeLod::CardsOnly
            && let Some(color) = colored.first().and_then(|badge| badge.color)
        {
            let stripe = Rect::from_min_max(
                screen_rect.min,
                Pos2::new(
                    screen_rect.min.x + (4.0 * viewport.zoom).max(2.0),
                    screen_rect.max.y,
                ),
            );
            painter.rect_filled(
                stripe,
                CornerRadius::ZERO,
                crate::gui::labels::color32(color),
            );
        }

        if highlights.selected == Some(node.person_id.as_str()) {
            painter.rect_stroke(
                screen_rect,
                corner,
                Stroke::new(SELECTION_WIDTH, SELECTED_BORDER),
                StrokeKind::Outside,
            );
        } else {
            painter.rect_stroke(
                screen_rect,
                corner,
                Stroke::new(BORDER_WIDTH, palette.node_border),
                StrokeKind::Outside,
            );
        }
        let is_root = highlights.root == Some(node.person_id.as_str());
        if is_root {
            painter.rect_stroke(
                screen_rect,
                corner,
                Stroke::new(2.5, palette.root_accent),
                StrokeKind::Inside,
            );
        }

        if lod == NodeLod::CardsOnly {
            continue;
        }

        let padding = (10.0 * viewport.zoom).clamp(4.0, 14.0);
        let toggle_reserve = if node.branch_toggle.is_some() {
            (24.0 * viewport.zoom).max(10.0)
        } else {
            0.0
        };
        let text_x = screen_rect.min.x + padding;
        let max_text_width = (screen_rect.width() - padding * 2.0 - toggle_reserve).max(0.0);

        let name_galley = wrapped_name_galley(
            painter,
            &node.display_name,
            name_font.clone(),
            palette.node_text,
            max_text_width,
        );
        let show_lifespan = lod == NodeLod::Full && node.lifespan.is_some();
        let show_badges = lod == NodeLod::Full && !colored.is_empty();
        let stacked = show_lifespan || show_badges;

        let name_y = if stacked {
            screen_rect.min.y + (7.0 * viewport.zoom).clamp(3.0, 10.0)
        } else {
            screen_rect.center().y - name_galley.size().y * 0.5
        };
        painter.galley(
            Pos2::new(text_x, name_y),
            name_galley.clone(),
            palette.node_text,
        );

        if show_lifespan && let Some(lifespan) = node.lifespan.as_deref() {
            let lifespan_galley = truncated_galley(
                painter,
                lifespan,
                lifespan_font.clone(),
                palette.node_muted,
                max_text_width,
            );
            let lifespan_y = name_y + name_galley.size().y + viewport.zoom;
            painter.galley(
                Pos2::new(text_x, lifespan_y),
                lifespan_galley,
                palette.node_muted,
            );
        }

        if show_badges {
            let chip_height = (13.0 * viewport.zoom).clamp(11.0, 20.0);
            let chip_y = screen_rect.max.y - chip_height - (3.0 * viewport.zoom).max(1.0);
            let mut chip_x = screen_rect.min.x + (8.0 * viewport.zoom).max(4.0);
            let gap = (4.0 * viewport.zoom).max(2.0);
            let mut chips: Vec<(String, u32)> = colored
                .iter()
                .take(2)
                .map(|badge| {
                    (
                        crate::gui::layout::truncate_name(&badge.name, 9),
                        badge.color.unwrap_or(0),
                    )
                })
                .collect();
            if colored.len() > 2 {
                chips.pop();
                chips.push((format!("+{}", colored.len() - 1), 0x6b7280));
            }
            for (text, color) in chips {
                let color = crate::gui::labels::color32(color);
                let galley = painter.layout_no_wrap(text, chip_font.clone(), text_on(color));
                let width = galley.size().x + (6.0 * viewport.zoom).max(4.0);
                let rect = Rect::from_min_size(Pos2::new(chip_x, chip_y), vec2(width, chip_height));
                painter.rect_filled(rect, CornerRadius::same(3), color);
                painter.galley(
                    Pos2::new(
                        rect.min.x + (3.0 * viewport.zoom).max(2.0),
                        rect.center().y - galley.size().y * 0.5,
                    ),
                    galley,
                    text_on(color),
                );
                chip_x += width + gap;
            }
        }

        if is_root {
            let root_font = FontId::proportional((10.0 * viewport.zoom).clamp(7.0, 14.0));
            let root_galley = painter.layout_no_wrap(
                crate::i18n::tr("root.badge").to_string(),
                root_font,
                Color32::from_rgb(31, 22, 4),
            );
            let tab_height = (16.0 * viewport.zoom).clamp(10.0, 20.0);
            let pad_x = (5.0 * viewport.zoom).clamp(3.0, 7.0);
            let tab_width = root_galley.size().x + pad_x * 2.0;
            let tab_x = screen_rect.min.x + (6.0 * viewport.zoom).clamp(2.0, 8.0);
            let tab_y = screen_rect.min.y - tab_height * 0.65;
            let tab_rect =
                Rect::from_min_size(Pos2::new(tab_x, tab_y), vec2(tab_width, tab_height));
            painter.rect_filled(tab_rect, CornerRadius::same(4), palette.root_accent);
            painter.galley(
                Pos2::new(
                    tab_rect.min.x + pad_x,
                    tab_rect.center().y - root_galley.size().y * 0.5,
                ),
                root_galley,
                Color32::from_rgb(31, 22, 4),
            );
        }

        if let Some(toggle) = node.branch_toggle
            && let Some(toggle_canvas) = toggle_rect(node)
        {
            let rect = viewport.screen_rect(toggle_canvas, viewport_rect);
            let (fill, symbol) = match toggle {
                BranchToggle::Expand(_) => (Color32::from_rgb(37, 99, 235), "+"),
                BranchToggle::Collapse => (Color32::from_rgb(100, 116, 139), "−"),
            };
            painter.rect_filled(rect, CornerRadius::same(4), fill);
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                symbol,
                FontId::proportional((12.0 * viewport.zoom).clamp(8.0, 16.0)),
                Color32::WHITE,
            );
        }
    }
}

fn text_on(color: Color32) -> Color32 {
    let luminance = 0.299 * color.r() as f32 + 0.587 * color.g() as f32 + 0.114 * color.b() as f32;
    if luminance > 150.0 {
        Color32::from_gray(20)
    } else {
        Color32::from_gray(250)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::layout::TreeScene;
    use egui::{Context, vec2};

    fn node(id: &str, min: Pos2, size: egui::Vec2) -> NodeGeom {
        NodeGeom {
            person_id: id.to_string(),
            display_name: id.to_string(),
            lifespan: None,
            branch_toggle: None,
            bounds: Rect::from_min_size(min, size),
        }
    }

    fn scene(nodes: Vec<NodeGeom>) -> TreeScene {
        TreeScene {
            nodes,
            unions: Vec::new(),
            bounds: Rect::from_min_size(Pos2::ZERO, vec2(0.0, 0.0)),
        }
    }

    fn palette() -> CanvasPalette {
        CanvasPalette::for_dark_mode(false)
    }

    #[test]
    fn hit_test_matches_node_bounds() {
        let scene = scene(vec![node("a", Pos2::new(0.0, 0.0), vec2(140.0, 56.0))]);

        let inside = hit_test(&scene, Pos2::new(70.0, 28.0));
        assert_eq!(
            inside.map(|found| found.person_id.as_str()),
            Some("a"),
            "click inside the node selects it"
        );

        assert!(
            hit_test(&scene, Pos2::new(200.0, 200.0)).is_none(),
            "click outside the node selects nothing"
        );
        assert!(
            hit_test(&scene, Pos2::new(-1.0, 28.0)).is_none(),
            "the node edge is exclusive at the minimum corner"
        );
    }

    #[test]
    fn hit_test_prefers_the_topmost_node() {
        let scene = scene(vec![
            node("under", Pos2::new(0.0, 0.0), vec2(200.0, 56.0)),
            node("over", Pos2::new(100.0, 0.0), vec2(200.0, 56.0)),
        ]);
        let hit = hit_test(&scene, Pos2::new(150.0, 28.0))
            .unwrap_or_else(|| panic!("overlapping region must hit"));
        assert_eq!(hit.person_id, "over", "the later-painted node wins");

        let only_left = hit_test(&scene, Pos2::new(50.0, 28.0))
            .unwrap_or_else(|| panic!("left strip must hit"));
        assert_eq!(only_left.person_id, "under");
    }

    #[test]
    fn hit_test_on_empty_scene_selects_nothing() {
        assert!(hit_test(&scene(Vec::new()), Pos2::new(10.0, 10.0)).is_none());
    }

    #[test]
    fn branch_toggle_hit_test_finds_the_disclosure_control() {
        let mut branch = node("a", Pos2::ZERO, vec2(140.0, 64.0));
        branch.branch_toggle = Some(BranchToggle::Expand(3));
        let scene = scene(vec![branch]);
        let rect = toggle_rect(&scene.nodes[0]).expect("toggle rect");
        assert_eq!(
            hit_test_toggle(&scene, rect.center()).map(|node| node.person_id.as_str()),
            Some("a")
        );
        assert!(hit_test_toggle(&scene, Pos2::new(20.0, 30.0)).is_none());
    }

    #[test]
    fn lod_simplifies_cards_when_zoomed_far_out() {
        assert_eq!(node_lod(0.1), NodeLod::CardsOnly);
        assert_eq!(node_lod(0.5), NodeLod::Compact);
        assert_eq!(node_lod(1.0), NodeLod::Full);
    }

    #[test]
    fn names_wrap_to_two_lines_and_only_then_elide() {
        let ctx = Context::default();
        let mut fits_two = false;
        let mut too_long = false;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let font = FontId::proportional(NAME_FONT_BASE);
            let galley = wrapped_name_galley(
                ui.painter(),
                "Иннокентий Александрович",
                font.clone(),
                Color32::BLACK,
                96.0,
            );
            fits_two = galley.rows.len() == 2 && !galley.elided;
            let galley = wrapped_name_galley(
                ui.painter(),
                "Иннокентий Александрович Константинович",
                font,
                Color32::BLACK,
                96.0,
            );
            too_long = galley.rows.len() == 2 && galley.elided;
        });
        output.textures_delta.clear();
        assert!(fits_two, "a long name should wrap onto two lines");
        assert!(
            too_long,
            "a name exceeding two lines should elide on the second line"
        );
    }

    fn paint_shape_count(zoom: f32, selected: Option<&str>, root: Option<&str>) -> usize {
        let ctx = Context::default();
        let scene = scene(vec![node("a", Pos2::ZERO, vec2(140.0, 80.0))]);
        let viewport = ViewportState {
            pan: vec2(0.0, 0.0),
            zoom,
        };
        let viewport_rect = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            paint_nodes(
                ui.painter(),
                &scene,
                &viewport,
                viewport_rect,
                NodeHighlights { selected, root },
                &HashMap::new(),
                &palette(),
            );
        });
        output.textures_delta.clear();
        output.shapes.len()
    }

    #[test]
    fn root_card_adds_highlight_and_survives_selection_and_low_zoom() {
        let plain = paint_shape_count(1.0, None, None);
        let root = paint_shape_count(1.0, None, Some("a"));
        let selected_root = paint_shape_count(1.0, Some("a"), Some("a"));
        assert!(root > plain, "root card paints its gold border and tab");
        assert!(
            selected_root > plain,
            "a selected root keeps both selection and root styling"
        );
        let low_plain = paint_shape_count(0.2, None, None);
        let low_root = paint_shape_count(0.2, None, Some("a"));
        assert!(
            low_root > low_plain,
            "the root border remains visible at cards-only zoom"
        );
    }

    #[test]
    fn paint_nodes_draws_coloured_badges() {
        use crate::model::person_badge::{BadgeKind, PersonBadge};

        let ctx = Context::default();
        let scene = scene(vec![node("a", Pos2::ZERO, vec2(140.0, 56.0))]);
        let viewport = ViewportState::default();
        let viewport_rect = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
        let mut badges: HashMap<String, Vec<PersonBadge>> = HashMap::new();
        badges.insert(
            "a".to_string(),
            vec![
                PersonBadge {
                    name: "Maternal".to_string(),
                    color: Some(0xff3366),
                    kind: BadgeKind::Group,
                },
                PersonBadge {
                    name: "Brick wall".to_string(),
                    color: Some(0x33aa66),
                    kind: BadgeKind::Label,
                },
            ],
        );
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            paint_nodes(
                ui.painter(),
                &scene,
                &viewport,
                viewport_rect,
                NodeHighlights::default(),
                &badges,
                &palette(),
            );
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty(), "badges are painted");
    }

    #[test]
    fn paint_nodes_renders_headless_without_panicking() {
        let ctx = Context::default();
        let scene = scene(vec![node("a", Pos2::ZERO, vec2(140.0, 56.0))]);
        let viewport = ViewportState::default();
        let viewport_rect = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));

        let mut on_screen = ctx.run_ui(egui::RawInput::default(), |ui| {
            paint_nodes(
                ui.painter(),
                &scene,
                &viewport,
                viewport_rect,
                NodeHighlights {
                    selected: Some("a"),
                    root: None,
                },
                &HashMap::new(),
                &palette(),
            );
        });
        assert!(!on_screen.shapes.is_empty(), "visible node is painted");
        on_screen.textures_delta.clear();

        let mut panned = viewport;
        panned.pan = vec2(50_000.0, 0.0);
        let mut culled = ctx.run_ui(egui::RawInput::default(), |ui| {
            paint_nodes(
                ui.painter(),
                &scene,
                &panned,
                viewport_rect,
                NodeHighlights::default(),
                &HashMap::new(),
                &palette(),
            );
        });
        culled.textures_delta.clear();
        assert!(
            culled.shapes.is_empty(),
            "off-screen nodes must be culled before painting"
        );
    }
}

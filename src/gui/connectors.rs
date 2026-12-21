//! Orthogonal family connector routing and painting.

use egui::{Color32, Painter, Pos2, Rect, Stroke};

use super::canvas::ViewportState;
use super::layout::{NodeGeom, RANK_PITCH, TreeScene};

#[cfg(test)]
const LINE_COLOR: Color32 = Color32::from_gray(140);
/// Small clearance used when a long edge has to detour around a node row.
const ROUTE_GAP: f32 = 8.0;
const BASE_WIDTH: f32 = 1.5;
const MIN_WIDTH: f32 = 1.0;
/// Gap left in a horizontal trunk where an unrelated vertical crosses it.
const CROSSING_GAP: f32 = 5.0;

/// One straight connector segment in canvas coordinates: `[start, end]`.
pub type Segment = [Pos2; 2];

/// Screen-independent connector geometry reused across pan/zoom frames.
#[derive(Debug, Clone, Default)]
pub struct ConnectorCache {
    segments: Vec<CachedSegment>,
}

#[derive(Debug, Clone)]
struct CachedSegment {
    segment: Segment,
    bounds: Rect,
}

impl ConnectorCache {
    pub fn new(scene: &TreeScene) -> Self {
        let segments = build_segments(scene)
            .into_iter()
            .map(|segment| {
                let [start, end] = segment;
                CachedSegment {
                    segment,
                    bounds: Rect::from_two_pos(start, end).expand(BASE_WIDTH),
                }
            })
            .collect();
        Self { segments }
    }

    pub fn len(&self) -> usize {
        self.segments.len()
    }

    /// Canvas-space bounds covering every cached segment.
    pub fn bounds(&self) -> Option<Rect> {
        self.segments
            .iter()
            .map(|segment| segment.bounds)
            .reduce(Rect::union)
    }

    pub fn is_empty(&self) -> bool {
        self.segments.is_empty()
    }
}

/// Builds the orthogonal connector route for every union: the spouse bar,
/// a drop line to the trunk row anchored half a rank gap below the
/// couple, the branch itself spanning all children, and one drop per
/// child. Multi-rank child edges detour around intermediate node rows.
/// Degenerate (zero-length) segments are skipped. Pure geometry,
/// unit-tested without a UI.
///
/// Unrelated crossings get a small visual gap. Use
/// [`build_continuous_segments`] for static reports that need continuous lines.
pub fn build_segments(scene: &TreeScene) -> Vec<Segment> {
    build_segments_with(scene, true)
}

/// Builds connector routes for static reports.
///
/// The routing matches [`build_segments`], but horizontal trunks stay
/// continuous at unrelated crossings.
pub fn build_continuous_segments(scene: &TreeScene) -> Vec<Segment> {
    build_segments_with(scene, false)
}

fn build_segments_with(scene: &TreeScene, separate_crossings: bool) -> Vec<Segment> {
    let mut segments = Vec::new();
    let mut long_edges: Vec<(Pos2, f32, f32, &str)> = Vec::new();
    for union in &scene.unions {
        if let Some(bar) = union.spouse_line {
            let [bar_start, bar_end] = bar;
            push_segment(&mut segments, bar_start, bar_end);
        }
        if union.children.is_empty() {
            continue;
        }
        let branch_y = union.trunk_y;
        push_segment(
            &mut segments,
            union.union,
            Pos2::new(union.union.x, branch_y),
        );

        let rank_pitch = RANK_PITCH;
        let mut direct: Vec<(Pos2, Option<f32>)> = Vec::new();
        for (child_id, anchor) in &union.children {
            if anchor.y - union.parent_rank_y <= rank_pitch + 1.0 {
                direct.push((
                    *anchor,
                    detour_lane(&scene.nodes, child_id, *anchor, branch_y),
                ));
            } else {
                long_edges.push((union.union, branch_y, anchor.y, child_id));
            }
        }

        if !direct.is_empty() {
            let mut span_start = union.union.x;
            let mut span_end = union.union.x;
            for (anchor, lane) in &direct {
                span_start = span_start.min(anchor.x).min(lane.unwrap_or(anchor.x));
                span_end = span_end.max(anchor.x).max(lane.unwrap_or(anchor.x));
            }
            push_segment(
                &mut segments,
                Pos2::new(span_start, branch_y),
                Pos2::new(span_end, branch_y),
            );
            for (anchor, lane) in direct {
                match lane {
                    None => push_segment(&mut segments, Pos2::new(anchor.x, branch_y), anchor),
                    Some(lane) if (lane - anchor.x).abs() < 0.01 => {
                        push_segment(&mut segments, Pos2::new(anchor.x, branch_y), anchor);
                    }
                    Some(lane) => {
                        push_detour(&mut segments, anchor, lane, branch_y, span_start, span_end)
                    }
                }
            }
        }
    }

    for (union, branch_y, approach_y, child_id) in long_edges {
        let anchor = scene
            .unions
            .iter()
            .flat_map(|union| union.children.iter())
            .find_map(|(id, anchor)| (id == child_id).then_some(*anchor))
            .unwrap_or(Pos2::new(union.x, approach_y));
        let route = choose_long_route(scene, &segments, child_id, union, branch_y, anchor);
        segments.extend(route);
    }
    if separate_crossings {
        separate_unrelated_crossings(segments)
    } else {
        segments
    }
}

/// Breaks horizontal trunks at interior crossings with vertical connectors.
/// Endpoint meetings are real T-junctions and stay connected.
fn separate_unrelated_crossings(segments: Vec<Segment>) -> Vec<Segment> {
    let verticals: Vec<Segment> = segments
        .iter()
        .copied()
        .filter(|[start, end]| (start.x - end.x).abs() < 0.01)
        .collect();
    let mut result = Vec::with_capacity(segments.len());
    for horizontal in segments {
        let [start, end] = horizontal;
        if (start.y - end.y).abs() >= 0.01 {
            result.push(horizontal);
            continue;
        }
        let lo = start.x.min(end.x);
        let hi = start.x.max(end.x);
        let y = start.y;
        let mut cuts: Vec<f32> = verticals
            .iter()
            .filter_map(|[v_start, v_end]| {
                let x = v_start.x;
                let v_lo = v_start.y.min(v_end.y);
                let v_hi = v_start.y.max(v_end.y);
                (x > lo + CROSSING_GAP
                    && x < hi - CROSSING_GAP
                    && y > v_lo + CROSSING_GAP
                    && y < v_hi - CROSSING_GAP)
                    .then_some(x)
            })
            .collect();
        cuts.sort_by(f32::total_cmp);
        cuts.dedup_by(|left, right| (*left - *right).abs() < 0.01);
        if cuts.is_empty() {
            result.push(horizontal);
            continue;
        }
        let mut cursor = lo;
        for cut in cuts {
            let left = cut - CROSSING_GAP * 0.5;
            if left > cursor + 0.5 {
                push_segment(&mut result, Pos2::new(cursor, y), Pos2::new(left, y));
            }
            cursor = cut + CROSSING_GAP * 0.5;
        }
        if hi > cursor + 0.5 {
            push_segment(&mut result, Pos2::new(cursor, y), Pos2::new(hi, y));
        }
    }
    result
}

fn choose_long_route(
    scene: &TreeScene,
    existing: &[Segment],
    child_id: &str,
    union: Pos2,
    branch_y: f32,
    anchor: Pos2,
) -> Vec<Segment> {
    let approach_y = anchor.y;
    let mut candidates = vec![anchor.x, union.x];
    candidates.push(scene.bounds.min.x - ROUTE_GAP * 2.0);
    candidates.push(scene.bounds.max.x + ROUTE_GAP * 2.0);
    for node in &scene.nodes {
        if node.person_id == child_id {
            continue;
        }
        candidates.push(node.bounds.min.x - ROUTE_GAP);
        candidates.push(node.bounds.max.x + ROUTE_GAP);
    }
    for [start, end] in existing {
        candidates.push(start.x - ROUTE_GAP);
        candidates.push(end.x + ROUTE_GAP);
    }
    candidates.sort_by(f32::total_cmp);
    candidates.dedup_by(|left, right| (*left - *right).abs() < 0.01);
    let gaps = candidates
        .windows(2)
        .map(|pair| (pair[0] + pair[1]) * 0.5)
        .collect::<Vec<_>>();
    candidates.extend(gaps);
    candidates.sort_by(f32::total_cmp);
    candidates.dedup_by(|left, right| (*left - *right).abs() < 0.01);

    let mut best: Option<(usize, f32, Vec<Segment>)> = None;
    for lane in candidates {
        let route = long_route(union, lane, branch_y, anchor, approach_y);
        if route.iter().any(|[start, end]| {
            scene.nodes.iter().any(|node| {
                node.person_id != child_id && segment_enters_box(*start, *end, node.bounds)
            })
        }) {
            continue;
        }
        let crossings = route
            .iter()
            .map(|segment| {
                existing
                    .iter()
                    .filter(|other| strict_cross(segment, other))
                    .count()
            })
            .sum::<usize>();
        let distance = (lane - anchor.x).abs();
        match &best {
            Some((best_crossings, best_distance, _)) => {
                if crossings < *best_crossings
                    || (crossings == *best_crossings && distance < *best_distance)
                {
                    best = Some((crossings, distance, route));
                }
            }
            None => best = Some((crossings, distance, route)),
        }
    }
    best.map(|(_, _, route)| route)
        .unwrap_or_else(|| long_route(union, anchor.x, branch_y, anchor, approach_y))
}

fn long_route(
    union: Pos2,
    lane: f32,
    branch_y: f32,
    anchor: Pos2,
    approach_y: f32,
) -> Vec<Segment> {
    let mut segments = Vec::new();
    if (lane - union.x).abs() > 0.01 {
        push_segment(
            &mut segments,
            Pos2::new(union.x, branch_y),
            Pos2::new(lane, branch_y),
        );
    }
    push_segment(
        &mut segments,
        Pos2::new(lane, branch_y),
        Pos2::new(lane, approach_y),
    );
    if (lane - anchor.x).abs() > 0.01 {
        push_segment(
            &mut segments,
            Pos2::new(lane, approach_y),
            Pos2::new(anchor.x, approach_y),
        );
    }
    segments
}

fn segment_enters_box(start: Pos2, end: Pos2, bounds: Rect) -> bool {
    let inner = bounds.expand(-0.5);
    if (start.x - end.x).abs() < 0.01 {
        let (top, bottom) = if start.y <= end.y {
            (start.y, end.y)
        } else {
            (end.y, start.y)
        };
        start.x >= inner.min.x
            && start.x <= inner.max.x
            && bottom >= inner.min.y
            && top <= inner.max.y
    } else if (start.y - end.y).abs() < 0.01 {
        let (left, right) = if start.x <= end.x {
            (start.x, end.x)
        } else {
            (end.x, start.x)
        };
        start.y >= inner.min.y
            && start.y <= inner.max.y
            && right >= inner.min.x
            && left <= inner.max.x
    } else {
        false
    }
}

fn strict_cross(left: &Segment, right: &Segment) -> bool {
    let [a, b] = *left;
    let [c, d] = *right;
    let ab_h = (a.y - b.y).abs() < 0.01;
    let cd_h = (c.y - d.y).abs() < 0.01;
    if ab_h == cd_h {
        return false;
    }
    let (h1, h2, v1, v2) = if ab_h { (a, b, c, d) } else { (c, d, a, b) };
    let (hmin, hmax) = if h1.x <= h2.x {
        (h1.x, h2.x)
    } else {
        (h2.x, h1.x)
    };
    let (vmin, vmax) = if v1.y <= v2.y {
        (v1.y, v2.y)
    } else {
        (v2.y, v1.y)
    };
    v1.x > hmin + 0.01 && v1.x < hmax - 0.01 && h1.y > vmin + 0.01 && h1.y < vmax - 0.01
}

fn push_detour(
    segments: &mut Vec<Segment>,
    anchor: Pos2,
    lane: f32,
    branch_y: f32,
    span_start: f32,
    span_end: f32,
) {
    if lane < span_start || lane > span_end {
        push_segment(
            segments,
            Pos2::new(anchor.x, branch_y),
            Pos2::new(lane, branch_y),
        );
    }
    push_detour_from_lane(segments, anchor, lane, branch_y);
}

fn push_detour_from_lane(segments: &mut Vec<Segment>, anchor: Pos2, lane: f32, branch_y: f32) {
    let approach_y = anchor.y - ROUTE_GAP;
    push_segment(
        segments,
        Pos2::new(lane, branch_y),
        Pos2::new(lane, approach_y),
    );
    push_segment(
        segments,
        Pos2::new(lane, approach_y),
        Pos2::new(anchor.x, approach_y),
    );
    push_segment(segments, Pos2::new(anchor.x, approach_y), anchor);
}

/// Picks a vertical lane when the direct child drop would cross a node.
fn detour_lane(nodes: &[NodeGeom], child_id: &str, anchor: Pos2, branch_y: f32) -> Option<f32> {
    let approach_y = anchor.y - ROUTE_GAP;
    if !nodes.iter().any(|node| {
        node.person_id != child_id && vertical_hits(node, anchor.x, branch_y, approach_y)
    }) {
        return None;
    }
    let mut candidates = vec![anchor.x];
    for node in nodes.iter().filter(|node| node.person_id != child_id) {
        if node.bounds.max.y < branch_y || node.bounds.min.y > approach_y {
            continue;
        }
        candidates.push(node.bounds.min.x - ROUTE_GAP);
        candidates.push(node.bounds.max.x + ROUTE_GAP);
    }
    candidates.sort_by(f32::total_cmp);
    candidates.dedup_by(|left, right| (*left - *right).abs() < 0.01);
    candidates
        .into_iter()
        .filter(|lane| {
            !nodes.iter().any(|node| {
                node.person_id != child_id && vertical_hits(node, *lane, branch_y, approach_y)
            })
        })
        .min_by(|left, right| {
            (left - anchor.x)
                .abs()
                .total_cmp(&(right - anchor.x).abs())
                .then_with(|| left.total_cmp(right))
        })
        .or(Some(anchor.x))
}

fn vertical_hits(node: &NodeGeom, x: f32, top: f32, bottom: f32) -> bool {
    let inner = node.bounds.expand(-0.5);
    let (low, high) = if top <= bottom {
        (top, bottom)
    } else {
        (bottom, top)
    };
    x >= inner.min.x && x <= inner.max.x && high >= inner.min.y && low <= inner.max.y
}

fn push_segment(segments: &mut Vec<Segment>, start: Pos2, end: Pos2) {
    if start != end {
        segments.push([start, end]);
    }
}

/// Paints every on-screen connector with a zoom-scaled stroke; segments
/// leaving the viewport are culled before hitting the painter.
pub fn paint_connectors(
    painter: &Painter,
    cache: &ConnectorCache,
    viewport: &ViewportState,
    viewport_rect: Rect,
    line_color: Color32,
) {
    let stroke = Stroke::new((BASE_WIDTH * viewport.zoom).max(MIN_WIDTH), line_color);
    for cached in &cache.segments {
        if !viewport.is_visible(cached.bounds, viewport_rect) {
            continue;
        }
        let [start, end] = cached.segment;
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
    use crate::gui::layout::{TreeScene, UnionGeom, V_GAP};
    use egui::{Context, RawInput, vec2};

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

    fn segments_of(unions: Vec<UnionGeom>) -> Vec<Segment> {
        build_segments(&TreeScene {
            nodes: Vec::new(),
            unions,
            bounds: Rect::from_min_size(Pos2::ZERO, vec2(0.0, 0.0)),
        })
    }

    fn continuous_segments_of(unions: Vec<UnionGeom>) -> Vec<Segment> {
        build_continuous_segments(&TreeScene {
            nodes: Vec::new(),
            unions,
            bounds: Rect::from_min_size(Pos2::ZERO, vec2(0.0, 0.0)),
        })
    }

    fn is_axis_aligned([start, end]: &Segment) -> bool {
        start.x == end.x || start.y == end.y
    }

    #[test]
    fn spouse_bar_is_drawn_between_the_spouses() {
        let bar = [Pos2::new(140.0, 100.0), Pos2::new(200.0, 100.0)];
        let segments = segments_of(vec![union(
            Some(bar),
            Pos2::new(170.0, 100.0),
            60.0,
            Vec::new(),
        )]);
        assert_eq!(segments, vec![bar], "childless couple keeps only the bar");
    }

    #[test]
    fn couple_routes_drop_branch_and_child_lines() {
        let bar = [Pos2::new(140.0, 100.0), Pos2::new(200.0, 100.0)];
        let segments = segments_of(vec![union(
            Some(bar),
            Pos2::new(170.0, 100.0),
            200.0,
            vec![Pos2::new(50.0, 300.0), Pos2::new(250.0, 300.0)],
        )]);

        assert!(
            segments.iter().all(is_axis_aligned),
            "every connector segment must be orthogonal"
        );
        assert_eq!(
            segments.len(),
            5,
            "bar, union drop, branch span and two child drops"
        );
        let expected = vec![
            bar,
            [Pos2::new(170.0, 100.0), Pos2::new(170.0, 200.0)],
            [Pos2::new(50.0, 200.0), Pos2::new(250.0, 200.0)],
            [Pos2::new(50.0, 200.0), Pos2::new(50.0, 300.0)],
            [Pos2::new(250.0, 200.0), Pos2::new(250.0, 300.0)],
        ];
        assert_eq!(
            segments, expected,
            "the drop stops at the trunk row the layout anchored"
        );
    }

    #[test]
    fn trunk_follows_the_layout_anchor() {
        let bar = [Pos2::new(140.0, 28.0), Pos2::new(180.0, 28.0)];
        let segments = segments_of(vec![union(
            Some(bar),
            Pos2::new(160.0, 28.0),
            60.0,
            vec![Pos2::new(50.0, 176.0)],
        )]);
        assert!(
            segments.contains(&[Pos2::new(160.0, 28.0), Pos2::new(160.0, 60.0)]),
            "the drop stops at the layout's trunk row, not a midpoint"
        );
        assert!(
            segments.contains(&[Pos2::new(50.0, 60.0), Pos2::new(160.0, 60.0)]),
            "the branch runs along the trunk row"
        );
    }

    #[test]
    fn single_parent_without_children_stops_at_the_drop_origin() {
        let segments = segments_of(vec![union(None, Pos2::new(70.0, 56.0), 60.0, Vec::new())]);
        assert!(segments.is_empty(), "nothing to connect");
    }

    #[test]
    fn aligned_child_skips_the_degenerate_branch() {
        let segments = segments_of(vec![union(
            None,
            Pos2::new(70.0, 56.0),
            128.0,
            vec![Pos2::new(70.0, 200.0)],
        )]);
        assert_eq!(
            segments,
            vec![
                [Pos2::new(70.0, 56.0), Pos2::new(70.0, 128.0)],
                [Pos2::new(70.0, 128.0), Pos2::new(70.0, 200.0)],
            ],
            "a straight-through line collapses into the drop plus child drop"
        );
    }

    #[test]
    fn painted_connectors_survive_a_headless_frame() {
        let ctx = Context::default();
        let scene = TreeScene {
            nodes: Vec::new(),
            unions: vec![union(
                Some([Pos2::new(0.0, 0.0), Pos2::new(60.0, 0.0)]),
                Pos2::new(30.0, 0.0),
                100.0,
                vec![Pos2::new(30.0, 200.0)],
            )],
            bounds: Rect::from_min_size(Pos2::ZERO, vec2(100.0, 260.0)),
        };
        let viewport = ViewportState::default();
        let viewport_rect = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));

        let mut output = ctx.run_ui(RawInput::default(), |ui| {
            paint_connectors(
                ui.painter(),
                &ConnectorCache::new(&scene),
                &viewport,
                viewport_rect,
                LINE_COLOR,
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
                LINE_COLOR,
            );
        });
        culled.textures_delta.clear();
        assert!(
            culled.shapes.is_empty(),
            "segments off-screen must be culled"
        );
    }

    #[test]
    fn connector_cache_matches_pure_routing_and_culls() {
        let scene = TreeScene {
            nodes: Vec::new(),
            unions: vec![union(
                Some([Pos2::new(0.0, 0.0), Pos2::new(60.0, 0.0)]),
                Pos2::new(30.0, 0.0),
                100.0,
                vec![Pos2::new(30.0, 200.0)],
            )],
            bounds: Rect::from_min_size(Pos2::ZERO, vec2(100.0, 260.0)),
        };
        let cache = ConnectorCache::new(&scene);
        assert_eq!(cache.len(), build_segments(&scene).len());
        assert!(!cache.is_empty());

        let ctx = Context::default();
        let viewport = ViewportState::default();
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0));
        let mut painted = ctx.run_ui(RawInput::default(), |ui| {
            paint_connectors(ui.painter(), &cache, &viewport, rect, LINE_COLOR);
        });
        assert!(!painted.shapes.is_empty());
        painted.textures_delta.clear();

        let panned = ViewportState {
            pan: vec2(50_000.0, 0.0),
            ..viewport
        };
        let mut culled = ctx.run_ui(RawInput::default(), |ui| {
            paint_connectors(ui.painter(), &cache, &panned, rect, LINE_COLOR);
        });
        culled.textures_delta.clear();
        assert!(culled.shapes.is_empty(), "cached segments are culled");
    }

    #[test]
    #[ignore = "performance benchmark"]
    fn benchmark_connector_geometry() {
        use crate::db::{Family, FamilyTree, Person};
        use std::time::Instant;

        let mut tree = FamilyTree::default();
        let mut previous: Option<String> = None;
        for index in 0..1_000 {
            let mut person = Person::new(format!("P{index}"), "Person", "U");
            person.id = format!("p{index}");
            if let Some(parent) = previous.take() {
                let family_id = format!("f{index}");
                tree.families.push(Family {
                    id: family_id.clone(),
                    husband_id: Some(parent),
                    wife_id: None,
                    created_at: String::new(),
                });
                tree.child_links.push((family_id, person.id.clone()));
            }
            previous = Some(person.id.clone());
            tree.people.push(person);
        }
        let start = Instant::now();
        let scene = crate::gui::layout::build_scene(&tree, false);
        let layout = start.elapsed();
        let start = Instant::now();
        let segments = build_segments(&scene);
        let routing = start.elapsed();
        let cache = ConnectorCache::new(&scene);
        let start = Instant::now();
        for _ in 0..60 {
            std::hint::black_box(&cache);
        }
        let cache_access = start.elapsed();
        println!(
            "pedigree benchmark: people={} nodes={} layout={layout:?} routing={routing:?} segments={} cache_access_60={cache_access:?}",
            tree.people.len(),
            scene.nodes.len(),
            segments.len()
        );
        assert!(!segments.is_empty());
    }

    #[test]
    fn continuous_routing_keeps_crossing_trunks_whole() {
        let unions = vec![
            union(
                None,
                Pos2::new(50.0, 100.0),
                200.0,
                vec![Pos2::new(0.0, 300.0), Pos2::new(100.0, 300.0)],
            ),
            union(
                None,
                Pos2::new(50.0, 150.0),
                250.0,
                vec![Pos2::new(50.0, 350.0)],
            ),
        ];
        let separated = segments_of(unions.clone());
        let continuous = continuous_segments_of(unions);
        let trunk = [Pos2::new(0.0, 200.0), Pos2::new(100.0, 200.0)];
        assert!(
            !separated.contains(&trunk),
            "canvas routing splits the crossed trunk"
        );
        assert!(
            continuous.contains(&trunk),
            "report routing keeps the crossed trunk continuous"
        );
    }

    #[test]
    fn unrelated_crossings_break_horizontal_trunks() {
        let segments = separate_unrelated_crossings(vec![
            [Pos2::new(0.0, 100.0), Pos2::new(100.0, 100.0)],
            [Pos2::new(50.0, 0.0), Pos2::new(50.0, 200.0)],
        ]);
        assert_eq!(
            segments.len(),
            3,
            "horizontal trunk is split around the crossing"
        );
        assert!(segments.contains(&[Pos2::new(50.0, 0.0), Pos2::new(50.0, 200.0)]));
        assert!(
            segments
                .iter()
                .any(|[start, _]| (start.x - 0.0).abs() < 0.01)
        );
        assert!(
            segments
                .iter()
                .any(|[start, _]| (start.x - 52.5).abs() < 0.01)
        );
    }

    #[test]
    fn true_junctions_are_not_broken() {
        let segments = separate_unrelated_crossings(vec![
            [Pos2::new(0.0, 100.0), Pos2::new(100.0, 100.0)],
            [Pos2::new(50.0, 100.0), Pos2::new(50.0, 200.0)],
        ]);
        assert_eq!(segments.len(), 2, "endpoint junction stays connected");
    }
}

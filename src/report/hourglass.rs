//! Printable hourglass and bow-tie ancestor/descendant charts.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;

use egui::{Pos2, Rect};

use crate::gui::layout::{NodeGeom, TreeScene};
use crate::report::chart_text::{name_baselines, wrap_name, years_baseline};
use crate::report::html::escape_html;

/// Which combined chart is being rendered.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CombinedChartMode {
    #[default]
    Hourglass,
    BowTie,
}

impl CombinedChartMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Hourglass => "Hourglass Chart",
            Self::BowTie => "Bow-tie Chart",
        }
    }
}

/// One person shown in a combined chart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CombinedPerson {
    pub person_id: String,
    pub name: String,
    pub birth_year: Option<i32>,
    pub death_year: Option<i32>,
}

/// Everything needed to render an hourglass or bow-tie chart.
#[derive(Debug, Clone, PartialEq)]
pub struct CombinedChartReport {
    pub mode: CombinedChartMode,
    pub tree_name: String,
    pub generated_at: String,
    pub root_id: String,
    pub root_name: String,
    pub ancestor_generations: usize,
    pub descendant_generations: usize,
    pub scene: TreeScene,
    pub people: Vec<CombinedPerson>,
}

const PADDING: f32 = 24.0;

/// Default timestamped HTML file name.
pub fn file_name(mode: CombinedChartMode, root_name: &str, timestamp: &str) -> String {
    let prefix = match mode {
        CombinedChartMode::Hourglass => "hourglass",
        CombinedChartMode::BowTie => "bow-tie",
    };
    let subject =
        crate::report::sanitize_stem(root_name, crate::report::StemStyle::STANDARD, "person");
    crate::report::file_name(prefix, &[&subject], timestamp, Some("html"))
}

/// Default timestamped standalone SVG file name.
pub fn svg_file_name(mode: CombinedChartMode, root_name: &str, timestamp: &str) -> String {
    let prefix = match mode {
        CombinedChartMode::Hourglass => "hourglass",
        CombinedChartMode::BowTie => "bow-tie",
    };
    let subject =
        crate::report::sanitize_stem(root_name, crate::report::StemStyle::STANDARD, "person");
    crate::report::file_name(prefix, &[&subject], timestamp, Some("svg"))
}

/// Renders the chart as a standalone, printable HTML document.
pub fn render_html(report: &CombinedChartReport) -> String {
    let mut html = String::with_capacity(8192 + report.scene.nodes.len() * 384);
    html.push_str(&crate::report::html::document_open());
    html.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">");
    html.push_str("<title>");
    html.push_str(report.mode.label());
    html.push_str(" \u{2014} ");
    html.push_str(&escape_html(&report.root_name));
    html.push_str("</title><style>");
    html.push_str(CSS);
    html.push_str("</style></head><body>");
    html.push_str("<div class=\"toolbar\"><button type=\"button\" onclick=\"window.print()\">Print</button><span>Print or save as PDF from the browser.</span></div>");
    html.push_str("<header><h1>");
    html.push_str(report.mode.label());
    html.push_str("</h1><p>");
    html.push_str(&escape_html(&report.root_name));
    html.push_str("</p><p class=\"muted\">");
    html.push_str(&escape_html(&report.tree_name));
    html.push_str(" \u{00b7} ");
    html.push_str(&escape_html(&report.generated_at));
    html.push_str(" \u{00b7} ");
    html.push_str(&report.ancestor_generations.to_string());
    html.push_str(" ancestor generations \u{00b7} ");
    html.push_str(&report.descendant_generations.to_string());
    html.push_str(" descendant generations \u{00b7} ");
    html.push_str(&report.people.len().to_string());
    html.push_str(" people</p></header>");

    if report.scene.nodes.is_empty() {
        html.push_str("<p class=\"empty\">No people are available for this chart.</p>");
        html.push_str("</body></html>");
        return html;
    }

    let placed = place_nodes(report);
    let people: HashMap<&str, &CombinedPerson> = report
        .people
        .iter()
        .map(|person| (person.person_id.as_str(), person))
        .collect();
    let view = chart_view(report, &placed);
    html.push_str("<main class=\"chart\"><svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"");
    let _ = write!(
        html,
        "{:.1} {:.1} {:.1} {:.1}",
        view.min_x, view.min_y, view.width, view.height
    );
    html.push_str("\" role=\"img\" aria-label=\"");
    html.push_str(report.mode.label());
    html.push_str("\">");
    html.push_str("<g class=\"edges\">");
    for (from, to) in connector_segments(report) {
        let _ = write!(
            html,
            "<line x1=\"{:.1}\" y1=\"{:.1}\" x2=\"{:.1}\" y2=\"{:.1}\" />",
            from.x, from.y, to.x, to.y
        );
    }
    html.push_str("</g><g class=\"cards\">");
    for node in &report.scene.nodes {
        let Some(bounds) = placed
            .iter()
            .find(|placed| placed.person_id == node.person_id)
            .map(|placed| placed.bounds)
        else {
            continue;
        };
        let root = node.person_id == report.root_id;
        html.push_str("<g class=\"card");
        if root {
            html.push_str(" root");
        }
        html.push_str("\"><rect x=\"");
        let _ = write!(html, "{:.1}", bounds.min.x);
        html.push_str("\" y=\"");
        let _ = write!(html, "{:.1}", bounds.min.y);
        html.push_str("\" width=\"");
        let _ = write!(html, "{:.1}", bounds.width());
        html.push_str("\" height=\"");
        let _ = write!(html, "{:.1}", bounds.height());
        html.push_str("\" rx=\"8\" />");
        if let Some(person) = people.get(node.person_id.as_str()) {
            let name_width = (bounds.width() - 20.0).max(1.0);
            let wrapped = wrap_name(&person.name, name_width);
            let baselines = name_baselines(wrapped.lines.len(), wrapped.compact);
            let name_class = if wrapped.compact {
                "name compact"
            } else {
                "name"
            };
            for (line, baseline) in wrapped.lines.iter().zip(baselines) {
                html.push_str("<text class=\"");
                html.push_str(name_class);
                html.push_str("\" x=\"");
                let _ = write!(html, "{:.1}", bounds.min.x + 10.0);
                html.push_str("\" y=\"");
                let _ = write!(html, "{:.1}", bounds.min.y + baseline);
                html.push_str("\">");
                html.push_str(&escape_html(line));
                html.push_str("</text>");
            }
            let years = year_range(person.birth_year, person.death_year);
            if !years.is_empty() {
                let years_class = if wrapped.compact {
                    "years compact"
                } else {
                    "years"
                };
                html.push_str("<text class=\"");
                html.push_str(years_class);
                html.push_str("\" x=\"");
                let _ = write!(html, "{:.1}", bounds.min.x + 10.0);
                html.push_str("\" y=\"");
                let _ = write!(
                    html,
                    "{:.1}",
                    bounds.min.y + years_baseline(wrapped.lines.len(), wrapped.compact)
                );
                html.push_str("\">");
                html.push_str(&escape_html(&years));
                html.push_str("</text>");
            }
        }
        html.push_str("</g>");
    }
    html.push_str("</g></svg></main></body></html>");
    html
}

/// Writes the rendered chart to `path`.
pub fn write_html(path: &Path, report: &CombinedChartReport) -> Result<usize, String> {
    crate::report::output::write_report(
        path,
        render_html(report),
        crate::model::print_profile::ReportKind::HourglassChart,
        &report.tree_name,
        &report.generated_at,
    )
}

struct PlacedNode {
    person_id: String,
    bounds: Rect,
}

fn place_nodes(report: &CombinedChartReport) -> Vec<PlacedNode> {
    report
        .scene
        .nodes
        .iter()
        .map(|node| PlacedNode {
            person_id: node.person_id.clone(),
            bounds: match report.mode {
                CombinedChartMode::Hourglass => node.bounds,
                CombinedChartMode::BowTie => transpose_rect(node),
            },
        })
        .collect()
}

fn transpose_rect(node: &NodeGeom) -> Rect {
    let center = node.bounds.center();
    Rect::from_center_size(Pos2::new(center.y, center.x), node.bounds.size())
}

fn connector_segments(report: &CombinedChartReport) -> Vec<(Pos2, Pos2)> {
    match report.mode {
        CombinedChartMode::Hourglass => {
            crate::gui::connectors::build_continuous_segments(&report.scene)
                .into_iter()
                .map(|[from, to]| (from, to))
                .collect()
        }
        CombinedChartMode::BowTie => bow_tie_connector_segments(report),
    }
}

const BOW_TIE_ROUTE_GAP: f32 = 8.0;

#[derive(Clone, Copy)]
struct LongRouteGeometry {
    trunk_x: f32,
    approach_x: f32,
    union_y: f32,
    base_y: f32,
    child_edge: f32,
}

struct RouteChoice {
    crossings: usize,
    distance: f32,
    lane: f32,
    route: Vec<(Pos2, Pos2)>,
}

fn bow_tie_connector_segments(report: &CombinedChartReport) -> Vec<(Pos2, Pos2)> {
    let nodes: Vec<(Rect, &str)> = report
        .scene
        .nodes
        .iter()
        .map(|node| (transpose_rect(node), node.person_id.as_str()))
        .collect();
    let by_id: HashMap<&str, Rect> = nodes.iter().map(|(rect, id)| (*id, *rect)).collect();
    let mut segments = Vec::new();

    for union in &report.scene.unions {
        let parents: Vec<(&str, Rect)> = union
            .parents
            .iter()
            .filter_map(|id| by_id.get(id.as_str()).map(|rect| (id.as_str(), *rect)))
            .collect();
        if parents.is_empty() {
            continue;
        }
        let parent_ids: Vec<&str> = parents.iter().map(|(id, _)| *id).collect();
        let children: Vec<(&str, Rect, bool)> = union
            .children
            .iter()
            .filter_map(|(id, anchor)| {
                let rect = by_id.get(id.as_str())?;
                let direct = anchor.y - union.parent_rank_y <= crate::gui::layout::RANK_PITCH + 1.0;
                Some((id.as_str(), *rect, direct))
            })
            .collect();
        if children.is_empty() {
            if parents.len() >= 2 {
                spouse_segments(&mut segments, &parents, &nodes, &parent_ids);
            }
            continue;
        }

        let children_right = {
            let parent_x =
                parents.iter().map(|(_, rect)| rect.center().x).sum::<f32>() / parents.len() as f32;
            let child_x = children
                .iter()
                .map(|(_, rect, _)| rect.center().x)
                .sum::<f32>()
                / children.len() as f32;
            child_x >= parent_x
        };
        let nearest_child_edge = if children_right {
            children
                .iter()
                .map(|(_, rect, _)| rect.min.x)
                .fold(f32::INFINITY, f32::min)
        } else {
            children
                .iter()
                .map(|(_, rect, _)| rect.max.x)
                .fold(f32::NEG_INFINITY, f32::max)
        };
        let anchor_parent = parents
            .iter()
            .map(|(_, rect)| *rect)
            .min_by(|left, right| {
                let left_edge = if children_right {
                    left.max.x
                } else {
                    left.min.x
                };
                let right_edge = if children_right {
                    right.max.x
                } else {
                    right.min.x
                };
                (left_edge - nearest_child_edge)
                    .abs()
                    .total_cmp(&(right_edge - nearest_child_edge).abs())
            })
            .unwrap_or(parents[0].1);
        let parent_edge = if children_right {
            anchor_parent.max.x
        } else {
            anchor_parent.min.x
        };
        let (union_start_x, union_y) = if parents.len() >= 2 {
            let other = parents
                .iter()
                .map(|(_, rect)| *rect)
                .find(|rect| *rect != anchor_parent)
                .unwrap_or(anchor_parent);
            if (anchor_parent.center().x - other.center().x).abs() < 1.0 {
                let (upper, lower) = if anchor_parent.center().y <= other.center().y {
                    (anchor_parent, other)
                } else {
                    (other, anchor_parent)
                };
                (
                    (anchor_parent.center().x + other.center().x) * 0.5,
                    (upper.max.y + lower.min.y) * 0.5,
                )
            } else {
                (parent_edge, anchor_parent.center().y)
            }
        } else {
            (parent_edge, anchor_parent.center().y)
        };
        let mut corridor_skip = parent_ids.clone();
        corridor_skip.extend(children.iter().map(|(id, _, _)| *id));
        let trunk_x = choose_trunk_x(parent_edge, nearest_child_edge, &nodes, &corridor_skip);

        if parents.len() >= 2 {
            spouse_segments(&mut segments, &parents, &nodes, &parent_ids);
        }
        push_segment(
            &mut segments,
            Pos2::new(union_start_x, union_y),
            Pos2::new(trunk_x, union_y),
        );

        let mut branch_ys = vec![union_y];
        for (child_id, child, direct) in &children {
            let child_edge = if children_right {
                child.min.x
            } else {
                child.max.x
            };
            let approach_x = if children_right {
                child_edge - BOW_TIE_ROUTE_GAP
            } else {
                child_edge + BOW_TIE_ROUTE_GAP
            };
            let base_y = child.center().y;
            let mut skip = parent_ids.clone();
            skip.push(*child_id);

            if *direct {
                let direct_route = [(Pos2::new(trunk_x, base_y), Pos2::new(child_edge, base_y))];
                if route_hits_rects(&direct_route, &nodes, &skip)
                    && let Some(lane_y) =
                        choose_direct_lane(trunk_x, approach_x, base_y, &nodes, &skip)
                {
                    branch_ys.push(lane_y);
                    push_segment(
                        &mut segments,
                        Pos2::new(trunk_x, lane_y),
                        Pos2::new(approach_x, lane_y),
                    );
                    push_segment(
                        &mut segments,
                        Pos2::new(approach_x, lane_y),
                        Pos2::new(approach_x, base_y),
                    );
                    push_segment(
                        &mut segments,
                        Pos2::new(approach_x, base_y),
                        Pos2::new(child_edge, base_y),
                    );
                    continue;
                }
                branch_ys.push(base_y);
                push_segment(
                    &mut segments,
                    Pos2::new(trunk_x, base_y),
                    Pos2::new(child_edge, base_y),
                );
            } else {
                let geometry = LongRouteGeometry {
                    trunk_x,
                    approach_x,
                    union_y,
                    base_y,
                    child_edge,
                };
                let (lane_y, route) =
                    choose_long_route_horizontal(geometry, &nodes, &segments, &skip);
                branch_ys.push(lane_y);
                segments.extend(route);
            }
        }

        let min_y = branch_ys.iter().copied().fold(f32::INFINITY, f32::min);
        let max_y = branch_ys.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        push_segment(
            &mut segments,
            Pos2::new(trunk_x, min_y),
            Pos2::new(trunk_x, max_y),
        );
    }
    segments
}

fn spouse_segments(
    segments: &mut Vec<(Pos2, Pos2)>,
    parents: &[(&str, Rect)],
    nodes: &[(Rect, &str)],
    skip: &[&str],
) {
    if parents.len() < 2 {
        return;
    }
    let first = parents[0].1;
    let second = parents[1].1;
    let (start, end) = if (first.center().x - second.center().x).abs() < 1.0 {
        let (upper, lower) = if first.center().y <= second.center().y {
            (first, second)
        } else {
            (second, first)
        };
        let x = (upper.center().x + lower.center().x) * 0.5;
        (Pos2::new(x, upper.max.y), Pos2::new(x, lower.min.y))
    } else if (first.center().y - second.center().y).abs() < 1.0 {
        let (left, right) = if first.center().x <= second.center().x {
            (first, second)
        } else {
            (second, first)
        };
        let y = (left.center().y + right.center().y) * 0.5;
        (Pos2::new(left.max.x, y), Pos2::new(right.min.x, y))
    } else {
        let (left, right) = if first.center().x <= second.center().x {
            (first, second)
        } else {
            (second, first)
        };
        (
            Pos2::new(left.max.x, left.center().y),
            Pos2::new(right.min.x, right.center().y),
        )
    };

    let aligned = (start.x - end.x).abs() < 0.01 || (start.y - end.y).abs() < 0.01;
    if aligned {
        let direct = [(start, end)];
        if !route_hits_rects(&direct, nodes, skip) {
            push_segment(segments, start, end);
            return;
        }
    }
    if let Some(route) = spouse_l_route(start, end, nodes, skip, segments) {
        segments.extend(route);
    } else if aligned {
        push_segment(segments, start, end);
    } else {
        let lane_x = (start.x + end.x) * 0.5;
        segments.extend([
            (start, Pos2::new(lane_x, start.y)),
            (Pos2::new(lane_x, start.y), Pos2::new(lane_x, end.y)),
            (Pos2::new(lane_x, end.y), end),
        ]);
    }
}

fn spouse_l_route(
    start: Pos2,
    end: Pos2,
    nodes: &[(Rect, &str)],
    skip: &[&str],
    existing: &[(Pos2, Pos2)],
) -> Option<Vec<(Pos2, Pos2)>> {
    if (start.x - end.x).abs() < 0.01 {
        let (min_x, max_x) = node_x_bounds(nodes);
        let mut candidates = vec![start.x - BOW_TIE_ROUTE_GAP, start.x + BOW_TIE_ROUTE_GAP];
        let (low_y, high_y) = ordered(start.y, end.y);
        for (rect, _) in nodes {
            if rect.max.y > low_y && rect.min.y < high_y {
                candidates.push(rect.min.x - BOW_TIE_ROUTE_GAP);
                candidates.push(rect.max.x + BOW_TIE_ROUTE_GAP);
            }
        }
        candidates.push(min_x - BOW_TIE_ROUTE_GAP);
        candidates.push(max_x + BOW_TIE_ROUTE_GAP);
        let mut candidates = with_midpoints(candidates, min_x, max_x);
        candidates.sort_by(|left, right| {
            (left - start.x)
                .abs()
                .total_cmp(&(right - start.x).abs())
                .then_with(|| left.total_cmp(right))
        });
        for lane_x in candidates {
            if (lane_x - start.x).abs() < 0.01 {
                continue;
            }
            let route = vec![
                (start, Pos2::new(lane_x, start.y)),
                (Pos2::new(lane_x, start.y), Pos2::new(lane_x, end.y)),
                (Pos2::new(lane_x, end.y), end),
            ];
            if !route_hits_rects(&route, nodes, skip) {
                return Some(route);
            }
        }
        return None;
    }

    if (start.y - end.y).abs() < 0.01 {
        let (min_y, max_y) = node_y_bounds(nodes);
        let mut candidates = vec![start.y - BOW_TIE_ROUTE_GAP, start.y + BOW_TIE_ROUTE_GAP];
        let (low_x, high_x) = ordered(start.x, end.x);
        for (rect, _) in nodes {
            if rect.max.x > low_x && rect.min.x < high_x {
                candidates.push(rect.min.y - BOW_TIE_ROUTE_GAP);
                candidates.push(rect.max.y + BOW_TIE_ROUTE_GAP);
            }
        }
        candidates.push(min_y - BOW_TIE_ROUTE_GAP);
        candidates.push(max_y + BOW_TIE_ROUTE_GAP);
        let mut candidates = with_midpoints(candidates, min_y, max_y);
        candidates.sort_by(|left, right| {
            (left - start.y)
                .abs()
                .total_cmp(&(right - start.y).abs())
                .then_with(|| left.total_cmp(right))
        });
        for lane_y in candidates {
            if (lane_y - start.y).abs() < 0.01 {
                continue;
            }
            let route = vec![
                (start, Pos2::new(start.x, lane_y)),
                (Pos2::new(start.x, lane_y), Pos2::new(end.x, lane_y)),
                (Pos2::new(end.x, lane_y), end),
            ];
            if !route_hits_rects(&route, nodes, skip) {
                return Some(route);
            }
        }
        return None;
    }

    let (left, right) = if start.x <= end.x {
        (start, end)
    } else {
        (end, start)
    };
    let mut candidates = vec![(start.x + end.x) * 0.5];
    for (rect, _) in nodes {
        if rect.max.x > left.x && rect.min.x < right.x {
            candidates.push(rect.min.x - BOW_TIE_ROUTE_GAP);
            candidates.push(rect.max.x + BOW_TIE_ROUTE_GAP);
        }
    }
    let candidates = with_midpoints(candidates, left.x, right.x);
    let mut best: Option<RouteChoice> = None;
    for lane_x in candidates {
        if lane_x <= left.x + 0.01 || lane_x >= right.x - 0.01 {
            continue;
        }
        let route = vec![
            (start, Pos2::new(lane_x, start.y)),
            (Pos2::new(lane_x, start.y), Pos2::new(lane_x, end.y)),
            (Pos2::new(lane_x, end.y), end),
        ];
        if route_hits_rects(&route, nodes, skip) {
            continue;
        }
        let crossings = route_crossings(&route, existing);
        let distance = (lane_x - (start.x + end.x) * 0.5).abs();
        if best.as_ref().is_none_or(|best| {
            crossings < best.crossings || (crossings == best.crossings && distance < best.distance)
        }) {
            best = Some(RouteChoice {
                crossings,
                distance,
                lane: lane_x,
                route,
            });
        }
    }
    best.map(|choice| choice.route)
}

fn choose_trunk_x(
    parent_edge: f32,
    nearest_child_edge: f32,
    nodes: &[(Rect, &str)],
    skip: &[&str],
) -> f32 {
    let lo = parent_edge.min(nearest_child_edge);
    let hi = parent_edge.max(nearest_child_edge);
    let mid = (lo + hi) * 0.5;
    let (min_y, max_y) = node_y_bounds(nodes);
    let mut candidates = vec![mid, lo + BOW_TIE_ROUTE_GAP, hi - BOW_TIE_ROUTE_GAP];
    for (rect, _) in nodes {
        if rect.max.x > lo && rect.min.x < hi {
            candidates.push(rect.min.x - BOW_TIE_ROUTE_GAP);
            candidates.push(rect.max.x + BOW_TIE_ROUTE_GAP);
        }
    }
    candidates.push(lo - BOW_TIE_ROUTE_GAP);
    candidates.push(hi + BOW_TIE_ROUTE_GAP);
    let mut candidates = with_midpoints(candidates, lo - BOW_TIE_ROUTE_GAP, hi + BOW_TIE_ROUTE_GAP);
    candidates.retain(|x| *x > lo + BOW_TIE_ROUTE_GAP && *x < hi - BOW_TIE_ROUTE_GAP);
    candidates.sort_by(|left, right| {
        (left - mid)
            .abs()
            .total_cmp(&(right - mid).abs())
            .then_with(|| left.total_cmp(right))
    });
    candidates
        .into_iter()
        .find(|x| {
            let vertical = [(
                Pos2::new(*x, min_y - BOW_TIE_ROUTE_GAP),
                Pos2::new(*x, max_y + BOW_TIE_ROUTE_GAP),
            )];
            !route_hits_rects(&vertical, nodes, skip)
        })
        .unwrap_or(mid)
}

fn choose_direct_lane(
    trunk_x: f32,
    approach_x: f32,
    base_y: f32,
    nodes: &[(Rect, &str)],
    skip: &[&str],
) -> Option<f32> {
    let mut candidates = vec![base_y];
    let lo = trunk_x.min(approach_x);
    let hi = trunk_x.max(approach_x);
    for (rect, _) in nodes {
        if rect.max.x >= lo && rect.min.x <= hi {
            candidates.push(rect.min.y - BOW_TIE_ROUTE_GAP);
            candidates.push(rect.max.y + BOW_TIE_ROUTE_GAP);
        }
    }
    let (min_y, max_y) = node_y_bounds(nodes);
    candidates.push(min_y - BOW_TIE_ROUTE_GAP);
    candidates.push(max_y + BOW_TIE_ROUTE_GAP);
    let mut candidates = with_midpoints(candidates, min_y, max_y);
    candidates.sort_by(|left, right| {
        (left - base_y)
            .abs()
            .total_cmp(&(right - base_y).abs())
            .then_with(|| left.total_cmp(right))
    });
    candidates.into_iter().find(|lane_y| {
        let route = [
            (Pos2::new(trunk_x, *lane_y), Pos2::new(approach_x, *lane_y)),
            (
                Pos2::new(approach_x, *lane_y),
                Pos2::new(approach_x, base_y),
            ),
        ];
        !route_hits_rects(&route, nodes, skip)
    })
}

fn choose_long_route_horizontal(
    geometry: LongRouteGeometry,
    nodes: &[(Rect, &str)],
    existing: &[(Pos2, Pos2)],
    skip: &[&str],
) -> (f32, Vec<(Pos2, Pos2)>) {
    let LongRouteGeometry {
        trunk_x,
        approach_x,
        union_y,
        base_y,
        child_edge,
    } = geometry;
    let mut candidates = vec![union_y, base_y];
    let lo = trunk_x.min(approach_x);
    let hi = trunk_x.max(approach_x);
    for (rect, _) in nodes {
        if rect.max.x >= lo && rect.min.x <= hi {
            candidates.push(rect.min.y - BOW_TIE_ROUTE_GAP);
            candidates.push(rect.max.y + BOW_TIE_ROUTE_GAP);
        }
    }
    let (min_y, max_y) = node_y_bounds(nodes);
    candidates.push(min_y - BOW_TIE_ROUTE_GAP);
    candidates.push(max_y + BOW_TIE_ROUTE_GAP);
    for (from, to) in existing {
        candidates.push(from.y - BOW_TIE_ROUTE_GAP);
        candidates.push(to.y + BOW_TIE_ROUTE_GAP);
    }
    let candidates = with_midpoints(candidates, min_y, max_y);

    let mut best: Option<RouteChoice> = None;
    for lane_y in candidates {
        let route = vec![
            (Pos2::new(trunk_x, lane_y), Pos2::new(approach_x, lane_y)),
            (Pos2::new(approach_x, lane_y), Pos2::new(approach_x, base_y)),
            (Pos2::new(approach_x, base_y), Pos2::new(child_edge, base_y)),
        ];
        if route_hits_rects(&route, nodes, skip) {
            continue;
        }
        let crossings = route_crossings(&route, existing);
        let distance = (lane_y - base_y).abs();
        if best.as_ref().is_none_or(|best| {
            crossings < best.crossings || (crossings == best.crossings && distance < best.distance)
        }) {
            best = Some(RouteChoice {
                crossings,
                distance,
                lane: lane_y,
                route,
            });
        }
    }
    if let Some(choice) = best {
        (choice.lane, choice.route)
    } else {
        (
            base_y,
            vec![
                (Pos2::new(trunk_x, base_y), Pos2::new(approach_x, base_y)),
                (Pos2::new(approach_x, base_y), Pos2::new(child_edge, base_y)),
            ],
        )
    }
}

fn node_x_bounds(nodes: &[(Rect, &str)]) -> (f32, f32) {
    let min_x = nodes
        .iter()
        .map(|(rect, _)| rect.min.x)
        .fold(f32::INFINITY, f32::min);
    let max_x = nodes
        .iter()
        .map(|(rect, _)| rect.max.x)
        .fold(f32::NEG_INFINITY, f32::max);
    (min_x, max_x)
}

fn node_y_bounds(nodes: &[(Rect, &str)]) -> (f32, f32) {
    let min_y = nodes
        .iter()
        .map(|(rect, _)| rect.min.y)
        .fold(f32::INFINITY, f32::min);
    let max_y = nodes
        .iter()
        .map(|(rect, _)| rect.max.y)
        .fold(f32::NEG_INFINITY, f32::max);
    (min_y, max_y)
}

fn with_midpoints(mut values: Vec<f32>, min: f32, max: f32) -> Vec<f32> {
    values.push(min);
    values.push(max);
    values.retain(|value| value.is_finite());
    values.sort_by(f32::total_cmp);
    values.dedup_by(|left, right| (*left - *right).abs() < 0.01);
    let mut result = values.clone();
    for pair in values.windows(2) {
        result.push((pair[0] + pair[1]) * 0.5);
    }
    result.sort_by(f32::total_cmp);
    result.dedup_by(|left, right| (*left - *right).abs() < 0.01);
    result
}

fn route_hits_rects(route: &[(Pos2, Pos2)], nodes: &[(Rect, &str)], skip: &[&str]) -> bool {
    route.iter().any(|(from, to)| {
        nodes.iter().any(|(rect, id)| {
            !skip.iter().any(|skipped| skipped == id) && segment_hits_rect(*from, *to, *rect)
        })
    })
}

fn segment_hits_rect(from: Pos2, to: Pos2, rect: Rect) -> bool {
    let inner = rect.expand(-0.5);
    if (from.x - to.x).abs() < 0.01 {
        let (low, high) = ordered(from.y, to.y);
        from.x >= inner.min.x && from.x <= inner.max.x && high >= inner.min.y && low <= inner.max.y
    } else if (from.y - to.y).abs() < 0.01 {
        let (low, high) = ordered(from.x, to.x);
        from.y >= inner.min.y && from.y <= inner.max.y && high >= inner.min.x && low <= inner.max.x
    } else {
        false
    }
}

fn ordered(a: f32, b: f32) -> (f32, f32) {
    if a <= b { (a, b) } else { (b, a) }
}

fn route_crossings(route: &[(Pos2, Pos2)], existing: &[(Pos2, Pos2)]) -> usize {
    route
        .iter()
        .map(|(from, to)| {
            existing
                .iter()
                .filter(|(other_from, other_to)| strict_cross(*from, *to, *other_from, *other_to))
                .count()
        })
        .sum()
}

fn strict_cross(a: Pos2, b: Pos2, c: Pos2, d: Pos2) -> bool {
    let ab_h = (a.y - b.y).abs() < 0.01;
    let cd_h = (c.y - d.y).abs() < 0.01;
    if ab_h == cd_h {
        return false;
    }
    let (h1, h2, v1, v2) = if ab_h { (a, b, c, d) } else { (c, d, a, b) };
    let (hmin, hmax) = ordered(h1.x, h2.x);
    let (vmin, vmax) = ordered(v1.y, v2.y);
    v1.x > hmin + 0.01 && v1.x < hmax - 0.01 && h1.y > vmin + 0.01 && h1.y < vmax - 0.01
}

fn push_segment(segments: &mut Vec<(Pos2, Pos2)>, from: Pos2, to: Pos2) {
    if from != to {
        segments.push((from, to));
    }
}

struct ChartView {
    min_x: f32,
    min_y: f32,
    width: f32,
    height: f32,
}

fn chart_view(report: &CombinedChartReport, placed: &[PlacedNode]) -> ChartView {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for node in placed {
        min_x = min_x.min(node.bounds.min.x);
        min_y = min_y.min(node.bounds.min.y);
        max_x = max_x.max(node.bounds.max.x);
        max_y = max_y.max(node.bounds.max.y);
    }
    for (from, to) in connector_segments(report) {
        for point in [from, to] {
            min_x = min_x.min(point.x);
            min_y = min_y.min(point.y);
            max_x = max_x.max(point.x);
            max_y = max_y.max(point.y);
        }
    }
    ChartView {
        min_x: min_x - PADDING,
        min_y: min_y - PADDING,
        width: (max_x - min_x) + PADDING * 2.0,
        height: (max_y - min_y) + PADDING * 2.0,
    }
}

fn year_range(birth: Option<i32>, death: Option<i32>) -> String {
    match (birth, death) {
        (Some(birth), Some(death)) => format!("{birth}\u{2013}{death}"),
        (Some(birth), None) => format!("{birth}\u{2013}"),
        (None, Some(death)) => format!("\u{2013}{death}"),
        (None, None) => String::new(),
    }
}

const CSS: &str = r#"
body { font-family: system-ui, -apple-system, "Segoe UI", sans-serif; margin: 24px; color: #1e293b; background: #f8fafc; }
h1 { margin: 0 0 4px; }
p { margin: 2px 0; }
.muted { color: #64748b; font-size: 13px; }
.toolbar { display: flex; gap: 12px; align-items: center; margin-bottom: 20px; }
.toolbar span { color: #64748b; font-size: 13px; }
.chart { background: white; border: 1px solid #e2e8f0; border-radius: 12px; padding: 16px; }
.chart svg { width: 100%; max-width: 100%; height: auto; display: block; }
.card rect { fill: #ffffff; stroke: #94a3b8; stroke-width: 1.2; }
.card.root rect { fill: #eff6ff; stroke: #2563eb; stroke-width: 2; }
.card .name { font-size: 12px; font-weight: 600; fill: #0f172a; }
.card .name.compact { font-size: 10px; }
.card .years { font-size: 10px; fill: #475569; }
.card .years.compact { font-size: 9px; }
.edges line { stroke: #94a3b8; stroke-width: 1.2; }
.empty { color: #64748b; }
@media print { .toolbar { display: none; } body { background: white; margin: 0; } .chart { border: none; padding: 0; border-radius: 0; } @page { size: landscape; margin: 10mm; } }
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::layout::UnionGeom;
    use egui::vec2;

    fn report(mode: CombinedChartMode) -> CombinedChartReport {
        CombinedChartReport {
            mode,
            tree_name: "Family & Friends".to_string(),
            generated_at: "now".to_string(),
            root_id: "root".to_string(),
            root_name: "Ada <King>".to_string(),
            ancestor_generations: 3,
            descendant_generations: 3,
            scene: TreeScene {
                nodes: vec![
                    NodeGeom {
                        person_id: "root".to_string(),
                        display_name: "Ada King".to_string(),
                        lifespan: None,
                        branch_toggle: None,
                        bounds: Rect::from_min_size(Pos2::new(100.0, 100.0), vec2(140.0, 56.0)),
                    },
                    NodeGeom {
                        person_id: "father".to_string(),
                        display_name: "John Stone".to_string(),
                        lifespan: None,
                        branch_toggle: None,
                        bounds: Rect::from_min_size(Pos2::new(0.0, 0.0), vec2(140.0, 56.0)),
                    },
                    NodeGeom {
                        person_id: "child".to_string(),
                        display_name: "Bea Stone".to_string(),
                        lifespan: None,
                        branch_toggle: None,
                        bounds: Rect::from_min_size(Pos2::new(200.0, 250.0), vec2(140.0, 56.0)),
                    },
                ],
                unions: vec![UnionGeom {
                    family_id: "f1".to_string(),
                    parents: Vec::new(),
                    spouse_line: Some([Pos2::new(70.0, 56.0), Pos2::new(100.0, 56.0)]),
                    union: Pos2::new(170.0, 128.0),
                    trunk_y: 180.0,
                    trunk_lane: 0,
                    parent_rank_y: 100.0,
                    children: vec![("child".to_string(), Pos2::new(270.0, 250.0))],
                }],
                bounds: Rect::from_min_size(Pos2::new(0.0, 0.0), vec2(340.0, 306.0)),
            },
            people: vec![
                CombinedPerson {
                    person_id: "root".to_string(),
                    name: "Ada & King".to_string(),
                    birth_year: Some(1815),
                    death_year: Some(1852),
                },
                CombinedPerson {
                    person_id: "father".to_string(),
                    name: "John <Stone>".to_string(),
                    birth_year: Some(1780),
                    death_year: None,
                },
                CombinedPerson {
                    person_id: "child".to_string(),
                    name: "Bea Stone".to_string(),
                    birth_year: Some(1840),
                    death_year: None,
                },
            ],
        }
    }

    fn bow_tie_report() -> CombinedChartReport {
        let node = |id: &str, x: f32, y: f32| NodeGeom {
            person_id: id.to_string(),
            display_name: id.to_string(),
            lifespan: None,
            branch_toggle: None,
            bounds: Rect::from_min_size(Pos2::new(x, y), vec2(140.0, 56.0)),
        };
        CombinedChartReport {
            mode: CombinedChartMode::BowTie,
            tree_name: "Family".to_string(),
            generated_at: "now".to_string(),
            root_id: "child1".to_string(),
            root_name: "Child One".to_string(),
            ancestor_generations: 3,
            descendant_generations: 3,
            scene: TreeScene {
                nodes: vec![
                    node("father", 0.0, 0.0),
                    node("mother", 152.0, 0.0),
                    node("child1", 400.0, 200.0),
                    node("child2", 600.0, 200.0),
                ],
                unions: vec![UnionGeom {
                    family_id: "f1".to_string(),
                    parents: vec!["father".to_string(), "mother".to_string()],
                    spouse_line: Some([Pos2::new(140.0, 28.0), Pos2::new(152.0, 28.0)]),
                    union: Pos2::new(146.0, 28.0),
                    trunk_y: 180.0,
                    trunk_lane: 0,
                    parent_rank_y: 0.0,
                    children: vec![
                        ("child1".to_string(), Pos2::new(470.0, 200.0)),
                        ("child2".to_string(), Pos2::new(670.0, 200.0)),
                    ],
                }],
                bounds: Rect::from_min_size(Pos2::new(0.0, 0.0), vec2(740.0, 256.0)),
            },
            people: vec![
                CombinedPerson {
                    person_id: "father".to_string(),
                    name: "Father".to_string(),
                    birth_year: Some(1900),
                    death_year: Some(1950),
                },
                CombinedPerson {
                    person_id: "mother".to_string(),
                    name: "Mother".to_string(),
                    birth_year: Some(1902),
                    death_year: Some(1980),
                },
                CombinedPerson {
                    person_id: "child1".to_string(),
                    name: "Child One".to_string(),
                    birth_year: Some(1930),
                    death_year: None,
                },
                CombinedPerson {
                    person_id: "child2".to_string(),
                    name: "Child Two".to_string(),
                    birth_year: Some(1932),
                    death_year: None,
                },
            ],
        }
    }

    #[test]
    fn hourglass_renders_cards_connectors_and_years() {
        let html = render_html(&report(CombinedChartMode::Hourglass));
        assert!(html.contains("<h1>Hourglass Chart</h1>"), "{html}");
        assert!(html.contains("Ada &amp; King"));
        assert!(html.contains("John &lt;Stone&gt;"));
        assert!(html.contains("1815\u{2013}1852"));
        assert!(html.contains("class=\"card root\""));
        assert!(html.contains("<line"));
        assert!(html.contains("Family &amp; Friends"));
        assert!(html.contains("3 ancestor generations"));
        assert!(html.contains("3 descendant generations"));
    }

    #[test]
    fn long_names_wrap_inside_the_card() {
        let mut chart = report(CombinedChartMode::Hourglass);
        chart.people[0].name = "Феоктиста Соловьева".to_string();
        let html = render_html(&chart);
        assert!(html.contains(">Феоктиста</text>"), "{html}");
        assert!(html.contains(">Соловьева</text>"), "{html}");
    }

    #[test]
    fn very_long_names_use_compact_lines() {
        let mut chart = report(CombinedChartMode::Hourglass);
        chart.people[0].name = "Максимилиан Александрович Константинопольский".to_string();
        let html = render_html(&chart);
        assert!(html.contains("class=\"name compact\""), "{html}");
    }

    #[test]
    fn connectors_span_from_union_to_child() {
        let chart = report(CombinedChartMode::Hourglass);
        let union = &chart.scene.unions[0];
        let child = union.children[0].1;
        let segments = connector_segments(&chart);
        assert!(
            segments.iter().any(|(from, to)| {
                (from.y - union.trunk_y).abs() < 0.01
                    && (to.y - union.trunk_y).abs() < 0.01
                    && from.x.min(to.x) <= union.union.x + 0.01
                    && from.x.max(to.x) >= child.x - 0.01
            }),
            "branch must connect the union drop to the child: {segments:?}"
        );
    }

    #[test]
    fn bow_tie_connectors_attach_to_card_edges() {
        let chart = bow_tie_report();
        let segments = connector_segments(&chart);
        assert!(
            segments.contains(&(Pos2::new(28.0, 98.0), Pos2::new(28.0, 194.0))),
            "spouse line must touch both spouses: {segments:?}"
        );
        assert!(
            segments.contains(&(Pos2::new(28.0, 146.0), Pos2::new(128.0, 146.0))),
            "union drop must start at the spouse line: {segments:?}"
        );
        assert!(
            segments.contains(&(Pos2::new(128.0, 470.0), Pos2::new(158.0, 470.0))),
            "first child drop must end at the child edge: {segments:?}"
        );
        assert!(
            segments.contains(&(Pos2::new(128.0, 670.0), Pos2::new(158.0, 670.0))),
            "second child drop must end at the child edge: {segments:?}"
        );
        assert!(
            segments.contains(&(Pos2::new(128.0, 146.0), Pos2::new(128.0, 670.0))),
            "branch must connect the union drop and child drops: {segments:?}"
        );

        for (from, to) in &segments {
            for node in &chart.scene.nodes {
                let inner = transpose_rect(node).expand(-0.5);
                assert!(!inner.contains(*from), "endpoint {from:?} inside a card");
                assert!(!inner.contains(*to), "endpoint {to:?} inside a card");
            }
        }
    }

    #[test]
    fn bow_tie_non_adjacent_spouses_route_orthogonally() {
        let mut chart = bow_tie_report();
        chart.scene.nodes[1].bounds =
            Rect::from_min_size(Pos2::new(152.0, 152.0), vec2(140.0, 56.0));
        chart.scene.unions[0].children.clear();
        let segments = connector_segments(&chart);
        assert_eq!(
            segments,
            vec![
                (Pos2::new(98.0, 70.0), Pos2::new(104.0, 70.0)),
                (Pos2::new(104.0, 70.0), Pos2::new(104.0, 222.0)),
                (Pos2::new(104.0, 222.0), Pos2::new(110.0, 222.0)),
            ]
        );
    }

    #[test]
    fn bow_tie_long_edges_detour_around_blocking_cards() {
        let mut chart = bow_tie_report();
        chart.scene.nodes.push(NodeGeom {
            person_id: "blocker".to_string(),
            display_name: "Blocker".to_string(),
            lifespan: None,
            branch_toggle: None,
            bounds: Rect::from_min_size(Pos2::new(800.0, 242.0), vec2(140.0, 56.0)),
        });
        chart.scene.nodes.push(NodeGeom {
            person_id: "child3".to_string(),
            display_name: "Child Three".to_string(),
            lifespan: None,
            branch_toggle: None,
            bounds: Rect::from_min_size(Pos2::new(800.0, 400.0), vec2(140.0, 56.0)),
        });
        chart.scene.unions[0]
            .children
            .push(("child3".to_string(), Pos2::new(870.0, 400.0)));
        chart.people.push(CombinedPerson {
            person_id: "blocker".to_string(),
            name: "Blocker".to_string(),
            birth_year: None,
            death_year: None,
        });
        chart.people.push(CombinedPerson {
            person_id: "child3".to_string(),
            name: "Child Three".to_string(),
            birth_year: None,
            death_year: None,
        });

        let segments = connector_segments(&chart);
        let blocker = chart
            .scene
            .nodes
            .iter()
            .find(|node| node.person_id == "blocker")
            .map(transpose_rect)
            .expect("blocker");
        for (from, to) in &segments {
            assert!(
                !segment_hits_rect(*from, *to, blocker),
                "connector {from:?} -> {to:?} crosses the blocker"
            );
        }
        assert!(
            segments
                .iter()
                .any(|(_, to)| *to == Pos2::new(358.0, 870.0)),
            "long child drop must end at the child edge: {segments:?}"
        );
    }

    #[test]
    fn bow_tie_renders_a_transposed_view() {
        let hourglass = render_html(&report(CombinedChartMode::Hourglass));
        let bow_tie = render_html(&report(CombinedChartMode::BowTie));
        assert!(bow_tie.contains("<h1>Bow-tie Chart</h1>"));
        assert!(bow_tie.contains("Ada &amp; King"));
        assert_ne!(hourglass, bow_tie);
        let root_rect = bow_tie
            .split("<rect x=\"")
            .nth(1)
            .and_then(|part| part.split('"').next())
            .expect("rect");
        assert_ne!(root_rect, "100.0", "root x coordinate is transposed");
    }

    #[test]
    fn empty_scene_has_a_message() {
        let mut report = report(CombinedChartMode::Hourglass);
        report.scene.nodes.clear();
        report.scene.unions.clear();
        assert!(render_html(&report).contains("No people"));
    }

    #[test]
    fn file_names_describe_the_mode() {
        assert_eq!(
            file_name(CombinedChartMode::Hourglass, "Ada / King", "20260101"),
            "hourglass-Ada_King-20260101.html"
        );
        assert_eq!(
            file_name(CombinedChartMode::BowTie, "Ada / King", "20260101"),
            "bow-tie-Ada_King-20260101.html"
        );
    }
}

//! Shared printable ancestor chart renderer for photo trees and pedigrees.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::gui::layout::TreeScene;
use crate::report::html::{escape_html, image_data_uri};
use crate::report::text::truncate;

/// Which ancestor chart layout the shared renderer should produce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartLayout {
    PhotoTree,
    Pedigree,
}

/// One person in the chart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhotoTreePerson {
    pub person_id: String,
    pub name: String,
    pub number: Option<u32>,
    pub birth: String,
    pub birth_place: String,
    pub death: String,
    pub death_place: String,
    pub photo: Option<PathBuf>,
}

/// Everything needed to render an ancestor chart.
#[derive(Debug, Clone, PartialEq)]
pub struct PhotoTreeReport {
    pub title: String,
    pub tree_name: String,
    pub generated_at: String,
    pub root_name: String,
    pub generations: usize,
    pub scene: TreeScene,
    pub people: Vec<PhotoTreePerson>,
    pub layout: ChartLayout,
    pub include_photos: bool,
}

/// Default timestamped HTML file name.
pub fn file_name(root_name: &str, timestamp: &str) -> String {
    let subject =
        crate::report::sanitize_stem(root_name, crate::report::StemStyle::STANDARD, "tree");
    crate::report::file_name("photo-tree", &[&subject], timestamp, Some("html"))
}

/// Default timestamped standalone SVG file name.
pub fn svg_file_name(root_name: &str, timestamp: &str) -> String {
    let subject =
        crate::report::sanitize_stem(root_name, crate::report::StemStyle::STANDARD, "tree");
    crate::report::file_name("photo-tree", &[&subject], timestamp, Some("svg"))
}

/// Renders the chart as a standalone, printable HTML document.
pub fn render_html(report: &PhotoTreeReport) -> String {
    let mut html = String::with_capacity(8192 + report.scene.nodes.len() * 512);
    html.push_str(&crate::report::html::document_open());
    html.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">");
    html.push_str("<title>");
    html.push_str(&escape_html(&report.title));
    html.push_str(" \u{2014} ");
    html.push_str(&escape_html(&report.root_name));
    html.push_str("</title><style>");
    html.push_str(CSS);
    html.push_str("</style></head><body>");
    html.push_str("<div class=\"toolbar\"><button type=\"button\" onclick=\"window.print()\">Print</button><span>Print or save as PDF from the browser.</span></div>");
    html.push_str("<header><h1>");
    html.push_str(&escape_html(&report.title));
    html.push_str("</h1><p>");
    html.push_str(&escape_html(&report.tree_name));
    html.push_str("</p><p class=\"muted\">");
    html.push_str(&escape_html(&report.generated_at));
    html.push_str(" \u{00b7} ");
    html.push_str(&report.generations.to_string());
    html.push_str(" generations</p></header>");

    if report.scene.nodes.is_empty() {
        html.push_str("<p class=\"empty\">No people are available for this chart.</p>");
        html.push_str("</body></html>");
        return html;
    }

    let bounds = report.scene.bounds;
    let padding = 32.0;
    let width = (bounds.width() + padding * 2.0).max(320.0);
    let height = (bounds.height() + padding * 2.0).max(200.0);
    let map_x = |value: f32| value - bounds.min.x + padding;
    let map_y = |value: f32| value - bounds.min.y + padding;

    html.push_str("<main class=\"chart\"><svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 ");
    let _ = write!(html, "{width:.1} {height:.1}");
    html.push_str("\" role=\"img\" aria-label=\"");
    html.push_str(&escape_html(&report.title));
    html.push_str("\">");
    html.push_str("<g class=\"edges\">");
    for union in &report.scene.unions {
        if let Some([a, b]) = union.spouse_line {
            html.push_str(&line(map_x(a.x), map_y(a.y), map_x(b.x), map_y(b.y)));
        }
        let union_x = map_x(union.union.x);
        let union_y = map_y(union.union.y);
        let trunk_y = map_y(union.trunk_y);
        html.push_str(&line(union_x, union_y, union_x, trunk_y));
        if !union.children.is_empty() {
            // Include the parent drop point: a single off-centre child would
            // otherwise leave the trunk disconnected from it.
            let mut left = union_x;
            let mut right = union_x;
            for (_, point) in &union.children {
                let child_x = map_x(point.x);
                left = left.min(child_x);
                right = right.max(child_x);
            }
            html.push_str(&line(left, trunk_y, right, trunk_y));
            for (_, point) in &union.children {
                html.push_str(&line(
                    map_x(point.x),
                    trunk_y,
                    map_x(point.x),
                    map_y(point.y),
                ));
            }
        }
    }
    html.push_str("</g>");

    for (index, node) in report.scene.nodes.iter().enumerate() {
        let person = report
            .people
            .iter()
            .find(|person| person.person_id == node.person_id);
        let x = map_x(node.bounds.min.x);
        let y = map_y(node.bounds.min.y);
        let w = node.bounds.width();
        let h = node.bounds.height();
        // Pedigree charts use a taller card for a second name line and keep
        // it centred on the original 56-unit node footprint.
        let card_h = match report.layout {
            ChartLayout::Pedigree => PEDIGREE_CARD_HEIGHT,
            ChartLayout::PhotoTree => h,
        };
        let card_y = y - (card_h - h) * 0.5;
        let number = person.and_then(|person| person.number);
        let mut tooltip = person
            .map(|person| {
                [
                    event_line("b.", &person.birth, &person.birth_place),
                    event_line("d.", &person.death, &person.death_place),
                ]
                .into_iter()
                .filter(|line| !line.is_empty())
                .collect::<Vec<_>>()
                .join(" | ")
            })
            .unwrap_or_default();
        if let Some(number) = number {
            tooltip = if tooltip.is_empty() {
                format!("#{number}")
            } else {
                format!("#{number} \u{00b7} {tooltip}")
            };
        }
        let _ = write!(html, "<g class=\"card\">");
        if !tooltip.is_empty() {
            let _ = write!(html, "<title>{}</title>", escape_html(&tooltip));
        }
        let _ = write!(
            html,
            "<rect x=\"{x:.1}\" y=\"{card_y:.1}\" width=\"{w:.1}\" height=\"{card_h:.1}\" rx=\"8\" />"
        );
        let photo_uri = if report.include_photos {
            person
                .and_then(|person| person.photo.as_deref())
                .and_then(image_data_uri)
        } else {
            None
        };
        // Pedigree charts prioritise text: only reserve the portrait cell
        // when a real photo exists. The photo tree keeps its initials.
        let show_photo = report.include_photos
            && (photo_uri.is_some() || report.layout == ChartLayout::PhotoTree);
        let photo_size = match report.layout {
            ChartLayout::Pedigree => (card_h - 16.0).clamp(20.0, 40.0),
            ChartLayout::PhotoTree if photo_uri.is_some() => {
                (card_h - 16.0).clamp(20.0, PHOTO_CELL)
            }
            ChartLayout::PhotoTree => (card_h - 20.0).clamp(20.0, INITIAL_CELL),
        };
        let photo_x = x + 8.0;
        let photo_y = card_y + (card_h - photo_size) * 0.5;
        let text_x = if show_photo {
            photo_x + photo_size + 10.0
        } else {
            x + 8.0
        };
        if show_photo {
            if let Some(uri) = photo_uri {
                let _ = write!(
                    html,
                    "<defs><clipPath id=\"photo-{index}\"><rect x=\"{photo_x:.1}\" y=\"{photo_y:.1}\" width=\"{photo_size:.1}\" height=\"{photo_size:.1}\" rx=\"6\" /></clipPath></defs>"
                );
                let _ = write!(
                    html,
                    "<image href=\"{}\" x=\"{photo_x:.1}\" y=\"{photo_y:.1}\" width=\"{photo_size:.1}\" height=\"{photo_size:.1}\" preserveAspectRatio=\"xMidYMid slice\" clip-path=\"url(#photo-{index})\" />",
                    escape_html(&uri)
                );
            } else {
                let _ = write!(
                    html,
                    "<rect x=\"{photo_x:.1}\" y=\"{photo_y:.1}\" width=\"{photo_size:.1}\" height=\"{photo_size:.1}\" rx=\"6\" fill=\"#e2e8f0\" />"
                );
                let initial = person
                    .map(|person| first_letter(&person.name))
                    .unwrap_or_default();
                let initial_size = (photo_size * 0.4).clamp(14.0, 24.0);
                let _ = write!(
                    html,
                    "<text x=\"{:.1}\" y=\"{:.1}\" text-anchor=\"middle\" class=\"initial\" style=\"font-size:{initial_size:.0}px\">{}</text>",
                    photo_x + photo_size / 2.0,
                    photo_y + photo_size / 2.0 + 4.0,
                    escape_html(&initial)
                );
            }
        }
        let name_x = text_x;
        let text_right = x + w - 4.0;
        let name_width = (text_right - name_x).max(18.0);
        let detail_width = (text_right - text_x).max(18.0);
        let text_width = (text_right - text_x).max(1.0);
        let _ = write!(
            html,
            "<defs><clipPath id=\"text-{index}\"><rect x=\"{text_x:.1}\" y=\"{card_y:.1}\" width=\"{text_width:.1}\" height=\"{card_h:.1}\" /></clipPath></defs><g clip-path=\"url(#text-{index})\">"
        );
        let raw_name = person
            .map(|person| person.name.as_str())
            .unwrap_or(node.display_name.as_str());
        let names = wrap_name(raw_name, name_width);
        let (name_y, line_height) = match report.layout {
            ChartLayout::Pedigree => (card_y + 16.0, NAME_LINE_HEIGHT),
            ChartLayout::PhotoTree => match names.len() {
                0 | 1 => (card_y + 26.0, PHOTO_NAME_LINE_HEIGHT),
                2 => (card_y + 20.0, PHOTO_NAME_LINE_HEIGHT),
                _ => (card_y + 14.0, PHOTO_NAME_LINE_HEIGHT),
            },
        };
        for (line, name) in names.iter().enumerate() {
            let baseline = name_y + line as f32 * line_height;
            let _ = write!(
                html,
                "<text x=\"{name_x:.1}\" y=\"{baseline:.1}\" class=\"name\">{}</text>",
                escape_html(name)
            );
        }
        if let Some(person) = person {
            match report.layout {
                ChartLayout::Pedigree => {
                    let birth =
                        fitted_event_line("b.", &person.birth, &person.birth_place, detail_width);
                    let death =
                        fitted_event_line("d.", &person.death, &person.death_place, detail_width);
                    if !birth.is_empty() {
                        let _ = write!(
                            html,
                            "<text x=\"{text_x:.1}\" y=\"{:.1}\" class=\"dates\">{}</text>",
                            card_y + 53.0,
                            escape_html(&fit_text(&birth, detail_width, DATE_FONT_SIZE))
                        );
                    }
                    if !death.is_empty() {
                        let _ = write!(
                            html,
                            "<text x=\"{text_x:.1}\" y=\"{:.1}\" class=\"dates\">{}</text>",
                            card_y + 65.0,
                            escape_html(&fit_text(&death, detail_width, DATE_FONT_SIZE))
                        );
                    }
                }
                ChartLayout::PhotoTree => {
                    let dates = dates(&person.birth, &person.death);
                    if !dates.is_empty() {
                        let dates_y = match names.len() {
                            0 | 1 => card_y + 52.0,
                            2 => card_y + 60.0,
                            _ => card_y + 74.0,
                        };
                        let _ = write!(
                            html,
                            "<text x=\"{text_x:.1}\" y=\"{dates_y:.1}\" class=\"dates\">{}</text>",
                            escape_html(&fit_text(&dates, detail_width, DATE_FONT_SIZE))
                        );
                    }
                }
            }
        }
        html.push_str("</g></g>");
    }
    html.push_str("</svg></main>");
    html.push_str("</body></html>");
    html
}

/// Writes the rendered report to `path`.
pub fn write_html(path: &Path, report: &PhotoTreeReport) -> Result<usize, String> {
    crate::report::output::write_report(
        path,
        render_html(report),
        crate::model::print_profile::ReportKind::PhotoTree,
        &report.tree_name,
        &report.generated_at,
    )
}

fn line(x1: f32, y1: f32, x2: f32, y2: f32) -> String {
    format!(
        "<line x1=\"{x1:.1}\" y1=\"{y1:.1}\" x2=\"{x2:.1}\" y2=\"{y2:.1}\" vector-effect=\"non-scaling-stroke\" />"
    )
}

fn event_line(prefix: &str, date: &str, place: &str) -> String {
    let date = date.trim();
    let place = place.trim();
    match (date.is_empty(), place.is_empty()) {
        (true, true) => String::new(),
        (false, true) => format!("{prefix} {date}"),
        (true, false) => format!("{prefix} {place}"),
        (false, false) => format!("{prefix} {date} \u{00b7} {place}"),
    }
}

/// Keeps a place name only when the complete line fits the card.
fn fitted_event_line(prefix: &str, date: &str, place: &str, width: f32) -> String {
    let full = event_line(prefix, date, place);
    if full.chars().count() <= max_chars(width, DATE_FONT_SIZE) {
        full
    } else {
        event_line(prefix, date, "")
    }
}

fn dates(birth: &str, death: &str) -> String {
    match (birth.trim(), death.trim()) {
        ("", "") => String::new(),
        (birth, "") => birth.to_string(),
        ("", death) => death.to_string(),
        (birth, death) => format!("{birth} \u{2013} {death}"),
    }
}

/// Content-aware card metrics for the photo tree.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhotoTreeMetrics {
    pub card_width: f32,
    pub card_height: f32,
    pub max_cell: f32,
    pub name_width: f32,
}

/// Chooses a uniform card size that fits the photo tree content.
pub fn metrics(people: &[PhotoTreePerson]) -> PhotoTreeMetrics {
    let max_cell = if people.iter().any(|person| person.photo.is_some()) {
        PHOTO_CELL
    } else {
        INITIAL_CELL
    };
    let date_width = people
        .iter()
        .map(|person| {
            dates(&person.birth, &person.death).chars().count() as f32
                * DATE_FONT_SIZE
                * AVG_GLYPH_WIDTH
        })
        .fold(0.0, f32::max);

    let max_name_width = (MAX_CARD_WIDTH - 8.0 - max_cell - 10.0 - 4.0).min(MAX_NAME_WIDTH);
    let mut name_width = max_name_width;
    let mut max_lines = MAX_NAME_LINES;
    let mut found = false;
    let mut candidate = MIN_NAME_WIDTH;
    while candidate <= max_name_width {
        let mut lines = 0;
        let fits = people
            .iter()
            .all(|person| match wrap_name_checked(&person.name, candidate) {
                Some(wrapped) => {
                    lines = lines.max(wrapped.len());
                    true
                }
                None => false,
            });
        if fits {
            name_width = candidate;
            max_lines = lines.max(1);
            found = true;
            break;
        }
        candidate += 2.0;
    }
    if !found {
        max_lines = people
            .iter()
            .map(|person| wrap_name(&person.name, name_width).len().max(1))
            .max()
            .unwrap_or(1);
    }

    let text_width = name_width.max(date_width);
    let card_width =
        (8.0 + max_cell + 10.0 + text_width + 4.0).clamp(MIN_CARD_WIDTH, MAX_CARD_WIDTH);
    let card_height = match max_lines {
        1 if max_cell >= PHOTO_CELL => 72.0,
        1 => 64.0,
        2 if max_cell >= PHOTO_CELL => 80.0,
        2 => 76.0,
        _ if max_cell >= PHOTO_CELL => 92.0,
        _ => 88.0,
    };
    PhotoTreeMetrics {
        card_width,
        card_height,
        max_cell,
        name_width,
    }
}

const NAME_FONT_SIZE: f32 = 12.0;
const PHOTO_NAME_LINE_HEIGHT: f32 = 14.0;
const PHOTO_CELL: f32 = 56.0;
const INITIAL_CELL: f32 = 36.0;
const MIN_CARD_WIDTH: f32 = 180.0;
const MAX_CARD_WIDTH: f32 = 240.0;
const MIN_NAME_WIDTH: f32 = 90.0;
const MAX_NAME_WIDTH: f32 = 180.0;
const DATE_FONT_SIZE: f32 = 10.0;
/// Taller pedigree card that fits three name lines plus two date lines.
const PEDIGREE_CARD_HEIGHT: f32 = 70.0;
const MAX_NAME_LINES: usize = 3;
const NAME_LINE_HEIGHT: f32 = 12.0;
/// Conservative average glyph width relative to the font size. Cyrillic and
/// long place names need the extra margin.
const AVG_GLYPH_WIDTH: f32 = 0.66;

fn max_chars(width: f32, font_size: f32) -> usize {
    let per_char = (font_size * AVG_GLYPH_WIDTH).max(1.0);
    ((width / per_char).floor() as usize).max(1)
}

/// Shortens `value` so it fits inside `width` at `font_size`.
fn fit_text(value: &str, width: f32, font_size: f32) -> String {
    truncate(value, max_chars(width, font_size))
}

/// Wraps a name across at most [`MAX_NAME_LINES`] lines, fitting the last
/// line with an ellipsis when words remain.
fn wrap_name(value: &str, width: f32) -> Vec<String> {
    let max = max_chars(width, NAME_FONT_SIZE);
    let mut remaining = value.trim().to_string();
    let mut lines = Vec::new();
    if remaining.is_empty() {
        return lines;
    }
    loop {
        if lines.len() + 1 == MAX_NAME_LINES {
            lines.push(fit_text(&remaining, width, NAME_FONT_SIZE));
            return lines;
        }
        if remaining.chars().count() <= max {
            lines.push(remaining);
            return lines;
        }
        let chars: Vec<char> = remaining.chars().collect();
        let mut split = max.min(chars.len());
        for index in (1..split).rev() {
            if chars[index] == ' ' {
                split = index;
                break;
            }
        }
        let first: String = chars[..split].iter().collect();
        lines.push(first.trim_end().to_string());
        remaining = chars[split..].iter().collect::<String>();
        remaining = remaining.trim_start().to_string();
        if remaining.is_empty() {
            return lines;
        }
    }
}

/// Wraps a name into at most [`MAX_NAME_LINES`] lines, returning `None`
/// when the final line would need truncation.
fn wrap_name_checked(value: &str, width: f32) -> Option<Vec<String>> {
    let max = max_chars(width, NAME_FONT_SIZE);
    let mut remaining = value.trim().to_string();
    if remaining.is_empty() {
        return Some(Vec::new());
    }
    let mut lines = Vec::new();
    loop {
        if remaining.chars().count() <= max {
            lines.push(remaining);
            return Some(lines);
        }
        if lines.len() + 1 == MAX_NAME_LINES {
            return None;
        }
        let chars: Vec<char> = remaining.chars().collect();
        let mut split = max.min(chars.len());
        for index in (1..split).rev() {
            if chars[index] == ' ' {
                split = index;
                break;
            }
        }
        let first: String = chars[..split].iter().collect();
        lines.push(first.trim_end().to_string());
        remaining = chars[split..].iter().collect::<String>();
        remaining = remaining.trim_start().to_string();
        if remaining.is_empty() {
            return Some(lines);
        }
    }
}

fn first_letter(value: &str) -> String {
    value
        .chars()
        .find(|character| character.is_alphabetic())
        .map(|character| character.to_uppercase().to_string())
        .unwrap_or_else(|| "?".to_string())
}

const CSS: &str = r#"
body { font-family: system-ui, -apple-system, "Segoe UI", sans-serif; margin: 24px; color: #1e293b; background: #f8fafc; }
header h1 { margin: 0 0 4px; }
header p { margin: 2px 0; }
.muted { color: #64748b; }
.toolbar { display: flex; gap: 12px; align-items: center; margin-bottom: 20px; }
.toolbar span { color: #64748b; font-size: 13px; }
.chart { background: white; padding: 16px; border-radius: 12px; overflow: auto; }
.chart svg { width: 100%; max-width: 100%; height: auto; }
.card rect { fill: #ffffff; stroke: #94a3b8; stroke-width: 1.2; }
.card .name { font-size: 12px; font-weight: 600; fill: #0f172a; }
.card .dates { font-size: 10px; fill: #475569; }
.card .initial { font-size: 14px; font-weight: 600; fill: #475569; }
.card .number { font-size: 9px; font-weight: 700; fill: #2563eb; }
.edges line { stroke: #94a3b8; stroke-width: 1.2; }
.empty { color: #64748b; }
@media print { .toolbar { display: none; } body { background: white; margin: 0; } .chart { padding: 0; } @page { size: landscape; margin: 10mm; } }
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::html::display_name;
    use egui::{Pos2, Rect, vec2};

    fn report() -> PhotoTreeReport {
        let path = std::env::temp_dir().join(format!("stemma-photo-{}.png", uuid::Uuid::new_v4()));
        image::RgbaImage::from_pixel(2, 2, image::Rgba([10, 20, 30, 255]))
            .save(&path)
            .expect("png writes");
        PhotoTreeReport {
            title: "Photo Tree".to_string(),
            tree_name: "Family".to_string(),
            generated_at: "now".to_string(),
            root_name: "Ada & King".to_string(),
            generations: 4,
            scene: TreeScene {
                nodes: vec![crate::gui::layout::NodeGeom {
                    person_id: "p1".to_string(),
                    display_name: "Ada".to_string(),
                    lifespan: None,
                    branch_toggle: None,
                    bounds: Rect::from_min_size(Pos2::new(0.0, 0.0), vec2(140.0, 56.0)),
                }],
                unions: vec![crate::gui::layout::UnionGeom {
                    family_id: "f1".to_string(),
                    parents: Vec::new(),
                    spouse_line: Some([Pos2::new(70.0, 56.0), Pos2::new(90.0, 56.0)]),
                    union: Pos2::new(80.0, 56.0),
                    trunk_y: 100.0,
                    trunk_lane: 0,
                    parent_rank_y: 0.0,
                    children: vec![("p2".to_string(), Pos2::new(80.0, 150.0))],
                }],
                bounds: Rect::from_min_size(Pos2::new(0.0, 0.0), vec2(140.0, 150.0)),
            },
            people: vec![PhotoTreePerson {
                person_id: "p1".to_string(),
                name: "Ada & King".to_string(),
                number: None,
                birth: "1815".to_string(),
                birth_place: String::new(),
                death: "1852".to_string(),
                death_place: String::new(),
                photo: Some(path),
            }],
            layout: ChartLayout::PhotoTree,
            include_photos: true,
        }
    }

    fn person(name: &str, photo: Option<PathBuf>) -> PhotoTreePerson {
        PhotoTreePerson {
            person_id: "p1".to_string(),
            name: name.to_string(),
            number: None,
            birth: "10 Jan 1902".to_string(),
            birth_place: String::new(),
            death: "1983".to_string(),
            death_place: String::new(),
            photo,
        }
    }

    #[test]
    fn metrics_use_compact_cards_for_short_names() {
        let metrics = metrics(&[person("Ada King", None)]);
        assert_eq!(metrics.max_cell, INITIAL_CELL);
        assert_eq!(metrics.card_width, MIN_CARD_WIDTH);
        assert_eq!(metrics.card_height, 64.0);
    }

    #[test]
    fn metrics_grow_for_long_names_and_real_photos() {
        let metrics = metrics(&[person(
            "Феоктиста Соловьева",
            Some(PathBuf::from("photo.png")),
        )]);
        assert_eq!(metrics.max_cell, PHOTO_CELL);
        assert!(metrics.card_width > MIN_CARD_WIDTH);
        assert!(metrics.card_height >= 80.0);
    }

    #[test]
    fn photo_tree_wraps_long_names_and_dates() {
        let mut report = report();
        report.scene.nodes[0].bounds = Rect::from_min_size(Pos2::new(0.0, 0.0), vec2(210.0, 84.0));
        report.people[0].name = "Феоктиста Соловьева".to_string();
        report.people[0].birth = "10 Jan 1902".to_string();
        report.people[0].death = "1983".to_string();
        let html = render_html(&report);
        assert!(html.contains(">Феоктиста</text>"), "{html}");
        assert!(html.contains(">Соловьева</text>"), "{html}");
        assert!(html.contains("10 Jan 1902 \u{2013} 1983"), "{html}");
        assert!(!html.contains('…'), "{html}");
        assert!(html.contains("height=\"84.0\""), "{html}");
        if let Some(path) = report.people[0].photo.as_ref() {
            let _ = std::fs::remove_file(path);
        }
    }

    #[test]
    fn renders_cards_connectors_and_images() {
        let report = report();
        let html = render_html(&report);
        assert!(html.contains("Ada &amp; King"), "{html}");
        assert!(html.contains("1815"));
        assert!(html.contains("data:image/png;base64,"));
        assert!(html.contains("<line"));
        assert!(html.contains("Photo Tree"));
        if let Some(path) = report.people[0].photo.as_ref() {
            let _ = std::fs::remove_file(path);
        }
    }

    #[test]
    fn empty_scene_has_a_message() {
        let mut report = report();
        report.scene.nodes.clear();
        report.scene.unions.clear();
        let html = render_html(&report);
        assert!(html.contains("No people"));
        if let Some(path) = report.people[0].photo.as_ref() {
            let _ = std::fs::remove_file(path);
        }
    }

    #[test]
    fn file_names_are_sanitized() {
        assert_eq!(
            file_name("Ada / King", "20260101"),
            "photo-tree-Ada_King-20260101.html"
        );
    }

    #[test]
    fn trunk_line_connects_the_union_to_an_off_centre_child() {
        let mut report = report();
        report.scene.unions[0].union = Pos2::new(40.0, 56.0);
        report.scene.unions[0].children = vec![("p2".to_string(), Pos2::new(120.0, 150.0))];
        let html = render_html(&report);
        // Scene padding is 32: union x 40 -> 72, child x 120 -> 152,
        // trunk y 100 -> 132.
        assert!(
            html.contains("x1=\"72.0\" y1=\"132.0\" x2=\"152.0\" y2=\"132.0\""),
            "{html}"
        );
        if let Some(path) = report.people[0].photo.as_ref() {
            let _ = std::fs::remove_file(path);
        }
    }

    #[test]
    fn long_names_and_places_fit_inside_the_card() {
        let mut report = report();
        report.people[0].name = "Александра Напиловская".to_string();
        report.people[0].birth_place = "Очень длинное название места рождения".to_string();
        report.layout = ChartLayout::Pedigree;
        report.include_photos = false;
        let html = render_html(&report);
        assert!(html.contains("clip-path=\"url(#text-0)\""), "{html}");
        assert!(!html.contains("Александра Напиловская"), "{html}");
        assert!(html.contains("class=\"name\">Александра</text>"), "{html}");
        assert!(html.contains("class=\"name\">Напиловская</text>"), "{html}");
        assert!(
            html.contains("class=\"dates\">b. 1815</text>"),
            "the long place is hidden: {html}"
        );
        assert!(
            html.contains("Очень длинное название места рождения"),
            "the full place stays in the tooltip: {html}"
        );
        assert!(!html.contains('…'), "{html}");
        if let Some(path) = report.people[0].photo.as_ref() {
            let _ = std::fs::remove_file(path);
        }
    }

    #[test]
    fn short_places_stay_visible_when_they_fit() {
        let mut report = report();
        report.people[0].birth_place = "Bath".to_string();
        report.people[0].death_place = "London".to_string();
        report.layout = ChartLayout::Pedigree;
        report.include_photos = false;
        let html = render_html(&report);
        assert!(
            html.contains("class=\"dates\">b. 1815 \u{00b7} Bath</text>"),
            "{html}"
        );
        assert!(
            html.contains("class=\"dates\">d. 1852 \u{00b7} London</text>"),
            "{html}"
        );
        assert!(html.contains("<title>b. 1815 \u{00b7} Bath | d. 1852 \u{00b7} London</title>"));
        if let Some(path) = report.people[0].photo.as_ref() {
            let _ = std::fs::remove_file(path);
        }
    }

    #[test]
    fn pedigree_cards_skip_the_initial_box_without_a_photo() {
        let mut report = report();
        report.people[0].photo = None;
        report.layout = ChartLayout::Pedigree;
        report.include_photos = true;
        let html = render_html(&report);
        assert!(!html.contains("class=\"initial\""), "{html}");
        if let Some(path) = report.people[0].photo.as_ref() {
            let _ = std::fs::remove_file(path);
        }
    }

    #[test]
    fn wrap_name_uses_word_boundaries() {
        assert_eq!(
            wrap_name("Александра Напиловская", 128.0),
            vec!["Александра", "Напиловская"]
        );
        assert_eq!(wrap_name("Ada King", 128.0), vec!["Ada King"]);
        assert_eq!(
            wrap_name("Михаил Андреевич Соловьёв", 78.0),
            vec!["Михаил", "Андреевич", "Соловьёв"]
        );
        let lines = wrap_name("Михаил Андреевич Соловьёв Иванович", 78.0);
        assert_eq!(lines.len(), 3);
        assert!(lines[2].ends_with('…'));
    }

    #[test]
    fn three_line_names_render_without_a_number_column() {
        let mut report = report();
        report.people[0].name = "Михаил Андреевич Соловьёв".to_string();
        report.people[0].number = Some(22);
        report.layout = ChartLayout::Pedigree;
        report.include_photos = false;
        let html = render_html(&report);
        for line in ["Михаил", "Андреевич", "Соловьёв"] {
            assert!(
                html.contains(&format!("class=\"name\">{line}</text>")),
                "{html}"
            );
        }
        assert!(!html.contains("class=\"number\""), "{html}");
        assert!(
            html.contains("#22"),
            "the number stays in the tooltip: {html}"
        );
        assert!(html.contains("height=\"70.0\""), "{html}");
        if let Some(path) = report.people[0].photo.as_ref() {
            let _ = std::fs::remove_file(path);
        }
    }

    #[test]
    fn dates_and_truncation() {
        assert_eq!(dates("1815", "1852"), "1815 \u{2013} 1852");
        assert_eq!(dates("", ""), "");
        assert_eq!(truncate("abcdef", 4), "abc\u{2026}");
        assert_eq!(display_name(Path::new("/tmp/a.jpg")), "a.jpg");
    }
}

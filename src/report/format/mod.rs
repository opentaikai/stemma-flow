//! HTML-to-document conversion for the non-HTML report formats.
//!
//! Reports are rendered as HTML first. This module parses that HTML into a
//! small block model and writes it as plain text, RTF, LaTeX or OpenDocument
//! Text without relying on external tools.

mod html;
mod latex;
mod odt;
mod rtf;
mod text;

use std::fs;
use std::path::Path;

use image::GenericImageView as _;

pub(crate) use html::parse;

/// A block in a converted report.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Block {
    Heading {
        level: u8,
        content: Vec<Inline>,
    },
    Paragraph(Vec<Inline>),
    List {
        ordered: bool,
        items: Vec<Vec<Block>>,
    },
    Table(Vec<Vec<TableCell>>),
    Image(ImageData),
    Svg {
        raw: String,
        text: Vec<String>,
    },
    Rule,
}

/// One table cell, including nested block content.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TableCell {
    pub blocks: Vec<Block>,
    pub header: bool,
    pub colspan: usize,
}

/// One embedded image decoded from a data URI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ImageData {
    pub mime: String,
    pub bytes: Vec<u8>,
    pub alt: String,
}

/// Inline content inside a paragraph or heading.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Inline {
    Text(String),
    Bold(Vec<Inline>),
    Italic(Vec<Inline>),
    Underline(Vec<Inline>),
    Link { href: String, content: Vec<Inline> },
    LineBreak,
    Image(ImageData),
}

/// A parsed report document.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Document {
    pub title: String,
    pub blocks: Vec<Block>,
    pub css: String,
}

/// Writes a report as plain text.
pub(crate) fn write_text(path: &Path, html: &str) -> Result<usize, String> {
    let document = parse(html);
    let text = text::render(&document);
    fs::write(path, text.as_bytes()).map_err(|error| error.to_string())?;
    Ok(text.len())
}

/// Writes a report as RTF.
pub(crate) fn write_rtf(path: &Path, html: &str) -> Result<usize, String> {
    let document = parse(html);
    let rtf = rtf::render(&document);
    fs::write(path, rtf.as_bytes()).map_err(|error| error.to_string())?;
    Ok(rtf.len())
}

/// Writes a report as a LaTeX source file.
pub(crate) fn write_latex(path: &Path, html: &str) -> Result<usize, String> {
    let document = parse(html);
    let latex = latex::render(path, &document)?;
    fs::write(path, latex.as_bytes()).map_err(|error| error.to_string())?;
    Ok(latex.len())
}

/// Writes a report as OpenDocument Text.
pub(crate) fn write_odt(path: &Path, html: &str) -> Result<usize, String> {
    let document = parse(html);
    let bytes = odt::render(&document)?;
    fs::write(path, &bytes).map_err(|error| error.to_string())?;
    Ok(bytes.len())
}

/// Joins the plain-text content of inline nodes.
pub(crate) fn inline_text(inlines: &[Inline]) -> String {
    let mut out = String::new();
    for inline in inlines {
        match inline {
            Inline::Text(text) => out.push_str(text),
            Inline::Bold(children) | Inline::Italic(children) | Inline::Underline(children) => {
                out.push_str(&inline_text(children))
            }
            Inline::Link { content, .. } => out.push_str(&inline_text(content)),
            Inline::LineBreak => out.push('\n'),
            Inline::Image(image) => {
                if image.alt.trim().is_empty() {
                    out.push_str("[Image]");
                } else {
                    out.push_str("[Image: ");
                    out.push_str(image.alt.trim());
                    out.push(']');
                }
            }
        }
    }
    out
}

/// Flattens a cell's blocks into one readable line.
pub(crate) fn cell_text(blocks: &[Block]) -> String {
    let mut parts = Vec::new();
    for block in blocks {
        let text = match block {
            Block::Heading { content, .. } | Block::Paragraph(content) => inline_text(content),
            Block::List { items, .. } => items
                .iter()
                .map(|item| cell_text(item))
                .collect::<Vec<_>>()
                .join("; "),
            Block::Table(rows) => rows
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|cell| cell_text(&cell.blocks))
                        .collect::<Vec<_>>()
                        .join(" | ")
                })
                .collect::<Vec<_>>()
                .join(" / "),
            Block::Image(image) => {
                if image.alt.trim().is_empty() {
                    "[Image]".to_string()
                } else {
                    format!("[Image: {}]", image.alt.trim())
                }
            }
            Block::Svg { text, .. } => text.join(" "),
            Block::Rule => String::new(),
        };
        let text = text.trim();
        if !text.is_empty() {
            parts.push(text.to_string());
        }
    }
    parts.join(" / ")
}

/// Returns the image file extension for an embedded MIME type.
pub(crate) fn image_extension(mime: &str) -> &'static str {
    match mime.to_ascii_lowercase().as_str() {
        "image/jpeg" | "image/jpg" => "jpg",
        "image/gif" => "gif",
        "image/webp" => "webp",
        "image/bmp" => "bmp",
        "image/svg+xml" => "svg",
        _ => "png",
    }
}

/// Returns the image bytes normalised to a format the target writer supports.
pub(crate) fn image_bytes_for(image: &ImageData, allow_jpeg: bool) -> (String, Vec<u8>) {
    let mime = image.mime.to_ascii_lowercase();
    if mime == "image/png" || (allow_jpeg && matches!(mime.as_str(), "image/jpeg" | "image/jpg")) {
        return (mime, image.bytes.clone());
    }
    if mime == "image/svg+xml" {
        return (mime, image.bytes.clone());
    }
    match image::load_from_memory(&image.bytes) {
        Ok(decoded) => {
            let mut png = std::io::Cursor::new(Vec::new());
            if decoded.write_to(&mut png, image::ImageFormat::Png).is_ok() {
                ("image/png".to_string(), png.into_inner())
            } else {
                ("image/png".to_string(), image.bytes.clone())
            }
        }
        Err(_) => ("image/png".to_string(), image.bytes.clone()),
    }
}

/// Reads image dimensions when the image can be decoded.
pub(crate) fn image_dimensions(image: &ImageData) -> Option<(u32, u32)> {
    image::load_from_memory(&image.bytes)
        .ok()
        .map(|decoded| decoded.dimensions())
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::Engine as _;
    use std::io::Read;

    const SAMPLE: &str = "\
<!doctype html><html><head><title>Sample &amp; Report</title>\
<style>.toolbar { display: none; }</style></head><body>\
<div class=\"toolbar\"><button>Print</button><span>Hint</span></div>\
<h1>Report &amp; Title</h1><p>Ada &lt;King&gt; &amp; Charles</p>\
<table><thead><tr><th>Name</th><th>Date</th></tr></thead>\
<tbody><tr><td>Ada</td><td>1815</td></tr></tbody></table>\
<ul><li>One</li><li>Two</li></ul>\
</body></html>";

    #[test]
    fn parses_headings_tables_lists_and_entities() {
        let document = parse(SAMPLE);
        assert_eq!(document.title, "Sample & Report");
        assert!(!document.css.is_empty());
        let text = text::render(&document);
        assert!(text.contains("Report & Title"), "{text}");
        assert!(text.contains("Ada <King> & Charles"), "{text}");
        assert!(text.contains("Name"), "{text}");
        assert!(text.contains("1815"), "{text}");
        assert!(text.contains("- One"), "{text}");
        assert!(!text.contains("Hint"), "{text}");
    }

    #[test]
    fn rtf_escapes_text_and_structures() {
        let document = parse("<html><body><h1>Report</h1><p>Ada &amp; {King}</p></body></html>");
        let rtf = rtf::render(&document);
        assert!(rtf.starts_with("{\\rtf1"), "{rtf}");
        assert!(rtf.contains("\\b"), "{rtf}");
        assert!(rtf.contains("Ada & \\{King\\}"), "{rtf}");
        assert!(rtf.ends_with('}'), "{rtf}");
    }

    #[test]
    fn latex_escapes_text_and_structures() {
        let document = parse(
            "<html><body><h1>Report</h1><p>Ada &amp; {King}</p>\
             <table><tr><th>Name</th><th>Date</th></tr><tr><td>Ada</td><td>1815</td></tr></table>\
             </body></html>",
        );
        let path = std::env::temp_dir().join(format!("stemma-{}.tex", uuid::Uuid::new_v4()));
        let latex = latex::render(&path, &document).expect("latex");
        assert!(latex.starts_with("\\documentclass"), "{latex}");
        assert!(latex.contains("\\section*{Report}"), "{latex}");
        assert!(latex.contains("Ada \\& \\{King\\}"), "{latex}");
        assert!(latex.contains("\\begin{tabularx}"), "{latex}");
        assert!(latex.contains("\\end{document}"), "{latex}");
    }

    #[test]
    fn odt_contains_the_required_package_entries() {
        let document = parse(SAMPLE);
        let bytes = odt::render(&document).expect("odt");
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("zip");
        let mut mimetype = String::new();
        archive
            .by_name("mimetype")
            .expect("mimetype")
            .read_to_string(&mut mimetype)
            .expect("read mimetype");
        assert_eq!(mimetype, "application/vnd.oasis.opendocument.text");
        let mut content = String::new();
        archive
            .by_name("content.xml")
            .expect("content")
            .read_to_string(&mut content)
            .expect("read content");
        assert!(content.contains("Report &amp; Title"), "{content}");
        assert!(content.contains("<table:table"), "{content}");
        assert!(content.contains("<text:list"), "{content}");
        assert!(archive.by_name("styles.xml").is_ok());
        assert!(archive.by_name("META-INF/manifest.xml").is_ok());
    }

    #[test]
    fn embeds_images_in_rtf_odt_and_latex() {
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 255]))
            .write_to(&mut png, image::ImageFormat::Png)
            .expect("png");
        let encoded = base64::engine::general_purpose::STANDARD.encode(png.into_inner());
        let html = format!(
            "<html><body><img src=\"data:image/png;base64,{encoded}\" alt=\"Ada\"></body></html>"
        );
        let document = parse(&html);
        let rtf = rtf::render(&document);
        assert!(rtf.contains("\\pict\\pngblip"), "{rtf}");
        let odt = odt::render(&document).expect("odt");
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(odt)).expect("zip");
        assert!(archive.by_name("Pictures/image-1.png").is_ok());
        let path = std::env::temp_dir().join(format!("stemma-{}.tex", uuid::Uuid::new_v4()));
        let latex = latex::render(&path, &document).expect("latex");
        assert!(latex.contains("\\includegraphics"), "{latex}");
        let assets = path.with_file_name(format!(
            "{}-assets",
            path.file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("report")
        ));
        assert!(assets.join("image-1.png").is_file());
        let _ = std::fs::remove_dir_all(assets);
    }

    #[test]
    fn converts_a_real_individual_list_report() {
        let report = crate::report::individual_list::IndividualListReport {
            tree_name: "Family & Friends".to_string(),
            generated_at: "now".to_string(),
            filter: vec!["Place: London".to_string()],
            columns: vec!["Name".to_string(), "Birth".to_string()],
            rows: vec![
                vec!["Ada & King".to_string(), "1815".to_string()],
                vec!["Bea <Stone>".to_string(), "1840".to_string()],
            ],
        };
        let html = crate::report::individual_list::render_html(&report);
        let document = parse(&html);
        let text = text::render(&document);
        assert!(text.contains("Individual List"), "{text}");
        assert!(text.contains("Ada & King"), "{text}");
        assert!(text.contains("Bea <Stone>"), "{text}");
        assert!(text.contains("Place: London"), "{text}");
        assert!(!text.contains("Print or save"), "{text}");
        let rtf = rtf::render(&document);
        assert!(rtf.contains("Ada & King"), "{rtf}");
        let latex = latex::render(
            &std::env::temp_dir().join(format!("stemma-{}.tex", uuid::Uuid::new_v4())),
            &document,
        )
        .expect("latex");
        assert!(latex.contains("Ada \\& King"), "{latex}");
    }

    #[test]
    fn converts_a_real_pedigree_chart() {
        use crate::gui::layout::{NodeGeom, TreeScene, UnionGeom};
        use crate::report::photo_tree::{ChartLayout, PhotoTreePerson, PhotoTreeReport};
        use egui::{Pos2, Rect, vec2};

        let report = PhotoTreeReport {
            title: "Pedigree Chart".to_string(),
            tree_name: "Family & Friends".to_string(),
            generated_at: "now".to_string(),
            root_name: "Ada King".to_string(),
            generations: 4,
            scene: TreeScene {
                nodes: vec![NodeGeom {
                    person_id: "root".to_string(),
                    display_name: "Ada King".to_string(),
                    lifespan: None,
                    branch_toggle: None,
                    bounds: Rect::from_min_size(Pos2::new(0.0, 0.0), vec2(140.0, 56.0)),
                }],
                unions: vec![UnionGeom {
                    family_id: "f1".to_string(),
                    parents: Vec::new(),
                    spouse_line: None,
                    union: Pos2::new(80.0, 56.0),
                    trunk_y: 100.0,
                    trunk_lane: 0,
                    parent_rank_y: 0.0,
                    children: vec![("root".to_string(), Pos2::new(80.0, 150.0))],
                }],
                bounds: Rect::from_min_size(Pos2::new(0.0, 0.0), vec2(140.0, 150.0)),
            },
            people: vec![PhotoTreePerson {
                person_id: "root".to_string(),
                name: "Ada & King".to_string(),
                number: Some(1),
                birth: "1815".to_string(),
                birth_place: "London".to_string(),
                death: "1852".to_string(),
                death_place: "Bath".to_string(),
                photo: None,
            }],
            layout: ChartLayout::Pedigree,
            include_photos: false,
        };
        let html = crate::report::pedigree::render_html(&report);
        let document = parse(&html);
        let text = text::render(&document);
        assert!(text.contains("Ada & King"), "{text}");
        let odt = odt::render(&document).expect("odt");
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(odt)).expect("zip");
        assert!(archive.by_name("Pictures/chart-1.svg").is_ok());
    }

    #[test]
    fn chart_svg_keeps_its_text_and_becomes_an_odt_image() {
        let html = "<html><body><svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\">\
                    <text>Ada King</text></svg></body></html>";
        let document = parse(html);
        let text = text::render(&document);
        assert!(text.contains("Ada King"), "{text}");
        let odt = odt::render(&document).expect("odt");
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(odt)).expect("zip");
        assert!(archive.by_name("Pictures/chart-1.svg").is_ok());
    }
}

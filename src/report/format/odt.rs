//! OpenDocument Text writer.

use std::fmt::Write as _;
use std::io::{Cursor, Write as _};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::{
    Block, Document, ImageData, Inline, TableCell, image_bytes_for, image_dimensions,
    image_extension,
};

const MIMETYPE: &str = "application/vnd.oasis.opendocument.text";

pub(crate) fn render(document: &Document) -> Result<Vec<u8>, String> {
    let mut writer = Writer {
        css: document.css.clone(),
        ..Writer::default()
    };
    writer.blocks(&document.blocks)?;
    let content = writer.content();
    let styles = styles();
    let meta = meta(document);
    let manifest = manifest(&writer.assets);
    let mut buffer = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut buffer);
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file("mimetype", stored)
            .map_err(|error| error.to_string())?;
        zip.write_all(MIMETYPE.as_bytes())
            .map_err(|error| error.to_string())?;
        zip.start_file("content.xml", deflated)
            .map_err(|error| error.to_string())?;
        zip.write_all(content.as_bytes())
            .map_err(|error| error.to_string())?;
        zip.start_file("styles.xml", deflated)
            .map_err(|error| error.to_string())?;
        zip.write_all(styles.as_bytes())
            .map_err(|error| error.to_string())?;
        zip.start_file("meta.xml", deflated)
            .map_err(|error| error.to_string())?;
        zip.write_all(meta.as_bytes())
            .map_err(|error| error.to_string())?;
        zip.start_file("META-INF/manifest.xml", deflated)
            .map_err(|error| error.to_string())?;
        zip.write_all(manifest.as_bytes())
            .map_err(|error| error.to_string())?;
        for asset in &writer.assets {
            zip.start_file(&asset.path, stored)
                .map_err(|error| error.to_string())?;
            zip.write_all(&asset.bytes)
                .map_err(|error| error.to_string())?;
        }
        zip.finish().map_err(|error| error.to_string())?;
    }
    Ok(buffer.into_inner())
}

#[derive(Default)]
struct Writer {
    body: String,
    css: String,
    assets: Vec<Asset>,
    image_index: usize,
    chart_index: usize,
    frame_index: usize,
    table_index: usize,
}

struct Asset {
    path: String,
    mime: String,
    bytes: Vec<u8>,
}

impl Writer {
    fn content(&self) -> String {
        let mut out = String::new();
        out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        out.push_str(
            "<office:document-content \
             xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
             xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" \
             xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" \
             xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" \
             xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" \
             xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" \
             xmlns:xlink=\"http://www.w3.org/1999/xlink\" \
             xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\" \
             office:version=\"1.2\">\n",
        );
        out.push_str("<office:body><office:text>\n");
        out.push_str(&self.body);
        out.push_str("</office:text></office:body></office:document-content>\n");
        out
    }

    fn blocks(&mut self, blocks: &[Block]) -> Result<(), String> {
        for block in blocks {
            self.block(block)?;
        }
        Ok(())
    }

    fn block(&mut self, block: &Block) -> Result<(), String> {
        match block {
            Block::Heading { level, content } => {
                let level = (*level).clamp(1, 4);
                let _ = write!(
                    self.body,
                    "<text:h text:outline-level=\"{level}\" text:style-name=\"Heading_{level}\">"
                );
                self.inlines(content);
                self.body.push_str("</text:h>\n");
            }
            Block::Paragraph(content) => {
                self.body.push_str("<text:p text:style-name=\"Standard\">");
                self.inlines(content);
                self.body.push_str("</text:p>\n");
            }
            Block::List { ordered, items } => {
                let style = if *ordered { "L1Number" } else { "L1" };
                let _ = writeln!(self.body, "<text:list text:style-name=\"{style}\">");
                for item in items {
                    self.body.push_str("<text:list-item>");
                    self.blocks(item)?;
                    self.body.push_str("</text:list-item>\n");
                }
                self.body.push_str("</text:list>\n");
            }
            Block::Table(rows) => self.table(rows)?,
            Block::Image(image) => {
                self.body.push_str("<text:p text:style-name=\"Standard\">");
                if let Some((path, width, height)) = self.image_asset(image)? {
                    self.frame(&path, width, height);
                } else {
                    let _ = write!(
                        self.body,
                        "{}",
                        xml_escape(&format!("[Image: {}]", image.alt.trim()))
                    );
                }
                self.body.push_str("</text:p>\n");
            }
            Block::Svg { raw, text } => {
                self.body.push_str("<text:p text:style-name=\"Standard\">");
                let path = self.svg_asset(raw)?;
                let (width, height) = svg_size(raw);
                self.frame(&path, width, height);
                if text.is_empty() {
                    // The embedded SVG already carries the chart text.
                }
                self.body.push_str("</text:p>\n");
            }
            Block::Rule => {
                self.body
                    .push_str("<text:p text:style-name=\"HorizontalLine\"/>\n");
            }
        }
        Ok(())
    }

    fn table(&mut self, rows: &[Vec<TableCell>]) -> Result<(), String> {
        if rows.is_empty() {
            return Ok(());
        }
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns == 0 {
            return Ok(());
        }
        self.table_index += 1;
        let _ = writeln!(
            self.body,
            "<table:table table:name=\"Table{}\" table:style-name=\"Table1\">",
            self.table_index
        );
        let _ = writeln!(
            self.body,
            "<table:table-column table:number-columns-repeated=\"{columns}\"/>"
        );
        for row in rows {
            self.body.push_str("<table:table-row>");
            for cell in row {
                let style = if cell.header {
                    "Table1.Header"
                } else {
                    "Table1.Cell"
                };
                let _ = write!(
                    self.body,
                    "<table:table-cell table:style-name=\"{style}\" office:value-type=\"string\""
                );
                if cell.colspan > 1 {
                    let _ = write!(
                        self.body,
                        " table:number-columns-spanned=\"{}\"",
                        cell.colspan
                    );
                }
                self.body.push('>');
                if cell.blocks.is_empty() {
                    self.body.push_str("<text:p/>");
                } else {
                    self.blocks(&cell.blocks)?;
                }
                self.body.push_str("</table:table-cell>");
                if cell.colspan > 1 {
                    let _ = write!(
                        self.body,
                        "<table:covered-table-cell table:number-columns-repeated=\"{}\"/>",
                        cell.colspan - 1
                    );
                }
            }
            self.body.push_str("</table:table-row>\n");
        }
        self.body.push_str("</table:table>\n");
        Ok(())
    }

    fn image_asset(&mut self, image: &ImageData) -> Result<Option<(String, f64, f64)>, String> {
        let (mime, bytes) = image_bytes_for(image, true);
        let extension = image_extension(&mime);
        if extension == "svg" {
            return Ok(None);
        }
        self.image_index += 1;
        let file = format!("image-{}.{}", self.image_index, extension);
        let path = format!("Pictures/{file}");
        let (width, height) = image_dimensions(image)
            .map(|(width, height)| fit_image(width as f64, height as f64))
            .unwrap_or((10.0, 7.5));
        self.assets.push(Asset {
            path: path.clone(),
            mime,
            bytes,
        });
        Ok(Some((path, width, height)))
    }

    fn svg_asset(&mut self, raw: &str) -> Result<String, String> {
        self.chart_index += 1;
        let path = format!("Pictures/chart-{}.svg", self.chart_index);
        let svg = inject_svg_css(raw, &self.css);
        self.assets.push(Asset {
            path: path.clone(),
            mime: "image/svg+xml".to_string(),
            bytes: svg.into_bytes(),
        });
        Ok(path)
    }

    fn frame(&mut self, path: &str, width: f64, height: f64) {
        self.frame_index += 1;
        let _ = write!(
            self.body,
            "<draw:frame draw:name=\"Frame{}\" text:anchor-type=\"as-char\" \
             svg:width=\"{width:.2}cm\" svg:height=\"{height:.2}cm\">\
             <draw:image xlink:href=\"{}\" xlink:type=\"simple\" \
             xlink:show=\"embed\" xlink:actuate=\"onLoad\"/></draw:frame>",
            self.frame_index,
            xml_escape(path)
        );
    }

    fn inlines(&mut self, inlines: &[Inline]) {
        for inline in inlines {
            match inline {
                Inline::Text(text) => self.body.push_str(&xml_escape(text)),
                Inline::Bold(children) => self.span("Strong", children),
                Inline::Italic(children) => self.span("Emphasis", children),
                Inline::Underline(children) => self.span("Underline", children),
                Inline::Link { href, content } => {
                    if href.trim().is_empty() || href.starts_with('#') {
                        self.inlines(content);
                    } else {
                        let _ = write!(
                            self.body,
                            "<text:a xlink:href=\"{}\">",
                            xml_escape(href.trim())
                        );
                        self.inlines(content);
                        self.body.push_str("</text:a>");
                    }
                }
                Inline::LineBreak => self.body.push_str("<text:line-break/>"),
                Inline::Image(image) => {
                    self.body
                        .push_str(&xml_escape(&format!("[Image: {}]", image.alt.trim())));
                }
            }
        }
    }

    fn span(&mut self, style: &str, children: &[Inline]) {
        let _ = write!(self.body, "<text:span text:style-name=\"{style}\">");
        self.inlines(children);
        self.body.push_str("</text:span>");
    }
}

fn styles() -> String {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(
        "<office:document-styles \
         xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
         xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" \
         xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" \
         xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" \
         xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" \
         office:version=\"1.2\">\n",
    );
    out.push_str(
        "<office:styles>\
         <style:style style:name=\"Standard\" style:family=\"paragraph\" style:class=\"text\"/>\
         <style:style style:name=\"Heading_1\" style:family=\"paragraph\">\
           <style:paragraph-properties fo:margin-top=\"0.6cm\" fo:margin-bottom=\"0.3cm\"/>\
           <style:text-properties fo:font-size=\"18pt\" fo:font-weight=\"bold\"/>\
         </style:style>\
         <style:style style:name=\"Heading_2\" style:family=\"paragraph\">\
           <style:paragraph-properties fo:margin-top=\"0.5cm\" fo:margin-bottom=\"0.2cm\"/>\
           <style:text-properties fo:font-size=\"14pt\" fo:font-weight=\"bold\"/>\
         </style:style>\
         <style:style style:name=\"Heading_3\" style:family=\"paragraph\">\
           <style:paragraph-properties fo:margin-top=\"0.4cm\" fo:margin-bottom=\"0.2cm\"/>\
           <style:text-properties fo:font-size=\"12pt\" fo:font-weight=\"bold\"/>\
         </style:style>\
         <style:style style:name=\"Heading_4\" style:family=\"paragraph\">\
           <style:paragraph-properties fo:margin-top=\"0.3cm\" fo:margin-bottom=\"0.2cm\"/>\
           <style:text-properties fo:font-size=\"11pt\" fo:font-weight=\"bold\"/>\
         </style:style>\
         <style:style style:name=\"Strong\" style:family=\"text\">\
           <style:text-properties fo:font-weight=\"bold\"/>\
         </style:style>\
         <style:style style:name=\"Emphasis\" style:family=\"text\">\
           <style:text-properties fo:font-style=\"italic\"/>\
         </style:style>\
         <style:style style:name=\"Underline\" style:family=\"text\">\
           <style:text-properties style:text-underline-style=\"solid\"/>\
         </style:style>\
         <style:style style:name=\"HorizontalLine\" style:family=\"paragraph\">\
           <style:paragraph-properties fo:border-bottom=\"0.5pt solid #999999\" fo:margin-bottom=\"0.3cm\"/>\
         </style:style>\
         <style:style style:name=\"Table1\" style:family=\"table\">\
           <style:table-properties style:width=\"16cm\" table:align=\"margins\"/>\
         </style:style>\
         <style:style style:name=\"Table1.Cell\" style:family=\"table-cell\">\
           <style:table-cell-properties fo:padding=\"0.1cm\" fo:border=\"0.5pt solid #cccccc\"/>\
         </style:style>\
         <style:style style:name=\"Table1.Header\" style:family=\"table-cell\">\
           <style:table-cell-properties fo:padding=\"0.1cm\" fo:border=\"0.5pt solid #cccccc\" fo:background-color=\"#eeeeee\"/>\
           <style:text-properties fo:font-weight=\"bold\"/>\
         </style:style>\
         <text:list-style style:name=\"L1\">\
           <text:list-level-style-bullet text:level=\"1\" text:bullet-char=\"•\">\
             <style:list-level-properties text:space-before=\"0.5cm\" text:min-label-width=\"0.5cm\"/>\
           </text:list-level-style-bullet>\
         </text:list-style>\
         <text:list-style style:name=\"L1Number\">\
           <text:list-level-style-number text:level=\"1\" style:num-format=\"1\">\
             <style:list-level-properties text:space-before=\"0.5cm\" text:min-label-width=\"0.5cm\"/>\
           </text:list-level-style-number>\
         </text:list-style>\
         </office:styles>\n",
    );
    out.push_str(
        "<office:automatic-styles>\
         <style:page-layout style:name=\"pm1\">\
           <style:page-layout-properties fo:page-width=\"21cm\" fo:page-height=\"29.7cm\" fo:margin=\"1.8cm\"/>\
         </style:page-layout>\
         </office:automatic-styles>\
         <office:master-styles>\
           <style:master-page style:name=\"Standard\" style:page-layout-name=\"pm1\"/>\
         </office:master-styles>\
         </office:document-styles>\n",
    );
    out
}

fn meta(document: &Document) -> String {
    let title = if document.title.trim().is_empty() {
        "Stemma Flow report"
    } else {
        document.title.trim()
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <office:document-meta \
         xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
         xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
         office:version=\"1.2\">\
         <office:meta><meta:generator>Stemma Flow</meta:generator>\
         <dc:title>{}</dc:title></office:meta></office:document-meta>\n",
        xml_escape(title)
    )
}

fn manifest(assets: &[Asset]) -> String {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(
        "<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" \
         manifest:version=\"1.2\">\
         <manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"application/vnd.oasis.opendocument.text\"/>\
         <manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/>\
         <manifest:file-entry manifest:full-path=\"styles.xml\" manifest:media-type=\"text/xml\"/>\
         <manifest:file-entry manifest:full-path=\"meta.xml\" manifest:media-type=\"text/xml\"/>",
    );
    for asset in assets {
        let _ = write!(
            out,
            "<manifest:file-entry manifest:full-path=\"{}\" manifest:media-type=\"{}\"/>",
            xml_escape(&asset.path),
            xml_escape(&asset.mime)
        );
    }
    out.push_str("</manifest:manifest>\n");
    out
}

fn inject_svg_css(raw: &str, css: &str) -> String {
    // The chart SVG relies on classes from the report stylesheet.
    let Some(open_end) = raw.find('>') else {
        return raw.to_string();
    };
    let mut out = String::with_capacity(raw.len() + css.len() + 64);
    out.push_str(&raw[..=open_end]);
    out.push_str("<style type=\"text/css\">");
    out.push_str(&xml_escape(css));
    out.push_str("</style>");
    out.push_str(&raw[open_end + 1..]);
    out
}

fn svg_size(raw: &str) -> (f64, f64) {
    let Some(view_box) = raw
        .split_once("viewBox=\"")
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(value, _)| value)
    else {
        return (16.0, 10.0);
    };
    let values: Vec<f64> = view_box
        .split_whitespace()
        .filter_map(|value| value.parse().ok())
        .collect();
    if values.len() != 4 || values[2] <= 0.0 || values[3] <= 0.0 {
        return (16.0, 10.0);
    }
    fit_image(values[2], values[3])
}

fn fit_image(width: f64, height: f64) -> (f64, f64) {
    if width <= 0.0 || height <= 0.0 {
        return (10.0, 7.5);
    }
    let mut target_width = 16.0;
    let mut target_height = target_width * height / width;
    if target_height > 20.0 {
        target_height = 20.0;
        target_width = target_height * width / height;
    }
    (target_width, target_height)
}

fn xml_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(character),
        }
    }
    out
}

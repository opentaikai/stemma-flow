//! RTF report writer.

use std::fmt::Write as _;

use super::{
    Block, Document, ImageData, Inline, TableCell, cell_text, image_bytes_for, image_dimensions,
};

pub(crate) fn render(document: &Document) -> String {
    let mut writer = Writer::default();
    writer.out.push_str(
        "{\\rtf1\\ansi\\ansicpg1252\\deff0{\\fonttbl{\\f0\\fswiss\\fcharset0 Calibri;}}\
         \\viewkind4\\uc1\\pard\\f0\\fs22 ",
    );
    writer.blocks(&document.blocks);
    writer.out.push('}');
    writer.out
}

#[derive(Default)]
struct Writer {
    out: String,
}

impl Writer {
    fn blocks(&mut self, blocks: &[Block]) {
        for block in blocks {
            self.block(block);
        }
    }

    fn block(&mut self, block: &Block) {
        match block {
            Block::Heading { level, content } => {
                self.out.push_str("\\par\\b");
                let size = match level {
                    1 => 32,
                    2 => 28,
                    _ => 24,
                };
                let _ = write!(self.out, "\\fs{size} ");
                self.inlines(content);
                self.out.push_str("\\b0\\fs22\\par ");
            }
            Block::Paragraph(content) => {
                self.out.push_str("\\par ");
                self.inlines(content);
                self.out.push_str("\\par ");
            }
            Block::List { ordered, items } => {
                self.out.push_str("\\par ");
                for (index, item) in items.iter().enumerate() {
                    self.out.push_str("\\pard\\fi-360\\li720 ");
                    if *ordered {
                        let _ = write!(self.out, "{}.\\tab ", index + 1);
                    } else {
                        self.out.push_str("\\bullet\\tab ");
                    }
                    let text = blocks_inline(item);
                    self.text(&text);
                    self.out.push_str("\\par ");
                }
                self.out.push_str("\\pard ");
            }
            Block::Table(rows) => self.table(rows),
            Block::Image(image) => {
                self.out.push_str("\\par ");
                self.image(image);
                self.out.push_str("\\par ");
            }
            Block::Svg { text, .. } => {
                self.out.push_str("\\par ");
                for line in text {
                    self.text(line);
                    self.out.push_str("\\par ");
                }
            }
            Block::Rule => {
                self.out.push_str("\\par\\brdrb\\brdrs\\brdrw10\\par ");
            }
        }
    }

    fn table(&mut self, rows: &[Vec<TableCell>]) {
        if rows.is_empty() {
            return;
        }
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns == 0 {
            return;
        }
        let mut widths = vec![1200i32; columns];
        for row in rows {
            for (index, cell) in row.iter().enumerate() {
                let length = cell_text(&cell.blocks).chars().count().max(4) as i32;
                widths[index] = widths[index].max((length * 120).min(3600));
            }
        }
        let mut positions = Vec::with_capacity(columns);
        let mut total = 0i32;
        for width in &widths {
            total += *width;
            positions.push(total);
        }
        self.out.push_str("\\par ");
        for row in rows {
            self.out.push_str(
                "\\trowd\\trgaph108\\trleft-108\\trbrdrt\\brdrs\\brdrw10\\trbrdrl\\brdrs\\brdrw10\\trbrdrb\\brdrs\\brdrw10\\trbrdrr\\brdrs\\brdrw10",
            );
            for position in &positions {
                let _ = write!(self.out, "\\cellx{position}");
            }
            for index in 0..columns {
                let cell = row.get(index);
                self.out.push_str("\\intbl ");
                if cell.is_some_and(|cell| cell.header) {
                    self.out.push_str("\\b ");
                }
                if let Some(cell) = cell {
                    self.text(&cell_text(&cell.blocks));
                }
                if cell.is_some_and(|cell| cell.header) {
                    self.out.push_str("\\b0 ");
                }
                self.out.push_str("\\cell ");
            }
            self.out.push_str("\\row ");
        }
        self.out.push_str("\\pard\\par ");
    }

    fn image(&mut self, image: &ImageData) {
        let (mime, bytes) = image_bytes_for(image, true);
        let (blip, extension_ok) = match mime.as_str() {
            "image/png" => ("\\pngblip", true),
            "image/jpeg" | "image/jpg" => ("\\jpegblip", true),
            _ => ("", false),
        };
        if !extension_ok {
            self.text(&format!("[Image: {}]", image.alt.trim()));
            return;
        }
        let (width, height) = image_dimensions(image).unwrap_or((120, 90));
        let width_goal = (width as i32 * 15).clamp(900, 6000);
        let height_goal = ((height as i32 * 15) * width_goal / (width as i32 * 15).max(1)).max(1);
        let _ = write!(
            self.out,
            "{{\\pict{blip}\\picw{width}\\pich{height}\\picwgoal{width_goal}\\pichgoal{height_goal} "
        );
        for byte in bytes {
            let _ = write!(self.out, "{byte:02x}");
        }
        self.out.push('}');
    }

    fn inlines(&mut self, inlines: &[Inline]) {
        for inline in inlines {
            match inline {
                Inline::Text(text) => self.text(text),
                Inline::Bold(children) => {
                    self.out.push_str("\\b ");
                    self.inlines(children);
                    self.out.push_str("\\b0 ");
                }
                Inline::Italic(children) => {
                    self.out.push_str("\\i ");
                    self.inlines(children);
                    self.out.push_str("\\i0 ");
                }
                Inline::Underline(children) => {
                    self.out.push_str("\\ul ");
                    self.inlines(children);
                    self.out.push_str("\\ul0 ");
                }
                Inline::Link { href, content } => {
                    self.inlines(content);
                    if !href.trim().is_empty() && !href.starts_with('#') {
                        self.text(&format!(" ({})", href.trim()));
                    }
                }
                Inline::LineBreak => self.out.push_str("\\line "),
                Inline::Image(image) => {
                    self.text(&format!("[Image: {}]", image.alt.trim()));
                }
            }
        }
    }

    fn text(&mut self, value: &str) {
        for character in value.chars() {
            match character {
                '\\' => self.out.push_str("\\\\"),
                '{' => self.out.push_str("\\{"),
                '}' => self.out.push_str("\\}"),
                '\n' => self.out.push_str("\\line "),
                '\t' => self.out.push_str("\\tab "),
                _ => {
                    let code = character as u32;
                    if code < 0x80 {
                        self.out.push(character);
                    } else if code <= 0xFFFF {
                        let signed = if code > 0x7FFF {
                            code as i32 - 0x10000
                        } else {
                            code as i32
                        };
                        let _ = write!(self.out, "\\u{signed}?");
                    } else {
                        let value = code - 0x10000;
                        let high = 0xD800 + (value >> 10);
                        let low = 0xDC00 + (value & 0x3FF);
                        let _ = write!(self.out, "\\u{high}?\\u{low}?");
                    }
                }
            }
        }
    }
}

fn blocks_inline(blocks: &[Block]) -> String {
    blocks
        .iter()
        .map(|block| match block {
            Block::Heading { content, .. } | Block::Paragraph(content) => {
                super::inline_text(content)
            }
            Block::List { items, .. } => items
                .iter()
                .map(|item| blocks_inline(item))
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
            Block::Image(image) => format!("[Image: {}]", image.alt.trim()),
            Block::Svg { text, .. } => text.join(" "),
            Block::Rule => String::new(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

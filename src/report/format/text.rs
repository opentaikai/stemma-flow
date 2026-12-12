//! Plain-text report writer.

use std::fmt::Write as _;

use super::{Block, Document, Inline, TableCell, cell_text};

pub(crate) fn render(document: &Document) -> String {
    let mut writer = Writer::default();
    writer.blocks(&document.blocks, 0);
    writer.finish()
}

#[derive(Default)]
struct Writer {
    out: String,
}

impl Writer {
    fn finish(mut self) -> String {
        while self.out.ends_with("\n\n") {
            self.out.pop();
        }
        if !self.out.ends_with('\n') && !self.out.is_empty() {
            self.out.push('\n');
        }
        self.out
    }

    fn blank_line(&mut self) {
        if !self.out.is_empty() && !self.out.ends_with("\n\n") {
            self.out.push('\n');
        }
    }

    fn line(&mut self, indent: usize, text: &str) {
        for _ in 0..indent {
            self.out.push(' ');
        }
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn blocks(&mut self, blocks: &[Block], indent: usize) {
        for block in blocks {
            self.block(block, indent);
        }
    }

    fn block(&mut self, block: &Block, indent: usize) {
        match block {
            Block::Heading { level, content } => {
                self.blank_line();
                let text = self.inlines(content);
                let text = text.trim();
                if text.is_empty() {
                    return;
                }
                match level {
                    1 => {
                        self.line(indent, text);
                        self.line(indent, &"=".repeat(text.chars().count()));
                    }
                    2 => {
                        self.line(indent, text);
                        self.line(indent, &"-".repeat(text.chars().count()));
                    }
                    _ => self.line(indent, &format!("### {text}")),
                }
            }
            Block::Paragraph(content) => {
                let text = self.inlines(content);
                let text = text.trim_end();
                if text.trim().is_empty() {
                    return;
                }
                self.blank_line();
                for line in text.lines() {
                    self.line(indent, line);
                }
            }
            Block::List { ordered, items } => {
                self.blank_line();
                for (index, item) in items.iter().enumerate() {
                    let prefix = if *ordered {
                        format!("{}. ", index + 1)
                    } else {
                        "- ".to_string()
                    };
                    let text = blocks_inline(item);
                    if !text.trim().is_empty() {
                        self.line(indent, &format!("{prefix}{}", text.trim()));
                    } else {
                        self.blocks(item, indent + 2);
                    }
                }
            }
            Block::Table(rows) => {
                self.blank_line();
                self.table(rows, indent);
            }
            Block::Image(image) => {
                self.blank_line();
                if image.alt.trim().is_empty() {
                    self.line(indent, "[Image]");
                } else {
                    self.line(indent, &format!("[Image: {}]", image.alt.trim()));
                }
            }
            Block::Svg { text, .. } => {
                self.blank_line();
                for line in text {
                    self.line(indent, line);
                }
            }
            Block::Rule => {
                self.blank_line();
                self.line(indent, "---");
            }
        }
    }

    fn table(&mut self, rows: &[Vec<TableCell>], indent: usize) {
        if rows.is_empty() {
            return;
        }
        let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
        if columns == 0 {
            return;
        }
        let mut cells: Vec<Vec<String>> = rows
            .iter()
            .map(|row| {
                (0..columns)
                    .map(|index| {
                        row.get(index)
                            .map(|cell| cell_text(&cell.blocks).replace('\n', " "))
                            .unwrap_or_default()
                    })
                    .collect()
            })
            .collect();
        let mut widths = vec![1usize; columns];
        for row in &cells {
            for (index, value) in row.iter().enumerate() {
                widths[index] = widths[index].max(value.chars().count());
            }
        }
        let header = rows
            .first()
            .is_some_and(|row| row.iter().any(|cell| cell.header));
        for (row_index, row) in cells.iter_mut().enumerate() {
            let line = row
                .iter()
                .enumerate()
                .map(|(index, value)| format!("{value:<width$}", width = widths[index]))
                .collect::<Vec<_>>()
                .join(" | ");
            self.line(indent, line.trim_end());
            if row_index == 0 && header {
                let separator = widths
                    .iter()
                    .map(|width| "-".repeat(*width))
                    .collect::<Vec<_>>()
                    .join("-+-");
                self.line(indent, &separator);
            }
        }
    }

    fn inlines(&self, inlines: &[Inline]) -> String {
        let mut out = String::new();
        for inline in inlines {
            match inline {
                Inline::Text(text) => out.push_str(text),
                Inline::Bold(children) | Inline::Italic(children) | Inline::Underline(children) => {
                    out.push_str(&self.inlines(children))
                }
                Inline::Link { href, content } => {
                    let text = self.inlines(content);
                    if href.trim().is_empty() || href.starts_with('#') {
                        out.push_str(&text);
                    } else {
                        let _ = write!(out, "{} ({})", text.trim(), href.trim());
                    }
                }
                Inline::LineBreak => out.push('\n'),
                Inline::Image(image) => {
                    if image.alt.trim().is_empty() {
                        out.push_str("[Image]");
                    } else {
                        let _ = write!(out, "[Image: {}]", image.alt.trim());
                    }
                }
            }
        }
        out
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

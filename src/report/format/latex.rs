//! LaTeX report writer.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use super::{Block, Document, ImageData, Inline, TableCell, cell_text, image_bytes_for};

pub(crate) fn render(path: &Path, document: &Document) -> Result<String, String> {
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .unwrap_or("report");
    let assets_name = format!("{stem}-assets");
    let assets_dir = path.with_file_name(&assets_name);
    let mut writer = Writer {
        out: String::new(),
        assets_name,
        assets_dir,
        image_index: 0,
        created_assets: false,
    };
    writer.out.push_str(
        "\\documentclass[11pt]{article}\n\
         \\usepackage[utf8]{inputenc}\n\
         \\usepackage[T1]{fontenc}\n\
         \\usepackage{textcomp}\n\
         \\usepackage[margin=18mm]{geometry}\n\
         \\usepackage{graphicx}\n\
         \\usepackage{tabularx}\n\
         \\usepackage{longtable}\n\
         \\usepackage{hyperref}\n\
         \\usepackage{enumitem}\n\
         \\setlist{nosep}\n\
         \\setlength{\\parindent}{0pt}\n\
         \\begin{document}\n",
    );
    writer.blocks(&document.blocks)?;
    writer.out.push_str("\\end{document}\n");
    Ok(writer.out)
}

struct Writer {
    out: String,
    assets_name: String,
    assets_dir: PathBuf,
    image_index: usize,
    created_assets: bool,
}

impl Writer {
    fn blocks(&mut self, blocks: &[Block]) -> Result<(), String> {
        for block in blocks {
            self.block(block)?;
        }
        Ok(())
    }

    fn block(&mut self, block: &Block) -> Result<(), String> {
        match block {
            Block::Heading { level, content } => {
                let command = match level {
                    1 => "section",
                    2 => "subsection",
                    3 => "subsubsection",
                    _ => "paragraph",
                };
                let _ = write!(self.out, "\\{command}*{{");
                self.inlines(content);
                self.out.push_str("}\n");
            }
            Block::Paragraph(content) => {
                self.inlines(content);
                self.out.push_str("\\par\n");
            }
            Block::List { ordered, items } => {
                let environment = if *ordered { "enumerate" } else { "itemize" };
                let _ = writeln!(self.out, "\\begin{{{environment}}}");
                for item in items {
                    self.out.push_str("\\item ");
                    self.blocks(item)?;
                    self.out.push('\n');
                }
                let _ = writeln!(self.out, "\\end{{{environment}}}");
            }
            Block::Table(rows) => self.table(rows)?,
            Block::Image(image) => {
                if let Some(path) = self.write_image(image)? {
                    self.out.push_str("\\begin{center}\n");
                    let _ = writeln!(
                        self.out,
                        "\\includegraphics[width=0.8\\linewidth]{{{path}}}"
                    );
                    if !image.alt.trim().is_empty() {
                        let _ = writeln!(self.out, "\\textit{{{}}}", escape(image.alt.trim()));
                    }
                    self.out.push_str("\\end{center}\n");
                } else {
                    let _ = writeln!(
                        self.out,
                        "\\textit{{[Image: {}]}}\\par",
                        escape(image.alt.trim())
                    );
                }
            }
            Block::Svg { text, .. } => {
                self.out.push_str("\\begin{verbatim}\n");
                for line in text {
                    self.out.push_str(line);
                    self.out.push('\n');
                }
                self.out.push_str("\\end{verbatim}\n");
            }
            Block::Rule => self.out.push_str("\\hrule\\medskip\n"),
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
        if columns > 6 {
            self.out.push_str("\\begingroup\\small\n");
        }
        let _ = writeln!(
            self.out,
            "\\begin{{tabularx}}{{\\linewidth}}{{@{{}}*{{{columns}}}{{X}}@{{}}}}"
        );
        for row in rows {
            for index in 0..columns {
                if index > 0 {
                    self.out.push_str(" & ");
                }
                let cell = row.get(index);
                let text = cell
                    .map(|cell| cell_text(&cell.blocks).replace('\n', " "))
                    .unwrap_or_default();
                if cell.is_some_and(|cell| cell.header) {
                    let _ = write!(self.out, "\\textbf{{{}}}", escape(text.trim()));
                } else {
                    self.out.push_str(&escape(text.trim()));
                }
            }
            self.out.push_str(" \\\\\n");
            if row.iter().any(|cell| cell.header) {
                self.out.push_str("\\hline\n");
            }
        }
        self.out.push_str("\\end{tabularx}\n");
        if columns > 6 {
            self.out.push_str("\\endgroup\n");
        }
        Ok(())
    }

    fn write_image(&mut self, image: &ImageData) -> Result<Option<String>, String> {
        let (mime, bytes) = image_bytes_for(image, true);
        let extension = match mime.as_str() {
            "image/png" => "png",
            "image/jpeg" | "image/jpg" => "jpg",
            _ => return Ok(None),
        };
        if !self.created_assets {
            fs::create_dir_all(&self.assets_dir).map_err(|error| error.to_string())?;
            self.created_assets = true;
        }
        self.image_index += 1;
        let file_name = format!("image-{}.{extension}", self.image_index);
        fs::write(self.assets_dir.join(&file_name), bytes).map_err(|error| error.to_string())?;
        Ok(Some(format!("{}/{file_name}", self.assets_name)))
    }

    fn inlines(&mut self, inlines: &[Inline]) {
        for inline in inlines {
            match inline {
                Inline::Text(text) => self.out.push_str(&escape(text)),
                Inline::Bold(children) => {
                    self.out.push_str("\\textbf{");
                    self.inlines(children);
                    self.out.push('}');
                }
                Inline::Italic(children) => {
                    self.out.push_str("\\textit{");
                    self.inlines(children);
                    self.out.push('}');
                }
                Inline::Underline(children) => {
                    self.out.push_str("\\underline{");
                    self.inlines(children);
                    self.out.push('}');
                }
                Inline::Link { href, content } => {
                    if href.trim().is_empty() || href.starts_with('#') {
                        self.inlines(content);
                    } else {
                        self.out.push_str("\\href{");
                        self.out.push_str(&escape(href.trim()));
                        self.out.push_str("}{");
                        self.inlines(content);
                        self.out.push('}');
                    }
                }
                Inline::LineBreak => self.out.push_str("\\\\"),
                Inline::Image(image) => {
                    let _ = write!(
                        self.out,
                        "\\textit{{[Image: {}]}}",
                        escape(image.alt.trim())
                    );
                }
            }
        }
    }
}

fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '\\' => out.push_str("\\textbackslash{}"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '$' => out.push_str("\\$"),
            '&' => out.push_str("\\&"),
            '#' => out.push_str("\\#"),
            '_' => out.push_str("\\_"),
            '%' => out.push_str("\\%"),
            '~' => out.push_str("\\textasciitilde{}"),
            '^' => out.push_str("\\textasciicircum{}"),
            '\u{2013}' => out.push_str("--"),
            '\u{2014}' => out.push_str("---"),
            '\u{2026}' => out.push_str("\\ldots{}"),
            '\u{00b7}' => out.push_str("\\textperiodcentered{}"),
            '\u{00a0}' => out.push('~'),
            '\u{2018}' | '\u{2019}' => out.push('\''),
            '\u{201c}' | '\u{201d}' => out.push_str("''"),
            '\u{2192}' => out.push_str("$\\rightarrow$"),
            '\n' => out.push_str("\\\\"),
            _ => out.push(character),
        }
    }
    out
}

//! Tolerant HTML tree parser and block extractor for generated reports.

use base64::Engine as _;

use super::{Block, Document, ImageData, Inline, TableCell};

#[derive(Debug, Default)]
struct Node {
    tag: String,
    attrs: Vec<(String, String)>,
    children: Vec<Node>,
    text: Option<String>,
    raw_svg: Option<String>,
}

impl Node {
    fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    fn is(&self, tag: &str) -> bool {
        self.tag == tag
    }
}

/// Parses a complete report document.
pub(crate) fn parse(html: &str) -> Document {
    let mut parser = Parser::new(html);
    let root = parser.parse();
    let title = find_title(&root).unwrap_or_default();
    let mut blocks = Vec::new();
    convert_children(&root.children, &mut blocks);
    Document {
        title,
        blocks,
        css: parser.css,
    }
}

struct Parser<'a> {
    html: &'a str,
    pos: usize,
    stack: Vec<Node>,
    css: String,
}

impl<'a> Parser<'a> {
    fn new(html: &'a str) -> Self {
        Self {
            html,
            pos: 0,
            stack: vec![Node {
                tag: "#root".to_string(),
                ..Node::default()
            }],
            css: String::new(),
        }
    }

    fn parse(&mut self) -> Node {
        while self.pos < self.html.len() {
            let Some(relative) = self.html[self.pos..].find('<') else {
                self.push_text(&self.html[self.pos..]);
                self.pos = self.html.len();
                break;
            };
            let open = self.pos + relative;
            if open > self.pos {
                self.push_text(&self.html[self.pos..open]);
            }
            let rest = &self.html[open..];
            if rest.starts_with("<!--") {
                if let Some(end) = rest.find("-->") {
                    self.pos = open + end + 3;
                } else {
                    self.pos = self.html.len();
                }
                continue;
            }
            if rest.starts_with("<!") || rest.starts_with("<?") {
                if let Some(end) = rest.find('>') {
                    self.pos = open + end + 1;
                } else {
                    self.pos = self.html.len();
                }
                continue;
            }
            let Some(end) = rest.find('>') else {
                self.push_text(rest);
                self.pos = self.html.len();
                break;
            };
            let content = &rest[1..end];
            if let Some(name) = content.trim().strip_prefix('/') {
                self.close_tag(name.trim());
                self.pos = open + end + 1;
                continue;
            }
            let (tag, attrs, self_closing) = parse_tag(content);
            if tag.is_empty() {
                self.pos = open + end + 1;
                continue;
            }
            if tag == "style" {
                if let Some(close) = rest.to_ascii_lowercase().find("</style>") {
                    let inner = &rest[end + 1..close];
                    if !self.css.is_empty() {
                        self.css.push('\n');
                    }
                    self.css.push_str(inner);
                    self.pos = open + close + "</style>".len();
                } else {
                    self.pos = self.html.len();
                }
                continue;
            }
            if tag == "script" {
                if let Some(close) = rest.to_ascii_lowercase().find("</script>") {
                    self.pos = open + close + "</script>".len();
                } else {
                    self.pos = self.html.len();
                }
                continue;
            }
            if tag == "svg" {
                if let Some(close) = find_svg_end(self.html, open) {
                    let raw = &self.html[open..close];
                    let mut node = Node {
                        tag: "svg".to_string(),
                        raw_svg: Some(raw.to_string()),
                        ..Node::default()
                    };
                    for line in svg_text_lines(raw) {
                        node.children.push(Node {
                            tag: "#text".to_string(),
                            text: Some(line),
                            ..Node::default()
                        });
                    }
                    self.append(node);
                    self.pos = close;
                } else {
                    self.pos = self.html.len();
                }
                continue;
            }
            let node = Node {
                tag,
                attrs,
                ..Node::default()
            };
            if self_closing || is_void(&node.tag) {
                self.append(node);
            } else {
                self.stack.push(node);
            }
            self.pos = open + end + 1;
        }
        while self.stack.len() > 1 {
            if let Some(node) = self.stack.pop()
                && let Some(parent) = self.stack.last_mut()
            {
                parent.children.push(node);
            }
        }
        self.stack.pop().unwrap_or_default()
    }

    fn push_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let decoded = decode_entities(text);
        self.append(Node {
            tag: "#text".to_string(),
            text: Some(decoded),
            ..Node::default()
        });
    }

    fn append(&mut self, node: Node) {
        if let Some(parent) = self.stack.last_mut() {
            parent.children.push(node);
        }
    }

    fn close_tag(&mut self, tag: &str) {
        let Some(index) = self.stack.iter().rposition(|node| node.tag == tag) else {
            return;
        };
        if index == 0 {
            return;
        }
        while self.stack.len() > index + 1 {
            if let Some(node) = self.stack.pop()
                && let Some(parent) = self.stack.last_mut()
            {
                parent.children.push(node);
            }
        }
        if let Some(node) = self.stack.pop()
            && let Some(parent) = self.stack.last_mut()
        {
            parent.children.push(node);
        }
    }
}

fn parse_tag(content: &str) -> (String, Vec<(String, String)>, bool) {
    let mut value = content.trim();
    let self_closing = value.ends_with('/');
    if self_closing {
        value = value.trim_end_matches('/').trim_end();
    }
    let mut parts = value.splitn(2, char::is_whitespace);
    let tag = parts.next().unwrap_or("").trim().to_ascii_lowercase();
    let rest = parts.next().unwrap_or("");
    (tag, parse_attrs(rest), self_closing)
}

fn parse_attrs(rest: &str) -> Vec<(String, String)> {
    let bytes = rest.as_bytes();
    let mut attrs = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let name_start = index;
        while index < bytes.len() && !bytes[index].is_ascii_whitespace() && bytes[index] != b'=' {
            index += 1;
        }
        if name_start == index {
            break;
        }
        let name = rest[name_start..index].to_ascii_lowercase();
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if bytes.get(index) != Some(&b'=') {
            attrs.push((name, String::new()));
            continue;
        }
        index += 1;
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        let Some(quote) = bytes.get(index).copied() else {
            break;
        };
        if quote == b'"' || quote == b'\'' {
            index += 1;
            let value_start = index;
            while index < bytes.len() && bytes[index] != quote {
                index += 1;
            }
            let value = &rest[value_start..index];
            if index < bytes.len() {
                index += 1;
            }
            attrs.push((name, decode_entities(value)));
        } else {
            let value_start = index;
            while index < bytes.len() && !bytes[index].is_ascii_whitespace() {
                index += 1;
            }
            attrs.push((name, decode_entities(&rest[value_start..index])));
        }
    }
    attrs
}

fn is_void(tag: &str) -> bool {
    matches!(
        tag,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

fn find_svg_end(html: &str, start: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut pos = start;
    while let Some(relative) = html[pos..].find('<') {
        let at = pos + relative;
        let rest = &html[at..];
        if rest.starts_with("<svg") {
            depth += 1;
            pos = at + 4;
        } else if rest.starts_with("</svg") {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return rest.find('>').map(|end| at + end + 1);
            }
            pos = at + 5;
        } else {
            pos = at + 1;
        }
    }
    None
}

fn svg_text_lines(raw: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let mut pos = 0;
    while let Some(relative) = raw[pos..].find("<text") {
        let start = pos + relative;
        let Some(open_end) = raw[start..].find('>') else {
            break;
        };
        let content_start = start + open_end + 1;
        let Some(close) = raw[content_start..].find("</text>") else {
            break;
        };
        let inner = &raw[content_start..content_start + close];
        let text = decode_entities(&strip_tags(inner)).trim().to_string();
        if !text.is_empty() {
            lines.push(text);
        }
        pos = content_start + close + "</text>".len();
    }
    lines
}

fn strip_tags(value: &str) -> String {
    let mut out = String::new();
    let mut pos = 0;
    while let Some(relative) = value[pos..].find('<') {
        out.push_str(&value[pos..pos + relative]);
        let Some(end) = value[pos + relative..].find('>') else {
            break;
        };
        pos = pos + relative + end + 1;
    }
    out.push_str(&value[pos..]);
    out
}

fn decode_entities(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(index) = rest.find('&') {
        out.push_str(&rest[..index]);
        let after = &rest[index..];
        let Some(end) = after.find(';') else {
            out.push_str(after);
            return out;
        };
        let entity = &after[1..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some('\u{00a0}'),
            _ => {
                if let Some(hex) = entity
                    .strip_prefix("#x")
                    .or_else(|| entity.strip_prefix("#X"))
                {
                    u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
                } else if let Some(decimal) = entity.strip_prefix('#') {
                    decimal.parse().ok().and_then(char::from_u32)
                } else {
                    None
                }
            }
        };
        match decoded {
            Some(character) => out.push(character),
            None => out.push_str(&after[..=end]),
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

fn find_title(node: &Node) -> Option<String> {
    if node.is("title") {
        return Some(node_text(node));
    }
    node.children.iter().find_map(find_title)
}

fn node_text(node: &Node) -> String {
    if let Some(text) = &node.text {
        return text.clone();
    }
    node.children.iter().map(node_text).collect()
}

fn convert_children(nodes: &[Node], out: &mut Vec<Block>) {
    let mut inline = Vec::new();
    for node in nodes {
        if is_inline(node) {
            inline.push(node);
        } else {
            flush_inline(&mut inline, out);
            convert_block(node, out);
        }
    }
    flush_inline(&mut inline, out);
}

fn flush_inline(nodes: &mut Vec<&Node>, out: &mut Vec<Block>) {
    if nodes.is_empty() {
        return;
    }
    let content = inlines_from_refs(nodes);
    nodes.clear();
    let text = super::inline_text(&content);
    if text.trim().is_empty()
        && !content
            .iter()
            .any(|inline| matches!(inline, Inline::Image(_)))
    {
        return;
    }
    out.push(Block::Paragraph(content));
}

fn has_class(node: &Node, class: &str) -> bool {
    node.attr("class")
        .is_some_and(|value| value.split_whitespace().any(|item| item == class))
}

fn is_inline(node: &Node) -> bool {
    matches!(
        node.tag.as_str(),
        "#text"
            | "span"
            | "a"
            | "strong"
            | "b"
            | "em"
            | "i"
            | "u"
            | "br"
            | "small"
            | "code"
            | "sub"
            | "sup"
            | "mark"
            | "del"
            | "ins"
    )
}

fn convert_block(node: &Node, out: &mut Vec<Block>) {
    if has_class(node, "toolbar") {
        return;
    }
    match node.tag.as_str() {
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            let level = node.tag[1..].parse::<u8>().unwrap_or(1);
            out.push(Block::Heading {
                level,
                content: inlines_from_nodes(&node.children),
            });
        }
        "p" => {
            let content = inlines_from_nodes(&node.children);
            if content.len() == 1
                && let Inline::Image(image) = &content[0]
            {
                out.push(Block::Image(image.clone()));
            } else {
                out.push(Block::Paragraph(content));
            }
        }
        "table" => convert_table(node, out),
        "ul" => convert_list(node, false, out),
        "ol" => convert_list(node, true, out),
        "dl" => convert_definition_list(node, out),
        "img" => {
            if let Some(image) = image_from_node(node) {
                out.push(Block::Image(image));
            }
        }
        "svg" => out.push(Block::Svg {
            raw: node.raw_svg.clone().unwrap_or_default(),
            text: node
                .children
                .iter()
                .filter_map(|child| child.text.clone())
                .map(|line| line.trim().to_string())
                .filter(|line| !line.is_empty())
                .collect(),
        }),
        "hr" => out.push(Block::Rule),
        "br" => out.push(Block::Paragraph(vec![Inline::LineBreak])),
        "style" | "script" | "head" | "title" | "meta" | "button" => {}
        _ => {
            let mut blocks = Vec::new();
            convert_children(&node.children, &mut blocks);
            if blocks.is_empty() {
                let content = inlines_from_nodes(&node.children);
                if !super::inline_text(&content).trim().is_empty() {
                    out.push(Block::Paragraph(content));
                }
            } else {
                out.extend(blocks);
            }
        }
    }
}

fn inlines_from_nodes(nodes: &[Node]) -> Vec<Inline> {
    let refs: Vec<&Node> = nodes.iter().collect();
    inlines_from_refs(&refs)
}

fn inlines_from_refs(nodes: &[&Node]) -> Vec<Inline> {
    let mut out = Vec::new();
    for node in nodes {
        let node = *node;
        match node.tag.as_str() {
            "#text" => {
                if let Some(text) = &node.text {
                    out.push(Inline::Text(text.clone()));
                }
            }
            "br" => out.push(Inline::LineBreak),
            "strong" | "b" => out.push(Inline::Bold(inlines_from_nodes(&node.children))),
            "em" | "i" => out.push(Inline::Italic(inlines_from_nodes(&node.children))),
            "u" => out.push(Inline::Underline(inlines_from_nodes(&node.children))),
            "a" => out.push(Inline::Link {
                href: node.attr("href").unwrap_or("").to_string(),
                content: inlines_from_nodes(&node.children),
            }),
            "img" => {
                if let Some(image) = image_from_node(node) {
                    out.push(Inline::Image(image));
                } else if let Some(alt) = node.attr("alt") {
                    out.push(Inline::Text(format!("[Image: {alt}]")));
                }
            }
            "svg" => {
                out.push(Inline::Text(
                    node_text(node).lines().collect::<Vec<_>>().join(" "),
                ));
            }
            _ => out.extend(inlines_from_nodes(&node.children)),
        }
    }
    out
}

fn image_from_node(node: &Node) -> Option<ImageData> {
    let src = node.attr("src")?.trim();
    let alt = node.attr("alt").unwrap_or("").to_string();
    let data = src.strip_prefix("data:")?;
    let (header, payload) = data.split_once(',')?;
    let mime = header.split(';').next().unwrap_or("image/png").to_string();
    let bytes = if header.contains(";base64") {
        base64::engine::general_purpose::STANDARD
            .decode(payload)
            .ok()?
    } else {
        payload.as_bytes().to_vec()
    };
    if bytes.is_empty() {
        return None;
    }
    Some(ImageData { mime, bytes, alt })
}

fn convert_table(node: &Node, out: &mut Vec<Block>) {
    let mut rows = Vec::new();
    collect_rows(node, &mut rows);
    let mut table = Vec::new();
    for row in rows {
        let mut cells = Vec::new();
        for cell in row
            .children
            .iter()
            .filter(|child| child.is("th") || child.is("td"))
        {
            let mut blocks = Vec::new();
            convert_children(&cell.children, &mut blocks);
            let colspan = cell
                .attr("colspan")
                .and_then(|value| value.parse().ok())
                .unwrap_or(1)
                .max(1);
            cells.push(TableCell {
                blocks,
                header: cell.is("th"),
                colspan,
            });
        }
        if !cells.is_empty() {
            table.push(cells);
        }
    }
    if !table.is_empty() {
        out.push(Block::Table(table));
    }
}

fn collect_rows<'a>(node: &'a Node, rows: &mut Vec<&'a Node>) {
    if node.is("tr") {
        rows.push(node);
        return;
    }
    for child in &node.children {
        collect_rows(child, rows);
    }
}

fn convert_list(node: &Node, ordered: bool, out: &mut Vec<Block>) {
    let items: Vec<Vec<Block>> = node
        .children
        .iter()
        .filter(|child| child.is("li"))
        .map(|child| {
            let mut blocks = Vec::new();
            convert_children(&child.children, &mut blocks);
            blocks
        })
        .collect();
    if !items.is_empty() {
        out.push(Block::List { ordered, items });
    }
}

fn convert_definition_list(node: &Node, out: &mut Vec<Block>) {
    let mut rows = Vec::new();
    let mut term = Vec::new();
    for child in &node.children {
        match child.tag.as_str() {
            "dt" => {
                if !term.is_empty() {
                    rows.push(vec![
                        TableCell {
                            blocks: vec![Block::Paragraph(term.clone())],
                            header: true,
                            colspan: 1,
                        },
                        TableCell {
                            blocks: vec![Block::Paragraph(Vec::new())],
                            header: false,
                            colspan: 1,
                        },
                    ]);
                    term.clear();
                }
                term = inlines_from_nodes(&child.children);
            }
            "dd" => {
                rows.push(vec![
                    TableCell {
                        blocks: vec![Block::Paragraph(term.clone())],
                        header: true,
                        colspan: 1,
                    },
                    TableCell {
                        blocks: vec![Block::Paragraph(inlines_from_nodes(&child.children))],
                        header: false,
                        colspan: 1,
                    },
                ]);
                term.clear();
            }
            _ => {}
        }
    }
    if !term.is_empty() {
        rows.push(vec![
            TableCell {
                blocks: vec![Block::Paragraph(term)],
                header: true,
                colspan: 1,
            },
            TableCell {
                blocks: vec![Block::Paragraph(Vec::new())],
                header: false,
                colspan: 1,
            },
        ]);
    }
    if !rows.is_empty() {
        out.push(Block::Table(rows));
    }
}

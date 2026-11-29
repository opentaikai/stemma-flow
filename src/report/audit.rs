//! Change-history report: printable HTML and spreadsheet CSV.

use crate::i18n::tr;
use crate::model::audit::{AuditFilter, AuditLogRow, category_label_key};
use crate::report::html::{document_open, escape_html};

/// Everything needed to render the change-history report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditReport {
    pub tree_name: String,
    pub generated_at: String,
    pub filter: AuditFilter,
    pub rows: Vec<AuditLogRow>,
}

/// Default file name for an export.
pub fn file_name(tree_name: &str, timestamp: &str) -> String {
    format!("audit-log-{}-{timestamp}", sanitize_file_stem(tree_name))
}

/// Renders a standalone HTML document.
pub fn render_html(report: &AuditReport) -> String {
    let mut html = document_open();
    html.push_str(
        "<style>
         body{font-family:sans-serif;margin:24px;color:#222}
         h1{font-size:22px;margin-bottom:4px}
         .muted{color:#666;font-size:12px}
         table{border-collapse:collapse;width:100%;margin-top:16px;font-size:12px}
         th,td{border:1px solid #ccc;padding:5px 7px;text-align:left;vertical-align:top}
         th{background:#f1f3f5}
         tr:nth-child(even) td{background:#fafafa}
         </style></head><body>",
    );
    html.push_str("<h1>");
    html.push_str(&escape_html(tr("audit.report.title")));
    html.push_str("</h1><p class=\"muted\">");
    html.push_str(&escape_html(&report.tree_name));
    html.push_str(" · ");
    html.push_str(&escape_html(&report.generated_at));
    html.push_str("</p><p class=\"muted\">");
    html.push_str(&escape_html(&filter_text(&report.filter)));
    html.push_str("</p><table><thead><tr>");
    for key in [
        "audit.report.column_date",
        "audit.report.column_author",
        "audit.report.column_record",
        "audit.report.column_action",
        "audit.report.column_changes",
        "audit.report.column_explanation",
    ] {
        html.push_str("<th>");
        html.push_str(&escape_html(tr(key)));
        html.push_str("</th>");
    }
    html.push_str("</tr></thead><tbody>");
    if report.rows.is_empty() {
        html.push_str("<tr><td colspan=\"6\">");
        html.push_str(&escape_html(tr("audit.report.empty")));
        html.push_str("</td></tr>");
    }
    for row in &report.rows {
        html.push_str("<tr><td>");
        html.push_str(&escape_html(&row.created_at));
        html.push_str("</td><td>");
        html.push_str(&escape_html(&row.user_id));
        html.push_str("</td><td>");
        html.push_str(&escape_html(&record_text(row)));
        html.push_str("</td><td>");
        html.push_str(&escape_html(&action_text(row)));
        html.push_str("</td><td>");
        html.push_str(&escape_html(&change_text(row)));
        html.push_str("</td><td>");
        html.push_str(&escape_html(&explanation_text(row)));
        html.push_str("</td></tr>");
    }
    html.push_str("</tbody></table></body></html>");
    html
}

/// Writes the filtered rows as UTF-8 CSV.
pub fn write_csv(path: &std::path::Path, report: &AuditReport) -> Result<usize, String> {
    let mut out = String::new();
    out.push_str(
        "\"Date and time (UTC)\",\"Author\",\"Entity type\",\"Record\",\"Action\",\
         \"Changed fields\",\"Category\",\"Explanation\"\n",
    );
    for row in &report.rows {
        let category = category_label_key(&row.category)
            .map(tr)
            .unwrap_or(row.category.as_str());
        out.push_str(&csv_cell(&row.created_at));
        out.push(',');
        out.push_str(&csv_cell(&row.user_id));
        out.push(',');
        out.push_str(&csv_cell(&row.entity_type));
        out.push(',');
        out.push_str(&csv_cell(&record_text(row)));
        out.push(',');
        out.push_str(&csv_cell(&action_text(row)));
        out.push(',');
        out.push_str(&csv_cell(&change_text(row)));
        out.push(',');
        out.push_str(&csv_cell(category));
        out.push(',');
        out.push_str(&csv_cell(&row.explanation));
        out.push('\n');
    }
    std::fs::write(path, out.as_bytes()).map_err(|error| error.to_string())?;
    Ok(out.len())
}

/// Human-readable filter description used by both exports.
pub fn filter_text(filter: &AuditFilter) -> String {
    let mut parts = Vec::new();
    match (filter.from, filter.to) {
        (Some(from), Some(to)) => {
            parts.push(format!("{} {} – {}", tr("audit.report.from"), from, to))
        }
        (Some(from), None) => parts.push(format!("{} {from}", tr("audit.report.from"))),
        (None, Some(to)) => parts.push(format!("{} {to}", tr("audit.report.to"))),
        (None, None) => {}
    }
    if !filter.record.trim().is_empty() {
        parts.push(format!(
            "{} {}",
            tr("audit.report.record"),
            filter.record.trim()
        ));
    }
    if let Some(category) = filter.category.as_deref().filter(|value| !value.is_empty()) {
        let label = category_label_key(category).map(tr).unwrap_or(category);
        parts.push(format!("{} {label}", tr("audit.report.category")));
    }
    if filter.include_drafts {
        parts.push(tr("audit.report.include_drafts").to_string());
    }
    if parts.is_empty() {
        tr("audit.report.all_entries").to_string()
    } else {
        parts.join(" · ")
    }
}

fn record_text(row: &AuditLogRow) -> String {
    let label = row.entity_label.trim();
    if label.is_empty() {
        row.entity_id.clone()
    } else {
        label.to_string()
    }
}

fn action_text(row: &AuditLogRow) -> String {
    row.action_label_key()
        .map(tr)
        .unwrap_or(row.action.as_str())
        .to_string()
}

fn change_text(row: &AuditLogRow) -> String {
    let fields = row.changed_fields();
    if fields.is_empty() {
        tr("audit.report.no_field_changes").to_string()
    } else {
        fields.join(", ")
    }
}

fn explanation_text(row: &AuditLogRow) -> String {
    let category = category_label_key(&row.category).map(tr).unwrap_or("");
    match (category.is_empty(), row.explanation.trim().is_empty()) {
        (false, false) => format!("{category}: {}", row.explanation.trim()),
        (false, true) => category.to_string(),
        (true, false) => row.explanation.trim().to_string(),
        (true, true) => String::new(),
    }
}

fn csv_cell(value: &str) -> String {
    let guarded = if value.starts_with(['=', '+', '-', '@']) {
        format!("'{value}")
    } else {
        value.to_string()
    };
    format!("\"{}\"", guarded.replace('"', "\"\""))
}

fn sanitize_file_stem(value: &str) -> String {
    let mut result = String::with_capacity(value.len());
    for character in value.chars() {
        if character.is_ascii_alphanumeric() || matches!(character, '-' | '_') {
            result.push(character);
        } else {
            result.push('-');
        }
    }
    let result = result.trim_matches('-').to_string();
    if result.is_empty() {
        "audit-log".to_string()
    } else {
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::audit::AuditFilter;

    fn row() -> AuditLogRow {
        AuditLogRow {
            id: "a".into(),
            tree_id: "t".into(),
            user_id: "Ada".into(),
            entity_type: "person".into(),
            entity_id: "p1".into(),
            entity_label: "Ada <King>".into(),
            action: "updated".into(),
            category: "typos".into(),
            diff_payload: r#"{"fields":{"given_name":"Augusta"}}"#.into(),
            explanation: "=HYPERLINK(\"x\")".into(),
            created_at: "2026-01-02 03:04:05".into(),
        }
    }

    #[test]
    fn html_escapes_names_and_renders_explanations() {
        let report = AuditReport {
            tree_name: "Family".into(),
            generated_at: "now".into(),
            filter: AuditFilter::default(),
            rows: vec![row()],
        };
        let html = render_html(&report);
        assert!(html.contains("Ada &lt;King&gt;"));
        assert!(html.contains("given_name"));
        assert!(html.contains("Fixing typos"));
    }

    #[test]
    fn csv_quotes_and_guards_formulas() {
        let report = AuditReport {
            tree_name: "Family".into(),
            generated_at: "now".into(),
            filter: AuditFilter::default(),
            rows: vec![row()],
        };
        let path = std::env::temp_dir().join(format!("audit-test-{}.csv", uuid::Uuid::new_v4()));
        write_csv(&path, &report).expect("csv writes");
        let csv = std::fs::read_to_string(&path).expect("read");
        assert!(csv.contains("\"'=HYPERLINK(\"\"x\"\")\""));
        let _ = std::fs::remove_file(path);
    }
}

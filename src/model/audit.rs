//! Value types and helpers for the optional save-audit trail.

use chrono::NaiveDate;
use serde_json::{Map, Value, json};

use crate::db::people::PersonDetails;

/// Stable category keys offered as quick selections in the save panel.
pub const AUDIT_CATEGORIES: [(&str, &str); 8] = [
    ("adding_sources", "audit.category.adding_sources"),
    ("bio_improvement", "audit.category.bio_improvement"),
    ("new_source_changes", "audit.category.new_source_changes"),
    ("categorization", "audit.category.categorization"),
    ("typos", "audit.category.typos"),
    ("formatting", "audit.category.formatting"),
    ("minor_corrections", "audit.category.minor_corrections"),
    ("research_notes", "audit.category.research_notes"),
];

/// Localized label key for a stored category key.
pub fn category_label_key(category: &str) -> Option<&'static str> {
    AUDIT_CATEGORIES
        .iter()
        .find(|(key, _)| *key == category)
        .map(|(_, label)| *label)
}

/// Trimmed author name with the local fallback.
pub fn author(user_id: &str) -> String {
    let user_id = user_id.trim();
    if user_id.is_empty() {
        "Local User".to_string()
    } else {
        user_id.to_string()
    }
}

/// Export format chosen in the change-history dialog.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum AuditExportFormat {
    #[default]
    Html,
    Pdf,
    Csv,
}

impl AuditExportFormat {
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Html => "audit.report.format_html",
            Self::Pdf => "audit.report.format_pdf",
            Self::Csv => "audit.report.format_csv",
        }
    }
}

/// The kind of change recorded in the audit trail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditAction {
    Created,
    Updated,
    Deleted,
    Draft,
}

impl AuditAction {
    pub fn key(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Updated => "updated",
            Self::Deleted => "deleted",
            Self::Draft => "draft",
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Created => "audit.action.created",
            Self::Updated => "audit.action.updated",
            Self::Deleted => "audit.action.deleted",
            Self::Draft => "audit.action.draft",
        }
    }

    pub fn from_key(value: &str) -> Option<Self> {
        match value {
            "created" => Some(Self::Created),
            "updated" => Some(Self::Updated),
            "deleted" => Some(Self::Deleted),
            "draft" => Some(Self::Draft),
            _ => None,
        }
    }
}

/// A change ready to be written to `audit_logs`.
#[derive(Debug, Clone, PartialEq)]
pub struct AuditEntry {
    pub user_id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub entity_label: String,
    pub action: AuditAction,
    pub category: Option<String>,
    pub explanation: String,
    pub diff: Value,
}

/// Explanation captured by the save panel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuditInput {
    pub user_id: String,
    pub explanation: String,
    pub category: Option<String>,
}

impl AuditInput {
    /// Full Save requires either free text or a preset category.
    pub fn can_commit(&self) -> bool {
        !self.explanation.trim().is_empty() || self.category.is_some()
    }
}

/// Filters shared by the report dialog and the export job.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuditFilter {
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub record: String,
    pub category: Option<String>,
    pub include_drafts: bool,
}

/// One row returned from `audit_logs`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditLogRow {
    pub id: String,
    pub tree_id: String,
    pub user_id: String,
    pub entity_type: String,
    pub entity_id: String,
    pub entity_label: String,
    pub action: String,
    pub category: String,
    pub diff_payload: String,
    pub explanation: String,
    pub created_at: String,
}

impl AuditLogRow {
    /// Field names listed in `diff_payload.fields`, for the report.
    pub fn changed_fields(&self) -> Vec<String> {
        let Ok(diff) = serde_json::from_str::<Value>(&self.diff_payload) else {
            return Vec::new();
        };
        diff.get("fields")
            .and_then(Value::as_object)
            .map(|fields| fields.keys().cloned().collect())
            .unwrap_or_default()
    }

    pub fn action_label_key(&self) -> Option<&'static str> {
        AuditAction::from_key(&self.action).map(AuditAction::label_key)
    }
}

/// Field-level diff for a person profile update.
pub fn person_diff(old: &PersonDetails, new: &PersonDetails) -> Value {
    let mut fields = Map::new();
    push_text(&mut fields, "given_name", &old.given_name, &new.given_name);
    push_text(
        &mut fields,
        "middle_name",
        &old.middle_name,
        &new.middle_name,
    );
    push_text(&mut fields, "surname", &old.surname, &new.surname);
    push_text(&mut fields, "nickname", &old.nickname, &new.nickname);
    push_text(
        &mut fields,
        "name_prefix",
        &old.name_prefix,
        &new.name_prefix,
    );
    push_text(
        &mut fields,
        "name_suffix",
        &old.name_suffix,
        &new.name_suffix,
    );
    push_text(&mut fields, "gender", &old.gender, &new.gender);
    push_option(
        &mut fields,
        "birth_date",
        old.birth_date.as_deref(),
        new.birth_date.as_deref(),
    );
    push_option(
        &mut fields,
        "birth_place",
        old.birth_place.as_deref(),
        new.birth_place.as_deref(),
    );
    push_option(
        &mut fields,
        "death_date",
        old.death_date.as_deref(),
        new.death_date.as_deref(),
    );
    push_option(
        &mut fields,
        "death_place",
        old.death_place.as_deref(),
        new.death_place.as_deref(),
    );
    json!({ "fields": fields })
}

fn push_text(fields: &mut Map<String, Value>, key: &str, old: &str, new: &str) {
    if old != new {
        fields.insert(key.to_string(), json!({ "from": old, "to": new }));
    }
}

fn push_option(fields: &mut Map<String, Value>, key: &str, old: Option<&str>, new: Option<&str>) {
    if old != new {
        fields.insert(key.to_string(), json!({ "from": old, "to": new }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn details(name: &str, birth: Option<&str>) -> PersonDetails {
        let mut details = PersonDetails::new(name, "", "King", "", "F", None, None);
        details.birth_date = birth.map(str::to_string);
        details
    }

    #[test]
    fn person_diff_lists_only_changed_fields() {
        let old = details("Ada", Some("1815"));
        let new = details("Augusta", Some("1816"));
        let diff = person_diff(&old, &new);
        let fields = diff["fields"].as_object().expect("fields");
        assert!(fields.contains_key("given_name"));
        assert!(fields.contains_key("birth_date"));
        assert!(!fields.contains_key("surname"));
    }

    #[test]
    fn changed_fields_reads_the_payload() {
        let row = AuditLogRow {
            id: "a".into(),
            tree_id: "t".into(),
            user_id: "u".into(),
            entity_type: "person".into(),
            entity_id: "p".into(),
            entity_label: "Ada King".into(),
            action: "updated".into(),
            category: "typos".into(),
            diff_payload: r#"{"fields":{"given_name":{"from":"Ada","to":"Augusta"}}}"#.into(),
            explanation: "typo".into(),
            created_at: "2026-01-01 00:00:00".into(),
        };
        assert_eq!(row.changed_fields(), vec!["given_name"]);
        assert_eq!(row.action_label_key(), Some("audit.action.updated"));
    }

    #[test]
    fn audit_input_requires_text_or_category() {
        let mut input = AuditInput::default();
        assert!(!input.can_commit());
        input.category = Some("typos".into());
        assert!(input.can_commit());
        input.category = None;
        input.explanation = "  fixed  ".into();
        assert!(input.can_commit());
    }
}

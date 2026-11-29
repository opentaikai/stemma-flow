//! Persistence and filtering for the optional audit trail.

use rusqlite::types::Value;
use rusqlite::{Connection, params, params_from_iter};
use uuid::Uuid;

use crate::db::settings;
use crate::model::audit::{AuditEntry, AuditFilter, AuditLogRow};

/// Inserts one audit entry using the current tree id.
pub fn insert(conn: &Connection, entry: &AuditEntry) -> Result<(), String> {
    let tree_id = settings::tree_id(conn)?;
    let id = Uuid::new_v4().to_string();
    let diff_payload = serde_json::to_string(&entry.diff).map_err(|error| error.to_string())?;
    conn.execute(
        "INSERT INTO audit_logs
         (id, tree_id, user_id, entity_type, entity_id, entity_label,
          action, category, diff_payload, explanation)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            id,
            tree_id,
            entry.user_id,
            entry.entity_type,
            entry.entity_id,
            entry.entity_label,
            entry.action.key(),
            entry.category.clone().unwrap_or_default(),
            diff_payload,
            entry.explanation,
        ],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

/// Loads audit rows matching `filter`, newest first.
pub fn list(
    conn: &Connection,
    filter: &AuditFilter,
    limit: Option<usize>,
) -> Result<Vec<AuditLogRow>, String> {
    let (where_clause, mut values) = filter_sql(filter);
    let mut sql = format!(
        "SELECT id, tree_id, user_id, entity_type, entity_id, entity_label,
                action, category, diff_payload, explanation, created_at
         FROM audit_logs{where_clause}
         ORDER BY created_at DESC, rowid DESC"
    );
    if let Some(limit) = limit {
        sql.push_str(" LIMIT ?");
        values.push(Value::Integer(limit as i64));
    }
    let mut stmt = conn.prepare(&sql).map_err(|error| error.to_string())?;
    let rows = stmt
        .query_map(params_from_iter(values.iter()), |row| {
            Ok(AuditLogRow {
                id: row.get(0)?,
                tree_id: row.get(1)?,
                user_id: row.get(2)?,
                entity_type: row.get(3)?,
                entity_id: row.get(4)?,
                entity_label: row.get(5)?,
                action: row.get(6)?,
                category: row.get(7)?,
                diff_payload: row.get(8)?,
                explanation: row.get(9)?,
                created_at: row.get(10)?,
            })
        })
        .map_err(|error| error.to_string())?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|error| error.to_string())
}

/// Counts the rows matching `filter`.
pub fn count(conn: &Connection, filter: &AuditFilter) -> Result<usize, String> {
    let (where_clause, values) = filter_sql(filter);
    let sql = format!("SELECT COUNT(*) FROM audit_logs{where_clause}");
    let count: i64 = conn
        .query_row(&sql, params_from_iter(values.iter()), |row| row.get(0))
        .map_err(|error| error.to_string())?;
    Ok(count as usize)
}

fn filter_sql(filter: &AuditFilter) -> (String, Vec<Value>) {
    let mut conditions = Vec::new();
    let mut values = Vec::new();
    if let Some(from) = filter.from {
        conditions.push("created_at >= ?");
        values.push(Value::Text(format!("{from} 00:00:00")));
    }
    if let Some(to) = filter.to {
        conditions.push("created_at <= ?");
        values.push(Value::Text(format!("{to} 23:59:59")));
    }
    let record = filter.record.trim();
    if !record.is_empty() {
        conditions.push(
            "(instr(lower(entity_label), lower(?)) > 0 \
             OR instr(lower(entity_id), lower(?)) > 0)",
        );
        values.push(Value::Text(record.to_string()));
        values.push(Value::Text(record.to_string()));
    }
    if let Some(category) = filter.category.as_deref().filter(|value| !value.is_empty()) {
        conditions.push("category = ?");
        values.push(Value::Text(category.to_string()));
    }
    if !filter.include_drafts {
        conditions.push("action <> 'draft'");
    }
    let where_clause = if conditions.is_empty() {
        String::new()
    } else {
        format!(" WHERE {}", conditions.join(" AND "))
    };
    (where_clause, values)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_db;
    use crate::model::audit::AuditAction;
    use serde_json::json;

    fn connection() -> Connection {
        let conn = Connection::open_in_memory().expect("database opens");
        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .expect("pragma");
        init_db(&conn).expect("schema");
        conn
    }

    fn entry(action: AuditAction, category: &str, label: &str) -> AuditEntry {
        AuditEntry {
            user_id: "Ada".into(),
            entity_type: "person".into(),
            entity_id: "p1".into(),
            entity_label: label.into(),
            action,
            category: Some(category.into()),
            explanation: "changed".into(),
            diff: json!({"fields": {"given_name": {"from": "A", "to": "B"}}}),
        }
    }

    #[test]
    fn inserts_lists_and_filters_entries() {
        let conn = connection();
        insert(&conn, &entry(AuditAction::Updated, "typos", "Ada King")).expect("insert");
        insert(&conn, &entry(AuditAction::Draft, "typos", "Ada King")).expect("insert");
        insert(
            &conn,
            &entry(AuditAction::Updated, "bio_improvement", "Bo Tester"),
        )
        .expect("insert");

        let all = list(&conn, &AuditFilter::default(), None).expect("list");
        assert_eq!(all.len(), 2, "drafts are excluded by default");
        assert!(!all.iter().any(|row| row.action == "draft"));

        let with_drafts = AuditFilter {
            include_drafts: true,
            ..AuditFilter::default()
        };
        assert_eq!(list(&conn, &with_drafts, None).expect("list").len(), 3);
        assert_eq!(count(&conn, &with_drafts).expect("count"), 3);

        let record = AuditFilter {
            record: "bo".into(),
            ..AuditFilter::default()
        };
        assert_eq!(list(&conn, &record, None).expect("list").len(), 1);

        let category = AuditFilter {
            category: Some("typos".into()),
            ..AuditFilter::default()
        };
        assert_eq!(count(&conn, &category).expect("count"), 1);
    }

    #[test]
    fn filters_by_date_range_and_limits() {
        let conn = connection();
        insert(&conn, &entry(AuditAction::Updated, "typos", "Ada King")).expect("insert");
        let today = chrono::Utc::now().date_naive();
        let filter = AuditFilter {
            from: Some(today),
            to: Some(today),
            ..AuditFilter::default()
        };
        assert_eq!(count(&conn, &filter).expect("count"), 1);
        assert_eq!(
            list(&conn, &filter, Some(0)).expect("list").len(),
            0,
            "a zero limit returns no rows"
        );
    }
}

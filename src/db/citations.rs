//! Citation persistence, reusable citation links and Evidence Explained
//! quality values.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, Row, params};
use uuid::Uuid;

use crate::db::{DbError, DbResult};
use crate::model::name::format_name;
use crate::model::quality::{Certainty, EvidenceQuality, InformationQuality, SourceQuality};

/// One citation attached to one of a person's events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CitationRecord {
    pub id: String,
    pub source_id: String,
    pub source_title: String,
    pub event_id: String,
    pub event_type: String,
    pub event_date: Option<String>,
    pub page: Option<String>,
    pub data_date: Option<String>,
    pub quality_source: Option<SourceQuality>,
    pub quality_information: Option<InformationQuality>,
    pub quality_evidence: Option<EvidenceQuality>,
    pub quality_certainty: Option<Certainty>,
    pub usage: i64,
}

/// An event a citation can be attached to from the person inspector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CitationTarget {
    pub key: String,
    pub label: String,
    pub event_type: String,
    pub event_id: Option<String>,
}

/// A citation of one source, used when attaching an existing citation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceCitation {
    pub id: String,
    pub page: Option<String>,
    pub data_date: Option<String>,
    pub quality_source: Option<SourceQuality>,
    pub quality_information: Option<InformationQuality>,
    pub quality_evidence: Option<EvidenceQuality>,
    pub quality_certainty: Option<Certainty>,
    pub usage: i64,
}

/// One linked event and owner for a citation in the global Citations view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CitationListUse {
    pub event_id: String,
    pub event_type: String,
    pub event_label: String,
    pub event_date: Option<String>,
    pub place_id: Option<String>,
    pub place: Option<String>,
    pub person_id: Option<String>,
    pub family_id: Option<String>,
    pub husband_id: Option<String>,
    pub wife_id: Option<String>,
    pub owner_label: String,
    pub private: bool,
}

/// One canonical citation with all of its uses for the global Citations view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CitationListRow {
    pub id: String,
    pub source_id: String,
    pub source_title: String,
    pub page: Option<String>,
    pub data_date: Option<String>,
    pub data_text: Option<String>,
    pub media_type: Option<String>,
    pub quality_source: Option<SourceQuality>,
    pub quality_information: Option<InformationQuality>,
    pub quality_evidence: Option<EvidenceQuality>,
    pub quality_certainty: Option<Certainty>,
    pub uses: Vec<CitationListUse>,
    pub private: bool,
}

/// The editable parts of a citation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CitationEdit {
    pub id: String,
    pub page: Option<String>,
    pub data_date: Option<String>,
    pub quality_source: Option<SourceQuality>,
    pub quality_information: Option<InformationQuality>,
    pub quality_evidence: Option<EvidenceQuality>,
    pub quality_certainty: Option<Certainty>,
}

const USAGE_SQL: &str = "(SELECT COUNT(*) FROM citation_links u WHERE u.citation_id = c.id)";

fn clean(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|value| !value.is_empty())
}

/// Canonicalises a date when possible and otherwise preserves the trimmed
/// legacy text, so imported GEDCOM dates are never lost on save.
fn canonical_date(value: Option<&str>) -> Option<String> {
    let text = clean(value)?;
    Some(crate::model::date::canonicalize(text).unwrap_or_else(|_| text.to_string()))
}

fn parse_certainty(value: Option<String>) -> Option<Certainty> {
    value.as_deref().and_then(Certainty::from_value)
}

/// Lists citations attached to `person_id`'s events, including events of the
/// families where the person is a spouse.
pub fn list_person_citations(conn: &Connection, person_id: &str) -> DbResult<Vec<CitationRecord>> {
    let sql = format!(
        "SELECT c.id, c.source_id, s.title, l.event_id, e.event_type, e.date,
                c.page_or_reference, c.quality_source, c.quality_information,
                c.quality_evidence, c.quality_certainty, c.data_date, {USAGE_SQL}
         FROM citations c
         JOIN citation_links l ON l.citation_id = c.id
         JOIN events e ON e.id = l.event_id
         JOIN sources s ON s.id = c.source_id
         LEFT JOIN families f ON f.id = e.family_id
         WHERE e.person_id = ?1 OR f.husband_id = ?1 OR f.wife_id = ?1
         ORDER BY e.event_type, e.rowid, c.rowid"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(params![person_id], |row| {
            let source: Option<String> = row.get(7)?;
            let information: Option<String> = row.get(8)?;
            let evidence: Option<String> = row.get(9)?;
            let certainty: Option<String> = row.get(10)?;
            Ok(CitationRecord {
                id: row.get(0)?,
                source_id: row.get(1)?,
                source_title: row.get(2)?,
                event_id: row.get(3)?,
                event_type: row.get(4)?,
                event_date: row.get(5)?,
                page: row.get(6)?,
                data_date: row.get(11)?,
                quality_source: source.as_deref().and_then(SourceQuality::from_key),
                quality_information: information
                    .as_deref()
                    .and_then(InformationQuality::from_key),
                quality_evidence: evidence.as_deref().and_then(EvidenceQuality::from_key),
                quality_certainty: parse_certainty(certainty),
                usage: row.get(12)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn row_name(row: &Row<'_>, offset: usize, surname_first: bool) -> rusqlite::Result<String> {
    let prefix: Option<String> = row.get(offset)?;
    let given: Option<String> = row.get(offset + 1)?;
    let middle: Option<String> = row.get(offset + 2)?;
    let surname: Option<String> = row.get(offset + 3)?;
    let suffix: Option<String> = row.get(offset + 4)?;
    Ok(format_name(
        prefix.as_deref().unwrap_or(""),
        given.as_deref().unwrap_or(""),
        middle.as_deref().unwrap_or(""),
        surname.as_deref().unwrap_or(""),
        suffix.as_deref().unwrap_or(""),
        surname_first,
    ))
}

/// Lists every citation in the tree with source details, quality fields and
/// all linked events/owners.
pub fn list_all_citations(
    conn: &Connection,
    surname_first: bool,
) -> DbResult<Vec<CitationListRow>> {
    let mut stmt = conn.prepare(
        "SELECT c.id, c.source_id, s.title, c.page_or_reference, c.data_date,
                c.data_text, c.media_type,
                c.quality_source, c.quality_information, c.quality_evidence,
                c.quality_certainty,
                cl.event_id, e.event_type, COALESCE(ft.label, e.event_type), e.date,
                e.place_id, pl.name, e.private,
                e.person_id, e.family_id, f.husband_id, f.wife_id,
                p.name_prefix, p.given_name, p.middle_name, p.surname, p.name_suffix, p.private,
                h.name_prefix, h.given_name, h.middle_name, h.surname, h.name_suffix, h.private,
                w.name_prefix, w.given_name, w.middle_name, w.surname, w.name_suffix, w.private
         FROM citations c
         JOIN sources s ON s.id = c.source_id
         LEFT JOIN citation_links cl ON cl.citation_id = c.id
         LEFT JOIN events e ON e.id = cl.event_id
         LEFT JOIN fact_types ft ON ft.key = e.event_type
         LEFT JOIN places pl ON pl.id = e.place_id
         LEFT JOIN families f ON f.id = e.family_id
         LEFT JOIN people p ON p.id = e.person_id
         LEFT JOIN people h ON h.id = f.husband_id
         LEFT JOIN people w ON w.id = f.wife_id
         ORDER BY c.rowid, cl.rowid",
    )?;
    struct RawRow {
        citation: CitationListRow,
        linked_event: Option<String>,
        person_id: Option<String>,
        family_id: Option<String>,
        husband_id: Option<String>,
        wife_id: Option<String>,
        event_type: Option<String>,
        event_label: Option<String>,
        event_date: Option<String>,
        place_id: Option<String>,
        place: Option<String>,
        event_private: bool,
        person_label: String,
        person_private: bool,
        family_label: String,
        family_private: bool,
    }
    let rows = stmt.query_map([], |row| {
        let source_quality: Option<String> = row.get(7)?;
        let information: Option<String> = row.get(8)?;
        let evidence: Option<String> = row.get(9)?;
        let certainty: Option<String> = row.get(10)?;
        let event_private = row
            .get::<_, Option<i64>>(17)?
            .is_some_and(|value| value != 0);
        let person_label = row_name(row, 22, surname_first)?;
        let person_private = row
            .get::<_, Option<i64>>(27)?
            .is_some_and(|value| value != 0);
        let husband_label = row_name(row, 28, surname_first)?;
        let husband_private = row
            .get::<_, Option<i64>>(33)?
            .is_some_and(|value| value != 0);
        let wife_label = row_name(row, 34, surname_first)?;
        let wife_private = row
            .get::<_, Option<i64>>(39)?
            .is_some_and(|value| value != 0);
        let family_label = match (husband_label.is_empty(), wife_label.is_empty()) {
            (false, false) => format!("{husband_label} & {wife_label}"),
            (false, true) => husband_label,
            (true, false) => wife_label,
            (true, true) => String::new(),
        };
        Ok(RawRow {
            citation: CitationListRow {
                id: row.get(0)?,
                source_id: row.get(1)?,
                source_title: row.get(2)?,
                page: row.get(3)?,
                data_date: row.get(4)?,
                data_text: row.get(5)?,
                media_type: row.get(6)?,
                quality_source: source_quality.as_deref().and_then(SourceQuality::from_key),
                quality_information: information
                    .as_deref()
                    .and_then(InformationQuality::from_key),
                quality_evidence: evidence.as_deref().and_then(EvidenceQuality::from_key),
                quality_certainty: parse_certainty(certainty),
                uses: Vec::new(),
                private: false,
            },
            linked_event: row.get(11)?,
            person_id: row.get(18)?,
            family_id: row.get(19)?,
            husband_id: row.get(20)?,
            wife_id: row.get(21)?,
            event_type: row.get(12)?,
            event_label: row.get(13)?,
            event_date: row.get(14)?,
            place_id: row.get(15)?,
            place: row.get(16)?,
            event_private,
            person_label,
            person_private,
            family_label,
            family_private: husband_private || wife_private,
        })
    })?;
    let mut result: Vec<CitationListRow> = Vec::new();
    let mut index_by_id: HashMap<String, usize> = HashMap::new();
    for row in rows {
        let raw = row?;
        let index = if let Some(index) = index_by_id.get(&raw.citation.id) {
            *index
        } else {
            let index = result.len();
            index_by_id.insert(raw.citation.id.clone(), index);
            result.push(raw.citation);
            index
        };
        let Some(event_id) = raw.linked_event else {
            continue;
        };
        let private = raw.event_private
            || if raw.person_id.is_some() {
                raw.person_private
            } else {
                raw.family_private
            };
        let owner_label = if raw.person_id.is_some() {
            raw.person_label
        } else {
            raw.family_label
        };
        let event_type = raw.event_type.unwrap_or_default();
        let event_label = raw
            .event_label
            .filter(|label| !label.trim().is_empty())
            .unwrap_or_else(|| event_type.clone());
        let use_ = CitationListUse {
            event_id,
            event_type,
            event_label,
            event_date: raw.event_date,
            place_id: raw.place_id,
            place: raw.place,
            person_id: raw.person_id,
            family_id: raw.family_id,
            husband_id: raw.husband_id,
            wife_id: raw.wife_id,
            owner_label,
            private,
        };
        let row = &mut result[index];
        row.private |= use_.private;
        row.uses.push(use_);
    }
    Ok(result)
}

/// Lists the events the inspector can attach a citation to: birth, death and
/// the marriages of the person's families.
pub fn list_citation_targets(conn: &Connection, person_id: &str) -> DbResult<Vec<CitationTarget>> {
    let mut targets = Vec::new();
    for (event_type, label) in [("BIRTH", "Birth"), ("DEATH", "Death")] {
        let event_id: Option<String> = conn
            .query_row(
                "SELECT id FROM events WHERE person_id = ?1 AND event_type = ?2
                 ORDER BY rowid LIMIT 1",
                params![person_id, event_type],
                |row| row.get(0),
            )
            .optional()?;
        targets.push(CitationTarget {
            key: event_type.to_string(),
            label: label.to_string(),
            event_type: event_type.to_string(),
            event_id,
        });
    }

    let mut stmt = conn.prepare(
        "SELECT f.id,
                    (SELECT e.id FROM events e
                     WHERE e.family_id = f.id AND e.event_type = 'MARRIAGE'
                     ORDER BY e.rowid LIMIT 1),
                    (SELECT e.date FROM events e
                     WHERE e.family_id = f.id AND e.event_type = 'MARRIAGE'
                     ORDER BY e.rowid LIMIT 1),
                    p.given_name, p.middle_name, p.surname
             FROM families f
             LEFT JOIN people p ON p.id =
                 CASE WHEN f.husband_id = ?1 THEN f.wife_id ELSE f.husband_id END
             WHERE f.husband_id = ?1 OR f.wife_id = ?1
             ORDER BY f.rowid",
    )?;
    let rows = stmt
        .query_map(params![person_id], |row| {
            let event_id: Option<String> = row.get(1)?;
            let date: Option<String> = row.get(2)?;
            let spouse = [row.get::<_, Option<String>>(3)?, row.get(4)?, row.get(5)?]
                .into_iter()
                .flatten()
                .filter(|part| !part.trim().is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            let label = if spouse.is_empty() {
                "Marriage".to_string()
            } else {
                format!("Marriage to {spouse}")
            };
            let label = match date
                .as_deref()
                .map(str::trim)
                .filter(|date| !date.is_empty())
            {
                Some(date) => format!("{label} ({date})"),
                None => label,
            };
            let family_id: String = row.get(0)?;
            Ok(CitationTarget {
                key: format!("MARRIAGE:{family_id}"),
                label,
                event_type: "MARRIAGE".to_string(),
                event_id,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    targets.extend(rows);
    Ok(targets)
}

/// Lists a source's citations with their usage counts for the reuse picker.
pub fn list_source_citations(conn: &Connection, source_id: &str) -> DbResult<Vec<SourceCitation>> {
    let sql = format!(
        "SELECT c.id, c.page_or_reference, c.quality_source,
                c.quality_information, c.quality_evidence, c.quality_certainty,
                c.data_date, {USAGE_SQL}
         FROM citations c WHERE c.source_id = ?1 ORDER BY c.rowid"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(params![source_id], |row| {
            let source: Option<String> = row.get(2)?;
            let information: Option<String> = row.get(3)?;
            let evidence: Option<String> = row.get(4)?;
            let certainty: Option<String> = row.get(5)?;
            Ok(SourceCitation {
                id: row.get(0)?,
                page: row.get(1)?,
                data_date: row.get(6)?,
                quality_source: source.as_deref().and_then(SourceQuality::from_key),
                quality_information: information
                    .as_deref()
                    .and_then(InformationQuality::from_key),
                quality_evidence: evidence.as_deref().and_then(EvidenceQuality::from_key),
                quality_certainty: parse_certainty(certainty),
                usage: row.get(7)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// Updates the page, date and quality values of a citation; every use sees them.
pub fn save_citation(conn: &Connection, edit: &CitationEdit) -> DbResult<()> {
    let changed = conn.execute(
        "UPDATE citations SET page_or_reference = ?1, quality_source = ?2,
                quality_information = ?3, quality_evidence = ?4, quality_certainty = ?5,
                data_date = ?6
             WHERE id = ?7",
        params![
            clean(edit.page.as_deref()),
            edit.quality_source.map(SourceQuality::key),
            edit.quality_information.map(InformationQuality::key),
            edit.quality_evidence.map(EvidenceQuality::key),
            edit.quality_certainty.map(Certainty::value),
            canonical_date(edit.data_date.as_deref()),
            edit.id
        ],
    )?;
    if changed == 0 {
        return Err(DbError::not_found("citation", edit.id.clone()));
    }
    Ok(())
}

/// Attaches `source_id` to a target event, creating the event when needed.
pub fn add_citation(
    conn: &mut Connection,
    source_id: &str,
    person_id: &str,
    target: &str,
    page: Option<&str>,
    data_date: Option<&str>,
) -> DbResult<String> {
    let tx = super::write_transaction(conn)?;
    ensure_person(&tx, person_id)?;
    let source_exists = tx
        .query_row(
            "SELECT 1 FROM sources WHERE id = ?1",
            params![source_id],
            |row| row.get::<_, i64>(0),
        )
        .optional()?;
    if source_exists.is_none() {
        return Err(DbError::not_found("source", source_id));
    }
    let event_id = resolve_target(&tx, person_id, target)?;

    let citation_id = Uuid::new_v4().to_string();
    tx.execute(
        "INSERT INTO citations (id, source_id, page_or_reference, data_date)
         VALUES (?1, ?2, ?3, ?4)",
        params![
            citation_id,
            source_id,
            clean(page),
            canonical_date(data_date)
        ],
    )?;
    tx.execute(
        "INSERT INTO citation_links (citation_id, event_id) VALUES (?1, ?2)",
        params![citation_id, event_id],
    )?;
    tx.commit()?;
    Ok(citation_id)
}

/// Attaches an existing citation to another target event.
///
/// Returns `false` when the citation is already linked to that event.
pub fn attach_citation(
    conn: &mut Connection,
    citation_id: &str,
    person_id: &str,
    target: &str,
) -> DbResult<bool> {
    let tx = super::write_transaction(conn)?;
    ensure_person(&tx, person_id)?;
    let citation_exists = tx
        .query_row(
            "SELECT 1 FROM citations WHERE id = ?1",
            params![citation_id],
            |row| row.get::<_, i64>(0),
        )
        .optional()?;
    if citation_exists.is_none() {
        return Err(DbError::not_found("citation", citation_id));
    }
    let event_id = resolve_target(&tx, person_id, target)?;
    let changed = tx.execute(
        "INSERT OR IGNORE INTO citation_links (citation_id, event_id) VALUES (?1, ?2)",
        params![citation_id, event_id],
    )?;
    tx.commit()?;
    Ok(changed > 0)
}

/// Removes one citation-to-event link; the citation itself stays reusable.
pub fn detach_citation(conn: &Connection, citation_id: &str, event_id: &str) -> DbResult<()> {
    let changed = conn.execute(
        "DELETE FROM citation_links WHERE citation_id = ?1 AND event_id = ?2",
        params![citation_id, event_id],
    )?;
    if changed == 0 {
        return Err(DbError::validation(format!(
            "citation {citation_id} is not attached to event {event_id}"
        )));
    }
    Ok(())
}

/// Removes a citation and all of its links; source and events are unaffected.
pub fn delete_citation(conn: &Connection, id: &str) -> DbResult<()> {
    let changed = conn.execute("DELETE FROM citations WHERE id = ?1", params![id])?;
    if changed == 0 {
        return Err(DbError::not_found("citation", id));
    }
    Ok(())
}

fn ensure_person(conn: &Connection, person_id: &str) -> DbResult<()> {
    let exists = conn
        .query_row(
            "SELECT 1 FROM people WHERE id = ?1",
            params![person_id],
            |row| row.get::<_, i64>(0),
        )
        .optional()?;
    if exists.is_none() {
        return Err(DbError::not_found("person", person_id));
    }
    Ok(())
}

fn resolve_target(conn: &Connection, person_id: &str, target: &str) -> DbResult<String> {
    if let Some(family_id) = target.strip_prefix("MARRIAGE:") {
        if family_id.is_empty() {
            return Err(DbError::validation(
                "marriage target is missing a family id",
            ));
        }
        let belongs = conn
            .query_row(
                "SELECT 1 FROM families
                 WHERE id = ?1 AND (husband_id = ?2 OR wife_id = ?2)",
                params![family_id, person_id],
                |row| row.get::<_, i64>(0),
            )
            .optional()?;
        if belongs.is_none() {
            return Err(DbError::validation(format!(
                "person {person_id} is not a spouse in family {family_id}"
            )));
        }
        let event_id: Option<String> = conn
            .query_row(
                "SELECT id FROM events WHERE family_id = ?1 AND event_type = 'MARRIAGE'
                 ORDER BY rowid LIMIT 1",
                params![family_id],
                |row| row.get(0),
            )
            .optional()?;
        return match event_id {
            Some(event_id) => Ok(event_id),
            None => create_event(conn, "MARRIAGE", None, Some(family_id)),
        };
    }

    if !matches!(target, "BIRTH" | "DEATH") {
        return Err(DbError::validation(format!(
            "unsupported citation target {target}"
        )));
    }
    let event_id: Option<String> = conn
        .query_row(
            "SELECT id FROM events WHERE person_id = ?1 AND event_type = ?2
             ORDER BY rowid LIMIT 1",
            params![person_id, target],
            |row| row.get(0),
        )
        .optional()?;
    match event_id {
        Some(event_id) => Ok(event_id),
        None => create_event(conn, target, Some(person_id), None),
    }
}

fn create_event(
    conn: &Connection,
    event_type: &str,
    person_id: Option<&str>,
    family_id: Option<&str>,
) -> DbResult<String> {
    let event_id = Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO events (id, event_type, person_id, family_id) VALUES (?1, ?2, ?3, ?4)",
        params![event_id, event_type, person_id, family_id],
    )?;
    Ok(event_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_db;

    fn connection() -> Connection {
        let conn = Connection::open_in_memory().expect("in-memory database opens");
        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .expect("pragma applies");
        init_db(&conn).expect("schema initialises");
        conn
    }

    fn person(conn: &Connection, id: &str, given: &str) -> String {
        conn.execute(
            "INSERT INTO people (id, given_name, surname, gender) VALUES (?1, ?2, 'King', 'U')",
            params![id, given],
        )
        .expect("person insert");
        id.to_string()
    }

    fn source(conn: &Connection, id: &str, title: &str) -> String {
        conn.execute(
            "INSERT INTO sources (id, title) VALUES (?1, ?2)",
            params![id, title],
        )
        .expect("source insert");
        id.to_string()
    }

    fn family(conn: &Connection, id: &str, husband: &str, wife: &str) {
        conn.execute(
            "INSERT INTO families (id, husband_id, wife_id) VALUES (?1, ?2, ?3)",
            params![id, husband, wife],
        )
        .expect("family insert");
    }

    #[test]
    fn adds_and_lists_person_citations() {
        let mut conn = connection();
        let person = person(&conn, "p1", "Ada");
        let source = source(&conn, "s1", "Parish Book");

        let id = add_citation(&mut conn, &source, &person, "BIRTH", Some("12"), None)
            .expect("citation added");
        let citations = list_person_citations(&conn, &person).expect("citations list");
        assert_eq!(citations.len(), 1);
        assert_eq!(citations[0].id, id);
        assert_eq!(citations[0].source_title, "Parish Book");
        assert_eq!(citations[0].event_type, "BIRTH");
        assert_eq!(citations[0].page.as_deref(), Some("12"));
        assert_eq!(citations[0].quality_source, None);
        assert_eq!(citations[0].usage, 1);
    }

    #[test]
    fn saves_quality_values() {
        let mut conn = connection();
        let person = person(&conn, "p1", "Ada");
        let source = source(&conn, "s1", "Parish Book");
        let id =
            add_citation(&mut conn, &source, &person, "DEATH", None, None).expect("citation added");

        let edit = CitationEdit {
            id: id.clone(),
            page: Some(" 14 ".to_string()),
            data_date: None,
            quality_source: Some(SourceQuality::Original),
            quality_information: Some(InformationQuality::Primary),
            quality_evidence: Some(EvidenceQuality::Direct),
            quality_certainty: Some(Certainty::Primary),
        };
        save_citation(&conn, &edit).expect("citation saved");

        let citations = list_person_citations(&conn, &person).expect("citations list");
        assert_eq!(citations[0].page.as_deref(), Some("14"));
        assert_eq!(citations[0].quality_source, Some(SourceQuality::Original));
        assert_eq!(
            citations[0].quality_information,
            Some(InformationQuality::Primary)
        );
        assert_eq!(citations[0].quality_evidence, Some(EvidenceQuality::Direct));
        assert_eq!(citations[0].quality_certainty, Some(Certainty::Primary));
    }

    #[test]
    fn stores_and_lists_the_citation_date() {
        let mut conn = connection();
        let person = person(&conn, "p1", "Ada");
        let source = source(&conn, "s1", "Parish Book");

        let id = add_citation(
            &mut conn,
            &source,
            &person,
            "BIRTH",
            Some("12"),
            Some("12 jan 1850"),
        )
        .expect("citation added");
        let citations = list_person_citations(&conn, &person).expect("citations list");
        assert_eq!(citations[0].id, id);
        assert_eq!(citations[0].data_date.as_deref(), Some("12 JAN 1850"));

        let choices = list_source_citations(&conn, &source).expect("choices");
        assert_eq!(choices[0].data_date.as_deref(), Some("12 JAN 1850"));
    }

    #[test]
    fn saves_and_clears_the_citation_date() {
        let mut conn = connection();
        let person = person(&conn, "p1", "Ada");
        let source = source(&conn, "s1", "Parish Book");
        let id =
            add_citation(&mut conn, &source, &person, "BIRTH", None, None).expect("citation added");

        let mut edit = CitationEdit {
            id: id.clone(),
            page: None,
            data_date: Some(" abt 1900 ".to_string()),
            quality_source: None,
            quality_information: None,
            quality_evidence: None,
            quality_certainty: None,
        };
        save_citation(&conn, &edit).expect("citation saved");
        let citations = list_person_citations(&conn, &person).expect("citations list");
        assert_eq!(citations[0].data_date.as_deref(), Some("ABT 1900"));

        edit.data_date = None;
        save_citation(&conn, &edit).expect("citation saved");
        let citations = list_person_citations(&conn, &person).expect("citations list");
        assert_eq!(citations[0].data_date, None);
    }

    #[test]
    fn keeps_legacy_citation_dates_and_data_text() {
        let conn = connection();
        let source = source(&conn, "s1", "Parish Book");
        conn.execute(
            "INSERT INTO citations
             (id, source_id, page_or_reference, data_date, data_text)
             VALUES ('c1', ?1, '1', 'circa 1900', 'Transcript')",
            params![source],
        )
        .expect("citation insert");

        save_citation(
            &conn,
            &CitationEdit {
                id: "c1".to_string(),
                page: Some("2".to_string()),
                data_date: Some("circa 1900".to_string()),
                quality_source: None,
                quality_information: None,
                quality_evidence: None,
                quality_certainty: None,
            },
        )
        .expect("citation saved");
        let (date, text): (Option<String>, Option<String>) = conn
            .query_row(
                "SELECT data_date, data_text FROM citations WHERE id = 'c1'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("citation row");
        assert_eq!(date.as_deref(), Some("circa 1900"));
        assert_eq!(text.as_deref(), Some("Transcript"));
    }

    #[test]
    fn citations_are_scoped_to_the_person() {
        let mut conn = connection();
        let ada = person(&conn, "p1", "Ada");
        let bo = person(&conn, "p2", "Bo");
        let source = source(&conn, "s1", "Parish Book");
        add_citation(&mut conn, &source, &ada, "BIRTH", None, None).expect("ada citation");
        add_citation(&mut conn, &source, &bo, "BIRTH", None, None).expect("bo citation");

        assert_eq!(
            list_person_citations(&conn, &ada).expect("ada list").len(),
            1
        );
        assert_eq!(list_person_citations(&conn, &bo).expect("bo list").len(), 1);
    }

    #[test]
    fn add_creates_the_event_when_missing() {
        let mut conn = connection();
        let person = person(&conn, "p1", "Ada");
        let source = source(&conn, "s1", "Parish Book");
        let before: i64 = conn
            .query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))
            .expect("event count");

        add_citation(&mut conn, &source, &person, "BIRTH", None, None).expect("citation added");

        let after: i64 = conn
            .query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))
            .expect("event count");
        assert_eq!(after, before + 1, "the birth event is created");
        let event_type: String = conn
            .query_row(
                "SELECT e.event_type FROM events e
                 JOIN citation_links l ON l.event_id = e.id
                 JOIN citations c ON c.id = l.citation_id
                 WHERE c.source_id = 's1'",
                [],
                |row| row.get(0),
            )
            .expect("event type");
        assert_eq!(event_type, "BIRTH");
    }

    #[test]
    fn add_rejects_unknown_sources_and_event_types() {
        let mut conn = connection();
        let person = person(&conn, "p1", "Ada");
        let source = source(&conn, "s1", "Parish Book");

        assert!(
            matches!(
                add_citation(&mut conn, "missing", &person, "BIRTH", None, None),
                Err(DbError::NotFound { .. })
            ),
            "unknown source rejected"
        );
        assert!(
            matches!(
                add_citation(&mut conn, &source, &person, "MARRIAGE", None, None),
                Err(DbError::Validation(_))
            ),
            "unsupported target rejected"
        );
    }

    #[test]
    fn attaches_and_detaches_reusable_citations() {
        let mut conn = connection();
        let person = person(&conn, "p1", "Ada");
        let source = source(&conn, "s1", "Parish Book");
        let id = add_citation(&mut conn, &source, &person, "BIRTH", Some("12"), None)
            .expect("citation added");

        let added = attach_citation(&mut conn, &id, &person, "DEATH").expect("citation attached");
        assert!(added, "a new link is created");
        let added = attach_citation(&mut conn, &id, &person, "DEATH").expect("citation attached");
        assert!(!added, "attaching twice is idempotent");

        let citations = list_person_citations(&conn, &person).expect("citations list");
        assert_eq!(citations.len(), 2);
        assert!(citations.iter().all(|citation| citation.id == id));
        assert!(citations.iter().all(|citation| citation.usage == 2));
        assert_eq!(
            citations
                .iter()
                .filter(|citation| citation.event_type == "DEATH")
                .count(),
            1
        );

        let edit = CitationEdit {
            id: id.clone(),
            page: Some("14".to_string()),
            data_date: None,
            quality_source: Some(SourceQuality::Original),
            quality_information: None,
            quality_evidence: None,
            quality_certainty: None,
        };
        save_citation(&conn, &edit).expect("citation saved");
        let citations = list_person_citations(&conn, &person).expect("citations list");
        assert!(
            citations
                .iter()
                .all(|citation| citation.page.as_deref() == Some("14")),
            "shared edits reach every use"
        );

        let death_event = citations
            .iter()
            .find(|citation| citation.event_type == "DEATH")
            .expect("death citation")
            .event_id
            .clone();
        detach_citation(&conn, &id, &death_event).expect("citation detached");
        assert!(matches!(
            detach_citation(&conn, &id, &death_event),
            Err(DbError::Validation(_))
        ));
        let citations = list_person_citations(&conn, &person).expect("citations list");
        assert_eq!(citations.len(), 1);
        assert_eq!(citations[0].usage, 1);
        assert_eq!(citations[0].event_type, "BIRTH");
    }

    #[test]
    fn lists_marriage_targets_and_family_citations() {
        let mut conn = connection();
        let ada = person(&conn, "p1", "Ada");
        let otto = person(&conn, "p2", "Otto");
        family(&conn, "f1", &otto, &ada);
        let source = source(&conn, "s1", "Parish Book");

        let targets = list_citation_targets(&conn, &ada).expect("targets");
        assert_eq!(targets.len(), 3);
        assert_eq!(targets[0].key, "BIRTH");
        assert_eq!(targets[1].key, "DEATH");
        assert_eq!(targets[2].key, "MARRIAGE:f1");
        assert_eq!(targets[2].label, "Marriage to Otto King");
        assert_eq!(targets[2].event_id, None);

        let id = add_citation(&mut conn, &source, &ada, "MARRIAGE:f1", Some("3"), None)
            .expect("marriage citation");
        let citations = list_person_citations(&conn, &ada).expect("ada citations");
        assert_eq!(citations.len(), 1);
        assert_eq!(citations[0].id, id);
        assert_eq!(citations[0].event_type, "MARRIAGE");
        assert_eq!(
            list_person_citations(&conn, &otto)
                .expect("otto citations")
                .len(),
            1,
            "the marriage citation is visible from both spouses"
        );

        let targets = list_citation_targets(&conn, &ada).expect("targets");
        assert!(
            targets[2].event_id.is_some(),
            "the marriage event now exists"
        );
    }

    #[test]
    fn marriage_target_without_a_known_spouse_still_lists() {
        let conn = connection();
        let ada = person(&conn, "p1", "Ada");
        conn.execute(
            "INSERT INTO families (id, wife_id) VALUES ('f1', ?1)",
            params![ada],
        )
        .expect("single-parent family");

        let targets = list_citation_targets(&conn, &ada).expect("targets");
        assert_eq!(targets[2].key, "MARRIAGE:f1");
        assert_eq!(targets[2].label, "Marriage");
    }

    #[test]
    fn attach_rejects_citations_from_other_targets() {
        let mut conn = connection();
        let ada = person(&conn, "p1", "Ada");
        let bo = person(&conn, "p2", "Bo");
        let source = source(&conn, "s1", "Parish Book");
        let id =
            add_citation(&mut conn, &source, &ada, "BIRTH", None, None).expect("citation added");

        assert!(
            matches!(
                attach_citation(&mut conn, "missing", &ada, "DEATH"),
                Err(DbError::NotFound { .. })
            ),
            "unknown citation rejected"
        );
        assert!(
            matches!(
                attach_citation(&mut conn, &id, &ada, "MARRIAGE:f1"),
                Err(DbError::Validation(_))
            ),
            "unknown family rejected"
        );
        assert!(
            matches!(
                attach_citation(&mut conn, &id, &bo, "UNKNOWN"),
                Err(DbError::Validation(_))
            ),
            "unsupported target rejected"
        );
    }

    #[test]
    fn lists_source_citations_with_usage() {
        let mut conn = connection();
        let person = person(&conn, "p1", "Ada");
        let source = source(&conn, "s1", "Parish Book");
        let first =
            add_citation(&mut conn, &source, &person, "BIRTH", Some("12"), None).expect("first");
        add_citation(&mut conn, &source, &person, "DEATH", Some("13"), None).expect("second");
        attach_citation(&mut conn, &first, &person, "DEATH").expect("shared");

        let choices = list_source_citations(&conn, &source).expect("choices");
        assert_eq!(choices.len(), 2);
        assert_eq!(choices[0].id, first);
        assert_eq!(choices[0].usage, 2);
        assert_eq!(choices[1].usage, 1);
        assert_eq!(choices[0].page.as_deref(), Some("12"));
    }

    #[test]
    fn lists_all_citations_with_uses_owners_privacy_and_unlinked() {
        let conn = connection();
        person(&conn, "p1", "Ada");
        person(&conn, "p2", "Bo");
        source(&conn, "s1", "Parish Book");
        conn.execute_batch(
            "INSERT INTO families (id, husband_id, wife_id) VALUES ('f1', 'p1', 'p2');
             INSERT INTO events (id, event_type, date, person_id) VALUES
                 ('e1', 'BIRTH', '1900', 'p1');
             INSERT INTO events (id, event_type, date, family_id, private) VALUES
                 ('e2', 'MARRIAGE', '1920', 'f1', 1);
             INSERT INTO events (id, event_type, date, person_id) VALUES
                 ('e3', 'DEATH', '1980', 'p2');
             INSERT INTO citations
                 (id, source_id, page_or_reference, data_date, data_text, media_type,
                  quality_source, quality_information, quality_evidence, quality_certainty)
             VALUES
                 ('c1', 's1', '12', '1900', 'Transcript', 'photo',
                  'original', 'primary', 'direct', '3'),
                 ('c2', 's1', '13', NULL, NULL, NULL, NULL, NULL, NULL, NULL),
                 ('c3', 's1', '99', NULL, NULL, NULL, NULL, NULL, NULL, NULL);
             INSERT INTO citation_links (citation_id, event_id) VALUES
                 ('c1', 'e1'), ('c1', 'e2'), ('c2', 'e3');",
        )
        .expect("citation fixtures");

        let rows = list_all_citations(&conn, false).expect("all citations");
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].id, "c1");
        assert_eq!(rows[0].page.as_deref(), Some("12"));
        assert_eq!(rows[0].data_date.as_deref(), Some("1900"));
        assert_eq!(rows[0].data_text.as_deref(), Some("Transcript"));
        assert_eq!(rows[0].media_type.as_deref(), Some("photo"));
        assert_eq!(rows[0].quality_source, Some(SourceQuality::Original));
        assert_eq!(
            rows[0].quality_information,
            Some(InformationQuality::Primary)
        );
        assert_eq!(rows[0].quality_evidence, Some(EvidenceQuality::Direct));
        assert_eq!(rows[0].quality_certainty, Some(Certainty::Primary));
        assert_eq!(rows[0].uses.len(), 2);
        assert_eq!(rows[0].uses[0].owner_label, "Ada King");
        assert_eq!(rows[0].uses[1].owner_label, "Ada King & Bo King");
        assert_eq!(rows[0].uses[1].event_label, "Marriage");
        assert!(rows[0].private);

        assert_eq!(rows[1].id, "c2");
        assert!(!rows[1].private);
        assert_eq!(rows[1].uses[0].owner_label, "Bo King");

        assert_eq!(rows[2].id, "c3");
        assert!(rows[2].uses.is_empty());
        assert!(!rows[2].private);

        let reversed = list_all_citations(&conn, true).expect("surname first");
        assert_eq!(reversed[0].uses[0].owner_label, "King, Ada");
        assert_eq!(reversed[0].uses[1].owner_label, "King, Ada & King, Bo");
    }

    #[test]
    fn deleting_a_citation_keeps_the_source_and_event() {
        let mut conn = connection();
        let person = person(&conn, "p1", "Ada");
        let source = source(&conn, "s1", "Parish Book");
        let id =
            add_citation(&mut conn, &source, &person, "BIRTH", None, None).expect("citation added");

        delete_citation(&conn, &id).expect("citation deleted");
        assert!(matches!(
            delete_citation(&conn, &id),
            Err(DbError::NotFound { .. })
        ));

        assert!(
            list_person_citations(&conn, &person)
                .expect("list")
                .is_empty()
        );
        assert_eq!(
            conn.query_row("SELECT COUNT(*) FROM citation_links", [], |row| row
                .get::<_, i64>(0))
                .expect("link count"),
            0,
            "links cascade with the citation"
        );
        let sources: i64 = conn
            .query_row("SELECT COUNT(*) FROM sources", [], |row| row.get(0))
            .expect("source count");
        assert_eq!(sources, 1);
        let events: i64 = conn
            .query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))
            .expect("event count");
        assert_eq!(events, 1);
    }
}

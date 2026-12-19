//! Keyset-paginated global record lists for large trees.
//!
//! Each list selects only the columns needed for a compact browser row and
//! pages by rowid, so the global tabs never load every event, place or source.

use rusqlite::{Connection, params};

use super::DbResult;

/// A global record list available in large-tree mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordKind {
    Event,
    Place,
    Source,
    Repository,
    Task,
    Group,
    Media,
    Note,
    Citation,
}

impl RecordKind {
    pub const ALL: [Self; 9] = [
        Self::Event,
        Self::Place,
        Self::Source,
        Self::Repository,
        Self::Task,
        Self::Group,
        Self::Media,
        Self::Note,
        Self::Citation,
    ];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Event => "records.kind_event",
            Self::Place => "records.kind_place",
            Self::Source => "records.kind_source",
            Self::Repository => "records.kind_repository",
            Self::Task => "records.kind_task",
            Self::Group => "records.kind_group",
            Self::Media => "records.kind_media",
            Self::Note => "records.kind_note",
            Self::Citation => "records.kind_citation",
        }
    }
}

/// Position after the last row of a page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordCursor {
    pub rowid: i64,
}

/// One compact row in a global record list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordRow {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub detail: String,
}

/// One request for a global record page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordPageRequest {
    pub kind: RecordKind,
    pub filter: String,
    pub after: Option<RecordCursor>,
    pub limit: usize,
}

/// One page plus the total matching count and the next cursor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecordPage {
    pub rows: Vec<RecordRow>,
    pub total: usize,
    pub next: Option<RecordCursor>,
}

/// Loads one page of a global record list.
pub fn load_record_page(conn: &Connection, request: &RecordPageRequest) -> DbResult<RecordPage> {
    let limit = request.limit.clamp(1, 500);
    let filter = request.filter.trim();
    let total: i64 = conn.query_row(count_sql(request.kind), params![filter], |row| row.get(0))?;
    let after = request.after.map(|cursor| cursor.rowid);
    let mut stmt = conn.prepare(select_sql(request.kind))?;
    let rows = stmt.query_map(params![filter, after, (limit + 1) as i64], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            RecordRow {
                id: row.get(1)?,
                title: row.get(2)?,
                subtitle: row.get(3)?,
                detail: row.get(4)?,
            },
        ))
    })?;
    let mut fetched = Vec::new();
    for row in rows {
        fetched.push(row?);
    }
    let has_more = fetched.len() > limit;
    fetched.truncate(limit);
    let next = has_more
        .then(|| {
            fetched
                .last()
                .map(|(rowid, _)| RecordCursor { rowid: *rowid })
        })
        .flatten();
    Ok(RecordPage {
        rows: fetched.into_iter().map(|(_, row)| row).collect(),
        total: total.max(0) as usize,
        next,
    })
}

fn select_sql(kind: RecordKind) -> &'static str {
    match kind {
        RecordKind::Event => {
            "SELECT e.rowid, e.id,
                    COALESCE(ft.label, e.event_type),
                    TRIM(COALESCE(e.date, '') ||
                         CASE WHEN e.date IS NOT NULL AND pl.name IS NOT NULL
                              THEN ' · ' ELSE '' END ||
                         COALESCE(pl.name, '')),
                    COALESCE(e.description, '')
             FROM events e
             LEFT JOIN fact_types ft ON ft.key = e.event_type
             LEFT JOIN places pl ON pl.id = e.place_id
             WHERE (?1 = '' OR instr(lower(
                        COALESCE(ft.label, e.event_type) || ' ' ||
                        COALESCE(e.date, '') || ' ' || COALESCE(pl.name, '') || ' ' ||
                        COALESCE(e.description, '')
                    ), lower(?1)) > 0)
               AND (?2 IS NULL OR e.rowid > ?2)
             ORDER BY e.rowid
             LIMIT ?3"
        }
        RecordKind::Place => {
            "SELECT p.rowid, p.id, p.name, COALESCE(p.place_type, ''),
                    CAST((SELECT COUNT(*) FROM events e
                          WHERE e.place_id = p.id) AS TEXT) || ' events'
             FROM places p
             WHERE (?1 = '' OR instr(lower(
                        p.name || ' ' || COALESCE(p.place_type, '')
                    ), lower(?1)) > 0)
               AND (?2 IS NULL OR p.rowid > ?2)
             ORDER BY p.rowid
             LIMIT ?3"
        }
        RecordKind::Source => {
            "SELECT s.rowid, s.id, s.title,
                    TRIM(COALESCE(s.author, '') ||
                         CASE WHEN s.author IS NOT NULL AND s.publication IS NOT NULL
                              THEN ' · ' ELSE '' END ||
                         COALESCE(s.publication, '')),
                    COALESCE(s.abbreviation, '')
             FROM sources s
             WHERE (?1 = '' OR instr(lower(
                        s.title || ' ' || COALESCE(s.author, '') || ' ' ||
                        COALESCE(s.publication, '') || ' ' || COALESCE(s.abbreviation, '')
                    ), lower(?1)) > 0)
               AND (?2 IS NULL OR s.rowid > ?2)
             ORDER BY s.rowid
             LIMIT ?3"
        }
        RecordKind::Repository => {
            "SELECT r.rowid, r.id, r.name, COALESCE(r.address, ''),
                    COALESCE(r.notes, '')
             FROM repositories r
             WHERE (?1 = '' OR instr(lower(
                        r.name || ' ' || COALESCE(r.address, '') || ' ' ||
                        COALESCE(r.notes, '')
                    ), lower(?1)) > 0)
               AND (?2 IS NULL OR r.rowid > ?2)
             ORDER BY r.rowid
             LIMIT ?3"
        }
        RecordKind::Task => {
            "SELECT t.rowid, t.id, t.title,
                    TRIM(t.status ||
                         CASE WHEN t.folder IS NOT NULL AND t.folder <> ''
                              THEN ' · ' ELSE '' END ||
                         COALESCE(t.folder, '')),
                    COALESCE(t.due_date, '')
             FROM tasks t
             WHERE (?1 = '' OR instr(lower(
                        t.title || ' ' || COALESCE(t.description, '') || ' ' ||
                        COALESCE(t.folder, '')
                    ), lower(?1)) > 0)
               AND (?2 IS NULL OR t.rowid > ?2)
             ORDER BY t.rowid
             LIMIT ?3"
        }
        RecordKind::Group => {
            "SELECT g.rowid, g.id, g.name, COALESCE(g.description, ''),
                    CAST((SELECT COUNT(*) FROM group_members gm
                          WHERE gm.group_id = g.id) AS TEXT) || ' members'
             FROM groups g
             WHERE (?1 = '' OR instr(lower(
                        g.name || ' ' || COALESCE(g.description, '')
                    ), lower(?1)) > 0)
               AND (?2 IS NULL OR g.rowid > ?2)
             ORDER BY g.rowid
             LIMIT ?3"
        }
        RecordKind::Media => {
            "SELECT m.rowid, m.id,
                    COALESCE(NULLIF(m.caption, ''), m.file_path),
                    COALESCE(m.format, ''), m.file_path
             FROM media m
             WHERE (?1 = '' OR instr(lower(
                        COALESCE(m.caption, '') || ' ' || m.file_path || ' ' ||
                        COALESCE(m.format, '') || ' ' || COALESCE(m.notes, '')
                    ), lower(?1)) > 0)
               AND (?2 IS NULL OR m.rowid > ?2)
             ORDER BY m.rowid
             LIMIT ?3"
        }
        RecordKind::Note => {
            "WITH note_rows AS (
                SELECT n.rowid, n.id, n.body, n.updated_at,
                       CASE
                           WHEN n.person_id IS NOT NULL THEN 'Person'
                           WHEN n.family_id IS NOT NULL THEN 'Family'
                           WHEN n.event_id IS NOT NULL THEN 'Event'
                           WHEN n.citation_id IS NOT NULL THEN 'Citation'
                           ELSE 'Place'
                       END AS owner_type,
                       TRIM(COALESCE(
                           (SELECT TRIM(
                                    CASE WHEN COALESCE(p.name_prefix, '') <> ''
                                         THEN p.name_prefix || ' ' ELSE '' END ||
                                    p.given_name ||
                                    CASE WHEN COALESCE(p.middle_name, '') <> ''
                                         THEN ' ' || p.middle_name ELSE '' END ||
                                    CASE WHEN p.surname <> ''
                                         THEN ' ' || p.surname ELSE '' END ||
                                    CASE WHEN COALESCE(p.name_suffix, '') <> ''
                                         THEN ' ' || p.name_suffix ELSE '' END)
                            FROM people p WHERE p.id = n.person_id),
                           (SELECT TRIM(
                                        TRIM(COALESCE(h.given_name, '') || ' ' || COALESCE(h.surname, '')) ||
                                        CASE WHEN TRIM(COALESCE(h.given_name, '') || ' ' || COALESCE(h.surname, '')) <> ''
                                                  AND TRIM(COALESCE(w.given_name, '') || ' ' || COALESCE(w.surname, '')) <> ''
                                             THEN ' & ' ELSE '' END ||
                                        TRIM(COALESCE(w.given_name, '') || ' ' || COALESCE(w.surname, '')))
                            FROM families f
                            LEFT JOIN people h ON h.id = f.husband_id
                            LEFT JOIN people w ON w.id = f.wife_id
                            WHERE f.id = n.family_id),
                           (SELECT TRIM(COALESCE(ft.label, e.event_type) ||
                                        CASE WHEN e.date IS NOT NULL AND e.date <> ''
                                             THEN ' · ' || e.date ELSE '' END)
                            FROM events e
                            LEFT JOIN fact_types ft ON ft.key = e.event_type
                            WHERE e.id = n.event_id),
                           (SELECT TRIM(COALESCE(s.title, '') ||
                                        CASE WHEN c.page_or_reference IS NOT NULL
                                                  AND c.page_or_reference <> ''
                                             THEN ' · ' || c.page_or_reference ELSE '' END)
                            FROM citations c
                            LEFT JOIN sources s ON s.id = c.source_id
                            WHERE c.id = n.citation_id),
                           (SELECT p.name FROM places p WHERE p.id = n.place_id)
                       )) AS owner_label
                FROM notes n
             )
             SELECT rowid, id, body, owner_label, updated_at
             FROM note_rows
             WHERE (?1 = '' OR instr(lower(
                        body || ' ' || owner_label || ' ' || owner_type || ' ' ||
                        COALESCE(updated_at, '')
                    ), lower(?1)) > 0)
               AND (?2 IS NULL OR rowid > ?2)
             ORDER BY rowid
             LIMIT ?3"
        }
        RecordKind::Citation => {
            "SELECT c.rowid, c.id, COALESCE(s.title, ''),
                    TRIM(COALESCE(c.page_or_reference, '') ||
                         CASE WHEN COALESCE(c.page_or_reference, '') <> ''
                                   AND COALESCE(c.data_date, '') <> ''
                              THEN ' · ' ELSE '' END ||
                         COALESCE(c.data_date, '')),
                    CAST((SELECT COUNT(*) FROM citation_links cl
                          WHERE cl.citation_id = c.id) AS TEXT) || ' uses'
             FROM citations c
             LEFT JOIN sources s ON s.id = c.source_id
             WHERE (?1 = '' OR instr(lower(
                        COALESCE(s.title, '') || ' ' ||
                        COALESCE(c.page_or_reference, '') || ' ' ||
                        COALESCE(c.data_date, '') || ' ' ||
                        COALESCE(c.data_text, '') || ' ' ||
                        COALESCE(c.quality_source, '') || ' ' ||
                        COALESCE(c.quality_information, '') || ' ' ||
                        COALESCE(c.quality_evidence, '') || ' ' ||
                        COALESCE(c.quality_certainty, '') || ' ' ||
                        COALESCE((SELECT group_concat(
                            COALESCE(p.given_name, '') || ' ' || COALESCE(p.surname, '') || ' ' ||
                            COALESCE(h.given_name, '') || ' ' || COALESCE(h.surname, '') || ' ' ||
                            COALESCE(w.given_name, '') || ' ' || COALESCE(w.surname, '') || ' ' ||
                            e.event_type || ' ' || COALESCE(ft.label, '') || ' ' ||
                            COALESCE(e.date, '') || ' ' || COALESCE(pl.name, ''), ' ')
                            FROM citation_links cl
                            JOIN events e ON e.id = cl.event_id
                            LEFT JOIN people p ON p.id = e.person_id
                            LEFT JOIN families f ON f.id = e.family_id
                            LEFT JOIN people h ON h.id = f.husband_id
                            LEFT JOIN people w ON w.id = f.wife_id
                            LEFT JOIN fact_types ft ON ft.key = e.event_type
                            LEFT JOIN places pl ON pl.id = e.place_id
                            WHERE cl.citation_id = c.id), '')
                    ), lower(?1)) > 0)
               AND (?2 IS NULL OR c.rowid > ?2)
             ORDER BY c.rowid
             LIMIT ?3"
        }
    }
}

fn count_sql(kind: RecordKind) -> &'static str {
    match kind {
        RecordKind::Event => {
            "SELECT COUNT(*) FROM events e
             LEFT JOIN fact_types ft ON ft.key = e.event_type
             LEFT JOIN places pl ON pl.id = e.place_id
             WHERE (?1 = '' OR instr(lower(
                        COALESCE(ft.label, e.event_type) || ' ' ||
                        COALESCE(e.date, '') || ' ' || COALESCE(pl.name, '') || ' ' ||
                        COALESCE(e.description, '')
                    ), lower(?1)) > 0)"
        }
        RecordKind::Place => {
            "SELECT COUNT(*) FROM places p
             WHERE (?1 = '' OR instr(lower(
                        p.name || ' ' || COALESCE(p.place_type, '')
                    ), lower(?1)) > 0)"
        }
        RecordKind::Source => {
            "SELECT COUNT(*) FROM sources s
             WHERE (?1 = '' OR instr(lower(
                        s.title || ' ' || COALESCE(s.author, '') || ' ' ||
                        COALESCE(s.publication, '') || ' ' || COALESCE(s.abbreviation, '')
                    ), lower(?1)) > 0)"
        }
        RecordKind::Repository => {
            "SELECT COUNT(*) FROM repositories r
             WHERE (?1 = '' OR instr(lower(
                        r.name || ' ' || COALESCE(r.address, '') || ' ' ||
                        COALESCE(r.notes, '')
                    ), lower(?1)) > 0)"
        }
        RecordKind::Task => {
            "SELECT COUNT(*) FROM tasks t
             WHERE (?1 = '' OR instr(lower(
                        t.title || ' ' || COALESCE(t.description, '') || ' ' ||
                        COALESCE(t.folder, '')
                    ), lower(?1)) > 0)"
        }
        RecordKind::Group => {
            "SELECT COUNT(*) FROM groups g
             WHERE (?1 = '' OR instr(lower(
                        g.name || ' ' || COALESCE(g.description, '')
                    ), lower(?1)) > 0)"
        }
        RecordKind::Media => {
            "SELECT COUNT(*) FROM media m
             WHERE (?1 = '' OR instr(lower(
                        COALESCE(m.caption, '') || ' ' || m.file_path || ' ' ||
                        COALESCE(m.format, '') || ' ' || COALESCE(m.notes, '')
                    ), lower(?1)) > 0)"
        }
        RecordKind::Note => {
            "WITH note_rows AS (
                SELECT n.rowid, n.body, n.updated_at,
                       CASE
                           WHEN n.person_id IS NOT NULL THEN 'Person'
                           WHEN n.family_id IS NOT NULL THEN 'Family'
                           WHEN n.event_id IS NOT NULL THEN 'Event'
                           WHEN n.citation_id IS NOT NULL THEN 'Citation'
                           ELSE 'Place'
                       END AS owner_type,
                       TRIM(COALESCE(
                           (SELECT TRIM(
                                    CASE WHEN COALESCE(p.name_prefix, '') <> ''
                                         THEN p.name_prefix || ' ' ELSE '' END ||
                                    p.given_name ||
                                    CASE WHEN COALESCE(p.middle_name, '') <> ''
                                         THEN ' ' || p.middle_name ELSE '' END ||
                                    CASE WHEN p.surname <> ''
                                         THEN ' ' || p.surname ELSE '' END ||
                                    CASE WHEN COALESCE(p.name_suffix, '') <> ''
                                         THEN ' ' || p.name_suffix ELSE '' END)
                            FROM people p WHERE p.id = n.person_id),
                           (SELECT TRIM(
                                        TRIM(COALESCE(h.given_name, '') || ' ' || COALESCE(h.surname, '')) ||
                                        CASE WHEN TRIM(COALESCE(h.given_name, '') || ' ' || COALESCE(h.surname, '')) <> ''
                                                  AND TRIM(COALESCE(w.given_name, '') || ' ' || COALESCE(w.surname, '')) <> ''
                                             THEN ' & ' ELSE '' END ||
                                        TRIM(COALESCE(w.given_name, '') || ' ' || COALESCE(w.surname, '')))
                            FROM families f
                            LEFT JOIN people h ON h.id = f.husband_id
                            LEFT JOIN people w ON w.id = f.wife_id
                            WHERE f.id = n.family_id),
                           (SELECT TRIM(COALESCE(ft.label, e.event_type) ||
                                        CASE WHEN e.date IS NOT NULL AND e.date <> ''
                                             THEN ' · ' || e.date ELSE '' END)
                            FROM events e
                            LEFT JOIN fact_types ft ON ft.key = e.event_type
                            WHERE e.id = n.event_id),
                           (SELECT TRIM(COALESCE(s.title, '') ||
                                        CASE WHEN c.page_or_reference IS NOT NULL
                                                  AND c.page_or_reference <> ''
                                             THEN ' · ' || c.page_or_reference ELSE '' END)
                            FROM citations c
                            LEFT JOIN sources s ON s.id = c.source_id
                            WHERE c.id = n.citation_id),
                           (SELECT p.name FROM places p WHERE p.id = n.place_id)
                       )) AS owner_label
                FROM notes n
             )
             SELECT COUNT(*) FROM note_rows
             WHERE (?1 = '' OR instr(lower(
                        body || ' ' || owner_label || ' ' || owner_type || ' ' ||
                        COALESCE(updated_at, '')
                    ), lower(?1)) > 0)"
        }
        RecordKind::Citation => {
            "SELECT COUNT(*) FROM citations c
             LEFT JOIN sources s ON s.id = c.source_id
             WHERE (?1 = '' OR instr(lower(
                        COALESCE(s.title, '') || ' ' ||
                        COALESCE(c.page_or_reference, '') || ' ' ||
                        COALESCE(c.data_date, '') || ' ' ||
                        COALESCE(c.data_text, '') || ' ' ||
                        COALESCE(c.quality_source, '') || ' ' ||
                        COALESCE(c.quality_information, '') || ' ' ||
                        COALESCE(c.quality_evidence, '') || ' ' ||
                        COALESCE(c.quality_certainty, '') || ' ' ||
                        COALESCE((SELECT group_concat(
                            COALESCE(p.given_name, '') || ' ' || COALESCE(p.surname, '') || ' ' ||
                            COALESCE(h.given_name, '') || ' ' || COALESCE(h.surname, '') || ' ' ||
                            COALESCE(w.given_name, '') || ' ' || COALESCE(w.surname, '') || ' ' ||
                            e.event_type || ' ' || COALESCE(ft.label, '') || ' ' ||
                            COALESCE(e.date, '') || ' ' || COALESCE(pl.name, ''), ' ')
                            FROM citation_links cl
                            JOIN events e ON e.id = cl.event_id
                            LEFT JOIN people p ON p.id = e.person_id
                            LEFT JOIN families f ON f.id = e.family_id
                            LEFT JOIN people h ON h.id = f.husband_id
                            LEFT JOIN people w ON w.id = f.wife_id
                            LEFT JOIN fact_types ft ON ft.key = e.event_type
                            LEFT JOIN places pl ON pl.id = e.place_id
                            WHERE cl.citation_id = c.id), '')
                    ), lower(?1)) > 0)"
        }
    }
}

/// Builds a page request for a kind, with a sane default limit.
pub fn page_request(
    kind: RecordKind,
    filter: &str,
    after: Option<RecordCursor>,
) -> RecordPageRequest {
    RecordPageRequest {
        kind,
        filter: filter.to_string(),
        after,
        limit: 100,
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;
    use crate::db::{DbResult, init_db};

    fn setup() -> rusqlite::Result<Connection> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        init_db(&conn)?;
        conn.execute_batch(
            "INSERT INTO places (id, name, place_type) VALUES ('pl1', 'London', 'City');
             INSERT INTO sources (id, title, author) VALUES ('s1', 'Parish register', 'St Mary');
             INSERT INTO repositories (id, name, address) VALUES ('r1', 'Archive', 'London');
             INSERT INTO tasks (id, title, status, folder) VALUES ('t1', 'Find baptism', 'open', 'Research');
             INSERT INTO groups (id, name) VALUES ('g1', 'London families');
             INSERT INTO media (id, file_path, caption) VALUES ('m1', '/photos/ada.jpg', 'Ada portrait');
             INSERT INTO people (id, given_name, surname, gender) VALUES ('p1', 'Ada', 'King', 'F');
             INSERT INTO events (id, event_type, date, description, person_id)
             VALUES ('e1', 'BIRTH', '1 JAN 1900', 'Baptism note', 'p1');
             INSERT INTO notes (id, body, person_id)
             VALUES ('nt1', 'Research note', 'p1');
             INSERT INTO citations (id, source_id, page_or_reference, data_date)
             VALUES ('c1', 's1', '12', '1900');
             INSERT INTO citation_links (citation_id, event_id) VALUES ('c1', 'e1');",
        )?;
        Ok(conn)
    }

    fn request(kind: RecordKind) -> RecordPageRequest {
        page_request(kind, "", None)
    }

    #[test]
    fn every_kind_returns_a_compact_row() -> DbResult<()> {
        let conn = setup()?;
        for kind in RecordKind::ALL {
            let page = load_record_page(&conn, &request(kind))?;
            assert_eq!(page.total, 1, "{kind:?} total");
            assert_eq!(page.rows.len(), 1, "{kind:?} rows");
            assert!(!page.rows[0].title.is_empty(), "{kind:?} title");
        }
        let event = load_record_page(&conn, &request(RecordKind::Event))?;
        assert_eq!(event.rows[0].title, "Birth");
        assert!(event.rows[0].subtitle.contains("1900"));
        let place = load_record_page(&conn, &request(RecordKind::Place))?;
        assert_eq!(place.rows[0].title, "London");
        assert!(place.rows[0].detail.contains("events"));
        let note = load_record_page(&conn, &request(RecordKind::Note))?;
        assert_eq!(note.rows[0].title, "Research note");
        assert_eq!(note.rows[0].subtitle, "Ada King");
        assert!(!note.rows[0].detail.is_empty());
        let citation = load_record_page(&conn, &request(RecordKind::Citation))?;
        assert_eq!(citation.rows[0].title, "Parish register");
        assert!(citation.rows[0].subtitle.contains("12"));
        assert!(citation.rows[0].subtitle.contains("1900"));
        Ok(())
    }

    #[test]
    fn filters_citations_by_page_owner_and_quality() -> DbResult<()> {
        let conn = setup()?;
        let by_page = load_record_page(&conn, &page_request(RecordKind::Citation, "12", None))?;
        assert_eq!(by_page.total, 1);
        let by_owner = load_record_page(&conn, &page_request(RecordKind::Citation, "ada", None))?;
        assert_eq!(by_owner.total, 1);
        let by_event = load_record_page(&conn, &page_request(RecordKind::Citation, "birth", None))?;
        assert_eq!(by_event.total, 1);
        let missing =
            load_record_page(&conn, &page_request(RecordKind::Citation, "marriage", None))?;
        assert_eq!(missing.total, 0);
        Ok(())
    }

    #[test]
    fn filters_notes_by_body_and_owner() -> DbResult<()> {
        let conn = setup()?;
        let by_body = load_record_page(&conn, &page_request(RecordKind::Note, "research", None))?;
        assert_eq!(by_body.total, 1);
        let by_owner = load_record_page(&conn, &page_request(RecordKind::Note, "ada", None))?;
        assert_eq!(by_owner.total, 1);
        let by_kind = load_record_page(&conn, &page_request(RecordKind::Note, "person", None))?;
        assert_eq!(by_kind.total, 1);
        let missing = load_record_page(&conn, &page_request(RecordKind::Note, "parish", None))?;
        assert_eq!(missing.total, 0);
        Ok(())
    }

    #[test]
    fn filters_and_pages_places_by_rowid() -> DbResult<()> {
        let conn = setup()?;
        conn.execute_batch(
            "INSERT INTO places (id, name) VALUES ('pl2', 'Paris'), ('pl3', 'Londonderry');",
        )?;
        let first = load_record_page(
            &conn,
            &RecordPageRequest {
                kind: RecordKind::Place,
                filter: "Lond".to_string(),
                after: None,
                limit: 1,
            },
        )?;
        assert_eq!(first.total, 2);
        assert_eq!(first.rows[0].title, "London");
        let next = load_record_page(
            &conn,
            &RecordPageRequest {
                kind: RecordKind::Place,
                filter: "Lond".to_string(),
                after: first.next,
                limit: 1,
            },
        )?;
        assert_eq!(next.rows[0].title, "Londonderry");
        assert!(next.next.is_none());
        Ok(())
    }
}

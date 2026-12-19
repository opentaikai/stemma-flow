//! First-class plain-text notes attached to genealogical records.

use crate::db::{DbError, DbResult};
use crate::model::name::format_name;
use rusqlite::{Connection, OptionalExtension, Row, params};
use uuid::Uuid;

/// The record a note belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoteOwner {
    Person(String),
    Family(String),
    Event(String),
    Citation(String),
    Place(String),
}

/// The type of record a note is attached to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteOwnerKind {
    Person,
    Family,
    Event,
    Citation,
    Place,
}

impl NoteOwnerKind {
    pub const ALL: [Self; 5] = [
        Self::Person,
        Self::Family,
        Self::Event,
        Self::Citation,
        Self::Place,
    ];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Person => "notes.kind_person",
            Self::Family => "notes.kind_family",
            Self::Event => "notes.kind_event",
            Self::Citation => "notes.kind_citation",
            Self::Place => "notes.kind_place",
        }
    }
}

impl NoteOwner {
    pub fn kind(&self) -> NoteOwnerKind {
        match self {
            Self::Person(_) => NoteOwnerKind::Person,
            Self::Family(_) => NoteOwnerKind::Family,
            Self::Event(_) => NoteOwnerKind::Event,
            Self::Citation(_) => NoteOwnerKind::Citation,
            Self::Place(_) => NoteOwnerKind::Place,
        }
    }

    fn column(&self) -> &'static str {
        match self {
            Self::Person(_) => "person_id",
            Self::Family(_) => "family_id",
            Self::Event(_) => "event_id",
            Self::Citation(_) => "citation_id",
            Self::Place(_) => "place_id",
        }
    }

    pub fn id(&self) -> &str {
        match self {
            Self::Person(id)
            | Self::Family(id)
            | Self::Event(id)
            | Self::Citation(id)
            | Self::Place(id) => id,
        }
    }
}

/// One stored note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub id: String,
    pub body: String,
    pub created_at: String,
    pub updated_at: String,
}

/// One note row with its owning record for the global Notes view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoteListRow {
    pub id: String,
    pub body: String,
    pub owner: NoteOwner,
    pub owner_label: String,
    pub owner_detail: String,
    pub citation_source_id: Option<String>,
    pub private: bool,
    pub created_at: String,
    pub updated_at: String,
}

fn clean(body: &str) -> DbResult<&str> {
    let body = body.trim();
    if body.is_empty() {
        Err(DbError::validation("enter note text"))
    } else {
        Ok(body)
    }
}

/// Lists an owner's notes in stored order.
pub fn list_notes(conn: &Connection, owner: &NoteOwner) -> DbResult<Vec<Note>> {
    let sql = format!(
        "SELECT id, body, created_at, updated_at FROM notes
         WHERE {} = ?1 ORDER BY sort_order, rowid",
        owner.column()
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(params![owner.id()], |row| {
            Ok(Note {
                id: row.get(0)?,
                body: row.get(1)?,
                created_at: row.get(2)?,
                updated_at: row.get(3)?,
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

/// Lists every note in the tree with its owning record details.
pub fn list_all_notes(conn: &Connection, surname_first: bool) -> DbResult<Vec<NoteListRow>> {
    let mut stmt = conn.prepare(
        "SELECT n.id, n.body, n.created_at, n.updated_at,
                n.person_id, n.family_id, n.event_id, n.citation_id, n.place_id,
                p.name_prefix, p.given_name, p.middle_name, p.surname, p.name_suffix, p.private,
                h.name_prefix, h.given_name, h.middle_name, h.surname, h.name_suffix, h.private,
                w.name_prefix, w.given_name, w.middle_name, w.surname, w.name_suffix, w.private,
                e.private, COALESCE(ft.label, e.event_type), e.date,
                c.source_id, c.page_or_reference, s.title,
                pl.name, pl.place_type
         FROM notes n
         LEFT JOIN people p ON p.id = n.person_id
         LEFT JOIN families f ON f.id = n.family_id
         LEFT JOIN people h ON h.id = f.husband_id
         LEFT JOIN people w ON w.id = f.wife_id
         LEFT JOIN events e ON e.id = n.event_id
         LEFT JOIN fact_types ft ON ft.key = e.event_type
         LEFT JOIN citations c ON c.id = n.citation_id
         LEFT JOIN sources s ON s.id = c.source_id
         LEFT JOIN places pl ON pl.id = n.place_id
         ORDER BY n.rowid",
    )?;
    let rows = stmt
        .query_map([], |row| {
            let id: String = row.get(0)?;
            let body: String = row.get(1)?;
            let created_at: String = row.get(2)?;
            let updated_at: String = row.get(3)?;
            let person_id: Option<String> = row.get(4)?;
            let family_id: Option<String> = row.get(5)?;
            let event_id: Option<String> = row.get(6)?;
            let citation_id: Option<String> = row.get(7)?;
            let place_id: Option<String> = row.get(8)?;

            let (owner, owner_label, owner_detail, citation_source_id, private) =
                if let Some(person_id) = person_id {
                    let private = row
                        .get::<_, Option<i64>>(14)?
                        .is_some_and(|value| value != 0);
                    (
                        NoteOwner::Person(person_id),
                        row_name(row, 9, surname_first)?,
                        String::new(),
                        None,
                        private,
                    )
                } else if let Some(family_id) = family_id {
                    let husband = row_name(row, 15, surname_first)?;
                    let wife = row_name(row, 21, surname_first)?;
                    let label = match (husband.is_empty(), wife.is_empty()) {
                        (false, false) => format!("{husband} & {wife}"),
                        (false, true) => husband,
                        (true, false) => wife,
                        (true, true) => String::new(),
                    };
                    let husband_private = row
                        .get::<_, Option<i64>>(20)?
                        .is_some_and(|value| value != 0);
                    let wife_private = row
                        .get::<_, Option<i64>>(26)?
                        .is_some_and(|value| value != 0);
                    (
                        NoteOwner::Family(family_id),
                        label,
                        String::new(),
                        None,
                        husband_private || wife_private,
                    )
                } else if let Some(event_id) = event_id {
                    let label = row.get::<_, Option<String>>(28)?.unwrap_or_default();
                    let detail = row.get::<_, Option<String>>(29)?.unwrap_or_default();
                    let private = row
                        .get::<_, Option<i64>>(27)?
                        .is_some_and(|value| value != 0);
                    (NoteOwner::Event(event_id), label, detail, None, private)
                } else if let Some(citation_id) = citation_id {
                    let source_id: Option<String> = row.get(30)?;
                    let label = row.get::<_, Option<String>>(32)?.unwrap_or_default();
                    let detail = row.get::<_, Option<String>>(31)?.unwrap_or_default();
                    (
                        NoteOwner::Citation(citation_id),
                        label,
                        detail,
                        source_id,
                        false,
                    )
                } else {
                    let place_id = place_id.unwrap_or_default();
                    let label = row.get::<_, Option<String>>(33)?.unwrap_or_default();
                    let detail = row.get::<_, Option<String>>(34)?.unwrap_or_default();
                    (NoteOwner::Place(place_id), label, detail, None, false)
                };
            Ok(NoteListRow {
                id,
                body,
                owner,
                owner_label,
                owner_detail,
                citation_source_id,
                private,
                created_at,
                updated_at,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// Adds a note after the owner's existing notes.
pub fn add_note(conn: &Connection, owner: &NoteOwner, body: &str) -> DbResult<String> {
    let body = clean(body)?;
    let id = Uuid::new_v4().to_string();
    let column = owner.column();
    let sql = format!(
        "INSERT INTO notes (id, body, sort_order, {column})
         SELECT ?1, ?2, COALESCE(MAX(sort_order) + 1, 0), ?3
         FROM notes WHERE {column} = ?3"
    );
    conn.execute(&sql, params![id, body, owner.id()])?;
    Ok(id)
}

/// Replaces a note's text.
pub fn update_note(conn: &Connection, id: &str, body: &str) -> DbResult<()> {
    let body = clean(body)?;
    let changed = conn.execute(
        "UPDATE notes SET body = ?1, updated_at = datetime('now') WHERE id = ?2",
        params![body, id],
    )?;
    if changed == 0 {
        return Err(DbError::not_found("note", id));
    }
    Ok(())
}

/// Deletes one note.
pub fn delete_note(conn: &Connection, id: &str) -> DbResult<()> {
    let changed = conn.execute("DELETE FROM notes WHERE id = ?1", params![id])?;
    if changed == 0 {
        return Err(DbError::not_found("note", id));
    }
    Ok(())
}

/// Counts an owner's notes.
pub fn note_count(conn: &Connection, owner: &NoteOwner) -> DbResult<i64> {
    let sql = format!("SELECT COUNT(*) FROM notes WHERE {} = ?1", owner.column());
    conn.query_row(&sql, params![owner.id()], |row| row.get(0))
        .optional()?
        .ok_or_else(|| DbError::validation("note count unavailable"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_db;

    fn connection() -> Connection {
        let conn = Connection::open_in_memory().expect("database opens");
        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .expect("pragma");
        init_db(&conn).expect("schema");
        conn.execute(
            "INSERT INTO people (id, given_name, surname, gender) VALUES ('p1', 'Ada', 'King', 'F')",
            [],
        )
        .expect("person");
        conn
    }

    #[test]
    fn adds_lists_updates_and_deletes_notes_in_order() {
        let conn = connection();
        let owner = NoteOwner::Person("p1".to_string());
        let first = add_note(&conn, &owner, "  First note  ").expect("first");
        add_note(&conn, &owner, "Second note").expect("second");

        let notes = list_notes(&conn, &owner).expect("list");
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[0].body, "First note");
        assert_eq!(notes[1].body, "Second note");

        update_note(&conn, &first, "Edited").expect("update");
        let notes = list_notes(&conn, &owner).expect("list");
        assert_eq!(notes[0].body, "Edited");

        delete_note(&conn, &first).expect("delete");
        assert_eq!(list_notes(&conn, &owner).expect("list").len(), 1);
        assert!(add_note(&conn, &owner, "   ").is_err(), "blank rejected");
    }

    #[test]
    fn every_owner_type_is_supported_and_cascades() {
        let conn = connection();
        conn.execute(
            "INSERT INTO sources (id, title) VALUES ('s1', 'Source')",
            [],
        )
        .expect("source");
        conn.execute("INSERT INTO families (id) VALUES ('f1')", [])
            .expect("family");
        conn.execute(
            "INSERT INTO events (id, event_type, person_id) VALUES ('e1', 'BIRTH', 'p1')",
            [],
        )
        .expect("event");
        conn.execute(
            "INSERT INTO citations (id, source_id) VALUES ('c1', 's1')",
            [],
        )
        .expect("citation");
        conn.execute(
            "INSERT INTO places (id, name) VALUES ('pl1', 'Uppsala')",
            [],
        )
        .expect("place");

        for owner in [
            NoteOwner::Person("p1".to_string()),
            NoteOwner::Family("f1".to_string()),
            NoteOwner::Event("e1".to_string()),
            NoteOwner::Citation("c1".to_string()),
            NoteOwner::Place("pl1".to_string()),
        ] {
            add_note(&conn, &owner, "Note").expect("owner accepts note");
            assert_eq!(note_count(&conn, &owner).expect("count"), 1);
        }

        conn.execute("DELETE FROM people WHERE id = 'p1'", [])
            .expect("delete person");
        assert!(
            list_notes(&conn, &NoteOwner::Person("p1".to_string()))
                .expect("list")
                .is_empty()
        );
        assert!(
            list_notes(&conn, &NoteOwner::Event("e1".to_string()))
                .expect("event notes")
                .is_empty(),
            "events cascade with their person"
        );
        conn.execute("DELETE FROM families WHERE id = 'f1'", [])
            .expect("delete family");
        conn.execute("DELETE FROM places WHERE id = 'pl1'", [])
            .expect("delete place");
        conn.execute("DELETE FROM sources WHERE id = 's1'", [])
            .expect("delete source");
        for owner in [
            NoteOwner::Family("f1".to_string()),
            NoteOwner::Citation("c1".to_string()),
            NoteOwner::Place("pl1".to_string()),
        ] {
            assert!(
                list_notes(&conn, &owner).expect("list").is_empty(),
                "{owner:?} cascades"
            );
        }
    }

    #[test]
    fn lists_all_notes_with_owner_details_privacy_and_surname_order() {
        let conn = connection();
        conn.execute_batch(
            "INSERT INTO people (id, given_name, surname, gender)
                 VALUES ('p2', 'Grace', 'Hopper', 'F');
             UPDATE people SET private = 1 WHERE id = 'p1';
             INSERT INTO families (id, husband_id, wife_id) VALUES ('f1', 'p1', 'p2');
             INSERT INTO sources (id, title) VALUES ('s1', 'Parish register');
             INSERT INTO events (id, event_type, date, person_id, private)
                 VALUES ('e1', 'BIRTH', '1900', 'p1', 1);
             INSERT INTO citations (id, source_id, page_or_reference)
                 VALUES ('c1', 's1', 'p. 4');
             INSERT INTO places (id, name, place_type) VALUES ('pl1', 'Uppsala', 'City');",
        )
        .expect("owners");
        for owner in [
            NoteOwner::Person("p1".to_string()),
            NoteOwner::Family("f1".to_string()),
            NoteOwner::Event("e1".to_string()),
            NoteOwner::Citation("c1".to_string()),
            NoteOwner::Place("pl1".to_string()),
        ] {
            add_note(&conn, &owner, "Body").expect("note");
        }

        let rows = list_all_notes(&conn, false).expect("all notes");
        assert_eq!(rows.len(), 5);
        assert_eq!(rows[0].owner_label, "Ada King");
        assert!(rows[0].private);
        assert_eq!(rows[1].owner_label, "Ada King & Grace Hopper");
        assert!(rows[1].private);
        assert_eq!(rows[2].owner_label, "Birth");
        assert_eq!(rows[2].owner_detail, "1900");
        assert!(rows[2].private);
        assert_eq!(rows[3].owner_label, "Parish register");
        assert_eq!(rows[3].owner_detail, "p. 4");
        assert_eq!(rows[3].citation_source_id.as_deref(), Some("s1"));
        assert!(!rows[3].private);
        assert_eq!(rows[4].owner_label, "Uppsala");
        assert_eq!(rows[4].owner_detail, "City");

        let surname_first = list_all_notes(&conn, true).expect("all notes");
        assert_eq!(surname_first[0].owner_label, "King, Ada");
        assert_eq!(surname_first[1].owner_label, "King, Ada & Hopper, Grace");
    }
}

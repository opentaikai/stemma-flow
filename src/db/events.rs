//! Event loading, editing and comparison.

use rusqlite::{Connection, OptionalExtension, params};

use crate::db::{DbError, DbResult};
use crate::model::date;

/// An event loaded for editing from the place list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceEventRecord {
    pub id: String,
    pub event_type: String,
    pub event_label: String,
    pub date: Option<String>,
    pub place_id: Option<String>,
    pub place_name: Option<String>,
    pub description: Option<String>,
    pub private: bool,
    pub person_id: Option<String>,
    pub family_id: Option<String>,
}

/// One event attached to a person, used by the event comparison tool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonEventRow {
    pub event_id: String,
    pub event_type: String,
    pub label: String,
    pub date: Option<String>,
    pub place: Option<String>,
    pub value: Option<String>,
    pub role: Option<String>,
    pub private: bool,
}

/// One event row for the global Events view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventListRow {
    pub event_id: String,
    pub event_type: String,
    pub label: String,
    pub category: Option<String>,
    pub date: Option<String>,
    pub place_id: Option<String>,
    pub place: Option<String>,
    pub value: Option<String>,
    pub private: bool,
    pub person_id: Option<String>,
    pub family_id: Option<String>,
    pub husband_id: Option<String>,
    pub wife_id: Option<String>,
    pub temple: Option<String>,
    pub lds_status: Option<String>,
}

/// The editable fields of a place event.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlaceEventDraft {
    pub id: String,
    pub date: String,
    pub description: String,
    pub private: bool,
}

/// Loads one event with its fact label and place name.
pub fn load_event(conn: &Connection, event_id: &str) -> DbResult<Option<PlaceEventRecord>> {
    let record = conn
        .query_row(
            "SELECT e.id, e.event_type, COALESCE(ft.label, e.event_type), e.date,
                e.place_id, pl.name, e.description, e.private,
                e.person_id, e.family_id
         FROM events e
         LEFT JOIN fact_types ft ON ft.key = e.event_type
         LEFT JOIN places pl ON pl.id = e.place_id
         WHERE e.id = ?1",
            params![event_id],
            |row| {
                Ok(PlaceEventRecord {
                    id: row.get(0)?,
                    event_type: row.get(1)?,
                    event_label: row.get(2)?,
                    date: row.get(3)?,
                    place_id: row.get(4)?,
                    place_name: row.get(5)?,
                    description: row.get(6)?,
                    private: row.get::<_, i64>(7)? != 0,
                    person_id: row.get(8)?,
                    family_id: row.get(9)?,
                })
            },
        )
        .optional()?;
    Ok(record)
}

/// Lists every event a person is connected to: their own events, family
/// events where they are a spouse, and events where they are a participant.
pub fn list_person_events(conn: &Connection, person_id: &str) -> DbResult<Vec<PersonEventRow>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT e.id, e.event_type, COALESCE(ft.label, e.event_type),
                e.date, pl.name, e.description,
                CASE WHEN e.person_id = ?1 THEN NULL
                     ELSE COALESCE(r.label, ep.role_key) END,
                e.private
         FROM events e
         LEFT JOIN fact_types ft ON ft.key = e.event_type
         LEFT JOIN places pl ON pl.id = e.place_id
         LEFT JOIN event_participants ep
                ON ep.event_id = e.id AND ep.person_id = ?1
         LEFT JOIN fact_type_roles r
                ON r.fact_type_key = e.event_type AND r.role_key = ep.role_key
         WHERE e.person_id = ?1
            OR (ep.person_id = ?1 AND (e.person_id IS NULL OR e.person_id <> ?1))
            OR e.family_id IN (
                SELECT id FROM families WHERE husband_id = ?1 OR wife_id = ?1
            )
         ORDER BY e.event_type, e.date, e.id",
    )?;
    let rows = stmt
        .query_map(params![person_id], |row| {
            Ok(PersonEventRow {
                event_id: row.get(0)?,
                event_type: row.get(1)?,
                label: row.get(2)?,
                date: row.get(3)?,
                place: row.get(4)?,
                value: row.get(5)?,
                role: row.get(6)?,
                private: row.get::<_, i64>(7)? != 0,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// Lists every event in the tree for the global Events view.
pub fn list_events(conn: &Connection) -> DbResult<Vec<EventListRow>> {
    let mut stmt = conn.prepare(
        "SELECT e.id, e.event_type, COALESCE(ft.label, e.event_type), ft.category,
                e.date, e.place_id, pl.name, e.description, e.private,
                e.person_id, e.family_id, f.husband_id, f.wife_id,
                e.temple, e.lds_status
         FROM events e
         LEFT JOIN fact_types ft ON ft.key = e.event_type
         LEFT JOIN places pl ON pl.id = e.place_id
         LEFT JOIN families f ON f.id = e.family_id
         ORDER BY e.rowid",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok(EventListRow {
                event_id: row.get(0)?,
                event_type: row.get(1)?,
                label: row.get(2)?,
                category: row.get(3)?,
                date: row.get(4)?,
                place_id: row.get(5)?,
                place: row.get(6)?,
                value: row.get(7)?,
                private: row.get::<_, i64>(8)? != 0,
                person_id: row.get(9)?,
                family_id: row.get(10)?,
                husband_id: row.get(11)?,
                wife_id: row.get(12)?,
                temple: row.get(13)?,
                lds_status: row.get(14)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// Updates the editable event fields; an empty date or description clears it.
pub fn save_event(conn: &Connection, draft: &PlaceEventDraft) -> DbResult<()> {
    let date = match draft.date.trim() {
        "" => None,
        text => {
            Some(date::canonicalize(text).map_err(|error| DbError::validation(error.to_string()))?)
        }
    };
    let description = draft.description.trim();
    let description = if description.is_empty() {
        None
    } else {
        Some(description)
    };
    let changed = conn.execute(
        "UPDATE events SET date = ?1, description = ?2, private = ?3 WHERE id = ?4",
        params![date, description, draft.private as i64, draft.id],
    )?;
    if changed == 0 {
        return Err(DbError::not_found("event", draft.id.clone()));
    }
    Ok(())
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
        conn.execute_batch(
            "INSERT INTO people (id, given_name, surname, gender)
             VALUES ('p1', 'Ada', 'King', 'F');
             INSERT INTO places (id, name) VALUES ('pl1', 'Uppsala, Sweden');
             INSERT INTO events (id, event_type, date, place_id, description, private, person_id)
             VALUES ('e1', 'CENSUS', '12 jan 1850', 'pl1', 'First census', 1, 'p1');",
        )
        .expect("event fixtures");
        conn
    }

    #[test]
    fn loads_event_with_its_label_and_place() {
        let conn = connection();
        let record = load_event(&conn, "e1")
            .expect("load succeeds")
            .expect("event exists");
        assert_eq!(record.id, "e1");
        assert_eq!(record.event_type, "CENSUS");
        assert_eq!(record.event_label, "Census");
        assert_eq!(record.date.as_deref(), Some("12 jan 1850"));
        assert_eq!(record.place_id.as_deref(), Some("pl1"));
        assert_eq!(record.place_name.as_deref(), Some("Uppsala, Sweden"));
        assert_eq!(record.description.as_deref(), Some("First census"));
        assert!(record.private);
        assert_eq!(record.person_id.as_deref(), Some("p1"));
        assert_eq!(record.family_id, None);
    }

    #[test]
    fn lists_own_family_and_participant_events() {
        let conn = connection();
        conn.execute_batch(
            "INSERT INTO people (id, given_name, surname, gender)
             VALUES ('p2', 'Otto', 'King', 'M'),
                    ('p3', 'Bo', 'King', 'M');
             INSERT INTO families (id, husband_id, wife_id)
             VALUES ('f1', 'p1', 'p2');
             INSERT INTO events
                (id, event_type, date, place_id, description, private, person_id, family_id)
             VALUES ('e2', 'MARRIAGE', '1850', 'pl1', 'Wedding', 0, NULL, 'f1'),
                    ('e3', 'CENSUS', '1851', 'pl1', 'Household', 1, 'p2', NULL),
                    ('e4', 'OCCUPATION', '1852', NULL, 'Unrelated', 0, 'p3', NULL);
             INSERT INTO event_participants (event_id, person_id, role_key)
             VALUES ('e2', 'p1', 'WITNESS'),
                    ('e3', 'p1', 'WITNESS');",
        )
        .expect("comparison fixtures");

        let events = list_person_events(&conn, "p1").expect("events list");
        assert_eq!(events.len(), 3, "own, family and participant events");
        let marriage = events
            .iter()
            .find(|event| event.event_id == "e2")
            .expect("marriage event");
        assert_eq!(marriage.event_type, "MARRIAGE");
        assert_eq!(marriage.role.as_deref(), Some("WITNESS"));
        let census = events
            .iter()
            .find(|event| event.event_id == "e3")
            .expect("census event");
        assert_eq!(census.role.as_deref(), Some("WITNESS"));
        assert!(census.private);
        assert!(
            events.iter().all(|event| event.event_id != "e4"),
            "unrelated events are excluded"
        );
        assert!(
            list_person_events(&conn, "missing")
                .expect("empty")
                .is_empty()
        );
    }

    #[test]
    fn lists_all_events_for_the_global_view() {
        let conn = connection();
        conn.execute_batch(
            "INSERT INTO people (id, given_name, surname, gender)
             VALUES ('p2', 'Otto', 'King', 'M');
             INSERT INTO families (id, husband_id, wife_id)
             VALUES ('f1', 'p2', 'p1');
             INSERT INTO events
                (id, event_type, date, place_id, description, private, person_id, family_id)
             VALUES ('e2', 'MARRIAGE', '1850', 'pl1', 'Wedding', 0, NULL, 'f1'),
                    ('e3', 'BAPTISM_LDS', '1900', 'pl1', NULL, 0, 'p1', NULL);
             UPDATE events SET temple = 'SLAKE', lds_status = 'COMPLETED' WHERE id = 'e3';",
        )
        .expect("global event fixtures");

        let events = list_events(&conn).expect("events list");
        assert_eq!(events.len(), 3);
        let census = events
            .iter()
            .find(|event| event.event_id == "e1")
            .expect("census event");
        assert_eq!(census.category.as_deref(), Some("Census"));
        assert_eq!(census.place.as_deref(), Some("Uppsala, Sweden"));
        assert!(census.private);
        let marriage = events
            .iter()
            .find(|event| event.event_id == "e2")
            .expect("marriage event");
        assert_eq!(marriage.category.as_deref(), Some("Family"));
        assert_eq!(marriage.family_id.as_deref(), Some("f1"));
        assert_eq!(marriage.husband_id.as_deref(), Some("p2"));
        assert_eq!(marriage.wife_id.as_deref(), Some("p1"));
        let baptism = events
            .iter()
            .find(|event| event.event_id == "e3")
            .expect("baptism event");
        assert_eq!(baptism.category.as_deref(), Some("LDS"));
        assert_eq!(baptism.temple.as_deref(), Some("SLAKE"));
        assert_eq!(baptism.lds_status.as_deref(), Some("COMPLETED"));
    }

    #[test]
    fn missing_events_load_as_none() {
        let conn = connection();
        assert!(load_event(&conn, "nope").expect("load succeeds").is_none());
    }

    #[test]
    fn saves_canonical_date_description_and_privacy() {
        let conn = connection();
        save_event(
            &conn,
            &PlaceEventDraft {
                id: "e1".to_string(),
                date: "  3 mar 1851  ".to_string(),
                description: "  Moved into the parish  ".to_string(),
                private: false,
            },
        )
        .expect("event saves");

        let record = load_event(&conn, "e1")
            .expect("load succeeds")
            .expect("event exists");
        assert_eq!(record.date.as_deref(), Some("3 MAR 1851"));
        assert_eq!(record.description.as_deref(), Some("Moved into the parish"));
        assert!(!record.private);
    }

    #[test]
    fn blank_fields_clear_the_columns() {
        let conn = connection();
        save_event(
            &conn,
            &PlaceEventDraft {
                id: "e1".to_string(),
                date: "   ".to_string(),
                description: String::new(),
                private: true,
            },
        )
        .expect("event saves");

        let record = load_event(&conn, "e1")
            .expect("load succeeds")
            .expect("event exists");
        assert_eq!(record.date, None);
        assert_eq!(record.description, None);
        assert!(record.private);
        assert_eq!(
            record.place_id.as_deref(),
            Some("pl1"),
            "place is unchanged"
        );
    }

    #[test]
    fn rejects_invalid_dates_and_unknown_events() {
        let conn = connection();
        let error = save_event(
            &conn,
            &PlaceEventDraft {
                id: "e1".to_string(),
                date: "not a date".to_string(),
                description: String::new(),
                private: false,
            },
        )
        .expect_err("invalid date is rejected");
        assert!(matches!(error, DbError::Validation(_)));
        assert!(
            !error.to_string().is_empty(),
            "invalid date reports an error"
        );

        let error = save_event(
            &conn,
            &PlaceEventDraft {
                id: "missing".to_string(),
                date: "1850".to_string(),
                description: String::new(),
                private: false,
            },
        )
        .expect_err("unknown event is rejected");
        assert!(matches!(error, DbError::NotFound { .. }));
        assert!(error.to_string().contains("missing"));

        let record = load_event(&conn, "e1")
            .expect("load succeeds")
            .expect("event exists");
        assert_eq!(
            record.date.as_deref(),
            Some("12 jan 1850"),
            "a failed save leaves the event unchanged"
        );
    }
}

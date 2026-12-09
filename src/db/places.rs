//! Place authority persistence.

use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, params};
use uuid::Uuid;

use crate::db::{DbError, DbResult};

/// One place row with its event usage count.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlaceSummary {
    pub id: String,
    pub name: String,
    pub place_type: Option<String>,
    pub parent_place_id: Option<String>,
    pub parent_name: Option<String>,
    pub date: Option<String>,
    pub alternate_names: Vec<String>,
    pub notes: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub event_count: i64,
}

/// A stored place loaded for editing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlaceRecord {
    pub id: String,
    pub name: String,
    pub place_type: Option<String>,
    pub parent_place_id: Option<String>,
    pub date: Option<String>,
    pub names: Vec<PlaceNameRecord>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
}

/// One alternate name for a place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceNameRecord {
    pub id: String,
    pub name: String,
    pub name_type: Option<String>,
    pub date: Option<String>,
    pub language: Option<String>,
    pub sort_order: i64,
}

/// An editable alternate place name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlaceNameDraft {
    pub id: Option<String>,
    pub name: String,
    pub name_type: String,
    pub date: String,
    pub language: String,
}

/// One event that uses a place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceUsage {
    pub event_id: String,
    pub event_type: String,
    pub event_label: String,
    pub date: Option<String>,
    pub person_id: Option<String>,
    pub person_name: Option<String>,
    pub family_id: Option<String>,
    pub husband_id: Option<String>,
    pub husband_name: Option<String>,
    pub wife_id: Option<String>,
    pub wife_name: Option<String>,
}

/// An editable place draft.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlaceDraft {
    pub id: Option<String>,
    pub name: String,
    pub place_type: String,
    pub parent_place_id: Option<String>,
    pub date: String,
    pub names: Vec<PlaceNameDraft>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
}

fn clean(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Lists places with their event counts and hierarchy metadata.
pub fn list_places(conn: &Connection) -> DbResult<Vec<PlaceSummary>> {
    let mut stmt = conn.prepare(
        "SELECT p.id, p.name, p.place_type, p.parent_place_id, parent.name, p.date,
                    (SELECT group_concat(body, char(10))
                     FROM (SELECT body FROM notes WHERE place_id = p.id
                           ORDER BY sort_order, rowid)),
                    p.latitude, p.longitude,
                    (SELECT COUNT(*) FROM events e WHERE e.place_id = p.id)
             FROM places p
             LEFT JOIN places parent ON parent.id = p.parent_place_id
             ORDER BY p.name COLLATE NOCASE, p.rowid",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok(PlaceSummary {
                id: row.get(0)?,
                name: row.get(1)?,
                place_type: row.get(2)?,
                parent_place_id: row.get(3)?,
                parent_name: row.get(4)?,
                date: row.get(5)?,
                alternate_names: Vec::new(),
                notes: row.get(6)?,
                latitude: row.get(7)?,
                longitude: row.get(8)?,
                event_count: row.get(9)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    let mut names_by_place: HashMap<String, Vec<String>> = HashMap::new();
    let mut stmt = conn
        .prepare("SELECT place_id, name FROM place_names ORDER BY place_id, sort_order, rowid")?;
    let names = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    for row in names {
        let (place_id, name) = row?;
        names_by_place.entry(place_id).or_default().push(name);
    }
    Ok(rows
        .into_iter()
        .map(|mut place| {
            place.alternate_names = names_by_place.remove(&place.id).unwrap_or_default();
            place
        })
        .collect())
}

/// Loads one place for editing.
pub fn load_place(conn: &Connection, id: &str) -> DbResult<Option<PlaceRecord>> {
    let record = conn
        .query_row(
            "SELECT id, name, place_type, parent_place_id, date, latitude, longitude
             FROM places WHERE id = ?1",
            params![id],
            |row| {
                Ok(PlaceRecord {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    place_type: row.get(2)?,
                    parent_place_id: row.get(3)?,
                    date: row.get(4)?,
                    names: Vec::new(),
                    latitude: row.get(5)?,
                    longitude: row.get(6)?,
                })
            },
        )
        .optional()?;
    let Some(mut record) = record else {
        return Ok(None);
    };
    record.names = load_place_names(conn, id)?;
    Ok(Some(record))
}

fn load_place_names(conn: &Connection, place_id: &str) -> DbResult<Vec<PlaceNameRecord>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, name_type, date, language, sort_order
         FROM place_names WHERE place_id = ?1 ORDER BY sort_order, rowid",
    )?;
    let rows = stmt.query_map(params![place_id], |row| {
        Ok(PlaceNameRecord {
            id: row.get(0)?,
            name: row.get(1)?,
            name_type: row.get(2)?,
            date: row.get(3)?,
            language: row.get(4)?,
            sort_order: row.get(5)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

/// Lists every event that uses a place, with person and couple names.
pub fn list_place_usage(
    conn: &Connection,
    place_id: &str,
    surname_first: bool,
) -> DbResult<Vec<PlaceUsage>> {
    let mut stmt = conn.prepare(
        "SELECT e.id, e.event_type, COALESCE(ft.label, e.event_type), e.date,
                    e.person_id, p.name_prefix, p.given_name, p.middle_name,
                    p.surname, p.name_suffix,
                    e.family_id,
                    f.husband_id, h.name_prefix, h.given_name, h.middle_name,
                    h.surname, h.name_suffix,
                    f.wife_id, w.name_prefix, w.given_name, w.middle_name,
                    w.surname, w.name_suffix
             FROM events e
             LEFT JOIN fact_types ft ON ft.key = e.event_type
             LEFT JOIN people p ON p.id = e.person_id
             LEFT JOIN families f ON f.id = e.family_id
             LEFT JOIN people h ON h.id = f.husband_id
             LEFT JOIN people w ON w.id = f.wife_id
             WHERE e.place_id = ?1
             ORDER BY e.event_type, e.date, e.rowid",
    )?;
    let rows = stmt
        .query_map(params![place_id], |row| {
            Ok(PlaceUsage {
                event_id: row.get(0)?,
                event_type: row.get(1)?,
                event_label: row.get(2)?,
                date: row.get(3)?,
                person_id: row.get(4)?,
                person_name: display_name(
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                    row.get(8)?,
                    row.get(9)?,
                    surname_first,
                ),
                family_id: row.get(10)?,
                husband_id: row.get(11)?,
                husband_name: display_name(
                    row.get(12)?,
                    row.get(13)?,
                    row.get(14)?,
                    row.get(15)?,
                    row.get(16)?,
                    surname_first,
                ),
                wife_id: row.get(17)?,
                wife_name: display_name(
                    row.get(18)?,
                    row.get(19)?,
                    row.get(20)?,
                    row.get(21)?,
                    row.get(22)?,
                    surname_first,
                ),
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

fn display_name(
    prefix: Option<String>,
    given: Option<String>,
    middle: Option<String>,
    surname: Option<String>,
    suffix: Option<String>,
    surname_first: bool,
) -> Option<String> {
    let name = crate::model::name::format_name(
        prefix.as_deref().unwrap_or(""),
        given.as_deref().unwrap_or(""),
        middle.as_deref().unwrap_or(""),
        surname.as_deref().unwrap_or(""),
        suffix.as_deref().unwrap_or(""),
        surname_first,
    );
    if name.is_empty() { None } else { Some(name) }
}

/// Inserts or updates a place.
pub fn save_place(conn: &mut Connection, draft: &PlaceDraft) -> DbResult<String> {
    let name = clean(&draft.name).ok_or_else(|| DbError::validation("Place name is required"))?;
    if let Some(latitude) = draft.latitude
        && (!latitude.is_finite() || !(-90.0..=90.0).contains(&latitude))
    {
        return Err(DbError::validation("Latitude must be between -90 and 90"));
    }
    if let Some(longitude) = draft.longitude
        && (!longitude.is_finite() || !(-180.0..=180.0).contains(&longitude))
    {
        return Err(DbError::validation(
            "Longitude must be between -180 and 180",
        ));
    }
    let place_type = clean(&draft.place_type);
    let date = canonical_optional(&draft.date, "Place date")?;
    let id = draft
        .id
        .clone()
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    let tx = super::write_transaction(conn)?;

    if let Some(parent_id) = draft.parent_place_id.as_deref() {
        if parent_id == id {
            return Err(DbError::validation("a place cannot enclose itself"));
        }
        let exists: Option<i64> = tx
            .query_row(
                "SELECT 1 FROM places WHERE id = ?1",
                params![parent_id],
                |row| row.get(0),
            )
            .optional()?;
        if exists.is_none() {
            return Err(DbError::not_found("place", parent_id));
        }
        if is_place_descendant(&tx, &id, parent_id)? {
            return Err(DbError::conflict(
                "a place cannot be enclosed by one of its descendants",
            ));
        }
    }

    let duplicate: Option<String> = tx
        .query_row(
            "SELECT id FROM places WHERE name = ?1",
            params![name],
            |row| row.get(0),
        )
        .optional()?;
    if let Some(existing_id) = duplicate
        && existing_id != id
    {
        return Err(DbError::conflict("A place with this name already exists"));
    }

    let changed = tx.execute(
        "UPDATE places SET name = ?1, place_type = ?2, parent_place_id = ?3,
                date = ?4, latitude = ?5, longitude = ?6,
                updated_at = datetime('now')
             WHERE id = ?7",
        params![
            name,
            place_type,
            draft.parent_place_id.as_deref(),
            date,
            draft.latitude,
            draft.longitude,
            id
        ],
    )?;
    if changed == 0 {
        tx.execute(
            "INSERT INTO places
             (id, name, place_type, parent_place_id, date, latitude, longitude)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                id,
                name,
                place_type,
                draft.parent_place_id.as_deref(),
                date,
                draft.latitude,
                draft.longitude
            ],
        )?;
    }

    tx.execute("DELETE FROM place_names WHERE place_id = ?1", params![id])?;
    let mut sort_order = 0i64;
    for alternate in &draft.names {
        let Some(alternate_name) = clean(&alternate.name) else {
            continue;
        };
        tx.execute(
            "INSERT INTO place_names
             (id, place_id, name, name_type, date, language, sort_order)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                Uuid::new_v4().to_string(),
                id,
                alternate_name,
                clean(&alternate.name_type),
                canonical_optional(&alternate.date, "Alternate name date")?,
                clean(&alternate.language),
                sort_order
            ],
        )?;
        sort_order += 1;
    }

    tx.commit()?;
    Ok(id)
}

fn canonical_optional(value: &str, label: &str) -> DbResult<Option<String>> {
    let value = value.trim();
    if value.is_empty() {
        return Ok(None);
    }
    crate::model::date::canonicalize(value)
        .map(Some)
        .map_err(|error| DbError::validation(format!("{label}: {error}")))
}

/// Whether `candidate_id` is `ancestor_id` or one of its descendants.
fn is_place_descendant(conn: &Connection, ancestor_id: &str, candidate_id: &str) -> DbResult<bool> {
    let mut current = Some(candidate_id.to_string());
    let mut seen = HashSet::new();
    while let Some(place_id) = current {
        if place_id == ancestor_id {
            return Ok(true);
        }
        if !seen.insert(place_id.clone()) {
            return Ok(false);
        }
        current = conn
            .query_row(
                "SELECT parent_place_id FROM places WHERE id = ?1",
                params![place_id],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten();
    }
    Ok(false)
}

/// Updates a place's decimal-degree coordinates.
pub fn set_coordinates(
    conn: &Connection,
    place_id: &str,
    latitude: f64,
    longitude: f64,
) -> DbResult<()> {
    if !latitude.is_finite() || !(-90.0..=90.0).contains(&latitude) {
        return Err(DbError::validation("Latitude must be between -90 and 90"));
    }
    if !longitude.is_finite() || !(-180.0..=180.0).contains(&longitude) {
        return Err(DbError::validation(
            "Longitude must be between -180 and 180",
        ));
    }
    let changed = conn.execute(
        "UPDATE places
             SET latitude = ?1, longitude = ?2, updated_at = datetime('now')
             WHERE id = ?3",
        params![latitude, longitude, place_id],
    )?;
    if changed == 0 {
        return Err(DbError::not_found("place", place_id));
    }
    Ok(())
}

/// Lists the places linked to any of `person_ids` through person, witness or
/// spouse-family events.
pub fn place_ids_for_people(conn: &Connection, person_ids: &[String]) -> DbResult<HashSet<String>> {
    const CHUNK: usize = 200;
    let mut place_ids = HashSet::new();
    for chunk in person_ids.chunks(CHUNK) {
        let placeholders = vec!["?"; chunk.len()].join(",");
        let sql = format!(
            "SELECT DISTINCT place_id FROM events
             WHERE place_id IS NOT NULL AND person_id IN ({placeholders})
             UNION
             SELECT DISTINCT e.place_id FROM events e
             JOIN event_participants ep ON ep.event_id = e.id
             WHERE e.place_id IS NOT NULL AND ep.person_id IN ({placeholders})
             UNION
             SELECT DISTINCT e.place_id FROM events e
             JOIN families f ON f.id = e.family_id
             WHERE e.place_id IS NOT NULL
               AND (f.husband_id IN ({placeholders}) OR f.wife_id IN ({placeholders}))"
        );
        let mut values: Vec<String> = Vec::with_capacity(chunk.len() * 4);
        for _ in 0..4 {
            values.extend(chunk.iter().cloned());
        }
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(rusqlite::params_from_iter(values), |row| {
            row.get::<_, String>(0)
        })?;
        for row in rows {
            place_ids.insert(row?);
        }
    }
    Ok(place_ids)
}

/// Deletes a place; events lose their place and place links cascade.
pub fn delete_place(conn: &mut Connection, id: &str) -> DbResult<()> {
    let changed = conn.execute("DELETE FROM places WHERE id = ?1", params![id])?;
    if changed == 0 {
        return Err(DbError::not_found("place", id));
    }
    Ok(())
}

/// Reverses comma-separated place components for read-only display.
pub fn reverse_name(name: &str) -> String {
    name.split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .rev()
        .collect::<Vec<_>>()
        .join(", ")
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

    fn person_and_event(conn: &Connection, place_id: &str) -> String {
        conn.execute(
            "INSERT INTO people (id, given_name, surname, gender)
             VALUES ('p1', 'Ada', 'King', 'F')",
            [],
        )
        .expect("person insert");
        conn.execute(
            "INSERT INTO events (id, event_type, place_id, person_id)
             VALUES ('e1', 'BIRTH', ?1, 'p1')",
            params![place_id],
        )
        .expect("event insert");
        "e1".to_string()
    }

    #[test]
    fn saves_hierarchy_type_dates_and_alternate_names() {
        let mut conn = connection();
        let parent = save_place(
            &mut conn,
            &PlaceDraft {
                name: "Sweden".to_string(),
                place_type: "Country".to_string(),
                date: "1900".to_string(),
                ..PlaceDraft::default()
            },
        )
        .expect("parent saves");
        let child = save_place(
            &mut conn,
            &PlaceDraft {
                name: "Uppsala, Sweden".to_string(),
                place_type: "City".to_string(),
                parent_place_id: Some(parent.clone()),
                date: "1950".to_string(),
                names: vec![PlaceNameDraft {
                    name: "Uppsala socken".to_string(),
                    name_type: "Historical".to_string(),
                    date: "1800".to_string(),
                    language: "sv".to_string(),
                    ..PlaceNameDraft::default()
                }],
                ..PlaceDraft::default()
            },
        )
        .expect("child saves");

        let record = load_place(&conn, &child)
            .expect("place loads")
            .expect("place exists");
        assert_eq!(record.place_type.as_deref(), Some("City"));
        assert_eq!(record.parent_place_id.as_deref(), Some(parent.as_str()));
        assert_eq!(record.date.as_deref(), Some("1950"));
        assert_eq!(record.names.len(), 1);
        assert_eq!(record.names[0].name, "Uppsala socken");
        assert_eq!(record.names[0].name_type.as_deref(), Some("Historical"));
        assert_eq!(record.names[0].date.as_deref(), Some("1800"));
        assert_eq!(record.names[0].language.as_deref(), Some("sv"));

        let places = list_places(&conn).expect("places list");
        let summary = places
            .iter()
            .find(|place| place.id == child)
            .expect("child summary");
        assert_eq!(summary.parent_name.as_deref(), Some("Sweden"));
        assert_eq!(summary.alternate_names, ["Uppsala socken"]);
    }

    #[test]
    fn rejects_place_cycles() {
        let mut conn = connection();
        let first = save_place(
            &mut conn,
            &PlaceDraft {
                name: "First".to_string(),
                ..PlaceDraft::default()
            },
        )
        .expect("first saves");
        let second = save_place(
            &mut conn,
            &PlaceDraft {
                name: "Second".to_string(),
                parent_place_id: Some(first.clone()),
                ..PlaceDraft::default()
            },
        )
        .expect("second saves");

        let cycle = save_place(
            &mut conn,
            &PlaceDraft {
                id: Some(first.clone()),
                name: "First".to_string(),
                parent_place_id: Some(second),
                ..PlaceDraft::default()
            },
        )
        .expect_err("cycle rejected");
        assert!(matches!(cycle, DbError::Conflict(_)));

        let own = save_place(
            &mut conn,
            &PlaceDraft {
                id: Some(first.clone()),
                name: "First".to_string(),
                parent_place_id: Some(first),
                ..PlaceDraft::default()
            },
        )
        .expect_err("self parent rejected");
        assert!(matches!(own, DbError::Validation(_)));
    }

    #[test]
    fn deleting_a_parent_detaches_children_and_cascades_names() {
        let mut conn = connection();
        let parent = save_place(
            &mut conn,
            &PlaceDraft {
                name: "Parent".to_string(),
                ..PlaceDraft::default()
            },
        )
        .expect("parent saves");
        let child = save_place(
            &mut conn,
            &PlaceDraft {
                name: "Child".to_string(),
                parent_place_id: Some(parent.clone()),
                names: vec![PlaceNameDraft {
                    name: "Old child".to_string(),
                    ..PlaceNameDraft::default()
                }],
                ..PlaceDraft::default()
            },
        )
        .expect("child saves");

        delete_place(&mut conn, &parent).expect("parent deletes");
        let record = load_place(&conn, &child)
            .expect("child loads")
            .expect("child survives");
        assert!(record.parent_place_id.is_none());
        assert_eq!(record.names.len(), 1);

        delete_place(&mut conn, &child).expect("child deletes");
        let names: i64 = conn
            .query_row("SELECT COUNT(*) FROM place_names", [], |row| row.get(0))
            .expect("name count");
        assert_eq!(names, 0, "alternate names cascade with the place");
    }

    #[test]
    fn rejects_invalid_place_and_name_dates() {
        let mut conn = connection();
        let place_date = save_place(
            &mut conn,
            &PlaceDraft {
                name: "Bad date".to_string(),
                date: "not a date".to_string(),
                ..PlaceDraft::default()
            },
        )
        .expect_err("invalid place date rejected");
        assert!(matches!(place_date, DbError::Validation(_)));

        let name_date = save_place(
            &mut conn,
            &PlaceDraft {
                name: "Bad name date".to_string(),
                names: vec![PlaceNameDraft {
                    name: "Alternate".to_string(),
                    date: "also not a date".to_string(),
                    ..PlaceNameDraft::default()
                }],
                ..PlaceDraft::default()
            },
        )
        .expect_err("invalid name date rejected");
        assert!(matches!(name_date, DbError::Validation(_)));
    }

    #[test]
    fn saves_loads_and_counts_places() {
        let mut conn = connection();
        let id = save_place(
            &mut conn,
            &PlaceDraft {
                name: "  Uppsala, Sweden  ".to_string(),
                latitude: Some(59.8586),
                longitude: Some(17.6389),
                ..PlaceDraft::default()
            },
        )
        .expect("place saves");
        crate::db::notes::add_note(
            &conn,
            &crate::db::notes::NoteOwner::Place(id.clone()),
            "Cathedral archive",
        )
        .expect("note saves");
        person_and_event(&conn, &id);

        let loaded = load_place(&conn, &id).expect("load").expect("place exists");
        assert_eq!(loaded.name, "Uppsala, Sweden");
        assert_eq!(loaded.latitude, Some(59.8586));
        assert_eq!(loaded.longitude, Some(17.6389));

        let list = list_places(&conn).expect("list");
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].event_count, 1);
        assert_eq!(list[0].notes.as_deref(), Some("Cathedral archive"));
    }

    #[test]
    fn renaming_a_place_updates_its_events() {
        let mut conn = connection();
        let id = save_place(
            &mut conn,
            &PlaceDraft {
                name: "Uppsala".to_string(),
                ..PlaceDraft::default()
            },
        )
        .expect("place saves");
        person_and_event(&conn, &id);

        save_place(
            &mut conn,
            &PlaceDraft {
                id: Some(id),
                name: "Uppsala, Sweden".to_string(),
                ..PlaceDraft::default()
            },
        )
        .expect("place updates");

        let name: String = conn
            .query_row(
                "SELECT p.name FROM events e JOIN places p ON p.id = e.place_id
                 WHERE e.id = 'e1'",
                [],
                |row| row.get(0),
            )
            .expect("event place");
        assert_eq!(name, "Uppsala, Sweden");
    }

    #[test]
    fn updates_coordinates_and_rejects_invalid_values() {
        let mut conn = connection();
        let id = save_place(
            &mut conn,
            &PlaceDraft {
                name: "Uppsala".to_string(),
                ..PlaceDraft::default()
            },
        )
        .expect("place saves");

        set_coordinates(&conn, &id, 59.8586, 17.6389).expect("coordinates update");
        let loaded = load_place(&conn, &id).expect("load").expect("place exists");
        assert_eq!(loaded.latitude, Some(59.8586));
        assert_eq!(loaded.longitude, Some(17.6389));

        assert!(set_coordinates(&conn, &id, 91.0, 17.0).is_err());
        assert!(set_coordinates(&conn, &id, 59.0, 181.0).is_err());
        assert!(set_coordinates(&conn, &id, f64::NAN, 17.0).is_err());
        assert!(matches!(
            set_coordinates(&conn, "missing", 59.0, 17.0),
            Err(DbError::NotFound { .. })
        ));
    }

    #[test]
    fn collects_places_for_people_families_and_witnesses() {
        let mut conn = connection();
        let uppsala = save_place(
            &mut conn,
            &PlaceDraft {
                name: "Uppsala".to_string(),
                ..PlaceDraft::default()
            },
        )
        .expect("first place");
        let lund = save_place(
            &mut conn,
            &PlaceDraft {
                name: "Lund".to_string(),
                ..PlaceDraft::default()
            },
        )
        .expect("second place");
        conn.execute_batch(
            "INSERT INTO people (id, given_name, surname, gender) VALUES
                ('p1', 'Ada', 'King', 'F'),
                ('p2', 'Bo', 'King', 'M'),
                ('p3', 'Otto', 'King', 'M'),
                ('p4', 'Eva', 'King', 'F');
             INSERT INTO families (id, husband_id, wife_id) VALUES ('f1', 'p3', 'p4');",
        )
        .expect("people and family");
        conn.execute(
            "INSERT INTO events (id, event_type, place_id, person_id)
             VALUES ('e1', 'BIRTH', ?1, 'p1')",
            params![uppsala],
        )
        .expect("person event");
        conn.execute(
            "INSERT INTO events (id, event_type, place_id, person_id)
             VALUES ('e2', 'CENSUS', ?1, 'p1')",
            params![lund],
        )
        .expect("witness event");
        conn.execute(
            "INSERT INTO event_participants (event_id, person_id, role_key)
             VALUES ('e2', 'p2', 'witness')",
            [],
        )
        .expect("participant");
        conn.execute(
            "INSERT INTO events (id, event_type, place_id, family_id)
             VALUES ('e3', 'MARRIAGE', ?1, 'f1')",
            params![lund],
        )
        .expect("family event");

        let ids = place_ids_for_people(
            &conn,
            &["p1".to_string(), "p2".to_string(), "p3".to_string()],
        )
        .expect("places for people");
        assert_eq!(ids, HashSet::from([uppsala.clone(), lund.clone()]));

        let ids = place_ids_for_people(&conn, &["p4".to_string()]).expect("spouse places");
        assert_eq!(ids, HashSet::from([lund]));
    }

    #[test]
    fn rejects_bad_names_and_coordinates() {
        let mut conn = connection();
        let id = save_place(
            &mut conn,
            &PlaceDraft {
                name: "Uppsala".to_string(),
                ..PlaceDraft::default()
            },
        )
        .expect("place saves");

        assert!(matches!(
            save_place(
                &mut conn,
                &PlaceDraft {
                    name: "   ".to_string(),
                    ..PlaceDraft::default()
                }
            ),
            Err(DbError::Validation(_))
        ));
        assert!(
            matches!(
                save_place(
                    &mut conn,
                    &PlaceDraft {
                        name: "Uppsala".to_string(),
                        ..PlaceDraft::default()
                    }
                ),
                Err(DbError::Conflict(_))
            ),
            "duplicate names are rejected"
        );
        assert!(matches!(
            save_place(
                &mut conn,
                &PlaceDraft {
                    id: Some(id.clone()),
                    name: "Uppsala".to_string(),
                    latitude: Some(91.0),
                    ..PlaceDraft::default()
                }
            ),
            Err(DbError::Validation(_))
        ));
        assert!(matches!(
            save_place(
                &mut conn,
                &PlaceDraft {
                    id: Some(id),
                    name: "Uppsala".to_string(),
                    longitude: Some(f64::NAN),
                    ..PlaceDraft::default()
                }
            ),
            Err(DbError::Validation(_))
        ));
    }

    #[test]
    fn deleting_a_place_clears_events_and_links() {
        let mut conn = connection();
        let id = save_place(
            &mut conn,
            &PlaceDraft {
                name: "Uppsala".to_string(),
                ..PlaceDraft::default()
            },
        )
        .expect("place saves");
        person_and_event(&conn, &id);
        conn.execute(
            "INSERT INTO media (id, file_path) VALUES ('m1', 'a.jpg')",
            [],
        )
        .expect("media insert");
        conn.execute(
            "INSERT INTO media_links (media_id, place_id) VALUES ('m1', ?1)",
            params![id],
        )
        .expect("media link insert");

        delete_place(&mut conn, &id).expect("place deletes");
        assert!(matches!(
            delete_place(&mut conn, &id),
            Err(DbError::NotFound { .. })
        ));

        let place_id: Option<String> = conn
            .query_row("SELECT place_id FROM events WHERE id = 'e1'", [], |row| {
                row.get(0)
            })
            .expect("event");
        assert_eq!(place_id, None);
        let links: i64 = conn
            .query_row("SELECT COUNT(*) FROM media_links", [], |row| row.get(0))
            .expect("link count");
        assert_eq!(links, 0);
        assert!(load_place(&conn, &id).expect("load").is_none());
    }

    #[test]
    fn lists_people_and_couples_using_a_place() {
        let mut conn = connection();
        let place = save_place(
            &mut conn,
            &PlaceDraft {
                name: "Uppsala, Sweden".to_string(),
                ..PlaceDraft::default()
            },
        )
        .expect("place saves");
        conn.execute_batch(
            "INSERT INTO people (id, given_name, middle_name, surname, gender) VALUES
                ('p1', 'Ada', '', 'King', 'F'),
                ('p2', 'Otto', '', 'King', 'M'),
                ('p3', 'Bo', 'Lynn', 'King', 'M');
             INSERT INTO families (id, husband_id, wife_id) VALUES ('f1', 'p2', 'p3');",
        )
        .expect("people and family insert");
        for (id, event_type, date, person, family) in [
            ("e1", "BIRTH", "1850", Some("p1"), None),
            ("e2", "DEATH", "1900", Some("p1"), None),
            ("e3", "MARRIAGE", "1875", None, Some("f1")),
            ("e4", "CENSUS", "1860", Some("p1"), None),
        ] {
            conn.execute(
                "INSERT INTO events (id, event_type, date, place_id, person_id, family_id)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, event_type, date, place, person, family],
            )
            .expect("event insert");
        }

        let usage = list_place_usage(&conn, &place, false).expect("usage list");
        assert_eq!(usage.len(), 4);
        assert_eq!(usage[0].event_type, "BIRTH");
        assert_eq!(usage[0].event_label, "Birth");
        assert_eq!(usage[0].person_name.as_deref(), Some("Ada King"));
        assert_eq!(usage[1].event_type, "CENSUS");
        assert_eq!(usage[1].event_label, "Census");
        assert_eq!(usage[2].event_type, "DEATH");
        assert_eq!(usage[3].event_type, "MARRIAGE");
        assert_eq!(usage[3].event_label, "Marriage");
        assert_eq!(usage[3].husband_name.as_deref(), Some("Otto King"));
        assert_eq!(usage[3].wife_name.as_deref(), Some("Bo Lynn King"));
        assert_eq!(usage[3].husband_id.as_deref(), Some("p2"));
        assert_eq!(usage[3].wife_id.as_deref(), Some("p3"));

        let summary = list_places(&conn).expect("places list");
        assert_eq!(summary[0].event_count, usage.len() as i64);
    }

    #[test]
    fn empty_places_have_no_usage() {
        let mut conn = connection();
        let id = save_place(
            &mut conn,
            &PlaceDraft {
                name: "Nowhere".to_string(),
                ..PlaceDraft::default()
            },
        )
        .expect("place saves");
        assert!(
            list_place_usage(&conn, &id, false)
                .expect("usage")
                .is_empty()
        );
    }

    #[test]
    fn reverses_comma_components() {
        assert_eq!(reverse_name("Uppsala, Sweden"), "Sweden, Uppsala");
        assert_eq!(reverse_name(" Uppsala ,  Sweden "), "Sweden, Uppsala");
        assert_eq!(reverse_name("Uppsala"), "Uppsala");
        assert_eq!(reverse_name("A, , B"), "B, A");
        assert_eq!(reverse_name("   "), "");
    }
}

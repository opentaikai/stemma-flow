//! Stored work-in-progress person edits (never audited until committed).

use rusqlite::{Connection, OptionalExtension, params};

use crate::db::people::{self, PersonDetails};

/// A loaded draft and whether the live record changed since it was saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonDraft {
    pub details: PersonDetails,
    pub base_payload: String,
    pub base_updated_at: String,
    pub stale: bool,
}

/// Stores a draft snapshot without touching the live person.
pub fn save(conn: &Connection, person_id: &str, details: &PersonDetails) -> Result<(), String> {
    let current = people::load_person_details(conn, person_id)?
        .ok_or_else(|| format!("no person with id {person_id}"))?;
    let base_payload = serde_json::to_string(&current).map_err(|error| error.to_string())?;
    let base_updated_at: String = conn
        .query_row(
            "SELECT updated_at FROM people WHERE id = ?1",
            params![person_id],
            |row| row.get(0),
        )
        .map_err(|error| error.to_string())?;
    let payload = serde_json::to_string(details).map_err(|error| error.to_string())?;
    conn.execute(
        "INSERT INTO person_drafts
         (person_id, payload, base_payload, base_updated_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(person_id) DO UPDATE SET
             payload = excluded.payload,
             base_payload = excluded.base_payload,
             base_updated_at = excluded.base_updated_at,
             updated_at = datetime('now')",
        params![person_id, payload, base_payload, base_updated_at],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

/// Loads a person's draft, flagging a stale base record.
pub fn load(conn: &Connection, person_id: &str) -> Result<Option<PersonDraft>, String> {
    let row: Option<(String, String, String)> = conn
        .query_row(
            "SELECT payload, base_payload, base_updated_at
             FROM person_drafts WHERE person_id = ?1",
            params![person_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    let Some((payload, base_payload, base_updated_at)) = row else {
        return Ok(None);
    };
    let details: PersonDetails =
        serde_json::from_str(&payload).map_err(|error| format!("invalid person draft: {error}"))?;
    let current = people::load_person_details(conn, person_id)?;
    let stale = match current {
        Some(current) => {
            serde_json::to_string(&current).map_err(|error| error.to_string())? != base_payload
        }
        None => true,
    };
    Ok(Some(PersonDraft {
        details,
        base_payload,
        base_updated_at,
        stale,
    }))
}

/// Removes a stored draft, if present.
pub fn delete(conn: &Connection, person_id: &str) -> Result<(), String> {
    conn.execute(
        "DELETE FROM person_drafts WHERE person_id = ?1",
        params![person_id],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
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
        conn
    }

    fn details(name: &str) -> PersonDetails {
        PersonDetails::new(name, "", "King", "", "F", Some("1815".into()), None)
    }

    #[test]
    fn drafts_round_trip_and_flag_stale_bases() {
        let mut conn = connection();
        let id = people::insert_person(&mut conn, &details("Ada")).expect("insert");

        save(&conn, &id, &details("Augusta")).expect("save draft");
        let draft = load(&conn, &id).expect("load").expect("draft exists");
        assert_eq!(draft.details.given_name, "Augusta");
        assert!(!draft.stale);
        assert!(!draft.base_updated_at.is_empty());

        conn.execute(
            "UPDATE people SET given_name = 'Adeline' WHERE id = ?1",
            params![id],
        )
        .expect("simulate a background edit");
        let stale = load(&conn, &id).expect("load").expect("draft exists");
        assert!(stale.stale);

        delete(&conn, &id).expect("delete draft");
        assert!(load(&conn, &id).expect("load").is_none());
    }
}

//! LDS ordinance persistence on the event model.

use rusqlite::{Connection, OptionalExtension, params};
use uuid::Uuid;

use crate::db::{DbError, DbResult};
use crate::model::date;
use crate::model::lds::LdsOrdinanceKind;

/// One LDS ordinance attached to a person or spouse family.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LdsOrdinanceRecord {
    pub event_id: String,
    pub event_type: String,
    pub label: String,
    pub date: Option<String>,
    pub place_id: Option<String>,
    pub place: Option<String>,
    pub temple: Option<String>,
    pub lds_status: Option<String>,
    pub private: bool,
    pub family_id: Option<String>,
    pub sealing_family_id: Option<String>,
}

/// Editable LDS ordinance fields.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LdsOrdinanceDraft {
    pub id: Option<String>,
    pub event_type: String,
    pub date: String,
    pub place: String,
    pub temple: String,
    pub status: String,
    pub family_id: Option<String>,
    pub sealing_family_id: Option<String>,
    pub private: bool,
}

const LDS_TYPES: &str = "'BAPTISM_LDS', 'CONFIRMATION_LDS', 'ENDOWMENT_LDS', \
                          'SEALING_CHILD', 'SEALING_SPOUSE'";

fn clean(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Lists a person's own LDS ordinances and their spouse-family sealings.
pub fn list_person_lds_ordinances(
    conn: &Connection,
    person_id: &str,
) -> DbResult<Vec<LdsOrdinanceRecord>> {
    let sql = format!(
        "SELECT e.id, e.event_type, COALESCE(ft.label, e.event_type), e.date,
                e.place_id, p.name, e.temple, e.lds_status, e.private,
                e.family_id, e.sealing_family_id
         FROM events e
         LEFT JOIN fact_types ft ON ft.key = e.event_type
         LEFT JOIN places p ON p.id = e.place_id
         WHERE e.event_type IN ({LDS_TYPES})
           AND (
                e.person_id = ?1
                OR e.family_id IN (
                    SELECT id FROM families WHERE husband_id = ?1 OR wife_id = ?1
                )
           )
         ORDER BY e.event_type, e.date, e.id"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(params![person_id], |row| {
            Ok(LdsOrdinanceRecord {
                event_id: row.get(0)?,
                event_type: row.get(1)?,
                label: row.get(2)?,
                date: row.get(3)?,
                place_id: row.get(4)?,
                place: row.get(5)?,
                temple: row.get(6)?,
                lds_status: row.get(7)?,
                private: row.get::<_, i64>(8)? != 0,
                family_id: row.get(9)?,
                sealing_family_id: row.get(10)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// Inserts or updates one LDS ordinance after validating its owner.
pub fn save_lds_ordinance(
    conn: &mut Connection,
    person_id: &str,
    draft: &LdsOrdinanceDraft,
) -> DbResult<String> {
    let kind = LdsOrdinanceKind::from_event_type(&draft.event_type)
        .ok_or_else(|| DbError::validation("choose an LDS ordinance type"))?;
    let date = match draft.date.trim() {
        "" => None,
        text => {
            Some(date::canonicalize(text).map_err(|error| DbError::validation(error.to_string()))?)
        }
    };
    let temple = clean(&draft.temple);
    let status = clean(&draft.status);
    let place = clean(&draft.place);

    let tx = super::write_transaction(conn)?;
    ensure_person(&tx, person_id)?;
    let (family_id, sealing_family_id) = owner_ids(&tx, person_id, kind, draft)?;
    let place_id = super::people::resolve_place(&tx, place.as_deref())?;
    let id = match draft.id.clone() {
        Some(id) => {
            ensure_lds_event_owner(&tx, person_id, &id)?;
            tx.execute(
                "UPDATE events
                 SET event_type = ?1, date = ?2, place_id = ?3, temple = ?4,
                     lds_status = ?5, private = ?6, person_id = ?7,
                     family_id = ?8, sealing_family_id = ?9
                 WHERE id = ?10",
                params![
                    kind.event_type(),
                    date,
                    place_id,
                    temple,
                    status,
                    draft.private as i64,
                    if kind.is_family_ordinance() {
                        None
                    } else {
                        Some(person_id)
                    },
                    family_id,
                    sealing_family_id,
                    id
                ],
            )?;
            id
        }
        None => {
            let id = Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO events
                 (id, event_type, date, place_id, description, private,
                  person_id, family_id, temple, lds_status, sealing_family_id)
                 VALUES (?1, ?2, ?3, ?4, NULL, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    id,
                    kind.event_type(),
                    date,
                    place_id,
                    draft.private as i64,
                    if kind.is_family_ordinance() {
                        None
                    } else {
                        Some(person_id)
                    },
                    family_id,
                    temple,
                    status,
                    sealing_family_id
                ],
            )?;
            id
        }
    };
    tx.commit()?;
    Ok(id)
}

/// Deletes one LDS ordinance after validating its owner.
pub fn delete_lds_ordinance(
    conn: &mut Connection,
    person_id: &str,
    event_id: &str,
) -> DbResult<()> {
    let tx = super::write_transaction(conn)?;
    ensure_lds_event_owner(&tx, person_id, event_id)?;
    tx.execute("DELETE FROM events WHERE id = ?1", params![event_id])?;
    tx.commit()?;
    Ok(())
}

fn ensure_person(conn: &Connection, person_id: &str) -> DbResult<()> {
    let exists: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM people WHERE id = ?1",
            params![person_id],
            |row| row.get(0),
        )
        .optional()?;
    if exists.is_none() {
        return Err(DbError::not_found("person", person_id));
    }
    Ok(())
}

fn owner_ids(
    conn: &Connection,
    person_id: &str,
    kind: LdsOrdinanceKind,
    draft: &LdsOrdinanceDraft,
) -> DbResult<(Option<String>, Option<String>)> {
    match kind {
        LdsOrdinanceKind::SealingSpouse => {
            let family_id = draft
                .family_id
                .as_deref()
                .filter(|id| !id.trim().is_empty())
                .ok_or_else(|| DbError::validation("choose a spouse family"))?;
            let spouse: Option<i64> = conn
                .query_row(
                    "SELECT 1 FROM families
                     WHERE id = ?1 AND (husband_id = ?2 OR wife_id = ?2)",
                    params![family_id, person_id],
                    |row| row.get(0),
                )
                .optional()?;
            if spouse.is_none() {
                return Err(DbError::validation(
                    "the person is not a spouse in that family",
                ));
            }
            Ok((Some(family_id.to_string()), None))
        }
        LdsOrdinanceKind::SealingChild => {
            let family_id = draft
                .sealing_family_id
                .as_deref()
                .filter(|id| !id.trim().is_empty())
                .ok_or_else(|| DbError::validation("choose a parent family"))?;
            let child: Option<i64> = conn
                .query_row(
                    "SELECT 1 FROM family_children
                     WHERE family_id = ?1 AND child_id = ?2",
                    params![family_id, person_id],
                    |row| row.get(0),
                )
                .optional()?;
            if child.is_none() {
                return Err(DbError::validation(
                    "the person is not a child in that family",
                ));
            }
            Ok((None, Some(family_id.to_string())))
        }
        _ => Ok((None, None)),
    }
}

fn ensure_lds_event_owner(conn: &Connection, person_id: &str, event_id: &str) -> DbResult<()> {
    let row: Option<(String, Option<String>, Option<String>)> = conn
        .query_row(
            "SELECT event_type, person_id, family_id FROM events WHERE id = ?1",
            params![event_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((event_type, owner_person, owner_family)) = row else {
        return Err(DbError::not_found("event", event_id));
    };
    if LdsOrdinanceKind::from_event_type(&event_type).is_none() {
        return Err(DbError::validation("that event is not an LDS ordinance"));
    }
    if owner_person.as_deref() == Some(person_id) {
        return Ok(());
    }
    if let Some(family_id) = owner_family {
        let spouse: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM families
                 WHERE id = ?1 AND (husband_id = ?2 OR wife_id = ?2)",
                params![family_id, person_id],
                |row| row.get(0),
            )
            .optional()?;
        if spouse.is_some() {
            return Ok(());
        }
    }
    Err(DbError::validation(
        "that LDS ordinance belongs to another person",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_db;

    fn connection() -> Connection {
        let conn = Connection::open_in_memory().expect("in-memory database");
        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .expect("foreign keys");
        init_db(&conn).expect("schema");
        conn.execute_batch(
            "INSERT INTO people (id, given_name, surname, gender)
             VALUES ('p1', 'Ada', 'King', 'F'), ('p2', 'Otto', 'King', 'M'),
                    ('p3', 'Bo', 'King', 'M');
             INSERT INTO families (id, husband_id, wife_id)
             VALUES ('f1', 'p1', 'p2'), ('f2', 'p3', NULL);
             INSERT INTO family_children (family_id, child_id, pedigree)
             VALUES ('f1', 'p3', 'birth');",
        )
        .expect("fixtures");
        conn
    }

    #[test]
    fn saves_and_lists_person_and_family_ordinances() {
        let mut conn = connection();
        let baptism = save_lds_ordinance(
            &mut conn,
            "p1",
            &LdsOrdinanceDraft {
                event_type: "BAPTISM_LDS".to_string(),
                date: " 12 jan 1900 ".to_string(),
                place: "Salt Lake City".to_string(),
                temple: " SLAKE ".to_string(),
                status: " COMPLETED ".to_string(),
                ..LdsOrdinanceDraft::default()
            },
        )
        .expect("baptism");
        let sealing = save_lds_ordinance(
            &mut conn,
            "p1",
            &LdsOrdinanceDraft {
                event_type: "SEALING_SPOUSE".to_string(),
                family_id: Some("f1".to_string()),
                temple: "SLAKE".to_string(),
                ..LdsOrdinanceDraft::default()
            },
        )
        .expect("sealing");

        let rows = list_person_lds_ordinances(&conn, "p1").expect("list");
        assert_eq!(rows.len(), 2);
        let baptism_row = rows
            .iter()
            .find(|row| row.event_id == baptism)
            .expect("baptism row");
        assert_eq!(baptism_row.date.as_deref(), Some("12 JAN 1900"));
        assert_eq!(baptism_row.temple.as_deref(), Some("SLAKE"));
        assert_eq!(baptism_row.lds_status.as_deref(), Some("COMPLETED"));
        assert_eq!(baptism_row.place.as_deref(), Some("Salt Lake City"));
        let sealing_row = rows
            .iter()
            .find(|row| row.event_id == sealing)
            .expect("sealing row");
        assert_eq!(sealing_row.family_id.as_deref(), Some("f1"));
    }

    #[test]
    fn updates_and_clears_ordinance_fields() {
        let mut conn = connection();
        let id = save_lds_ordinance(
            &mut conn,
            "p1",
            &LdsOrdinanceDraft {
                event_type: "ENDOWMENT_LDS".to_string(),
                date: "1900".to_string(),
                temple: "LOGAN".to_string(),
                status: "COMPLETED".to_string(),
                ..LdsOrdinanceDraft::default()
            },
        )
        .expect("ordinance");
        save_lds_ordinance(
            &mut conn,
            "p1",
            &LdsOrdinanceDraft {
                id: Some(id.clone()),
                event_type: "ENDOWMENT_LDS".to_string(),
                date: "1901".to_string(),
                temple: "MANTI".to_string(),
                status: String::new(),
                ..LdsOrdinanceDraft::default()
            },
        )
        .expect("update");
        let rows = list_person_lds_ordinances(&conn, "p1").expect("list");
        assert_eq!(rows[0].date.as_deref(), Some("1901"));
        assert_eq!(rows[0].temple.as_deref(), Some("MANTI"));
        assert_eq!(rows[0].lds_status, None);
    }

    #[test]
    fn validates_sealing_families() {
        let mut conn = connection();
        assert!(matches!(
            save_lds_ordinance(
                &mut conn,
                "p1",
                &LdsOrdinanceDraft {
                    event_type: "SEALING_CHILD".to_string(),
                    sealing_family_id: Some("f2".to_string()),
                    ..LdsOrdinanceDraft::default()
                }
            ),
            Err(DbError::Validation(_))
        ));
        assert!(matches!(
            save_lds_ordinance(
                &mut conn,
                "p1",
                &LdsOrdinanceDraft {
                    event_type: "SEALING_SPOUSE".to_string(),
                    family_id: Some("f2".to_string()),
                    ..LdsOrdinanceDraft::default()
                }
            ),
            Err(DbError::Validation(_))
        ));
    }

    #[test]
    fn deletes_owned_ordinances_and_rejects_foreign_events() {
        let mut conn = connection();
        let id = save_lds_ordinance(
            &mut conn,
            "p1",
            &LdsOrdinanceDraft {
                event_type: "CONFIRMATION_LDS".to_string(),
                ..LdsOrdinanceDraft::default()
            },
        )
        .expect("ordinance");
        delete_lds_ordinance(&mut conn, "p1", &id).expect("delete");
        assert!(
            list_person_lds_ordinances(&conn, "p1")
                .expect("list")
                .is_empty()
        );

        conn.execute(
            "INSERT INTO events (id, event_type, person_id) VALUES ('e1', 'BIRTH', 'p1')",
            [],
        )
        .expect("birth");
        assert!(matches!(
            delete_lds_ordinance(&mut conn, "p1", "e1"),
            Err(DbError::Validation(_))
        ));
    }
}

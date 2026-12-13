//! Person-level CRUD and relational link helpers.
//!
//! Every write runs inside a transaction with foreign keys enforced, so
//! `family_children` and `events` never keep orphaned rows after a delete
//! and partial edits roll back as a unit.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, params, params_from_iter};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::{DbError, DbResult, PERSON_COLUMNS, Pedigree, Person};
use crate::model::audit::AuditEntry;

/// The fields the inspector and watch list edit on a person.
///
/// Dates and places are free GEDCOM text; blank values normalise to `None`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonDetails {
    pub given_name: String,
    /// Patronymic or middle name; blank when the source has none.
    pub middle_name: String,
    pub surname: String,
    /// Preferred given name or nickname (GEDCOM `_PGVN`/`NICK`).
    pub nickname: String,
    /// GEDCOM `NPFX` name prefix.
    pub name_prefix: String,
    /// GEDCOM `NSFX` name suffix.
    pub name_suffix: String,
    /// One of `"M"`, `"F"`, `"U"` (enforced by a CHECK constraint).
    pub gender: String,
    pub birth_date: Option<String>,
    pub birth_place: Option<String>,
    pub death_date: Option<String>,
    pub death_place: Option<String>,
}

impl PersonDetails {
    pub fn new(
        given_name: impl Into<String>,
        middle_name: impl Into<String>,
        surname: impl Into<String>,
        nickname: impl Into<String>,
        gender: impl Into<String>,
        birth_date: Option<String>,
        death_date: Option<String>,
    ) -> Self {
        Self {
            given_name: given_name.into().trim().to_string(),
            middle_name: middle_name.into().trim().to_string(),
            surname: surname.into().trim().to_string(),
            nickname: nickname.into().trim().to_string(),
            name_prefix: String::new(),
            name_suffix: String::new(),
            gender: gender.into(),
            birth_date: clean(birth_date),
            birth_place: None,
            death_date: clean(death_date),
            death_place: None,
        }
    }

    /// Blank slate for the instant "Add Person" action.
    pub fn unnamed() -> Self {
        Self::new("", "", "", "", "U", None, None)
    }

    /// Whether a given name or surname is present.
    pub fn has_name(&self) -> bool {
        !self.given_name.trim().is_empty() || !self.surname.trim().is_empty()
    }

    /// Validation message for a missing name, if any.
    pub fn name_error(&self) -> Option<&'static str> {
        if self.has_name() {
            None
        } else {
            Some("enter at least a first or last name")
        }
    }

    /// Name used in status messages; falls back for blank records.
    pub fn display_name(&self) -> String {
        let combined = crate::model::name::full_name(
            &self.name_prefix,
            &self.given_name,
            &self.middle_name,
            &self.surname,
            &self.name_suffix,
        );
        if combined.is_empty() {
            "(unnamed)".to_string()
        } else {
            combined
        }
    }
}

fn clean(value: Option<String>) -> Option<String> {
    value.and_then(|text| {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

/// Which parental slot a newly linked parent occupies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParentRole {
    Father,
    Mother,
}

impl ParentRole {
    pub fn gender(self) -> &'static str {
        match self {
            Self::Father => "M",
            Self::Mother => "F",
        }
    }
}

/// Birth and death dates and places lifted from a person's events.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VitalDates {
    pub birth: Option<String>,
    pub birth_place: Option<String>,
    pub birth_event_id: Option<String>,
    pub birth_events: usize,
    pub death: Option<String>,
    pub death_place: Option<String>,
    pub death_event_id: Option<String>,
    pub death_events: usize,
}

pub(crate) fn normalize(mut details: PersonDetails) -> DbResult<PersonDetails> {
    if !matches!(details.gender.as_str(), "M" | "F" | "U") {
        return Err(DbError::validation(format!(
            "unknown gender code {}",
            details.gender
        )));
    }
    details.birth_date = normalize_date(details.birth_date.as_deref(), "Birth date")?;
    details.death_date = normalize_date(details.death_date.as_deref(), "Death date")?;
    details.name_prefix = details.name_prefix.trim().to_string();
    details.name_suffix = details.name_suffix.trim().to_string();
    Ok(details)
}

/// Like [`normalize`], but requires a given name or surname.
pub(crate) fn normalize_named(details: PersonDetails) -> DbResult<PersonDetails> {
    let normalized = normalize(details)?;
    if let Some(error) = normalized.name_error() {
        return Err(DbError::validation(error));
    }
    Ok(normalized)
}

fn normalize_date(value: Option<&str>, label: &str) -> DbResult<Option<String>> {
    let Some(text) = value.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    crate::model::date::canonicalize(text)
        .map(Some)
        .map_err(|error| DbError::validation(format!("{label}: {error}")))
}

/// Writes a new person plus optional birth/death events, returning the id.
pub fn insert_person(conn: &mut Connection, details: PersonDetails) -> DbResult<String> {
    let details = normalize(details)?;
    let tx = super::write_transaction(conn)?;
    let id = write_person(&tx, &details)?;
    write_dates(&tx, &id, &details)?;
    tx.commit()?;
    Ok(id)
}

/// Applies edited profile fields and refreshes the vitals events.
///
/// Existing birth/death rows are updated in place (keeping their
/// citations) instead of being replaced; clearing a date sets it NULL.
pub fn update_person(
    conn: &mut Connection,
    person_id: &str,
    details: PersonDetails,
) -> DbResult<()> {
    update_person_audited(conn, person_id, details, None, None)
}

/// Applies a profile update, optionally storing an audit entry and removing a draft.
///
/// When `expected_base` is given, the current profile must still serialize to
/// that JSON, otherwise the save is rejected as a draft conflict.
pub fn update_person_audited(
    conn: &mut Connection,
    person_id: &str,
    details: PersonDetails,
    audit: Option<&AuditEntry>,
    expected_base: Option<&str>,
) -> DbResult<()> {
    let details = normalize_named(details)?;
    let tx = super::write_transaction(conn)?;
    if let Some(expected) = expected_base {
        let current = load_person_details(&tx, person_id)?
            .ok_or_else(|| DbError::not_found("person", person_id))?;
        let current = serde_json::to_string(&current)?;
        if current != expected {
            return Err(DbError::conflict(
                "record changed since the draft was saved",
            ));
        }
    }
    let changed = tx.execute(
        "UPDATE people SET given_name = ?1, middle_name = ?2, surname = ?3,
             nickname = ?4, name_prefix = ?5, name_suffix = ?6, gender = ?7,
             updated_at = datetime('now')
             WHERE id = ?8",
        params![
            details.given_name,
            details.middle_name,
            details.surname,
            details.nickname,
            details.name_prefix,
            details.name_suffix,
            details.gender,
            person_id
        ],
    )?;
    if changed == 0 {
        return Err(DbError::not_found("person", person_id));
    }
    write_dates(&tx, person_id, &details)?;
    if let Some(entry) = audit {
        crate::db::audit::insert(&tx, entry)?;
    }
    crate::db::drafts::delete(&tx, person_id)?;
    tx.commit()?;
    Ok(())
}

/// Deletes a person in one transaction: FK cascades remove their events,
/// citations and child links, spouses detach with `SET NULL`, and
/// families left with no spouse and no children are pruned.
pub fn delete_person(conn: &mut Connection, person_id: &str) -> DbResult<()> {
    let tx = super::write_transaction(conn)?;
    let removed = tx.execute("DELETE FROM people WHERE id = ?1", params![person_id])?;
    if removed == 0 {
        return Err(DbError::not_found("person", person_id));
    }
    tx.execute(
        "DELETE FROM families
         WHERE husband_id IS NULL AND wife_id IS NULL
           AND NOT EXISTS (SELECT 1 FROM family_children WHERE family_id = families.id)",
        [],
    )?;
    tx.commit()?;
    Ok(())
}

/// Creates a parent for `child_id`: fills a free matching spouse slot in
/// one of the child's families, or starts a new family and links the
/// child into it.
pub fn link_parent(
    conn: &mut Connection,
    child_id: &str,
    role: ParentRole,
    details: PersonDetails,
) -> DbResult<String> {
    let details = normalize_named(details)?;
    let tx = super::write_transaction(conn)?;
    let parent_id = write_person(&tx, &details)?;
    write_dates(&tx, &parent_id, &details)?;
    attach_parent(&tx, child_id, &parent_id, role)?;
    tx.commit()?;
    Ok(parent_id)
}

/// Creates a partner for `person_id` in a brand-new family record; the
/// person's gender decides which spouse slot they keep.
pub fn link_spouse(
    conn: &mut Connection,
    person_id: &str,
    details: PersonDetails,
) -> DbResult<String> {
    let details = normalize_named(details)?;
    let tx = super::write_transaction(conn)?;
    let spouse_id = write_person(&tx, &details)?;
    write_dates(&tx, &spouse_id, &details)?;
    create_spouse_family(&tx, person_id, &spouse_id)?;
    tx.commit()?;
    Ok(spouse_id)
}

/// Adds a new child to `person_id`'s primary family (the first family
/// where they occupy a spouse slot), creating that family when the
/// person has none yet.
pub fn link_child(
    conn: &mut Connection,
    person_id: &str,
    details: PersonDetails,
) -> DbResult<String> {
    let details = normalize_named(details)?;
    let tx = super::write_transaction(conn)?;
    let child_id = write_person(&tx, &details)?;
    write_dates(&tx, &child_id, &details)?;
    attach_child(&tx, person_id, &child_id)?;
    tx.commit()?;
    Ok(child_id)
}

/// Links an existing person as `child_id`'s parent, rejecting self links,
/// duplicates, gender/role mismatches and cycles.
pub fn link_existing_parent(
    conn: &mut Connection,
    child_id: &str,
    parent_id: &str,
    role: ParentRole,
) -> DbResult<()> {
    if child_id == parent_id {
        return Err(DbError::validation("a person cannot be their own parent"));
    }
    let tx = super::write_transaction(conn)?;
    ensure_person(&tx, child_id)?;
    ensure_person(&tx, parent_id)?;
    let gender = person_gender(&tx, parent_id)?;
    match (role, gender.as_str()) {
        (ParentRole::Father, "F") => {
            return Err(DbError::validation(
                "a female person can only be linked as Mother",
            ));
        }
        (ParentRole::Mother, "M") => {
            return Err(DbError::validation(
                "a male person can only be linked as Father",
            ));
        }
        _ => {}
    }
    if is_parent_of(&tx, parent_id, child_id)? {
        return Err(DbError::validation("that person is already a parent"));
    }
    if is_descendant(&tx, child_id, parent_id)? {
        return Err(DbError::validation("that link would create a cycle"));
    }
    attach_parent(&tx, child_id, parent_id, role)?;
    tx.commit()?;
    Ok(())
}

/// Links an existing person as `person_id`'s spouse, rejecting self links
/// and duplicates; a free spouse slot in an existing family is reused.
pub fn link_existing_spouse(
    conn: &mut Connection,
    person_id: &str,
    spouse_id: &str,
) -> DbResult<()> {
    if person_id == spouse_id {
        return Err(DbError::validation("a person cannot be their own spouse"));
    }
    let tx = super::write_transaction(conn)?;
    ensure_person(&tx, person_id)?;
    ensure_person(&tx, spouse_id)?;
    if are_spouses(&tx, person_id, spouse_id)? {
        return Err(DbError::validation("those people are already spouses"));
    }
    attach_spouse_slot_or_family(&tx, person_id, spouse_id)?;
    tx.commit()?;
    Ok(())
}

/// Links an existing person as `parent_id`'s child, rejecting self links,
/// duplicates and cycles.
pub fn link_existing_child(conn: &mut Connection, parent_id: &str, child_id: &str) -> DbResult<()> {
    if parent_id == child_id {
        return Err(DbError::validation("a person cannot be their own child"));
    }
    let tx = super::write_transaction(conn)?;
    ensure_person(&tx, parent_id)?;
    ensure_person(&tx, child_id)?;
    if is_parent_of(&tx, parent_id, child_id)? {
        return Err(DbError::validation("that person is already a child"));
    }
    if is_descendant(&tx, child_id, parent_id)? {
        return Err(DbError::validation("that link would create a cycle"));
    }
    attach_child(&tx, parent_id, child_id)?;
    tx.commit()?;
    Ok(())
}

/// Links `parent_id` to `child_id`, filling a free spouse slot in one of
/// the child's families or starting a new family.
fn attach_parent(
    conn: &Connection,
    child_id: &str,
    parent_id: &str,
    role: ParentRole,
) -> rusqlite::Result<()> {
    match find_family_with_free_slot(conn, child_id, role)? {
        Some(family_id) => fill_slot(conn, &family_id, role, parent_id),
        None => {
            let family_id = Uuid::new_v4().to_string();
            let (husband, wife) = match role {
                ParentRole::Father => (Some(parent_id.to_string()), None),
                ParentRole::Mother => (None, Some(parent_id.to_string())),
            };
            conn.execute(
                "INSERT INTO families (id, husband_id, wife_id) VALUES (?1, ?2, ?3)",
                params![family_id, husband, wife],
            )?;
            conn.execute(
                "INSERT INTO family_children (family_id, child_id, pedigree)
                 VALUES (?1, ?2, 'birth')",
                params![family_id, child_id],
            )?;
            Ok(())
        }
    }
}

/// Adds `child_id` to `person_id`'s primary family, creating one if needed.
fn attach_child(conn: &Connection, person_id: &str, child_id: &str) -> rusqlite::Result<()> {
    let primary: Option<String> = conn
        .query_row(
            "SELECT id FROM families WHERE husband_id = ?1 OR wife_id = ?1
             ORDER BY rowid LIMIT 1",
            params![person_id],
            |row| row.get(0),
        )
        .optional()?;
    let family_id = match primary {
        Some(family_id) => family_id,
        None => {
            let gender: String = conn.query_row(
                "SELECT gender FROM people WHERE id = ?1",
                params![person_id],
                |row| row.get(0),
            )?;
            let (husband, wife) = if gender == "F" {
                (None, Some(person_id.to_string()))
            } else {
                (Some(person_id.to_string()), None)
            };
            let family_id = Uuid::new_v4().to_string();
            conn.execute(
                "INSERT INTO families (id, husband_id, wife_id) VALUES (?1, ?2, ?3)",
                params![family_id, husband, wife],
            )?;
            family_id
        }
    };
    conn.execute(
        "INSERT INTO family_children (family_id, child_id, pedigree)
         VALUES (?1, ?2, 'birth')",
        params![family_id, child_id],
    )?;
    Ok(())
}

/// Creates a brand-new family seating both partners by `person_id`'s gender.
fn create_spouse_family(
    conn: &Connection,
    person_id: &str,
    spouse_id: &str,
) -> rusqlite::Result<()> {
    let own_gender: String = conn.query_row(
        "SELECT gender FROM people WHERE id = ?1",
        params![person_id],
        |row| row.get(0),
    )?;
    let (husband, wife) = match own_gender.as_str() {
        "F" => (Some(spouse_id.to_string()), Some(person_id.to_string())),
        _ => (Some(person_id.to_string()), Some(spouse_id.to_string())),
    };
    let family_id = Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO families (id, husband_id, wife_id) VALUES (?1, ?2, ?3)",
        params![family_id, husband, wife],
    )?;
    Ok(())
}

/// Seats `spouse_id` in a free slot of one of `person_id`'s families, or
/// creates a new family when every existing one already has two spouses.
fn attach_spouse_slot_or_family(
    conn: &Connection,
    person_id: &str,
    spouse_id: &str,
) -> rusqlite::Result<()> {
    let free: Option<(String, bool)> = conn
        .query_row(
            "SELECT id, husband_id = ?1 FROM families
             WHERE (husband_id = ?1 AND wife_id IS NULL)
                OR (wife_id = ?1 AND husband_id IS NULL)
             ORDER BY rowid LIMIT 1",
            params![person_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?;
    if let Some((family_id, person_is_husband)) = free {
        let sql = if person_is_husband {
            "UPDATE families SET wife_id = ?1 WHERE id = ?2"
        } else {
            "UPDATE families SET husband_id = ?1 WHERE id = ?2"
        };
        conn.execute(sql, params![spouse_id, family_id])?;
        return Ok(());
    }
    create_spouse_family(conn, person_id, spouse_id)
}

fn ensure_person(conn: &Connection, person_id: &str) -> DbResult<()> {
    let found: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM people WHERE id = ?1",
            params![person_id],
            |row| row.get(0),
        )
        .optional()?;
    found
        .map(|_| ())
        .ok_or_else(|| DbError::not_found("person", person_id))
}

fn person_gender(conn: &Connection, person_id: &str) -> DbResult<String> {
    Ok(conn.query_row(
        "SELECT gender FROM people WHERE id = ?1",
        params![person_id],
        |row| row.get(0),
    )?)
}

/// Whether `parent_id` already appears as a parent in a family of `child_id`.
fn is_parent_of(conn: &Connection, parent_id: &str, child_id: &str) -> DbResult<bool> {
    let found: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM families f
             JOIN family_children fc ON fc.family_id = f.id
             WHERE fc.child_id = ?2 AND (f.husband_id = ?1 OR f.wife_id = ?1)
             LIMIT 1",
            params![parent_id, child_id],
            |row| row.get(0),
        )
        .optional()?;
    Ok(found.is_some())
}

fn are_spouses(conn: &Connection, left: &str, right: &str) -> DbResult<bool> {
    let found: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM families
             WHERE (husband_id = ?1 AND wife_id = ?2)
                OR (husband_id = ?2 AND wife_id = ?1)
             LIMIT 1",
            params![left, right],
            |row| row.get(0),
        )
        .optional()?;
    Ok(found.is_some())
}

/// Whether `person_id` is reachable as a descendant of `ancestor_id`.
fn is_descendant(conn: &Connection, ancestor_id: &str, person_id: &str) -> DbResult<bool> {
    let found: Option<i64> = conn
        .query_row(
            "WITH RECURSIVE descendants(id) AS (
                 SELECT fc.child_id
                 FROM family_children fc
                 JOIN families f ON f.id = fc.family_id
                 WHERE f.husband_id = ?1 OR f.wife_id = ?1
                 UNION
                 SELECT fc.child_id
                 FROM family_children fc
                 JOIN families f ON f.id = fc.family_id
                 JOIN descendants d ON f.husband_id = d.id OR f.wife_id = d.id
             )
             SELECT 1 FROM descendants WHERE id = ?2 LIMIT 1",
            params![ancestor_id, person_id],
            |row| row.get(0),
        )
        .optional()?;
    Ok(found.is_some())
}

/// Loads one person by id.
pub fn load_person(conn: &Connection, person_id: &str) -> rusqlite::Result<Option<Person>> {
    let sql = format!("SELECT {PERSON_COLUMNS} FROM people WHERE id = ?1");
    conn.query_row(&sql, params![person_id], crate::db::person_from_row)
        .optional()
}

/// Loads each child link's relationship type, keyed by family and child id.
pub fn load_child_pedigrees(
    conn: &Connection,
) -> rusqlite::Result<HashMap<(String, String), Pedigree>> {
    let mut stmt = conn.prepare("SELECT family_id, child_id, pedigree FROM family_children")?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            Pedigree::from_db(&row.get::<_, String>(2)?),
        ))
    })?;
    let mut pedigrees = HashMap::new();
    for row in rows {
        let (family_id, child_id, pedigree) = row?;
        pedigrees.insert((family_id, child_id), pedigree);
    }
    Ok(pedigrees)
}

/// Updates how `child_id` is related to `family_id`.
pub fn set_child_pedigree(
    conn: &Connection,
    family_id: &str,
    child_id: &str,
    pedigree: Pedigree,
) -> DbResult<()> {
    let changed = conn.execute(
        "UPDATE family_children SET pedigree = ?1 WHERE family_id = ?2 AND child_id = ?3",
        params![pedigree.as_str(), family_id, child_id],
    )?;
    if changed == 0 {
        return Err(DbError::not_found(
            "child link",
            format!("{family_id}/{child_id}"),
        ));
    }
    Ok(())
}

/// A raw `BIRTH`/`DEATH` row: person, type, date, place, event id.
type VitalRow = (String, String, Option<String>, Option<String>, String);

fn vital_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<VitalRow> {
    Ok((
        row.get::<_, String>(0)?,
        row.get::<_, String>(1)?,
        row.get::<_, Option<String>>(2)?,
        row.get::<_, Option<String>>(3)?,
        row.get::<_, String>(4)?,
    ))
}

fn collect_vital_dates(
    rows: impl Iterator<Item = rusqlite::Result<VitalRow>>,
) -> Result<HashMap<String, VitalDates>, rusqlite::Error> {
    let mut dates: HashMap<String, VitalDates> = HashMap::new();
    for row in rows {
        let (person_id, event_type, date, place, event_id) = row?;
        let entry = dates.entry(person_id).or_default();
        match event_type.as_str() {
            "BIRTH" => {
                entry.birth_events += 1;
                if entry.birth.is_none() {
                    entry.birth = date;
                }
                if entry.birth_place.is_none() {
                    entry.birth_place = place;
                }
                if entry.birth_event_id.is_none() {
                    entry.birth_event_id = Some(event_id);
                }
            }
            "DEATH" => {
                entry.death_events += 1;
                if entry.death.is_none() {
                    entry.death = date;
                }
                if entry.death_place.is_none() {
                    entry.death_place = place;
                }
                if entry.death_event_id.is_none() {
                    entry.death_event_id = Some(event_id);
                }
            }
            _ => {}
        }
    }
    Ok(dates)
}

/// Groups each person's `BIRTH`/`DEATH` event dates and places by person id.
pub fn load_vital_dates(conn: &Connection) -> Result<HashMap<String, VitalDates>, rusqlite::Error> {
    let mut stmt = conn.prepare(
        "SELECT e.person_id, e.event_type, e.date, p.name, e.id
         FROM events e
         LEFT JOIN places p ON p.id = e.place_id
         WHERE e.person_id IS NOT NULL AND e.event_type IN ('BIRTH', 'DEATH')
         ORDER BY e.rowid",
    )?;
    collect_vital_dates(stmt.query_map([], vital_row)?)
}

/// Loads the birth/death details for one person.
pub fn load_vital_dates_for(
    conn: &Connection,
    person_id: &str,
) -> Result<VitalDates, rusqlite::Error> {
    let mut stmt = conn.prepare(
        "SELECT e.person_id, e.event_type, e.date, p.name, e.id
         FROM events e
         LEFT JOIN places p ON p.id = e.place_id
         WHERE e.person_id = ?1 AND e.event_type IN ('BIRTH', 'DEATH')
         ORDER BY e.rowid",
    )?;
    Ok(
        collect_vital_dates(stmt.query_map(params![person_id], vital_row)?)?
            .remove(person_id)
            .unwrap_or_default(),
    )
}

/// Loads birth/death details for a batch of people.
///
/// Pages of the large-tree People list use this instead of loading every
/// person's events.
pub fn load_vital_dates_for_ids(
    conn: &Connection,
    person_ids: &[String],
) -> Result<HashMap<String, VitalDates>, rusqlite::Error> {
    if person_ids.is_empty() {
        return Ok(HashMap::new());
    }
    let placeholders = (1..=person_ids.len())
        .map(|index| format!("?{index}"))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "SELECT e.person_id, e.event_type, e.date, p.name, e.id
         FROM events e
         LEFT JOIN places p ON p.id = e.place_id
         WHERE e.person_id IN ({placeholders}) AND e.event_type IN ('BIRTH', 'DEATH')
         ORDER BY e.rowid"
    );
    let mut stmt = conn.prepare(&sql)?;
    collect_vital_dates(stmt.query_map(params_from_iter(person_ids), vital_row)?)
}

/// Columns written on insert; the remaining columns use database defaults.
const PERSON_INSERT_COLUMNS: &str =
    "id, given_name, middle_name, surname, nickname, name_prefix, name_suffix, gender";
const PERSON_INSERT_VALUES: &str = "?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8";

fn write_person(conn: &Connection, details: &PersonDetails) -> DbResult<String> {
    let id = Uuid::new_v4().to_string();
    let sql =
        format!("INSERT INTO people ({PERSON_INSERT_COLUMNS}) VALUES ({PERSON_INSERT_VALUES})");
    conn.execute(
        &sql,
        params![
            id,
            details.given_name,
            details.middle_name,
            details.surname,
            details.nickname,
            details.name_prefix,
            details.name_suffix,
            details.gender
        ],
    )?;
    Ok(id)
}

fn write_dates(
    conn: &Connection,
    person_id: &str,
    details: &PersonDetails,
) -> rusqlite::Result<()> {
    upsert_vital(
        conn,
        person_id,
        "BIRTH",
        details.birth_date.as_deref(),
        details.birth_place.as_deref(),
    )?;
    upsert_vital(
        conn,
        person_id,
        "DEATH",
        details.death_date.as_deref(),
        details.death_place.as_deref(),
    )?;
    Ok(())
}

/// Creates or refreshes one vitals event; blank dates and places clear the
/// stored columns while the row (and its citations) survives.
fn upsert_vital(
    conn: &Connection,
    person_id: &str,
    event_type: &str,
    date: Option<&str>,
    place: Option<&str>,
) -> rusqlite::Result<()> {
    let existing: Option<String> = conn
        .query_row(
            "SELECT id FROM events WHERE person_id = ?1 AND event_type = ?2
             ORDER BY rowid LIMIT 1",
            params![person_id, event_type],
            |row| row.get(0),
        )
        .optional()?;
    let place_id = resolve_place(conn, place)?;
    match existing {
        Some(event_id) => {
            conn.execute(
                "UPDATE events SET date = ?1, place_id = ?2 WHERE id = ?3",
                params![date, place_id.as_deref(), event_id],
            )?;
        }
        None if date.is_none() && place_id.is_none() => {}
        None => {
            let event_id = Uuid::new_v4().to_string();
            conn.execute(
                "INSERT INTO events (id, event_type, date, place_id, person_id)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![event_id, event_type, date, place_id.as_deref(), person_id],
            )?;
        }
    }
    Ok(())
}

/// Resolves a free-text place to a `places` row, creating it when needed.
pub(crate) fn resolve_place(
    conn: &Connection,
    name: Option<&str>,
) -> rusqlite::Result<Option<String>> {
    let Some(name) = name.map(str::trim).filter(|name| !name.is_empty()) else {
        return Ok(None);
    };
    if let Some(id) = conn
        .query_row(
            "SELECT id FROM places WHERE name = ?1",
            params![name],
            |row| row.get(0),
        )
        .optional()?
    {
        return Ok(Some(id));
    }
    let id = Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO places (id, name) VALUES (?1, ?2)",
        params![id, name],
    )?;
    Ok(Some(id))
}

fn find_family_with_free_slot(
    conn: &Connection,
    child_id: &str,
    role: ParentRole,
) -> rusqlite::Result<Option<String>> {
    let sql = match role {
        ParentRole::Father => {
            "SELECT f.id FROM families f
            JOIN family_children fc ON fc.family_id = f.id
            WHERE fc.child_id = ?1 AND f.husband_id IS NULL
            ORDER BY f.rowid LIMIT 1"
        }
        ParentRole::Mother => {
            "SELECT f.id FROM families f
            JOIN family_children fc ON fc.family_id = f.id
            WHERE fc.child_id = ?1 AND f.wife_id IS NULL
            ORDER BY f.rowid LIMIT 1"
        }
    };
    conn.query_row(sql, params![child_id], |row| row.get(0))
        .optional()
}

fn fill_slot(
    conn: &Connection,
    family_id: &str,
    role: ParentRole,
    person_id: &str,
) -> rusqlite::Result<()> {
    let sql = match role {
        ParentRole::Father => "UPDATE families SET husband_id = ?1 WHERE id = ?2",
        ParentRole::Mother => "UPDATE families SET wife_id = ?1 WHERE id = ?2",
    };
    conn.execute(sql, params![person_id, family_id])?;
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
        conn
    }

    fn details(given: &str, gender: &str) -> PersonDetails {
        PersonDetails::new(
            given,
            "",
            "Tester",
            "",
            gender,
            Some("1940".to_string()),
            None,
        )
    }

    fn save_draft(conn: &Connection, person_id: &str, details: &PersonDetails) {
        crate::db::drafts::save(conn, person_id, details).expect("draft save");
    }

    fn count(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |row| row.get(0))
            .expect("count query runs")
    }

    #[test]
    fn person_details_trim_names_and_blank_dates() {
        let trimmed = PersonDetails::new(
            "  Ada  ",
            "  Lynn  ",
            "  King ",
            "  Addy ",
            "F",
            Some("   ".to_string()),
            Some("1815".to_string()),
        );
        assert_eq!(trimmed.given_name, "Ada");
        assert_eq!(trimmed.middle_name, "Lynn");
        assert_eq!(trimmed.surname, "King");
        assert_eq!(trimmed.nickname, "Addy");
        assert_eq!(trimmed.birth_date, None, "blank dates normalise away");
        assert_eq!(trimmed.death_date.as_deref(), Some("1815"));
        assert_eq!(trimmed.display_name(), "Ada Lynn King");
        assert_eq!(PersonDetails::unnamed().display_name(), "(unnamed)");
    }

    #[test]
    fn stores_primary_prefix_and_suffix() {
        let mut conn = connection();
        let mut profile = details("Ada", "F");
        profile.name_prefix = "  Dr. ".to_string();
        profile.name_suffix = " Jr.  ".to_string();
        let id = insert_person(&mut conn, profile.clone()).expect("insert succeeds");
        let (prefix, suffix): (String, String) = conn
            .query_row(
                "SELECT name_prefix, name_suffix FROM people WHERE id = ?1",
                params![id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("name pieces");
        assert_eq!(prefix, "Dr.");
        assert_eq!(suffix, "Jr.");
        assert_eq!(
            PersonDetails {
                name_prefix: prefix,
                name_suffix: suffix,
                ..profile
            }
            .display_name(),
            "Dr. Ada Tester Jr."
        );
    }

    #[test]
    fn insert_person_stores_profile_and_birth_event() {
        let mut conn = connection();
        let profile = PersonDetails::new(
            "Ada",
            "Lynn",
            "King",
            "Addy",
            "F",
            Some("1940".to_string()),
            None,
        );
        let id = insert_person(&mut conn, profile).expect("insert succeeds");

        let (given, middle, surname, nickname, gender): (String, String, String, String, String) =
            conn.query_row(
                "SELECT given_name, middle_name, surname, nickname, gender
                 FROM people WHERE id = ?1",
                params![id],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )
            .expect("person row exists");
        assert_eq!(given, "Ada");
        assert_eq!(middle, "Lynn");
        assert_eq!(surname, "King");
        assert_eq!(nickname, "Addy");
        assert_eq!(gender, "F");

        let births = count(
            &conn,
            "SELECT COUNT(*) FROM events
             WHERE event_type = 'BIRTH' AND date = '1940'",
        );
        assert_eq!(births, 1, "the birth date lands in the events table");
        let deaths = count(
            &conn,
            "SELECT COUNT(*) FROM events WHERE event_type = 'DEATH'",
        );
        assert_eq!(deaths, 0, "no death event when the date is absent");
    }

    #[test]
    fn insert_person_rejects_unknown_gender() {
        let mut conn = connection();
        let error = insert_person(
            &mut conn,
            PersonDetails::new("X", "", "Y", "", "Z", None, None),
        )
        .expect_err("bad gender fails");
        assert!(
            error.to_string().contains("gender"),
            "message names the problem: {error}"
        );
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM people"), 0);
    }

    #[test]
    fn insert_person_normalises_valid_dates() {
        let mut conn = connection();
        let profile = PersonDetails::new(
            "Ada",
            "",
            "King",
            "",
            "F",
            Some("12 jan 1850".to_string()),
            Some("1852-03-04".to_string()),
        );
        let id = insert_person(&mut conn, profile).expect("insert succeeds");

        let stored = load_vital_dates(&conn).expect("vitals load");
        let vitals = stored.get(&id).expect("vitals exist");
        assert_eq!(vitals.birth.as_deref(), Some("12 JAN 1850"));
        assert_eq!(vitals.death.as_deref(), Some("4 MAR 1852"));
    }

    #[test]
    fn insert_person_rejects_invalid_dates() {
        let mut conn = connection();
        let error = insert_person(
            &mut conn,
            PersonDetails::new(
                "Ada",
                "",
                "King",
                "",
                "F",
                Some("31 FEB 1850".to_string()),
                None,
            ),
        )
        .expect_err("impossible date fails");
        assert!(
            error.to_string().contains("Birth date"),
            "message names the field: {error}"
        );
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM people"), 0);
    }

    #[test]
    fn update_person_rejects_invalid_dates() {
        let mut conn = connection();
        let id = insert_person(&mut conn, details("Ada", "F")).expect("insert succeeds");
        let edited = PersonDetails::new("Ada", "", "King", "", "F", None, Some("soon".to_string()));
        let error = update_person(&mut conn, &id, edited).expect_err("bad death date fails");
        assert!(
            error.to_string().contains("Death date"),
            "message names the field: {error}"
        );
    }

    #[test]
    fn update_person_refreshes_fields_and_vitals() {
        let mut conn = connection();
        let id = insert_person(&mut conn, details("Ada", "F")).expect("insert succeeds");
        conn.execute(
            "UPDATE people SET updated_at = '2000-01-01 00:00:00' WHERE id = ?1",
            params![id],
        )
        .expect("timestamp rewrite");

        let edited = PersonDetails::new(
            "Augusta",
            "Lee",
            "King",
            "Gus",
            "F",
            None,
            Some("1815".to_string()),
        );
        update_person(&mut conn, &id, edited).expect("update succeeds");

        let (given, middle, surname, nickname, updated): (String, String, String, String, String) =
            conn.query_row(
                "SELECT given_name, middle_name, surname, nickname, updated_at
                 FROM people WHERE id = ?1",
                params![id],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                    ))
                },
            )
            .expect("person row exists");
        assert_eq!(given, "Augusta");
        assert_eq!(middle, "Lee");
        assert_eq!(surname, "King");
        assert_eq!(nickname, "Gus");
        assert_ne!(updated, "2000-01-01 00:00:00", "updated_at is touched");

        let birth: Option<Option<String>> = conn
            .query_row(
                "SELECT date FROM events WHERE person_id = ?1 AND event_type = 'BIRTH'",
                params![id],
                |row| row.get(0),
            )
            .optional()
            .expect("birth query runs");
        assert_eq!(birth, Some(None), "the birth row survives, date cleared");
        let death: Option<String> = conn
            .query_row(
                "SELECT date FROM events WHERE person_id = ?1 AND event_type = 'DEATH'",
                params![id],
                |row| row.get(0),
            )
            .optional()
            .expect("death query runs");
        assert_eq!(death.as_deref(), Some("1815"), "the death row is created");
    }

    #[test]
    fn update_person_requires_a_known_person() {
        let mut conn = connection();
        let error =
            update_person(&mut conn, "ghost", details("Ada", "F")).expect_err("missing id fails");
        assert!(
            matches!(
                error,
                DbError::NotFound {
                    entity: "person",
                    ref id
                } if id == "ghost"
            ),
            "message says why: {error}"
        );
    }

    #[test]
    fn delete_person_cascades_and_prunes_empty_families() {
        let mut conn = connection();
        let father = insert_person(&mut conn, details("Otto", "M")).expect("father insert");
        let mother = insert_person(&mut conn, details("Ada", "F")).expect("mother insert");
        let child = insert_person(&mut conn, details("Kid", "U")).expect("child insert");
        conn.execute(
            "INSERT INTO families (id, husband_id, wife_id) VALUES ('fam-a', ?1, ?2)",
            params![father, mother],
        )
        .expect("family a");
        conn.execute(
            "INSERT INTO family_children (family_id, child_id) VALUES ('fam-a', ?1)",
            params![child],
        )
        .expect("child link");
        let shell = insert_person(&mut conn, details("Solo", "M")).expect("shell insert");
        conn.execute(
            "INSERT INTO families (id, husband_id) VALUES ('fam-b', ?1)",
            params![shell],
        )
        .expect("family b");
        conn.execute(
            "INSERT INTO sources (id, title) VALUES ('src-1', 'Src')",
            [],
        )
        .expect("source insert");
        conn.execute(
            "INSERT INTO citations (id, source_id) VALUES ('cite-1', 'src-1')",
            [],
        )
        .expect("citation insert");
        conn.execute(
            "INSERT INTO citation_links (citation_id, event_id)
             SELECT 'cite-1', id FROM events WHERE person_id = ?1 LIMIT 1",
            params![father],
        )
        .expect("citation attaches to the father's birth");

        delete_person(&mut conn, &shell).expect("shell delete prunes its family");
        delete_person(&mut conn, &father).expect("delete succeeds");

        let father_rows: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM people WHERE id = ?1",
                params![father],
                |row| row.get(0),
            )
            .expect("count query runs");
        assert_eq!(father_rows, 0, "person gone");
        let father_events: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM events WHERE person_id = ?1",
                params![father],
                |row| row.get(0),
            )
            .expect("count query runs");
        assert_eq!(father_events, 0, "events cascade away");
        assert_eq!(
            count(
                &conn,
                "SELECT COUNT(*) FROM citation_links WHERE citation_id = 'cite-1'"
            ),
            0,
            "citation links cascade away"
        );
        assert_eq!(
            count(&conn, "SELECT COUNT(*) FROM citations WHERE id = 'cite-1'"),
            1,
            "the reusable citation survives"
        );
        let husband: Option<String> = conn
            .query_row(
                "SELECT husband_id FROM families WHERE id = 'fam-a'",
                [],
                |row| row.get(0),
            )
            .expect("family a row");
        assert_eq!(husband, None, "spouse slots detach with SET NULL");
        assert_eq!(
            count(&conn, "SELECT COUNT(*) FROM family_children"),
            1,
            "children keep their links"
        );
        assert_eq!(
            count(&conn, "SELECT COUNT(*) FROM families WHERE id = 'fam-b'"),
            0,
            "childless two-empty-slot families are pruned"
        );
    }

    #[test]
    fn link_parent_fills_a_free_slot_before_creating_a_family() {
        let mut conn = connection();
        let child = insert_person(&mut conn, details("Kid", "U")).expect("child insert");
        let mother = insert_person(&mut conn, details("Ada", "F")).expect("mother insert");
        conn.execute(
            "INSERT INTO families (id, wife_id) VALUES ('fam-m', ?1)",
            params![mother],
        )
        .expect("mother-only family");
        conn.execute(
            "INSERT INTO family_children (family_id, child_id) VALUES ('fam-m', ?1)",
            params![child],
        )
        .expect("child link");

        let father = link_parent(&mut conn, &child, ParentRole::Father, details("Otto", "M"))
            .expect("father link succeeds");
        let slot: String = conn
            .query_row(
                "SELECT husband_id FROM families WHERE id = 'fam-m'",
                [],
                |row| row.get(0),
            )
            .expect("family row");
        assert_eq!(slot, father, "slot filled in place");

        let second = link_parent(&mut conn, &child, ParentRole::Father, details("Erich", "M"))
            .expect("second father link succeeds");
        assert_ne!(second, father);
        assert_eq!(
            count(&conn, "SELECT COUNT(*) FROM families"),
            2,
            "no free slot means a second family"
        );
        let links: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM family_children WHERE child_id = ?1",
                params![child],
                |row| row.get(0),
            )
            .expect("count query runs");
        assert_eq!(links, 2, "the child joins the new family too");
    }

    #[test]
    fn link_spouse_places_partners_by_gender() {
        let mut conn = connection();

        let male = insert_person(&mut conn, details("Otto", "M")).expect("male insert");
        let spouse_of_male =
            link_spouse(&mut conn, &male, details("Ada", "F")).expect("spouse of male");
        let (husband, wife): (Option<String>, Option<String>) = conn
            .query_row(
                "SELECT husband_id, wife_id FROM families ORDER BY rowid LIMIT 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("family row");
        assert_eq!(husband.as_deref(), Some(male.as_str()));
        assert_eq!(wife.as_deref(), Some(spouse_of_male.as_str()));

        let female = insert_person(&mut conn, details("Ada", "F")).expect("female insert");
        let spouse_of_female =
            link_spouse(&mut conn, &female, details("Otto", "M")).expect("spouse of female");
        let (husband, wife): (Option<String>, Option<String>) = conn
            .query_row(
                "SELECT husband_id, wife_id FROM families ORDER BY rowid DESC LIMIT 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("family row");
        assert_eq!(husband.as_deref(), Some(spouse_of_female.as_str()));
        assert_eq!(wife.as_deref(), Some(female.as_str()));

        let unknown = insert_person(&mut conn, details("Alex", "U")).expect("unknown insert");
        link_spouse(&mut conn, &unknown, details("Sam", "U")).expect("spouse of unknown");
        let (husband, wife): (Option<String>, Option<String>) = conn
            .query_row(
                "SELECT husband_id, wife_id FROM families ORDER BY rowid DESC LIMIT 1",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("family row");
        assert_eq!(
            husband.as_deref(),
            Some(unknown.as_str()),
            "unknown gender falls back to the husband slot"
        );
        assert!(wife.is_some());
    }

    #[test]
    fn link_child_uses_the_primary_family_and_creates_one_when_single() {
        let mut conn = connection();
        let father = insert_person(&mut conn, details("Otto", "M")).expect("father insert");
        let mother = insert_person(&mut conn, details("Ada", "F")).expect("mother insert");
        conn.execute(
            "INSERT INTO families (id, husband_id, wife_id) VALUES ('fam-p', ?1, ?2)",
            params![father, mother],
        )
        .expect("primary family");

        let linked = link_child(&mut conn, &father, details("Kid", "U")).expect("child link");
        let family: String = conn
            .query_row(
                "SELECT family_id FROM family_children WHERE child_id = ?1",
                params![linked],
                |row| row.get(0),
            )
            .expect("junction row");
        assert_eq!(family, "fam-p", "the child joins the existing family");

        let single = insert_person(&mut conn, details("Solo", "F")).expect("single insert");
        let born = link_child(&mut conn, &single, details("Babe", "U")).expect("new child");
        let (wife, links): (Option<String>, i64) = conn
            .query_row(
                "SELECT wife_id,
                 (SELECT COUNT(*) FROM family_children WHERE child_id = ?1)
                 FROM families ORDER BY rowid DESC LIMIT 1",
                params![born],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .expect("new family row");
        assert_eq!(wife.as_deref(), Some(single.as_str()), "own slot by gender");
        assert_eq!(links, 1, "and the child is linked");
    }

    #[test]
    fn load_vital_dates_groups_birth_and_death() {
        let mut conn = connection();
        let both = PersonDetails::new(
            "Ada",
            "",
            "King",
            "",
            "F",
            Some("1815".to_string()),
            Some("1852".to_string()),
        );
        let full = insert_person(&mut conn, both).expect("insert with both dates");
        let partial = insert_person(&mut conn, details("Kid", "U")).expect("birth only");
        let bare = insert_person(&mut conn, PersonDetails::unnamed()).expect("no events");

        let dates = load_vital_dates(&conn).expect("dates load");
        let full_dates = dates.get(&full).expect("full person present");
        assert_eq!(full_dates.birth.as_deref(), Some("1815"));
        assert_eq!(full_dates.death.as_deref(), Some("1852"));
        let partial_dates = dates.get(&partial).expect("partial person present");
        assert_eq!(partial_dates.birth.as_deref(), Some("1940"));
        assert_eq!(partial_dates.death, None);
        assert!(
            !dates.contains_key(&bare),
            "people without events are absent"
        );
    }

    #[test]
    fn places_round_trip_through_insert_and_update() {
        let mut conn = connection();
        let mut profile = details("Ada", "F");
        profile.birth_place = Some("London".to_string());
        profile.death_place = Some("Cuckfield".to_string());
        let id = insert_person(&mut conn, profile).expect("insert succeeds");

        let dates = load_vital_dates(&conn).expect("dates load");
        let vitals = dates.get(&id).expect("person has vitals");
        assert_eq!(vitals.birth.as_deref(), Some("1940"));
        assert_eq!(vitals.birth_place.as_deref(), Some("London"));
        assert_eq!(vitals.death.as_deref(), None, "no death date stored");
        assert_eq!(vitals.death_place.as_deref(), Some("Cuckfield"));
        let cleared = details("Ada", "F");
        update_person(&mut conn, &id, cleared.clone()).expect("clear update");

        let dates = load_vital_dates(&conn).expect("dates reload");
        let vitals = dates.get(&id).expect("person still has vitals");
        assert_eq!(vitals.birth_place, None, "blank places clear the columns");
        assert_eq!(vitals.death_place, None);
        let death_rows: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM events WHERE person_id = ?1 AND event_type = 'DEATH'",
                params![id],
                |row| row.get(0),
            )
            .expect("death count runs");
        assert_eq!(death_rows, 1, "clearing keeps the event row");

        update_person(&mut conn, &id, cleared.clone()).expect("second update succeeds");
    }
    #[test]
    fn extras_group_people_list_counts_and_note_preview() {
        let conn = connection();
        conn.execute_batch(
            "INSERT INTO people (id, given_name, surname, gender)
             VALUES ('p1', 'Ada', 'King', 'F'), ('p2', 'Charles', 'Babbage', 'M');
             INSERT INTO events (id, event_type, person_id) VALUES ('e1', 'BIRT', 'p1');
             INSERT INTO sources (id, title) VALUES ('s1', 'Source');
             INSERT INTO citations (id, source_id) VALUES ('c1', 's1');
             INSERT INTO citation_links (citation_id, event_id) VALUES ('c1', 'e1');
             INSERT INTO media (id, file_path) VALUES ('m1', 'photo.jpg');
             INSERT INTO media_links (media_id, person_id) VALUES ('m1', 'p1');
             INSERT INTO tasks (id, title) VALUES ('t1', 'Task');
             INSERT INTO task_links (task_id, person_id) VALUES ('t1', 'p1');
             INSERT INTO groups (id, name) VALUES ('g1', 'Group');
             INSERT INTO group_members (group_id, person_id) VALUES ('g1', 'p1');
             INSERT INTO associations (id, person_id, associate_id, relationship)
             VALUES ('a1', 'p1', 'p2', 'Friend');
             INSERT INTO notes (id, body, sort_order, person_id)
             VALUES ('n1', 'First line\nSecond line', 0, 'p1'),
                    ('n2', 'Third note', 1, 'p1');
             INSERT INTO alternate_names (id, person_id, given_name, surname, nickname)
             VALUES ('an1', 'p1', 'Augusta', 'King', 'Addy');",
        )
        .expect("extras insert");
        let extras = load_person_extras(&conn).expect("extras");
        let ada = extras.get("p1").expect("ada extras");
        assert_eq!(
            ada.notes_preview.as_deref(),
            Some("First line\nSecond line")
        );
        assert_eq!(ada.notes_text, "First line\nSecond line\nThird note");
        assert_eq!(ada.alternate_names, "Augusta King Addy");
        assert_eq!(ada.event_count, 1);
        assert_eq!(ada.citation_count, 1);
        assert_eq!(ada.media_count, 1);
        assert_eq!(ada.task_count, 1);
        assert_eq!(ada.group_count, 1);
        assert_eq!(ada.association_count, 1);
    }

    fn family_count(conn: &Connection) -> i64 {
        count(conn, "SELECT COUNT(*) FROM families")
    }

    #[test]
    fn link_existing_parent_attaches_and_rejects_conflicts() {
        let mut conn = connection();
        let child = insert_person(&mut conn, details("Kid", "U")).expect("child");
        let father = insert_person(&mut conn, details("Papa", "M")).expect("father");

        link_existing_parent(&mut conn, &child, &father, ParentRole::Father)
            .expect("link succeeds");
        let (husband, wife): (Option<String>, Option<String>) = conn
            .query_row("SELECT husband_id, wife_id FROM families", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .expect("family exists");
        assert_eq!(husband.as_deref(), Some(father.as_str()));
        assert_eq!(wife, None);

        let error = link_existing_parent(&mut conn, &child, &father, ParentRole::Father)
            .expect_err("duplicate rejected");
        assert!(error.to_string().contains("already a parent"), "{error}");

        let self_link = link_existing_parent(&mut conn, &child, &child, ParentRole::Father)
            .expect_err("self link rejected");
        assert!(self_link.to_string().contains("own parent"), "{self_link}");

        let mother = insert_person(&mut conn, details("Mama", "F")).expect("mother");
        let mismatch = link_existing_parent(&mut conn, &child, &mother, ParentRole::Father)
            .expect_err("gender mismatch rejected");
        assert!(mismatch.to_string().contains("Mother"), "{mismatch}");
    }

    #[test]
    fn link_existing_parent_rejects_cycles() {
        let mut conn = connection();
        let parent = insert_person(&mut conn, details("Parent", "U")).expect("parent");
        let child = insert_person(&mut conn, details("Child", "U")).expect("child");
        link_existing_parent(&mut conn, &child, &parent, ParentRole::Father)
            .expect("forward link succeeds");

        let error = link_existing_parent(&mut conn, &parent, &child, ParentRole::Father)
            .expect_err("cycle rejected");
        assert!(error.to_string().contains("cycle"), "{error}");
    }

    #[test]
    fn link_existing_child_attaches_and_rejects_cycles() {
        let mut conn = connection();
        let parent = insert_person(&mut conn, details("Parent", "U")).expect("parent");
        let child = insert_person(&mut conn, details("Child", "U")).expect("child");

        link_existing_child(&mut conn, &parent, &child).expect("link succeeds");
        assert_eq!(count(&conn, "SELECT COUNT(*) FROM family_children"), 1);

        let duplicate =
            link_existing_child(&mut conn, &parent, &child).expect_err("duplicate rejected");
        assert!(
            duplicate.to_string().contains("already a child"),
            "{duplicate}"
        );

        let cycle = link_existing_child(&mut conn, &child, &parent).expect_err("cycle rejected");
        assert!(cycle.to_string().contains("cycle"), "{cycle}");
    }

    #[test]
    fn link_existing_spouse_attaches_and_reuses_a_free_slot() {
        let mut conn = connection();
        let person = insert_person(&mut conn, details("Ada", "F")).expect("person");
        let spouse = insert_person(&mut conn, details("Otto", "M")).expect("spouse");

        link_existing_spouse(&mut conn, &person, &spouse).expect("link succeeds");
        assert_eq!(family_count(&conn), 1);
        let error =
            link_existing_spouse(&mut conn, &person, &spouse).expect_err("duplicate rejected");
        assert!(error.to_string().contains("already spouses"), "{error}");
        let self_link =
            link_existing_spouse(&mut conn, &person, &person).expect_err("self rejected");
        assert!(self_link.to_string().contains("own spouse"), "{self_link}");

        let single = insert_person(&mut conn, details("Solo", "M")).expect("single");
        let partner = insert_person(&mut conn, details("Other", "F")).expect("partner");
        conn.execute(
            "INSERT INTO families (id, husband_id, wife_id) VALUES ('f-solo', ?1, NULL)",
            params![single],
        )
        .expect("single-parent family");
        link_existing_spouse(&mut conn, &single, &partner).expect("slot link succeeds");
        assert_eq!(family_count(&conn), 2, "the free slot is reused");
        let wife: Option<String> = conn
            .query_row(
                "SELECT wife_id FROM families WHERE id = 'f-solo'",
                [],
                |row| row.get(0),
            )
            .expect("family readable");
        assert_eq!(wife.as_deref(), Some(partner.as_str()));
    }
    #[test]
    fn name_presence_accepts_either_part() {
        assert!(!PersonDetails::unnamed().has_name());

        let mut given_only = PersonDetails::unnamed();
        given_only.given_name = "Ada".to_string();
        assert!(given_only.has_name());

        let mut surname_only = PersonDetails::unnamed();
        surname_only.surname = "King".to_string();
        assert!(surname_only.has_name());

        let mut spaces = PersonDetails::unnamed();
        spaces.given_name = "   ".to_string();
        assert!(!spaces.has_name());
    }

    #[test]
    fn update_person_rejects_blank_names() {
        let mut conn = connection();
        let id = insert_person(&mut conn, details("Ada", "F")).expect("insert succeeds");
        let mut blank = details("", "F");
        blank.surname = String::new();

        let error = update_person(&mut conn, &id, blank).expect_err("blank name rejected");
        assert!(error.to_string().contains("first or last name"), "{error}");
        let stored: String = conn
            .query_row(
                "SELECT given_name FROM people WHERE id = ?1",
                params![id],
                |row| row.get(0),
            )
            .expect("name readable");
        assert_eq!(stored, "Ada", "the stored name is untouched");
    }

    #[test]
    fn relation_creation_requires_a_name() {
        let mut conn = connection();
        let child = insert_person(&mut conn, details("Kid", "U")).expect("child");
        let blank = PersonDetails::unnamed();

        let error = link_parent(&mut conn, &child, ParentRole::Father, blank.clone())
            .expect_err("blank parent rejected");
        assert!(error.to_string().contains("first or last name"), "{error}");
        let error =
            link_spouse(&mut conn, &child, blank.clone()).expect_err("blank spouse rejected");
        assert!(error.to_string().contains("first or last name"), "{error}");
        let error = link_child(&mut conn, &child, blank).expect_err("blank child rejected");
        assert!(error.to_string().contains("first or last name"), "{error}");
        assert_eq!(
            count(&conn, "SELECT COUNT(*) FROM people"),
            1,
            "no blank person was inserted"
        );
    }

    #[test]
    fn audited_update_writes_the_log_and_clears_the_draft() {
        use crate::model::audit::{AuditAction, AuditEntry, person_diff};
        use serde_json::json;

        let mut conn = connection();
        let id = insert_person(&mut conn, details("Ada", "F")).expect("insert");
        let old = load_person_details(&conn, &id)
            .expect("load")
            .expect("person");
        let new = details("Augusta", "F");
        save_draft(&conn, &id, &new);
        let draft = crate::db::drafts::load(&conn, &id)
            .expect("draft")
            .expect("draft exists");

        let entry = AuditEntry {
            user_id: "Ada".to_string(),
            entity_type: "person".to_string(),
            entity_id: id.clone(),
            entity_label: new.display_name(),
            action: AuditAction::Updated,
            category: Some("typos".to_string()),
            explanation: "fixed".to_string(),
            diff: person_diff(&old, &new),
        };
        update_person_audited(
            &mut conn,
            &id,
            new,
            Some(&entry),
            Some(draft.base_payload.as_str()),
        )
        .expect("audited update");

        assert_eq!(
            crate::db::audit::count(&conn, &crate::model::audit::AuditFilter::default())
                .expect("count"),
            1
        );
        assert!(
            crate::db::drafts::load(&conn, &id)
                .expect("draft lookup")
                .is_none(),
            "the committed save clears the draft"
        );
        let payload: String = conn
            .query_row("SELECT diff_payload FROM audit_logs", [], |row| row.get(0))
            .expect("diff");
        let diff: serde_json::Value = serde_json::from_str(&payload).expect("json");
        assert_eq!(diff["fields"]["given_name"]["to"], json!("Augusta"));
    }

    #[test]
    fn audited_update_rejects_a_stale_draft_base() {
        use crate::model::audit::{AuditAction, AuditEntry, person_diff};

        let mut conn = connection();
        let id = insert_person(&mut conn, details("Ada", "F")).expect("insert");
        let old = load_person_details(&conn, &id)
            .expect("load")
            .expect("person");
        let new = details("Augusta", "F");
        save_draft(&conn, &id, &new);
        let draft = crate::db::drafts::load(&conn, &id)
            .expect("draft")
            .expect("draft exists");
        conn.execute(
            "UPDATE people SET given_name = 'Changed' WHERE id = ?1",
            params![id],
        )
        .expect("simulate a background edit");

        let entry = AuditEntry {
            user_id: "Ada".to_string(),
            entity_type: "person".to_string(),
            entity_id: id.clone(),
            entity_label: new.display_name(),
            action: AuditAction::Updated,
            category: None,
            explanation: "fixed".to_string(),
            diff: person_diff(&old, &new),
        };
        let error = update_person_audited(
            &mut conn,
            &id,
            new,
            Some(&entry),
            Some(draft.base_payload.as_str()),
        )
        .expect_err("stale base is rejected");
        assert!(
            matches!(error, DbError::Conflict(_)),
            "message says why: {error}"
        );
        assert_eq!(
            crate::db::audit::count(&conn, &crate::model::audit::AuditFilter::default())
                .expect("count"),
            0,
            "a rejected update writes no audit row"
        );
    }

    #[test]
    fn loads_one_person_and_its_vitals() {
        let mut conn = connection();
        let id = insert_person(&mut conn, details("Ada", "F")).expect("insert succeeds");

        let person = load_person(&conn, &id)
            .expect("person query runs")
            .expect("person exists");
        assert_eq!(person.given_name, "Ada");
        assert_eq!(person.surname, "Tester");

        let vitals = load_vital_dates_for(&conn, &id).expect("vitals load");
        assert_eq!(vitals.birth.as_deref(), Some("1940"));
        assert_eq!(vitals.birth_events, 1);

        assert!(load_person(&conn, "missing").expect("query runs").is_none());
    }
}

/// Loads a person's editable profile together with their birth and death data.
pub fn load_person_details(conn: &Connection, person_id: &str) -> DbResult<Option<PersonDetails>> {
    let row = conn
        .query_row(
            "SELECT given_name, middle_name, surname, nickname,
                    name_prefix, name_suffix, gender
             FROM people WHERE id = ?1",
            params![person_id],
            |row| {
                Ok(PersonDetails {
                    given_name: row.get(0)?,
                    middle_name: row.get(1)?,
                    surname: row.get(2)?,
                    nickname: row.get(3)?,
                    name_prefix: row.get(4)?,
                    name_suffix: row.get(5)?,
                    gender: row.get(6)?,
                    birth_date: None,
                    birth_place: None,
                    death_date: None,
                    death_place: None,
                })
            },
        )
        .optional()?;
    let Some(mut details) = row else {
        return Ok(None);
    };
    let vitals = load_vital_dates_for(conn, person_id)?;
    details.birth_date = vitals.birth;
    details.birth_place = vitals.birth_place;
    details.death_date = vitals.death;
    details.death_place = vitals.death_place;
    Ok(Some(details))
}

/// Aggregated values for the configurable People list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PersonExtras {
    pub notes_preview: Option<String>,
    pub notes_text: String,
    pub alternate_names: String,
    pub event_count: i64,
    pub citation_count: i64,
    pub media_count: i64,
    pub task_count: i64,
    pub group_count: i64,
    pub association_count: i64,
}

/// Loads grouped People-list extras for every person.
pub fn load_person_extras(conn: &Connection) -> DbResult<HashMap<String, PersonExtras>> {
    let mut extras: HashMap<String, PersonExtras> = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT person_id, body, COUNT(*) OVER (PARTITION BY person_id)
             FROM notes WHERE person_id IS NOT NULL
             ORDER BY person_id, sort_order, rowid",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, i64>(2)?,
        ))
    })?;
    for row in rows {
        let (person_id, body, _) = row?;
        let entry = extras.entry(person_id).or_default();
        if entry.notes_preview.is_none() {
            entry.notes_preview = Some(body.clone());
        }
        if !entry.notes_text.is_empty() {
            entry.notes_text.push('\n');
        }
        entry.notes_text.push_str(&body);
    }

    let mut stmt = conn.prepare(
        "SELECT person_id, prefix, given_name, middle_name, surname, suffix, nickname
             FROM alternate_names ORDER BY person_id, sort_order, rowid",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            crate::model::name::full_name(
                &row.get::<_, String>(1)?,
                &row.get::<_, String>(2)?,
                &row.get::<_, String>(3)?,
                &row.get::<_, String>(4)?,
                &row.get::<_, String>(5)?,
            ),
            row.get::<_, String>(6)?,
        ))
    })?;
    for row in rows {
        let (person_id, name, nickname) = row?;
        let entry = extras.entry(person_id).or_default();
        if !entry.alternate_names.is_empty() {
            entry.alternate_names.push(' ');
        }
        entry.alternate_names.push_str(&name);
        if !nickname.trim().is_empty() {
            entry.alternate_names.push(' ');
            entry.alternate_names.push_str(nickname.trim());
        }
    }

    for (column, field) in [
        (
            "SELECT person_id, COUNT(*) FROM events WHERE person_id IS NOT NULL GROUP BY person_id",
            "events",
        ),
        (
            "SELECT l.person_id, COUNT(*) FROM media_links l WHERE l.person_id IS NOT NULL GROUP BY l.person_id",
            "media",
        ),
        (
            "SELECT l.person_id, COUNT(*) FROM task_links l WHERE l.person_id IS NOT NULL GROUP BY l.person_id",
            "tasks",
        ),
        (
            "SELECT person_id, COUNT(*) FROM group_members GROUP BY person_id",
            "groups",
        ),
        (
            "SELECT person_id, COUNT(*) FROM associations GROUP BY person_id",
            "associations",
        ),
    ] {
        let mut stmt = conn.prepare(column)?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })?;
        for row in rows {
            let (person_id, count) = row?;
            let entry = extras.entry(person_id).or_default();
            match field {
                "events" => entry.event_count = count,
                "media" => entry.media_count = count,
                "tasks" => entry.task_count = count,
                "groups" => entry.group_count = count,
                "associations" => entry.association_count = count,
                _ => {}
            }
        }
    }

    let mut stmt = conn.prepare(
        "SELECT e.person_id, COUNT(DISTINCT cl.citation_id)
             FROM events e JOIN citation_links cl ON cl.event_id = e.id
             WHERE e.person_id IS NOT NULL GROUP BY e.person_id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
    })?;
    for row in rows {
        let (person_id, count) = row?;
        extras.entry(person_id).or_default().citation_count += count;
    }
    let mut stmt = conn.prepare(
        "SELECT p.id, COUNT(DISTINCT cl.citation_id)
             FROM people p
             JOIN families f ON f.husband_id = p.id OR f.wife_id = p.id
             JOIN events e ON e.family_id = f.id
             JOIN citation_links cl ON cl.event_id = e.id
             GROUP BY p.id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
    })?;
    for row in rows {
        let (person_id, count) = row?;
        extras.entry(person_id).or_default().citation_count += count;
    }
    Ok(extras)
}

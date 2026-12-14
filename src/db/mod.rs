//! Local storage layer: SQLite schema, connection setup and entity models.

pub mod albums;
pub mod associations;
pub mod audit;
pub mod bookmarks;
pub mod citations;
pub mod dataclean;
pub mod drafts;
mod error;
pub mod events;
pub mod facts;
pub mod find;
pub mod focused;
pub mod geocode_cache;
pub mod groups;
pub mod labels;
pub mod lds;
pub mod maintenance;
pub mod media;
pub mod merge;
mod migrations;
pub mod models;
pub mod names;
pub mod notes;
pub mod participants;
pub mod people;
pub mod people_page;
pub mod places;
pub mod privacy;
pub mod problems;
pub mod records;
pub mod repositories;
pub mod schema;
pub mod search_replace;
pub mod semantic;
pub mod settings;
pub mod sources;
pub mod statistics;
pub mod tasks;

pub use error::{DbError, DbResult};
pub use models::{Citation, Event, Family, Pedigree, Person};
pub use schema::init_db;

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, Transaction, TransactionBehavior};

use crate::model::tree_scale::TreeScale;

/// How long a connection waits for another writer before reporting
/// `database is locked`. rusqlite installs this timeout itself today, but
/// the default is documented as subject to change, so pin it.
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// Opens a connection to the database at `path` with the pragmas every
/// stemma-flow connection requires: WAL journaling, enforced foreign keys,
/// a busy timeout and WAL-safe durability.
///
/// Must be used instead of [`Connection::open`] directly; schema tests rely
/// on the foreign-key pragma to reject orphaned rows. The raw opens in
/// `backup` are deliberate: they work on DELETE-journal share snapshots.
pub fn open_connection(path: impl AsRef<Path>) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    conn.busy_timeout(BUSY_TIMEOUT)?;
    // WAL is persistent in the file. Fresh files and restored backups are
    // written in rollback mode, so switch when needed instead of re-issuing
    // the pragma on every open.
    let journal: String = conn.pragma_query_value(None, "journal_mode", |row| row.get(0))?;
    if !journal.eq_ignore_ascii_case("wal") {
        conn.pragma_update(None, "journal_mode", "WAL")?;
    }
    // Per-connection settings. In WAL, NORMAL drops one fsync per commit and
    // only trades away power-loss (not process-crash) durability.
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA synchronous = NORMAL;
         PRAGMA cache_size = -65536;
         PRAGMA mmap_size = 268435456;",
    )?;
    Ok(conn)
}

/// Starts a write transaction that takes the writer lock immediately.
///
/// A deferred read-then-write transaction can fail with
/// `SQLITE_BUSY_SNAPSHOT` after a concurrent commit; the busy handler is not
/// consulted for that error and retrying the statement is useless, so write
/// paths ask for the lock up front and let the busy timeout do its job.
pub fn write_transaction(conn: &mut Connection) -> rusqlite::Result<Transaction<'_>> {
    conn.transaction_with_behavior(TransactionBehavior::Immediate)
}

/// Everything the canvas needs to lay out a family tree, in rowid order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FamilyTree {
    pub people: Vec<Person>,
    pub families: Vec<Family>,
    /// `(family_id, child_id)` pairs from the junction table.
    pub child_links: Vec<(String, String)>,
}

/// Columns that make up a full [`Person`] row, in schema order.
pub(crate) const PERSON_COLUMNS: &str = "id, given_name, middle_name, surname, nickname, name_prefix, name_suffix, \
     gender, created_at, updated_at";

/// Maps one `people` row by column name, independent of SELECT order.
pub(crate) fn person_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Person> {
    Ok(Person {
        id: row.get("id")?,
        given_name: row.get("given_name")?,
        middle_name: row.get("middle_name")?,
        surname: row.get("surname")?,
        nickname: row.get("nickname")?,
        name_prefix: row.get("name_prefix")?,
        name_suffix: row.get("name_suffix")?,
        gender: row.get("gender")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}

/// Loads people, families and child links ordered by rowid, so repeated
/// loads produce identical canvas layouts.
pub fn load_family_tree(conn: &Connection) -> rusqlite::Result<FamilyTree> {
    let mut people = Vec::new();
    let sql = format!("SELECT {PERSON_COLUMNS} FROM people ORDER BY rowid");
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], person_from_row)?;
    for row in rows {
        people.push(row?);
    }

    let mut families = Vec::new();
    let mut stmt =
        conn.prepare("SELECT id, husband_id, wife_id, created_at FROM families ORDER BY rowid")?;
    let rows = stmt.query_map([], |row| {
        Ok(Family {
            id: row.get(0)?,
            husband_id: row.get(1)?,
            wife_id: row.get(2)?,
            created_at: row.get(3)?,
        })
    })?;
    for row in rows {
        families.push(row?);
    }

    let mut child_links = Vec::new();
    let mut stmt =
        conn.prepare("SELECT family_id, child_id FROM family_children ORDER BY rowid")?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    for row in rows {
        child_links.push(row?);
    }

    Ok(FamilyTree {
        people,
        families,
        child_links,
    })
}

/// Checks that the core tree tables and columns are queryable without
/// materialising any rows.
///
/// Opening a tree uses this instead of [`load_family_tree`] so a very large
/// database is validated in constant time.
pub fn validate_tree(conn: &Connection) -> rusqlite::Result<()> {
    let people = format!("SELECT {PERSON_COLUMNS} FROM people LIMIT 0");
    conn.prepare(&people)?;
    conn.prepare("SELECT id, husband_id, wife_id, created_at FROM families LIMIT 0")?;
    conn.prepare("SELECT family_id, child_id FROM family_children LIMIT 0")?;
    conn.prepare("SELECT id, event_type, person_id, family_id FROM events LIMIT 0")?;
    Ok(())
}

/// Counts the records shown on the large-tree landing view.
///
/// These aggregate queries are cheap compared with loading the rows and are
/// also used by the scale policy before any full-tree work starts.
pub fn tree_scale(conn: &Connection) -> rusqlite::Result<TreeScale> {
    let people = conn.query_row("SELECT COUNT(*) FROM people", [], |row| row.get(0))?;
    let families = conn.query_row("SELECT COUNT(*) FROM families", [], |row| row.get(0))?;
    let events = conn.query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))?;
    Ok(TreeScale {
        people,
        families,
        events,
    })
}

/// Date and place of a family's marriage, when a `MARRIAGE` event exists.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MarriageInfo {
    pub event_id: Option<String>,
    pub date: Option<String>,
    pub place: Option<String>,
}

/// Maps each family id to its first `MARRIAGE` event, in rowid order, so
/// repeated loads produce identical inspector output.
pub fn load_marriage_details(conn: &Connection) -> rusqlite::Result<HashMap<String, MarriageInfo>> {
    let mut marriages = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT e.family_id, e.id, e.date, p.name
         FROM events e
         LEFT JOIN places p ON p.id = e.place_id
         WHERE e.event_type = 'MARRIAGE' AND e.family_id IS NOT NULL
         ORDER BY e.rowid",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<String>>(2)?,
            row.get::<_, Option<String>>(3)?,
        ))
    })?;
    for row in rows {
        let (family_id, event_id, date, place) = row?;
        marriages.entry(family_id).or_insert(MarriageInfo {
            event_id: Some(event_id),
            date,
            place,
        });
    }
    Ok(marriages)
}

#[cfg(test)]
mod tests;

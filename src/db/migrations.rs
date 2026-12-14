//! In-place upgrades from older schema versions.

use std::collections::HashMap;

use rusqlite::{Connection, Transaction, TransactionBehavior, params};
use uuid::Uuid;

use super::schema::{
    ALTERNATE_NAMES_INDEX_SQL, ALTERNATE_NAMES_TABLE_SQL, ASSOCIATIONS_INDEXES_SQL,
    ASSOCIATIONS_TABLE_SQL, CITATION_LINKS_INDEXES_SQL, CITATION_LINKS_TABLE_SQL, CORE_TABLES_SQL,
    EVENT_ASSOCIATIONS_INDEXES_SQL, EVENT_ASSOCIATIONS_TABLE_SQL, EVENT_PARTICIPANTS_INDEX_SQL,
    EVENT_PARTICIPANTS_TABLE_SQL, FACT_ROLES_TABLE_SQL, FACT_TAG_INDEX_SQL, INDEXES_SQL,
    LINK_TABLES_SQL, NOTES_INDEXES_SQL, NOTES_TABLE_SQL, PROBLEM_DISMISSALS_TABLE_SQL,
    TREE_SETTINGS_TABLE_SQL, V3_COLUMNS, V3_INDEXES_SQL, V3_TABLES_SQL, V4_TABLES_SQL, V5_COLUMNS,
    ensure_column, seed_source_templates,
};

/// Upgrades a v1 database (source titles and places stored as text) to v2.
pub(super) fn migrate_v1_to_v2(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    tx.execute_batch("PRAGMA defer_foreign_keys = ON;")?;
    tx.execute_batch(CORE_TABLES_SQL)?;
    super::facts::seed_fact_types(&tx)?;
    migrate_places(&tx)?;
    rebuild_citations(&tx)?;
    tx.execute_batch(LINK_TABLES_SQL)?;
    tx.execute_batch(INDEXES_SQL)?;
    tx.pragma_update(None, "user_version", 2)?;
    tx.commit()
}

/// Adds the v3 source/citation fields and the repository link table.
pub(super) fn migrate_v2_to_v3(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    tx.execute_batch("PRAGMA defer_foreign_keys = ON;")?;
    for (table, column, definition) in V3_COLUMNS {
        ensure_column(&tx, table, column, definition)?;
    }
    tx.execute_batch(V3_TABLES_SQL)?;
    tx.execute_batch(V3_INDEXES_SQL)?;
    tx.execute_batch(
        "INSERT OR IGNORE INTO source_repositories (source_id, repository_id)
         SELECT id, repository_id FROM sources WHERE repository_id IS NOT NULL;",
    )?;
    tx.pragma_update(None, "user_version", 3)?;
    tx.commit()
}

/// Adds the source template catalogue and seeds the built-ins.
pub(super) fn migrate_v3_to_v4(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    tx.execute_batch(V4_TABLES_SQL)?;
    seed_source_templates(&tx)?;
    tx.pragma_update(None, "user_version", 4)?;
    tx.commit()
}

/// Adds the free-form citation output columns.
pub(super) fn migrate_v4_to_v5(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    for (table, column, definition) in V5_COLUMNS {
        ensure_column(&tx, table, column, definition)?;
    }
    tx.pragma_update(None, "user_version", 5)?;
    tx.commit()
}

/// Moves citation attachments into the v6 link table.
pub(super) fn migrate_v5_to_v6(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    tx.execute_batch(CITATION_LINKS_TABLE_SQL)?;
    tx.execute_batch(CITATION_LINKS_INDEXES_SQL)?;
    tx.execute_batch(
        "INSERT OR IGNORE INTO citation_links (citation_id, event_id)
         SELECT id, event_id FROM citations WHERE event_id IS NOT NULL;
         UPDATE citations SET event_id = NULL WHERE event_id IS NOT NULL;",
    )?;
    tx.pragma_update(None, "user_version", 6)?;
    tx.commit()
}

/// Adds fact scope/kind columns and refreshes the built-in catalogue.
pub(super) fn migrate_v6_to_v7(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    ensure_column(
        &tx,
        "fact_types",
        "scope",
        "TEXT NOT NULL DEFAULT 'person' CHECK (scope IN ('person', 'family', 'both'))",
    )?;
    ensure_column(
        &tx,
        "fact_types",
        "kind",
        "TEXT NOT NULL DEFAULT 'event' CHECK (kind IN ('event', 'attribute'))",
    )?;
    super::facts::seed_fact_types(&tx)?;
    tx.pragma_update(None, "user_version", 7)?;
    tx.commit()
}

/// Adds fact roles and the unique GEDCOM-tag index.
pub(super) fn migrate_v7_to_v8(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    tx.execute_batch(
        "UPDATE fact_types SET gedcom_tag = NULL
         WHERE gedcom_tag IS NOT NULL AND trim(gedcom_tag) <> ''
           AND rowid NOT IN (
               SELECT MIN(rowid) FROM fact_types
               WHERE gedcom_tag IS NOT NULL AND trim(gedcom_tag) <> ''
               GROUP BY gedcom_tag
           );",
    )?;
    tx.execute_batch(FACT_ROLES_TABLE_SQL)?;
    tx.execute_batch(FACT_TAG_INDEX_SQL)?;
    tx.pragma_update(None, "user_version", 8)?;
    tx.commit()
}

/// Adds event participants for shared events and witnesses.
pub(super) fn migrate_v8_to_v9(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    tx.execute_batch(EVENT_PARTICIPANTS_TABLE_SQL)?;
    tx.execute_batch(EVENT_PARTICIPANTS_INDEX_SQL)?;
    tx.pragma_update(None, "user_version", 9)?;
    tx.commit()
}

/// Adds person/event privacy flags and the living override.
pub(super) fn migrate_v9_to_v10(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    ensure_column(
        &tx,
        "people",
        "private",
        "INTEGER NOT NULL DEFAULT 0 CHECK (private IN (0, 1))",
    )?;
    ensure_column(
        &tx,
        "people",
        "living_override",
        "INTEGER CHECK (living_override IN (0, 1))",
    )?;
    ensure_column(
        &tx,
        "events",
        "private",
        "INTEGER NOT NULL DEFAULT 0 CHECK (private IN (0, 1))",
    )?;
    tx.pragma_update(None, "user_version", 10)?;
    tx.commit()
}

/// Adds primary name pieces and alternate names.
pub(super) fn migrate_v10_to_v11(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    ensure_column(&tx, "people", "name_prefix", "TEXT NOT NULL DEFAULT ''")?;
    ensure_column(&tx, "people", "name_suffix", "TEXT NOT NULL DEFAULT ''")?;
    tx.execute_batch(ALTERNATE_NAMES_TABLE_SQL)?;
    tx.execute_batch(ALTERNATE_NAMES_INDEX_SQL)?;
    tx.pragma_update(None, "user_version", 11)?;
    tx.commit()
}

/// Adds the per-tree settings table.
pub(super) fn migrate_v11_to_v12(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    tx.execute_batch(TREE_SETTINGS_TABLE_SQL)?;
    tx.pragma_update(None, "user_version", 12)?;
    tx.commit()
}

/// Adds first-class notes and moves the legacy note columns into them.
pub(super) fn migrate_v12_to_v13(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    let people_notes = has_column(conn, "people", "notes")?;
    let citation_notes = has_column(conn, "citations", "notes")?;
    let place_notes = has_column(conn, "places", "notes")?;
    tx.execute_batch(NOTES_TABLE_SQL)?;
    tx.execute_batch(NOTES_INDEXES_SQL)?;
    if people_notes {
        tx.execute_batch(
            "INSERT INTO notes (id, body, sort_order, person_id)
             SELECT lower(hex(randomblob(16))), notes, 0, id
             FROM people WHERE trim(notes) <> '';
             ALTER TABLE people DROP COLUMN notes;",
        )?;
    }
    if citation_notes {
        tx.execute_batch(
            "INSERT INTO notes (id, body, sort_order, citation_id)
             SELECT lower(hex(randomblob(16))), notes, 0, id
             FROM citations WHERE notes IS NOT NULL AND trim(notes) <> '';
             ALTER TABLE citations DROP COLUMN notes;",
        )?;
    }
    if place_notes {
        tx.execute_batch(
            "INSERT INTO notes (id, body, sort_order, place_id)
             SELECT lower(hex(randomblob(16))), notes, 0, id
             FROM places WHERE notes IS NOT NULL AND trim(notes) <> '';
             ALTER TABLE places DROP COLUMN notes;",
        )?;
    }
    tx.pragma_update(None, "user_version", 13)?;
    tx.commit()
}

/// Adds directed person associations.
pub(super) fn migrate_v13_to_v14(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    tx.execute_batch(ASSOCIATIONS_TABLE_SQL)?;
    tx.execute_batch(ASSOCIATIONS_INDEXES_SQL)?;
    tx.pragma_update(None, "user_version", 14)?;
    tx.commit()
}

/// Adds directed associations attached to events.
pub(super) fn migrate_v14_to_v15(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    tx.execute_batch(EVENT_ASSOCIATIONS_TABLE_SQL)?;
    tx.execute_batch(EVENT_ASSOCIATIONS_INDEXES_SQL)?;
    tx.pragma_update(None, "user_version", 15)?;
    tx.commit()
}

/// Adds the parentage type to child-to-family links.
pub(super) fn migrate_v15_to_v16(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    ensure_column(
        &tx,
        "family_children",
        "pedigree",
        "TEXT NOT NULL DEFAULT 'unknown'",
    )?;
    tx.pragma_update(None, "user_version", 16)?;
    tx.commit()
}

/// Adds persisted dismissal state for research problem alerts.
pub(super) fn migrate_v16_to_v17(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    tx.execute_batch(PROBLEM_DISMISSALS_TABLE_SQL)?;
    tx.pragma_update(None, "user_version", 17)?;
    tx.commit()
}

/// Adds optional person-search rules to named groups.
pub(super) fn migrate_v17_to_v18(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    ensure_column(&tx, "groups", "rule", "TEXT")?;
    tx.pragma_update(None, "user_version", 18)?;
    tx.commit()
}

/// Adds group colours and independent person labels.
pub(super) fn migrate_v18_to_v19(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    ensure_column(&tx, "groups", "color", "INTEGER")?;
    tx.execute_batch(super::schema::LABELS_TABLE_SQL)?;
    tx.execute_batch(super::schema::PERSON_LABELS_TABLE_SQL)?;
    tx.pragma_update(None, "user_version", 19)?;
    tx.commit()
}

/// Adds persistent person bookmarks.
pub(super) fn migrate_v19_to_v20(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    tx.execute_batch(super::schema::BOOKMARKS_TABLE_SQL)?;
    tx.pragma_update(None, "user_version", 20)?;
    tx.commit()
}

/// Adds the tree-local geocoding cache.
pub(super) fn migrate_v20_to_v21(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    tx.execute_batch(super::schema::GEOCODE_CACHE_TABLE_SQL)?;
    tx.pragma_update(None, "user_version", 21)?;
    tx.commit()
}

/// Adds per-person and general media albums.
pub(super) fn migrate_v21_to_v22(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    tx.execute_batch(super::schema::ALBUMS_SQL)?;
    tx.pragma_update(None, "user_version", 22)?;
    tx.commit()
}

/// Adds the optional primary portrait link on people.
pub(super) fn migrate_v22_to_v23(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    ensure_column(
        &tx,
        "people",
        "portrait_media_id",
        "TEXT REFERENCES media(id) ON DELETE SET NULL",
    )?;
    tx.pragma_update(None, "user_version", 23)?;
    tx.commit()
}

/// Adds the audit log and person draft tables, plus a stable tree id.
pub(super) fn migrate_v23_to_v24(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    tx.execute_batch(super::schema::AUDIT_LOGS_TABLE_SQL)?;
    tx.execute_batch(super::schema::PERSON_DRAFTS_TABLE_SQL)?;
    tx.execute(
        "INSERT OR IGNORE INTO tree_settings (key, value) VALUES ('tree_id', ?1)",
        params![Uuid::new_v4().to_string()],
    )?;
    tx.pragma_update(None, "user_version", 24)?;
    tx.commit()
}

/// Adds hierarchical place metadata, alternate names and dates.
pub(super) fn migrate_v24_to_v25(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    ensure_column(&tx, "places", "place_type", "TEXT")?;
    ensure_column(
        &tx,
        "places",
        "parent_place_id",
        "TEXT REFERENCES places(id) ON DELETE SET NULL",
    )?;
    ensure_column(&tx, "places", "date", "TEXT")?;
    tx.execute_batch(super::schema::PLACE_NAMES_TABLE_SQL)?;
    tx.execute_batch(super::schema::PLACE_NAMES_INDEX_SQL)?;
    tx.execute_batch(super::schema::PLACES_PARENT_INDEX_SQL)?;
    tx.pragma_update(None, "user_version", 25)?;
    tx.commit()
}

/// Adds repository type, email and website contact fields.
pub(super) fn migrate_v25_to_v26(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    ensure_column(&tx, "repositories", "repository_type", "TEXT")?;
    ensure_column(&tx, "repositories", "email", "TEXT")?;
    ensure_column(&tx, "repositories", "web", "TEXT")?;
    tx.pragma_update(None, "user_version", 26)?;
    tx.commit()
}

/// Adds LDS ordinance detail columns to events.
pub(super) fn migrate_v26_to_v27(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    ensure_column(&tx, "events", "temple", "TEXT")?;
    ensure_column(&tx, "events", "lds_status", "TEXT")?;
    ensure_column(
        &tx,
        "events",
        "sealing_family_id",
        "TEXT REFERENCES families(id) ON DELETE SET NULL",
    )?;
    tx.pragma_update(None, "user_version", 27)?;
    tx.commit()
}

/// Adds the partial vital-event and typed family-event indexes.
pub(super) fn migrate_v27_to_v28(conn: &Connection) -> rusqlite::Result<()> {
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
    tx.execute_batch(INDEXES_SQL)?;
    tx.pragma_update(None, "user_version", 28)?;
    tx.commit()
}

/// Copies distinct event places into `places` and links the events.
fn migrate_places(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    let mut stmt = tx.prepare(
        "SELECT DISTINCT trim(place) FROM events
         WHERE place IS NOT NULL AND trim(place) <> ''",
    )?;
    let names = stmt
        .query_map([], |row| row.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    drop(stmt);

    let mut by_name: HashMap<String, String> = HashMap::with_capacity(names.len());
    for name in names {
        let id = Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO places (id, name) VALUES (?1, ?2)",
            params![id, name],
        )?;
        by_name.insert(name, id);
    }

    tx.execute_batch(
        "ALTER TABLE events ADD COLUMN place_id TEXT REFERENCES places(id) ON DELETE SET NULL;",
    )?;
    for (name, id) in by_name {
        tx.execute(
            "UPDATE events SET place_id = ?1 WHERE place IS NOT NULL AND trim(place) = ?2",
            params![id, name],
        )?;
    }
    tx.execute_batch("ALTER TABLE events DROP COLUMN place;")?;
    Ok(())
}

/// Extracts sources from citation titles and rebuilds `citations` with a
/// `source_id` foreign key.
fn rebuild_citations(tx: &Transaction<'_>) -> rusqlite::Result<()> {
    let mut stmt = tx.prepare(
        "SELECT id, source_title, page_or_reference, notes, event_id
         FROM citations ORDER BY rowid",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    drop(stmt);

    let mut sources: HashMap<(String, Option<String>), String> = HashMap::new();
    for (_, title, _, notes, _) in &rows {
        let slot = sources.entry((title.clone(), notes.clone())).or_default();
        if !slot.is_empty() {
            continue;
        }
        let id = Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO sources (id, title, notes) VALUES (?1, ?2, ?3)",
            params![id, title, notes],
        )?;
        *slot = id;
    }

    tx.execute_batch(
        "CREATE TABLE citations_v2 (
            id TEXT PRIMARY KEY,
            source_id TEXT NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
            page_or_reference TEXT,
            notes TEXT,
            quality_source TEXT,
            quality_information TEXT,
            quality_evidence TEXT,
            event_id TEXT REFERENCES events(id) ON DELETE CASCADE
        );",
    )?;
    for (id, title, page, notes, event_id) in rows {
        let source_id = sources
            .get(&(title, notes))
            .cloned()
            .ok_or(rusqlite::Error::QueryReturnedNoRows)?;
        tx.execute(
            "INSERT INTO citations_v2 (id, source_id, page_or_reference, notes, event_id)
             VALUES (?1, ?2, ?3, NULL, ?4)",
            params![id, source_id, page, event_id],
        )?;
    }
    tx.execute_batch("DROP TABLE citations; ALTER TABLE citations_v2 RENAME TO citations;")?;
    Ok(())
}

/// Whether a table currently has a column.
fn has_column(conn: &Connection, table: &str, column: &str) -> rusqlite::Result<bool> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let mut present = false;
    for name in stmt.query_map([], |row| row.get::<_, String>(1))? {
        if name? == column {
            present = true;
            break;
        }
    }
    Ok(present)
}

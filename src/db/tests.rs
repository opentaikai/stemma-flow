//! Unit tests for the SQLite storage layer.
//!
//! Every test gets its own isolated in-memory database via
//! [`setup_test_db`].

use std::collections::HashSet;

use rusqlite::{Connection, params};

use super::{Citation, Event, Family, PERSON_COLUMNS, Pedigree, Person, init_db, open_connection};
use crate::model::fact::builtin_facts;

const TABLES: [&str; 31] = [
    "people",
    "families",
    "family_children",
    "repositories",
    "sources",
    "source_fields",
    "places",
    "fact_types",
    "events",
    "citations",
    "media",
    "media_links",
    "tasks",
    "task_links",
    "groups",
    "group_members",
    "source_repositories",
    "source_templates",
    "source_template_fields",
    "citation_links",
    "fact_type_roles",
    "event_participants",
    "alternate_names",
    "tree_settings",
    "notes",
    "associations",
    "event_associations",
    "problem_dismissals",
    "audit_logs",
    "person_drafts",
    "place_names",
];
const INDEXES: [&str; 57] = [
    "idx_families_husband",
    "idx_families_wife",
    "idx_family_children_child",
    "idx_events_person",
    "idx_events_person_vital",
    "idx_events_family",
    "idx_events_family_type",
    "idx_events_place",
    "idx_citations_source",
    "idx_citations_event",
    "idx_people_names",
    "idx_people_names_nocase",
    "idx_people_given_names_nocase",
    "idx_people_gender_names",
    "idx_people_updated",
    "idx_places_name",
    "idx_places_parent",
    "idx_place_names_place",
    "idx_sources_title",
    "idx_sources_repository",
    "idx_source_fields_source",
    "idx_media_links_media",
    "idx_media_links_person",
    "idx_media_links_family",
    "idx_media_links_event",
    "idx_media_links_source",
    "idx_media_links_citation",
    "idx_media_links_place",
    "idx_task_links_task",
    "idx_task_links_person",
    "idx_task_links_family",
    "idx_task_links_event",
    "idx_task_links_source",
    "idx_task_links_citation",
    "idx_task_links_place",
    "idx_task_links_media",
    "idx_group_members_person",
    "idx_source_repositories_source",
    "idx_source_repositories_repository",
    "idx_source_template_fields_template",
    "idx_citation_links_citation",
    "idx_citation_links_event",
    "idx_fact_types_gedcom_tag",
    "idx_event_participants_person",
    "idx_alternate_names_person",
    "idx_notes_person",
    "idx_notes_family",
    "idx_notes_event",
    "idx_notes_citation",
    "idx_notes_place",
    "idx_associations_person",
    "idx_associations_associate",
    "idx_event_associations_event",
    "idx_event_associations_associate",
    "idx_audit_created",
    "idx_audit_entity",
    "idx_audit_category",
];

struct Tree {
    husband: Person,
    wife: Person,
    child: Person,
    family: Family,
}

/// A fresh in-memory database with foreign keys enabled and the schema
/// applied.
fn setup_test_db() -> rusqlite::Result<Connection> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    init_db(&conn)?;
    Ok(conn)
}

fn table_count(conn: &Connection, name: &str) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
        [name],
        |row| row.get(0),
    )
}

fn index_count(conn: &Connection, name: &str) -> rusqlite::Result<i64> {
    conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name = ?1",
        [name],
        |row| row.get(0),
    )
}

fn scalar_count(conn: &Connection, sql: &str) -> rusqlite::Result<i64> {
    conn.query_row(sql, [], |row| row.get(0))
}

fn count_matching(conn: &Connection, sql: &str, param: &str) -> rusqlite::Result<i64> {
    conn.query_row(sql, [param], |row| row.get(0))
}

fn insert_person(conn: &Connection, person: &Person) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO people (id, given_name, surname, gender) VALUES (?1, ?2, ?3, ?4)",
        params![person.id, person.given_name, person.surname, person.gender],
    )?;
    Ok(())
}

fn insert_family(conn: &Connection, family: &Family) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO families (id, husband_id, wife_id) VALUES (?1, ?2, ?3)",
        params![family.id, family.husband_id, family.wife_id],
    )?;
    Ok(())
}

fn link_child(conn: &Connection, family_id: &str, child_id: &str) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO family_children (family_id, child_id) VALUES (?1, ?2)",
        params![family_id, child_id],
    )?;
    Ok(())
}

/// Husband, wife and one child joined through a family and its junction row.
fn family_tree(conn: &Connection) -> rusqlite::Result<Tree> {
    let husband = Person::new("Johan", "Ahlberg", "M");
    let wife = Person::new("Maria", "Ekdahl", "F");
    let child = Person::new("Elsa", "Ahlberg", "F");
    insert_person(conn, &husband)?;
    insert_person(conn, &wife)?;
    insert_person(conn, &child)?;

    let family = Family::new(Some(husband.id.clone()), Some(wife.id.clone()));
    insert_family(conn, &family)?;
    link_child(conn, &family.id, &child.id)?;

    Ok(Tree {
        husband,
        wife,
        child,
        family,
    })
}

#[test]
fn test_schema_initialization() -> rusqlite::Result<()> {
    let conn = Connection::open_in_memory()?;
    init_db(&conn)?;

    for table in TABLES {
        assert_eq!(table_count(&conn, table)?, 1, "missing table {table}");
    }
    for index in INDEXES {
        assert_eq!(index_count(&conn, index)?, 1, "missing index {index}");
    }

    init_db(&conn)?;
    for table in TABLES {
        assert_eq!(
            table_count(&conn, table)?,
            1,
            "re-running init_db must not duplicate {table}"
        );
    }
    Ok(())
}

#[test]
fn open_connection_tunes_cache_and_mmap() -> rusqlite::Result<()> {
    let path =
        std::env::temp_dir().join(format!("stemma-flow-pragmas-{}.db", uuid::Uuid::new_v4()));
    let conn = open_connection(&path)?;
    let cache: i64 = conn.query_row("PRAGMA cache_size", [], |row| row.get(0))?;
    assert_eq!(cache, -65536, "connections use a 64 MiB page cache");
    let mmap: i64 = conn.query_row("PRAGMA mmap_size", [], |row| row.get(0))?;
    assert!(mmap >= 0, "mmap_size must be accepted");
    drop(conn);
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(format!("{}-wal", path.display()));
    let _ = std::fs::remove_file(format!("{}-shm", path.display()));
    Ok(())
}

#[test]
fn test_foreign_keys_and_pragmas() -> rusqlite::Result<()> {
    let conn = setup_test_db()?;

    let fk: i64 = conn.query_row("PRAGMA foreign_keys", [], |row| row.get(0))?;
    assert_eq!(fk, 1, "foreign key enforcement must be enabled");

    let kid = Person::new("Kid", "Fksample", "U");
    insert_person(&conn, &kid)?;
    conn.execute("INSERT INTO families (id) VALUES ('fam-1')", [])?;

    let orphan_family = link_child(&conn, "missing-family", &kid.id);
    assert!(
        orphan_family.is_err(),
        "Expected foreign key constraint violation for unknown family_id"
    );
    let orphan_child = link_child(&conn, "fam-1", "missing-child");
    assert!(
        orphan_child.is_err(),
        "Expected foreign key constraint violation for unknown child_id"
    );
    link_child(&conn, "fam-1", &kid.id)?;

    // The bundled SQLite build compiles with SQLITE_DEFAULT_FOREIGN_KEYS=1,
    // so the pragma must be switched off to model a connection that never
    // enabled it: only then is an orphaned row accepted.
    let lenient = Connection::open_in_memory()?;
    lenient.pragma_update(None, "foreign_keys", "OFF")?;
    init_db(&lenient)?;
    let fk_off: i64 = lenient.query_row("PRAGMA foreign_keys", [], |row| row.get(0))?;
    assert_eq!(fk_off, 0, "the foreign_keys pragma must be switchable off");
    let orphan = lenient.execute(
        "INSERT INTO family_children (family_id, child_id) VALUES ('ghost-family', 'ghost-child')",
        [],
    );
    assert!(
        orphan.is_ok(),
        "Expected orphan row to be accepted while foreign_keys is OFF"
    );
    Ok(())
}

#[test]
fn person_from_row_maps_columns_by_name() -> rusqlite::Result<()> {
    let conn = Connection::open_in_memory()?;
    let person = conn.query_row(
        "SELECT 'created' AS created_at, 'p1' AS id, 'Ada' AS given_name,
                '' AS middle_name, 'King' AS surname, '' AS nickname,
                'Dr' AS name_prefix, 'Jr' AS name_suffix, 'F' AS gender,
                'updated' AS updated_at",
        [],
        super::person_from_row,
    )?;
    assert_eq!(person.id, "p1");
    assert_eq!(person.given_name, "Ada");
    assert_eq!(person.middle_name, "");
    assert_eq!(person.surname, "King");
    assert_eq!(person.nickname, "");
    assert_eq!(person.name_prefix, "Dr");
    assert_eq!(person.name_suffix, "Jr");
    assert_eq!(person.gender, "F");
    assert_eq!(person.created_at, "created");
    assert_eq!(person.updated_at, "updated");
    Ok(())
}

#[test]
fn person_columns_select_a_full_row() -> rusqlite::Result<()> {
    let conn = setup_test_db()?;
    let person = Person::new("Ada", "King", "F");
    insert_person(&conn, &person)?;

    let sql = format!("SELECT {PERSON_COLUMNS} FROM people WHERE id = ?1");
    let loaded = conn.query_row(&sql, [&person.id], super::person_from_row)?;
    assert_eq!(loaded.id, person.id);
    assert_eq!(loaded.given_name, "Ada");
    assert_eq!(loaded.surname, "King");
    assert_eq!(loaded.gender, "F");
    Ok(())
}

#[test]
fn pedigree_values_map_from_gedcom_and_db() {
    assert_eq!(Pedigree::from_db("unknown"), Pedigree::Birth);
    assert_eq!(Pedigree::from_db(""), Pedigree::Birth);
    assert_eq!(Pedigree::from_db("Adopted"), Pedigree::Adopted);
    assert_eq!(Pedigree::from_gedcom("adopted"), Some(Pedigree::Adopted));
    assert_eq!(Pedigree::from_gedcom("foster"), Some(Pedigree::Foster));
    assert_eq!(Pedigree::from_gedcom("nonsense"), None);
}

#[test]
fn child_pedigrees_load_and_update() -> rusqlite::Result<()> {
    let conn = setup_test_db()?;
    let person = Person::new("Ada", "King", "F");
    insert_person(&conn, &person)?;
    let family = Family::new(None, None);
    insert_family(&conn, &family)?;
    link_child(&conn, &family.id, &person.id)?;

    let key = (family.id.clone(), person.id.clone());
    let pedigrees = crate::db::people::load_child_pedigrees(&conn)?;
    assert_eq!(
        pedigrees.get(&key),
        Some(&Pedigree::Birth),
        "legacy unknown defaults to birth"
    );

    crate::db::people::set_child_pedigree(&conn, &family.id, &person.id, Pedigree::Adopted)
        .expect("pedigree update");
    let pedigrees = crate::db::people::load_child_pedigrees(&conn)?;
    assert_eq!(pedigrees.get(&key), Some(&Pedigree::Adopted));

    assert!(
        crate::db::people::set_child_pedigree(&conn, "missing", &person.id, Pedigree::Foster)
            .is_err()
    );
    Ok(())
}

#[test]
fn test_create_person_and_parent_child_relationship() -> rusqlite::Result<()> {
    let conn = setup_test_db()?;
    let tree = family_tree(&conn)?;

    let (family_id, husband_id, wife_id): (String, Option<String>, Option<String>) = conn
        .query_row(
            "SELECT f.id, f.husband_id, f.wife_id
             FROM family_children fc
             JOIN families f ON f.id = fc.family_id
             WHERE fc.child_id = ?1",
            [&tree.child.id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )?;
    assert_eq!(
        family_id, tree.family.id,
        "child must reference the family unit"
    );
    assert_eq!(
        husband_id.as_deref(),
        Some(tree.husband.id.as_str()),
        "family must reference the father"
    );
    assert_eq!(
        wife_id.as_deref(),
        Some(tree.wife.id.as_str()),
        "family must reference the mother"
    );

    let mut parents = HashSet::new();
    let mut stmt = conn.prepare(
        "SELECT p.id
         FROM family_children fc
         JOIN families f ON f.id = fc.family_id
         JOIN people p ON p.id = f.husband_id OR p.id = f.wife_id
         WHERE fc.child_id = ?1",
    )?;
    let rows = stmt.query_map([&tree.child.id], |row| row.get::<_, String>(0))?;
    for id in rows {
        parents.insert(id?);
    }

    assert_eq!(parents.len(), 2, "child must resolve exactly two parents");
    assert!(
        parents.contains(&tree.husband.id),
        "child must reference the father"
    );
    assert!(
        parents.contains(&tree.wife.id),
        "child must reference the mother"
    );
    assert_eq!(
        scalar_count(&conn, "SELECT COUNT(*) FROM family_children")?,
        1,
        "exactly one junction row expected"
    );
    Ok(())
}

#[test]
fn test_cascading_deletes() -> rusqlite::Result<()> {
    // Person deletion cascades to events, citations and child links.
    {
        let conn = setup_test_db()?;
        let tree = family_tree(&conn)?;

        let birth = Event::new("BIRTH", Some(tree.child.id.clone()), None);
        conn.execute(
            "INSERT INTO events (id, event_type, person_id) VALUES (?1, ?2, ?3)",
            params![birth.id, birth.event_type, birth.person_id],
        )?;
        let death = Event::new("DEATH", Some(tree.child.id.clone()), None);
        conn.execute(
            "INSERT INTO events (id, event_type, person_id) VALUES (?1, ?2, ?3)",
            params![death.id, death.event_type, death.person_id],
        )?;
        conn.execute(
            "INSERT INTO sources (id, title) VALUES ('source-1', 'Parish register, Ornskoldsvik')",
            [],
        )?;
        let citation = Citation::new("source-1");
        conn.execute(
            "INSERT INTO citations (id, source_id) VALUES (?1, ?2)",
            params![citation.id, citation.source_id],
        )?;
        conn.execute(
            "INSERT INTO citation_links (citation_id, event_id) VALUES (?1, ?2)",
            params![citation.id, birth.id],
        )?;

        conn.execute("DELETE FROM people WHERE id = ?1", [&tree.child.id])?;

        assert_eq!(
            scalar_count(&conn, "SELECT COUNT(*) FROM events")?,
            0,
            "person delete must cascade to their events"
        );
        assert_eq!(
            scalar_count(&conn, "SELECT COUNT(*) FROM citation_links")?,
            0,
            "event delete must release citation links"
        );
        assert_eq!(
            scalar_count(&conn, "SELECT COUNT(*) FROM citations")?,
            1,
            "the reusable citation survives its last event"
        );
        assert_eq!(
            count_matching(
                &conn,
                "SELECT COUNT(*) FROM family_children WHERE child_id = ?1",
                &tree.child.id,
            )?,
            0,
            "person delete must purge their child links"
        );
        assert_eq!(
            scalar_count(&conn, "SELECT COUNT(*) FROM people")?,
            2,
            "the parents must survive their child's deletion"
        );
    }

    // Family deletion purges junction rows without touching people.
    {
        let conn = setup_test_db()?;
        let tree = family_tree(&conn)?;

        let marriage = Event::new("MARRIAGE", None, Some(tree.family.id.clone()));
        conn.execute(
            "INSERT INTO events (id, event_type, family_id) VALUES (?1, ?2, ?3)",
            params![marriage.id, marriage.event_type, marriage.family_id],
        )?;

        conn.execute("DELETE FROM families WHERE id = ?1", [&tree.family.id])?;

        assert_eq!(
            scalar_count(&conn, "SELECT COUNT(*) FROM family_children")?,
            0,
            "family delete must purge all child links"
        );
        assert_eq!(
            scalar_count(&conn, "SELECT COUNT(*) FROM events")?,
            0,
            "family delete must cascade to family events"
        );
        assert_eq!(
            scalar_count(&conn, "SELECT COUNT(*) FROM people")?,
            3,
            "people must survive their family's deletion"
        );
    }

    // Spouses are detached with SET NULL, children stay linked.
    {
        let conn = setup_test_db()?;
        let tree = family_tree(&conn)?;

        conn.execute("DELETE FROM people WHERE id = ?1", [&tree.husband.id])?;
        let (husband_id, wife_id): (Option<String>, Option<String>) = conn.query_row(
            "SELECT husband_id, wife_id FROM families WHERE id = ?1",
            [&tree.family.id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        assert!(
            husband_id.is_none(),
            "husband_id must become NULL after deleting the husband"
        );
        assert_eq!(
            wife_id.as_deref(),
            Some(tree.wife.id.as_str()),
            "wife_id must survive the husband's deletion"
        );

        conn.execute("DELETE FROM people WHERE id = ?1", [&tree.wife.id])?;
        let wife_id: Option<String> = conn.query_row(
            "SELECT wife_id FROM families WHERE id = ?1",
            [&tree.family.id],
            |row| row.get(0),
        )?;
        assert!(
            wife_id.is_none(),
            "wife_id must become NULL after deleting the wife"
        );
        assert_eq!(
            scalar_count(&conn, "SELECT COUNT(*) FROM family_children")?,
            1,
            "the child link must outlive both spouses"
        );
    }
    Ok(())
}

#[test]
fn test_transactional_updates() -> rusqlite::Result<()> {
    // Commit: parents, family link and birth event persist together.
    let mut conn = setup_test_db()?;
    let tx = conn.transaction()?;

    let father = Person::new("Sven", "Tranberg", "M");
    let mother = Person::new("Alva", "Tranberg", "F");
    let child = Person::new("Nils", "Tranberg", "M");
    insert_person(&tx, &father)?;
    insert_person(&tx, &mother)?;
    insert_person(&tx, &child)?;

    let family = Family::new(Some(father.id.clone()), Some(mother.id.clone()));
    insert_family(&tx, &family)?;
    link_child(&tx, &family.id, &child.id)?;

    let birth = Event::new("BIRTH", Some(child.id.clone()), None);
    tx.execute(
        "INSERT INTO events (id, event_type, person_id) VALUES (?1, ?2, ?3)",
        params![birth.id, birth.event_type, birth.person_id],
    )?;
    tx.commit()?;

    assert_eq!(
        scalar_count(&conn, "SELECT COUNT(*) FROM people")?,
        3,
        "committed person and both parents must persist"
    );
    assert_eq!(
        scalar_count(&conn, "SELECT COUNT(*) FROM families")?,
        1,
        "committed family must persist"
    );
    assert_eq!(
        scalar_count(&conn, "SELECT COUNT(*) FROM family_children")?,
        1,
        "committed child link must persist"
    );
    assert_eq!(
        scalar_count(&conn, "SELECT COUNT(*) FROM events")?,
        1,
        "committed birth event must persist"
    );
    let stored_person: Option<String> = conn.query_row(
        "SELECT person_id FROM events WHERE id = ?1",
        [&birth.id],
        |row| row.get(0),
    )?;
    assert_eq!(
        stored_person.as_deref(),
        Some(child.id.as_str()),
        "birth event must stay linked to the person after commit"
    );

    // Rollback: a failing write mid-transaction leaves no partial data.
    let mut conn = setup_test_db()?;
    let tx = conn.transaction()?;

    let father = Person::new("Sven", "Tranberg", "M");
    let child = Person::new("Nils", "Tranberg", "M");
    insert_person(&tx, &father)?;
    insert_person(&tx, &child)?;
    let family = Family::new(Some(father.id.clone()), None);
    insert_family(&tx, &family)?;
    link_child(&tx, &family.id, &child.id)?;
    let birth = Event::new("BIRTH", Some(child.id.clone()), None);
    tx.execute(
        "INSERT INTO events (id, event_type, person_id) VALUES (?1, ?2, ?3)",
        params![birth.id, birth.event_type, birth.person_id],
    )?;

    let duplicate = insert_person(&tx, &child);
    assert!(
        duplicate.is_err(),
        "Expected primary key violation to simulate a failed step"
    );
    tx.rollback()?;

    assert_eq!(
        scalar_count(&conn, "SELECT COUNT(*) FROM people")?,
        0,
        "rollback must not persist people"
    );
    assert_eq!(
        scalar_count(&conn, "SELECT COUNT(*) FROM families")?,
        0,
        "rollback must not persist families"
    );
    assert_eq!(
        scalar_count(&conn, "SELECT COUNT(*) FROM family_children")?,
        0,
        "rollback must not persist child links"
    );
    assert_eq!(
        scalar_count(&conn, "SELECT COUNT(*) FROM events")?,
        0,
        "rollback must not persist events"
    );
    Ok(())
}

#[test]
fn test_gender_constraint_and_timestamp_defaults() -> rusqlite::Result<()> {
    let conn = setup_test_db()?;

    let invalid = Person::new("Unknown", "Gender", "X");
    let rejected = insert_person(&conn, &invalid);
    assert!(
        rejected.is_err(),
        "gender outside 'M'/'F'/'U' must violate the CHECK constraint"
    );

    let person = Person::new("Lars", "Ohlin", "M");
    insert_person(&conn, &person)?;
    let (created_at, updated_at): (String, String) = conn.query_row(
        "SELECT created_at, updated_at FROM people WHERE id = ?1",
        [&person.id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    assert!(!created_at.is_empty(), "created_at must default to now");
    assert!(!updated_at.is_empty(), "updated_at must default to now");
    Ok(())
}

#[test]
fn open_connection_enables_foreign_keys_and_wal() -> rusqlite::Result<()> {
    let path = std::env::temp_dir().join(format!("stemma-flow-{}.db", uuid::Uuid::new_v4()));
    {
        let conn = open_connection(&path)?;

        let fk: i64 = conn.query_row("PRAGMA foreign_keys", [], |row| row.get(0))?;
        assert_eq!(fk, 1, "open_connection must enable foreign keys");

        let journal: String = conn.query_row("PRAGMA journal_mode", [], |row| row.get(0))?;
        assert_eq!(journal, "wal", "open_connection must enable WAL mode");

        let timeout: i64 = conn.query_row("PRAGMA busy_timeout", [], |row| row.get(0))?;
        assert_eq!(timeout, 5000, "writers must wait for a concurrent lock");

        let sync: i64 = conn.query_row("PRAGMA synchronous", [], |row| row.get(0))?;
        assert_eq!(sync, 1, "WAL connections use synchronous=NORMAL");
    }

    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{}", path.display(), suffix));
    }
    Ok(())
}

#[test]
fn open_connection_switches_rollback_journal_to_wal() -> rusqlite::Result<()> {
    let path = std::env::temp_dir().join(format!("stemma-flow-{}.db", uuid::Uuid::new_v4()));
    {
        let conn = Connection::open(&path)?;
        conn.execute_batch("PRAGMA journal_mode = DELETE;")?;
        init_db(&conn)?;
        let journal: String = conn.query_row("PRAGMA journal_mode", [], |row| row.get(0))?;
        assert_eq!(journal, "delete", "the fixture starts in rollback mode");
    }
    {
        let conn = open_connection(&path)?;
        let journal: String = conn.query_row("PRAGMA journal_mode", [], |row| row.get(0))?;
        assert_eq!(journal, "wal", "restored files are switched to WAL");
    }

    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{}", path.display(), suffix));
    }
    Ok(())
}

#[test]
fn writers_wait_for_a_concurrent_lock() -> rusqlite::Result<()> {
    let path = std::env::temp_dir().join(format!("stemma-flow-{}.db", uuid::Uuid::new_v4()));
    {
        let conn = open_connection(&path)?;
        init_db(&conn)?;
        conn.execute_batch("CREATE TABLE lock_probe (value TEXT)")?;
    }

    let holder = open_connection(&path)?;
    holder.execute_batch("BEGIN IMMEDIATE; INSERT INTO lock_probe VALUES ('a');")?;
    let waiter = {
        let path = path.clone();
        std::thread::spawn(move || -> rusqlite::Result<()> {
            let conn = open_connection(&path)?;
            conn.execute("INSERT INTO lock_probe VALUES ('b')", [])?;
            Ok(())
        })
    };
    std::thread::sleep(std::time::Duration::from_millis(150));
    holder.execute_batch("COMMIT;")?;
    waiter.join().expect("writer thread panics")?;

    let conn = open_connection(&path)?;
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM lock_probe", [], |row| row.get(0))?;
    assert_eq!(count, 2, "the waiting writer must retry instead of failing");

    drop(conn);
    drop(holder);
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{}", path.display(), suffix));
    }
    Ok(())
}

#[test]
fn v28_migration_adds_the_vital_event_indexes() -> rusqlite::Result<()> {
    let conn = setup_test_db()?;
    conn.execute_batch(
        "DROP INDEX IF EXISTS idx_events_person_vital;
         DROP INDEX IF EXISTS idx_events_family_type;
         PRAGMA user_version = 27;",
    )?;
    init_db(&conn)?;
    assert_eq!(index_count(&conn, "idx_events_person_vital")?, 1);
    assert_eq!(index_count(&conn, "idx_events_family_type")?, 1);
    Ok(())
}

#[test]
fn tree_scale_counts_core_tables() -> rusqlite::Result<()> {
    let conn = setup_test_db()?;
    let empty = super::tree_scale(&conn)?;
    assert_eq!(empty.people, 0);
    assert_eq!(empty.families, 0);
    assert_eq!(empty.events, 0);

    let fixture = family_tree(&conn)?;
    conn.execute(
        "INSERT INTO events (id, event_type, person_id) VALUES ('e1', 'BIRTH', ?1)",
        [&fixture.child.id],
    )?;
    let scale = super::tree_scale(&conn)?;
    assert_eq!(scale.people, 3);
    assert_eq!(scale.families, 1);
    assert_eq!(scale.events, 1);
    Ok(())
}

#[test]
fn vital_dates_load_only_for_requested_ids() -> rusqlite::Result<()> {
    let conn = setup_test_db()?;
    let fixture = family_tree(&conn)?;
    conn.execute(
        "INSERT INTO events (id, event_type, date, person_id)
         VALUES ('e1', 'BIRTH', '1 JAN 1900', ?1)",
        [&fixture.husband.id],
    )?;
    conn.execute(
        "INSERT INTO events (id, event_type, date, person_id)
         VALUES ('e2', 'DEATH', '2 FEB 1980', ?1)",
        [&fixture.wife.id],
    )?;

    let dates =
        super::people::load_vital_dates_for_ids(&conn, std::slice::from_ref(&fixture.husband.id))?;
    assert_eq!(dates.len(), 1, "only the requested person is loaded");
    let husband = dates.get(&fixture.husband.id).expect("husband vitals");
    assert_eq!(husband.birth.as_deref(), Some("1 JAN 1900"));
    assert!(husband.death.is_none());
    assert!(!dates.contains_key(&fixture.wife.id));
    Ok(())
}

#[test]
fn validate_tree_compiles_the_core_queries() -> rusqlite::Result<()> {
    let conn = setup_test_db()?;
    super::validate_tree(&conn)?;

    conn.execute_batch("ALTER TABLE people DROP COLUMN name_prefix")?;
    assert!(
        super::validate_tree(&conn).is_err(),
        "a missing core column must be rejected"
    );
    Ok(())
}

#[test]
fn load_family_tree_returns_rows_in_order() -> rusqlite::Result<()> {
    let conn = setup_test_db()?;

    let empty = super::load_family_tree(&conn)?;
    assert!(
        empty.people.is_empty() && empty.families.is_empty() && empty.child_links.is_empty(),
        "an empty database loads as an empty tree"
    );

    let fixture = family_tree(&conn)?;
    let loaded = super::load_family_tree(&conn)?;

    let ids: Vec<&str> = loaded
        .people
        .iter()
        .map(|person| person.id.as_str())
        .collect();
    assert_eq!(
        ids,
        vec![
            fixture.husband.id.as_str(),
            fixture.wife.id.as_str(),
            fixture.child.id.as_str()
        ],
        "people must load in insertion order"
    );

    assert_eq!(loaded.families.len(), 1);
    let Some(family) = loaded.families.first() else {
        panic!("family row must be present");
    };
    assert_eq!(family.id, fixture.family.id);
    assert_eq!(
        family.husband_id.as_deref(),
        Some(fixture.husband.id.as_str())
    );
    assert_eq!(family.wife_id.as_deref(), Some(fixture.wife.id.as_str()));
    assert_eq!(
        loaded.child_links,
        vec![(fixture.family.id.clone(), fixture.child.id.clone())]
    );
    Ok(())
}

#[test]
fn init_db_upgrades_a_legacy_people_table() -> rusqlite::Result<()> {
    // Pre-middle-name layout: CREATE TABLE IF NOT EXISTS would keep it as is.
    let conn = Connection::open_in_memory()?;
    conn.execute_batch(
        "CREATE TABLE people (
            id TEXT PRIMARY KEY,
            given_name TEXT NOT NULL,
            surname TEXT NOT NULL,
            gender TEXT NOT NULL CHECK (gender IN ('M', 'F', 'U')),
            created_at TEXT NOT NULL DEFAULT (datetime('now')),
            updated_at TEXT NOT NULL DEFAULT (datetime('now'))
        );",
    )?;

    init_db(&conn)?;

    conn.execute(
        "INSERT INTO people (id, given_name, middle_name, surname, nickname, gender)
         VALUES ('p1', 'Ivan', 'Petrovich', 'Ivanov', 'Vanya', 'M')",
        [],
    )?;
    crate::db::notes::add_note(
        &conn,
        &crate::db::notes::NoteOwner::Person("p1".to_string()),
        "Lived in Tver",
    )
    .expect("note saves");
    let person: (String, String) = conn.query_row(
        "SELECT p.middle_name || '/' || p.nickname, n.body
         FROM people p JOIN notes n ON n.person_id = p.id WHERE p.id = 'p1'",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    assert_eq!(
        person,
        ("Petrovich/Vanya".to_string(), "Lived in Tver".to_string())
    );
    Ok(())
}

#[test]
fn load_marriage_details_reads_the_first_marriage_per_family() -> rusqlite::Result<()> {
    let conn = setup_test_db()?;
    let fixture = family_tree(&conn)?;

    conn.execute(
        "INSERT INTO places (id, name) VALUES ('place-uppsala', 'Uppsala')",
        [],
    )?;
    let mut first = Event::new("MARRIAGE", None, Some(fixture.family.id.clone()));
    first.date = Some("1861-06-12".to_string());
    first.place_id = Some("place-uppsala".to_string());
    let first_id = first.id.clone();
    conn.execute(
        "INSERT INTO events (id, event_type, date, place_id, family_id)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            first.id,
            first.event_type,
            first.date,
            first.place_id,
            first.family_id
        ],
    )?;
    let second = Event::new("MARRIAGE", None, Some(fixture.family.id.clone()));
    conn.execute(
        "INSERT INTO events (id, event_type, family_id) VALUES (?1, ?2, ?3)",
        params![second.id, second.event_type, second.family_id],
    )?;
    let unrelated = Event::new("MARRIAGE", Some(fixture.child.id.clone()), None);
    conn.execute(
        "INSERT INTO events (id, event_type, person_id) VALUES (?1, ?2, ?3)",
        params![unrelated.id, unrelated.event_type, unrelated.person_id],
    )?;

    let marriages = super::load_marriage_details(&conn)?;
    assert_eq!(marriages.len(), 1, "only family-scoped marriages count");
    let info = marriages
        .get(&fixture.family.id)
        .expect("the family has a marriage");
    assert_eq!(info.date.as_deref(), Some("1861-06-12"), "first event wins");
    assert_eq!(info.place.as_deref(), Some("Uppsala"));
    assert_eq!(info.event_id.as_deref(), Some(first_id.as_str()));
    Ok(())
}

const V1_SCHEMA: &str = r#"
CREATE TABLE people (
    id TEXT PRIMARY KEY,
    given_name TEXT NOT NULL,
    surname TEXT NOT NULL,
    gender TEXT NOT NULL CHECK (gender IN ('M', 'F', 'U')),
    created_at TEXT NOT NULL DEFAULT (datetime('now')),
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE TABLE families (
    id TEXT PRIMARY KEY,
    husband_id TEXT REFERENCES people(id) ON DELETE SET NULL,
    wife_id TEXT REFERENCES people(id) ON DELETE SET NULL,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);
CREATE TABLE family_children (
    family_id TEXT NOT NULL REFERENCES families(id) ON DELETE CASCADE,
    child_id TEXT NOT NULL REFERENCES people(id) ON DELETE CASCADE,
    PRIMARY KEY (family_id, child_id)
);
CREATE TABLE events (
    id TEXT PRIMARY KEY,
    event_type TEXT NOT NULL,
    date TEXT,
    place TEXT,
    description TEXT,
    person_id TEXT REFERENCES people(id) ON DELETE CASCADE,
    family_id TEXT REFERENCES families(id) ON DELETE CASCADE
);
CREATE TABLE citations (
    id TEXT PRIMARY KEY,
    source_title TEXT NOT NULL,
    page_or_reference TEXT,
    notes TEXT,
    event_id TEXT REFERENCES events(id) ON DELETE CASCADE
);
"#;

fn has_column(conn: &Connection, table: &str, column: &str) -> rusqlite::Result<bool> {
    let mut stmt = conn.prepare(&format!("PRAGMA table_info({table})"))?;
    let mut found = false;
    for name in stmt.query_map([], |row| row.get::<_, String>(1))? {
        if name? == column {
            found = true;
            break;
        }
    }
    Ok(found)
}

#[test]
fn new_database_is_schema_current() -> rusqlite::Result<()> {
    let conn = setup_test_db()?;
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, super::schema::SCHEMA_VERSION);
    assert_eq!(
        scalar_count(
            &conn,
            "SELECT COUNT(*) FROM sqlite_master
             WHERE type = 'table' AND name = 'geocode_cache'",
        )?,
        1
    );
    for table in ["albums", "album_media"] {
        assert_eq!(
            scalar_count(
                &conn,
                &format!(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = '{table}'"
                ),
            )?,
            1,
            "{table} exists"
        );
    }
    assert!(has_column(&conn, "people", "portrait_media_id")?);
    assert!(has_column(&conn, "citations", "source_id")?);
    assert!(!has_column(&conn, "citations", "source_title")?);
    assert!(has_column(&conn, "citations", "quality_certainty")?);
    assert!(has_column(&conn, "citations", "media_type")?);
    assert!(has_column(&conn, "citations", "data_date")?);
    assert!(has_column(&conn, "citations", "data_text")?);
    assert!(has_column(&conn, "events", "place_id")?);
    assert!(!has_column(&conn, "events", "place")?);
    assert!(has_column(&conn, "sources", "abbreviation")?);
    assert!(has_column(&conn, "sources", "data_date")?);
    assert!(has_column(&conn, "sources", "data_text")?);
    assert_eq!(
        scalar_count(&conn, "SELECT COUNT(*) FROM source_repositories")?,
        0
    );
    assert_eq!(
        scalar_count(&conn, "SELECT COUNT(*) FROM fact_types")?,
        builtin_facts().len() as i64
    );
    assert!(has_column(&conn, "fact_types", "scope")?);
    assert!(has_column(&conn, "fact_types", "kind")?);
    assert!(has_column(&conn, "people", "private")?);
    assert!(has_column(&conn, "people", "living_override")?);
    assert!(has_column(&conn, "people", "name_prefix")?);
    assert!(has_column(&conn, "people", "name_suffix")?);
    assert!(has_column(&conn, "events", "private")?);
    assert_eq!(
        scalar_count(&conn, "SELECT COUNT(*) FROM source_templates")?,
        5,
        "built-in templates are seeded"
    );
    assert!(
        scalar_count(&conn, "SELECT COUNT(*) FROM source_template_fields")? > 20,
        "template fields are seeded"
    );
    assert!(has_column(&conn, "sources", "footnote")?);
    assert!(has_column(&conn, "sources", "short_footnote")?);
    assert!(has_column(&conn, "sources", "bibliography")?);
    assert_eq!(
        scalar_count(&conn, "SELECT COUNT(*) FROM citation_links")?,
        0,
        "the reuse link table starts empty"
    );
    Ok(())
}

#[test]
fn init_db_migrates_a_v2_database() -> rusqlite::Result<()> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    conn.execute_batch(V1_SCHEMA)?;
    super::migrations::migrate_v1_to_v2(&conn)?;
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, 2);

    conn.execute(
        "INSERT INTO repositories (id, name) VALUES ('repo-1', 'Archive')",
        [],
    )?;
    conn.execute(
        "INSERT INTO sources (id, title, repository_id) VALUES ('src-1', 'Book', 'repo-1')",
        [],
    )?;

    init_db(&conn)?;

    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, super::schema::SCHEMA_VERSION);
    assert!(has_column(&conn, "sources", "abbreviation")?);
    assert!(has_column(&conn, "sources", "footnote")?);
    assert!(has_column(&conn, "citations", "quality_certainty")?);
    assert_eq!(
        scalar_count(
            &conn,
            "SELECT COUNT(*) FROM source_repositories
             WHERE source_id = 'src-1' AND repository_id = 'repo-1'",
        )?,
        1,
        "the legacy repository link moves into the join table"
    );
    Ok(())
}

#[test]
fn init_db_migrates_a_v1_database() -> rusqlite::Result<()> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    conn.execute_batch(V1_SCHEMA)?;
    conn.execute_batch(
        "INSERT INTO people (id, given_name, surname, gender) VALUES
            ('p1', 'Ada', 'King', 'F'),
            ('p2', 'Otto', 'King', 'M');
         INSERT INTO families (id, husband_id, wife_id) VALUES ('f1', 'p2', 'p1');
         INSERT INTO events (id, event_type, date, place, person_id) VALUES
            ('e1', 'BIRTH', '1815', 'Uppsala', 'p1'),
            ('e2', 'DEATH', NULL, 'Uppsala', 'p1');
         INSERT INTO citations (id, source_title, page_or_reference, notes, event_id) VALUES
            ('c1', 'Book A', '12', 'Note A', 'e1'),
            ('c2', 'Book A', '13', 'Note A', 'e2'),
            ('c3', 'Book B', NULL, 'Note B', 'e1');",
    )?;

    init_db(&conn)?;

    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, super::schema::SCHEMA_VERSION);
    assert_eq!(scalar_count(&conn, "SELECT COUNT(*) FROM people")?, 2);
    assert_eq!(
        scalar_count(&conn, "SELECT COUNT(*) FROM source_templates")?,
        5
    );
    assert_eq!(scalar_count(&conn, "SELECT COUNT(*) FROM sources")?, 2);
    assert_eq!(scalar_count(&conn, "SELECT COUNT(*) FROM places")?, 1);
    assert_eq!(
        scalar_count(
            &conn,
            "SELECT COUNT(*) FROM events WHERE place_id IS NOT NULL"
        )?,
        2,
        "both events keep their place"
    );
    assert_eq!(
        scalar_count(
            &conn,
            "SELECT COUNT(*) FROM citations WHERE source_id IS NOT NULL"
        )?,
        3,
        "every citation points at a source"
    );
    assert_eq!(
        scalar_count(&conn, "SELECT COUNT(*) FROM fact_types")?,
        builtin_facts().len() as i64,
        "built-in fact types are seeded"
    );
    let (title, notes): (String, Option<String>) = conn.query_row(
        "SELECT s.title, s.notes
         FROM citations c JOIN sources s ON s.id = c.source_id
         WHERE c.id = 'c1'",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    assert_eq!(title, "Book A");
    assert_eq!(notes.as_deref(), Some("Note A"));
    assert!(!has_column(&conn, "citations", "source_title")?);
    assert!(!has_column(&conn, "events", "place")?);

    init_db(&conn)?;
    assert_eq!(
        scalar_count(&conn, "SELECT COUNT(*) FROM sources")?,
        2,
        "re-running the migration must not duplicate sources"
    );
    assert_eq!(
        scalar_count(&conn, "SELECT COUNT(*) FROM places")?,
        1,
        "re-running the migration must not duplicate places"
    );
    Ok(())
}

#[test]
fn init_db_migrates_a_v3_database() -> rusqlite::Result<()> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    conn.execute_batch(V1_SCHEMA)?;
    super::migrations::migrate_v1_to_v2(&conn)?;
    super::migrations::migrate_v2_to_v3(&conn)?;
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, 3);

    init_db(&conn)?;

    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, super::schema::SCHEMA_VERSION);
    assert_eq!(
        scalar_count(&conn, "SELECT COUNT(*) FROM source_templates")?,
        5
    );
    assert!(scalar_count(&conn, "SELECT COUNT(*) FROM source_template_fields")? > 20);
    Ok(())
}

#[test]
fn init_db_migrates_citation_attachments_to_current() -> rusqlite::Result<()> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    conn.execute_batch(V1_SCHEMA)?;
    super::migrations::migrate_v1_to_v2(&conn)?;
    super::migrations::migrate_v2_to_v3(&conn)?;
    super::migrations::migrate_v3_to_v4(&conn)?;
    super::migrations::migrate_v4_to_v5(&conn)?;
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, 5);
    conn.execute_batch(
        "INSERT INTO sources (id, title) VALUES ('src-1', 'Parish Book');
         INSERT INTO people (id, given_name, surname, gender) VALUES ('p1', 'Ada', 'King', 'F');
         INSERT INTO events (id, event_type, person_id) VALUES ('e1', 'BIRTH', 'p1');
         INSERT INTO citations (id, source_id, event_id) VALUES ('c1', 'src-1', 'e1');",
    )?;

    init_db(&conn)?;

    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, super::schema::SCHEMA_VERSION);
    assert_eq!(
        scalar_count(
            &conn,
            "SELECT COUNT(*) FROM citation_links
             WHERE citation_id = 'c1' AND event_id = 'e1'",
        )?,
        1,
        "the legacy attachment becomes a link"
    );
    assert!(
        has_column(&conn, "citations", "event_id")?,
        "the legacy column is retained for compatibility"
    );
    assert_eq!(
        scalar_count(
            &conn,
            "SELECT COUNT(*) FROM citations WHERE event_id IS NOT NULL"
        )?,
        0,
        "the legacy attachment is cleared after backfilling"
    );
    init_db(&conn)?;
    assert_eq!(
        scalar_count(&conn, "SELECT COUNT(*) FROM citation_links")?,
        1,
        "re-running the migration must not duplicate links"
    );
    Ok(())
}

#[test]
fn init_db_migrates_fact_types_to_current() -> rusqlite::Result<()> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    init_db(&conn)?;
    conn.execute_batch(
        "DROP TABLE fact_types;
         CREATE TABLE fact_types (
             key TEXT PRIMARY KEY,
             label TEXT NOT NULL,
             category TEXT,
             gedcom_tag TEXT,
             is_builtin INTEGER NOT NULL DEFAULT 1
         );
         INSERT INTO fact_types (key, label, category, gedcom_tag, is_builtin) VALUES
             ('BIRTH', 'Birth', 'Vital', 'BIRT', 1),
             ('CUSTOM', 'Custom', 'Other', '_CUST', 0);
         PRAGMA user_version = 6;",
    )?;

    init_db(&conn)?;

    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, super::schema::SCHEMA_VERSION);
    assert!(has_column(&conn, "fact_types", "scope")?);
    assert!(has_column(&conn, "fact_types", "kind")?);
    assert_eq!(
        scalar_count(
            &conn,
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'fact_type_roles'"
        )?,
        1
    );
    assert_eq!(
        scalar_count(&conn, "SELECT COUNT(*) FROM fact_types")?,
        builtin_facts().len() as i64 + 1,
        "custom rows survive the v7 seed"
    );
    let (scope, kind, builtin): (String, String, i64) = conn.query_row(
        "SELECT scope, kind, is_builtin FROM fact_types WHERE key = 'CUSTOM'",
        [],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    assert_eq!(scope, "person", "legacy rows get the default scope");
    assert_eq!(kind, "event");
    assert_eq!(builtin, 0);
    let marriage_scope: String = conn.query_row(
        "SELECT scope FROM fact_types WHERE key = 'MARRIAGE'",
        [],
        |row| row.get(0),
    )?;
    assert_eq!(marriage_scope, "family");
    Ok(())
}

#[test]
fn init_db_migrates_fact_roles_and_tags_to_v8() -> rusqlite::Result<()> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    init_db(&conn)?;
    conn.execute_batch(
        "DROP TABLE fact_type_roles;
         DROP INDEX idx_fact_types_gedcom_tag;
         INSERT INTO fact_types
             (key, label, category, gedcom_tag, scope, kind, is_builtin)
         VALUES
             ('CUSTOM_A', 'Custom A', 'Other', '_DUP', 'person', 'event', 0),
             ('CUSTOM_B', 'Custom B', 'Other', '_DUP', 'person', 'event', 0);
         PRAGMA user_version = 7;",
    )?;

    init_db(&conn)?;

    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, super::schema::SCHEMA_VERSION);
    assert_eq!(
        scalar_count(
            &conn,
            "SELECT COUNT(*) FROM sqlite_master
             WHERE type = 'table' AND name = 'fact_type_roles'",
        )?,
        1
    );
    assert_eq!(
        scalar_count(
            &conn,
            "SELECT COUNT(*) FROM sqlite_master
             WHERE type = 'table' AND name = 'event_participants'",
        )?,
        1
    );
    let with_tag: i64 = conn.query_row(
        "SELECT COUNT(*) FROM fact_types WHERE gedcom_tag = '_DUP'",
        [],
        |row| row.get(0),
    )?;
    assert_eq!(with_tag, 1, "one duplicate tag is kept");
    let null_tags: i64 = conn.query_row(
        "SELECT COUNT(*) FROM fact_types
         WHERE key IN ('CUSTOM_A', 'CUSTOM_B') AND gedcom_tag IS NULL",
        [],
        |row| row.get(0),
    )?;
    assert_eq!(null_tags, 1, "the other duplicate tag is cleared");
    assert!(
        conn.execute(
            "INSERT INTO fact_types
             (key, label, category, gedcom_tag, scope, kind, is_builtin)
             VALUES ('CUSTOM_C', 'Custom C', 'Other', '_DUP', 'person', 'event', 0)",
            [],
        )
        .is_err(),
        "the unique tag index rejects new duplicates"
    );
    Ok(())
}

#[test]
fn init_db_migrates_participants_to_current() -> rusqlite::Result<()> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    init_db(&conn)?;
    conn.execute_batch(
        "DROP TABLE event_participants;
         PRAGMA user_version = 8;",
    )?;

    init_db(&conn)?;

    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, super::schema::SCHEMA_VERSION);
    assert_eq!(
        scalar_count(
            &conn,
            "SELECT COUNT(*) FROM sqlite_master
             WHERE type = 'table' AND name = 'event_participants'",
        )?,
        1
    );
    assert_eq!(
        scalar_count(&conn, "SELECT COUNT(*) FROM event_participants")?,
        0
    );
    Ok(())
}

#[test]
fn init_db_migrates_privacy_flags_to_v10() -> rusqlite::Result<()> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    conn.execute_batch(V1_SCHEMA)?;
    super::migrations::migrate_v1_to_v2(&conn)?;
    super::migrations::migrate_v2_to_v3(&conn)?;
    super::migrations::migrate_v3_to_v4(&conn)?;
    super::migrations::migrate_v4_to_v5(&conn)?;
    super::migrations::migrate_v5_to_v6(&conn)?;
    super::migrations::migrate_v6_to_v7(&conn)?;
    super::migrations::migrate_v7_to_v8(&conn)?;
    super::migrations::migrate_v8_to_v9(&conn)?;
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, 9);
    assert!(!has_column(&conn, "people", "private")?);

    init_db(&conn)?;

    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, super::schema::SCHEMA_VERSION);
    assert!(has_column(&conn, "people", "private")?);
    assert!(has_column(&conn, "people", "living_override")?);
    assert!(has_column(&conn, "events", "private")?);
    Ok(())
}

#[test]
fn init_db_migrates_names_to_v11() -> rusqlite::Result<()> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    init_db(&conn)?;
    conn.execute_batch("DROP TABLE alternate_names; PRAGMA user_version = 10;")?;

    init_db(&conn)?;

    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, super::schema::SCHEMA_VERSION);
    assert!(has_column(&conn, "people", "name_prefix")?);
    assert!(has_column(&conn, "people", "name_suffix")?);
    assert_eq!(
        scalar_count(
            &conn,
            "SELECT COUNT(*) FROM sqlite_master
             WHERE type = 'table' AND name = 'alternate_names'",
        )?,
        1
    );
    assert_eq!(
        scalar_count(&conn, "SELECT COUNT(*) FROM alternate_names")?,
        0
    );
    Ok(())
}

#[test]
fn init_db_migrates_tree_settings_and_notes_to_v17() -> rusqlite::Result<()> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    init_db(&conn)?;
    conn.execute_batch("DROP TABLE tree_settings; PRAGMA user_version = 11;")?;

    init_db(&conn)?;

    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, super::schema::SCHEMA_VERSION);
    assert_eq!(
        scalar_count(
            &conn,
            "SELECT COUNT(*) FROM sqlite_master
             WHERE type = 'table' AND name = 'tree_settings'",
        )?,
        1
    );
    assert_eq!(
        scalar_count(&conn, "SELECT COUNT(*) FROM tree_settings")?,
        1,
        "only the seeded tree id remains"
    );
    Ok(())
}

#[test]
fn init_db_moves_legacy_notes_into_the_notes_table() -> rusqlite::Result<()> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    init_db(&conn)?;
    conn.execute_batch(
        "DROP TABLE notes;
         ALTER TABLE people ADD COLUMN notes TEXT NOT NULL DEFAULT '';
         ALTER TABLE citations ADD COLUMN notes TEXT;
         ALTER TABLE places ADD COLUMN notes TEXT;
         PRAGMA user_version = 12;
         INSERT INTO people (id, given_name, surname, gender, notes)
         VALUES ('p1', 'Ada', 'King', 'F', 'Person note');
         INSERT INTO sources (id, title) VALUES ('s1', 'Source');
         INSERT INTO events (id, event_type, person_id) VALUES ('e1', 'BIRTH', 'p1');
         INSERT INTO citations (id, source_id, notes) VALUES ('c1', 's1', 'Citation note');
         INSERT INTO places (id, name, notes) VALUES ('pl1', 'Uppsala', 'Place note');",
    )?;

    init_db(&conn)?;

    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, super::schema::SCHEMA_VERSION);
    assert!(!has_column(&conn, "people", "notes")?);
    assert!(!has_column(&conn, "citations", "notes")?);
    assert!(!has_column(&conn, "places", "notes")?);
    let rows: Vec<(String, String)> = conn
        .prepare(
            "SELECT body, CASE
                 WHEN person_id IS NOT NULL THEN 'person'
                 WHEN citation_id IS NOT NULL THEN 'citation'
                 ELSE 'place' END
             FROM notes ORDER BY rowid",
        )?
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    assert_eq!(
        rows,
        [
            ("Person note".to_string(), "person".to_string()),
            ("Citation note".to_string(), "citation".to_string()),
            ("Place note".to_string(), "place".to_string()),
        ]
    );
    Ok(())
}

#[test]
fn init_db_migrates_associations_to_v14() -> rusqlite::Result<()> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    init_db(&conn)?;
    conn.execute_batch("DROP TABLE associations; PRAGMA user_version = 13;")?;

    init_db(&conn)?;

    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, super::schema::SCHEMA_VERSION);
    assert_eq!(
        scalar_count(
            &conn,
            "SELECT COUNT(*) FROM sqlite_master
             WHERE type = 'table' AND name = 'associations'",
        )?,
        1
    );
    assert_eq!(scalar_count(&conn, "SELECT COUNT(*) FROM associations")?, 0);
    Ok(())
}

#[test]
fn init_db_migrates_event_associations_to_v17() -> rusqlite::Result<()> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    init_db(&conn)?;
    conn.execute_batch("DROP TABLE event_associations; PRAGMA user_version = 14;")?;

    init_db(&conn)?;

    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, super::schema::SCHEMA_VERSION);
    assert_eq!(
        scalar_count(
            &conn,
            "SELECT COUNT(*) FROM sqlite_master
             WHERE type = 'table' AND name = 'event_associations'",
        )?,
        1
    );
    Ok(())
}

#[test]
fn migration_versions_rerun_safely_to_current() -> rusqlite::Result<()> {
    for version in 2..=26 {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        init_db(&conn)?;
        conn.pragma_update(None, "user_version", version)?;
        init_db(&conn)?;
        let current: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        assert_eq!(
            current,
            super::schema::SCHEMA_VERSION,
            "version {version} upgrades to current"
        );
        assert_eq!(
            scalar_count(
                &conn,
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'notes'",
            )?,
            1,
            "notes table exists after upgrading from {version}"
        );
        assert_eq!(
            scalar_count(
                &conn,
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'table' AND name = 'event_associations'",
            )?,
            1,
            "event associations exist after upgrading from {version}"
        );
        assert_eq!(
            scalar_count(
                &conn,
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'table' AND name = 'labels'",
            )?,
            1,
            "labels exist after upgrading from {version}"
        );
        assert!(
            has_column(&conn, "groups", "color")?,
            "group colours exist after upgrading from {version}"
        );
        for column in ["repository_type", "email", "web"] {
            assert!(
                has_column(&conn, "repositories", column)?,
                "repository {column} exists after upgrading from {version}"
            );
        }
        for column in ["temple", "lds_status", "sealing_family_id"] {
            assert!(
                has_column(&conn, "events", column)?,
                "event {column} exists after upgrading from {version}"
            );
        }
        assert_eq!(
            scalar_count(
                &conn,
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'table' AND name = 'bookmarks'",
            )?,
            1,
            "bookmarks exist after upgrading from {version}"
        );
        assert_eq!(
            scalar_count(
                &conn,
                "SELECT COUNT(*) FROM sqlite_master
                 WHERE type = 'table' AND name = 'geocode_cache'",
            )?,
            1,
            "geocode cache exists after upgrading from {version}"
        );
        for table in ["albums", "album_media"] {
            assert_eq!(
                scalar_count(
                    &conn,
                    &format!(
                        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = '{table}'"
                    ),
                )?,
                1,
                "{table} exists after upgrading from {version}"
            );
        }
    }
    Ok(())
}

#[test]
fn init_db_migrates_albums_to_v22() -> rusqlite::Result<()> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    init_db(&conn)?;
    conn.execute_batch(
        "DROP TABLE album_media;
         DROP TABLE albums;
         PRAGMA user_version = 21;",
    )?;
    init_db(&conn)?;
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, super::schema::SCHEMA_VERSION);
    for table in ["albums", "album_media"] {
        assert_eq!(
            scalar_count(
                &conn,
                &format!(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = '{table}'"
                ),
            )?,
            1,
            "{table} exists"
        );
    }
    Ok(())
}

#[test]
fn init_db_migrates_geocode_cache_to_v21() -> rusqlite::Result<()> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    init_db(&conn)?;
    conn.execute_batch(
        "DROP TABLE geocode_cache;
         PRAGMA user_version = 20;",
    )?;
    init_db(&conn)?;
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, super::schema::SCHEMA_VERSION);
    assert_eq!(
        scalar_count(
            &conn,
            "SELECT COUNT(*) FROM sqlite_master
             WHERE type = 'table' AND name = 'geocode_cache'",
        )?,
        1
    );
    Ok(())
}

#[test]
fn init_db_migrates_portraits_to_v23() -> rusqlite::Result<()> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    init_db(&conn)?;
    conn.execute_batch(
        "ALTER TABLE people DROP COLUMN portrait_media_id;
         PRAGMA user_version = 22;",
    )?;
    init_db(&conn)?;
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, super::schema::SCHEMA_VERSION);
    assert!(has_column(&conn, "people", "portrait_media_id")?);
    Ok(())
}

#[test]
fn init_db_migrates_parentage_and_problem_dismissals_to_v17() -> rusqlite::Result<()> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
    init_db(&conn)?;
    conn.execute_batch(
        "ALTER TABLE family_children DROP COLUMN pedigree;
         DROP TABLE problem_dismissals;
         PRAGMA user_version = 15;",
    )?;
    init_db(&conn)?;
    let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    assert_eq!(version, super::schema::SCHEMA_VERSION);
    assert!(has_column(&conn, "family_children", "pedigree")?);
    assert_eq!(
        scalar_count(
            &conn,
            "SELECT COUNT(*) FROM sqlite_master
             WHERE type = 'table' AND name = 'problem_dismissals'",
        )?,
        1
    );
    Ok(())
}

#[test]
fn init_db_rejects_a_newer_schema() -> rusqlite::Result<()> {
    let conn = setup_test_db()?;
    conn.pragma_update(None, "user_version", 99)?;
    assert!(init_db(&conn).is_err(), "a newer schema must be rejected");
    Ok(())
}

#[test]
fn migrates_the_local_family_tree_db_when_present() -> rusqlite::Result<()> {
    let source = std::path::Path::new("test_data/family_tree.db");
    if !source.exists() {
        return Ok(());
    }
    let temp =
        std::env::temp_dir().join(format!("stemma-flow-migrate-{}.db", uuid::Uuid::new_v4()));
    std::fs::copy(source, &temp).expect("fixture copy");
    for suffix in ["-wal", "-shm"] {
        let from = std::path::PathBuf::from(format!("{}{suffix}", source.display()));
        if from.exists() {
            let to = std::path::PathBuf::from(format!("{}{suffix}", temp.display()));
            std::fs::copy(&from, &to).expect("sidecar copy");
        }
    }

    {
        let conn = open_connection(&temp)?;
        let before: i64 = conn.query_row("SELECT COUNT(*) FROM people", [], |row| row.get(0))?;
        assert!(before > 0, "the fixture must contain people");
        init_db(&conn)?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        assert_eq!(version, super::schema::SCHEMA_VERSION);
        let after: i64 = conn.query_row("SELECT COUNT(*) FROM people", [], |row| row.get(0))?;
        assert_eq!(after, before, "migration preserves every person");
    }

    let _ = std::fs::remove_file(&temp);
    for suffix in ["-wal", "-shm"] {
        let path = std::path::PathBuf::from(format!("{}{suffix}", temp.display()));
        let _ = std::fs::remove_file(path);
    }
    Ok(())
}

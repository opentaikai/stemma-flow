//! Per-tree display preferences.

use rusqlite::{Connection, OptionalExtension, params};
use uuid::Uuid;

use crate::model::book::BookDefinition;

/// Preferences stored in the tree itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TreeSettings {
    pub surname_first: bool,
    pub root_person_id: Option<String>,
    pub audit_mode: bool,
}

/// Loads the preferences, defaulting to normal name order.
pub fn load_tree_settings(conn: &Connection) -> Result<TreeSettings, String> {
    let value: Option<String> = conn
        .query_row(
            "SELECT value FROM tree_settings WHERE key = 'surname_first'",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    let root_person_id: Option<String> = conn
        .query_row(
            "SELECT value FROM tree_settings WHERE key = 'root_person_id'",
            [],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()
        .map_err(|error| error.to_string())?
        .flatten()
        .filter(|value| !value.trim().is_empty());
    let audit_mode: Option<String> = conn
        .query_row(
            "SELECT value FROM tree_settings WHERE key = 'audit_mode'",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    Ok(TreeSettings {
        surname_first: matches!(value.as_deref(), Some("1" | "true" | "TRUE")),
        root_person_id,
        audit_mode: matches!(audit_mode.as_deref(), Some("1" | "true" | "TRUE")),
    })
}

/// Stores the surname-first preference in the tree.
pub fn set_surname_first(conn: &Connection, surname_first: bool) -> Result<(), String> {
    conn.execute(
        "INSERT INTO tree_settings (key, value) VALUES ('surname_first', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![if surname_first { "1" } else { "0" }],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

/// Enables or disables the change-explanation requirement for this tree.
pub fn set_audit_mode(conn: &Connection, enabled: bool) -> Result<(), String> {
    conn.execute(
        "INSERT INTO tree_settings (key, value) VALUES ('audit_mode', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![if enabled { "1" } else { "0" }],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

/// Current audit mode for this tree.
pub fn audit_mode(conn: &Connection) -> Result<bool, String> {
    let value: Option<String> = conn
        .query_row(
            "SELECT value FROM tree_settings WHERE key = 'audit_mode'",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    Ok(matches!(value.as_deref(), Some("1" | "true" | "TRUE")))
}

/// Stable identifier for this tree, creating it on first use.
pub fn tree_id(conn: &Connection) -> Result<String, String> {
    if let Some(value) = conn
        .query_row(
            "SELECT value FROM tree_settings WHERE key = 'tree_id'",
            [],
            |row| row.get::<_, Option<String>>(0),
        )
        .optional()
        .map_err(|error| error.to_string())?
        .flatten()
        .filter(|value| !value.trim().is_empty())
    {
        return Ok(value);
    }
    let id = Uuid::new_v4().to_string();
    conn.execute(
        "INSERT OR IGNORE INTO tree_settings (key, value) VALUES ('tree_id', ?1)",
        params![id],
    )
    .map_err(|error| error.to_string())?;
    conn.query_row(
        "SELECT value FROM tree_settings WHERE key = 'tree_id'",
        [],
        |row| row.get(0),
    )
    .map_err(|error| error.to_string())
}

/// Stores or clears the tree's root person.
pub fn set_root_person(conn: &Connection, person_id: Option<&str>) -> Result<(), String> {
    match person_id {
        Some(id) => conn.execute(
            "INSERT INTO tree_settings (key, value) VALUES ('root_person_id', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![id],
        ),
        None => conn.execute("DELETE FROM tree_settings WHERE key = 'root_person_id'", []),
    }
    .map_err(|error| error.to_string())?;
    Ok(())
}

/// Loads the tree's saved family history books.
pub fn load_books(conn: &Connection) -> Result<Vec<BookDefinition>, String> {
    let value: Option<String> = conn
        .query_row(
            "SELECT value FROM tree_settings WHERE key = 'books'",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    let Some(value) = value.filter(|value| !value.trim().is_empty()) else {
        return Ok(Vec::new());
    };
    let mut books: Vec<BookDefinition> =
        serde_json::from_str(&value).map_err(|error| format!("invalid saved books: {error}"))?;
    for book in &mut books {
        book.sanitize();
    }
    Ok(books)
}

/// Stores the tree's family history books.
pub fn save_books(conn: &Connection, books: &[BookDefinition]) -> Result<(), String> {
    if books.is_empty() {
        conn.execute("DELETE FROM tree_settings WHERE key = 'books'", [])
            .map_err(|error| error.to_string())?;
        return Ok(());
    }
    let value = serde_json::to_string(books).map_err(|error| error.to_string())?;
    conn.execute(
        "INSERT INTO tree_settings (key, value) VALUES ('books', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![value],
    )
    .map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::init_db;
    use crate::model::book::BookChapter;

    fn connection() -> Connection {
        let conn = Connection::open_in_memory().expect("in-memory database opens");
        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .expect("pragma applies");
        init_db(&conn).expect("schema initialises");
        conn
    }

    #[test]
    fn defaults_to_normal_order_and_persists() {
        let conn = connection();
        assert!(!load_tree_settings(&conn).expect("settings").surname_first);
        assert!(!load_tree_settings(&conn).expect("settings").audit_mode);
        set_surname_first(&conn, true).expect("set");
        assert!(load_tree_settings(&conn).expect("settings").surname_first);
        set_surname_first(&conn, false).expect("set");
        assert!(!load_tree_settings(&conn).expect("settings").surname_first);
        set_audit_mode(&conn, true).expect("set audit");
        assert!(load_tree_settings(&conn).expect("settings").audit_mode);
        set_audit_mode(&conn, false).expect("set audit");
        assert!(!audit_mode(&conn).expect("audit mode"));
    }

    #[test]
    fn tree_id_is_stable() {
        let conn = connection();
        let first = tree_id(&conn).expect("tree id");
        let second = tree_id(&conn).expect("tree id");
        assert_eq!(first, second);
        assert!(!first.is_empty());
    }

    #[test]
    fn books_round_trip_and_clear() {
        let conn = connection();
        assert!(load_books(&conn).expect("empty books").is_empty());
        let mut book = BookDefinition::new("King family");
        book.chapters
            .push(BookChapter::text("Intro", "Parish records"));
        save_books(&conn, std::slice::from_ref(&book)).expect("save books");
        let loaded = load_books(&conn).expect("load books");
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].title, "King family");
        assert_eq!(loaded[0].chapters[0].title(), "Intro");
        save_books(&conn, &[]).expect("clear books");
        assert!(load_books(&conn).expect("empty books").is_empty());
    }

    #[test]
    fn settings_are_per_tree() {
        let first = connection();
        let second = connection();
        set_surname_first(&first, true).expect("set first");
        assert!(load_tree_settings(&first).expect("first").surname_first);
        assert!(!load_tree_settings(&second).expect("second").surname_first);
    }

    #[test]
    fn root_person_persists_and_clears_per_tree() {
        let first = connection();
        let second = connection();
        assert!(
            load_tree_settings(&first)
                .expect("default")
                .root_person_id
                .is_none()
        );
        set_root_person(&first, Some("p1")).expect("set");
        assert_eq!(
            load_tree_settings(&first)
                .expect("load")
                .root_person_id
                .as_deref(),
            Some("p1")
        );
        assert!(
            load_tree_settings(&second)
                .expect("second")
                .root_person_id
                .is_none()
        );
        set_root_person(&first, None).expect("clear");
        assert!(
            load_tree_settings(&first)
                .expect("clear load")
                .root_person_id
                .is_none()
        );
    }
}

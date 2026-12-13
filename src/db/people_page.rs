//! Keyset-paginated People list queries for large trees.
//!
//! Large-tree mode never materialises every person. This module provides one
//! page at a time, filtered and ordered by indexed columns, with an opaque
//! cursor pointing at the last returned row.

use std::fmt::Write;

use rusqlite::types::Value;
use rusqlite::{Connection, params, params_from_iter};

use super::{DbError, DbResult, PERSON_COLUMNS, Person, person_from_row};

/// Sortable People columns in large-tree mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PeopleSort {
    /// Surname, then given name.
    #[default]
    Surname,
    Gender,
    UpdatedAt,
}

/// The position after the last row of a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeopleCursor {
    /// Values for the sort columns, in order.
    pub keys: Vec<String>,
    pub id: String,
}

/// One request for a page of people.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PeoplePageRequest {
    pub filter: String,
    pub sort: PeopleSort,
    pub ascending: bool,
    pub after: Option<PeopleCursor>,
    pub limit: usize,
}

/// One page of people plus the total matching count and the next cursor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PeoplePage {
    pub people: Vec<Person>,
    pub total: usize,
    pub next: Option<PeopleCursor>,
}

/// Case-insensitive contains filter over the stored name pieces.
const FILTER_SQL: &str = "(?1 = '' OR instr(lower(
    surname || ' ' || given_name || ' ' || middle_name || ' ' || nickname ||
    ' ' || name_prefix || ' ' || name_suffix
), lower(?1)) > 0)";

fn sort_columns(sort: PeopleSort) -> &'static [&'static str] {
    match sort {
        PeopleSort::Surname => &["surname COLLATE NOCASE", "given_name COLLATE NOCASE", "id"],
        PeopleSort::Gender => &[
            "gender",
            "surname COLLATE NOCASE",
            "given_name COLLATE NOCASE",
            "id",
        ],
        PeopleSort::UpdatedAt => &["updated_at", "id"],
    }
}

fn order_clause(sort: PeopleSort, ascending: bool) -> String {
    let direction = if ascending { "ASC" } else { "DESC" };
    sort_columns(sort)
        .iter()
        .map(|column| format!("{column} {direction}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn cursor_for(sort: PeopleSort, person: &Person) -> PeopleCursor {
    let keys = match sort {
        PeopleSort::Surname => vec![person.surname.clone(), person.given_name.clone()],
        PeopleSort::Gender => vec![
            person.gender.clone(),
            person.surname.clone(),
            person.given_name.clone(),
        ],
        PeopleSort::UpdatedAt => vec![person.updated_at.clone()],
    };
    PeopleCursor {
        keys,
        id: person.id.clone(),
    }
}

/// Loads one page of people with keyset pagination.
pub fn load_people_page(conn: &Connection, request: &PeoplePageRequest) -> DbResult<PeoplePage> {
    let filter = request.filter.trim();
    let limit = request.limit.clamp(1, 500);
    let total: i64 = conn.query_row(
        &format!("SELECT COUNT(*) FROM people WHERE {FILTER_SQL}"),
        params![filter],
        |row| row.get(0),
    )?;

    let mut where_sql = format!("WHERE {FILTER_SQL}");
    let mut values = vec![Value::Text(filter.to_string())];
    if let Some(cursor) = &request.after {
        let columns = sort_columns(request.sort);
        if cursor.keys.len() + 1 != columns.len() {
            return Err(DbError::validation(
                "people cursor does not match sort order",
            ));
        }
        let first = values.len() + 1;
        let placeholders = (first..first + columns.len())
            .map(|index| format!("?{index}"))
            .collect::<Vec<_>>()
            .join(", ");
        let operator = if request.ascending { ">" } else { "<" };
        let _ = write!(
            where_sql,
            " AND ({}) {operator} ({placeholders})",
            columns.join(", ")
        );
        values.extend(cursor.keys.iter().cloned().map(Value::Text));
        values.push(Value::Text(cursor.id.clone()));
    }
    let order = order_clause(request.sort, request.ascending);
    values.push(Value::Integer((limit + 1) as i64));
    let sql = format!(
        "SELECT {PERSON_COLUMNS} FROM people {where_sql} ORDER BY {order} LIMIT ?{}",
        values.len()
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(values.iter()), person_from_row)?;
    let mut people = Vec::new();
    for row in rows {
        people.push(row?);
    }
    let has_more = people.len() > limit;
    people.truncate(limit);
    let next = has_more
        .then(|| people.last().map(|person| cursor_for(request.sort, person)))
        .flatten();
    Ok(PeoplePage {
        people,
        total: total.max(0) as usize,
        next,
    })
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;
    use crate::db::{DbResult, init_db};

    fn setup() -> rusqlite::Result<Connection> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        init_db(&conn)?;
        Ok(conn)
    }

    fn insert(
        conn: &Connection,
        id: &str,
        given: &str,
        surname: &str,
        updated: &str,
    ) -> rusqlite::Result<()> {
        conn.execute(
            "INSERT INTO people (id, given_name, surname, gender, updated_at)
             VALUES (?1, ?2, ?3, 'U', ?4)",
            params![id, given, surname, updated],
        )?;
        Ok(())
    }

    fn ids(page: &PeoplePage) -> Vec<&str> {
        page.people
            .iter()
            .map(|person| person.id.as_str())
            .collect()
    }

    #[test]
    fn pages_through_sorted_people_without_gaps() -> DbResult<()> {
        let conn = setup()?;
        insert(&conn, "p1", "Ada", "King", "2024-01-01")?;
        insert(&conn, "p2", "Grace", "Hopper", "2024-01-02")?;
        insert(&conn, "p3", "Ada", "Lovelace", "2024-01-03")?;
        insert(&conn, "p4", "Alan", "Turing", "2024-01-04")?;
        insert(&conn, "p5", "Katherine", "Johnson", "2024-01-05")?;

        let mut after = None;
        let mut seen = Vec::new();
        for _ in 0..3 {
            let page = load_people_page(
                &conn,
                &PeoplePageRequest {
                    filter: String::new(),
                    sort: PeopleSort::Surname,
                    ascending: true,
                    after: after.clone(),
                    limit: 2,
                },
            )?;
            seen.extend(ids(&page).iter().map(|id| id.to_string()));
            after = page.next;
        }
        assert_eq!(seen, vec!["p2", "p5", "p1", "p3", "p4"]);
        Ok(())
    }

    #[test]
    fn pages_mixed_case_names_without_skipping_rows() -> DbResult<()> {
        let conn = setup()?;
        insert(&conn, "p1", "ada", "king", "2024-01-01")?;
        insert(&conn, "p2", "Bea", "Adams", "2024-01-02")?;
        insert(&conn, "p3", "Ada", "Lovelace", "2024-01-03")?;
        insert(&conn, "p4", "alan", "Turing", "2024-01-04")?;

        let mut after = None;
        let mut seen = Vec::new();
        loop {
            let page = load_people_page(
                &conn,
                &PeoplePageRequest {
                    filter: String::new(),
                    sort: PeopleSort::Surname,
                    ascending: true,
                    after: after.clone(),
                    limit: 1,
                },
            )?;
            assert_eq!(page.people.len(), 1, "each page returns one row");
            seen.push(page.people[0].id.clone());
            match page.next {
                Some(next) => after = Some(next),
                None => break,
            }
        }
        assert_eq!(seen, vec!["p2", "p1", "p3", "p4"]);
        Ok(())
    }

    #[test]
    fn filters_names_and_reports_the_matching_total() -> DbResult<()> {
        let conn = setup()?;
        insert(&conn, "p1", "Ada", "King", "2024-01-01")?;
        insert(&conn, "p2", "Grace", "Hopper", "2024-01-02")?;
        insert(&conn, "p3", "Ada", "Lovelace", "2024-01-03")?;

        let page = load_people_page(
            &conn,
            &PeoplePageRequest {
                filter: "ada".to_string(),
                sort: PeopleSort::Surname,
                ascending: true,
                after: None,
                limit: 10,
            },
        )?;
        assert_eq!(page.total, 2);
        assert_eq!(ids(&page), vec!["p1", "p3"]);
        Ok(())
    }

    #[test]
    fn descending_updated_order_uses_the_same_cursor() -> DbResult<()> {
        let conn = setup()?;
        insert(&conn, "p1", "Ada", "King", "2024-01-01")?;
        insert(&conn, "p2", "Grace", "Hopper", "2024-01-02")?;
        insert(&conn, "p3", "Ada", "Lovelace", "2024-01-03")?;

        let first = load_people_page(
            &conn,
            &PeoplePageRequest {
                filter: String::new(),
                sort: PeopleSort::UpdatedAt,
                ascending: false,
                after: None,
                limit: 1,
            },
        )?;
        assert_eq!(ids(&first), vec!["p3"]);
        let second = load_people_page(
            &conn,
            &PeoplePageRequest {
                filter: String::new(),
                sort: PeopleSort::UpdatedAt,
                ascending: false,
                after: first.next,
                limit: 10,
            },
        )?;
        assert_eq!(ids(&second), vec!["p2", "p1"]);
        Ok(())
    }

    #[test]
    fn invalid_cursor_shape_is_rejected() -> DbResult<()> {
        let conn = setup()?;
        let error = load_people_page(
            &conn,
            &PeoplePageRequest {
                filter: String::new(),
                sort: PeopleSort::Surname,
                ascending: true,
                after: Some(PeopleCursor {
                    keys: vec!["only-one".to_string()],
                    id: "p1".to_string(),
                }),
                limit: 10,
            },
        )
        .expect_err("cursor must match the sort columns");
        assert!(error.to_string().contains("cursor"));
        Ok(())
    }

    #[test]
    fn empty_page_has_no_next_cursor() -> DbResult<()> {
        let conn = setup()?;
        let page = load_people_page(
            &conn,
            &PeoplePageRequest {
                filter: String::new(),
                sort: PeopleSort::Surname,
                ascending: true,
                after: None,
                limit: 10,
            },
        )?;
        assert!(page.people.is_empty());
        assert_eq!(page.total, 0);
        assert!(page.next.is_none());
        Ok(())
    }

    #[test]
    fn page_rows_only_include_the_selected_people() -> DbResult<()> {
        let conn = setup()?;
        insert(&conn, "p1", "Ada", "King", "2024-01-01")?;
        insert(&conn, "p2", "Grace", "Hopper", "2024-01-02")?;
        let page = load_people_page(
            &conn,
            &PeoplePageRequest {
                filter: String::new(),
                sort: PeopleSort::Surname,
                ascending: true,
                after: None,
                limit: 1,
            },
        )?;
        assert_eq!(page.people.len(), 1);
        assert_eq!(page.people[0].id, "p2");
        assert!(page.next.is_some());
        Ok(())
    }
}

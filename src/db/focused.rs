//! On-demand neighborhoods for large-tree graph and inspector views.
//!
//! The full tree is never loaded. These queries select a small set of people
//! around a root, then load only the families and child links needed by the
//! existing layout code.

use std::collections::HashSet;

use rusqlite::types::Value;
use rusqlite::{Connection, OptionalExtension, params, params_from_iter};

use super::people::{VitalDates, load_person, load_vital_dates_for};
use super::{DbResult, Family, FamilyTree, PERSON_COLUMNS, Person, person_from_row};
use crate::model::name::format_name;

/// Which focused graph to build around a person.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusedMode {
    /// Ancestors, including the root.
    Pedigree,
    /// Parents, siblings, spouses and children.
    Family,
    /// Descendants and their spouses, including the root.
    Descendants,
}

/// A name and id for one on-demand relative.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelatedPerson {
    pub id: String,
    pub name: String,
}

/// On-demand inspector data for one person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonContext {
    pub person: Person,
    pub vitals: VitalDates,
    pub parents: Vec<RelatedPerson>,
    pub spouses: Vec<RelatedPerson>,
    pub children: Vec<RelatedPerson>,
}

/// Builds a small family tree around `root_id` for the requested mode.
pub fn load_focused_tree(
    conn: &Connection,
    root_id: &str,
    mode: FocusedMode,
    generations: usize,
) -> DbResult<FamilyTree> {
    if load_person(conn, root_id)?.is_none() {
        return Ok(FamilyTree::default());
    }
    let mut ids = match mode {
        FocusedMode::Pedigree => query_ancestors(conn, root_id, generations.saturating_sub(1))?,
        FocusedMode::Family => family_neighborhood_ids(conn, root_id)?,
        FocusedMode::Descendants => {
            query_descendants(conn, root_id, generations.saturating_sub(1))?
        }
    };
    if mode == FocusedMode::Descendants {
        add_spouses(conn, &mut ids)?;
    }
    load_tree_for_ids(conn, &ids)
}

/// Loads one person's core details and immediate relatives on demand.
pub fn load_person_context(
    conn: &Connection,
    person_id: &str,
    surname_first: bool,
) -> DbResult<Option<PersonContext>> {
    let Some(person) = load_person(conn, person_id)? else {
        return Ok(None);
    };
    let vitals = load_vital_dates_for(conn, person_id)?;
    let parents = related_people(
        conn,
        "SELECT p.name_prefix, p.given_name, p.middle_name, p.surname,
                p.name_suffix, p.id
         FROM family_children fc
         JOIN families f ON f.id = fc.family_id
         JOIN people p ON p.id = f.husband_id OR p.id = f.wife_id
         WHERE fc.child_id = ?1
         ORDER BY p.rowid",
        person_id,
        surname_first,
    )?;
    let spouses = related_people(
        conn,
        "SELECT p.name_prefix, p.given_name, p.middle_name, p.surname,
                p.name_suffix, p.id
         FROM families f
         JOIN people p
           ON (p.id = f.husband_id OR p.id = f.wife_id) AND p.id <> ?1
         WHERE f.husband_id = ?1 OR f.wife_id = ?1
         ORDER BY p.rowid",
        person_id,
        surname_first,
    )?;
    let children = related_people(
        conn,
        "SELECT p.name_prefix, p.given_name, p.middle_name, p.surname,
                p.name_suffix, p.id
         FROM families f
         JOIN family_children fc ON fc.family_id = f.id
         JOIN people p ON p.id = fc.child_id
         WHERE f.husband_id = ?1 OR f.wife_id = ?1
         ORDER BY p.rowid",
        person_id,
        surname_first,
    )?;
    Ok(Some(PersonContext {
        person,
        vitals,
        parents,
        spouses,
        children,
    }))
}

fn placeholders(start: usize, len: usize) -> String {
    (start..start + len)
        .map(|index| format!("?{index}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn query_ancestors(
    conn: &Connection,
    root_id: &str,
    max_depth: usize,
) -> DbResult<HashSet<String>> {
    let mut stmt = conn.prepare(
        "WITH RECURSIVE ancestors(id, depth) AS (
             SELECT id, 0 FROM people WHERE id = ?1
             UNION
             SELECT parent.id, ancestors.depth + 1
             FROM ancestors
             JOIN family_children fc ON fc.child_id = ancestors.id
             JOIN families f ON f.id = fc.family_id
             JOIN people parent ON parent.id = f.husband_id OR parent.id = f.wife_id
             WHERE ancestors.depth < ?2
         )
         SELECT id FROM ancestors",
    )?;
    collect_ids(stmt.query_map(params![root_id, max_depth as i64], |row| row.get(0))?)
}

fn query_descendants(
    conn: &Connection,
    root_id: &str,
    max_depth: usize,
) -> DbResult<HashSet<String>> {
    let mut stmt = conn.prepare(
        "WITH RECURSIVE descendants(id, depth) AS (
             SELECT id, 0 FROM people WHERE id = ?1
             UNION
             SELECT fc.child_id, descendants.depth + 1
             FROM descendants
             JOIN families f
               ON f.husband_id = descendants.id OR f.wife_id = descendants.id
             JOIN family_children fc ON fc.family_id = f.id
             WHERE descendants.depth < ?2
         )
         SELECT id FROM descendants",
    )?;
    collect_ids(stmt.query_map(params![root_id, max_depth as i64], |row| row.get(0))?)
}

fn collect_ids<I>(rows: I) -> DbResult<HashSet<String>>
where
    I: Iterator<Item = rusqlite::Result<String>>,
{
    let mut ids = HashSet::new();
    for row in rows {
        ids.insert(row?);
    }
    Ok(ids)
}

fn family_neighborhood_ids(conn: &Connection, root_id: &str) -> DbResult<HashSet<String>> {
    let mut ids = HashSet::from([root_id.to_string()]);
    let mut families: Vec<String> = Vec::new();
    let mut stmt = conn.prepare("SELECT id FROM families WHERE husband_id = ?1 OR wife_id = ?1")?;
    for row in stmt.query_map([root_id], |row| row.get::<_, String>(0))? {
        families.push(row?);
    }
    let mut stmt = conn.prepare("SELECT family_id FROM family_children WHERE child_id = ?1")?;
    for row in stmt.query_map([root_id], |row| row.get::<_, String>(0))? {
        families.push(row?);
    }
    for family_id in families {
        let family: Option<(Option<String>, Option<String>)> = conn
            .query_row(
                "SELECT husband_id, wife_id FROM families WHERE id = ?1",
                [&family_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        if let Some((husband, wife)) = family {
            ids.extend(husband);
            ids.extend(wife);
        }
        let mut stmt = conn.prepare("SELECT child_id FROM family_children WHERE family_id = ?1")?;
        for row in stmt.query_map([&family_id], |row| row.get::<_, String>(0))? {
            ids.insert(row?);
        }
    }
    Ok(ids)
}

fn add_spouses(conn: &Connection, ids: &mut HashSet<String>) -> DbResult<()> {
    let id_list: Vec<String> = ids.iter().cloned().collect();
    let placeholders = placeholders(1, id_list.len());
    let sql = format!(
        "SELECT DISTINCT husband_id, wife_id FROM families
         WHERE husband_id IN ({placeholders}) OR wife_id IN ({placeholders})"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_from_iter(id_list.iter()), |row| {
        Ok((
            row.get::<_, Option<String>>(0)?,
            row.get::<_, Option<String>>(1)?,
        ))
    })?;
    for row in rows {
        let (husband, wife) = row?;
        ids.extend(husband);
        ids.extend(wife);
    }
    Ok(())
}

fn load_tree_for_ids(conn: &Connection, ids: &HashSet<String>) -> DbResult<FamilyTree> {
    if ids.is_empty() {
        return Ok(FamilyTree::default());
    }
    let id_list: Vec<&String> = ids.iter().collect();
    let people_placeholders = placeholders(1, id_list.len());
    let people_sql = format!(
        "SELECT {PERSON_COLUMNS} FROM people
         WHERE id IN ({people_placeholders}) ORDER BY rowid"
    );
    let mut stmt = conn.prepare(&people_sql)?;
    let people: Vec<Person> = stmt
        .query_map(params_from_iter(id_list.iter().copied()), person_from_row)?
        .collect::<rusqlite::Result<_>>()?;
    if people.is_empty() {
        return Ok(FamilyTree::default());
    }

    let families_sql = format!(
        "SELECT id, husband_id, wife_id, created_at FROM families
         WHERE (husband_id IN ({people_placeholders})
                AND wife_id IN ({people_placeholders}))
            OR id IN (SELECT family_id FROM family_children
                      WHERE child_id IN ({people_placeholders}))
         ORDER BY rowid"
    );
    let mut stmt = conn.prepare(&families_sql)?;
    let families: Vec<Family> = stmt
        .query_map(params_from_iter(id_list.iter().copied()), |row| {
            Ok(Family {
                id: row.get(0)?,
                husband_id: row.get(1)?,
                wife_id: row.get(2)?,
                created_at: row.get(3)?,
            })
        })?
        .collect::<rusqlite::Result<_>>()?;
    if families.is_empty() {
        return Ok(FamilyTree {
            people,
            families,
            child_links: Vec::new(),
        });
    }

    let family_ids: Vec<&String> = families.iter().map(|family| &family.id).collect();
    let family_placeholders = placeholders(1, family_ids.len());
    let child_placeholders = placeholders(family_ids.len() + 1, id_list.len());
    let links_sql = format!(
        "SELECT family_id, child_id FROM family_children
         WHERE family_id IN ({family_placeholders})
           AND child_id IN ({child_placeholders})
         ORDER BY rowid"
    );
    let mut values = Vec::with_capacity(family_ids.len() + id_list.len());
    values.extend(family_ids.iter().map(|id| Value::Text((*id).clone())));
    values.extend(id_list.iter().map(|id| Value::Text((*id).clone())));
    let mut stmt = conn.prepare(&links_sql)?;
    let child_links: Vec<(String, String)> = stmt
        .query_map(params_from_iter(values.iter()), |row| {
            Ok((row.get(0)?, row.get(1)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    Ok(FamilyTree {
        people,
        families,
        child_links,
    })
}

fn related_people(
    conn: &Connection,
    sql: &str,
    person_id: &str,
    surname_first: bool,
) -> DbResult<Vec<RelatedPerson>> {
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([person_id], |row| {
        Ok(RelatedPerson {
            id: row.get(5)?,
            name: format_name(
                &row.get::<_, String>(0)?,
                &row.get::<_, String>(1)?,
                &row.get::<_, String>(2)?,
                &row.get::<_, String>(3)?,
                &row.get::<_, String>(4)?,
                surname_first,
            ),
        })
    })?;
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for row in rows {
        let person = row?;
        if seen.insert(person.id.clone()) {
            out.push(person);
        }
    }
    Ok(out)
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

    fn person(conn: &Connection, id: &str, given: &str, surname: &str) -> rusqlite::Result<()> {
        conn.execute(
            "INSERT INTO people (id, given_name, surname, gender)
             VALUES (?1, ?2, ?3, 'U')",
            params![id, given, surname],
        )?;
        Ok(())
    }

    fn family(
        conn: &Connection,
        id: &str,
        husband: &str,
        wife: &str,
        children: &[&str],
    ) -> rusqlite::Result<()> {
        conn.execute(
            "INSERT INTO families (id, husband_id, wife_id) VALUES (?1, ?2, ?3)",
            params![id, husband, wife],
        )?;
        for child in children {
            conn.execute(
                "INSERT INTO family_children (family_id, child_id) VALUES (?1, ?2)",
                params![id, child],
            )?;
        }
        Ok(())
    }

    fn fixture(conn: &Connection) -> rusqlite::Result<()> {
        for (id, given, surname) in [
            ("gf", "George", "Root"),
            ("gm", "Grace", "Root"),
            ("father", "Frank", "Root"),
            ("mother", "Mary", "Root"),
            ("root", "Ada", "Root"),
            ("sibling", "Sam", "Root"),
            ("spouse", "Jo", "King"),
            ("child1", "Cara", "Root"),
            ("child1_spouse", "Lee", "King"),
            ("child2", "Dana", "Root"),
            ("grandchild", "Eli", "Root"),
        ] {
            person(conn, id, given, surname)?;
        }
        family(conn, "f_gp", "gf", "gm", &["father"])?;
        family(conn, "f_parents", "father", "mother", &["root", "sibling"])?;
        family(conn, "f_root", "root", "spouse", &["child1", "child2"])?;
        family(conn, "f_child1", "child1", "child1_spouse", &["grandchild"])?;
        Ok(())
    }

    fn ids(tree: &FamilyTree) -> HashSet<&str> {
        tree.people
            .iter()
            .map(|person| person.id.as_str())
            .collect()
    }

    #[test]
    fn pedigree_contains_only_the_ancestor_lines() -> DbResult<()> {
        let conn = setup()?;
        fixture(&conn)?;
        let tree = load_focused_tree(&conn, "root", FocusedMode::Pedigree, 3)?;
        assert_eq!(
            ids(&tree),
            HashSet::from(["root", "father", "mother", "gf", "gm"])
        );
        Ok(())
    }

    #[test]
    fn descendants_include_spouses_and_exclude_ancestors() -> DbResult<()> {
        let conn = setup()?;
        fixture(&conn)?;
        let tree = load_focused_tree(&conn, "root", FocusedMode::Descendants, 3)?;
        assert_eq!(
            ids(&tree),
            HashSet::from([
                "root",
                "spouse",
                "child1",
                "child1_spouse",
                "child2",
                "grandchild",
            ])
        );
        Ok(())
    }

    #[test]
    fn family_mode_keeps_parents_siblings_and_children() -> DbResult<()> {
        let conn = setup()?;
        fixture(&conn)?;
        let tree = load_focused_tree(&conn, "root", FocusedMode::Family, 0)?;
        assert_eq!(
            ids(&tree),
            HashSet::from([
                "root", "spouse", "child1", "child2", "father", "mother", "sibling",
            ])
        );
        Ok(())
    }

    #[test]
    fn context_lists_immediate_relatives_on_demand() -> DbResult<()> {
        let conn = setup()?;
        fixture(&conn)?;
        let context = load_person_context(&conn, "root", false)?.expect("root context");
        assert_eq!(context.person.given_name, "Ada");
        assert_eq!(
            context
                .parents
                .iter()
                .map(|person| person.id.as_str())
                .collect::<HashSet<_>>(),
            HashSet::from(["father", "mother"])
        );
        assert_eq!(
            context
                .spouses
                .iter()
                .map(|person| person.id.as_str())
                .collect::<Vec<_>>(),
            vec!["spouse"]
        );
        assert_eq!(
            context
                .children
                .iter()
                .map(|person| person.id.as_str())
                .collect::<HashSet<_>>(),
            HashSet::from(["child1", "child2"])
        );
        assert_eq!(context.parents[0].name, "Frank Root");
        Ok(())
    }

    #[test]
    fn unknown_root_returns_an_empty_focused_tree() -> DbResult<()> {
        let conn = setup()?;
        let tree = load_focused_tree(&conn, "missing", FocusedMode::Family, 3)?;
        assert!(tree.people.is_empty());
        assert!(tree.families.is_empty());
        assert!(tree.child_links.is_empty());
        Ok(())
    }
}

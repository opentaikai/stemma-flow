//! Tree data and per-tree derived state.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;

use crate::db::FamilyTree;
use crate::db::MarriageInfo;
use crate::db::Pedigree;
use crate::db::Person;
use crate::db::bookmarks::BookmarkPerson;
use crate::db::people::{PersonExtras, VitalDates};
use crate::db::settings::TreeSettings;
use crate::gui::watchlist::PersonRow;
use crate::model::navigation::NavigationHistory;
use crate::model::person_badge::PersonBadge;

use super::RelationshipCache;

/// Id-to-position index over `FamilyTree::people`.
///
/// Borrowed keys would make this self-referential with [`TreeSession::tree`],
/// so the index stores positions instead. Rebuild it whenever `people` is
/// replaced or reordered; in-place row updates keep positions stable.
#[derive(Default)]
pub(super) struct PersonIndex {
    positions: HashMap<String, usize>,
}

impl PersonIndex {
    /// Rebuilds the index after `people` changes. Duplicate ids keep the
    /// first record, matching the previous linear lookups.
    pub(super) fn rebuild(&mut self, people: &[Person]) {
        self.positions.clear();
        self.positions.reserve(people.len());
        for (position, person) in people.iter().enumerate() {
            self.positions.entry(person.id.clone()).or_insert(position);
        }
    }

    /// Resolves `id` to a position, or returns `None` when the index is stale.
    pub(super) fn position(&self, people: &[Person], id: &str) -> Option<usize> {
        let position = *self.positions.get(id)?;
        let person = people.get(position)?;
        (person.id == id).then_some(position)
    }

    /// Resolves `id` to a person, or returns `None` when the index is stale.
    pub(super) fn get<'a>(&self, people: &'a [Person], id: &str) -> Option<&'a Person> {
        self.position(people, id)
            .and_then(|position| people.get(position))
    }
}

/// Id-to-position index over [`TreeSession::rows`].
#[derive(Default)]
pub(super) struct RowIndex {
    positions: HashMap<String, usize>,
}

impl RowIndex {
    /// Rebuilds the index after `rows` changes. Duplicate ids keep the first
    /// record, matching linear lookups.
    pub(super) fn rebuild(&mut self, rows: &[PersonRow]) {
        self.positions.clear();
        self.positions.reserve(rows.len());
        for (position, row) in rows.iter().enumerate() {
            self.positions.entry(row.id.clone()).or_insert(position);
        }
    }

    /// Resolves `id` to a position, or returns `None` when the index is stale.
    pub(super) fn position(&self, rows: &[PersonRow], id: &str) -> Option<usize> {
        let position = *self.positions.get(id)?;
        let row = rows.get(position)?;
        (row.id == id).then_some(position)
    }

    /// Resolves `id` to a row, or returns `None` when the index is stale.
    pub(super) fn get<'a>(&self, rows: &'a [PersonRow], id: &str) -> Option<&'a PersonRow> {
        self.position(rows, id)
            .and_then(|position| rows.get(position))
    }

    pub(super) fn insert(&mut self, id: String, position: usize) {
        self.positions.insert(id, position);
    }
}

/// Tree data and per-tree derived state shared by the window.
#[derive(Default)]
pub(in crate::gui) struct TreeSession {
    pub(super) tree: FamilyTree,
    pub(super) child_pedigrees: HashMap<(String, String), Pedigree>,
    pub(super) person_index: PersonIndex,
    pub(super) row_index: RowIndex,
    pub(super) relationship_cache: RefCell<Option<RelationshipCache>>,
    pub(super) dates: HashMap<String, VitalDates>,
    pub(super) extras: HashMap<String, PersonExtras>,
    pub(super) marriages: HashMap<String, MarriageInfo>,
    pub(super) tree_settings: TreeSettings,
    pub(super) rows: Vec<PersonRow>,
    pub(super) person_badges: HashMap<String, Vec<PersonBadge>>,
    pub(super) bookmarks: Vec<BookmarkPerson>,
    pub(super) history: NavigationHistory,
    pub(super) pending_history_nav: Option<String>,
    pub(super) tree_revision: u64,
    pub(super) seen_db: Option<PathBuf>,
}

impl TreeSession {
    /// Rebuilds the person index after [`Self::tree`] is replaced.
    pub(super) fn rebuild_person_index(&mut self) {
        self.person_index.rebuild(&self.tree.people);
    }

    /// Looks up a person by id without scanning the whole tree.
    ///
    /// Falls back to a scan when the index is missing or stale, so callers
    /// stay correct even if a tree was assigned without rebuilding.
    pub(super) fn person(&self, id: &str) -> Option<&Person> {
        self.person_index
            .get(&self.tree.people, id)
            .or_else(|| self.tree.people.iter().find(|person| person.id == id))
    }

    /// Mutable person access by id, using the index and falling back to a scan.
    pub(super) fn person_mut(&mut self, id: &str) -> Option<&mut Person> {
        let position = self
            .person_index
            .position(&self.tree.people, id)
            .or_else(|| self.tree.people.iter().position(|person| person.id == id))?;
        self.tree.people.get_mut(position)
    }

    /// Rebuilds the row index after [`Self::rows`] is replaced.
    pub(super) fn rebuild_row_index(&mut self) {
        self.row_index.rebuild(&self.rows);
    }

    /// Looks up a grid row by id without scanning the whole list.
    pub(super) fn row(&self, id: &str) -> Option<&PersonRow> {
        self.row_index
            .get(&self.rows, id)
            .or_else(|| self.rows.iter().find(|row| row.id == id))
    }

    /// Mutable row access by id, using the index and falling back to a scan.
    pub(super) fn row_mut(&mut self, id: &str) -> Option<&mut PersonRow> {
        let position = self
            .row_index
            .position(&self.rows, id)
            .or_else(|| self.rows.iter().position(|row| row.id == id))?;
        self.rows.get_mut(position)
    }

    /// Appends a row and keeps the index in sync.
    pub(super) fn push_row(&mut self, row: PersonRow) {
        let position = self.rows.len();
        self.row_index.insert(row.id.clone(), position);
        self.rows.push(row);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn person(id: &str) -> Person {
        let mut person = Person::new("Ada", "King", "F");
        person.id = id.to_string();
        person
    }

    #[test]
    fn index_resolves_every_id_and_rejects_unknown_ones() {
        let people = vec![person("a"), person("b")];
        let mut index = PersonIndex::default();
        index.rebuild(&people);
        for person in &people {
            assert_eq!(
                index
                    .get(&people, &person.id)
                    .map(|person| person.id.as_str()),
                Some(person.id.as_str())
            );
        }
        assert!(index.get(&people, "missing").is_none());
    }

    #[test]
    fn duplicate_ids_keep_the_first_record() {
        let mut first = person("dup");
        first.given_name = "First".to_string();
        let mut second = person("dup");
        second.given_name = "Second".to_string();
        let people = vec![first, second];
        let mut index = PersonIndex::default();
        index.rebuild(&people);
        assert_eq!(
            index
                .get(&people, "dup")
                .map(|person| person.given_name.as_str()),
            Some("First")
        );
    }

    #[test]
    fn stale_index_entries_are_rejected() {
        let people = vec![person("a")];
        let mut index = PersonIndex::default();
        index.rebuild(&people);
        let replacement = vec![person("b")];
        assert!(index.get(&replacement, "a").is_none());
    }

    #[test]
    fn session_lookup_uses_the_index_and_falls_back_when_missing() {
        let mut session = TreeSession::default();
        session.tree.people = vec![person("a")];

        // No rebuild yet: the fallback scan must still find the person.
        assert_eq!(
            session.person("a").map(|person| person.id.as_str()),
            Some("a")
        );

        session.rebuild_person_index();
        assert_eq!(
            session.person("a").map(|person| person.id.as_str()),
            Some("a")
        );
        assert!(session.person("missing").is_none());
    }

    #[test]
    fn person_mut_updates_in_place_without_rebuilding() {
        let mut session = TreeSession::default();
        session.tree.people = vec![person("a")];
        session.rebuild_person_index();

        session.person_mut("a").expect("indexed person").given_name = "Changed".to_string();

        assert_eq!(
            session.person("a").map(|person| person.given_name.as_str()),
            Some("Changed")
        );
    }

    fn row(id: &str) -> PersonRow {
        let mut person = person(id);
        person.given_name = format!("Person {id}");
        crate::gui::watchlist::person_row(&person, None, None, &[], None, false, None)
    }

    #[test]
    fn push_row_keeps_the_row_index_in_sync() {
        let mut session = TreeSession::default();
        session.push_row(row("a"));
        session.push_row(row("b"));

        assert_eq!(session.row("b").map(|row| row.id.as_str()), Some("b"));

        session.row_mut("a").expect("indexed row").given_name = "Changed".to_string();
        assert_eq!(
            session.row("a").map(|row| row.given_name.as_str()),
            Some("Changed")
        );
    }

    #[test]
    fn row_lookup_falls_back_when_the_index_is_missing() {
        let mut session = TreeSession {
            rows: vec![row("a")],
            ..TreeSession::default()
        };

        // No rebuild yet: the fallback scan must still find the row.
        assert_eq!(session.row("a").map(|row| row.id.as_str()), Some("a"));

        session.rebuild_row_index();
        assert_eq!(session.row("a").map(|row| row.id.as_str()), Some("a"));
        assert!(session.row("missing").is_none());
    }
}

//! Tree data and per-tree derived state.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;

use crate::db::FamilyTree;
use crate::db::MarriageInfo;
use crate::db::bookmarks::BookmarkPerson;
use crate::db::people::{PersonExtras, VitalDates};
use crate::db::settings::TreeSettings;
use crate::gui::watchlist::PersonRow;
use crate::model::navigation::NavigationHistory;
use crate::model::person_badge::PersonBadge;

use super::RelationshipCache;

/// Tree data and per-tree derived state shared by the window.
#[derive(Default)]
pub(in crate::gui) struct TreeSession {
    pub(super) tree: FamilyTree,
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

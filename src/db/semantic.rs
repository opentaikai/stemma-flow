//! Semantic consistency checks and conservative structural repairs.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use rusqlite::{Connection, OptionalExtension, params};

use crate::db::{DbError, DbResult};

/// Issues grouped by their repair category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SemanticCategory {
    DanglingLinks,
    OptionalReferences,
    MissingFactTypes,
    MissingRoles,
    InvalidPedigree,
    DanglingRoot,
    PlaceCycles,
    InvalidCoordinates,
    SelfParentLinks,
    EventOwnerProblems,
    OrphanData,
    DuplicateEvents,
    FamilyStructure,
    UnclassifiedForeignKeys,
}

impl SemanticCategory {
    /// Categories the repair tool may change automatically.
    pub const REPAIRABLE: [Self; 9] = [
        Self::DanglingLinks,
        Self::OptionalReferences,
        Self::MissingFactTypes,
        Self::MissingRoles,
        Self::InvalidPedigree,
        Self::DanglingRoot,
        Self::PlaceCycles,
        Self::InvalidCoordinates,
        Self::SelfParentLinks,
    ];

    /// Every category in display order.
    pub const ALL: [Self; 14] = [
        Self::DanglingLinks,
        Self::OptionalReferences,
        Self::MissingFactTypes,
        Self::MissingRoles,
        Self::InvalidPedigree,
        Self::DanglingRoot,
        Self::PlaceCycles,
        Self::InvalidCoordinates,
        Self::SelfParentLinks,
        Self::EventOwnerProblems,
        Self::OrphanData,
        Self::DuplicateEvents,
        Self::FamilyStructure,
        Self::UnclassifiedForeignKeys,
    ];

    pub fn is_repairable(self) -> bool {
        Self::REPAIRABLE.contains(&self)
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::DanglingLinks => "semantic.category_dangling_links",
            Self::OptionalReferences => "semantic.category_optional_references",
            Self::MissingFactTypes => "semantic.category_missing_fact_types",
            Self::MissingRoles => "semantic.category_missing_roles",
            Self::InvalidPedigree => "semantic.category_invalid_pedigree",
            Self::DanglingRoot => "semantic.category_dangling_root",
            Self::PlaceCycles => "semantic.category_place_cycles",
            Self::InvalidCoordinates => "semantic.category_invalid_coordinates",
            Self::SelfParentLinks => "semantic.category_self_parent_links",
            Self::EventOwnerProblems => "semantic.category_event_owner_problems",
            Self::OrphanData => "semantic.category_orphan_data",
            Self::DuplicateEvents => "semantic.category_duplicate_events",
            Self::FamilyStructure => "semantic.category_family_structure",
            Self::UnclassifiedForeignKeys => "semantic.category_unclassified_foreign_keys",
        }
    }

    pub fn hint_key(self) -> &'static str {
        match self {
            Self::DanglingLinks => "semantic.hint_dangling_links",
            Self::OptionalReferences => "semantic.hint_optional_references",
            Self::MissingFactTypes => "semantic.hint_missing_fact_types",
            Self::MissingRoles => "semantic.hint_missing_roles",
            Self::InvalidPedigree => "semantic.hint_invalid_pedigree",
            Self::DanglingRoot => "semantic.hint_dangling_root",
            Self::PlaceCycles => "semantic.hint_place_cycles",
            Self::InvalidCoordinates => "semantic.hint_invalid_coordinates",
            Self::SelfParentLinks => "semantic.hint_self_parent_links",
            Self::EventOwnerProblems => "semantic.hint_event_owner_problems",
            Self::OrphanData => "semantic.hint_orphan_data",
            Self::DuplicateEvents => "semantic.hint_duplicate_events",
            Self::FamilyStructure => "semantic.hint_family_structure",
            Self::UnclassifiedForeignKeys => "semantic.hint_unclassified_foreign_keys",
        }
    }
}

/// How serious one semantic issue is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticSeverity {
    Error,
    Warning,
    Review,
}

impl SemanticSeverity {
    pub fn label_key(self) -> &'static str {
        match self {
            Self::Error => "semantic.severity_error",
            Self::Warning => "semantic.severity_warning",
            Self::Review => "semantic.severity_review",
        }
    }
}

/// One repairable action. Values are typed; no user data becomes SQL syntax.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemanticRepairAction {
    DeleteLink {
        table: LinkTable,
        rowid: i64,
    },
    SetNull {
        reference: NullableReference,
        rowid: i64,
    },
    InsertFactType {
        key: String,
        scope: SemanticFactScope,
    },
    InsertRole {
        fact_type: String,
        role_key: String,
    },
    NormalizePedigree {
        family_id: String,
        child_id: String,
        value: String,
    },
    ClearRootSetting,
    ClearPlaceParent {
        place_id: String,
    },
    NullCoordinate {
        place_id: String,
        column: CoordinateColumn,
    },
    DeleteSelfParentLink {
        family_id: String,
        child_id: String,
    },
}

/// Link tables whose orphan rows can be removed without deleting primary data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkTable {
    MediaLinks,
    TaskLinks,
    CitationLinks,
    SourceRepositories,
    EventParticipants,
    Associations,
    EventAssociations,
    PersonLabels,
    GroupMembers,
    AlbumMedia,
    Bookmarks,
    FactTypeRoles,
    SourceTemplateFields,
    FamilyChildren,
}

impl LinkTable {
    pub fn name(self) -> &'static str {
        match self {
            Self::MediaLinks => "media_links",
            Self::TaskLinks => "task_links",
            Self::CitationLinks => "citation_links",
            Self::SourceRepositories => "source_repositories",
            Self::EventParticipants => "event_participants",
            Self::Associations => "associations",
            Self::EventAssociations => "event_associations",
            Self::PersonLabels => "person_labels",
            Self::GroupMembers => "group_members",
            Self::AlbumMedia => "album_media",
            Self::Bookmarks => "bookmarks",
            Self::FactTypeRoles => "fact_type_roles",
            Self::SourceTemplateFields => "source_template_fields",
            Self::FamilyChildren => "family_children",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|table| table.name() == name)
    }

    const ALL: [Self; 14] = [
        Self::MediaLinks,
        Self::TaskLinks,
        Self::CitationLinks,
        Self::SourceRepositories,
        Self::EventParticipants,
        Self::Associations,
        Self::EventAssociations,
        Self::PersonLabels,
        Self::GroupMembers,
        Self::AlbumMedia,
        Self::Bookmarks,
        Self::FactTypeRoles,
        Self::SourceTemplateFields,
        Self::FamilyChildren,
    ];
}

/// Optional references that can be cleared when their target is missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NullableReference {
    EventPlace,
    SourceRepository,
    PlaceParent,
    FamilyHusband,
    FamilyWife,
    AlbumPerson,
    CitationEvent,
}

impl NullableReference {
    fn from_table_column(table: &str, column: &str) -> Option<Self> {
        match (table, column) {
            ("events", "place_id") => Some(Self::EventPlace),
            ("sources", "repository_id") => Some(Self::SourceRepository),
            ("places", "parent_place_id") => Some(Self::PlaceParent),
            ("families", "husband_id") => Some(Self::FamilyHusband),
            ("families", "wife_id") => Some(Self::FamilyWife),
            ("albums", "person_id") => Some(Self::AlbumPerson),
            ("citations", "event_id") => Some(Self::CitationEvent),
            _ => None,
        }
    }

    fn sql(self) -> &'static str {
        match self {
            Self::EventPlace => "UPDATE events SET place_id = NULL WHERE rowid = ?1",
            Self::SourceRepository => "UPDATE sources SET repository_id = NULL WHERE rowid = ?1",
            Self::PlaceParent => "UPDATE places SET parent_place_id = NULL WHERE rowid = ?1",
            Self::FamilyHusband => "UPDATE families SET husband_id = NULL WHERE rowid = ?1",
            Self::FamilyWife => "UPDATE families SET wife_id = NULL WHERE rowid = ?1",
            Self::AlbumPerson => "UPDATE albums SET person_id = NULL WHERE rowid = ?1",
            Self::CitationEvent => "UPDATE citations SET event_id = NULL WHERE rowid = ?1",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::EventPlace => "events.place_id",
            Self::SourceRepository => "sources.repository_id",
            Self::PlaceParent => "places.parent_place_id",
            Self::FamilyHusband => "families.husband_id",
            Self::FamilyWife => "families.wife_id",
            Self::AlbumPerson => "albums.person_id",
            Self::CitationEvent => "citations.event_id",
        }
    }
}

/// Fact scope used when repairing a missing event definition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SemanticFactScope {
    Person,
    Family,
    Both,
}

impl SemanticFactScope {
    fn as_str(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Family => "family",
            Self::Both => "both",
        }
    }
}

/// Coordinate column cleared by an invalid-coordinate repair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoordinateColumn {
    Latitude,
    Longitude,
}

impl CoordinateColumn {
    fn name(self) -> &'static str {
        match self {
            Self::Latitude => "latitude",
            Self::Longitude => "longitude",
        }
    }
}

/// One detected issue with an optional repair action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticIssue {
    pub key: String,
    pub category: SemanticCategory,
    pub severity: SemanticSeverity,
    pub title: String,
    pub details: Vec<String>,
    pub action: Option<SemanticRepairAction>,
}

/// Issues for one category, with a capped sample for the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticCategoryReport {
    pub category: SemanticCategory,
    pub count: usize,
    pub sample: Vec<SemanticIssue>,
    pub truncated: bool,
}

/// A complete read-only semantic scan.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SemanticReport {
    pub categories: Vec<SemanticCategoryReport>,
    pub total: usize,
    pub repairable: usize,
    pub review: usize,
    pub duration_ms: u128,
}

/// Result of applying selected repair categories.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticRepairResult {
    pub fixed: usize,
    pub skipped: usize,
    pub report_after: SemanticReport,
    pub duration_ms: u128,
}

const SAMPLE_LIMIT: usize = 100;

/// Runs the semantic scan and caps each category's sample.
pub fn scan(conn: &Connection) -> DbResult<SemanticReport> {
    let started = Instant::now();
    let issues = scan_all(conn)?;
    let mut report = build_report(&issues);
    report.duration_ms = started.elapsed().as_millis();
    Ok(report)
}

/// Applies selected repairable categories in one transaction and re-scans.
pub fn repair(
    conn: &mut Connection,
    selection: &HashSet<SemanticCategory>,
) -> DbResult<SemanticRepairResult> {
    let started = Instant::now();
    let issues = scan_all(conn)?;
    let tx = super::write_transaction(conn)?;
    let mut fixed = 0;
    let mut skipped = 0;
    for issue in &issues {
        if !selection.contains(&issue.category) || !issue.category.is_repairable() {
            continue;
        }
        match &issue.action {
            Some(action) if apply_action(&tx, action)? => fixed += 1,
            _ => skipped += 1,
        }
    }
    // Creating a missing fact type can expose participant roles that were not
    // visible to the first scan.
    if selection.contains(&SemanticCategory::MissingRoles) {
        for issue in missing_roles(&tx)? {
            match &issue.action {
                Some(action) if apply_action(&tx, action)? => fixed += 1,
                _ => skipped += 1,
            }
        }
    }
    tx.commit()?;
    let mut report_after = build_report(&scan_all(conn)?);
    report_after.duration_ms = started.elapsed().as_millis();
    Ok(SemanticRepairResult {
        fixed,
        skipped,
        report_after,
        duration_ms: started.elapsed().as_millis(),
    })
}

fn scan_all(conn: &Connection) -> DbResult<Vec<SemanticIssue>> {
    let fk = scan_foreign_keys(conn)?;
    let mut issues = Vec::new();
    issues.extend(fk.dangling_links);
    issues.extend(fk.optional_references);
    issues.extend(missing_fact_types(conn)?);
    issues.extend(missing_roles(conn)?);
    issues.extend(invalid_pedigree(conn)?);
    issues.extend(dangling_root(conn)?);
    issues.extend(place_cycles(conn)?);
    issues.extend(invalid_coordinates(conn)?);
    issues.extend(self_parent_links(conn)?);
    issues.extend(event_owner_problems(conn)?);
    issues.extend(fk.orphan_data);
    issues.extend(duplicate_events(conn)?);
    issues.extend(family_structure(conn)?);
    issues.extend(fk.unclassified);
    issues.sort_by(|left, right| {
        left.category
            .cmp(&right.category)
            .then_with(|| left.key.cmp(&right.key))
    });
    Ok(issues)
}

fn build_report(issues: &[SemanticIssue]) -> SemanticReport {
    let mut categories = Vec::new();
    let mut total = 0;
    let mut repairable = 0;
    let mut review = 0;
    for category in SemanticCategory::ALL {
        let matching: Vec<&SemanticIssue> = issues
            .iter()
            .filter(|issue| issue.category == category)
            .collect();
        if matching.is_empty() {
            continue;
        }
        let count = matching.len();
        let sample: Vec<SemanticIssue> = matching
            .iter()
            .take(SAMPLE_LIMIT)
            .map(|issue| (*issue).clone())
            .collect();
        total += count;
        if category.is_repairable() {
            repairable += count;
        } else {
            review += count;
        }
        categories.push(SemanticCategoryReport {
            category,
            count,
            truncated: count > sample.len(),
            sample,
        });
    }
    SemanticReport {
        categories,
        total,
        repairable,
        review,
        duration_ms: 0,
    }
}

fn apply_action(conn: &Connection, action: &SemanticRepairAction) -> DbResult<bool> {
    let changed = match action {
        SemanticRepairAction::DeleteLink { table, rowid } => {
            let sql = format!("DELETE FROM {} WHERE rowid = ?1", table.name());
            conn.execute(&sql, params![rowid])? > 0
        }
        SemanticRepairAction::SetNull { reference, rowid } => {
            conn.execute(reference.sql(), params![rowid])? > 0
        }
        SemanticRepairAction::InsertFactType { key, scope } => {
            if let Some(fact) = crate::model::fact::by_key(key) {
                conn.execute(
                    "INSERT OR IGNORE INTO fact_types
                     (key, label, category, gedcom_tag, scope, kind, is_builtin)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1)",
                    params![
                        fact.key,
                        fact.label,
                        fact.category,
                        fact.gedcom_tag,
                        fact.scope.as_str(),
                        fact.kind.as_str()
                    ],
                )? > 0
            } else {
                conn.execute(
                    "INSERT OR IGNORE INTO fact_types
                     (key, label, category, gedcom_tag, scope, kind, is_builtin)
                     VALUES (?1, ?1, NULL, NULL, ?2, 'event', 0)",
                    params![key, scope.as_str()],
                )? > 0
            }
        }
        SemanticRepairAction::InsertRole {
            fact_type,
            role_key,
        } => {
            conn.execute(
                "INSERT OR IGNORE INTO fact_type_roles
             (fact_type_key, role_key, label, sort_order)
             VALUES (?1, ?2, ?2, 0)",
                params![fact_type, role_key],
            )? > 0
        }
        SemanticRepairAction::NormalizePedigree {
            family_id,
            child_id,
            value,
        } => {
            conn.execute(
                "UPDATE family_children SET pedigree = ?3
             WHERE family_id = ?1 AND child_id = ?2 AND pedigree <> ?3",
                params![family_id, child_id, value],
            )? > 0
        }
        SemanticRepairAction::ClearRootSetting => {
            conn.execute("DELETE FROM tree_settings WHERE key = 'root_person_id'", [])? > 0
        }
        SemanticRepairAction::ClearPlaceParent { place_id } => {
            conn.execute(
                "UPDATE places SET parent_place_id = NULL
             WHERE id = ?1 AND parent_place_id IS NOT NULL",
                params![place_id],
            )? > 0
        }
        SemanticRepairAction::NullCoordinate { place_id, column } => {
            let sql = format!(
                "UPDATE places SET {column} = NULL WHERE id = ?1 AND {column} IS NOT NULL",
                column = column.name()
            );
            conn.execute(&sql, params![place_id])? > 0
        }
        SemanticRepairAction::DeleteSelfParentLink {
            family_id,
            child_id,
        } => {
            conn.execute(
                "DELETE FROM family_children WHERE family_id = ?1 AND child_id = ?2",
                params![family_id, child_id],
            )? > 0
        }
    };
    Ok(changed)
}

struct ForeignKeyIssues {
    dangling_links: Vec<SemanticIssue>,
    optional_references: Vec<SemanticIssue>,
    orphan_data: Vec<SemanticIssue>,
    unclassified: Vec<SemanticIssue>,
}

fn scan_foreign_keys(conn: &Connection) -> DbResult<ForeignKeyIssues> {
    const DATA_TABLES: [&str; 7] = [
        "notes",
        "citations",
        "source_fields",
        "alternate_names",
        "place_names",
        "person_drafts",
        "events",
    ];

    let mut stmt = conn.prepare("PRAGMA foreign_key_check")?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, Option<i64>>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    drop(stmt);

    let mut columns: HashMap<String, HashMap<i64, (String, String)>> = HashMap::new();
    let mut dangling_links = Vec::new();
    let mut optional_references = Vec::new();
    let mut orphan_data = Vec::new();
    let mut unclassified = Vec::new();
    let mut seen_links = HashSet::new();

    for (table, rowid, parent, fkid) in rows {
        let Some(rowid) = rowid else {
            unclassified.push(SemanticIssue {
                key: format!("unclassified|{table}|without-rowid|{parent}"),
                category: SemanticCategory::UnclassifiedForeignKeys,
                severity: SemanticSeverity::Review,
                title: format!("{table} (without rowid)"),
                details: vec![parent],
                action: None,
            });
            continue;
        };
        let table_columns = match columns.get(&table) {
            Some(columns) => columns,
            None => {
                let loaded = foreign_key_columns(conn, &table)?;
                columns.insert(table.clone(), loaded);
                columns.get(&table).ok_or_else(|| {
                    DbError::validation("foreign key metadata disappeared during scan")
                })?
            }
        };
        let Some((from, parent_table)) = table_columns.get(&fkid) else {
            unclassified.push(SemanticIssue {
                key: format!("unclassified|{table}|{rowid}|{fkid}"),
                category: SemanticCategory::UnclassifiedForeignKeys,
                severity: SemanticSeverity::Review,
                title: format!("{table} row {rowid}"),
                details: vec![parent],
                action: None,
            });
            continue;
        };

        if let Some(link) = LinkTable::from_name(&table) {
            if seen_links.insert((table.clone(), rowid)) {
                dangling_links.push(SemanticIssue {
                    key: format!("dangling_link|{}|{rowid}", link.name()),
                    category: SemanticCategory::DanglingLinks,
                    severity: SemanticSeverity::Error,
                    title: format!("{} row {rowid} \u{2192} {parent_table}", link.name()),
                    details: vec![from.clone()],
                    action: Some(SemanticRepairAction::DeleteLink { table: link, rowid }),
                });
            }
        } else if let Some(reference) = NullableReference::from_table_column(&table, from) {
            optional_references.push(SemanticIssue {
                key: format!("optional_reference|{}|{rowid}", reference.key()),
                category: SemanticCategory::OptionalReferences,
                severity: SemanticSeverity::Error,
                title: format!("{} row {rowid} \u{2192} {parent_table}", reference.key()),
                details: Vec::new(),
                action: Some(SemanticRepairAction::SetNull { reference, rowid }),
            });
        } else {
            let category = if DATA_TABLES.contains(&table.as_str()) {
                SemanticCategory::OrphanData
            } else {
                SemanticCategory::UnclassifiedForeignKeys
            };
            let issue = SemanticIssue {
                key: format!("orphan|{table}|{rowid}|{from}|{parent_table}"),
                category,
                severity: SemanticSeverity::Review,
                title: format!("{table}.{from} row {rowid} \u{2192} {parent_table}"),
                details: Vec::new(),
                action: None,
            };
            if category == SemanticCategory::OrphanData {
                orphan_data.push(issue);
            } else {
                unclassified.push(issue);
            }
        }
    }

    Ok(ForeignKeyIssues {
        dangling_links,
        optional_references,
        orphan_data,
        unclassified,
    })
}

fn foreign_key_columns(conn: &Connection, table: &str) -> DbResult<HashMap<i64, (String, String)>> {
    let mut stmt =
        conn.prepare("SELECT id, \"table\", \"from\" FROM pragma_foreign_key_list(?1)")?;
    let rows = stmt.query_map(params![table], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    let mut columns = HashMap::new();
    for row in rows {
        let (id, parent, from) = row?;
        columns.insert(id, (from, parent));
    }
    Ok(columns)
}

fn missing_fact_types(conn: &Connection) -> DbResult<Vec<SemanticIssue>> {
    let mut stmt = conn.prepare(
        "SELECT e.event_type,
                MAX(CASE WHEN e.person_id IS NOT NULL THEN 1 ELSE 0 END),
                MAX(CASE WHEN e.family_id IS NOT NULL THEN 1 ELSE 0 END),
                COUNT(*)
         FROM events e
         LEFT JOIN fact_types ft ON ft.key = e.event_type
         WHERE ft.key IS NULL AND trim(e.event_type) <> ''
         GROUP BY e.event_type
         ORDER BY e.event_type",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)? != 0,
                row.get::<_, i64>(2)? != 0,
                row.get::<_, i64>(3)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .map(|(event_type, person, family, count)| {
            let scope = match (person, family) {
                (true, false) => SemanticFactScope::Person,
                (false, true) => SemanticFactScope::Family,
                _ => SemanticFactScope::Both,
            };
            SemanticIssue {
                key: format!("missing_fact_type|{event_type}"),
                category: SemanticCategory::MissingFactTypes,
                severity: SemanticSeverity::Warning,
                title: event_type.clone(),
                details: vec![count.to_string(), scope.as_str().to_string()],
                action: Some(SemanticRepairAction::InsertFactType {
                    key: event_type,
                    scope,
                }),
            }
        })
        .collect())
}

fn missing_roles(conn: &Connection) -> DbResult<Vec<SemanticIssue>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT ep.role_key, e.event_type
         FROM event_participants ep
         JOIN events e ON e.id = ep.event_id
         JOIN fact_types ft ON ft.key = e.event_type
         LEFT JOIN fact_type_roles r
                ON r.fact_type_key = e.event_type AND r.role_key = ep.role_key
         WHERE trim(ep.role_key) <> '' AND r.role_key IS NULL
         ORDER BY e.event_type, ep.role_key",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .map(|(role_key, event_type)| SemanticIssue {
            key: format!("missing_role|{event_type}|{role_key}"),
            category: SemanticCategory::MissingRoles,
            severity: SemanticSeverity::Warning,
            title: format!("{event_type}: {role_key}"),
            details: Vec::new(),
            action: Some(SemanticRepairAction::InsertRole {
                fact_type: event_type,
                role_key,
            }),
        })
        .collect())
}

fn invalid_pedigree(conn: &Connection) -> DbResult<Vec<SemanticIssue>> {
    let mut stmt = conn.prepare(
        "SELECT family_id, child_id, pedigree
         FROM family_children
         WHERE lower(trim(pedigree))
               NOT IN ('birth', 'adopted', 'foster', 'step',
                       'sealing', 'unknown', '')
         ORDER BY family_id, child_id",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .map(|(family_id, child_id, pedigree)| {
            let value = if pedigree.trim().eq_ignore_ascii_case("adoptive") {
                "adopted"
            } else {
                "birth"
            };
            SemanticIssue {
                key: format!("pedigree|{family_id}|{child_id}"),
                category: SemanticCategory::InvalidPedigree,
                severity: SemanticSeverity::Warning,
                title: format!("{family_id} / {child_id}"),
                details: vec![pedigree, value.to_string()],
                action: Some(SemanticRepairAction::NormalizePedigree {
                    family_id,
                    child_id,
                    value: value.to_string(),
                }),
            }
        })
        .collect())
}

fn dangling_root(conn: &Connection) -> DbResult<Vec<SemanticIssue>> {
    let root: Option<String> = conn
        .query_row(
            "SELECT value FROM tree_settings WHERE key = 'root_person_id'",
            [],
            |row| row.get(0),
        )
        .optional()?;
    let Some(root) = root.filter(|value| !value.trim().is_empty()) else {
        return Ok(Vec::new());
    };
    let exists: Option<i64> = conn
        .query_row("SELECT 1 FROM people WHERE id = ?1", params![root], |row| {
            row.get(0)
        })
        .optional()?;
    if exists.is_some() {
        return Ok(Vec::new());
    }
    Ok(vec![SemanticIssue {
        key: format!("dangling_root|{root}"),
        category: SemanticCategory::DanglingRoot,
        severity: SemanticSeverity::Warning,
        title: root,
        details: Vec::new(),
        action: Some(SemanticRepairAction::ClearRootSetting),
    }])
}

fn place_cycles(conn: &Connection) -> DbResult<Vec<SemanticIssue>> {
    let mut stmt = conn.prepare("SELECT id, name, parent_place_id FROM places ORDER BY id")?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let places: HashMap<String, (String, Option<String>)> = rows
        .into_iter()
        .map(|(id, name, parent)| (id, (name, parent)))
        .collect();
    let mut done = HashSet::new();
    let mut issues = Vec::new();
    for id in places.keys() {
        if done.contains(id) {
            continue;
        }
        let mut path = Vec::new();
        let mut positions = HashMap::new();
        let mut current = Some(id.clone());
        let mut cycle = None;
        while let Some(node) = current {
            if done.contains(&node) {
                break;
            }
            if let Some(position) = positions.get(&node).copied() {
                cycle = Some(path[position..].to_vec());
                break;
            }
            positions.insert(node.clone(), path.len());
            path.push(node.clone());
            current = places.get(&node).and_then(|(_, parent)| parent.clone());
        }
        for node in &path {
            done.insert(node.clone());
        }
        let Some(cycle) = cycle else {
            continue;
        };
        let Some(chosen) = cycle.iter().min() else {
            continue;
        };
        let chosen_name = places
            .get(chosen)
            .map(|(name, _)| name.clone())
            .unwrap_or_else(|| chosen.clone());
        let cycle_names: Vec<String> = cycle
            .iter()
            .map(|id| {
                places
                    .get(id)
                    .map(|(name, _)| name.clone())
                    .unwrap_or_else(|| id.clone())
            })
            .collect();
        issues.push(SemanticIssue {
            key: format!("place_cycle|{chosen}"),
            category: SemanticCategory::PlaceCycles,
            severity: SemanticSeverity::Error,
            title: cycle_names.join(" \u{2192} "),
            details: vec![chosen_name],
            action: Some(SemanticRepairAction::ClearPlaceParent {
                place_id: chosen.clone(),
            }),
        });
    }
    Ok(issues)
}

fn invalid_coordinates(conn: &Connection) -> DbResult<Vec<SemanticIssue>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, latitude, longitude FROM places
         WHERE (latitude IS NOT NULL AND (latitude < -90.0 OR latitude > 90.0))
            OR (longitude IS NOT NULL AND (longitude < -180.0 OR longitude > 180.0))
         ORDER BY name COLLATE NOCASE, id",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<f64>>(2)?,
                row.get::<_, Option<f64>>(3)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut issues = Vec::new();
    for (id, name, latitude, longitude) in rows {
        for (column, value) in [
            (CoordinateColumn::Latitude, latitude),
            (CoordinateColumn::Longitude, longitude),
        ] {
            let Some(value) = value else { continue };
            let invalid = match column {
                CoordinateColumn::Latitude => !(-90.0..=90.0).contains(&value),
                CoordinateColumn::Longitude => !(-180.0..=180.0).contains(&value),
            };
            if !invalid {
                continue;
            }
            issues.push(SemanticIssue {
                key: format!("coordinate|{id}|{}", column.name()),
                category: SemanticCategory::InvalidCoordinates,
                severity: SemanticSeverity::Warning,
                title: name.clone(),
                details: vec![column.name().to_string(), value.to_string()],
                action: Some(SemanticRepairAction::NullCoordinate {
                    place_id: id.clone(),
                    column,
                }),
            });
        }
    }
    Ok(issues)
}

fn self_parent_links(conn: &Connection) -> DbResult<Vec<SemanticIssue>> {
    let mut stmt = conn.prepare(
        "SELECT fc.family_id, fc.child_id, p.given_name, p.surname
         FROM family_children fc
         JOIN families f ON f.id = fc.family_id
         JOIN people p ON p.id = fc.child_id
         WHERE fc.child_id = f.husband_id OR fc.child_id = f.wife_id
         ORDER BY fc.family_id, fc.child_id",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .map(|(family_id, child_id, given, surname)| {
            let name = [given, surname]
                .into_iter()
                .filter(|part| !part.trim().is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            SemanticIssue {
                key: format!("self_parent|{family_id}|{child_id}"),
                category: SemanticCategory::SelfParentLinks,
                severity: SemanticSeverity::Error,
                title: if name.is_empty() {
                    child_id.clone()
                } else {
                    name
                },
                details: vec![family_id.clone()],
                action: Some(SemanticRepairAction::DeleteSelfParentLink {
                    family_id,
                    child_id,
                }),
            }
        })
        .collect())
}

fn event_owner_problems(conn: &Connection) -> DbResult<Vec<SemanticIssue>> {
    let mut issues = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT id, event_type, date FROM events
         WHERE person_id IS NULL AND family_id IS NULL ORDER BY id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<String>>(2)?,
        ))
    })?;
    for row in rows {
        let (id, event_type, date) = row?;
        issues.push(owner_issue(
            &id,
            &event_type,
            date.as_deref(),
            "none",
            SemanticSeverity::Error,
        ));
    }
    drop(stmt);

    let mut stmt = conn.prepare(
        "SELECT id, event_type, date FROM events
         WHERE person_id IS NOT NULL AND family_id IS NOT NULL ORDER BY id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Option<String>>(2)?,
        ))
    })?;
    for row in rows {
        let (id, event_type, date) = row?;
        issues.push(owner_issue(
            &id,
            &event_type,
            date.as_deref(),
            "both",
            SemanticSeverity::Error,
        ));
    }
    drop(stmt);

    let mut stmt =
        conn.prepare("SELECT id, date FROM events WHERE trim(event_type) = '' ORDER BY id")?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
    })?;
    for row in rows {
        let (id, date) = row?;
        issues.push(SemanticIssue {
            key: format!("empty_event_type|{id}"),
            category: SemanticCategory::EventOwnerProblems,
            severity: SemanticSeverity::Error,
            title: id,
            details: date.into_iter().collect(),
            action: None,
        });
    }
    Ok(issues)
}

fn owner_issue(
    id: &str,
    event_type: &str,
    date: Option<&str>,
    owner_problem: &str,
    severity: SemanticSeverity,
) -> SemanticIssue {
    SemanticIssue {
        key: format!("event_owner|{id}|{owner_problem}"),
        category: SemanticCategory::EventOwnerProblems,
        severity,
        title: event_type.to_string(),
        details: std::iter::once(id.to_string())
            .chain(date.map(str::to_string))
            .collect(),
        action: None,
    }
}

fn duplicate_events(conn: &Connection) -> DbResult<Vec<SemanticIssue>> {
    let mut stmt = conn.prepare(
        "SELECT e.person_id, e.family_id, e.event_type, e.date, e.place_id,
                e.description, COUNT(*),
                (SELECT name FROM places WHERE id = e.place_id),
                (SELECT trim(coalesce(given_name, '') || ' ' || coalesce(surname, ''))
                 FROM people WHERE id = e.person_id)
         FROM events e
         GROUP BY e.person_id, e.family_id, e.event_type, e.date, e.place_id,
                  e.description
         HAVING COUNT(*) > 1
         ORDER BY e.event_type, e.date",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, Option<String>>(0)?,
                row.get::<_, Option<String>>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Option<String>>(3)?,
                row.get::<_, Option<String>>(4)?,
                row.get::<_, Option<String>>(5)?,
                row.get::<_, i64>(6)?,
                row.get::<_, Option<String>>(7)?,
                row.get::<_, Option<String>>(8)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .map(
            |(
                person,
                family,
                event_type,
                date,
                place_id,
                description,
                count,
                place,
                person_name,
            )| {
                let owner = person_name
                    .filter(|name| !name.trim().is_empty())
                    .or_else(|| family.clone())
                    .or_else(|| person.clone())
                    .unwrap_or_else(|| "?".to_string());
                let mut details = vec![event_type.clone()];
                if let Some(date) = date.as_deref().filter(|date| !date.trim().is_empty()) {
                    details.push(date.to_string());
                }
                if let Some(place) = place.as_deref().filter(|place| !place.trim().is_empty()) {
                    details.push(place.to_string());
                }
                details.push(count.to_string());
                SemanticIssue {
                    key: format!(
                        "duplicate_event|{}|{}|{}|{}|{}|{}",
                        person.as_deref().unwrap_or(""),
                        family.as_deref().unwrap_or(""),
                        event_type,
                        date.as_deref().unwrap_or(""),
                        place_id.as_deref().unwrap_or(""),
                        description.as_deref().unwrap_or("")
                    ),
                    category: SemanticCategory::DuplicateEvents,
                    severity: SemanticSeverity::Warning,
                    title: owner,
                    details,
                    action: None,
                }
            },
        )
        .collect())
}

fn family_structure(conn: &Connection) -> DbResult<Vec<SemanticIssue>> {
    let mut stmt = conn.prepare(
        "SELECT f.id, f.husband_id, p.given_name, p.surname
         FROM families f
         JOIN people p ON p.id = f.husband_id
         WHERE f.husband_id IS NOT NULL AND f.husband_id = f.wife_id
         ORDER BY f.id",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .map(|(family_id, person_id, given, surname)| {
            let name = [given, surname]
                .into_iter()
                .filter(|part| !part.trim().is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            SemanticIssue {
                key: format!("family_spouses|{family_id}"),
                category: SemanticCategory::FamilyStructure,
                severity: SemanticSeverity::Error,
                title: if name.is_empty() { person_id } else { name },
                details: vec![family_id],
                action: None,
            }
        })
        .collect())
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
        conn
    }

    fn issue_categories(report: &SemanticReport) -> HashMap<SemanticCategory, usize> {
        report
            .categories
            .iter()
            .map(|category| (category.category, category.count))
            .collect()
    }

    #[test]
    fn healthy_database_has_no_semantic_issues() {
        let conn = connection();
        let report = scan(&conn).expect("scan");
        assert_eq!(report.total, 0);
        assert!(report.categories.is_empty());
    }

    #[test]
    fn detects_and_repairs_structural_issues() {
        let mut conn = connection();
        conn.execute_batch(
            "INSERT INTO people (id, given_name, surname, gender)
             VALUES ('p1', 'Ada', 'King', 'F'),
                    ('p2', 'Otto', 'King', 'M'),
                    ('p3', 'Bo', 'King', 'M');
             INSERT INTO families (id, husband_id, wife_id)
             VALUES ('f1', 'p1', 'p2');
             INSERT INTO places (id, name, parent_place_id, latitude)
             VALUES ('pl1', 'Cycle A', 'pl2', 120.0),
                    ('pl2', 'Cycle B', 'pl1', NULL);
             INSERT INTO family_children (family_id, child_id, pedigree)
             VALUES ('f1', 'p1', 'adoptive'),
                    ('f1', 'p3', 'adoptive');
             INSERT INTO events (id, event_type, date, person_id, family_id)
             VALUES ('e1', 'CUSTOM', '1900', 'p1', NULL),
                    ('e2', '', '1901', 'p1', NULL),
                    ('e3', 'BIRTH', '1902', 'p1', NULL);
             INSERT INTO event_participants (event_id, person_id, role_key)
             VALUES ('e3', 'p2', 'WITNESS');
             INSERT INTO tree_settings (key, value)
             VALUES ('root_person_id', 'missing');",
        )
        .expect("fixtures");
        conn.execute_batch("PRAGMA foreign_keys = OFF;")
            .expect("off");
        conn.execute_batch(
            "INSERT INTO media (id, file_path) VALUES ('m1', 'photo.jpg');
             INSERT INTO media_links (media_id, person_id) VALUES ('missing', 'p1');
             INSERT INTO events (id, event_type, person_id)
             VALUES ('orphan', 'BIRTH', 'missing-person');
             INSERT INTO events (id, event_type, place_id, person_id)
             VALUES ('e5', 'BIRTH', 'missing-place', 'p1');",
        )
        .expect("orphan fixtures");
        conn.execute_batch("PRAGMA foreign_keys = ON;").expect("on");

        let report = scan(&conn).expect("scan");
        let counts = issue_categories(&report);
        assert!(counts.contains_key(&SemanticCategory::DanglingLinks));
        assert!(counts.contains_key(&SemanticCategory::OptionalReferences));
        assert!(counts.contains_key(&SemanticCategory::MissingFactTypes));
        assert!(counts.contains_key(&SemanticCategory::MissingRoles));
        assert!(counts.contains_key(&SemanticCategory::InvalidPedigree));
        assert!(counts.contains_key(&SemanticCategory::DanglingRoot));
        assert!(counts.contains_key(&SemanticCategory::PlaceCycles));
        assert!(counts.contains_key(&SemanticCategory::InvalidCoordinates));
        assert!(counts.contains_key(&SemanticCategory::SelfParentLinks));
        assert!(counts.contains_key(&SemanticCategory::EventOwnerProblems));
        assert!(counts.contains_key(&SemanticCategory::OrphanData));

        let selection: HashSet<SemanticCategory> =
            SemanticCategory::REPAIRABLE.into_iter().collect();
        let result = repair(&mut conn, &selection).expect("repair");
        assert!(result.fixed >= 8);
        assert_eq!(result.skipped, 0);
        let remaining = issue_categories(&result.report_after);
        for category in SemanticCategory::REPAIRABLE {
            assert!(
                !remaining.contains_key(&category),
                "{category:?} should be repaired"
            );
        }
        assert!(remaining.contains_key(&SemanticCategory::OrphanData));
        assert!(remaining.contains_key(&SemanticCategory::EventOwnerProblems));

        let missing_type: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM fact_types WHERE key = 'CUSTOM'",
                [],
                |row| row.get(0),
            )
            .expect("fact type");
        assert_eq!(missing_type, 1);
        let pedigree: String = conn
            .query_row(
                "SELECT pedigree FROM family_children WHERE child_id = 'p3'",
                [],
                |row| row.get(0),
            )
            .expect("pedigree");
        assert_eq!(pedigree, "adopted");
        let root: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tree_settings WHERE key = 'root_person_id'",
                [],
                |row| row.get(0),
            )
            .expect("root");
        assert_eq!(root, 0);
    }

    #[test]
    fn repair_is_idempotent() {
        let mut conn = connection();
        conn.execute_batch("PRAGMA foreign_keys = OFF;")
            .expect("off");
        conn.execute_batch(
            "INSERT INTO people (id, given_name, surname, gender)
             VALUES ('p1', 'Ada', 'King', 'F');
             INSERT INTO media (id, file_path) VALUES ('m1', 'photo.jpg');
             INSERT INTO media_links (media_id, person_id) VALUES ('missing', 'p1');",
        )
        .expect("fixtures");
        conn.execute_batch("PRAGMA foreign_keys = ON;").expect("on");
        let selection = HashSet::from([SemanticCategory::DanglingLinks]);
        let first = repair(&mut conn, &selection).expect("first");
        assert_eq!(first.fixed, 1);
        let second = repair(&mut conn, &selection).expect("second");
        assert_eq!(second.fixed, 0);
        assert_eq!(second.skipped, 0);
    }

    #[test]
    fn review_only_categories_are_never_repaired() {
        let mut conn = connection();
        conn.execute_batch(
            "INSERT INTO people (id, given_name, surname, gender)
             VALUES ('p1', 'Ada', 'King', 'F');
             INSERT INTO events (id, event_type, person_id, family_id)
             VALUES ('e1', 'BIRTH', NULL, NULL);",
        )
        .expect("fixtures");
        let selection = HashSet::from([SemanticCategory::EventOwnerProblems]);
        let result = repair(&mut conn, &selection).expect("repair");
        assert_eq!(result.fixed, 0);
        assert!(result.report_after.total > 0);
    }
}

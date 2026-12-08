//! Relationship labels relative to a tree's root person.

use std::collections::{HashMap, HashSet, VecDeque};

use crate::db::{Family, FamilyTree, Person};
use crate::i18n::{tr, tr_args};

/// Gender used to pick relationship words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sex {
    Male,
    Female,
    Unknown,
}

impl Sex {
    fn from_code(code: &str) -> Self {
        match code {
            "M" => Self::Male,
            "F" => Self::Female,
            _ => Self::Unknown,
        }
    }
}

/// Structured relationship to the root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kinship {
    Root,
    Spouse(Sex),
    Ancestor { sex: Sex, generations: usize },
    Descendant { sex: Sex, generations: usize },
    Sibling(Sex),
    AuntUncle(Sex),
    NieceNephew(Sex),
    Cousin { degree: usize, removed: usize },
    RelatedByMarriage,
    Unrelated,
}

/// Direction of one step in the shortest relationship path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathKind {
    Parent,
    Child,
    Spouse,
}

/// One person-to-person hop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationshipStep {
    pub to_person_id: String,
    pub kind: PathKind,
}

/// Full calculator result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationshipResult {
    pub kinship: Kinship,
    pub path: Vec<RelationshipStep>,
    pub common_ancestor: Option<String>,
}

impl Kinship {
    pub fn label(&self) -> String {
        match self {
            Self::Root => text("relationship.root"),
            Self::Spouse(sex) => text(match sex {
                Sex::Male => "relationship.husband",
                Sex::Female => "relationship.wife",
                Sex::Unknown => "relationship.spouse",
            }),
            Self::Ancestor { sex, generations } => match generations {
                1 => text(match sex {
                    Sex::Male => "relationship.father",
                    Sex::Female => "relationship.mother",
                    Sex::Unknown => "relationship.parent",
                }),
                2 => text(match sex {
                    Sex::Male => "relationship.grandfather",
                    Sex::Female => "relationship.grandmother",
                    Sex::Unknown => "relationship.grandparent",
                }),
                3 => text(match sex {
                    Sex::Male => "relationship.great_grandfather",
                    Sex::Female => "relationship.great_grandmother",
                    Sex::Unknown => "relationship.great_grandparent",
                }),
                _ => tr_args(
                    "relationship.ancestor",
                    &[("count", generations.to_string())],
                ),
            },
            Self::Descendant { sex, generations } => match generations {
                1 => text(match sex {
                    Sex::Male => "relationship.son",
                    Sex::Female => "relationship.daughter",
                    Sex::Unknown => "relationship.child",
                }),
                2 => text(match sex {
                    Sex::Male => "relationship.grandson",
                    Sex::Female => "relationship.granddaughter",
                    Sex::Unknown => "relationship.grandchild",
                }),
                3 => text(match sex {
                    Sex::Male => "relationship.great_grandson",
                    Sex::Female => "relationship.great_granddaughter",
                    Sex::Unknown => "relationship.great_grandchild",
                }),
                _ => tr_args(
                    "relationship.descendant",
                    &[("count", generations.to_string())],
                ),
            },
            Self::Sibling(sex) => text(match sex {
                Sex::Male => "relationship.brother",
                Sex::Female => "relationship.sister",
                Sex::Unknown => "relationship.sibling",
            }),
            Self::AuntUncle(sex) => text(match sex {
                Sex::Male => "relationship.uncle",
                Sex::Female => "relationship.aunt",
                Sex::Unknown => "relationship.aunt_uncle",
            }),
            Self::NieceNephew(sex) => text(match sex {
                Sex::Male => "relationship.nephew",
                Sex::Female => "relationship.niece",
                Sex::Unknown => "relationship.niece_nephew",
            }),
            Self::Cousin { degree, removed } => {
                if *removed == 0 {
                    tr_args("relationship.cousin", &[("degree", degree.to_string())])
                } else {
                    tr_args(
                        "relationship.cousin_removed",
                        &[
                            ("degree", degree.to_string()),
                            ("removed", removed.to_string()),
                        ],
                    )
                }
            }
            Self::RelatedByMarriage => text("relationship.by_marriage"),
            Self::Unrelated => text("relationship.unrelated"),
        }
    }
}

/// Precomputed person, parent and spouse lookups for repeated relationship
/// queries.
///
/// Building an index costs `O(people + families + child links)`. The free
/// [`relationship_to_root`] and [`relationship_between`] helpers build one per
/// call, so callers that query many people over the same tree should build an
/// index once and reuse [`RelationshipIndex::kinship`].
#[derive(Debug)]
pub struct RelationshipIndex<'a> {
    tree: &'a FamilyTree,
    people: HashMap<&'a str, &'a Person>,
    parents: HashMap<&'a str, HashSet<&'a str>>,
    spouses: HashMap<&'a str, HashSet<&'a str>>,
}

impl<'a> RelationshipIndex<'a> {
    /// Indexes `tree`; repeated ids keep the first record, matching the
    /// previous linear lookups.
    pub fn new(tree: &'a FamilyTree) -> Self {
        let mut people = HashMap::with_capacity(tree.people.len());
        for person in &tree.people {
            people.entry(person.id.as_str()).or_insert(person);
        }
        let mut families: HashMap<&str, &Family> = HashMap::with_capacity(tree.families.len());
        for family in &tree.families {
            families.entry(family.id.as_str()).or_insert(family);
        }
        let mut parents: HashMap<&str, HashSet<&str>> = HashMap::new();
        for (family_id, child_id) in &tree.child_links {
            let Some(family) = families.get(family_id.as_str()) else {
                continue;
            };
            let entry = parents.entry(child_id.as_str()).or_default();
            for parent in [family.husband_id.as_deref(), family.wife_id.as_deref()]
                .into_iter()
                .flatten()
            {
                entry.insert(parent);
            }
        }
        let mut spouses: HashMap<&str, HashSet<&str>> = HashMap::new();
        for family in &tree.families {
            if let (Some(husband), Some(wife)) = (&family.husband_id, &family.wife_id) {
                spouses.entry(husband.as_str()).or_default().insert(wife);
                spouses.entry(wife.as_str()).or_default().insert(husband);
            }
        }
        Self {
            tree,
            people,
            parents,
            spouses,
        }
    }

    /// Computes how `person_id` is related to `reference_id`.
    pub fn kinship(&self, reference_id: &str, person_id: &str) -> Option<Kinship> {
        let person = *self.people.get(person_id)?;
        if !self.people.contains_key(reference_id) {
            return None;
        }
        if reference_id == person_id {
            return Some(Kinship::Root);
        }
        let sex = Sex::from_code(&person.gender);
        if self
            .spouses
            .get(reference_id)
            .is_some_and(|set| set.contains(person_id))
        {
            return Some(Kinship::Spouse(sex));
        }
        let reference_ancestors = ancestor_depths(&self.parents, reference_id);
        let person_ancestors = ancestor_depths(&self.parents, person_id);
        // This person is a descendant of the reference, or an ancestor of it.
        if let Some(depth) = person_ancestors.get(reference_id) {
            return Some(Kinship::Descendant {
                sex,
                generations: *depth,
            });
        }
        if let Some(depth) = reference_ancestors.get(person_id) {
            return Some(Kinship::Ancestor {
                sex,
                generations: *depth,
            });
        }
        if shares_parent(&self.parents, reference_id, person_id) {
            return Some(Kinship::Sibling(sex));
        }
        if self
            .parents
            .get(reference_id)
            .is_some_and(|reference_parents| {
                reference_parents
                    .iter()
                    .any(|parent| shares_parent(&self.parents, parent, person_id))
            })
        {
            return Some(Kinship::AuntUncle(sex));
        }
        if self.parents.get(person_id).is_some_and(|person_parents| {
            person_parents
                .iter()
                .any(|parent| shares_parent(&self.parents, reference_id, parent))
        }) {
            return Some(Kinship::NieceNephew(sex));
        }
        if let Some((degree, removed)) = cousin(reference_ancestors, person_ancestors) {
            return Some(Kinship::Cousin { degree, removed });
        }
        if self.spouses.get(person_id).is_some_and(|people| {
            people
                .iter()
                .any(|other| self.relationship_to_blood(reference_id, other).is_some())
        }) {
            return Some(Kinship::RelatedByMarriage);
        }
        Some(Kinship::Unrelated)
    }

    /// Calculates the relationship from `from_id` to `to_id`, including the
    /// shortest connecting path and nearest shared ancestor.
    pub fn relationship(&self, from_id: &str, to_id: &str) -> Option<RelationshipResult> {
        let kinship = self.kinship(from_id, to_id)?;
        let path = self.shortest_path(from_id, to_id);
        let common_ancestor = if from_id == to_id {
            None
        } else {
            let from_ancestors = ancestor_depths(&self.parents, from_id);
            let to_ancestors = ancestor_depths(&self.parents, to_id);
            from_ancestors
                .iter()
                .filter_map(|(ancestor, from_depth)| {
                    let to_depth = to_ancestors.get(ancestor)?;
                    Some((from_depth + to_depth, *from_depth, ancestor.clone()))
                })
                .filter(|(_, _, ancestor)| ancestor != from_id && ancestor != to_id)
                .min()
                .map(|(_, _, ancestor)| ancestor)
        };
        Some(RelationshipResult {
            kinship,
            path,
            common_ancestor,
        })
    }

    fn relationship_to_blood(&self, reference_id: &str, person_id: &str) -> Option<()> {
        if reference_id == person_id || shares_parent(&self.parents, reference_id, person_id) {
            return Some(());
        }
        let reference_ancestors = ancestor_depths(&self.parents, reference_id);
        let person_ancestors = ancestor_depths(&self.parents, person_id);
        if person_ancestors.contains_key(reference_id)
            || reference_ancestors.contains_key(person_id)
            || cousin(reference_ancestors, person_ancestors).is_some()
        {
            return Some(());
        }
        None
    }

    fn shortest_path(&self, from_id: &str, to_id: &str) -> Vec<RelationshipStep> {
        if from_id == to_id {
            return Vec::new();
        }
        // Group child links by family while keeping their original order so
        // adjacency is inserted family-major, exactly as before.
        let mut children_by_family: HashMap<&str, Vec<&str>> = HashMap::new();
        for (family_id, child_id) in &self.tree.child_links {
            children_by_family
                .entry(family_id.as_str())
                .or_default()
                .push(child_id.as_str());
        }
        let mut adjacency: HashMap<&str, Vec<(&str, PathKind)>> = HashMap::new();
        for family in &self.tree.families {
            if let (Some(husband), Some(wife)) = (&family.husband_id, &family.wife_id) {
                adjacency
                    .entry(husband.as_str())
                    .or_default()
                    .push((wife.as_str(), PathKind::Spouse));
                adjacency
                    .entry(wife.as_str())
                    .or_default()
                    .push((husband.as_str(), PathKind::Spouse));
            }
            let Some(children) = children_by_family.get(family.id.as_str()) else {
                continue;
            };
            for &child_id in children {
                for parent in [family.husband_id.as_deref(), family.wife_id.as_deref()]
                    .into_iter()
                    .flatten()
                {
                    adjacency
                        .entry(parent)
                        .or_default()
                        .push((child_id, PathKind::Child));
                    adjacency
                        .entry(child_id)
                        .or_default()
                        .push((parent, PathKind::Parent));
                }
            }
        }
        let mut previous: HashMap<&str, (&str, PathKind)> = HashMap::new();
        let mut seen = HashSet::from([from_id]);
        let mut queue = VecDeque::from([from_id]);
        while let Some(current) = queue.pop_front() {
            for (next, kind) in adjacency.get(current).into_iter().flatten() {
                if !seen.insert(*next) {
                    continue;
                }
                previous.insert(next, (current, *kind));
                if *next == to_id {
                    let mut path = Vec::new();
                    let mut step = to_id;
                    while step != from_id {
                        let Some((back, kind)) = previous.get(step).copied() else {
                            return Vec::new();
                        };
                        path.push(RelationshipStep {
                            to_person_id: step.to_string(),
                            kind,
                        });
                        step = back;
                    }
                    path.reverse();
                    return path;
                }
                queue.push_back(next);
            }
        }
        Vec::new()
    }
}

/// Computes a person's relationship to `root_id`.
///
/// Builds a [`RelationshipIndex`] for a single query; build one index and call
/// [`RelationshipIndex::kinship`] when computing many relationships.
pub fn relationship_to_root(tree: &FamilyTree, root_id: &str, person_id: &str) -> Option<Kinship> {
    RelationshipIndex::new(tree).kinship(root_id, person_id)
}

/// Calculates the relationship from `from_id` to `to_id`, including the
/// shortest connecting path and nearest shared ancestor.
pub fn relationship_between(
    tree: &FamilyTree,
    from_id: &str,
    to_id: &str,
) -> Option<RelationshipResult> {
    RelationshipIndex::new(tree).relationship(from_id, to_id)
}

fn shares_parent(parents: &HashMap<&str, HashSet<&str>>, left: &str, right: &str) -> bool {
    parents
        .get(left)
        .zip(parents.get(right))
        .is_some_and(|(left, right)| !left.is_disjoint(right))
}

fn ancestor_depths(parents: &HashMap<&str, HashSet<&str>>, start: &str) -> HashMap<String, usize> {
    let mut depths = HashMap::new();
    let mut queue = VecDeque::from([(start.to_string(), 0usize)]);
    while let Some((person, depth)) = queue.pop_front() {
        let next = depth + 1;
        let Some(parents) = parents.get(person.as_str()) else {
            continue;
        };
        for parent in parents {
            if depths.get(*parent).is_none_or(|known| *known > next) {
                depths.insert((*parent).to_string(), next);
                queue.push_back(((*parent).to_string(), next));
            }
        }
    }
    depths
}

fn cousin(
    root_ancestors: HashMap<String, usize>,
    person_ancestors: HashMap<String, usize>,
) -> Option<(usize, usize)> {
    root_ancestors
        .iter()
        .filter_map(|(ancestor, root_depth)| {
            let person_depth = person_ancestors.get(ancestor.as_str())?;
            Some((root_depth + person_depth, *root_depth, *person_depth))
        })
        .min()
        .map(|(_, root_depth, person_depth)| {
            let degree = root_depth.min(person_depth).saturating_sub(1).max(1);
            (degree, root_depth.abs_diff(person_depth))
        })
}

/// Owned translation text for call sites that need a `String`.
fn text(key: &'static str) -> String {
    tr(key).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{Family, Person};

    fn person(id: &str, gender: &str) -> Person {
        let mut person = Person::new(id, "Person", gender);
        person.id = id.to_string();
        person
    }

    fn family(id: &str, husband: Option<&str>, wife: Option<&str>) -> Family {
        Family {
            id: id.to_string(),
            husband_id: husband.map(str::to_string),
            wife_id: wife.map(str::to_string),
            created_at: String::new(),
        }
    }

    fn tree() -> FamilyTree {
        FamilyTree {
            people: [
                "root",
                "father",
                "mother",
                "grandfather",
                "grandmother",
                "sibling",
                "child",
                "grandchild",
                "aunt",
                "cousin",
                "unrelated",
            ]
            .into_iter()
            .map(|id| person(id, "U"))
            .collect(),
            families: vec![
                family("f1", Some("father"), Some("mother")),
                family("f2", Some("grandfather"), Some("grandmother")),
                family("f3", Some("root"), None),
                family("f4", Some("child"), None),
                family("f5", Some("aunt"), None),
            ],
            child_links: vec![
                ("f1".to_string(), "root".to_string()),
                ("f1".to_string(), "sibling".to_string()),
                ("f2".to_string(), "father".to_string()),
                ("f3".to_string(), "child".to_string()),
                ("f4".to_string(), "grandchild".to_string()),
                ("f5".to_string(), "aunt".to_string()),
                ("f2".to_string(), "aunt".to_string()),
                ("f5".to_string(), "cousin".to_string()),
            ],
        }
    }

    #[test]
    fn close_family_labels_are_derived() {
        let tree = tree();
        assert_eq!(
            relationship_to_root(&tree, "root", "root"),
            Some(Kinship::Root)
        );
        assert_eq!(
            relationship_to_root(&tree, "root", "father"),
            Some(Kinship::Ancestor {
                sex: Sex::Unknown,
                generations: 1
            })
        );
        assert_eq!(
            relationship_to_root(&tree, "root", "grandfather"),
            Some(Kinship::Ancestor {
                sex: Sex::Unknown,
                generations: 2
            })
        );
        assert_eq!(
            relationship_to_root(&tree, "root", "sibling"),
            Some(Kinship::Sibling(Sex::Unknown))
        );
        assert_eq!(
            relationship_to_root(&tree, "root", "child"),
            Some(Kinship::Descendant {
                sex: Sex::Unknown,
                generations: 1
            })
        );
        assert_eq!(
            relationship_to_root(&tree, "root", "aunt"),
            Some(Kinship::AuntUncle(Sex::Unknown))
        );
        assert_eq!(
            relationship_to_root(&tree, "root", "cousin"),
            Some(Kinship::Cousin {
                degree: 1,
                removed: 0
            })
        );
        assert_eq!(
            relationship_to_root(&tree, "root", "unrelated"),
            Some(Kinship::Unrelated)
        );
    }

    #[test]
    fn relationship_labels_are_localized() {
        assert_eq!(Kinship::Root.label(), "Root");
        assert_eq!(Kinship::Spouse(Sex::Female).label(), "Wife");
        assert_eq!(
            Kinship::Cousin {
                degree: 2,
                removed: 1
            }
            .label(),
            "Cousin (degree 2, removed 1)"
        );
    }

    #[test]
    fn calculator_reports_paths_and_common_ancestors() {
        let tree = tree();
        let result = relationship_between(&tree, "root", "cousin").expect("result");
        assert_eq!(
            result.kinship,
            Kinship::Cousin {
                degree: 1,
                removed: 0
            }
        );
        assert_eq!(result.common_ancestor.as_deref(), Some("grandfather"));
        assert!(result.path.iter().any(|step| step.kind == PathKind::Parent));

        let parent = relationship_between(&tree, "root", "father").expect("result");
        assert_eq!(
            parent.kinship,
            Kinship::Ancestor {
                sex: Sex::Unknown,
                generations: 1
            }
        );
        assert_eq!(parent.path.len(), 1);
        assert_eq!(parent.path[0].kind, PathKind::Parent);

        let swapped = relationship_between(&tree, "father", "root").expect("result");
        assert_eq!(
            swapped.kinship,
            Kinship::Descendant {
                sex: Sex::Unknown,
                generations: 1
            }
        );
        assert_eq!(swapped.path[0].kind, PathKind::Child);
    }

    #[test]
    fn relationship_index_matches_the_one_shot_helpers() {
        let tree = tree();
        let index = RelationshipIndex::new(&tree);
        for person in &tree.people {
            assert_eq!(
                index.kinship("root", &person.id),
                relationship_to_root(&tree, "root", &person.id),
                "kinship mismatch for {}",
                person.id
            );
        }
        for (from, to) in [
            ("root", "cousin"),
            ("father", "root"),
            ("root", "grandchild"),
        ] {
            assert_eq!(
                index.relationship(from, to),
                relationship_between(&tree, from, to),
                "relationship mismatch for {from} -> {to}"
            );
        }
        assert!(index.kinship("missing", "root").is_none());
        assert!(index.kinship("root", "missing").is_none());
    }

    #[test]
    fn missing_root_or_person_has_no_label() {
        assert!(relationship_to_root(&tree(), "missing", "root").is_none());
        assert!(relationship_to_root(&tree(), "root", "missing").is_none());
    }
}

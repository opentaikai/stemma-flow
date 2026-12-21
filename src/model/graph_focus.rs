//! Bounded focal neighborhoods for the interactive graph.
//!
//! This is a pure view filter over an already loaded [`FamilyTree`]. It never
//! changes storage or the canonical tree, and it keeps spouses together while
//! walking parent/child links out from a focal person.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};

use crate::db::FamilyTree;

/// Default number of generations shown around the focal person.
pub const DEFAULT_FOCAL_DEPTH: usize = 3;

/// Maximum depth offered by the compact focus-depth control.
pub const MAX_FOCAL_DEPTH: usize = 4;

/// The filtered tree plus the frontier controls needed to draw it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FocalGraph {
    pub tree: FamilyTree,
    /// Included boundary people with hidden relatives, and how many are hidden.
    pub hidden_relatives: HashMap<String, usize>,
    /// Included people whose branch is currently expanded.
    pub expanded: HashSet<String>,
}

impl FocalGraph {
    pub fn is_empty(&self) -> bool {
        self.tree.people.is_empty()
    }
}

/// Builds the neighborhood around `focal_id` up to `depth` generations.
///
/// Spouses are pulled in at the same distance as their partner. A person in
/// `expanded` lets the walk continue one generation past the base depth, so
/// repeated expansion can reveal additional branches without changing the
/// global depth.
pub fn focal_graph(
    tree: &FamilyTree,
    focal_id: &str,
    depth: usize,
    expanded: &BTreeSet<String>,
) -> FocalGraph {
    let people: HashSet<&str> = tree
        .people
        .iter()
        .map(|person| person.id.as_str())
        .collect();
    if !people.contains(focal_id) {
        return FocalGraph::default();
    }

    let mut neighbours: HashMap<&str, Vec<&str>> = HashMap::new();
    for family in &tree.families {
        let spouses: Vec<&str> = [family.husband_id.as_deref(), family.wife_id.as_deref()]
            .into_iter()
            .flatten()
            .filter(|id| people.contains(id))
            .collect();
        if spouses.len() == 2 {
            let (left, right) = (spouses[0], spouses[1]);
            neighbours.entry(left).or_default().push(right);
            neighbours.entry(right).or_default().push(left);
        }
        for (_, child_id) in tree
            .child_links
            .iter()
            .filter(|(family_id, _)| family_id == &family.id)
        {
            let child = child_id.as_str();
            if !people.contains(child) {
                continue;
            }
            for parent in &spouses {
                if *parent != child {
                    neighbours.entry(*parent).or_default().push(child);
                    neighbours.entry(child).or_default().push(*parent);
                }
            }
        }
    }

    let mut distance: HashMap<&str, usize> = HashMap::from([(focal_id, 0usize)]);
    let mut queue = VecDeque::from([focal_id]);
    while let Some(current) = queue.pop_front() {
        let current_distance = distance.get(current).copied().unwrap_or(0);
        let can_expand = current_distance < depth || expanded.contains(current);
        let Some(adjacent) = neighbours.get(current) else {
            continue;
        };
        for &next in adjacent {
            let cost = if is_spouse(tree, current, next) { 0 } else { 1 };
            if cost > 0 && !can_expand {
                continue;
            }
            let next_distance = current_distance + cost;
            if distance
                .get(next)
                .is_none_or(|known| next_distance < *known)
            {
                distance.insert(next, next_distance);
                queue.push_back(next);
            }
        }
    }

    let included: HashSet<&str> = distance.keys().copied().collect();
    let mut hidden_relatives: HashMap<String, usize> = HashMap::new();
    for &person_id in &included {
        let hidden = neighbours
            .get(person_id)
            .into_iter()
            .flatten()
            .filter(|neighbour| !included.contains(*neighbour))
            .count();
        if hidden > 0 {
            hidden_relatives.insert(person_id.to_string(), hidden);
        }
    }

    let families: HashSet<&str> = tree
        .families
        .iter()
        .filter(|family| {
            [family.husband_id.as_deref(), family.wife_id.as_deref()]
                .into_iter()
                .flatten()
                .any(|id| included.contains(id))
        })
        .map(|family| family.id.as_str())
        .collect();

    let tree = FamilyTree {
        people: tree
            .people
            .iter()
            .filter(|person| included.contains(person.id.as_str()))
            .cloned()
            .collect(),
        families: tree
            .families
            .iter()
            .filter(|family| families.contains(family.id.as_str()))
            .cloned()
            .collect(),
        child_links: tree
            .child_links
            .iter()
            .filter(|(family_id, child_id)| {
                families.contains(family_id.as_str()) && included.contains(child_id.as_str())
            })
            .cloned()
            .collect(),
    };

    FocalGraph {
        tree,
        hidden_relatives,
        expanded: expanded
            .iter()
            .filter(|person_id| included.contains(person_id.as_str()))
            .cloned()
            .collect(),
    }
}

fn is_spouse(tree: &FamilyTree, left: &str, right: &str) -> bool {
    tree.families.iter().any(|family| {
        let couple = [family.husband_id.as_deref(), family.wife_id.as_deref()];
        (couple[0] == Some(left) && couple[1] == Some(right))
            || (couple[0] == Some(right) && couple[1] == Some(left))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{Family, Person};

    fn person(id: &str) -> Person {
        let mut person = Person::new(id, "Person", "U");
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
                "spouse",
                "child",
                "child_spouse",
                "grandchild",
                "great_grandchild",
                "other",
            ]
            .into_iter()
            .map(person)
            .collect(),
            families: vec![
                family("f1", Some("root"), Some("spouse")),
                family("f2", Some("child"), Some("child_spouse")),
                family("f3", Some("grandchild"), None),
                family("f4", Some("other"), None),
            ],
            child_links: vec![
                ("f1".to_string(), "child".to_string()),
                ("f2".to_string(), "grandchild".to_string()),
                ("f3".to_string(), "great_grandchild".to_string()),
            ],
        }
    }

    fn ids(graph: &FocalGraph) -> HashSet<&str> {
        graph
            .tree
            .people
            .iter()
            .map(|person| person.id.as_str())
            .collect()
    }

    #[test]
    fn default_depth_keeps_spouses_and_stops_at_the_frontier() {
        let graph = focal_graph(&tree(), "root", 2, &BTreeSet::new());
        let ids = ids(&graph);
        for expected in ["root", "spouse", "child", "child_spouse", "grandchild"] {
            assert!(ids.contains(expected), "missing {expected}");
        }
        assert!(!ids.contains("great_grandchild"));
        assert!(!ids.contains("other"));
        assert!(graph.hidden_relatives.contains_key("grandchild"));
    }

    #[test]
    fn expanded_frontier_reveals_one_more_generation() {
        let mut expanded = BTreeSet::new();
        expanded.insert("grandchild".to_string());
        let graph = focal_graph(&tree(), "root", 2, &expanded);
        assert!(ids(&graph).contains("great_grandchild"));
        assert!(graph.expanded.contains("grandchild"));
    }

    #[test]
    fn missing_focal_or_zero_depth_is_empty_or_focal_only() {
        assert!(focal_graph(&tree(), "missing", 2, &BTreeSet::new()).is_empty());
        let graph = focal_graph(&tree(), "root", 0, &BTreeSet::new());
        assert_eq!(ids(&graph), HashSet::from(["root", "spouse"]));
    }

    #[test]
    fn cycles_do_not_loop_or_duplicate_people() {
        let mut tree = tree();
        tree.child_links
            .push(("f3".to_string(), "root".to_string()));
        let graph = focal_graph(&tree, "root", 4, &BTreeSet::new());
        assert_eq!(
            graph.tree.people.len(),
            ids(&graph).len(),
            "people stay unique"
        );
    }
}

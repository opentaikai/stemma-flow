//! Deriving a person's relatives and their display labels.

use std::collections::HashMap;

use crate::db::{FamilyTree, MarriageInfo, Pedigree, Person};

/// One relative listed in the inspector; `id` drives click-to-focus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relative {
    pub id: String,
    pub label: String,
    /// Marriage date and place, set on spouse rows when known.
    pub marriage: Option<MarriageInfo>,
    /// Family and relationship type, set on child rows.
    pub family_id: Option<String>,
    pub pedigree: Option<Pedigree>,
}

/// One family record the person belongs to, with a display label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FamilyLink {
    pub id: String,
    pub label: String,
}

/// The selected person's existing family ties, ready to render.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Connections {
    pub parents: Vec<Relative>,
    pub siblings: Vec<Relative>,
    pub spouses: Vec<Relative>,
    pub children: Vec<Relative>,
    pub families: Vec<FamilyLink>,
}

/// Lists parents, siblings, spouses and children straight off the loaded
/// tree, sorted by display label. Siblings cover every family that
/// contains one of the parents, so remarriage half-siblings appear too.
/// `marriages` supplies the details shown next to spouse names.
pub fn connections(
    tree: &FamilyTree,
    person_id: &str,
    marriages: &HashMap<String, MarriageInfo>,
    child_pedigrees: &HashMap<(String, String), Pedigree>,
    surname_first: bool,
) -> Connections {
    let mut parent_ids: Vec<String> = Vec::new();
    for (family_id, child_id) in &tree.child_links {
        if child_id != person_id {
            continue;
        }
        let Some(family) = tree.families.iter().find(|family| &family.id == family_id) else {
            continue;
        };
        for slot in [&family.husband_id, &family.wife_id] {
            if let Some(parent_id) = slot
                && parent_id != person_id
                && !parent_ids.contains(parent_id)
            {
                parent_ids.push(parent_id.clone());
            }
        }
    }

    let mut sibling_ids: Vec<String> = Vec::new();
    for parent_id in &parent_ids {
        let their_families = tree.families.iter().filter(|family| {
            family.husband_id.as_ref() == Some(parent_id)
                || family.wife_id.as_ref() == Some(parent_id)
        });
        for family in their_families {
            for (family_id, child_id) in &tree.child_links {
                if family_id == &family.id
                    && child_id != person_id
                    && !sibling_ids.contains(child_id)
                {
                    sibling_ids.push(child_id.clone());
                }
            }
        }
    }

    let mut spouse_ids: Vec<(String, Option<MarriageInfo>, String)> = Vec::new();
    let mut child_links: Vec<(String, String)> = Vec::new();
    for family in &tree.families {
        let is_spouse = family.husband_id.as_deref() == Some(person_id)
            || family.wife_id.as_deref() == Some(person_id);
        if !is_spouse {
            continue;
        }
        let other = if family.husband_id.as_deref() == Some(person_id) {
            family.wife_id.as_deref()
        } else {
            family.husband_id.as_deref()
        };
        if let Some(spouse_id) = other
            && spouse_id != person_id
            && !spouse_ids.iter().any(|(id, _, _)| id == spouse_id)
        {
            spouse_ids.push((
                spouse_id.to_string(),
                marriages.get(&family.id).cloned(),
                family.id.clone(),
            ));
        }
        for (family_id, child_id) in &tree.child_links {
            if family_id == &family.id && child_id != person_id {
                let link = (family_id.clone(), child_id.clone());
                if !child_links.contains(&link) {
                    child_links.push(link);
                }
            }
        }
    }

    let mut families = Vec::new();
    for family in &tree.families {
        let is_spouse = family.husband_id.as_deref() == Some(person_id)
            || family.wife_id.as_deref() == Some(person_id);
        let is_child = tree
            .child_links
            .iter()
            .any(|(family_id, child_id)| family_id == &family.id && child_id == person_id);
        if !is_spouse && !is_child {
            continue;
        }
        let label = if is_spouse {
            let other = if family.husband_id.as_deref() == Some(person_id) {
                family.wife_id.as_deref()
            } else {
                family.husband_id.as_deref()
            };
            match other.and_then(|id| tree.people.iter().find(|person| person.id == id)) {
                Some(person) => format!("Family with {}", person_label(person, surname_first)),
                None => "Family".to_string(),
            }
        } else {
            let parents = [family.husband_id.as_deref(), family.wife_id.as_deref()]
                .into_iter()
                .flatten()
                .filter_map(|id| tree.people.iter().find(|person| person.id == id))
                .map(|person| person_label(person, surname_first))
                .collect::<Vec<_>>();
            if parents.is_empty() {
                "Family of origin".to_string()
            } else {
                format!("Child of {}", parents.join(" & "))
            }
        };
        families.push(FamilyLink {
            id: family.id.clone(),
            label,
        });
    }

    Connections {
        parents: by_label(relatives(tree, parent_ids, surname_first)),
        siblings: by_label(relatives(tree, sibling_ids, surname_first)),
        spouses: by_label(
            spouse_ids
                .into_iter()
                .filter_map(|(id, marriage, family_id)| {
                    relative(tree, &id, marriage, surname_first).map(|mut relative| {
                        relative.family_id = Some(family_id);
                        relative
                    })
                })
                .collect(),
        ),
        children: by_label(child_relatives(
            tree,
            child_links,
            child_pedigrees,
            surname_first,
        )),
        families,
    }
}

/// Builds a labelled relative, skipping ids with no stored person.
fn relative(
    tree: &FamilyTree,
    id: &str,
    marriage: Option<MarriageInfo>,
    surname_first: bool,
) -> Option<Relative> {
    let person = tree.people.iter().find(|person| person.id == id)?;
    Some(Relative {
        id: person.id.clone(),
        label: person_label(person, surname_first),
        marriage,
        family_id: None,
        pedigree: None,
    })
}

fn child_relatives(
    tree: &FamilyTree,
    links: Vec<(String, String)>,
    pedigrees: &HashMap<(String, String), Pedigree>,
    surname_first: bool,
) -> Vec<Relative> {
    links
        .into_iter()
        .filter_map(|(family_id, child_id)| {
            let person = tree.people.iter().find(|person| person.id == child_id)?;
            let pedigree = pedigrees
                .get(&(family_id.clone(), child_id))
                .copied()
                .unwrap_or_default();
            Some(Relative {
                id: person.id.clone(),
                label: person_label(person, surname_first),
                marriage: None,
                family_id: Some(family_id),
                pedigree: Some(pedigree),
            })
        })
        .collect()
}

fn relatives(tree: &FamilyTree, ids: Vec<String>, surname_first: bool) -> Vec<Relative> {
    ids.iter()
        .filter_map(|id| relative(tree, id, None, surname_first))
        .collect()
}

fn by_label(mut relatives: Vec<Relative>) -> Vec<Relative> {
    relatives.sort_by(|left, right| {
        left.label
            .to_lowercase()
            .cmp(&right.label.to_lowercase())
            .then_with(|| left.id.cmp(&right.id))
    });
    relatives
}

/// Reverses marriage place names for read-only inspector displays.
pub fn reverse_marriage_places(connections: &mut Connections) {
    for relative in connections
        .parents
        .iter_mut()
        .chain(connections.siblings.iter_mut())
        .chain(connections.spouses.iter_mut())
        .chain(connections.children.iter_mut())
    {
        if let Some(marriage) = &mut relative.marriage
            && let Some(place) = marriage.place.as_deref()
        {
            marriage.place = Some(crate::db::places::reverse_name(place));
        }
    }
}

/// Display label for a stored person; blank names fall back gracefully.
pub fn person_label(person: &Person, surname_first: bool) -> String {
    let combined = crate::model::name::format_name(
        &person.name_prefix,
        &person.given_name,
        &person.middle_name,
        &person.surname,
        &person.name_suffix,
        surname_first,
    );
    if combined.is_empty() {
        "(unnamed)".to_string()
    } else {
        combined
    }
}

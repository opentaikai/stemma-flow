//! Canvas scene geometry: person boxes, family unions and bounds.

use egui::{Pos2, Rect};

use crate::db::Person;

/// Branch disclosure control drawn on a node card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchToggle {
    /// Reveal the hidden relatives adjacent to this node.
    Expand(usize),
    /// Collapse this node's expanded branch.
    Collapse,
}

/// A person node positioned in canvas space.
#[derive(Debug, Clone, PartialEq)]
pub struct NodeGeom {
    pub person_id: String,
    pub display_name: String,
    pub lifespan: Option<String>,
    pub branch_toggle: Option<BranchToggle>,
    pub bounds: Rect,
}

/// One family's union point and the anchors leading to each child.
#[derive(Debug, Clone, PartialEq)]
pub struct UnionGeom {
    pub family_id: String,
    /// Placed parent IDs for this union.
    pub parents: Vec<String>,
    /// Horizontal bar between the spouses, when both are placed.
    pub spouse_line: Option<[Pos2; 2]>,
    /// Where the drop line to the children starts.
    pub union: Pos2,
    /// Row of the branch line inside the generation gap.
    pub trunk_y: f32,
    /// Overlap-based lane assigned inside the generation gap.
    pub trunk_lane: u32,
    /// Top of the parent generation row, used to identify multi-rank edges.
    pub parent_rank_y: f32,
    /// `(child_id, top-centre anchor of the child node)`, rowid order.
    pub children: Vec<(String, Pos2)>,
}

/// Pre-computed scene consumed by the paint loop.
#[derive(Debug, Clone, PartialEq)]
pub struct TreeScene {
    pub nodes: Vec<NodeGeom>,
    pub unions: Vec<UnionGeom>,
    /// Canvas-space bounding box of every node, for initial framing.
    pub bounds: Rect,
}

/// Shortens `name` to at most `max_chars` characters with an ellipsis.
pub fn truncate_name(name: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    if name.chars().count() <= max_chars {
        return name.to_string();
    }
    let prefix: String = name.chars().take(max_chars - 1).collect();
    let mut out = prefix.trim_end().to_string();
    out.push('…');
    out
}

pub(super) fn person_display_name(person: &Person, surname_first: bool) -> String {
    crate::model::name::format_name(
        &person.name_prefix,
        &person.given_name,
        &person.middle_name,
        &person.surname,
        &person.name_suffix,
        surname_first,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn person_display_name_keeps_the_full_formatted_name() {
        let mut person = Person::new("Anna Maria", "von Rosenfelt", "F");
        person.id = "i1".to_string();
        assert_eq!(
            person_display_name(&person, false),
            "Anna Maria von Rosenfelt"
        );
        let mut with_middle = Person::new("Ana", "Lee", "F");
        with_middle.id = "i2".to_string();
        with_middle.middle_name = "Mar".to_string();
        assert_eq!(person_display_name(&with_middle, false), "Ana Mar Lee");
    }
}

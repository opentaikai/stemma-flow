//! Canvas scene geometry: person boxes, family unions and bounds.

use emath::{Pos2, Rect};

use crate::db::Person;

use super::NAME_MAX_CHARS;

/// A person node positioned in canvas space.
#[derive(Debug, Clone, PartialEq)]
pub struct NodeGeom {
    pub person_id: String,
    pub display_name: String,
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

/// Shortens an owned `name` in place, avoiding the copy [`truncate_name`]
/// makes. `format_name` already trims every piece, so no trim is needed.
fn truncate_owned(mut name: String, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    if name.chars().count() <= max_chars {
        return name;
    }
    let cutoff = name
        .char_indices()
        .nth(max_chars - 1)
        .map(|(index, _)| index)
        .unwrap_or(name.len());
    name.truncate(cutoff);
    let trimmed = name.trim_end().len();
    name.truncate(trimmed);
    name.push('…');
    name
}

pub(super) fn person_display_name(person: &Person, surname_first: bool) -> String {
    let full = crate::model::name::format_name(
        &person.name_prefix,
        &person.given_name,
        &person.middle_name,
        &person.surname,
        &person.name_suffix,
        surname_first,
    );
    truncate_owned(full, NAME_MAX_CHARS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_owned_matches_borrowed_truncation() {
        for name in [
            "",
            "Elsa",
            "Anna Maria von Rosenfelt",
            "  padded  ",
            "Åsa Öberg",
        ] {
            for max_chars in [0, 1, 2, 3, 9, 16, 100] {
                assert_eq!(
                    truncate_owned(name.to_string(), max_chars),
                    truncate_name(name, max_chars),
                    "{name:?} at {max_chars}"
                );
            }
        }
    }
}

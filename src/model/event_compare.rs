//! Side-by-side event comparison for two people.

use std::collections::BTreeMap;

use crate::db::events::PersonEventRow;
use crate::model::timeline::date_sort_key;

/// How one event relates to the other person's events.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventMatch {
    /// The exact same event record is linked to both people.
    Shared,
    /// A separate event records the same type, date and place.
    SameDetails,
    None,
}

/// One event with its comparison marker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComparedEvent {
    pub event: PersonEventRow,
    pub match_kind: EventMatch,
}

/// All events of one fact type for both people.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventGroup {
    pub event_type: String,
    pub label: String,
    pub left: Vec<ComparedEvent>,
    pub right: Vec<ComparedEvent>,
}

/// The grouped comparison and its summary counts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventComparison {
    pub groups: Vec<EventGroup>,
    pub left_count: usize,
    pub right_count: usize,
    pub shared_events: usize,
    pub matching_events: usize,
}

/// Groups two event lists by fact type and marks shared and matching rows.
pub fn compare(left: &[PersonEventRow], right: &[PersonEventRow]) -> EventComparison {
    let mut groups: BTreeMap<String, EventGroup> = BTreeMap::new();
    for row in left.iter().chain(right.iter()) {
        let group = groups
            .entry(row.event_type.clone())
            .or_insert_with(|| EventGroup {
                event_type: row.event_type.clone(),
                label: row.label.clone(),
                left: Vec::new(),
                right: Vec::new(),
            });
        if group.label.trim().is_empty() {
            group.label = row.label.clone();
        }
    }

    let mut shared_events = 0;
    let mut matching_events = 0;
    for (event_type, group) in &mut groups {
        let left_rows = matching_rows(left, event_type);
        let right_rows = matching_rows(right, event_type);

        for row in &left_rows {
            if right_rows
                .iter()
                .any(|other| other.event_id == row.event_id)
            {
                shared_events += 1;
            }
        }

        for row in &left_rows {
            let shared = right_rows
                .iter()
                .any(|other| other.event_id == row.event_id);
            let same = !shared && right_rows.iter().any(|other| same_details(row, other));
            if same {
                matching_events += 1;
            }
            group.left.push(ComparedEvent {
                event: (*row).clone(),
                match_kind: if shared {
                    EventMatch::Shared
                } else if same {
                    EventMatch::SameDetails
                } else {
                    EventMatch::None
                },
            });
        }
        for row in &right_rows {
            let shared = left_rows.iter().any(|other| other.event_id == row.event_id);
            let same = !shared && left_rows.iter().any(|other| same_details(row, other));
            group.right.push(ComparedEvent {
                event: (*row).clone(),
                match_kind: if shared {
                    EventMatch::Shared
                } else if same {
                    EventMatch::SameDetails
                } else {
                    EventMatch::None
                },
            });
        }

        sort_events(&mut group.left);
        sort_events(&mut group.right);
    }

    let mut groups: Vec<EventGroup> = groups.into_values().collect();
    groups.sort_by(|left, right| {
        group_date_key(left)
            .cmp(&group_date_key(right))
            .then_with(|| left.label.to_lowercase().cmp(&right.label.to_lowercase()))
            .then_with(|| left.event_type.cmp(&right.event_type))
    });

    EventComparison {
        groups,
        left_count: left.len(),
        right_count: right.len(),
        shared_events,
        matching_events,
    }
}

fn matching_rows<'a>(rows: &'a [PersonEventRow], event_type: &str) -> Vec<&'a PersonEventRow> {
    rows.iter()
        .filter(|row| row.event_type == event_type)
        .collect()
}

fn same_details(left: &PersonEventRow, right: &PersonEventRow) -> bool {
    let left_date = normalized_date(left.date.as_deref());
    let right_date = normalized_date(right.date.as_deref());
    let left_place = normalized_place(left.place.as_deref());
    let right_place = normalized_place(right.place.as_deref());
    if left_date.is_none() && left_place.is_none() {
        return false;
    }
    left_date == right_date && left_place == right_place
}

fn normalized_date(value: Option<&str>) -> Option<String> {
    let text = value?.trim();
    if text.is_empty() {
        return None;
    }
    Some(crate::model::date::canonicalize(text).unwrap_or_else(|_| text.to_lowercase()))
}

fn normalized_place(value: Option<&str>) -> Option<String> {
    let text = value?.trim();
    if text.is_empty() {
        return None;
    }
    Some(text.to_lowercase())
}

fn sort_events(events: &mut [ComparedEvent]) {
    events.sort_by(|left, right| {
        date_order(&left.event)
            .cmp(&date_order(&right.event))
            .then_with(|| left.event.place.cmp(&right.event.place))
            .then_with(|| left.event.value.cmp(&right.event.value))
            .then_with(|| left.event.event_id.cmp(&right.event.event_id))
    });
}

/// Dated events sort first; undated events sort last.
fn date_order(event: &PersonEventRow) -> (bool, i32, u32, u32) {
    match date_sort_key(event.date.as_deref().unwrap_or_default()) {
        Some((year, month, day)) => (false, year, month, day),
        None => (true, 0, 0, 0),
    }
}

fn group_date_key(group: &EventGroup) -> (bool, i32, u32, u32) {
    group
        .left
        .iter()
        .chain(group.right.iter())
        .map(|event| date_order(&event.event))
        .min()
        .unwrap_or((true, 0, 0, 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn event(
        id: &str,
        event_type: &str,
        date: Option<&str>,
        place: Option<&str>,
    ) -> PersonEventRow {
        PersonEventRow {
            event_id: id.to_string(),
            event_type: event_type.to_string(),
            label: event_type.to_string(),
            date: date.map(str::to_string),
            place: place.map(str::to_string),
            value: None,
            role: None,
            private: false,
        }
    }

    #[test]
    fn groups_and_sorts_by_earliest_event() {
        let left = [
            event("c1", "CENSUS", Some("1860"), Some("Uppsala")),
            event("b1", "BIRTH", Some("1850"), Some("Uppsala")),
        ];
        let right = [
            event("d1", "DEATH", Some("1900"), Some("Stockholm")),
            event("b2", "BIRTH", Some("1850"), Some("Uppsala")),
        ];
        let comparison = compare(&left, &right);
        assert_eq!(comparison.left_count, 2);
        assert_eq!(comparison.right_count, 2);
        assert_eq!(
            comparison
                .groups
                .iter()
                .map(|group| group.event_type.as_str())
                .collect::<Vec<_>>(),
            ["BIRTH", "CENSUS", "DEATH"]
        );
        assert_eq!(comparison.matching_events, 1);
        let birth = comparison
            .groups
            .iter()
            .find(|group| group.event_type == "BIRTH")
            .expect("birth group");
        assert_eq!(birth.left[0].match_kind, EventMatch::SameDetails);
        assert_eq!(birth.right[0].match_kind, EventMatch::SameDetails);
    }

    #[test]
    fn shared_events_are_marked_before_detail_matches() {
        let left = [event("e1", "MARRIAGE", Some("1850"), Some("Uppsala"))];
        let right = [event("e1", "MARRIAGE", Some("1850"), Some("Uppsala"))];
        let comparison = compare(&left, &right);
        assert_eq!(comparison.shared_events, 1);
        assert_eq!(comparison.matching_events, 0);
        assert_eq!(comparison.groups[0].left[0].match_kind, EventMatch::Shared);
        assert_eq!(comparison.groups[0].right[0].match_kind, EventMatch::Shared);
    }

    #[test]
    fn empty_dates_and_places_do_not_match() {
        let left = [event("c1", "CENSUS", None, None)];
        let right = [event("c2", "CENSUS", None, None)];
        let comparison = compare(&left, &right);
        assert_eq!(comparison.matching_events, 0);
        assert_eq!(comparison.groups[0].left[0].match_kind, EventMatch::None);
        assert_eq!(comparison.groups[0].right[0].match_kind, EventMatch::None);
    }

    #[test]
    fn undated_events_sort_last_and_one_sided_groups_are_kept() {
        let left = [
            event("u1", "CENSUS", None, None),
            event("b1", "BIRTH", Some("1850"), None),
        ];
        let comparison = compare(&left, &[]);
        assert_eq!(comparison.groups.len(), 2);
        assert_eq!(comparison.groups[0].event_type, "BIRTH");
        assert_eq!(comparison.groups[1].event_type, "CENSUS");
        assert_eq!(comparison.groups[1].right.len(), 0);
    }
}

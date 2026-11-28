//! Multi-criteria person search over loaded tree data.

use serde::{Deserialize, Serialize};

use crate::i18n::tr;
use crate::model::date;

/// Gender restriction for a person search.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum GenderFilter {
    #[default]
    Any,
    Male,
    Female,
    Unknown,
}

impl GenderFilter {
    pub fn accepts(self, gender: &str) -> bool {
        match self {
            Self::Any => true,
            Self::Male => gender == "M",
            Self::Female => gender == "F",
            Self::Unknown => gender == "U",
        }
    }
}

/// Inclusive optional year range.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct YearRange {
    pub from: Option<i32>,
    pub to: Option<i32>,
}

impl YearRange {
    pub fn is_empty(self) -> bool {
        self.from.is_none() && self.to.is_none()
    }

    pub fn accepts(self, year: Option<i32>) -> bool {
        if self.is_empty() {
            return true;
        }
        let Some(year) = year else {
            return false;
        };
        self.from.is_none_or(|from| year >= from) && self.to.is_none_or(|to| year <= to)
    }

    pub fn sanitize(&mut self) {
        if let (Some(from), Some(to)) = (self.from, self.to)
            && from > to
        {
            self.from = Some(to);
            self.to = Some(from);
        }
    }
}

/// Criteria entered in the Advanced Search dialog.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PersonSearchCriteria {
    pub name: String,
    pub gender: GenderFilter,
    pub birth: YearRange,
    pub death: YearRange,
    pub place: String,
    pub fact_type: String,
    pub fact_text: String,
    pub notes: String,
}

impl PersonSearchCriteria {
    pub fn is_empty(&self) -> bool {
        self.name.trim().is_empty()
            && self.gender == GenderFilter::Any
            && self.birth.is_empty()
            && self.death.is_empty()
            && self.place.trim().is_empty()
            && self.fact_type.trim().is_empty()
            && self.fact_text.trim().is_empty()
            && self.notes.trim().is_empty()
    }

    pub fn sanitize(&mut self) {
        for value in [
            &mut self.name,
            &mut self.place,
            &mut self.fact_type,
            &mut self.fact_text,
            &mut self.notes,
        ] {
            *value = value.trim().to_string();
        }
        self.birth.sanitize();
        self.death.sanitize();
    }
}

/// A named, reusable set of person search criteria.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedPersonSearch {
    pub name: String,
    pub criteria: PersonSearchCriteria,
}

impl SavedPersonSearch {
    pub fn new(name: impl Into<String>, mut criteria: PersonSearchCriteria) -> Self {
        criteria.sanitize();
        Self {
            name: name.into().trim().to_string(),
            criteria,
        }
    }

    /// Adds a rule or replaces the existing rule with the same name.
    pub fn upsert(list: &mut Vec<Self>, saved: Self) {
        if saved.name.is_empty() || saved.criteria.is_empty() {
            return;
        }
        if let Some(existing) = list
            .iter_mut()
            .find(|item| same_name(&item.name, &saved.name))
        {
            *existing = saved;
        } else {
            list.push(saved);
        }
    }

    /// Removes the named rule, returning whether one was removed.
    pub fn remove(list: &mut Vec<Self>, name: &str) -> bool {
        let before = list.len();
        list.retain(|item| !same_name(&item.name, name));
        list.len() != before
    }
}

fn same_name(left: &str, right: &str) -> bool {
    left.trim().to_lowercase() == right.trim().to_lowercase()
}

/// Searchable text and years for one person, borrowed from the row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PersonSearchDocument<'a> {
    /// Primary name pieces followed by alternate names.
    pub names: &'a str,
    pub gender: &'a str,
    pub birth_year: Option<i32>,
    pub death_year: Option<i32>,
    pub places: &'a str,
    pub fact_types: &'a str,
    pub fact_text: &'a str,
    pub notes: &'a str,
}

impl PersonSearchDocument<'_> {
    pub fn matches(&self, criteria: &PersonSearchCriteria) -> bool {
        if !criteria.name.trim().is_empty() && !contains_ci(self.names, &criteria.name) {
            return false;
        }
        if !criteria.gender.accepts(self.gender) {
            return false;
        }
        if !criteria.birth.accepts(self.birth_year) {
            return false;
        }
        if !criteria.death.accepts(self.death_year) {
            return false;
        }
        if !criteria.place.trim().is_empty() && !contains_ci(self.places, &criteria.place) {
            return false;
        }
        if !criteria.fact_type.trim().is_empty()
            && !contains_ci(self.fact_types, &criteria.fact_type)
        {
            return false;
        }
        if !criteria.fact_text.trim().is_empty()
            && !contains_ci(self.fact_text, &criteria.fact_text)
        {
            return false;
        }
        if !criteria.notes.trim().is_empty() && !contains_ci(self.notes, &criteria.notes) {
            return false;
        }
        true
    }
}

/// Best-effort year extraction from a canonical or year-only GEDCOM date.
pub fn year_of(value: Option<&str>) -> Option<i32> {
    let value = value?;
    if let Some(parts) = date::exact_parts(value) {
        return Some(parts.year);
    }
    value
        .split(|character: char| !character.is_ascii_digit())
        .filter(|part| part.len() == 4)
        .find_map(|part| part.parse().ok())
}

fn contains_ci(haystack: &str, needle: &str) -> bool {
    let needle = needle.trim();
    if needle.is_empty() {
        return true;
    }
    if haystack.is_ascii() && needle.is_ascii() {
        haystack
            .as_bytes()
            .windows(needle.len())
            .any(|window| window.eq_ignore_ascii_case(needle.as_bytes()))
    } else {
        haystack.to_lowercase().contains(&needle.to_lowercase())
    }
}

/// Human-readable non-empty criteria, one line per active restriction.
pub fn describe_criteria(criteria: &PersonSearchCriteria) -> Vec<String> {
    let mut lines = Vec::new();
    if !criteria.name.trim().is_empty() {
        lines.push(format!("{}: {}", tr("people.search_name"), criteria.name));
    }
    if criteria.gender != GenderFilter::Any {
        lines.push(format!(
            "{}: {}",
            tr("people.search_gender"),
            gender_label(criteria.gender)
        ));
    }
    push_range(
        &mut lines,
        tr("people.search_birth"),
        criteria.birth.from,
        criteria.birth.to,
    );
    push_range(
        &mut lines,
        tr("people.search_death"),
        criteria.death.from,
        criteria.death.to,
    );
    if !criteria.place.trim().is_empty() {
        lines.push(format!("{}: {}", tr("people.search_place"), criteria.place));
    }
    if !criteria.fact_type.trim().is_empty() {
        lines.push(format!(
            "{}: {}",
            tr("people.search_fact_type"),
            criteria.fact_type
        ));
    }
    if !criteria.fact_text.trim().is_empty() {
        lines.push(format!(
            "{}: {}",
            tr("people.search_fact_text"),
            criteria.fact_text
        ));
    }
    if !criteria.notes.trim().is_empty() {
        lines.push(format!("{}: {}", tr("people.search_notes"), criteria.notes));
    }
    lines
}

fn push_range(lines: &mut Vec<String>, label: &str, from: Option<i32>, to: Option<i32>) {
    if from.is_none() && to.is_none() {
        return;
    }
    let from = from
        .map(|year| year.to_string())
        .unwrap_or_else(|| "\u{2026}".to_string());
    let to = to
        .map(|year| year.to_string())
        .unwrap_or_else(|| "\u{2026}".to_string());
    lines.push(format!("{label}: {from}\u{2013}{to}"));
}

fn gender_label(gender: GenderFilter) -> &'static str {
    match gender {
        GenderFilter::Any => tr("people.search_gender_any"),
        GenderFilter::Male => tr("people.search_gender_male"),
        GenderFilter::Female => tr("people.search_gender_female"),
        GenderFilter::Unknown => tr("people.search_gender_unknown"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn document() -> PersonSearchDocument<'static> {
        PersonSearchDocument {
            names: "Ada Lynn King Augusta King",
            gender: "F",
            birth_year: Some(1815),
            death_year: Some(1852),
            places: "London, England",
            fact_types: "OCCUPATION BIRTH",
            fact_text: "Teacher at Cambridge",
            notes: "First line\nSecond line about the parish register",
        }
    }

    #[test]
    fn empty_criteria_match_everything() {
        let criteria = PersonSearchCriteria::default();
        assert!(criteria.is_empty());
        assert!(document().matches(&criteria));
    }

    #[test]
    fn names_and_alternate_names_match_case_insensitively() {
        let mut criteria = PersonSearchCriteria {
            name: "aDa".to_string(),
            ..PersonSearchCriteria::default()
        };
        assert!(document().matches(&criteria));
        criteria.name = "augusta".to_string();
        assert!(document().matches(&criteria));
        criteria.name = "missing".to_string();
        assert!(!document().matches(&criteria));
    }

    #[test]
    fn gender_and_year_ranges_are_inclusive() {
        let mut criteria = PersonSearchCriteria {
            gender: GenderFilter::Female,
            ..PersonSearchCriteria::default()
        };
        assert!(document().matches(&criteria));
        criteria.gender = GenderFilter::Male;
        assert!(!document().matches(&criteria));

        criteria.gender = GenderFilter::Any;
        criteria.birth = YearRange {
            from: Some(1815),
            to: Some(1815),
        };
        assert!(document().matches(&criteria));
        criteria.birth.from = Some(1816);
        assert!(!document().matches(&criteria));

        let mut no_date = document();
        no_date.birth_year = None;
        criteria.birth = YearRange {
            from: Some(1800),
            to: Some(1900),
        };
        assert!(!no_date.matches(&criteria));
    }

    #[test]
    fn place_fact_and_note_criteria_match() {
        let mut criteria = PersonSearchCriteria {
            place: "england".to_string(),
            ..PersonSearchCriteria::default()
        };
        assert!(document().matches(&criteria));
        criteria.place.clear();
        criteria.fact_type = "occupation".to_string();
        assert!(document().matches(&criteria));
        criteria.fact_type.clear();
        criteria.fact_text = "cambridge".to_string();
        assert!(document().matches(&criteria));
        criteria.fact_text.clear();
        criteria.notes = "parish".to_string();
        assert!(document().matches(&criteria));
    }

    #[test]
    fn combined_criteria_use_and_semantics() {
        let mut criteria = PersonSearchCriteria {
            name: "ada".to_string(),
            birth: YearRange {
                from: Some(1800),
                to: Some(1820),
            },
            ..PersonSearchCriteria::default()
        };
        assert!(document().matches(&criteria));
        criteria.place = "paris".to_string();
        assert!(!document().matches(&criteria));
    }

    #[test]
    fn criteria_sanitize_trims_text_and_orders_ranges() {
        let mut criteria = PersonSearchCriteria {
            name: "  Ada  ".to_string(),
            place: " London ".to_string(),
            fact_type: " Occupation ".to_string(),
            fact_text: " Teacher ".to_string(),
            notes: " parish ".to_string(),
            birth: YearRange {
                from: Some(1900),
                to: Some(1800),
            },
            ..PersonSearchCriteria::default()
        };
        criteria.sanitize();
        assert_eq!(criteria.name, "Ada");
        assert_eq!(criteria.place, "London");
        assert_eq!(criteria.fact_type, "Occupation");
        assert_eq!(criteria.fact_text, "Teacher");
        assert_eq!(criteria.notes, "parish");
        assert_eq!(criteria.birth.from, Some(1800));
        assert_eq!(criteria.birth.to, Some(1900));
    }

    #[test]
    fn saved_searches_upsert_case_insensitively_and_remove() {
        let mut list = Vec::new();
        SavedPersonSearch::upsert(
            &mut list,
            SavedPersonSearch::new(
                " London ",
                PersonSearchCriteria {
                    place: "London".to_string(),
                    ..PersonSearchCriteria::default()
                },
            ),
        );
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "London");

        SavedPersonSearch::upsert(
            &mut list,
            SavedPersonSearch::new(
                "london",
                PersonSearchCriteria {
                    place: "Paris".to_string(),
                    ..PersonSearchCriteria::default()
                },
            ),
        );
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].criteria.place, "Paris");

        SavedPersonSearch::upsert(
            &mut list,
            SavedPersonSearch::new("Empty", PersonSearchCriteria::default()),
        );
        assert_eq!(list.len(), 1, "empty rules are ignored");

        assert!(SavedPersonSearch::remove(&mut list, "LONDON"));
        assert!(list.is_empty());
        assert!(!SavedPersonSearch::remove(&mut list, "missing"));
    }

    #[test]
    fn criteria_descriptions_cover_every_active_field() {
        let lines = describe_criteria(&PersonSearchCriteria {
            name: "Ada".to_string(),
            gender: GenderFilter::Female,
            birth: YearRange {
                from: Some(1800),
                to: Some(1850),
            },
            death: YearRange {
                from: Some(1880),
                to: None,
            },
            place: "London".to_string(),
            fact_type: "Occupation".to_string(),
            fact_text: "teacher".to_string(),
            notes: "parish".to_string(),
        });
        assert!(lines.iter().any(|line| line.contains("Ada")));
        assert!(lines.iter().any(|line| line.contains("1800")));
        assert!(lines.iter().any(|line| line.contains("1880")));
        assert!(lines.iter().any(|line| line.contains("London")));
        assert!(lines.iter().any(|line| line.contains("Occupation")));
        assert!(lines.iter().any(|line| line.contains("teacher")));
        assert!(lines.iter().any(|line| line.contains("parish")));
        assert!(describe_criteria(&PersonSearchCriteria::default()).is_empty());
    }

    #[test]
    fn year_extraction_handles_exact_and_plain_years() {
        assert_eq!(year_of(Some("12 JAN 1815")), Some(1815));
        assert_eq!(year_of(Some("1815")), Some(1815));
        assert_eq!(year_of(Some("ABT 1815")), Some(1815));
        assert_eq!(year_of(Some("not a date")), None);
    }
}

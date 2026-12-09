use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// How a child is related to the parents of a family (GEDCOM `PEDI`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pedigree {
    #[default]
    Birth,
    Adopted,
    Foster,
    Step,
    Sealing,
}

impl Pedigree {
    /// Every value offered by the editor and accepted on import.
    pub const ALL: [Self; 5] = [
        Self::Birth,
        Self::Adopted,
        Self::Foster,
        Self::Step,
        Self::Sealing,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Birth => "birth",
            Self::Adopted => "adopted",
            Self::Foster => "foster",
            Self::Step => "step",
            Self::Sealing => "sealing",
        }
    }

    /// Reads a stored value; legacy `unknown` and empty values mean birth.
    pub fn from_db(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "adopted" | "adoptive" => Self::Adopted,
            "foster" => Self::Foster,
            "step" => Self::Step,
            "sealing" => Self::Sealing,
            _ => Self::Birth,
        }
    }

    /// Parses a GEDCOM `PEDI` value.
    pub fn from_gedcom(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "birth" => Some(Self::Birth),
            "adopted" | "adoptive" => Some(Self::Adopted),
            "foster" => Some(Self::Foster),
            "step" => Some(Self::Step),
            "sealing" => Some(Self::Sealing),
            _ => None,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Birth => "pedigree.birth",
            Self::Adopted => "pedigree.adopted",
            Self::Foster => "pedigree.foster",
            Self::Step => "pedigree.step",
            Self::Sealing => "pedigree.sealing",
        }
    }
}

/// A person in the family tree.
///
/// `created_at` and `updated_at` are written by the database defaults on
/// insert; re-read the stored row to pick them up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    pub id: String,
    pub given_name: String,
    /// Patronymic or middle name (GEDCOM `_MIDN`).
    pub middle_name: String,
    pub surname: String,
    /// Preferred given name or nickname (GEDCOM `_PGVN`/`NICK`).
    pub nickname: String,
    /// GEDCOM `NPFX` name prefix.
    #[serde(default)]
    pub name_prefix: String,
    /// GEDCOM `NSFX` name suffix.
    #[serde(default)]
    pub name_suffix: String,
    /// One of `"M"`, `"F"`, `"U"` (enforced by a CHECK constraint).
    pub gender: String,
    pub created_at: String,
    pub updated_at: String,
}

/// A marriage or partnership between two people.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Family {
    pub id: String,
    pub husband_id: Option<String>,
    pub wife_id: Option<String>,
    pub created_at: String,
}

/// An event attached to a person or a family (birth, death, marriage, ...).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub id: String,
    pub event_type: String,
    pub date: Option<String>,
    /// Reference into `places`; the name lives on the place record.
    pub place_id: Option<String>,
    pub description: Option<String>,
    pub person_id: Option<String>,
    pub family_id: Option<String>,
}

/// A citation of a source backing an event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Citation {
    pub id: String,
    pub source_id: String,
    pub page_or_reference: Option<String>,
    pub quality_source: Option<String>,
    pub quality_information: Option<String>,
    pub quality_evidence: Option<String>,
    pub event_id: Option<String>,
}

impl Person {
    pub fn new(
        given_name: impl Into<String>,
        surname: impl Into<String>,
        gender: impl Into<String>,
    ) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            given_name: given_name.into(),
            middle_name: String::new(),
            surname: surname.into(),
            nickname: String::new(),
            name_prefix: String::new(),
            name_suffix: String::new(),
            gender: gender.into(),
            created_at: String::new(),
            updated_at: String::new(),
        }
    }
}

impl Family {
    pub fn new(husband_id: Option<String>, wife_id: Option<String>) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            husband_id,
            wife_id,
            created_at: String::new(),
        }
    }
}

impl Event {
    pub fn new(
        event_type: impl Into<String>,
        person_id: Option<String>,
        family_id: Option<String>,
    ) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            event_type: event_type.into(),
            date: None,
            place_id: None,
            description: None,
            person_id,
            family_id,
        }
    }
}

impl Citation {
    pub fn new(source_id: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            source_id: source_id.into(),
            page_or_reference: None,
            quality_source: None,
            quality_information: None,
            quality_evidence: None,
            event_id: None,
        }
    }
}

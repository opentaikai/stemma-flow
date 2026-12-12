//! LDS ordinance kinds and GEDCOM status suggestions.

/// The five LDS ordinance event types modelled as facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LdsOrdinanceKind {
    Baptism,
    Confirmation,
    Endowment,
    SealingChild,
    SealingSpouse,
}

impl LdsOrdinanceKind {
    /// The stored fact key for this ordinance.
    pub fn event_type(self) -> &'static str {
        match self {
            Self::Baptism => "BAPTISM_LDS",
            Self::Confirmation => "CONFIRMATION_LDS",
            Self::Endowment => "ENDOWMENT_LDS",
            Self::SealingChild => "SEALING_CHILD",
            Self::SealingSpouse => "SEALING_SPOUSE",
        }
    }

    /// The GEDCOM tag for this ordinance.
    pub fn gedcom_tag(self) -> &'static str {
        match self {
            Self::Baptism => "BAPL",
            Self::Confirmation => "CONL",
            Self::Endowment => "ENDL",
            Self::SealingChild => "SLGC",
            Self::SealingSpouse => "SLGS",
        }
    }

    pub fn from_event_type(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.event_type() == value)
    }

    /// Whether the ordinance belongs to a family rather than one person.
    pub fn is_family_ordinance(self) -> bool {
        self == Self::SealingSpouse
    }

    /// Whether the ordinance needs a sealing-family pointer.
    pub fn needs_sealing_family(self) -> bool {
        self == Self::SealingChild
    }

    /// GEDCOM `STAT` values suggested by the editor.
    pub fn status_values(self) -> &'static [&'static str] {
        if self == Self::SealingSpouse {
            &[
                "CANCELED",
                "COMPLETED",
                "DNS",
                "EXCLUDED",
                "DNS/CAN",
                "PRE-1970",
                "SUBMITTED",
                "UNCLEARED",
            ]
        } else {
            &[
                "CHILD",
                "COMPLETED",
                "EXCLUDED",
                "PRE-1970",
                "STILLBORN",
                "SUBMITTED",
                "UNCLEARED",
            ]
        }
    }

    pub const ALL: [Self; 5] = [
        Self::Baptism,
        Self::Confirmation,
        Self::Endowment,
        Self::SealingChild,
        Self::SealingSpouse,
    ];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_event_types_and_tags() {
        assert_eq!(
            LdsOrdinanceKind::from_event_type("BAPTISM_LDS"),
            Some(LdsOrdinanceKind::Baptism)
        );
        assert_eq!(LdsOrdinanceKind::SealingChild.event_type(), "SEALING_CHILD");
        assert_eq!(LdsOrdinanceKind::SealingSpouse.gedcom_tag(), "SLGS");
        assert_eq!(LdsOrdinanceKind::from_event_type("BIRTH"), None);
    }

    #[test]
    fn spouse_statuses_differ_from_individual_ones() {
        assert!(
            LdsOrdinanceKind::SealingSpouse
                .status_values()
                .contains(&"DNS/CAN")
        );
        assert!(
            !LdsOrdinanceKind::Baptism
                .status_values()
                .contains(&"DNS/CAN")
        );
    }
}

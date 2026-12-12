//! GEDCOM version labels and header detection.

/// The GEDCOM dialect used for import or export.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GedcomVersion {
    /// GEDCOM 5.5.1, the default and most widely supported dialect.
    #[default]
    V551,
    /// GEDCOM 7.0.
    V70,
}

impl GedcomVersion {
    /// Reads the value of a `HEAD.GEDC.VERS` line.
    ///
    /// Anything that starts with `7` (for example `7.0` or `7.0.18`) is
    /// treated as GEDCOM 7.0; every other version stays on the 5.5.1 path.
    pub fn from_gedc_vers(payload: &str) -> Option<Self> {
        let value = payload.trim();
        if value.is_empty() {
            return None;
        }
        if value == "7" || value.starts_with("7.") {
            Some(Self::V70)
        } else {
            Some(Self::V551)
        }
    }

    pub fn is_v7(self) -> bool {
        matches!(self, Self::V70)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::V551 => "GEDCOM 5.5.1",
            Self::V70 => "GEDCOM 7.0",
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::V551 => "export.version_551",
            Self::V70 => "export.version_70",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_v7_from_the_header() {
        assert_eq!(
            GedcomVersion::from_gedc_vers("7.0"),
            Some(GedcomVersion::V70)
        );
        assert_eq!(
            GedcomVersion::from_gedc_vers("7.0.18"),
            Some(GedcomVersion::V70)
        );
        assert_eq!(
            GedcomVersion::from_gedc_vers("5.5.1"),
            Some(GedcomVersion::V551)
        );
        assert_eq!(GedcomVersion::from_gedc_vers(""), None);
    }

    #[test]
    fn default_is_5_5_1() {
        assert_eq!(GedcomVersion::default(), GedcomVersion::V551);
        assert_eq!(GedcomVersion::V70.label(), "GEDCOM 7.0");
    }
}

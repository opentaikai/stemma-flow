//! Shared report file naming and path-safe stem sanitization.

// The helpers are introduced before their callers are migrated.
#![allow(dead_code)]

/// Style rules for sanitizing a report subject into a file stem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StemStyle {
    pub separator: char,
    pub ascii_only: bool,
    pub allow_underscore: bool,
    pub collapse_separator: bool,
    pub trim_separator: bool,
    pub strip_extension: bool,
}

impl StemStyle {
    /// Unicode alphanumerics plus `-`, everything else becomes `_`,
    /// repeated separators collapsed and trimmed.
    pub const STANDARD: Self = Self {
        separator: '_',
        ascii_only: false,
        allow_underscore: false,
        collapse_separator: true,
        trim_separator: true,
        strip_extension: false,
    };

    /// ASCII-only variant that keeps existing underscores.
    pub const GROUP: Self = Self {
        separator: '_',
        ascii_only: true,
        allow_underscore: true,
        collapse_separator: true,
        trim_separator: true,
        strip_extension: false,
    };

    /// ASCII-only hyphenated stem for the audit log.
    pub const AUDIT: Self = Self {
        separator: '-',
        ascii_only: true,
        allow_underscore: true,
        collapse_separator: false,
        trim_separator: true,
        strip_extension: false,
    };

    /// Website media stem: strips the final extension, keeps underscores,
    /// and does not trim or collapse.
    pub const MEDIA: Self = Self {
        separator: '_',
        ascii_only: false,
        allow_underscore: true,
        collapse_separator: false,
        trim_separator: false,
        strip_extension: true,
    };
}

/// Makes `value` safe for use inside a report file name.
pub fn sanitize_stem(value: &str, style: StemStyle, fallback: &str) -> String {
    let value = if style.strip_extension {
        value
            .rsplit_once('.')
            .map(|(stem, _)| stem)
            .unwrap_or(value)
    } else {
        value
    };
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        let alphanumeric = if style.ascii_only {
            character.is_ascii_alphanumeric()
        } else {
            character.is_alphanumeric()
        };
        let allowed =
            alphanumeric || character == '-' || (style.allow_underscore && character == '_');
        if allowed {
            out.push(character);
        } else if !(style.collapse_separator && out.ends_with(style.separator)) {
            out.push(style.separator);
        }
    }
    if style.trim_separator {
        out = out.trim_matches(style.separator).to_string();
    }
    if out.is_empty() {
        fallback.to_string()
    } else {
        out
    }
}

/// Builds `prefix[-subject...]-timestamp[.extension]`.
pub fn file_name(
    prefix: &str,
    subjects: &[&str],
    timestamp: &str,
    extension: Option<&str>,
) -> String {
    let mut name = String::with_capacity(prefix.len() + timestamp.len() + 16);
    name.push_str(prefix);
    for subject in subjects {
        if subject.is_empty() {
            continue;
        }
        name.push('-');
        name.push_str(subject);
    }
    name.push('-');
    name.push_str(timestamp);
    if let Some(extension) = extension {
        name.push('.');
        name.push_str(extension);
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_name_handles_zero_one_and_two_subjects() {
        assert_eq!(
            file_name("places", &[], "20260101", Some("html")),
            "places-20260101.html"
        );
        assert_eq!(
            file_name("calendar", &["2026"], "20260101", Some("html")),
            "calendar-2026-20260101.html"
        );
        assert_eq!(
            file_name(
                "relationship",
                &["Ada_King", "Bo_Stone"],
                "20260101",
                Some("html")
            ),
            "relationship-Ada_King-Bo_Stone-20260101.html"
        );
        assert_eq!(
            file_name("audit-log", &["Family-Tree"], "20260101", None),
            "audit-log-Family-Tree-20260101"
        );
    }

    #[test]
    fn empty_subjects_are_skipped() {
        assert_eq!(
            file_name("list", &[""], "20260101", Some("svg")),
            "list-20260101.svg"
        );
    }

    #[test]
    fn standard_stem_matches_existing_report_names() {
        assert_eq!(
            sanitize_stem("Ada / King", StemStyle::STANDARD, "person"),
            "Ada_King"
        );
        assert_eq!(sanitize_stem("A__B", StemStyle::STANDARD, "person"), "A_B");
        assert_eq!(sanitize_stem("  ", StemStyle::STANDARD, "person"), "person");
        assert_eq!(
            sanitize_stem("Иван Петров", StemStyle::STANDARD, "person"),
            "Иван_Петров"
        );
    }

    #[test]
    fn group_stem_keeps_existing_underscores() {
        assert_eq!(
            sanitize_stem("Family Tree / 2026", StemStyle::GROUP, "family_tree"),
            "Family_Tree_2026"
        );
        assert_eq!(sanitize_stem("A__B", StemStyle::GROUP, "group"), "A__B");
        assert_eq!(sanitize_stem("Иван", StemStyle::GROUP, "group"), "group");
    }

    #[test]
    fn audit_stem_uses_hyphens() {
        assert_eq!(
            sanitize_stem("Family Tree", StemStyle::AUDIT, "audit-log"),
            "Family-Tree"
        );
        assert_eq!(sanitize_stem("A  B", StemStyle::AUDIT, "audit-log"), "A--B");
        assert_eq!(
            sanitize_stem("", StemStyle::AUDIT, "audit-log"),
            "audit-log"
        );
    }

    #[test]
    fn media_stem_strips_the_final_extension_without_trimming() {
        assert_eq!(
            sanitize_stem("photo.final.jpg", StemStyle::MEDIA, ""),
            "photo_final"
        );
        assert_eq!(sanitize_stem(".hidden", StemStyle::MEDIA, ""), "");
        assert_eq!(sanitize_stem("__photo", StemStyle::MEDIA, ""), "__photo");
    }
}

//! Formatting helpers for primary and alternate names.

/// Joins primary/alternate name pieces with single spaces.
pub fn full_name(
    prefix: &str,
    given_name: &str,
    middle_name: &str,
    surname: &str,
    suffix: &str,
) -> String {
    format_name(prefix, given_name, middle_name, surname, suffix, false)
}

/// Formats a name in normal or surname-first order.
pub fn format_name(
    prefix: &str,
    given_name: &str,
    middle_name: &str,
    surname: &str,
    suffix: &str,
    surname_first: bool,
) -> String {
    // The untrimmed parts bound the result, so this never reallocates.
    let capacity =
        prefix.len() + given_name.len() + middle_name.len() + surname.len() + suffix.len() + 5;
    let mut out = String::with_capacity(capacity);
    let surname = surname.trim();

    if surname_first {
        if !surname.is_empty() {
            out.push_str(surname);
        }
        let mut comma = !out.is_empty();
        for part in [prefix, given_name, middle_name, suffix] {
            let part = part.trim();
            if part.is_empty() {
                continue;
            }
            if comma {
                out.push_str(", ");
                comma = false;
            } else if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(part);
        }
        return out;
    }

    for part in [prefix, given_name, middle_name, surname, suffix] {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(part);
    }
    out
}

/// Formats a compact given-initial plus surname label for space-limited charts.
pub fn short_name(given_name: &str, surname: &str, surname_first: bool) -> String {
    let given_name = given_name.trim();
    let surname = surname.trim();
    let initial = given_name
        .chars()
        .next()
        .map(|character| character.to_uppercase().to_string())
        .unwrap_or_default();
    match (initial.is_empty(), surname.is_empty()) {
        (true, true) => String::new(),
        (true, false) => surname.to_string(),
        (false, true) => given_name.to_string(),
        (false, false) if surname_first => format!("{surname}, {initial}."),
        (false, false) => format!("{initial}. {surname}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The original two-pass algorithm; the rewrite must match it exactly.
    fn reference(
        prefix: &str,
        given_name: &str,
        middle_name: &str,
        surname: &str,
        suffix: &str,
        surname_first: bool,
    ) -> String {
        let given = [prefix, given_name, middle_name, suffix]
            .into_iter()
            .map(str::trim)
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let surname = surname.trim();
        if !surname_first {
            return [prefix, given_name, middle_name, surname, suffix]
                .into_iter()
                .map(str::trim)
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
        }
        match (surname.is_empty(), given.is_empty()) {
            (true, true) => String::new(),
            (true, false) => given,
            (false, true) => surname.to_string(),
            (false, false) => format!("{surname}, {given}"),
        }
    }

    #[test]
    fn matches_the_two_pass_reference_for_every_blank_combination() {
        let pieces = ["Dr.", "Ada", "Lynn", "King", "Jr."];
        for mask in 0..32u8 {
            let mut parts = [""; 5];
            for (index, part) in parts.iter_mut().enumerate() {
                if mask & (1 << index) != 0 {
                    *part = pieces[index];
                }
            }
            for surname_first in [false, true] {
                assert_eq!(
                    format_name(
                        parts[0],
                        parts[1],
                        parts[2],
                        parts[3],
                        parts[4],
                        surname_first
                    ),
                    reference(
                        parts[0],
                        parts[1],
                        parts[2],
                        parts[3],
                        parts[4],
                        surname_first
                    ),
                    "mask {mask:05b}, surname_first={surname_first}"
                );
            }
        }
    }

    #[test]
    fn trims_whitespace_only_pieces() {
        assert_eq!(format_name(" ", "Ada", " ", "King", " ", true), "King, Ada");
        assert_eq!(format_name(" ", " ", " ", " ", " ", true), "");
        assert_eq!(format_name(" ", " ", " ", " ", " ", false), "");
    }

    #[test]
    fn short_names_keep_the_surname_and_an_initial() {
        assert_eq!(short_name("Анна", "Гробовская", false), "А. Гробовская");
        assert_eq!(short_name("Анна", "Гробовская", true), "Гробовская, А.");
        assert_eq!(short_name("", "Гробовская", false), "Гробовская");
        assert_eq!(short_name("Анна", "", false), "Анна");
        assert_eq!(short_name("", "", false), "");
    }

    #[test]
    fn joins_all_name_pieces() {
        assert_eq!(
            full_name("Dr.", "Ada", "Lynn", "King", "Jr."),
            "Dr. Ada Lynn King Jr."
        );
        assert_eq!(full_name("", "Ada", "", "King", ""), "Ada King");
        assert_eq!(full_name(" ", " ", "", " ", ""), "");
        assert_eq!(
            format_name("Dr.", "Ada", "Lynn", "King", "Jr.", true),
            "King, Dr. Ada Lynn Jr."
        );
        assert_eq!(format_name("", "Ada", "", "King", "", true), "King, Ada");
        assert_eq!(format_name("", "Ada", "", "", "", true), "Ada");
        assert_eq!(format_name("", "", "", "King", "", true), "King");
    }
}

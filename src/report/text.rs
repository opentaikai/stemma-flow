//! Shared text helpers for reports.

/// Shortens `value` to at most `max` characters with an ellipsis.
pub(crate) fn truncate(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        return value.to_string();
    }
    let mut shortened: String = value.chars().take(max.saturating_sub(1)).collect();
    shortened.push('\u{2026}');
    shortened
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_short_and_exact_values() {
        assert_eq!(truncate("Ada", 3), "Ada");
        assert_eq!(truncate("Ada", 5), "Ada");
    }

    #[test]
    fn truncates_with_an_ellipsis() {
        assert_eq!(truncate("abcdef", 4), "abc\u{2026}");
        assert_eq!(truncate("Иван", 3), "Ив\u{2026}");
    }

    #[test]
    fn max_zero_keeps_the_existing_behaviour() {
        assert_eq!(truncate("Ada", 0), "\u{2026}");
    }
}

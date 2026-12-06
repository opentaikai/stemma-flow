//! Shared text fitting and wrapping for chart cards.

/// Conservative average glyph width relative to the font size.
const AVG_GLYPH_WIDTH: f32 = 0.66;

fn max_chars(width: f32, font_size: f32) -> usize {
    let per_char = (font_size * AVG_GLYPH_WIDTH).max(1.0);
    ((width / per_char).floor() as usize).max(1)
}

fn fit_text(value: &str, width: f32, font_size: f32) -> String {
    truncate(value, max_chars(width, font_size))
}

/// Greedily wraps words into at most `max_lines` lines.
///
/// Returns `None` when the text cannot fit without truncating the last line.
fn wrap_text(value: &str, width: f32, font_size: f32, max_lines: usize) -> Option<Vec<String>> {
    let max = max_chars(width, font_size);
    let mut remaining = value.trim().to_string();
    if remaining.is_empty() {
        return Some(Vec::new());
    }
    let mut lines = Vec::new();
    loop {
        if remaining.chars().count() <= max {
            lines.push(remaining);
            return Some(lines);
        }
        if lines.len() + 1 == max_lines {
            return None;
        }
        let (first, rest) = split_line(&remaining, max);
        lines.push(first);
        remaining = rest;
        if remaining.is_empty() {
            return Some(lines);
        }
    }
}

/// Wraps like [`wrap_text`], but fits the final line with an ellipsis.
fn wrap_text_or_truncate(value: &str, width: f32, font_size: f32, max_lines: usize) -> Vec<String> {
    let max = max_chars(width, font_size);
    let mut remaining = value.trim().to_string();
    if remaining.is_empty() {
        return Vec::new();
    }
    let mut lines = Vec::new();
    loop {
        if remaining.chars().count() <= max {
            lines.push(remaining);
            return lines;
        }
        if lines.len() + 1 == max_lines {
            lines.push(fit_text(&remaining, width, font_size));
            return lines;
        }
        let (first, rest) = split_line(&remaining, max);
        lines.push(first);
        remaining = rest;
        if remaining.is_empty() {
            return lines;
        }
    }
}

fn split_line(value: &str, max: usize) -> (String, String) {
    let chars: Vec<char> = value.chars().collect();
    let mut split = max.min(chars.len());
    for index in (1..split).rev() {
        if chars[index] == ' ' {
            split = index;
            break;
        }
    }
    let first: String = chars[..split].iter().collect();
    let rest: String = chars[split..].iter().collect();
    (first.trim_end().to_string(), rest.trim_start().to_string())
}

/// A wrapped name and whether it uses the compact style.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WrappedName {
    pub lines: Vec<String>,
    pub compact: bool,
}

/// Wraps a name at the normal card font, falling back to a compact
/// three-line layout for long names.
pub(crate) fn wrap_name(value: &str, width: f32) -> WrappedName {
    if let Some(lines) = wrap_text(value, width, 12.0, 2) {
        WrappedName {
            lines,
            compact: false,
        }
    } else {
        WrappedName {
            lines: wrap_text_or_truncate(value, width, 10.0, 3),
            compact: true,
        }
    }
}

/// Baseline offsets from the card top for wrapped name lines.
pub(crate) fn name_baselines(line_count: usize, compact: bool) -> &'static [f32] {
    match (compact, line_count) {
        (_, 0) => &[],
        (false, 1) => &[22.0],
        (false, _) => &[18.0, 32.0],
        (true, 1) => &[24.0],
        (true, 2) => &[20.0, 31.0],
        (true, _) => &[14.0, 25.0, 36.0],
    }
}

/// Baseline offset for the years line under the name block.
pub(crate) fn years_baseline(line_count: usize, compact: bool) -> f32 {
    match (compact, line_count) {
        (false, 1) => 40.0,
        (false, _) => 48.0,
        (true, 1) => 42.0,
        (true, 2) => 47.0,
        (true, _) => 49.0,
    }
}

fn truncate(value: &str, max: usize) -> String {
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
    fn short_names_stay_on_one_line() {
        let wrapped = wrap_name("Ada King", 120.0);
        assert_eq!(wrapped.lines, vec!["Ada King"]);
        assert!(!wrapped.compact);
    }

    #[test]
    fn long_names_wrap_at_word_boundaries() {
        let wrapped = wrap_name("Феоктиста Соловьева", 120.0);
        assert_eq!(wrapped.lines, vec!["Феоктиста", "Соловьева"]);
        assert!(!wrapped.compact);
    }

    #[test]
    fn very_long_names_use_the_compact_three_line_layout() {
        let wrapped = wrap_name("Максимилиан Александрович Константинопольский", 120.0);
        assert_eq!(wrapped.lines.len(), 3);
        assert!(wrapped.compact);
        assert!(wrapped.lines[2].ends_with('\u{2026}'));
    }

    #[test]
    fn baselines_match_the_line_count() {
        assert_eq!(name_baselines(1, false), &[22.0]);
        assert_eq!(name_baselines(2, false), &[18.0, 32.0]);
        assert_eq!(name_baselines(3, true), &[14.0, 25.0, 36.0]);
        assert_eq!(years_baseline(1, false), 40.0);
        assert_eq!(years_baseline(2, false), 48.0);
        assert_eq!(years_baseline(3, true), 49.0);
    }
}

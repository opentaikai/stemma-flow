//! Shared report output dispatch for HTML and PDF.

use std::path::Path;

use crate::model::print_profile::ReportKind;

/// Writes report HTML, rendering a PDF when the destination ends in `.pdf`.
pub fn write(path: &Path, html: &str) -> Result<usize, String> {
    if is_pdf_path(path) {
        crate::report::pdf::write(path, html)
    } else {
        std::fs::write(path, html.as_bytes()).map_err(|error| error.to_string())?;
        Ok(html.len())
    }
}

/// Applies the active print profile, then writes the report.
pub fn write_report(
    path: &Path,
    html: String,
    kind: ReportKind,
    tree: &str,
    generated: &str,
) -> Result<usize, String> {
    let html = crate::report::print::decorate(html, kind, tree, generated);
    write(path, &html)
}

pub fn is_pdf_path(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("pdf"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_pdf_destinations_case_insensitively() {
        assert!(is_pdf_path(Path::new("/tmp/report.pdf")));
        assert!(is_pdf_path(Path::new("/tmp/report.PDF")));
        assert!(!is_pdf_path(Path::new("/tmp/report.html")));
        assert!(!is_pdf_path(Path::new("/tmp/report")));
    }

    #[test]
    fn write_report_applies_the_active_print_profile() {
        use crate::model::print_profile::{PrintProfile, PrintProfiles};

        let path =
            std::env::temp_dir().join(format!("stemma-output-{}.html", uuid::Uuid::new_v4()));
        let mut profiles = PrintProfiles::default();
        profiles.set(
            ReportKind::IndividualList,
            PrintProfile {
                header: "Profile header".to_string(),
                ..PrintProfile::default()
            },
        );
        crate::report::print::set_profiles(profiles);
        let bytes = write_report(
            &path,
            "<html><head></head><body>Report</body></html>".to_string(),
            ReportKind::IndividualList,
            "Family",
            "now",
        )
        .expect("report writes");
        crate::report::print::clear_profiles();

        let contents = std::fs::read_to_string(&path).expect("read");
        assert!(contents.contains("stemma-print-header"), "{contents}");
        assert!(contents.contains("Profile header"), "{contents}");
        assert!(bytes > 0);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn writes_html_without_a_renderer() {
        let path =
            std::env::temp_dir().join(format!("stemma-output-{}.html", uuid::Uuid::new_v4()));
        let bytes = write(&path, "<html>ok</html>").expect("html writes");
        assert_eq!(bytes, "<html>ok</html>".len());
        assert_eq!(
            std::fs::read_to_string(&path).expect("read"),
            "<html>ok</html>"
        );
        let _ = std::fs::remove_file(path);
    }
}

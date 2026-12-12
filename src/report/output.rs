//! Shared report output dispatch for the supported report formats.

use std::path::Path;

use crate::model::print_profile::ReportKind;
use crate::model::report_format::ReportFormat;

/// Writes report HTML in the format selected by the destination extension.
pub fn write(path: &Path, html: &str) -> Result<usize, String> {
    match ReportFormat::from_path(path).unwrap_or(ReportFormat::Html) {
        ReportFormat::Html => {
            std::fs::write(path, html.as_bytes()).map_err(|error| error.to_string())?;
            Ok(html.len())
        }
        ReportFormat::Pdf => crate::report::pdf::write(path, html),
        ReportFormat::Odt => crate::report::format::write_odt(path, html),
        ReportFormat::Rtf => crate::report::format::write_rtf(path, html),
        ReportFormat::Latex => crate::report::format::write_latex(path, html),
        ReportFormat::Text => crate::report::format::write_text(path, html),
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
    ReportFormat::from_path(path) == Some(ReportFormat::Pdf)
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

    #[test]
    fn dispatches_by_extension_for_new_formats() {
        let base = std::env::temp_dir().join(format!("stemma-output-{}", uuid::Uuid::new_v4()));
        let html = "<html><body><h1>Report</h1><p>Ada</p></body></html>";
        let rtf = base.with_extension("rtf");
        write(&rtf, html).expect("rtf");
        assert!(
            std::fs::read_to_string(&rtf)
                .expect("rtf read")
                .starts_with("{\\rtf1")
        );
        let tex = base.with_extension("tex");
        write(&tex, html).expect("tex");
        assert!(
            std::fs::read_to_string(&tex)
                .expect("tex read")
                .contains("\\documentclass")
        );
        let odt = base.with_extension("odt");
        write(&odt, html).expect("odt");
        let bytes = std::fs::read(&odt).expect("odt read");
        assert_eq!(bytes.get(..2), Some(b"PK".as_slice()));
        for path in [rtf, tex, odt] {
            let _ = std::fs::remove_file(path);
        }
    }

    #[test]
    fn writes_plain_text_reports() {
        let path = std::env::temp_dir().join(format!("stemma-output-{}.txt", uuid::Uuid::new_v4()));
        let bytes = write(
            &path,
            "<html><body><h1>Report</h1><p>Ada &amp; King</p></body></html>",
        )
        .expect("text writes");
        let contents = std::fs::read_to_string(&path).expect("read");
        assert!(contents.contains("Report"));
        assert!(contents.contains("Ada & King"));
        assert!(bytes > 0);
        let _ = std::fs::remove_file(path);
    }
}

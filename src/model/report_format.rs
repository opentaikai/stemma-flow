//! Preferred file format for exported reports.

use std::path::Path;

use serde::{Deserialize, Serialize};

/// File format used when saving a report.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReportFormat {
    #[default]
    Html,
    Pdf,
    Odt,
    Rtf,
    Latex,
    Text,
}

impl ReportFormat {
    pub const ALL: [Self; 6] = [
        Self::Html,
        Self::Pdf,
        Self::Odt,
        Self::Rtf,
        Self::Latex,
        Self::Text,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Html => "HTML",
            Self::Pdf => "PDF",
            Self::Odt => "OpenDocument",
            Self::Rtf => "RTF",
            Self::Latex => "LaTeX",
            Self::Text => "Plain text",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Html => "html",
            Self::Pdf => "pdf",
            Self::Odt => "odt",
            Self::Rtf => "rtf",
            Self::Latex => "tex",
            Self::Text => "txt",
        }
    }

    pub fn from_extension(extension: &str) -> Option<Self> {
        match extension.trim().to_ascii_lowercase().as_str() {
            "html" | "htm" => Some(Self::Html),
            "pdf" => Some(Self::Pdf),
            "odt" => Some(Self::Odt),
            "rtf" => Some(Self::Rtf),
            "tex" => Some(Self::Latex),
            "txt" => Some(Self::Text),
            _ => None,
        }
    }

    pub fn from_path(path: &Path) -> Option<Self> {
        path.extension()
            .and_then(|extension| extension.to_str())
            .and_then(Self::from_extension)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_expose_labels_and_extensions() {
        assert_eq!(ReportFormat::default(), ReportFormat::Html);
        assert_eq!(ReportFormat::Html.extension(), "html");
        assert_eq!(ReportFormat::Pdf.extension(), "pdf");
        assert_eq!(ReportFormat::Pdf.label(), "PDF");
        assert_eq!(ReportFormat::Odt.label(), "OpenDocument");
        assert_eq!(ReportFormat::Latex.extension(), "tex");
        assert_eq!(ReportFormat::Text.extension(), "txt");
    }

    #[test]
    fn formats_round_trip_through_json() {
        for format in ReportFormat::ALL {
            let text = serde_json::to_string(&format).expect("serialize");
            let parsed: ReportFormat = serde_json::from_str(&text).expect("deserialize");
            assert_eq!(parsed, format);
        }
    }

    #[test]
    fn paths_and_extensions_map_to_formats() {
        assert_eq!(
            ReportFormat::from_path(Path::new("report.ODT")),
            Some(ReportFormat::Odt)
        );
        assert_eq!(
            ReportFormat::from_path(Path::new("report.htm")),
            Some(ReportFormat::Html)
        );
        assert_eq!(
            ReportFormat::from_extension("TeX"),
            Some(ReportFormat::Latex)
        );
        assert_eq!(ReportFormat::from_path(Path::new("report")), None);
    }
}

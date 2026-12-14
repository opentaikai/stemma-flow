//! Serializes the SQLite state back into GEDCOM 5.5.1 or 7.0.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use rusqlite::Connection;

use crate::db::Pedigree;
use crate::db::facts::FactLookup;
use crate::gedcom::{GedcomError, GedcomVersion};
use crate::model::date;
use crate::model::lds::LdsOrdinanceKind;

struct PersonRow {
    id: String,
    given_name: String,
    middle_name: String,
    surname: String,
    nickname: String,
    gender: String,
    name_prefix: String,
    name_suffix: String,
    private: bool,
    living: bool,
}

struct AlternateNameRow {
    person_id: String,
    name_type: String,
    prefix: String,
    given_name: String,
    middle_name: String,
    surname: String,
    suffix: String,
    nickname: String,
}

struct FamilyRow {
    id: String,
    husband_id: Option<String>,
    wife_id: Option<String>,
}

struct EventRow {
    id: String,
    event_type: String,
    date: Option<String>,
    place: Option<String>,
    latitude: Option<f64>,
    longitude: Option<f64>,
    description: Option<String>,
    private: bool,
    person_id: Option<String>,
    family_id: Option<String>,
    temple: Option<String>,
    lds_status: Option<String>,
    sealing_family_id: Option<String>,
}

/// Options controlling privacy filtering and GEDCOM privacy markers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExportOptions {
    pub include_living: bool,
    pub include_private: bool,
    pub living_age: u32,
    /// 0 asks the exporter to read the current year from SQLite.
    pub current_year: i32,
    pub write_markers: bool,
    /// GEDCOM dialect written by the exporter. 5.5.1 is the default.
    pub version: GedcomVersion,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            include_living: false,
            include_private: false,
            living_age: crate::db::privacy::DEFAULT_LIVING_AGE,
            current_year: 0,
            write_markers: true,
            version: GedcomVersion::V551,
        }
    }
}

struct MediaRow {
    id: String,
    file_path: String,
    format: Option<String>,
    caption: Option<String>,
    notes: Option<String>,
}

struct MediaLinkRow {
    media_id: String,
    person_id: Option<String>,
    family_id: Option<String>,
    event_id: Option<String>,
    source_id: Option<String>,
    citation_id: Option<String>,
    place_id: Option<String>,
}

struct TaskRow {
    id: String,
    title: String,
    description: Option<String>,
    status: String,
    priority: Option<i64>,
    folder: Option<String>,
    due_date: Option<String>,
    completed_at: Option<String>,
}

struct GroupRow {
    id: String,
    name: String,
    description: Option<String>,
}

struct GroupMemberRow {
    group_id: String,
    person_id: String,
}

struct PlaceRow {
    id: String,
    name: String,
    place_type: Option<String>,
    parent_place_id: Option<String>,
    date: Option<String>,
    latitude: Option<f64>,
    longitude: Option<f64>,
}

struct PlaceNameRow {
    name: String,
    name_type: Option<String>,
    date: Option<String>,
    language: Option<String>,
}

struct TaskLinkRow {
    task_id: String,
    person_id: Option<String>,
    family_id: Option<String>,
    event_id: Option<String>,
    source_id: Option<String>,
    citation_id: Option<String>,
    place_id: Option<String>,
    media_id: Option<String>,
}

struct EventAssociationRow {
    event_id: String,
    associate_id: String,
    relationship: String,
}

struct AssociationRow {
    person_id: String,
    associate_id: String,
    relationship: String,
}

struct ParticipantRow {
    event_id: String,
    person_id: String,
    role_label: String,
}

struct RepositoryRow {
    id: String,
    name: String,
    repository_type: Option<String>,
    address: Option<String>,
    email: Option<String>,
    web: Option<String>,
    notes: Option<String>,
}

struct SourceRow {
    id: String,
    title: String,
    author: Option<String>,
    publication: Option<String>,
    abbreviation: Option<String>,
    notes: Option<String>,
    data_date: Option<String>,
    data_text: Option<String>,
}

struct RepoLink {
    source_id: String,
    repository_id: String,
    call_number: Option<String>,
    media_type: Option<String>,
}

struct CitationRow {
    id: String,
    source_id: String,
    page_or_reference: Option<String>,
    quality: Option<String>,
    media_type: Option<String>,
    data_date: Option<String>,
    data_text: Option<String>,
    event_id: Option<String>,
}

type CitationsByEvent<'a> = HashMap<&'a str, Vec<&'a CitationRow>>;

/// A date split into its 7.0 `DATE` payload and optional `PHRASE` text.
struct DateOutput {
    value: String,
    phrase: Option<String>,
}

/// Canonicalises a stored date for export. 5.5.1 keeps the existing
/// `BC`/dual-year/phrase syntax; 7.0 converts the removed forms.
fn date_output(raw: &str, version: GedcomVersion) -> Option<DateOutput> {
    let cleaned = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if cleaned.is_empty() {
        return None;
    }
    if version.is_v7() {
        return Some(date_output_v7(&cleaned));
    }
    Some(DateOutput {
        value: match date::canonicalize(&cleaned) {
            Ok(canonical) => canonical,
            Err(_) => format!("({cleaned})"),
        },
        phrase: None,
    })
}

/// Builds a 7.0 date value: `BC` becomes `BCE`, dual years use the later
/// year (or a `BET` range when only the year is known), and the original
/// notation moves to `PHRASE`.
fn date_output_v7(cleaned: &str) -> DateOutput {
    let (prefix, phrase) = match split_trailing_phrase(cleaned) {
        Some((prefix, phrase)) if !phrase.is_empty() => (prefix, Some(phrase.to_string())),
        _ => (cleaned, None),
    };
    let prefix = prefix.trim();
    if prefix.is_empty() {
        return DateOutput {
            value: String::new(),
            phrase,
        };
    }
    if prefix.starts_with("@#D") && prefix.ends_with('@') {
        return DateOutput {
            value: String::new(),
            phrase,
        };
    }
    match date::canonicalize(prefix) {
        Ok(canonical) => {
            let (value, dual) = convert_dual_and_bc(&canonical);
            DateOutput {
                value,
                phrase: if dual {
                    Some(cleaned.to_string())
                } else {
                    phrase
                },
            }
        }
        Err(_) => DateOutput {
            value: String::new(),
            phrase: Some(cleaned.to_string()),
        },
    }
}

/// Splits `text` into the part before a trailing parenthesised phrase and
/// the phrase body.
fn split_trailing_phrase(text: &str) -> Option<(&str, &str)> {
    let text = text.trim();
    let inner_end = text.strip_suffix(')')?;
    let start = inner_end.rfind('(')?;
    Some((text[..start].trim(), inner_end[start + 1..].trim()))
}

/// Converts `BC` and dual years in a canonical GEDCOM date.
fn convert_dual_and_bc(canonical: &str) -> (String, bool) {
    let tokens: Vec<&str> = canonical.split_whitespace().collect();
    if tokens.len() == 1
        && let Some((first, second)) = parse_dual_year(tokens[0])
    {
        return (format!("BET {first} AND {second}"), true);
    }
    let mut dual = false;
    let mut out = Vec::with_capacity(tokens.len());
    for token in tokens {
        if token == "BC" {
            out.push("BCE".to_string());
        } else if let Some((_, second)) = parse_dual_year(token) {
            dual = true;
            out.push(second.to_string());
        } else {
            out.push(token.to_string());
        }
    }
    (out.join(" "), dual)
}

/// Reads a Gregorian dual-year token such as `1648/49` or `1903/4`.
fn parse_dual_year(token: &str) -> Option<(u32, u32)> {
    let (first, second) = token.split_once('/')?;
    if second.contains('/') || first.is_empty() || second.is_empty() {
        return None;
    }
    if !first.chars().all(|c| c.is_ascii_digit()) || !second.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let first: u32 = first.parse().ok()?;
    let second_value: u32 = second.parse().ok()?;
    match second.len() {
        4 => Some((first, second_value)),
        1 | 2 => {
            let century = (first / 100) * 100;
            let mut year = century + second_value;
            if year < first {
                year += 100;
            }
            Some((first, year))
        }
        _ => None,
    }
}

/// Writes a `DATE`/`_DATE` line in the selected dialect.
fn write_date(
    out: &mut impl std::fmt::Write,
    level: u8,
    tag: &str,
    raw: &str,
    version: GedcomVersion,
) {
    let Some(output) = date_output(raw, version) else {
        return;
    };
    if version.is_v7() {
        if output.value.is_empty() {
            let _ = writeln!(out, "{level} {tag}");
        } else {
            let _ = writeln!(out, "{level} {tag} {}", output.value);
        }
        if let Some(phrase) = output.phrase.filter(|phrase| !phrase.is_empty()) {
            push_text(out, level + 1, "PHRASE", &phrase);
        }
    } else {
        let _ = writeln!(out, "{level} {tag} {}", output.value);
    }
}

/// Writes an association block in the selected dialect.
fn write_association(
    out: &mut impl std::fmt::Write,
    level: u8,
    xref: &str,
    relationship: &str,
    version: GedcomVersion,
) {
    let _ = writeln!(out, "{level} ASSO {xref}");
    if version.is_v7() {
        let _ = writeln!(out, "{} ROLE OTHER", level + 1);
        if !relationship.trim().is_empty() {
            push_text(out, level + 2, "PHRASE", relationship);
        }
    } else {
        push_text(out, level + 1, "RELA", relationship);
    }
}

/// Writes a non-birth pedigree in the selected dialect.
fn write_pedigree(out: &mut impl std::fmt::Write, pedigree: Pedigree, version: GedcomVersion) {
    if version.is_v7() {
        let (enum_value, phrase) = match pedigree {
            Pedigree::Birth => ("BIRTH", None),
            Pedigree::Adopted => ("ADOPTED", None),
            Pedigree::Foster => ("FOSTER", None),
            Pedigree::Step => ("OTHER", Some("Step")),
            Pedigree::Sealing => ("SEALING", None),
        };
        let _ = writeln!(out, "2 PEDI {enum_value}");
        if let Some(phrase) = phrase {
            push_text(out, 3, "PHRASE", phrase);
        }
    } else {
        let _ = writeln!(out, "2 PEDI {}", pedigree.as_str());
    }
}

/// Maps an app media format onto a 7.0 media type.
fn media_type_for(format: Option<&str>, file_path: &str) -> String {
    let value = format.unwrap_or("").trim();
    if value.contains('/') {
        return value.to_string();
    }
    if !value.is_empty()
        && let Some(media_type) = media_type_from_extension(value)
    {
        return media_type.to_string();
    }
    media_type_from_extension(file_path)
        .unwrap_or("application/octet-stream")
        .to_string()
}

fn media_type_from_extension(value: &str) -> Option<&'static str> {
    let extension = Path::new(value)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or(value)
        .trim_start_matches('.')
        .to_ascii_lowercase();
    Some(match extension.as_str() {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "heic" | "heif" => "image/heic",
        "pdf" => "application/pdf",
        "txt" => "text/plain",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" => "audio/ogg",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        _ => return None,
    })
}

/// Maps a free-text name type onto the 7.0 `NAME.TYPE` enum.
fn name_type_payload(raw: &str) -> (String, Option<String>) {
    let value = raw.trim();
    let enum_value = match value.to_ascii_uppercase().as_str() {
        "AKA" => Some("AKA"),
        "BIRTH" => Some("BIRTH"),
        "IMMIGRANT" => Some("IMMIGRANT"),
        "MAIDEN" => Some("MAIDEN"),
        "PROFESSIONAL" => Some("PROFESSIONAL"),
        "RELIGIOUS" => Some("RELIGIOUS"),
        "OTHER" => Some("OTHER"),
        _ => None,
    };
    match enum_value {
        Some(enum_value) => (enum_value.to_string(), None),
        None => ("OTHER".to_string(), non_empty(value)),
    }
}

/// Maps a free-text media type onto the 7.0 `MEDI` enum.
fn media_enum_payload(raw: &str) -> (String, Option<String>) {
    let value = raw.trim();
    let upper = value.to_ascii_uppercase();
    if matches!(
        upper.as_str(),
        "AUDIO"
            | "BOOK"
            | "CARD"
            | "ELECTRONIC"
            | "FICHE"
            | "FILM"
            | "MAGAZINE"
            | "MANUSCRIPT"
            | "MAP"
            | "NEWSPAPER"
            | "PHOTO"
            | "TOMBSTONE"
            | "VIDEO"
            | "OTHER"
    ) {
        (upper, None)
    } else {
        ("OTHER".to_string(), non_empty(value))
    }
}

fn non_empty(value: &str) -> Option<String> {
    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

fn write_name_type(out: &mut impl std::fmt::Write, level: u8, raw: &str) {
    let (enum_value, phrase) = name_type_payload(raw);
    let _ = writeln!(out, "{level} TYPE {enum_value}");
    if let Some(phrase) = phrase {
        push_text(out, level + 1, "PHRASE", &phrase);
    }
}

fn write_media_enum(out: &mut impl std::fmt::Write, level: u8, tag: &str, raw: &str) {
    let (enum_value, phrase) = media_enum_payload(raw);
    let _ = writeln!(out, "{level} {tag} {enum_value}");
    if let Some(phrase) = phrase {
        push_text(out, level + 1, "PHRASE", &phrase);
    }
}

fn lds_status_payload(status: &str, version: GedcomVersion) -> String {
    if version.is_v7() {
        match status.trim().to_ascii_uppercase().as_str() {
            "DNS/CAN" => "DNS_CAN".to_string(),
            "PRE-1970" => "PRE_1970".to_string(),
            _ => status.to_string(),
        }
    } else {
        status.to_string()
    }
}

/// Loads ordered notes for one nullable owner column.
fn load_notes(
    conn: &Connection,
    column: &str,
) -> Result<HashMap<String, Vec<String>>, GedcomError> {
    let sql = format!(
        "SELECT {column}, body FROM notes
         WHERE {column} IS NOT NULL
         ORDER BY {column}, sort_order, rowid"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut notes: HashMap<String, Vec<String>> = HashMap::new();
    for row in rows {
        let (owner, body) = row?;
        notes.entry(owner).or_default().push(body);
    }
    Ok(notes)
}

/// Writes a level/tag line, turning embedded newlines into CONT lines.
fn push_text(out: &mut impl std::fmt::Write, level: u8, tag: &str, text: &str) {
    let mut lines = text.split('\n');
    let Some(first) = lines.next() else {
        return;
    };
    let _ = writeln!(out, "{level} {tag} {first}");
    for line in lines {
        let _ = writeln!(out, "{} CONT {line}", level + 1);
    }
}

fn format_latitude(value: f64) -> String {
    format_hemisphere(value, 'N', 'S')
}

fn format_longitude(value: f64) -> String {
    format_hemisphere(value, 'E', 'W')
}

fn format_hemisphere(value: f64, positive: char, negative: char) -> String {
    let hemisphere = if value < 0.0 { negative } else { positive };
    format!("{hemisphere}{}", value.abs())
}

struct EventWriter<'a, 'b> {
    facts: &'a FactLookup,
    citations: &'a CitationsByEvent<'b>,
    source_xrefs: &'a HashMap<&'b str, String>,
    family_xref: &'a HashMap<&'b str, String>,
    participants: &'a HashMap<&'b str, Vec<(&'b str, &'b str)>>,
    notes: &'a HashMap<String, Vec<String>>,
    citation_notes: &'a HashMap<String, Vec<String>>,
    media: &'a HashMap<&'b str, Vec<&'b str>>,
    citation_media: &'a HashMap<&'b str, Vec<&'b str>>,
    event_associations: &'a HashMap<&'b str, Vec<(&'b str, &'b str)>>,
    tasks: &'a HashMap<&'b str, Vec<&'b str>>,
    citation_tasks: &'a HashMap<&'b str, Vec<&'b str>>,
    write_markers: bool,
    version: GedcomVersion,
}

impl EventWriter<'_, '_> {
    fn push_event(&self, out: &mut impl std::fmt::Write, event: &EventRow) {
        let tag = self
            .facts
            .tag_for(&event.event_type)
            .unwrap_or(&event.event_type);
        let ordinance = LdsOrdinanceKind::from_event_type(&event.event_type);
        match event
            .description
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            Some(value) => {
                let _ = writeln!(out, "1 {tag} {value}");
            }
            None => {
                let _ = writeln!(out, "1 {tag}");
            }
        }
        if let Some(date) = &event.date {
            write_date(out, 2, "DATE", date, self.version);
        }
        if ordinance.is_some()
            && let Some(temple) = &event.temple
        {
            let _ = writeln!(out, "2 TEMP {temple}");
        }
        if let Some(place) = &event.place {
            let _ = writeln!(out, "2 PLAC {place}");
            if event.latitude.is_some() || event.longitude.is_some() {
                let _ = writeln!(out, "3 MAP");
                if let Some(latitude) = event.latitude {
                    let _ = writeln!(out, "4 LATI {}", format_latitude(latitude));
                }
                if let Some(longitude) = event.longitude {
                    let _ = writeln!(out, "4 LONG {}", format_longitude(longitude));
                }
            }
        }
        if ordinance.is_some()
            && let Some(status) = &event.lds_status
        {
            let status = lds_status_payload(status, self.version);
            let _ = writeln!(out, "2 STAT {status}");
        }
        if ordinance == Some(LdsOrdinanceKind::SealingChild)
            && let Some(family_id) = &event.sealing_family_id
            && let Some(xref) = self.family_xref.get(family_id.as_str())
        {
            let _ = writeln!(out, "2 FAMC {xref}");
        }
        if let Some(cited) = self.citations.get(event.id.as_str()) {
            for citation in cited {
                let Some(xref) = self.source_xrefs.get(citation.source_id.as_str()) else {
                    continue;
                };
                let _ = writeln!(out, "2 SOUR {xref}");
                if let Some(page) = &citation.page_or_reference {
                    let _ = writeln!(out, "3 PAGE {page}");
                }
                if let Some(quality) = &citation.quality {
                    let _ = writeln!(out, "3 QUAY {quality}");
                }
                if let Some(citation_notes) = self.citation_notes.get(&citation.id) {
                    for note in citation_notes {
                        push_text(out, 3, "NOTE", note);
                    }
                }
                if let Some(media) = self.citation_media.get(citation.id.as_str()) {
                    for xref in media {
                        let _ = writeln!(out, "3 OBJE {xref}");
                    }
                }
                if let Some(tasks) = self.citation_tasks.get(citation.id.as_str()) {
                    for xref in tasks {
                        let _ = writeln!(out, "3 _TASK {xref}");
                    }
                }
                if let Some(media) = &citation.media_type {
                    if self.version.is_v7() {
                        write_media_enum(out, 3, "_MEDI", media);
                    } else {
                        let _ = writeln!(out, "3 MEDI {media}");
                    }
                }
                if citation.data_date.is_some() || citation.data_text.is_some() {
                    let _ = writeln!(out, "3 DATA");
                    if let Some(date) = &citation.data_date {
                        if self.version.is_v7() {
                            write_date(out, 4, "DATE", date, self.version);
                        } else {
                            let _ = writeln!(out, "4 DATE {date}");
                        }
                    }
                    if let Some(text) = &citation.data_text {
                        push_text(out, 4, "TEXT", text);
                    }
                }
            }
        }
        if let Some(event_notes) = self.notes.get(&event.id) {
            for note in event_notes {
                push_text(out, 2, "NOTE", note);
            }
        }
        if let Some(media) = self.media.get(event.id.as_str()) {
            for xref in media {
                let _ = writeln!(out, "2 OBJE {xref}");
            }
        }
        if let Some(associations) = self.event_associations.get(event.id.as_str()) {
            for (xref, relationship) in associations {
                write_association(out, 2, xref, relationship, self.version);
            }
        }
        if let Some(tasks) = self.tasks.get(event.id.as_str()) {
            for xref in tasks {
                let _ = writeln!(out, "2 _TASK {xref}");
            }
        }
        if let Some(witnesses) = self.participants.get(event.id.as_str()) {
            for (xref, role) in witnesses {
                let _ = writeln!(out, "2 _WITN {xref}\n3 _ROLE {role}");
            }
        }
        if self.write_markers && event.private {
            let _ = writeln!(out, "2 _PRIV Y");
        }
    }
}

/// Serializes people, families, sources, repositories, events and
/// citations into a GEDCOM 5.5.1 document.
///
/// This convenience wrapper always uses the default 5.5.1 profile. Use
/// [`export_to_gedcom_with_options`] to select GEDCOM 7.0.
///
/// Row order (`ORDER BY rowid`) makes the output deterministic: exporting the
/// same database twice yields identical text.
pub fn export_to_gedcom(conn: &Connection) -> Result<String, GedcomError> {
    export_to_gedcom_with_options(
        conn,
        &ExportOptions {
            include_living: true,
            include_private: true,
            write_markers: false,
            ..ExportOptions::default()
        },
    )
}

/// Serializes the database with the requested living/private filtering.
pub fn export_to_gedcom_with_options(
    conn: &Connection,
    options: &ExportOptions,
) -> Result<String, GedcomError> {
    export_to_gedcom_with_bases(conn, options, None)
}

/// Serializes a tree, writing media paths relative to `tree_base` when possible.
pub fn export_to_gedcom_with_bases(
    conn: &Connection,
    options: &ExportOptions,
    tree_base: Option<&Path>,
) -> Result<String, GedcomError> {
    let mut out = String::new();
    write_gedcom(conn, options, tree_base, &mut out, &mut |_, _| true)?;
    Ok(out)
}

/// Streams a GEDCOM export into `dest`, returning the number of bytes written.
pub fn export_to_gedcom_file(
    conn: &Connection,
    options: &ExportOptions,
    tree_base: Option<&Path>,
    dest: &Path,
) -> Result<u64, GedcomError> {
    export_to_gedcom_file_with_progress(conn, options, tree_base, dest, &mut |_, _| true)
}

/// Streams a GEDCOM export while reporting visible people progress.
pub fn export_to_gedcom_file_with_progress(
    conn: &Connection,
    options: &ExportOptions,
    tree_base: Option<&Path>,
    dest: &Path,
    progress: &mut impl FnMut(usize, usize) -> bool,
) -> Result<u64, GedcomError> {
    let file = std::fs::File::create(dest)?;
    let mut writer = IoFmtWriter {
        inner: std::io::BufWriter::new(file),
        error: None,
        bytes: 0,
    };
    let result = write_gedcom(conn, options, tree_base, &mut writer, progress);
    if let Err(error) = result {
        let _ = std::fs::remove_file(dest);
        return Err(error);
    }
    writer.finish()
}

struct IoFmtWriter<W: std::io::Write> {
    inner: W,
    error: Option<std::io::Error>,
    bytes: u64,
}

impl<W: std::io::Write> IoFmtWriter<W> {
    fn finish(mut self) -> Result<u64, GedcomError> {
        if let Some(error) = self.error.take() {
            return Err(GedcomError::Io(error));
        }
        std::io::Write::flush(&mut self.inner)?;
        Ok(self.bytes)
    }
}

impl<W: std::io::Write> std::fmt::Write for IoFmtWriter<W> {
    fn write_str(&mut self, text: &str) -> std::fmt::Result {
        if self.error.is_some() {
            return Err(std::fmt::Error);
        }
        match std::io::Write::write_all(&mut self.inner, text.as_bytes()) {
            Ok(()) => {
                self.bytes += text.len() as u64;
                Ok(())
            }
            Err(error) => {
                self.error = Some(error);
                Err(std::fmt::Error)
            }
        }
    }
}

fn write_gedcom(
    conn: &Connection,
    options: &ExportOptions,
    tree_base: Option<&Path>,
    out: &mut impl std::fmt::Write,
    progress: &mut impl FnMut(usize, usize) -> bool,
) -> Result<(), GedcomError> {
    let facts = crate::db::facts::load_fact_lookup(conn)?;
    let _ = writeln!(out, "0 HEAD");
    if options.version.is_v7() {
        let _ = writeln!(out, "1 GEDC");
        let _ = writeln!(out, "2 VERS 7.0");
        let _ = writeln!(out, "1 SOUR STEMMA_FLOW");
        let _ = writeln!(out, "2 VERS {}", env!("CARGO_PKG_VERSION"));
    } else {
        let _ = writeln!(out, "1 SOUR STEMMA_FLOW");
        let _ = writeln!(out, "2 VERS {}", env!("CARGO_PKG_VERSION"));
        let _ = writeln!(out, "1 GEDC");
        let _ = writeln!(out, "2 VERS 5.5.1");
        let _ = writeln!(out, "2 FORM LINEAGE-LINKED");
        let _ = writeln!(out, "1 CHAR UTF-8");
    }

    let mut people = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT id, given_name, middle_name, surname, nickname, name_prefix,
                name_suffix, gender, private
         FROM people ORDER BY rowid",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(PersonRow {
            id: row.get(0)?,
            given_name: row.get(1)?,
            middle_name: row.get(2)?,
            surname: row.get(3)?,
            nickname: row.get(4)?,
            name_prefix: row.get(5)?,
            name_suffix: row.get(6)?,
            gender: row.get(7)?,
            private: row.get::<_, i64>(8)? != 0,
            living: false,
        })
    })?;
    for row in rows {
        people.push(row?);
    }
    let current_year = if options.current_year != 0 {
        options.current_year
    } else {
        crate::db::privacy::current_year(conn)?
    };
    for person in &mut people {
        person.living = if !options.include_living || options.write_markers {
            crate::db::privacy::is_living(conn, &person.id, current_year, options.living_age)?
        } else {
            false
        };
    }
    let visible_people: Vec<&PersonRow> = people
        .iter()
        .filter(|person| {
            (options.include_private || !person.private)
                && (options.include_living || !person.living)
        })
        .collect();
    let visible_people_ids: HashSet<&str> = visible_people
        .iter()
        .map(|person| person.id.as_str())
        .collect();

    let mut alternate_names = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT person_id, name_type, prefix, given_name, middle_name, surname, suffix, nickname
         FROM alternate_names ORDER BY person_id, sort_order, id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(AlternateNameRow {
            person_id: row.get(0)?,
            name_type: row.get(1)?,
            prefix: row.get(2)?,
            given_name: row.get(3)?,
            middle_name: row.get(4)?,
            surname: row.get(5)?,
            suffix: row.get(6)?,
            nickname: row.get(7)?,
        })
    })?;
    for row in rows {
        alternate_names.push(row?);
    }

    let mut families = Vec::new();
    let mut stmt = conn.prepare("SELECT id, husband_id, wife_id FROM families ORDER BY rowid")?;
    let rows = stmt.query_map([], |row| {
        Ok(FamilyRow {
            id: row.get(0)?,
            husband_id: row.get(1)?,
            wife_id: row.get(2)?,
        })
    })?;
    for row in rows {
        families.push(row?);
    }

    let mut junction: Vec<(String, String, Pedigree)> = Vec::new();
    let mut stmt =
        conn.prepare("SELECT family_id, child_id, pedigree FROM family_children ORDER BY rowid")?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            Pedigree::from_db(&row.get::<_, String>(2)?),
        ))
    })?;
    for row in rows {
        junction.push(row?);
    }
    let mut family_ids: HashSet<&str> = HashSet::new();
    for family in &families {
        if [family.husband_id.as_deref(), family.wife_id.as_deref()]
            .into_iter()
            .flatten()
            .any(|id| visible_people_ids.contains(id))
        {
            family_ids.insert(family.id.as_str());
        }
    }
    for (family_id, child_id, _) in &junction {
        if visible_people_ids.contains(child_id.as_str()) {
            family_ids.insert(family_id.as_str());
        }
    }
    let visible_families: Vec<&FamilyRow> = families
        .iter()
        .filter(|family| family_ids.contains(family.id.as_str()))
        .collect();
    let visible_family_ids: HashSet<&str> = visible_families
        .iter()
        .map(|family| family.id.as_str())
        .collect();

    let mut events = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT e.id, e.event_type, e.date, p.name, p.latitude, p.longitude,
                e.description, e.private, e.person_id, e.family_id,
                e.temple, e.lds_status, e.sealing_family_id
         FROM events e
         LEFT JOIN places p ON p.id = e.place_id
         ORDER BY e.rowid",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(EventRow {
            id: row.get(0)?,
            event_type: row.get(1)?,
            date: row.get(2)?,
            place: row.get(3)?,
            latitude: row.get(4)?,
            longitude: row.get(5)?,
            description: row.get(6)?,
            private: row.get::<_, i64>(7)? != 0,
            person_id: row.get(8)?,
            family_id: row.get(9)?,
            temple: row.get(10)?,
            lds_status: row.get(11)?,
            sealing_family_id: row.get(12)?,
        })
    })?;
    for row in rows {
        events.push(row?);
    }
    let visible_event_ids: HashSet<&str> = events
        .iter()
        .filter(|event| {
            if event.private && !options.include_private {
                return false;
            }
            if let Some(person_id) = &event.person_id {
                visible_people_ids.contains(person_id.as_str())
            } else if let Some(family_id) = &event.family_id {
                visible_family_ids.contains(family_id.as_str())
            } else {
                false
            }
        })
        .map(|event| event.id.as_str())
        .collect();

    let mut repositories = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT id, name, repository_type, address, email, web, notes
         FROM repositories ORDER BY rowid",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(RepositoryRow {
            id: row.get(0)?,
            name: row.get(1)?,
            repository_type: row.get(2)?,
            address: row.get(3)?,
            email: row.get(4)?,
            web: row.get(5)?,
            notes: row.get(6)?,
        })
    })?;
    for row in rows {
        repositories.push(row?);
    }

    let mut sources = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT id, title, author, publication, abbreviation, notes, data_date, data_text
         FROM sources ORDER BY rowid",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(SourceRow {
            id: row.get(0)?,
            title: row.get(1)?,
            author: row.get(2)?,
            publication: row.get(3)?,
            abbreviation: row.get(4)?,
            notes: row.get(5)?,
            data_date: row.get(6)?,
            data_text: row.get(7)?,
        })
    })?;
    for row in rows {
        sources.push(row?);
    }

    let mut repo_links = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT source_id, repository_id, call_number, media_type
         FROM source_repositories ORDER BY rowid",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(RepoLink {
            source_id: row.get(0)?,
            repository_id: row.get(1)?,
            call_number: row.get(2)?,
            media_type: row.get(3)?,
        })
    })?;
    for row in rows {
        repo_links.push(row?);
    }

    let mut citations = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT c.id, c.source_id, c.page_or_reference, c.quality_certainty,
             c.media_type, c.data_date, c.data_text, l.event_id
         FROM citations c
         JOIN citation_links l ON l.citation_id = c.id
         ORDER BY c.rowid, l.event_id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(CitationRow {
            id: row.get(0)?,
            source_id: row.get(1)?,
            page_or_reference: row.get(2)?,
            quality: row.get(3)?,
            media_type: row.get(4)?,
            data_date: row.get(5)?,
            data_text: row.get(6)?,
            event_id: row.get(7)?,
        })
    })?;
    for row in rows {
        citations.push(row?);
    }

    let person_notes = load_notes(conn, "person_id")?;
    let family_notes = load_notes(conn, "family_id")?;
    let event_notes = load_notes(conn, "event_id")?;
    let citation_notes = load_notes(conn, "citation_id")?;

    let mut participants = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT ep.event_id, ep.person_id, COALESCE(r.label, ep.role_key)
         FROM event_participants ep
         JOIN events e ON e.id = ep.event_id
         LEFT JOIN fact_type_roles r
             ON r.fact_type_key = e.event_type AND r.role_key = ep.role_key
         ORDER BY ep.event_id, ep.sort_order, ep.person_id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(ParticipantRow {
            event_id: row.get(0)?,
            person_id: row.get(1)?,
            role_label: row.get(2)?,
        })
    })?;
    for row in rows {
        participants.push(row?);
    }

    let mut associations = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT person_id, associate_id, relationship FROM associations ORDER BY person_id, rowid",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(AssociationRow {
            person_id: row.get(0)?,
            associate_id: row.get(1)?,
            relationship: row.get(2)?,
        })
    })?;
    for row in rows {
        associations.push(row?);
    }

    let mut media_rows = Vec::new();
    let mut stmt =
        conn.prepare("SELECT id, file_path, format, caption, notes FROM media ORDER BY rowid")?;
    let rows = stmt.query_map([], |row| {
        Ok(MediaRow {
            id: row.get(0)?,
            file_path: row.get(1)?,
            format: row.get(2)?,
            caption: row.get(3)?,
            notes: row.get(4)?,
        })
    })?;
    for row in rows {
        media_rows.push(row?);
    }

    let mut media_links = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT media_id, person_id, family_id, event_id, source_id, citation_id, place_id
         FROM media_links
         ORDER BY (SELECT m.rowid FROM media m WHERE m.id = media_id), rowid",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(MediaLinkRow {
            media_id: row.get(0)?,
            person_id: row.get(1)?,
            family_id: row.get(2)?,
            event_id: row.get(3)?,
            source_id: row.get(4)?,
            citation_id: row.get(5)?,
            place_id: row.get(6)?,
        })
    })?;
    for row in rows {
        media_links.push(row?);
    }

    let mut event_associations = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT event_id, associate_id, relationship FROM event_associations
         ORDER BY event_id, rowid",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(EventAssociationRow {
            event_id: row.get(0)?,
            associate_id: row.get(1)?,
            relationship: row.get(2)?,
        })
    })?;
    for row in rows {
        event_associations.push(row?);
    }

    let mut tasks = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT id, title, description, status, priority, folder, due_date, completed_at
         FROM tasks ORDER BY rowid",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(TaskRow {
            id: row.get(0)?,
            title: row.get(1)?,
            description: row.get(2)?,
            status: row.get(3)?,
            priority: row.get(4)?,
            folder: row.get(5)?,
            due_date: row.get(6)?,
            completed_at: row.get(7)?,
        })
    })?;
    for row in rows {
        tasks.push(row?);
    }

    let mut groups = Vec::new();
    let mut stmt = conn.prepare("SELECT id, name, description FROM groups ORDER BY rowid")?;
    let rows = stmt.query_map([], |row| {
        Ok(GroupRow {
            id: row.get(0)?,
            name: row.get(1)?,
            description: row.get(2)?,
        })
    })?;
    for row in rows {
        groups.push(row?);
    }

    let mut group_members = Vec::new();
    let mut stmt =
        conn.prepare("SELECT group_id, person_id FROM group_members ORDER BY group_id, rowid")?;
    let rows = stmt.query_map([], |row| {
        Ok(GroupMemberRow {
            group_id: row.get(0)?,
            person_id: row.get(1)?,
        })
    })?;
    for row in rows {
        group_members.push(row?);
    }

    let mut places = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT id, name, place_type, parent_place_id, date, latitude, longitude
         FROM places ORDER BY rowid",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(PlaceRow {
            id: row.get(0)?,
            name: row.get(1)?,
            place_type: row.get(2)?,
            parent_place_id: row.get(3)?,
            date: row.get(4)?,
            latitude: row.get(5)?,
            longitude: row.get(6)?,
        })
    })?;
    for row in rows {
        places.push(row?);
    }

    let mut place_names: HashMap<String, Vec<PlaceNameRow>> = HashMap::new();
    let mut stmt = conn.prepare(
        "SELECT place_id, name, name_type, date, language
         FROM place_names ORDER BY place_id, sort_order, rowid",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            PlaceNameRow {
                name: row.get(1)?,
                name_type: row.get(2)?,
                date: row.get(3)?,
                language: row.get(4)?,
            },
        ))
    })?;
    for row in rows {
        let (place_id, name) = row?;
        place_names.entry(place_id).or_default().push(name);
    }

    let mut task_links = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT task_id, person_id, family_id, event_id, source_id, citation_id,
                place_id, media_id
         FROM task_links ORDER BY rowid",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(TaskLinkRow {
            task_id: row.get(0)?,
            person_id: row.get(1)?,
            family_id: row.get(2)?,
            event_id: row.get(3)?,
            source_id: row.get(4)?,
            citation_id: row.get(5)?,
            place_id: row.get(6)?,
            media_id: row.get(7)?,
        })
    })?;
    for row in rows {
        task_links.push(row?);
    }

    let mut person_xref: HashMap<&str, String> = HashMap::new();
    for (index, person) in visible_people.iter().enumerate() {
        person_xref.insert(&person.id, format!("@I{}@", index + 1));
    }
    let mut participants_by_event: HashMap<&str, Vec<(&str, &str)>> = HashMap::new();
    for participant in &participants {
        if !visible_event_ids.contains(participant.event_id.as_str()) {
            continue;
        }
        let Some(xref) = person_xref.get(participant.person_id.as_str()) else {
            continue;
        };
        participants_by_event
            .entry(participant.event_id.as_str())
            .or_default()
            .push((xref.as_str(), participant.role_label.as_str()));
    }

    let mut family_xref: HashMap<&str, String> = HashMap::new();
    for (index, family) in visible_families.iter().enumerate() {
        family_xref.insert(&family.id, format!("@F{}@", index + 1));
    }
    let mut repository_xref: HashMap<&str, String> = HashMap::new();
    for (index, repository) in repositories.iter().enumerate() {
        repository_xref.insert(&repository.id, format!("@R{}@", index + 1));
    }
    let mut source_xref: HashMap<&str, String> = HashMap::new();
    for (index, source) in sources.iter().enumerate() {
        source_xref.insert(&source.id, format!("@S{}@", index + 1));
    }

    let mut visible_media_ids: HashSet<&str> = HashSet::new();
    for link in &media_links {
        let visible = link
            .person_id
            .as_deref()
            .is_some_and(|id| visible_people_ids.contains(id))
            || link
                .family_id
                .as_deref()
                .is_some_and(|id| visible_family_ids.contains(id))
            || link
                .event_id
                .as_deref()
                .is_some_and(|id| visible_event_ids.contains(id))
            || link
                .source_id
                .as_deref()
                .is_some_and(|id| source_xref.contains_key(id))
            || link
                .citation_id
                .as_deref()
                .is_some_and(|id| citations.iter().any(|citation| citation.id == id))
            || link
                .place_id
                .as_deref()
                .is_some_and(|id| places.iter().any(|place| place.id == id));
        if visible {
            visible_media_ids.insert(link.media_id.as_str());
        }
    }
    let visible_media: Vec<&MediaRow> = media_rows
        .iter()
        .filter(|media| visible_media_ids.contains(media.id.as_str()))
        .collect();
    let mut media_xref: HashMap<&str, String> = HashMap::new();
    for (index, media) in visible_media.iter().enumerate() {
        media_xref.insert(&media.id, format!("@M{}@", index + 1));
    }
    let mut media_by_person: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut media_by_family: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut media_by_event: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut media_by_source: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut media_by_citation: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut media_by_place: HashMap<&str, Vec<&str>> = HashMap::new();
    let citation_ids: HashSet<&str> = citations
        .iter()
        .map(|citation| citation.id.as_str())
        .collect();
    for link in &media_links {
        let Some(xref) = media_xref.get(link.media_id.as_str()).map(String::as_str) else {
            continue;
        };
        if let Some(id) = link.person_id.as_deref()
            && person_xref.contains_key(id)
        {
            media_by_person.entry(id).or_default().push(xref);
        } else if let Some(id) = link.family_id.as_deref()
            && family_xref.contains_key(id)
        {
            media_by_family.entry(id).or_default().push(xref);
        } else if let Some(id) = link.event_id.as_deref()
            && visible_event_ids.contains(id)
        {
            media_by_event.entry(id).or_default().push(xref);
        } else if let Some(id) = link.citation_id.as_deref()
            && citation_ids.contains(id)
        {
            media_by_citation.entry(id).or_default().push(xref);
        } else if let Some(id) = link.place_id.as_deref()
            && places.iter().any(|place| place.id == id)
        {
            media_by_place.entry(id).or_default().push(xref);
        } else if let Some(id) = link.source_id.as_deref()
            && source_xref.contains_key(id)
        {
            media_by_source.entry(id).or_default().push(xref);
        }
    }

    let mut associations_by_person: HashMap<&str, Vec<&AssociationRow>> = HashMap::new();
    for association in &associations {
        if !person_xref.contains_key(association.person_id.as_str())
            || !person_xref.contains_key(association.associate_id.as_str())
        {
            continue;
        }
        associations_by_person
            .entry(association.person_id.as_str())
            .or_default()
            .push(association);
    }

    let mut event_associations_by_event: HashMap<&str, Vec<(&str, &str)>> = HashMap::new();
    for association in &event_associations {
        if !visible_event_ids.contains(association.event_id.as_str()) {
            continue;
        }
        let Some(xref) = person_xref.get(association.associate_id.as_str()) else {
            continue;
        };
        event_associations_by_event
            .entry(association.event_id.as_str())
            .or_default()
            .push((xref.as_str(), association.relationship.as_str()));
    }

    let mut task_xref: HashMap<&str, String> = HashMap::new();
    for (index, task) in tasks.iter().enumerate() {
        task_xref.insert(&task.id, format!("@T{}@", index + 1));
    }
    let mut group_xref: HashMap<&str, String> = HashMap::new();
    for (index, group) in groups.iter().enumerate() {
        group_xref.insert(&group.id, format!("@G{}@", index + 1));
    }
    let mut place_xref: HashMap<&str, String> = HashMap::new();
    for (index, place) in places.iter().enumerate() {
        place_xref.insert(&place.id, format!("@P{}@", index + 1));
    }

    let mut tasks_by_person: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut tasks_by_family: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut tasks_by_event: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut tasks_by_source: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut tasks_by_citation: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut tasks_by_place: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut tasks_by_media: HashMap<&str, Vec<&str>> = HashMap::new();
    for link in &task_links {
        let Some(xref) = task_xref.get(link.task_id.as_str()).map(String::as_str) else {
            continue;
        };
        if let Some(id) = link.person_id.as_deref()
            && person_xref.contains_key(id)
        {
            tasks_by_person.entry(id).or_default().push(xref);
        } else if let Some(id) = link.family_id.as_deref()
            && family_xref.contains_key(id)
        {
            tasks_by_family.entry(id).or_default().push(xref);
        } else if let Some(id) = link.event_id.as_deref()
            && visible_event_ids.contains(id)
        {
            tasks_by_event.entry(id).or_default().push(xref);
        } else if let Some(id) = link.source_id.as_deref()
            && source_xref.contains_key(id)
        {
            tasks_by_source.entry(id).or_default().push(xref);
        } else if let Some(id) = link.citation_id.as_deref()
            && citations.iter().any(|citation| citation.id == id)
        {
            tasks_by_citation.entry(id).or_default().push(xref);
        } else if let Some(id) = link.place_id.as_deref()
            && places.iter().any(|place| place.id == id)
        {
            tasks_by_place.entry(id).or_default().push(xref);
        } else if let Some(id) = link.media_id.as_deref()
            && media_xref.contains_key(id)
        {
            tasks_by_media.entry(id).or_default().push(xref);
        }
    }
    let mut members_by_group: HashMap<&str, Vec<&str>> = HashMap::new();
    for member in &group_members {
        let Some(xref) = person_xref.get(member.person_id.as_str()) else {
            continue;
        };
        members_by_group
            .entry(member.group_id.as_str())
            .or_default()
            .push(xref.as_str());
    }
    let place_notes = load_notes(conn, "place_id")?;

    let mut alternate_names_by_person: HashMap<&str, Vec<&AlternateNameRow>> = HashMap::new();
    for name in &alternate_names {
        if person_xref.contains_key(name.person_id.as_str()) {
            alternate_names_by_person
                .entry(name.person_id.as_str())
                .or_default()
                .push(name);
        }
    }

    let mut links_by_source: HashMap<&str, Vec<&RepoLink>> = HashMap::new();
    for link in &repo_links {
        links_by_source
            .entry(link.source_id.as_str())
            .or_default()
            .push(link);
    }

    let mut famc_by_child: HashMap<&str, Vec<(&str, Pedigree)>> = HashMap::new();
    let mut children_by_family: HashMap<&str, Vec<&str>> = HashMap::new();
    for (family_id, child_id, pedigree) in &junction {
        if !visible_family_ids.contains(family_id.as_str())
            || !visible_people_ids.contains(child_id.as_str())
        {
            continue;
        }
        famc_by_child
            .entry(child_id.as_str())
            .or_default()
            .push((family_id.as_str(), *pedigree));
        children_by_family
            .entry(family_id.as_str())
            .or_default()
            .push(child_id.as_str());
    }
    let mut families_by_spouse: HashMap<&str, Vec<&str>> = HashMap::new();
    for family in &visible_families {
        if let Some(husband) = &family.husband_id {
            families_by_spouse
                .entry(husband)
                .or_default()
                .push(&family.id);
        }
        if let Some(wife) = &family.wife_id {
            families_by_spouse.entry(wife).or_default().push(&family.id);
        }
    }
    let mut events_by_person: HashMap<&str, Vec<&EventRow>> = HashMap::new();
    let mut events_by_family: HashMap<&str, Vec<&EventRow>> = HashMap::new();
    for event in &events {
        if !visible_event_ids.contains(event.id.as_str()) {
            continue;
        }
        if let Some(person_id) = &event.person_id {
            events_by_person.entry(person_id).or_default().push(event);
        } else if let Some(family_id) = &event.family_id {
            events_by_family.entry(family_id).or_default().push(event);
        }
    }
    let mut citations_by_event: CitationsByEvent<'_> = HashMap::new();
    for citation in &citations {
        if let Some(event_id) = &citation.event_id {
            citations_by_event
                .entry(event_id.as_str())
                .or_default()
                .push(citation);
        }
    }
    let event_writer = EventWriter {
        facts: &facts,
        citations: &citations_by_event,
        source_xrefs: &source_xref,
        family_xref: &family_xref,
        participants: &participants_by_event,
        notes: &event_notes,
        citation_notes: &citation_notes,
        media: &media_by_event,
        citation_media: &media_by_citation,
        event_associations: &event_associations_by_event,
        tasks: &tasks_by_event,
        citation_tasks: &tasks_by_citation,
        write_markers: options.write_markers,
        version: options.version,
    };

    let total_people = visible_people.len();
    // Repositories and sources precede INDI/FAM so a streaming importer can
    // resolve event pointers in a single forward pass.
    if !progress(total_people, total_people) {
        return Err(GedcomError::Cancelled);
    }
    for (index, repository) in repositories.iter().enumerate() {
        let _ = writeln!(out, "0 @R{}@ REPO", index + 1);
        let _ = writeln!(out, "1 NAME {}", repository.name);
        if let Some(repository_type) = &repository.repository_type {
            push_text(&mut *out, 1, "_TYPE", repository_type);
        }
        if let Some(address) = &repository.address {
            push_text(&mut *out, 1, "ADDR", address);
        }
        if let Some(email) = &repository.email {
            push_text(&mut *out, 1, "EMAIL", email);
        }
        if let Some(web) = &repository.web {
            push_text(&mut *out, 1, "WWW", web);
        }
        if let Some(note) = &repository.notes {
            push_text(&mut *out, 1, "NOTE", note);
        }
    }

    if !progress(total_people, total_people) {
        return Err(GedcomError::Cancelled);
    }
    for (index, source) in sources.iter().enumerate() {
        let _ = writeln!(out, "0 @S{}@ SOUR", index + 1);
        let _ = writeln!(out, "1 TITL {}", source.title);
        if let Some(author) = &source.author {
            let _ = writeln!(out, "1 AUTH {author}");
        }
        if let Some(publication) = &source.publication {
            let _ = writeln!(out, "1 PUBL {publication}");
        }
        if let Some(abbreviation) = &source.abbreviation {
            let _ = writeln!(out, "1 ABBR {abbreviation}");
        }
        if let Some(links) = links_by_source.get(source.id.as_str()) {
            for link in links {
                let Some(xref) = repository_xref.get(link.repository_id.as_str()) else {
                    continue;
                };
                let _ = writeln!(out, "1 REPO {xref}");
                if let Some(call_number) = &link.call_number {
                    let _ = writeln!(out, "2 CALN {call_number}");
                }
                if let Some(media_type) = &link.media_type {
                    if options.version.is_v7() {
                        if link.call_number.is_some() {
                            write_media_enum(&mut *out, 3, "MEDI", media_type);
                        } else {
                            write_media_enum(&mut *out, 2, "_MEDI", media_type);
                        }
                    } else {
                        let _ = writeln!(out, "2 MEDI {media_type}");
                    }
                }
            }
        }
        if let Some(note) = &source.notes {
            push_text(&mut *out, 1, "NOTE", note);
        }
        if let Some(media) = media_by_source.get(source.id.as_str()) {
            for xref in media {
                let _ = writeln!(out, "1 OBJE {xref}");
            }
        }
        if let Some(tasks) = tasks_by_source.get(source.id.as_str()) {
            for xref in tasks {
                let _ = writeln!(out, "1 _TASK {xref}");
            }
        }
        if source.data_date.is_some() || source.data_text.is_some() {
            if options.version.is_v7() {
                if let Some(text) = &source.data_text {
                    push_text(&mut *out, 1, "TEXT", text);
                }
                if let Some(date) = &source.data_date {
                    write_date(&mut *out, 1, "_DATA_DATE", date, options.version);
                }
            } else {
                let _ = writeln!(out, "1 DATA");
                if let Some(date) = &source.data_date {
                    let _ = writeln!(out, "2 DATE {date}");
                }
                if let Some(text) = &source.data_text {
                    push_text(&mut *out, 2, "TEXT", text);
                }
            }
        }
    }

    if !progress(total_people, total_people) {
        return Err(GedcomError::Cancelled);
    }
    for (index, media) in visible_media.iter().enumerate() {
        let _ = writeln!(out, "0 @M{}@ OBJE", index + 1);
        let _ = writeln!(
            out,
            "1 FILE {}",
            crate::media_path::export(tree_base, &media.file_path)
        );
        if options.version.is_v7() {
            let media_type = media_type_for(media.format.as_deref(), &media.file_path);
            let _ = writeln!(out, "2 FORM {media_type}");
            if let Some(caption) = &media.caption {
                push_text(&mut *out, 2, "TITL", caption);
            }
        } else {
            if let Some(format) = &media.format {
                let _ = writeln!(out, "2 FORM {format}");
            }
            if let Some(caption) = &media.caption {
                push_text(&mut *out, 1, "TITL", caption);
            }
        }
        if let Some(notes) = &media.notes {
            push_text(&mut *out, 1, "NOTE", notes);
        }
        if let Some(tasks) = tasks_by_media.get(media.id.as_str()) {
            for xref in tasks {
                let _ = writeln!(out, "1 _TASK {xref}");
            }
        }
    }

    if !progress(total_people, total_people) {
        return Err(GedcomError::Cancelled);
    }
    for (index, task) in tasks.iter().enumerate() {
        let _ = writeln!(out, "0 @T{}@ _TASK", index + 1);
        push_text(&mut *out, 1, "TITL", &task.title);
        if let Some(description) = &task.description {
            push_text(&mut *out, 1, "NOTE", description);
        }
        let _ = writeln!(out, "1 _STATUS {}", task.status);
        if let Some(priority) = task.priority {
            let _ = writeln!(out, "1 _PRIO {priority}");
        }
        if let Some(folder) = &task.folder {
            push_text(&mut *out, 1, "_FOLDER", folder);
        }
        if let Some(due) = &task.due_date {
            push_text(&mut *out, 1, "_DUE", due);
        }
        if let Some(completed) = &task.completed_at {
            push_text(&mut *out, 1, "_DONE", completed);
        }
    }

    if !progress(total_people, total_people) {
        return Err(GedcomError::Cancelled);
    }
    for group in &groups {
        let members = members_by_group.get(group.id.as_str());
        let had_members = group_members
            .iter()
            .any(|member| member.group_id == group.id);
        if had_members && members.is_none() {
            continue;
        }
        let Some(xref) = group_xref.get(group.id.as_str()) else {
            continue;
        };
        let _ = writeln!(out, "0 {xref} _GROUP");
        push_text(&mut *out, 1, "NAME", &group.name);
        if let Some(description) = &group.description {
            push_text(&mut *out, 1, "NOTE", description);
        }
        if let Some(members) = members {
            for member in members {
                let _ = writeln!(out, "1 _MEMBER {member}");
            }
        }
    }

    if !progress(total_people, total_people) {
        return Err(GedcomError::Cancelled);
    }
    for place in &places {
        let Some(xref) = place_xref.get(place.id.as_str()) else {
            continue;
        };
        let _ = writeln!(out, "0 {xref} _PLACE");
        push_text(&mut *out, 1, "NAME", &place.name);
        if let Some(place_type) = &place.place_type {
            push_text(&mut *out, 1, "_TYPE", place_type);
        }
        if let Some(parent_id) = &place.parent_place_id
            && let Some(parent_xref) = place_xref.get(parent_id.as_str())
        {
            let _ = writeln!(out, "1 _ENCLOSED_BY {parent_xref}");
        }
        if let Some(date) = &place.date {
            if options.version.is_v7() {
                write_date(&mut *out, 1, "_DATE", date, options.version);
            } else {
                push_text(&mut *out, 1, "_DATE", date);
            }
        }
        if let Some(names) = place_names.get(&place.id) {
            for name in names {
                push_text(&mut *out, 1, "_ALT_NAME", &name.name);
                if let Some(name_type) = &name.name_type {
                    push_text(&mut *out, 2, "_TYPE", name_type);
                }
                if let Some(date) = &name.date {
                    if options.version.is_v7() {
                        write_date(&mut *out, 2, "_DATE", date, options.version);
                    } else {
                        push_text(&mut *out, 2, "_DATE", date);
                    }
                }
                if let Some(language) = &name.language {
                    push_text(&mut *out, 2, "_LANG", language);
                }
            }
        }
        if let Some(latitude) = place.latitude {
            let _ = writeln!(out, "1 _LATI {}", format_latitude(latitude));
        }
        if let Some(longitude) = place.longitude {
            let _ = writeln!(out, "1 _LONG {}", format_longitude(longitude));
        }
        if let Some(notes) = place_notes.get(&place.id) {
            for note in notes {
                push_text(&mut *out, 1, "NOTE", note);
            }
        }
        if let Some(media) = media_by_place.get(place.id.as_str()) {
            for xref in media {
                let _ = writeln!(out, "1 OBJE {xref}");
            }
        }
        if let Some(tasks) = tasks_by_place.get(place.id.as_str()) {
            for xref in tasks {
                let _ = writeln!(out, "1 _TASK {xref}");
            }
        }
    }

    for (index, person) in visible_people.iter().enumerate() {
        let _ = writeln!(out, "0 @I{}@ INDI", index + 1);
        let given_part = [person.given_name.as_str(), person.middle_name.as_str()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let _ = writeln!(out, "1 NAME {given_part} /{}/", person.surname);
        if !person.name_prefix.is_empty() {
            let _ = writeln!(out, "2 NPFX {}", person.name_prefix);
        }
        if !person.name_suffix.is_empty() {
            let _ = writeln!(out, "2 NSFX {}", person.name_suffix);
        }
        // Vendor name-part children keep the given name bare on re-import.
        if !person.middle_name.is_empty() || !person.nickname.is_empty() {
            let _ = writeln!(out, "2 GIVN {}", person.given_name);
            if !person.middle_name.is_empty() {
                let _ = writeln!(out, "2 _MIDN {}", person.middle_name);
            }
            if !person.nickname.is_empty() {
                let _ = writeln!(out, "2 _PGVN {}", person.nickname);
            }
            let _ = writeln!(out, "2 SURN {}", person.surname);
        }
        if let Some(names) = alternate_names_by_person.get(person.id.as_str()) {
            for name in names {
                let given_part = [name.given_name.as_str(), name.middle_name.as_str()]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ");
                let _ = writeln!(out, "1 NAME {given_part} /{}/", name.surname);
                if options.version.is_v7() {
                    write_name_type(&mut *out, 2, &name.name_type);
                } else {
                    let _ = writeln!(out, "2 TYPE {}", name.name_type);
                }
                if !name.prefix.is_empty() {
                    let _ = writeln!(out, "2 NPFX {}", name.prefix);
                }
                if !name.nickname.is_empty() {
                    let _ = writeln!(out, "2 NICK {}", name.nickname);
                }
                if !name.middle_name.is_empty() {
                    let _ = writeln!(out, "2 _MIDN {}", name.middle_name);
                }
                if !name.suffix.is_empty() {
                    let _ = writeln!(out, "2 NSFX {}", name.suffix);
                }
            }
        }
        let _ = writeln!(out, "1 SEX {}", person.gender);
        if options.write_markers && (person.private || person.living) {
            let marker = if options.version.is_v7() {
                "PRIVACY"
            } else {
                "privacy"
            };
            let _ = writeln!(out, "1 RESN {marker}");
        }
        if let Some(notes) = person_notes.get(&person.id) {
            for note in notes {
                push_text(&mut *out, 1, "NOTE", note);
            }
        }

        if let Some(person_events) = events_by_person.get(person.id.as_str()) {
            for event in person_events {
                event_writer.push_event(&mut *out, event);
            }
        }
        if let Some(families) = famc_by_child.get(person.id.as_str()) {
            for &(family_id, pedigree) in families {
                if let Some(xref) = family_xref.get(family_id) {
                    let _ = writeln!(out, "1 FAMC {xref}");
                    if pedigree != Pedigree::Birth {
                        write_pedigree(&mut *out, pedigree, options.version);
                    }
                }
            }
        }
        if let Some(families) = families_by_spouse.get(person.id.as_str()) {
            for family_id in families {
                if let Some(xref) = family_xref.get(family_id) {
                    let _ = writeln!(out, "1 FAMS {xref}");
                }
            }
        }
        if let Some(associations) = associations_by_person.get(person.id.as_str()) {
            for association in associations {
                if let Some(xref) = person_xref.get(association.associate_id.as_str()) {
                    write_association(
                        &mut *out,
                        1,
                        xref,
                        &association.relationship,
                        options.version,
                    );
                }
            }
        }
        if let Some(media) = media_by_person.get(person.id.as_str()) {
            for xref in media {
                let _ = writeln!(out, "1 OBJE {xref}");
            }
        }
        if let Some(tasks) = tasks_by_person.get(person.id.as_str()) {
            for xref in tasks {
                let _ = writeln!(out, "1 _TASK {xref}");
            }
        }
        if ((index + 1) % 100 == 0 || index + 1 == total_people)
            && !progress(index + 1, total_people)
        {
            return Err(GedcomError::Cancelled);
        }
    }
    if !progress(total_people, total_people) {
        return Err(GedcomError::Cancelled);
    }

    for (index, family) in visible_families.iter().enumerate() {
        let _ = writeln!(out, "0 @F{}@ FAM", index + 1);
        if let Some(husband) = &family.husband_id
            && let Some(xref) = person_xref.get(husband.as_str())
        {
            let _ = writeln!(out, "1 HUSB {xref}");
        }
        if let Some(wife) = &family.wife_id
            && let Some(xref) = person_xref.get(wife.as_str())
        {
            let _ = writeln!(out, "1 WIFE {xref}");
        }
        if let Some(children) = children_by_family.get(family.id.as_str()) {
            for child_id in children {
                if let Some(xref) = person_xref.get(child_id) {
                    let _ = writeln!(out, "1 CHIL {xref}");
                }
            }
        }
        if let Some(notes) = family_notes.get(&family.id) {
            for note in notes {
                push_text(&mut *out, 1, "NOTE", note);
            }
        }
        if let Some(media) = media_by_family.get(family.id.as_str()) {
            for xref in media {
                let _ = writeln!(out, "1 OBJE {xref}");
            }
        }
        if let Some(tasks) = tasks_by_family.get(family.id.as_str()) {
            for xref in tasks {
                let _ = writeln!(out, "1 _TASK {xref}");
            }
        }
        if let Some(family_events) = events_by_family.get(family.id.as_str()) {
            for event in family_events {
                event_writer.push_event(&mut *out, event);
            }
        }
    }

    let _ = writeln!(out, "0 TRLR");
    Ok(())
}

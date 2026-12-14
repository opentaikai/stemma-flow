//! Streaming line-by-line parser for GEDCOM 5.5.1 and 7.0 records.
//!
//! Reads through any [`BufRead`] one physical line at a time, reassembles
//! `CONC`/`CONT`-wrapped lines byte-wise *before* decoding (exporters wrap
//! at a fixed byte width and can split multi-byte characters across the
//! break), honours the `1 CHAR` header charset with a Windows-1251 fallback,
//! and yields completed `INDI`/`FAM` records, so memory stays proportional
//! to the number of pointers rather than the file size. The header's
//! `GEDC.VERS` is reported so callers can label the detected dialect, while
//! the reader itself accepts 5.5.1 and 7.0 structures as a tolerant superset.

use std::collections::{HashMap, HashSet};
use std::io::BufRead;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Transaction, params};
use uuid::Uuid;

use crate::db::Pedigree;
use crate::db::facts::FactLookup;
use crate::db::media::MediaOwner;
use crate::db::tasks::TaskOwner;
use crate::gedcom::{GedcomError, GedcomVersion, ImportReport};
use crate::model::fact::FactScope;
use crate::model::lds::LdsOrdinanceKind;

/// A parsed GEDCOM line: `[level] [@XREF@] tag [payload]`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Line<'a> {
    pub level: u8,
    pub xref: Option<&'a str>,
    pub tag: &'a str,
    pub payload: &'a str,
}

/// A `2 SOUR` citation attached to an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SourceRef {
    /// `@X@` pointer into a level-0 `SOUR` record.
    pub xref: Option<String>,
    /// Inline citation text for unlinked `2 SOUR Text` payloads.
    pub text: Option<String>,
    pub page: Option<String>,
    /// GEDCOM certainty (`QUAY`).
    pub quality: Option<String>,
    /// Citation-level notes (`3 NOTE`).
    pub notes: Vec<String>,
    /// Citation-level media pointers (`3 OBJE`).
    pub media: Vec<String>,
    /// Citation-level task pointers (`3 _TASK`).
    pub tasks: Vec<String>,
    pub media_type: Option<String>,
    pub data_date: Option<String>,
    pub data_text: Option<String>,
}

/// A fact recovered from an event or attribute sub-block.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ParsedEvent {
    /// Database fact key, such as `BIRTH`, `OCCUPATION` or `MARRIAGE`.
    pub event_type: String,
    pub date: Option<String>,
    pub place: Option<String>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    /// Attribute value, such as `OCCU Teacher`.
    pub description: Option<String>,
    pub private: bool,
    pub temple: Option<String>,
    pub lds_status: Option<String>,
    /// GEDCOM `FAMC` pointer on an LDS sealing-to-parents event.
    pub sealing_family_xref: Option<String>,
    pub participants: Vec<ParsedParticipant>,
    pub source_refs: Vec<SourceRef>,
    pub notes: Vec<String>,
    pub media: Vec<ParsedMediaRef>,
    pub associations: Vec<ParsedAssociation>,
    pub tasks: Vec<String>,
}

/// A `_WITN @X@` participant reference on an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParsedParticipant {
    pub xref: String,
    pub role: Option<String>,
}

/// A parsed `1 ASSO @I@` association.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParsedAssociation {
    pub xref: String,
    pub relationship: String,
}

/// One inline multimedia block.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ParsedMedia {
    pub file_path: Option<String>,
    pub format: Option<String>,
    pub caption: Option<String>,
    pub notes: Vec<String>,
    pub tasks: Vec<String>,
}

/// A pointer to a shared media record or an inline media block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ParsedMediaRef {
    Pointer(String),
    Inline(ParsedMedia),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum MediaField {
    #[default]
    None,
    File,
    Format,
    Caption,
    Note,
}

#[derive(Debug, Default)]
struct MediaParseState {
    slot: Option<usize>,
    field: MediaField,
}

/// Transient state for the event currently being parsed.
#[derive(Debug, Default)]
struct EventParseState {
    media: MediaParseState,
    association: Option<usize>,
    date_phrase: bool,
}

/// A parsed `0 @I1@ INDI` record.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct IndiRecord {
    pub xref: String,
    pub given_name: String,
    /// `2 _MIDN` patronymic or middle name.
    pub middle_name: String,
    pub surname: String,
    /// `2 _PGVN`/`2 NICK` preferred given name or nickname.
    pub nickname: String,
    pub name_prefix: String,
    pub name_suffix: String,
    pub alternate_names: Vec<ParsedAlternateName>,
    pub associations: Vec<ParsedAssociation>,
    pub media: Vec<ParsedMediaRef>,
    pub tasks: Vec<String>,
    pub gender: String,
    /// Every `1 NOTE` block, including `2 CONT`/`2 CONC` continuations.
    pub notes: Vec<String>,
    pub events: Vec<ParsedEvent>,
    pub famc: Vec<ParsedFamc>,
    pub fams: Vec<String>,
    pub private: bool,
}

/// A parsed `1 FAMC` pointer with its optional `2 PEDI`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ParsedFamc {
    pub xref: String,
    pub pedigree: Option<Pedigree>,
}

/// A secondary `1 NAME` record on a person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParsedAlternateName {
    pub name_type: Option<String>,
    pub prefix: String,
    pub given_name: String,
    pub middle_name: String,
    pub surname: String,
    pub suffix: String,
    pub nickname: String,
}

/// A parsed `0 @F1@ FAM` record.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FamRecord {
    pub xref: String,
    pub husband: Option<String>,
    pub wife: Option<String>,
    pub children: Vec<String>,
    pub events: Vec<ParsedEvent>,
    pub notes: Vec<String>,
    pub media: Vec<ParsedMediaRef>,
    pub tasks: Vec<String>,
}

/// One `1 REPO @R@` link on a source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RepositoryRef {
    pub xref: String,
    pub call_number: Option<String>,
    pub media_type: Option<String>,
}

/// A parsed `0 @S1@ SOUR` record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SourRecord {
    pub xref: String,
    pub title: String,
    pub author: Option<String>,
    pub publication: Option<String>,
    pub abbreviation: Option<String>,
    pub repositories: Vec<RepositoryRef>,
    pub note: Option<String>,
    pub data_date: Option<String>,
    pub data_text: Option<String>,
    pub media: Vec<ParsedMediaRef>,
    pub tasks: Vec<String>,
}

impl SourRecord {
    fn new(xref: &str) -> Self {
        Self {
            xref: xref.to_string(),
            title: String::new(),
            author: None,
            publication: None,
            abbreviation: None,
            repositories: Vec::new(),
            note: None,
            data_date: None,
            data_text: None,
            media: Vec::new(),
            tasks: Vec::new(),
        }
    }
}

/// A parsed `0 @R1@ REPO` record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RepositoryRecord {
    pub xref: String,
    pub name: String,
    pub repository_type: Option<String>,
    pub address: Option<String>,
    pub email: Option<String>,
    pub web: Option<String>,
    pub note: Option<String>,
}

impl RepositoryRecord {
    fn new(xref: &str) -> Self {
        Self {
            xref: xref.to_string(),
            name: String::new(),
            repository_type: None,
            address: None,
            email: None,
            web: None,
            note: None,
        }
    }
}

/// A completed level-0 record.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Record {
    Indi(IndiRecord),
    Fam(FamRecord),
    Sour(SourRecord),
    Repo(RepositoryRecord),
    Media(MediaRecordParse),
    Note(NoteRecordParse),
    Task(TaskParse),
    Group(GroupParse),
    Place(PlaceParse),
}

/// A parsed shared level-0 `NOTE` record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NoteRecordParse {
    pub xref: String,
    pub body: String,
}

/// A Stemma Flow `0 @T@ _TASK` record.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct TaskParse {
    pub xref: String,
    pub title: String,
    pub description: String,
    pub status: String,
    pub priority: Option<i64>,
    pub folder: String,
    pub due_date: String,
    pub completed_at: String,
}

/// A Stemma Flow `0 @G@ _GROUP` record.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct GroupParse {
    pub xref: String,
    pub name: String,
    pub description: String,
    pub members: Vec<String>,
}

/// A Stemma Flow `0 @P@ _PLACE` metadata record.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct PlaceParse {
    pub xref: String,
    pub name: String,
    pub place_type: Option<String>,
    pub parent: Option<String>,
    pub date: Option<String>,
    pub alternate_names: Vec<ParsedPlaceName>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub notes: Vec<String>,
    pub media: Vec<String>,
    pub tasks: Vec<String>,
}

/// A parsed `1 _ALT_NAME` block on a place.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ParsedPlaceName {
    pub name: String,
    pub name_type: Option<String>,
    pub date: Option<String>,
    pub language: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum CustomField {
    #[default]
    None,
    Title,
    Name,
    Note,
    PlaceName,
}

/// A parsed level-0 `OBJE` record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MediaRecordParse {
    pub xref: String,
    pub media: Vec<ParsedMedia>,
}

impl IndiRecord {
    fn new(xref: &str) -> Self {
        Self {
            xref: xref.to_string(),
            given_name: String::new(),
            middle_name: String::new(),
            surname: String::new(),
            nickname: String::new(),
            name_prefix: String::new(),
            name_suffix: String::new(),
            alternate_names: Vec::new(),
            associations: Vec::new(),
            media: Vec::new(),
            tasks: Vec::new(),
            gender: "U".to_string(),
            notes: Vec::new(),
            events: Vec::new(),
            famc: Vec::new(),
            fams: Vec::new(),
            private: false,
        }
    }
}

impl FamRecord {
    fn new(xref: &str) -> Self {
        Self {
            xref: xref.to_string(),
            husband: None,
            wife: None,
            children: Vec::new(),
            events: Vec::new(),
            notes: Vec::new(),
            media: Vec::new(),
            tasks: Vec::new(),
        }
    }
}

/// Splits off the first whitespace-separated token and the remainder.
fn split_first(s: &str) -> Option<(&str, &str)> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return None;
    }
    match trimmed.find(char::is_whitespace) {
        Some(index) => Some((&trimmed[..index], trimmed[index..].trim_start())),
        None => Some((trimmed, "")),
    }
}

/// Parses one raw line into level, optional cross-reference, tag and payload.
/// Returns `None` for malformed lines.
fn parse_line(raw: &str) -> Option<Line<'_>> {
    let (level, rest) = split_first(raw)?;
    let level: u8 = level.parse().ok()?;
    let (first, after_first) = split_first(rest)?;

    let (xref, tag, payload) = if let Some(inner) = first.strip_prefix('@') {
        if inner.len() < 2 || !inner.ends_with('@') {
            return None;
        }
        let (tag, payload) = split_first(after_first)?;
        (Some(first), tag, payload)
    } else {
        (None, first, after_first)
    };

    Some(Line {
        level,
        xref,
        tag,
        payload,
    })
}

/// Splits `Given /Surname/` into its two parts, tolerating missing or
/// trailing slashes.
pub(crate) fn parse_name(payload: &str) -> (String, String) {
    let mut parts = payload.split('/');
    let given_name = parts.next().unwrap_or("").trim();
    let surname = parts.next().unwrap_or("").trim();
    (given_name.to_string(), surname.to_string())
}

fn normalize_gender(payload: &str) -> String {
    match payload.trim() {
        gender @ ("M" | "F" | "U") => gender.to_string(),
        // GEDCOM 7 adds X, but the database constraint only stores M/F/U.
        _ => "U".to_string(),
    }
}

/// Maps a GEDCOM 7 `MEDI` enum onto the app's lowercase media label.
fn normalize_media_enum(value: &str) -> Option<String> {
    let value = value.trim();
    if value.is_empty() {
        return None;
    }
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
    ) {
        Some(upper.to_ascii_lowercase())
    } else {
        Some(value.to_string())
    }
}

/// Normalises the GEDCOM 7 `BCE` epoch to the app's canonical `BC` token.
fn normalize_date_text(value: &str) -> String {
    value
        .split_whitespace()
        .map(|token| {
            if token.eq_ignore_ascii_case("BCE") {
                "BC"
            } else {
                token
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Turns a GEDCOM 7 `ROLE` enum into the app's free-text association label.
fn association_role_label(role: &str) -> String {
    match role.trim().to_ascii_uppercase().as_str() {
        "CHIL" => "Child".to_string(),
        "CLERGY" => "Clergy".to_string(),
        "FATH" => "Father".to_string(),
        "FRIEND" => "Friend".to_string(),
        "GODP" => "Godparent".to_string(),
        "HUSB" => "Husband".to_string(),
        "MOTH" => "Mother".to_string(),
        "MULTIPLE" => "Multiple".to_string(),
        "NGHBR" => "Neighbour".to_string(),
        "OFFICIATOR" => "Officiator".to_string(),
        "PARENT" => "Parent".to_string(),
        "SPOU" => "Spouse".to_string(),
        "WIFE" => "Wife".to_string(),
        "WITN" => "Witness".to_string(),
        "OTHER" => "Associate".to_string(),
        other => other.to_string(),
    }
}

/// Maps a GEDCOM 7 `NAME.TYPE` enum onto the app's free-text name type.
fn normalize_name_type(value: &str) -> String {
    match value.trim().to_ascii_uppercase().as_str() {
        "AKA" => "aka".to_string(),
        "BIRTH" => "birth".to_string(),
        "IMMIGRANT" => "immigrant".to_string(),
        "MAIDEN" => "maiden".to_string(),
        "PROFESSIONAL" => "professional".to_string(),
        "RELIGIOUS" => "religious".to_string(),
        "OTHER" => "other".to_string(),
        other => other.to_ascii_lowercase(),
    }
}

fn optional_payload(payload: &str) -> Option<String> {
    if payload.is_empty() {
        None
    } else {
        Some(payload.to_string())
    }
}

/// Keeps the first repository contact value and warns about duplicates.
fn set_repository_contact(
    slot: &mut Option<String>,
    payload: &str,
    tag: &str,
    line_no: usize,
    warning: &mut Option<String>,
) {
    let Some(value) = optional_payload(payload.trim()) else {
        return;
    };
    if slot.is_some() {
        if warning.is_none() {
            *warning = Some(format!("line {line_no}: additional {tag} ignored"));
        }
    } else {
        *slot = Some(value);
    }
}

fn is_pointer(payload: &str) -> bool {
    payload.len() >= 3 && payload.starts_with('@') && payload.ends_with('@')
}

/// Appends a `2 CONT` (new line) or `2 CONC` (same line) segment to the
/// person's first note; an empty note starts with the segment itself.
fn append_note(notes: &mut [String], slot: usize, payload: &str, new_line: bool) {
    let Some(note) = notes.get_mut(slot) else {
        return;
    };
    if note.is_empty() {
        note.push_str(payload);
        return;
    }
    if new_line {
        note.push('\n');
    }
    note.push_str(payload);
}

fn append_text(text: &mut String, payload: &str, new_line: bool) {
    if text.is_empty() {
        text.push_str(payload);
    } else {
        if new_line {
            text.push('\n');
        }
        text.push_str(payload);
    }
}

fn start_media(
    media: &mut Vec<ParsedMediaRef>,
    state: &mut MediaParseState,
    payload: &str,
    line_no: usize,
    warning: &mut Option<String>,
) {
    if is_pointer(payload) {
        media.push(ParsedMediaRef::Pointer(payload.trim().to_string()));
        state.slot = None;
    } else if !payload.trim().is_empty() {
        *warning = Some(format!(
            "line {line_no}: OBJE with unexpected payload ignored"
        ));
    } else {
        media.push(ParsedMediaRef::Inline(ParsedMedia::default()));
        state.slot = Some(media.len() - 1);
        state.field = MediaField::None;
    }
}

fn media_child(
    media: &mut Vec<ParsedMediaRef>,
    state: &mut MediaParseState,
    line: Line<'_>,
    line_no: usize,
    obje_level: u8,
    warning: &mut Option<String>,
) {
    let Some(slot) = state.slot else {
        return;
    };
    let relative = line.level.saturating_sub(obje_level);
    if relative == 1 && line.tag == "FILE" {
        let needs_new = matches!(
            media.get(slot),
            Some(ParsedMediaRef::Inline(current)) if current.file_path.is_some()
        );
        if needs_new {
            media.push(ParsedMediaRef::Inline(ParsedMedia::default()));
            state.slot = Some(media.len() - 1);
        }
        if let Some(ParsedMediaRef::Inline(current)) = media.get_mut(state.slot.unwrap_or(slot)) {
            current.file_path = optional_payload(line.payload);
            state.field = MediaField::File;
        }
        return;
    }
    let Some(ParsedMediaRef::Inline(current)) = media.get_mut(slot) else {
        state.slot = None;
        return;
    };
    match (relative, line.tag) {
        (1, "_TASK") => {
            if is_pointer(line.payload) {
                current.tasks.push(line.payload.trim().to_string());
            }
        }
        (1 | 2, "FORM") => {
            current.format = optional_payload(line.payload);
            state.field = MediaField::Format;
        }
        (1..=3, "TITL") => {
            current.caption = Some(line.payload.to_string());
            state.field = MediaField::Caption;
        }
        (1 | 2, "NOTE") => {
            current.notes.push(line.payload.to_string());
            state.field = MediaField::Note;
        }
        (2 | 3, "CONT" | "CONC") => {
            let new_line = line.tag == "CONT";
            match state.field {
                MediaField::File => append_optional(&mut current.file_path, line.payload, new_line),
                MediaField::Format => {
                    append_optional(&mut current.format, line.payload, new_line);
                }
                MediaField::Caption => {
                    append_optional(&mut current.caption, line.payload, new_line);
                }
                MediaField::Note => {
                    if let Some(note) = current.notes.last_mut() {
                        append_text(note, line.payload, new_line);
                    }
                }
                MediaField::None => {
                    *warning = Some(format!(
                        "line {}: {} without a preceding media field ignored",
                        line.level, line.tag
                    ));
                }
            }
        }
        _ => {
            state.slot = None;
            *warning = Some(unknown_tag_warning(line_no, &line));
        }
    }
}

fn append_optional(value: &mut Option<String>, payload: &str, new_line: bool) {
    let text = value.get_or_insert_with(String::new);
    append_text(text, payload, new_line);
}

/// Warning text for a tag the importer recognises but does not model: the
/// record keeps importing, the tag is listed for review with its payload
/// flattened (CONT newlines) and truncated to 100 characters.
fn unknown_tag_warning(line_no: usize, line: &Line<'_>) -> String {
    if line.payload.is_empty() {
        return format!(
            "Line {line_no}: Tag recognized/unsupported or ignored [{}]",
            line.tag
        );
    }
    let flat = line.payload.replace('\n', "\\n");
    let mut chars = flat.chars();
    let value: String = chars.by_ref().take(100).collect();
    if chars.next().is_some() {
        format!(
            "Line {line_no}: Tag recognized/unsupported or ignored [{} {value}…]",
            line.tag
        )
    } else {
        format!(
            "Line {line_no}: Tag recognized/unsupported or ignored [{} {value}]",
            line.tag
        )
    }
}

enum Current {
    Indi {
        rec: Box<IndiRecord>,
        event_slot: Option<usize>,
        /// Index of the person note receiving `CONT`/`CONC` lines.
        note_slot: Option<usize>,
        name_seen: bool,
        alternate_slot: Option<usize>,
        in_name: bool,
        association_slot: Option<usize>,
        famc_slot: Option<usize>,
        /// A `PEDI OTHER` is waiting for its `PHRASE`.
        famc_phrase: bool,
        media: MediaParseState,
        event: EventParseState,
    },
    Fam {
        rec: Box<FamRecord>,
        event_slot: Option<usize>,
        /// Index of the family note receiving `CONT`/`CONC` lines.
        note_slot: Option<usize>,
        media: MediaParseState,
        event: EventParseState,
    },
    Sour {
        rec: SourRecord,
        section: SourSection,
        media: MediaParseState,
        /// An empty `_DATA_DATE` is waiting for its `PHRASE`.
        data_date_phrase: bool,
        text_continuation: bool,
        note_continuation: bool,
    },
    Obj {
        xref: String,
        media: Vec<ParsedMediaRef>,
        state: MediaParseState,
    },
    Note {
        xref: String,
        body: String,
    },
    Task {
        rec: TaskParse,
        field: CustomField,
    },
    Group {
        rec: GroupParse,
        field: CustomField,
    },
    Place {
        rec: PlaceParse,
        field: CustomField,
        name_slot: Option<usize>,
        place_date_phrase: bool,
        name_date_phrase: bool,
    },
    Repo(RepositoryRecord),
    Skipped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SourSection {
    None,
    Data,
    Repository,
}

/// Level, tag and payload offset of a physical line, parsed straight from
/// bytes so lines with invalid UTF-8 are still recognised as continuations.
struct BytePrefix<'a> {
    level: u8,
    tag: &'a [u8],
    payload_start: usize,
}

fn byte_prefix(bytes: &[u8]) -> Option<BytePrefix<'_>> {
    let mut pos = 0;
    while matches!(bytes.get(pos), Some(b' ' | b'\t')) {
        pos += 1;
    }
    let level_start = pos;
    while matches!(bytes.get(pos), Some(b'0'..=b'9')) {
        pos += 1;
    }
    if level_start == pos {
        return None;
    }
    let level: u8 = std::str::from_utf8(bytes.get(level_start..pos)?)
        .ok()?
        .parse()
        .ok()?;
    while matches!(bytes.get(pos), Some(b' ' | b'\t')) {
        pos += 1;
    }
    if bytes.get(pos) == Some(&b'@') {
        pos += 1;
        let close = bytes.get(pos..)?.iter().position(|&byte| byte == b'@')?;
        pos += close + 1;
        while matches!(bytes.get(pos), Some(b' ' | b'\t')) {
            pos += 1;
        }
    }
    let tag_start = pos;
    while bytes
        .get(pos)
        .is_some_and(|byte| !byte.is_ascii_whitespace())
    {
        pos += 1;
    }
    if tag_start == pos {
        return None;
    }
    let payload_start = if pos < bytes.len() { pos + 1 } else { pos };
    Some(BytePrefix {
        level,
        tag: bytes.get(tag_start..pos)?,
        payload_start,
    })
}

/// Legacy single-byte charsets the decode fallback can use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Charset {
    Cp1251,
    Latin1,
}

impl Charset {
    /// Decodes `bytes`, replacing malformed sequences instead of failing
    /// (the final safety net of the fallback chain).
    fn decode(self, bytes: &[u8]) -> String {
        match self {
            Self::Cp1251 => {
                let (text, _, _) = encoding_rs::WINDOWS_1251.decode(bytes);
                text.into_owned()
            }
            Self::Latin1 => encoding_rs::mem::decode_latin1(bytes).into_owned(),
        }
    }
}

/// What a `1 CHAR` header line declares.
enum CharHeader {
    Utf8,
    Legacy(Charset),
    Unknown,
}

/// Maps common `1 CHAR` header values onto system charsets; unknown values
/// fall through as [`CharHeader::Unknown`] and keep the UTF-8 chain.
fn parse_char_header(payload: &str) -> CharHeader {
    match payload.trim().to_ascii_uppercase().as_str() {
        "UTF-8" | "UTF8" => CharHeader::Utf8,
        "ANSI" | "WINDOWS" | "CP1251" | "CP-1251" | "WINDOWS1251" | "WINDOWS-1251" => {
            CharHeader::Legacy(Charset::Cp1251)
        }
        "LATIN1" | "LATIN-1" | "ISO-8859-1" | "ISO8859-1" | "ANSEL" | "ASCII" => {
            CharHeader::Legacy(Charset::Latin1)
        }
        _ => CharHeader::Unknown,
    }
}

/// Streams completed records out of a GEDCOM text stream.
///
/// Yields `INDI`/`FAM` records plus the `SOUR` records that event citations
/// point at. Physical `CONC`/`CONT` lines are joined onto their base line at
/// the byte level before UTF-8 decoding; `line_no` refers to the first
/// physical line of the current logical line.
pub(crate) struct RecordReader<R: BufRead> {
    reader: R,
    line_buf: Vec<u8>,
    peeked: Option<(usize, Vec<u8>)>,
    physical_line: usize,
    line_no: usize,
    /// Active non-UTF-8 decoder: set by a legacy `1 CHAR` header or by the
    /// first UTF-8 failure, and then applied to every remaining line.
    decoder: Option<Charset>,
    current: Option<Current>,
    pending: Option<String>,
    facts: FactLookup,
    warnings: Vec<String>,
    saw_trlr: bool,
    warned_eof: bool,
    done: bool,
    /// Dialect from `HEAD.GEDC.VERS`, when the header declares one.
    source_version: Option<GedcomVersion>,
    in_header: bool,
    in_gedc: bool,
}

impl<R: BufRead> RecordReader<R> {
    pub(crate) fn new(reader: R, facts: FactLookup) -> Self {
        Self {
            reader,
            facts,
            line_buf: Vec::new(),
            peeked: None,
            physical_line: 0,
            line_no: 0,
            decoder: None,
            current: None,
            pending: None,
            warnings: Vec::new(),
            saw_trlr: false,
            warned_eof: false,
            done: false,
            source_version: None,
            in_header: false,
            in_gedc: false,
        }
    }

    pub(crate) fn source_version(&self) -> Option<GedcomVersion> {
        self.source_version
    }

    pub(crate) fn into_warnings(self) -> Vec<String> {
        self.warnings
    }

    /// Reads one physical line, stripping the line feed, a trailing carriage
    /// return and a UTF-8 byte-order mark on the very first line.
    fn read_physical(&mut self) -> std::io::Result<Option<(usize, Vec<u8>)>> {
        self.line_buf.clear();
        let read = self.reader.read_until(b'\n', &mut self.line_buf)?;
        if read == 0 {
            return Ok(None);
        }
        self.physical_line += 1;
        if self.line_buf.last() == Some(&b'\n') {
            self.line_buf.pop();
        }
        if self.line_buf.last() == Some(&b'\r') {
            self.line_buf.pop();
        }
        if self.physical_line == 1 && self.line_buf.starts_with(&[0xEF, 0xBB, 0xBF]) {
            self.line_buf.drain(..3);
        }
        Ok(Some((
            self.physical_line,
            std::mem::take(&mut self.line_buf),
        )))
    }

    /// Returns the next logical line: the base line plus every following
    /// `CONC` (append) or `CONT` (newline then append) payload at
    /// `base level + 1`, decoded as UTF-8.
    fn read_logical(&mut self) -> std::io::Result<Option<String>> {
        let first = match self.peeked.take() {
            Some(entry) => entry,
            None => match self.read_physical()? {
                Some(entry) => entry,
                None => return Ok(None),
            },
        };
        let (start_no, mut bytes) = first;
        self.line_no = start_no;
        loop {
            if self.peeked.is_none() {
                self.peeked = self.read_physical()?;
            }
            let absorb = match (&bytes, &self.peeked) {
                (base, Some((_, next))) => match (byte_prefix(base), byte_prefix(next)) {
                    (Some(base_prefix), Some(next_prefix))
                        if base_prefix.level.checked_add(1) == Some(next_prefix.level) =>
                    {
                        if next_prefix.tag == b"CONT" {
                            Some((true, next_prefix.payload_start))
                        } else if next_prefix.tag == b"CONC" {
                            Some((false, next_prefix.payload_start))
                        } else {
                            None
                        }
                    }
                    _ => None,
                },
                _ => None,
            };
            let Some((prepend_newline, payload_start)) = absorb else {
                break;
            };
            let Some((_, next_bytes)) = self.peeked.take() else {
                break;
            };
            if prepend_newline {
                bytes.push(b'\n');
            }
            if let Some(tail) = next_bytes.get(payload_start..) {
                bytes.extend_from_slice(tail);
            }
        }
        self.decode_logical(bytes).map(Some)
    }

    /// Decodes one assembled logical line: the active legacy charset when a
    /// header or an earlier failure engaged one, otherwise strict UTF-8 with
    /// a one-time fall back to Windows-1251 (Cyrillic compatibility).
    fn decode_logical(&mut self, bytes: Vec<u8>) -> std::io::Result<String> {
        if let Some(charset) = self.decoder {
            return Ok(charset.decode(&bytes));
        }
        match String::from_utf8(bytes) {
            Ok(text) => Ok(text),
            Err(error) => {
                self.decoder = Some(Charset::Cp1251);
                let message = format!(
                    "Line {}: invalid UTF-8; decoding the rest of the stream as windows-1251",
                    self.line_no
                );
                self.warnings.push(message);
                Ok(Charset::Cp1251.decode(error.as_bytes()))
            }
        }
    }

    /// Applies a `1 CHAR` header to the decode state of the stream.
    fn apply_char_header(&mut self, payload: &str) {
        match parse_char_header(payload) {
            CharHeader::Utf8 => {}
            CharHeader::Legacy(charset) => self.decoder = Some(charset),
            CharHeader::Unknown => {
                let message = format!(
                    "Line {}: unknown CHAR charset [{}]; assuming UTF-8",
                    self.line_no,
                    payload.trim()
                );
                self.warnings.push(message);
            }
        }
    }

    /// Returns the next completed `INDI`/`FAM` record, or `None` at the end
    /// of the stream.
    pub(crate) fn next_record(&mut self) -> Result<Option<Record>, GedcomError> {
        loop {
            if self.done {
                return Ok(None);
            }
            let raw = match self.pending.take() {
                Some(raw) => raw,
                None => match self.read_logical()? {
                    Some(raw) => raw,
                    None => return self.finish_at_eof(),
                },
            };

            let Some(parsed) = parse_line(&raw) else {
                if !raw.trim().is_empty() {
                    let message = format!("line {}: malformed line skipped", self.line_no);
                    self.warnings.push(message);
                }
                continue;
            };
            if parsed.level == 1 && parsed.tag == "CHAR" {
                self.apply_char_header(parsed.payload);
            }

            if parsed.level == 0 {
                if let Some(record) = self.finish_current() {
                    self.pending = Some(raw);
                    return Ok(Some(record));
                }
                self.start_record(parsed);
            } else {
                self.route_subline(parsed);
            }
        }
    }

    fn start_record(&mut self, line: Line<'_>) {
        self.in_header = line.tag == "HEAD";
        self.in_gedc = false;
        match line.tag {
            "INDI" => {
                self.current = match line.xref {
                    Some(xref) => Some(Current::Indi {
                        rec: Box::new(IndiRecord::new(xref)),
                        event_slot: None,
                        note_slot: None,
                        name_seen: false,
                        alternate_slot: None,
                        in_name: false,
                        association_slot: None,
                        famc_slot: None,
                        famc_phrase: false,
                        media: MediaParseState::default(),
                        event: EventParseState::default(),
                    }),
                    None => {
                        let message =
                            format!("line {}: INDI record without @XREF@ skipped", self.line_no);
                        self.warnings.push(message);
                        Some(Current::Skipped)
                    }
                };
            }
            "FAM" => {
                self.current = match line.xref {
                    Some(xref) => Some(Current::Fam {
                        rec: Box::new(FamRecord::new(xref)),
                        event_slot: None,
                        note_slot: None,
                        media: MediaParseState::default(),
                        event: EventParseState::default(),
                    }),
                    None => {
                        let message =
                            format!("line {}: FAM record without @XREF@ skipped", self.line_no);
                        self.warnings.push(message);
                        Some(Current::Skipped)
                    }
                };
            }
            "SOUR" => {
                self.current = match line.xref {
                    Some(xref) => Some(Current::Sour {
                        rec: SourRecord::new(xref),
                        section: SourSection::None,
                        media: MediaParseState::default(),
                        data_date_phrase: false,
                        text_continuation: false,
                        note_continuation: false,
                    }),
                    None => {
                        let message =
                            format!("line {}: SOUR record without @XREF@ skipped", self.line_no);
                        self.warnings.push(message);
                        Some(Current::Skipped)
                    }
                };
            }
            "REPO" => {
                self.current = match line.xref {
                    Some(xref) => Some(Current::Repo(RepositoryRecord::new(xref))),
                    None => {
                        let message =
                            format!("line {}: REPO record without @XREF@ skipped", self.line_no);
                        self.warnings.push(message);
                        Some(Current::Skipped)
                    }
                };
            }
            "OBJE" => {
                self.current = match line.xref {
                    Some(xref) => {
                        let media = vec![ParsedMediaRef::Inline(ParsedMedia::default())];
                        Some(Current::Obj {
                            xref: xref.to_string(),
                            media,
                            state: MediaParseState {
                                slot: Some(0),
                                field: MediaField::None,
                            },
                        })
                    }
                    None => {
                        let message =
                            format!("line {}: OBJE record without @XREF@ skipped", self.line_no);
                        self.warnings.push(message);
                        Some(Current::Skipped)
                    }
                };
            }
            "NOTE" | "SNOTE" => {
                self.current = match line.xref {
                    Some(xref) => Some(Current::Note {
                        xref: xref.to_string(),
                        body: line.payload.to_string(),
                    }),
                    None => {
                        let message = format!(
                            "line {}: {} record without @XREF@ skipped",
                            self.line_no, line.tag
                        );
                        self.warnings.push(message);
                        Some(Current::Skipped)
                    }
                };
            }
            "_TASK" => {
                self.current = match line.xref {
                    Some(xref) => Some(Current::Task {
                        rec: TaskParse {
                            xref: xref.to_string(),
                            ..TaskParse::default()
                        },
                        field: CustomField::None,
                    }),
                    None => Some(Current::Skipped),
                };
            }
            "_GROUP" => {
                self.current = match line.xref {
                    Some(xref) => Some(Current::Group {
                        rec: GroupParse {
                            xref: xref.to_string(),
                            ..GroupParse::default()
                        },
                        field: CustomField::None,
                    }),
                    None => Some(Current::Skipped),
                };
            }
            "_PLACE" => {
                self.current = match line.xref {
                    Some(xref) => Some(Current::Place {
                        rec: PlaceParse {
                            xref: xref.to_string(),
                            ..PlaceParse::default()
                        },
                        field: CustomField::None,
                        name_slot: None,
                        place_date_phrase: false,
                        name_date_phrase: false,
                    }),
                    None => Some(Current::Skipped),
                };
            }
            "TRLR" => {
                self.saw_trlr = true;
                self.done = true;
                self.current = None;
            }
            _ => {
                // OBJE, NOTE, ...: list the tag once and skip the whole
                // block. HEAD/SUBM/REPO/SUBN are known structure that the
                // importer simply does not need, so they stay silent.
                if !matches!(line.tag, "HEAD" | "SUBM" | "REPO" | "SUBN") {
                    let message = unknown_tag_warning(self.line_no, &line);
                    self.warnings.push(message);
                }
                self.current = Some(Current::Skipped);
            }
        }
    }

    fn route_subline(&mut self, line: Line<'_>) {
        let line_no = self.line_no;
        if self.in_header {
            match (line.level, line.tag) {
                (1, "GEDC") => self.in_gedc = true,
                (2, "VERS") if self.in_gedc => {
                    self.source_version = GedcomVersion::from_gedc_vers(line.payload);
                    self.in_gedc = false;
                }
                (1, _) => self.in_gedc = false,
                _ => {}
            }
            return;
        }
        let mut warning: Option<String> = None;
        match &mut self.current {
            None | Some(Current::Skipped) => {}
            Some(Current::Sour {
                rec,
                section,
                media,
                data_date_phrase,
                text_continuation,
                note_continuation,
            }) => {
                if line.level == 1 {
                    *media = MediaParseState::default();
                    *data_date_phrase = false;
                    *text_continuation = false;
                    *note_continuation = false;
                    match line.tag {
                        "TITL" => rec.title = line.payload.to_string(),
                        "AUTH" => rec.author = optional_payload(line.payload),
                        "PUBL" => rec.publication = optional_payload(line.payload),
                        "ABBR" => rec.abbreviation = optional_payload(line.payload),
                        "NOTE" => {
                            rec.note = Some(line.payload.to_string());
                            *note_continuation = true;
                        }
                        "TEXT" => {
                            rec.data_text = optional_payload(line.payload);
                            *text_continuation = true;
                        }
                        "_DATA_DATE" => {
                            rec.data_date = optional_payload(line.payload)
                                .map(|value| normalize_date_text(&value));
                            *data_date_phrase = true;
                        }
                        "DATA" => *section = SourSection::Data,
                        "OBJE" => {
                            start_media(&mut rec.media, media, line.payload, line_no, &mut warning);
                        }
                        "_TASK" => {
                            if is_pointer(line.payload) {
                                rec.tasks.push(line.payload.trim().to_string());
                            }
                        }
                        "REPO" => {
                            if is_pointer(line.payload) {
                                rec.repositories.push(RepositoryRef {
                                    xref: line.payload.to_string(),
                                    call_number: None,
                                    media_type: None,
                                });
                                *section = SourSection::Repository;
                            } else {
                                *section = SourSection::None;
                                warning =
                                    Some(format!("line {line_no}: REPO without pointer ignored"));
                            }
                        }
                        "CONT" => {
                            let continuation = line.payload.to_string();
                            rec.note = match rec.note.take() {
                                Some(existing) => Some(format!("{existing}\n{continuation}")),
                                None => Some(continuation),
                            };
                        }
                        _ => warning = Some(unknown_tag_warning(line_no, &line)),
                    }
                    if line.tag != "DATA" && line.tag != "REPO" {
                        *section = SourSection::None;
                    }
                } else if media.slot.is_some() {
                    media_child(&mut rec.media, media, line, line_no, 1, &mut warning);
                } else if line.level == 2 {
                    if line.tag != "CONT" && line.tag != "CONC" {
                        *text_continuation = false;
                        *note_continuation = false;
                    }
                    if line.tag == "PHRASE" && *data_date_phrase {
                        if rec.data_date.is_none() {
                            rec.data_date = Some(format!("({})", line.payload.trim()));
                        }
                        *data_date_phrase = false;
                    } else if line.tag == "CONT" || line.tag == "CONC" {
                        let new_line = line.tag == "CONT";
                        if *text_continuation {
                            if let Some(text) = rec.data_text.as_mut() {
                                append_text(text, line.payload, new_line);
                            }
                        } else if *note_continuation {
                            if let Some(note) = rec.note.as_mut() {
                                append_text(note, line.payload, new_line);
                            }
                        } else {
                            warning = Some(unknown_tag_warning(line_no, &line));
                        }
                    } else {
                        match *section {
                            SourSection::Data => match line.tag {
                                "DATE" => {
                                    rec.data_date = optional_payload(line.payload)
                                        .map(|value| normalize_date_text(&value));
                                }
                                "TEXT" => rec.data_text = optional_payload(line.payload),
                                "EVEN" | "AGNC" => {}
                                _ => warning = Some(unknown_tag_warning(line_no, &line)),
                            },
                            SourSection::Repository => match rec.repositories.last_mut() {
                                Some(repository) => match line.tag {
                                    "CALN" => {
                                        repository.call_number = optional_payload(line.payload);
                                    }
                                    "MEDI" | "_MEDI" => {
                                        repository.media_type = normalize_media_enum(line.payload);
                                    }
                                    _ => warning = Some(unknown_tag_warning(line_no, &line)),
                                },
                                None => warning = Some(unknown_tag_warning(line_no, &line)),
                            },
                            SourSection::None => {
                                warning = Some(unknown_tag_warning(line_no, &line));
                            }
                        }
                    }
                } else if line.level == 3 {
                    match *section {
                        SourSection::Repository => match rec.repositories.last_mut() {
                            Some(repository) => match line.tag {
                                "MEDI" | "_MEDI" => {
                                    repository.media_type = normalize_media_enum(line.payload);
                                }
                                "PHRASE" => {
                                    if let Some(value) = optional_payload(line.payload) {
                                        repository.media_type = Some(value);
                                    }
                                }
                                _ => warning = Some(unknown_tag_warning(line_no, &line)),
                            },
                            None => warning = Some(unknown_tag_warning(line_no, &line)),
                        },
                        SourSection::Data => match line.tag {
                            "DATE" => {
                                rec.data_date = optional_payload(line.payload)
                                    .map(|value| normalize_date_text(&value));
                            }
                            "PHRASE" => {
                                if rec.data_date.is_none() {
                                    rec.data_date = Some(format!("({})", line.payload.trim()));
                                }
                                *data_date_phrase = false;
                            }
                            "PLAC" => {}
                            _ => warning = Some(unknown_tag_warning(line_no, &line)),
                        },
                        SourSection::None => warning = Some(unknown_tag_warning(line_no, &line)),
                    }
                } else if line.level == 4
                    && *section == SourSection::Repository
                    && line.tag == "PHRASE"
                {
                    if let Some(repository) = rec.repositories.last_mut()
                        && let Some(value) = optional_payload(line.payload)
                    {
                        repository.media_type = Some(value);
                    }
                } else {
                    warning = Some(unknown_tag_warning(line_no, &line));
                }
            }
            Some(Current::Obj { media, state, .. }) => {
                if state.slot.is_some() {
                    media_child(media, state, line, line_no, 0, &mut warning);
                } else {
                    warning = Some(unknown_tag_warning(line_no, &line));
                }
            }
            Some(Current::Note { body, .. }) => match (line.level, line.tag) {
                (1, "CONT") => append_text(body, line.payload, true),
                (1, "CONC") => append_text(body, line.payload, false),
                (1, "MIME" | "LANG" | "TRAN") => {}
                _ => warning = Some(unknown_tag_warning(line_no, &line)),
            },
            Some(Current::Task { rec, field }) => match (line.level, line.tag) {
                (1, "TITL") => {
                    rec.title = line.payload.to_string();
                    *field = CustomField::Title;
                }
                (1, "NOTE") => {
                    rec.description = line.payload.to_string();
                    *field = CustomField::Note;
                }
                (1, "_STATUS") => rec.status = line.payload.trim().to_ascii_lowercase(),
                (1, "_PRIO") => rec.priority = line.payload.trim().parse().ok(),
                (1, "_FOLDER") => rec.folder = line.payload.to_string(),
                (1, "_DUE") => rec.due_date = line.payload.to_string(),
                (1, "_DONE") => rec.completed_at = line.payload.to_string(),
                (2, "CONT") | (2, "CONC") => match *field {
                    CustomField::Title => {
                        append_text(&mut rec.title, line.payload, line.tag == "CONT")
                    }
                    CustomField::Note => {
                        append_text(&mut rec.description, line.payload, line.tag == "CONT")
                    }
                    _ => {}
                },
                _ => warning = Some(unknown_tag_warning(line_no, &line)),
            },
            Some(Current::Group { rec, field }) => match (line.level, line.tag) {
                (1, "NAME") => {
                    rec.name = line.payload.to_string();
                    *field = CustomField::Name;
                }
                (1, "NOTE") => {
                    rec.description = line.payload.to_string();
                    *field = CustomField::Note;
                }
                (1, "_MEMBER") => {
                    if is_pointer(line.payload) {
                        rec.members.push(line.payload.trim().to_string());
                    }
                }
                (2, "CONT") | (2, "CONC") => match *field {
                    CustomField::Name => {
                        append_text(&mut rec.name, line.payload, line.tag == "CONT")
                    }
                    CustomField::Note => {
                        append_text(&mut rec.description, line.payload, line.tag == "CONT")
                    }
                    _ => {}
                },
                _ => warning = Some(unknown_tag_warning(line_no, &line)),
            },
            Some(Current::Place {
                rec,
                field,
                name_slot,
                place_date_phrase,
                name_date_phrase,
            }) => {
                if line.level == 1 {
                    *place_date_phrase = false;
                    if line.tag != "_ALT_NAME" {
                        *name_slot = None;
                        *name_date_phrase = false;
                    }
                }
                match (line.level, line.tag) {
                    (1, "NAME") => {
                        rec.name = line.payload.to_string();
                        *field = CustomField::Name;
                    }
                    (1, "NOTE") => {
                        rec.notes.push(line.payload.to_string());
                        *field = CustomField::Note;
                    }
                    (1, "_TYPE") => rec.place_type = optional_payload(line.payload),
                    (1, "_ENCLOSED_BY") => {
                        if is_pointer(line.payload) {
                            rec.parent = Some(line.payload.trim().to_string());
                        } else {
                            warning = Some(format!(
                                "line {line_no}: _ENCLOSED_BY without pointer ignored"
                            ));
                        }
                    }
                    (1, "_DATE") => {
                        rec.date =
                            optional_payload(line.payload).map(|value| normalize_date_text(&value));
                        *place_date_phrase = true;
                    }
                    (2, "PHRASE") if *place_date_phrase => {
                        if rec.date.is_none() {
                            rec.date = Some(format!("({})", line.payload.trim()));
                        }
                        *place_date_phrase = false;
                    }
                    (1, "_ALT_NAME") => {
                        rec.alternate_names.push(ParsedPlaceName {
                            name: line.payload.to_string(),
                            ..ParsedPlaceName::default()
                        });
                        *name_slot = Some(rec.alternate_names.len() - 1);
                        *name_date_phrase = false;
                        *field = CustomField::PlaceName;
                    }
                    (2, "_TYPE") => {
                        if let Some(slot) = *name_slot
                            && let Some(name) = rec.alternate_names.get_mut(slot)
                        {
                            name.name_type = optional_payload(line.payload);
                        }
                    }
                    (2, "_DATE") => {
                        if let Some(slot) = *name_slot
                            && let Some(name) = rec.alternate_names.get_mut(slot)
                        {
                            name.date = optional_payload(line.payload)
                                .map(|value| normalize_date_text(&value));
                            *name_date_phrase = true;
                        }
                    }
                    (3, "PHRASE") if *name_date_phrase => {
                        if let Some(slot) = *name_slot
                            && let Some(name) = rec.alternate_names.get_mut(slot)
                            && name.date.is_none()
                        {
                            name.date = Some(format!("({})", line.payload.trim()));
                        }
                        *name_date_phrase = false;
                    }
                    (2, "_LANG") => {
                        if let Some(slot) = *name_slot
                            && let Some(name) = rec.alternate_names.get_mut(slot)
                        {
                            name.language = optional_payload(line.payload);
                        }
                    }
                    (1, "OBJE") => {
                        if is_pointer(line.payload) {
                            rec.media.push(line.payload.trim().to_string());
                        }
                    }
                    (1, "_TASK") => {
                        if is_pointer(line.payload) {
                            rec.tasks.push(line.payload.trim().to_string());
                        }
                    }
                    (1, "_LATI") => rec.latitude = parse_latitude(line.payload),
                    (1, "_LONG") => rec.longitude = parse_longitude(line.payload),
                    (2, "CONT") | (2, "CONC") => match *field {
                        CustomField::Note => {
                            if let Some(note) = rec.notes.last_mut() {
                                append_text(note, line.payload, line.tag == "CONT");
                            }
                        }
                        CustomField::PlaceName => {
                            if let Some(slot) = *name_slot
                                && let Some(name) = rec.alternate_names.get_mut(slot)
                            {
                                append_text(&mut name.name, line.payload, line.tag == "CONT");
                            }
                        }
                        _ => {}
                    },
                    _ => warning = Some(unknown_tag_warning(line_no, &line)),
                }
            }
            Some(Current::Repo(repo)) => {
                if line.level == 1 {
                    match line.tag {
                        "NAME" => repo.name = line.payload.to_string(),
                        "ADDR" => repo.address = optional_payload(line.payload),
                        "EMAIL" => set_repository_contact(
                            &mut repo.email,
                            line.payload,
                            "EMAIL",
                            line_no,
                            &mut warning,
                        ),
                        "WWW" => set_repository_contact(
                            &mut repo.web,
                            line.payload,
                            "WWW",
                            line_no,
                            &mut warning,
                        ),
                        "_TYPE" | "TYPE" => {
                            if repo.repository_type.is_none() {
                                repo.repository_type = optional_payload(line.payload);
                            }
                        }
                        "NOTE" => repo.note = Some(line.payload.to_string()),
                        "CONT" => {
                            let continuation = line.payload.to_string();
                            repo.note = match repo.note.take() {
                                Some(existing) => Some(format!("{existing}\n{continuation}")),
                                None => Some(continuation),
                            };
                        }
                        "PHON" | "FAX" => {}
                        _ => warning = Some(unknown_tag_warning(line_no, &line)),
                    }
                } else if line.level == 2 {
                    match line.tag {
                        "EMAIL" => set_repository_contact(
                            &mut repo.email,
                            line.payload,
                            "EMAIL",
                            line_no,
                            &mut warning,
                        ),
                        "WWW" => set_repository_contact(
                            &mut repo.web,
                            line.payload,
                            "WWW",
                            line_no,
                            &mut warning,
                        ),
                        "ADR1" | "ADR2" | "CITY" | "STAE" | "POST" | "CTRY" => {
                            let text = line.payload.trim();
                            if !text.is_empty() {
                                match &mut repo.address {
                                    Some(address) => {
                                        address.push('\n');
                                        address.push_str(text);
                                    }
                                    None => repo.address = Some(text.to_string()),
                                }
                            }
                        }
                        _ => warning = Some(unknown_tag_warning(line_no, &line)),
                    }
                }
            }
            Some(Current::Indi {
                rec,
                event_slot,
                note_slot,
                name_seen,
                alternate_slot,
                in_name,
                association_slot,
                famc_slot,
                famc_phrase,
                media,
                event,
            }) => {
                if line.level == 1 {
                    *event_slot = None;
                    *note_slot = None;
                    *association_slot = None;
                    *famc_slot = None;
                    *famc_phrase = false;
                    *media = MediaParseState::default();
                    *event = EventParseState::default();
                    *in_name = line.tag == "NAME";
                    match line.tag {
                        "NAME" => {
                            let (given_name, surname) = parse_name(line.payload);
                            if !*name_seen {
                                rec.given_name = given_name;
                                rec.surname = surname;
                                *name_seen = true;
                                *alternate_slot = None;
                            } else {
                                rec.alternate_names.push(ParsedAlternateName {
                                    name_type: None,
                                    prefix: String::new(),
                                    given_name,
                                    middle_name: String::new(),
                                    surname,
                                    suffix: String::new(),
                                    nickname: String::new(),
                                });
                                *alternate_slot = Some(rec.alternate_names.len() - 1);
                            }
                        }
                        "SEX" => rec.gender = normalize_gender(line.payload),
                        "RESN" => rec.private = !line.payload.trim().is_empty(),
                        "FAMC" => {
                            if is_pointer(line.payload) {
                                rec.famc.push(ParsedFamc {
                                    xref: line.payload.trim().to_string(),
                                    pedigree: None,
                                });
                                *famc_slot = Some(rec.famc.len() - 1);
                            } else {
                                warning =
                                    Some(format!("line {line_no}: FAMC without pointer ignored"));
                            }
                        }
                        "FAMS" => push_pointer(&mut rec.fams, line, "FAMS", line_no, &mut warning),
                        "ASSO" => {
                            if is_pointer(line.payload) {
                                rec.associations.push(ParsedAssociation {
                                    xref: line.payload.trim().to_string(),
                                    relationship: "Associate".to_string(),
                                });
                                *association_slot = Some(rec.associations.len() - 1);
                            } else {
                                warning =
                                    Some(format!("line {line_no}: ASSO without pointer ignored"));
                            }
                        }
                        "OBJE" => {
                            start_media(&mut rec.media, media, line.payload, line_no, &mut warning);
                        }
                        "_TASK" => {
                            if is_pointer(line.payload) {
                                rec.tasks.push(line.payload.trim().to_string());
                            }
                        }
                        "NOTE" => {
                            rec.notes.push(line.payload.to_string());
                            *note_slot = Some(rec.notes.len() - 1);
                        }
                        other => {
                            if let Some(fact) = self.facts.by_tag(other, FactScope::Person) {
                                rec.events.push(ParsedEvent {
                                    event_type: fact.key.to_string(),
                                    date: None,
                                    place: None,
                                    latitude: None,
                                    longitude: None,
                                    description: optional_payload(line.payload),
                                    private: false,
                                    temple: None,
                                    lds_status: None,
                                    sealing_family_xref: None,
                                    participants: Vec::new(),
                                    source_refs: Vec::new(),
                                    notes: Vec::new(),
                                    media: Vec::new(),
                                    associations: Vec::new(),
                                    tasks: Vec::new(),
                                });
                                *event_slot = Some(rec.events.len() - 1);
                            } else {
                                warning = Some(unknown_tag_warning(line_no, &line));
                            }
                        }
                    }
                } else if media.slot.is_some() {
                    media_child(&mut rec.media, media, line, line_no, 1, &mut warning);
                } else if let Some(slot) = *note_slot {
                    match line.tag {
                        "CONT" => append_note(&mut rec.notes, slot, line.payload, true),
                        "CONC" => append_note(&mut rec.notes, slot, line.payload, false),
                        _ => {
                            *note_slot = None;
                            warning = Some(unknown_tag_warning(line_no, &line));
                        }
                    }
                } else if let Some(slot) = *association_slot {
                    let relationship = rec.associations.get_mut(slot);
                    match (line.level, line.tag, relationship) {
                        (2, "RELA" | "ROLE", Some(association)) => {
                            association.relationship = if line.tag == "ROLE" {
                                association_role_label(line.payload)
                            } else {
                                line.payload.trim().to_string()
                            };
                        }
                        (3, "PHRASE", Some(association)) => {
                            association.relationship = line.payload.trim().to_string();
                        }
                        (3, "CONT", Some(association)) => {
                            append_text(&mut association.relationship, line.payload, true);
                        }
                        (3, "CONC", Some(association)) => {
                            append_text(&mut association.relationship, line.payload, false);
                        }
                        _ => {
                            *association_slot = None;
                            warning = Some(unknown_tag_warning(line_no, &line));
                        }
                    }
                } else if let Some(slot) = *famc_slot {
                    match (line.level, line.tag) {
                        (2, "PEDI") => {
                            if line.payload.trim().eq_ignore_ascii_case("OTHER") {
                                *famc_phrase = true;
                            } else {
                                *famc_phrase = false;
                                match Pedigree::from_gedcom(line.payload) {
                                    Some(pedigree) => {
                                        if let Some(link) = rec.famc.get_mut(slot) {
                                            link.pedigree = Some(pedigree);
                                        }
                                    }
                                    None => {
                                        warning = Some(format!(
                                            "line {line_no}: unknown PEDI value {}",
                                            line.payload.trim()
                                        ));
                                    }
                                }
                            }
                        }
                        (3, "PHRASE") if *famc_phrase => {
                            *famc_phrase = false;
                            match Pedigree::from_gedcom(line.payload) {
                                Some(pedigree) => {
                                    if let Some(link) = rec.famc.get_mut(slot) {
                                        link.pedigree = Some(pedigree);
                                    }
                                }
                                None => {
                                    warning = Some(format!(
                                        "line {line_no}: unsupported PEDI phrase {}",
                                        line.payload.trim()
                                    ));
                                }
                            }
                        }
                        (2, "STAT") => {}
                        _ => {
                            *famc_slot = None;
                            *famc_phrase = false;
                            warning = Some(unknown_tag_warning(line_no, &line));
                        }
                    }
                } else if event_slot.is_none() {
                    // Name-part children of `1 NAME` (GIVN/SURN/_MIDN/_PGVN…)
                    // land here because events are closed by the level-1 line.
                    if !*in_name {
                        warning = Some(unknown_tag_warning(line_no, &line));
                    } else {
                        match alternate_slot {
                            Some(slot) => {
                                if let Some(name) = rec.alternate_names.get_mut(*slot) {
                                    if line.level == 3 && line.tag == "PHRASE" {
                                        name.name_type = optional_payload(line.payload);
                                    } else {
                                        match line.tag {
                                            "NPFX" => name.prefix = line.payload.to_string(),
                                            "NSFX" => name.suffix = line.payload.to_string(),
                                            "GIVN" => name.given_name = line.payload.to_string(),
                                            "SURN" => name.surname = line.payload.to_string(),
                                            "_MIDN" => name.middle_name = line.payload.to_string(),
                                            "_PGVN" | "NICK" => {
                                                name.nickname = line.payload.to_string()
                                            }
                                            "TYPE" => {
                                                name.name_type = optional_payload(line.payload)
                                                    .map(|value| normalize_name_type(&value));
                                            }
                                            _ => {
                                                warning = Some(unknown_tag_warning(line_no, &line));
                                            }
                                        }
                                    }
                                } else {
                                    warning = Some(unknown_tag_warning(line_no, &line));
                                }
                            }
                            None => match line.tag {
                                "NPFX" => rec.name_prefix = line.payload.to_string(),
                                "NSFX" => rec.name_suffix = line.payload.to_string(),
                                "GIVN" => rec.given_name = line.payload.to_string(),
                                "SURN" => rec.surname = line.payload.to_string(),
                                "_MIDN" => rec.middle_name = line.payload.to_string(),
                                "_PGVN" | "NICK" => rec.nickname = line.payload.to_string(),
                                "TYPE" | "PHRASE" => {}
                                _ => warning = Some(unknown_tag_warning(line_no, &line)),
                            },
                        }
                    }
                } else if let Some(slot) = event_slot {
                    fill_event(&mut rec.events, *slot, line, line_no, event, &mut warning);
                }
            }
            Some(Current::Fam {
                rec,
                event_slot,
                note_slot,
                media,
                event,
            }) => {
                if line.level == 1 {
                    *event_slot = None;
                    *note_slot = None;
                    *media = MediaParseState::default();
                    *event = EventParseState::default();
                    match line.tag {
                        "HUSB" => {
                            rec.husband = optional_pointer(line, "HUSB", line_no, &mut warning)
                        }
                        "WIFE" => rec.wife = optional_pointer(line, "WIFE", line_no, &mut warning),
                        "CHIL" => {
                            push_pointer(&mut rec.children, line, "CHIL", line_no, &mut warning)
                        }
                        "OBJE" => {
                            start_media(&mut rec.media, media, line.payload, line_no, &mut warning);
                        }
                        "_TASK" => {
                            if is_pointer(line.payload) {
                                rec.tasks.push(line.payload.trim().to_string());
                            }
                        }
                        "NOTE" => {
                            rec.notes.push(line.payload.to_string());
                            *note_slot = Some(rec.notes.len() - 1);
                        }
                        other => {
                            if let Some(fact) = self.facts.by_tag(other, FactScope::Family) {
                                rec.events.push(ParsedEvent {
                                    event_type: fact.key.to_string(),
                                    date: None,
                                    place: None,
                                    latitude: None,
                                    longitude: None,
                                    description: optional_payload(line.payload),
                                    private: false,
                                    temple: None,
                                    lds_status: None,
                                    sealing_family_xref: None,
                                    participants: Vec::new(),
                                    source_refs: Vec::new(),
                                    notes: Vec::new(),
                                    media: Vec::new(),
                                    associations: Vec::new(),
                                    tasks: Vec::new(),
                                });
                                *event_slot = Some(rec.events.len() - 1);
                            } else {
                                warning = Some(unknown_tag_warning(line_no, &line));
                            }
                        }
                    }
                } else if let Some(slot) = *note_slot {
                    match line.tag {
                        "CONT" => append_note(&mut rec.notes, slot, line.payload, true),
                        "CONC" => append_note(&mut rec.notes, slot, line.payload, false),
                        _ => {
                            *note_slot = None;
                            warning = Some(unknown_tag_warning(line_no, &line));
                        }
                    }
                } else if event_slot.is_none() {
                    // Children of an unknown level-1 tag (REFN/TYPE…).
                    warning = Some(unknown_tag_warning(line_no, &line));
                } else if let Some(slot) = event_slot {
                    fill_event(&mut rec.events, *slot, line, line_no, event, &mut warning);
                }
            }
        }
        if let Some(message) = warning {
            self.warnings.push(message);
        }
    }

    fn finish_current(&mut self) -> Option<Record> {
        match self.current.take() {
            Some(Current::Indi { rec, .. }) => Some(Record::Indi(*rec)),
            Some(Current::Fam { rec, .. }) => Some(Record::Fam(*rec)),
            Some(Current::Sour { rec, .. }) => Some(Record::Sour(rec)),
            Some(Current::Obj { xref, media, .. }) => {
                let media = media
                    .into_iter()
                    .filter_map(|media| match media {
                        ParsedMediaRef::Inline(media) => Some(media),
                        ParsedMediaRef::Pointer(_) => None,
                    })
                    .collect();
                Some(Record::Media(MediaRecordParse { xref, media }))
            }
            Some(Current::Repo(repo)) => Some(Record::Repo(repo)),
            Some(Current::Note { xref, body }) => {
                Some(Record::Note(NoteRecordParse { xref, body }))
            }
            Some(Current::Task { rec, .. }) => Some(Record::Task(rec)),
            Some(Current::Group { rec, .. }) => Some(Record::Group(rec)),
            Some(Current::Place { rec, .. }) => Some(Record::Place(rec)),
            Some(Current::Skipped) | None => None,
        }
    }

    fn finish_at_eof(&mut self) -> Result<Option<Record>, GedcomError> {
        if !self.saw_trlr && !self.warned_eof {
            self.warned_eof = true;
            let message = "missing 0 TRLR terminator".to_string();
            self.warnings.push(message);
        }
        match self.finish_current() {
            Some(record) => Ok(Some(record)),
            None => {
                self.done = true;
                Ok(None)
            }
        }
    }
}

fn push_pointer(
    target: &mut Vec<String>,
    line: Line<'_>,
    tag: &str,
    line_no: usize,
    warning: &mut Option<String>,
) {
    if line.payload.is_empty() {
        *warning = Some(format!("line {line_no}: {tag} without pointer ignored"));
    } else {
        target.push(line.payload.to_string());
    }
}

fn optional_pointer(
    line: Line<'_>,
    tag: &str,
    line_no: usize,
    warning: &mut Option<String>,
) -> Option<String> {
    if line.payload.is_empty() {
        *warning = Some(format!("line {line_no}: {tag} without pointer ignored"));
        None
    } else {
        Some(line.payload.to_string())
    }
}

fn fill_event(
    events: &mut [ParsedEvent],
    slot: usize,
    line: Line<'_>,
    line_no: usize,
    state: &mut EventParseState,
    warning: &mut Option<String>,
) {
    let EventParseState {
        media,
        association,
        date_phrase,
    } = state;
    let Some(event) = events.get_mut(slot) else {
        return;
    };
    if *date_phrase {
        if line.level == 3 && line.tag == "PHRASE" {
            if event.date.is_none() {
                event.date = Some(format!("({})", line.payload.trim()));
            }
            *date_phrase = false;
            return;
        }
        *date_phrase = false;
    }
    if line.level == 2 && line.tag == "ASSO" {
        if is_pointer(line.payload) {
            event.associations.push(ParsedAssociation {
                xref: line.payload.trim().to_string(),
                relationship: "Associate".to_string(),
            });
            *association = Some(event.associations.len() - 1);
        } else {
            *warning = Some(format!("line {line_no}: ASSO without pointer ignored"));
        }
        return;
    }
    if line.level == 2 && line.tag != "ASSO" {
        *association = None;
    }
    if association.is_some() && line.level >= 3 {
        let slot = association.unwrap_or(0);
        let Some(assoc) = event.associations.get_mut(slot) else {
            *association = None;
            return;
        };
        match (line.level, line.tag) {
            (3, "RELA" | "ROLE") => {
                assoc.relationship = if line.tag == "ROLE" {
                    association_role_label(line.payload)
                } else {
                    line.payload.trim().to_string()
                };
            }
            (4, "PHRASE") => {
                assoc.relationship = line.payload.trim().to_string();
            }
            (4, "CONT") => append_text(&mut assoc.relationship, line.payload, true),
            (4, "CONC") => append_text(&mut assoc.relationship, line.payload, false),
            _ => {
                *association = None;
                *warning = Some(unknown_tag_warning(line_no, &line));
            }
        }
        return;
    }
    if line.level == 2 && line.tag == "_TASK" {
        if is_pointer(line.payload) {
            event.tasks.push(line.payload.trim().to_string());
        }
        return;
    }
    if line.level == 2 && line.tag == "OBJE" {
        start_media(&mut event.media, media, line.payload, line_no, warning);
        return;
    }
    if media.slot.is_some() {
        media_child(&mut event.media, media, line, line_no, 2, warning);
        return;
    }
    match line.level {
        2 => match line.tag {
            "DATE" => {
                event.date =
                    optional_payload(line.payload).map(|value| normalize_date_text(&value));
                *date_phrase = true;
            }
            "PLAC" => event.place = optional_payload(line.payload),
            "TEMP" => {
                if LdsOrdinanceKind::from_event_type(&event.event_type).is_some() {
                    event.temple = optional_payload(line.payload.trim());
                } else {
                    *warning = Some(unknown_tag_warning(line_no, &line));
                }
            }
            "STAT" => {
                if LdsOrdinanceKind::from_event_type(&event.event_type).is_some() {
                    event.lds_status = optional_payload(line.payload.trim());
                } else {
                    *warning = Some(unknown_tag_warning(line_no, &line));
                }
            }
            "FAMC" => {
                if event.event_type == LdsOrdinanceKind::SealingChild.event_type() {
                    if is_pointer(line.payload) {
                        event.sealing_family_xref = Some(line.payload.trim().to_string());
                    } else {
                        *warning = Some(format!("line {line_no}: FAMC without pointer ignored"));
                    }
                } else {
                    *warning = Some(unknown_tag_warning(line_no, &line));
                }
            }
            "NOTE" => event.notes.push(line.payload.to_string()),
            "_PRIV" => {
                event.private = !matches!(
                    line.payload.trim().to_ascii_uppercase().as_str(),
                    "" | "N" | "NO" | "0" | "FALSE"
                );
            }
            "_WITN" => {
                if is_pointer(line.payload) {
                    event.participants.push(ParsedParticipant {
                        xref: line.payload.trim().to_string(),
                        role: None,
                    });
                } else {
                    *warning = Some(format!("line {line_no}: _WITN without pointer ignored"));
                }
            }
            "SOUR" => {
                let mut source = SourceRef {
                    xref: None,
                    text: None,
                    page: None,
                    quality: None,
                    notes: Vec::new(),
                    media: Vec::new(),
                    tasks: Vec::new(),
                    media_type: None,
                    data_date: None,
                    data_text: None,
                };
                if is_pointer(line.payload) {
                    source.xref = Some(line.payload.to_string());
                } else if !line.payload.is_empty() {
                    source.text = Some(line.payload.to_string());
                } else {
                    *warning = Some(format!(
                        "line {line_no}: SOUR without pointer or text ignored"
                    ));
                    return;
                }
                event.source_refs.push(source);
            }
            _ => *warning = Some(unknown_tag_warning(line_no, &line)),
        },
        3 => match line.tag {
            "DATA" | "MAP" => {}
            "CONT" | "CONC" => {
                let new_line = line.tag == "CONT";
                if let Some(note) = event.notes.last_mut() {
                    if note.is_empty() {
                        note.push_str(line.payload);
                    } else {
                        if new_line {
                            note.push('\n');
                        }
                        note.push_str(line.payload);
                    }
                } else {
                    *warning = Some(format!(
                        "line {line_no}: {} without a preceding NOTE ignored",
                        line.tag
                    ));
                }
            }
            "_ROLE" => {
                if let Some(participant) = event.participants.last_mut() {
                    participant.role = optional_payload(line.payload);
                } else {
                    *warning = Some(format!(
                        "line {line_no}: _ROLE without a preceding _WITN ignored"
                    ));
                }
            }
            "OBJE" => {
                if let Some(source) = event.source_refs.last_mut() {
                    if is_pointer(line.payload) {
                        source.media.push(line.payload.trim().to_string());
                    } else {
                        *warning = Some(format!(
                            "line {line_no}: citation OBJE without pointer ignored"
                        ));
                    }
                } else {
                    *warning = Some(format!(
                        "line {line_no}: OBJE without a preceding SOUR ignored"
                    ));
                }
            }
            "_TASK" => {
                if let Some(source) = event.source_refs.last_mut() {
                    if is_pointer(line.payload) {
                        source.tasks.push(line.payload.trim().to_string());
                    }
                } else {
                    *warning = Some(format!(
                        "line {line_no}: _TASK without a preceding SOUR ignored"
                    ));
                }
            }
            "PAGE" | "QUAY" | "NOTE" | "MEDI" | "_MEDI" => {
                if let Some(source) = event.source_refs.last_mut() {
                    match line.tag {
                        "PAGE" => source.page = optional_payload(line.payload),
                        "QUAY" => source.quality = optional_payload(line.payload),
                        "NOTE" => source.notes.push(line.payload.to_string()),
                        _ => source.media_type = normalize_media_enum(line.payload),
                    }
                } else {
                    *warning = Some(format!(
                        "line {line_no}: {} without a preceding SOUR ignored",
                        line.tag
                    ));
                }
            }
            _ => *warning = Some(unknown_tag_warning(line_no, &line)),
        },
        4 => match line.tag {
            "CONT" | "CONC" => {
                let new_line = line.tag == "CONT";
                if let Some(note) = event
                    .source_refs
                    .last_mut()
                    .and_then(|source| source.notes.last_mut())
                {
                    if note.is_empty() {
                        note.push_str(line.payload);
                    } else {
                        if new_line {
                            note.push('\n');
                        }
                        note.push_str(line.payload);
                    }
                } else {
                    *warning = Some(format!(
                        "line {line_no}: {} without a preceding NOTE ignored",
                        line.tag
                    ));
                }
            }
            "DATE" | "TEXT" => {
                if let Some(source) = event.source_refs.last_mut() {
                    if line.tag == "DATE" {
                        source.data_date =
                            optional_payload(line.payload).map(|value| normalize_date_text(&value));
                    } else {
                        source.data_text = optional_payload(line.payload);
                    }
                } else {
                    *warning = Some(format!(
                        "line {line_no}: {} without a preceding SOUR ignored",
                        line.tag
                    ));
                }
            }
            "PHRASE" => {
                if let Some(source) = event.source_refs.last_mut()
                    && source
                        .media_type
                        .as_deref()
                        .is_some_and(|value| value.eq_ignore_ascii_case("other"))
                {
                    source.media_type = Some(line.payload.trim().to_string());
                } else {
                    *warning = Some(format!(
                        "line {line_no}: PHRASE without a preceding MEDI ignored"
                    ));
                }
            }
            "LATI" => match parse_latitude(line.payload) {
                Some(value) => event.latitude = Some(value),
                None => {
                    *warning = Some(format!("line {line_no}: invalid latitude {}", line.payload));
                }
            },
            "LONG" => match parse_longitude(line.payload) {
                Some(value) => event.longitude = Some(value),
                None => {
                    *warning = Some(format!(
                        "line {line_no}: invalid longitude {}",
                        line.payload
                    ));
                }
            },
            _ => *warning = Some(unknown_tag_warning(line_no, &line)),
        },
        5 => match line.tag {
            "PHRASE" => {
                if let Some(source) = event.source_refs.last_mut()
                    && source.data_date.is_none()
                {
                    source.data_date = Some(format!("({})", line.payload.trim()));
                }
            }
            _ => *warning = Some(unknown_tag_warning(line_no, &line)),
        },
        _ => *warning = Some(unknown_tag_warning(line_no, &line)),
    }
}

/// Cross-references recorded during pass 1, resolved after every record is
/// known.
struct PersonLinks {
    id: String,
    xref: String,
    gender: String,
    famc: Vec<ParsedFamc>,
    fams: Vec<String>,
}

struct FamilyLinks {
    id: String,
    xref: String,
    husband: Option<String>,
    wife: Option<String>,
    children: Vec<String>,
}

/// A `2 SOUR @X@` pointer waiting for its level-0 `SOUR` record.
struct PendingCitation {
    event_id: String,
    xref: String,
    page: Option<String>,
    quality: Option<String>,
    notes: Vec<String>,
    media: Vec<String>,
    tasks: Vec<String>,
    media_type: Option<String>,
    data_date: Option<String>,
    data_text: Option<String>,
}

/// The citation fields shared by inline sources and deferred SOUR pointers.
struct CitationDraft<'a> {
    page: Option<&'a str>,
    quality: Option<&'a str>,
    notes: &'a [String],
    media: &'a [String],
    tasks: &'a [String],
    media_type: Option<&'a str>,
    data_date: Option<&'a str>,
    data_text: Option<&'a str>,
    event_id: Option<&'a str>,
}

/// An `ASSO @X@` pointer waiting for its event association target.
struct PendingEventAssociation {
    event_id: String,
    xref: String,
    relationship: String,
}

/// A `_TASK @T@` pointer waiting for its task record.
struct PendingTaskLink {
    owner: TaskOwner,
    xref: String,
}

/// A `_MEMBER @I@` pointer waiting for its person record.
struct PendingGroupMember {
    group_id: String,
    xref: String,
}

/// An `OBJE @X@` pointer waiting for its media record.
struct PendingMedia {
    owner: MediaOwner,
    xref: String,
}

/// An `ASSO @X@` pointer waiting for its person record.
struct PendingAssociation {
    person_id: String,
    xref: String,
    relationship: String,
}

/// A `_WITN @X@` pointer waiting for its person record.
struct PendingParticipant {
    event_id: String,
    xref: String,
    role: Option<String>,
}

/// Streams a GEDCOM 5.5.1 document from `reader` into `conn`.
///
/// Runs entirely inside a single transaction: any I/O or database error rolls
/// back every write, while recoverable parse problems are collected in
/// [`ImportReport::warnings`].
pub fn import_gedcom<R: BufRead>(
    conn: &mut Connection,
    reader: R,
) -> Result<ImportReport, GedcomError> {
    import_gedcom_with_base(conn, reader, None)
}

/// Imports GEDCOM, resolving relative media paths against `base_dir`.
pub fn import_gedcom_with_base<R: BufRead>(
    conn: &mut Connection,
    reader: R,
    base_dir: Option<&Path>,
) -> Result<ImportReport, GedcomError> {
    import_gedcom_with_bases(conn, reader, base_dir, None)
}

/// Imports GEDCOM, resolving media against `base_dir` and storing paths
/// relative to `tree_base` when possible.
/// Working state for one GEDCOM import transaction.
///
/// All phases run inside the single `tx`; only [`ImportSession::finish`]
/// commits it, so any error rolls the whole import back.
///
/// Phase order:
/// 1. [`ImportSession::parse_records`] streams level-0 records into
///    people/families and collects pending xref links.
/// 2. [`ImportSession::resolve_links`] fills spouse and child pointers.
/// 3. [`ImportSession::write_participants`] inserts `_WITN` participants.
/// 4. [`ImportSession::write_sources`] materialises `SOUR` records and citations.
/// 5. [`ImportSession::write_pending`] resolves associations, tasks, groups,
///    notes and media links.
/// 6. [`ImportSession::finish`] commits the transaction and returns the report.
struct ImportSession<'conn> {
    tx: Transaction<'conn>,
    report: ImportReport,
    id_map: HashMap<String, String>,
    person_links: Vec<PersonLinks>,
    family_links: Vec<FamilyLinks>,
    sour_meta: HashMap<String, SourRecord>,
    sour_order: Vec<String>,
    repo_ids: HashMap<String, String>,
    pending_citations: Vec<PendingCitation>,
    pending_participants: Vec<PendingParticipant>,
    pending_associations: Vec<PendingAssociation>,
    media_ids: HashMap<String, Vec<String>>,
    shared_notes: HashMap<String, String>,
    pending_shared_notes: Vec<(String, String)>,
    pending_media: Vec<PendingMedia>,
    pending_event_associations: Vec<PendingEventAssociation>,
    task_ids: HashMap<String, String>,
    pending_task_links: Vec<PendingTaskLink>,
    pending_group_members: Vec<PendingGroupMember>,
    inline_sources: HashMap<String, String>,
    place_cache: HashMap<String, String>,
    place_xrefs: HashMap<String, String>,
    pending_place_parents: Vec<PendingPlaceParent>,
    pending_sealing_families: Vec<PendingSealingFamily>,
    progress: Option<Box<dyn FnMut(usize) -> bool>>,
}

struct PendingPlaceParent {
    place_id: String,
    parent_xref: String,
}

struct PendingSealingFamily {
    event_id: String,
    xref: String,
}

impl<'conn> ImportSession<'conn> {
    fn new(tx: Transaction<'conn>) -> Self {
        Self {
            tx,
            report: ImportReport::default(),
            id_map: HashMap::new(),
            person_links: Vec::new(),
            family_links: Vec::new(),
            sour_meta: HashMap::new(),
            sour_order: Vec::new(),
            repo_ids: HashMap::new(),
            pending_citations: Vec::new(),
            pending_participants: Vec::new(),
            pending_associations: Vec::new(),
            media_ids: HashMap::new(),
            shared_notes: HashMap::new(),
            pending_shared_notes: Vec::new(),
            pending_media: Vec::new(),
            pending_event_associations: Vec::new(),
            task_ids: HashMap::new(),
            pending_task_links: Vec::new(),
            pending_group_members: Vec::new(),
            inline_sources: HashMap::new(),
            place_cache: HashMap::new(),
            place_xrefs: HashMap::new(),
            pending_place_parents: Vec::new(),
            pending_sealing_families: Vec::new(),
            progress: None,
        }
    }

    fn with_progress(mut self, progress: Box<dyn FnMut(usize) -> bool>) -> Self {
        self.progress = Some(progress);
        self
    }

    /// Runs every import phase in order, then commits.
    fn run<R: BufRead>(
        mut self,
        reader: RecordReader<R>,
        base_dir: Option<&Path>,
        tree_base: Option<&Path>,
    ) -> Result<ImportReport, GedcomError> {
        self.parse_records(reader, base_dir, tree_base)?;

        self.resolve_links()?;
        self.resolve_place_parents()?;

        self.write_participants()?;

        self.write_sources(base_dir, tree_base)?;

        self.write_pending()?;

        self.finish()
    }

    /// Commits the single import transaction and returns the report.
    fn finish(self) -> Result<ImportReport, GedcomError> {
        self.tx.commit()?;
        Ok(self.report)
    }

    /// Resolves pending associations, tasks, groups, notes and media links.
    fn write_pending(&mut self) -> Result<(), GedcomError> {
        for association in &self.pending_associations {
            match self.id_map.get(&association.xref) {
                Some(associate_id) if associate_id == &association.person_id => self
                    .report
                    .warnings
                    .push(format!("self ASSO pointer {} ignored", association.xref)),
                Some(associate_id) => {
                    let relationship = association.relationship.trim();
                    let relationship = if relationship.is_empty() {
                        "Associate"
                    } else {
                        relationship
                    };
                    self.tx.execute(
                        "INSERT OR IGNORE INTO associations
                     (id, person_id, associate_id, relationship)
                     VALUES (?1, ?2, ?3, ?4)",
                        params![
                            Uuid::new_v4().to_string(),
                            association.person_id,
                            associate_id,
                            relationship
                        ],
                    )?;
                }
                None => self
                    .report
                    .warnings
                    .push(format!("dangling ASSO pointer {}", association.xref)),
            }
        }

        for association in &self.pending_event_associations {
            match self.id_map.get(&association.xref) {
                Some(associate_id) => {
                    let relationship = association.relationship.trim();
                    let relationship = if relationship.is_empty() {
                        "Associate"
                    } else {
                        relationship
                    };
                    self.tx.execute(
                        "INSERT OR IGNORE INTO event_associations
                     (id, event_id, associate_id, relationship)
                     VALUES (?1, ?2, ?3, ?4)",
                        params![
                            Uuid::new_v4().to_string(),
                            association.event_id,
                            associate_id,
                            relationship
                        ],
                    )?;
                }
                None => self
                    .report
                    .warnings
                    .push(format!("dangling event ASSO pointer {}", association.xref)),
            }
        }

        for link in &self.pending_task_links {
            match self.task_ids.get(&link.xref) {
                Some(task_id) => {
                    let sql = format!(
                        "INSERT OR IGNORE INTO task_links (task_id, {}) VALUES (?1, ?2)",
                        link.owner.column()
                    );
                    self.tx.execute(&sql, params![task_id, link.owner.id()])?;
                }
                None => self
                    .report
                    .warnings
                    .push(format!("dangling _TASK pointer {}", link.xref)),
            }
        }

        for member in &self.pending_group_members {
            match self.id_map.get(&member.xref) {
                Some(person_id) => {
                    self.tx.execute(
                        "INSERT OR IGNORE INTO group_members (group_id, person_id) VALUES (?1, ?2)",
                        params![member.group_id, person_id],
                    )?;
                }
                None => self
                    .report
                    .warnings
                    .push(format!("dangling _MEMBER pointer {}", member.xref)),
            }
        }

        for pending in &self.pending_sealing_families {
            let family_id = self.id_map.get(&pending.xref).cloned();
            let is_family = match family_id.as_deref() {
                Some(id) => self
                    .tx
                    .query_row("SELECT 1 FROM families WHERE id = ?1", params![id], |row| {
                        row.get::<_, i64>(0)
                    })
                    .optional()?
                    .is_some(),
                None => false,
            };
            if let Some(family_id) = family_id.filter(|_| is_family) {
                self.tx.execute(
                    "UPDATE events SET sealing_family_id = ?1 WHERE id = ?2",
                    params![family_id, pending.event_id],
                )?;
            } else {
                self.report
                    .warnings
                    .push(format!("dangling SLGC FAMC pointer {}", pending.xref));
            }
        }

        for (note_id, xref) in &self.pending_shared_notes {
            match self.shared_notes.get(xref) {
                Some(body) => {
                    self.tx.execute(
                        "UPDATE notes SET body = ?1 WHERE id = ?2",
                        params![body, note_id],
                    )?;
                }
                None => {
                    self.tx
                        .execute("DELETE FROM notes WHERE id = ?1", params![note_id])?;
                    self.report
                        .warnings
                        .push(format!("dangling NOTE pointer {xref}"));
                }
            }
        }

        for link in &self.pending_media {
            match self.media_ids.get(&link.xref) {
                Some(media_ids) => {
                    for media_id in media_ids {
                        link_media(&self.tx, media_id, &link.owner)?;
                    }
                }
                None => self
                    .report
                    .warnings
                    .push(format!("dangling OBJE pointer {}", link.xref)),
            }
        }
        Ok(())
    }

    /// Materialises `SOUR` records and attaches pending citations in document order.
    fn write_sources(
        &mut self,
        base_dir: Option<&Path>,
        tree_base: Option<&Path>,
    ) -> Result<(), GedcomError> {
        // Materialise SOUR records as sources, then attach the pending citations.
        // Insertion follows document order so repeated exports stay deterministic.
        let sour_order = std::mem::take(&mut self.sour_order);
        let sour_meta = std::mem::take(&mut self.sour_meta);
        let mut source_ids: HashMap<&str, String> = HashMap::with_capacity(sour_order.len());
        for xref in &sour_order {
            let Some(source) = sour_meta.get(xref.as_str()) else {
                continue;
            };
            let source_id = insert_source(&self.tx, source, &self.repo_ids, &mut self.report)?;
            self.collect_media(
                &source.media,
                MediaOwner::Source(source_id.clone()),
                base_dir,
                tree_base,
            )?;
            collect_task_refs(
                &source.tasks,
                TaskOwner::Source(source_id.clone()),
                &mut self.pending_task_links,
            );
            source_ids.insert(xref.as_str(), source_id);
        }
        let pending_citations = std::mem::take(&mut self.pending_citations);
        for citation in &pending_citations {
            match source_ids.get(citation.xref.as_str()) {
                Some(source_id) => self.insert_citation(
                    source_id,
                    &CitationDraft {
                        page: citation.page.as_deref(),
                        quality: citation.quality.as_deref(),
                        notes: &citation.notes,
                        media: &citation.media,
                        tasks: &citation.tasks,
                        media_type: citation.media_type.as_deref(),
                        data_date: citation.data_date.as_deref(),
                        data_text: citation.data_text.as_deref(),
                        event_id: Some(&citation.event_id),
                    },
                )?,
                None => self
                    .report
                    .warnings
                    .push(format!("dangling SOUR pointer {}", citation.xref)),
            }
        }
        Ok(())
    }

    /// Inserts pending `_WITN` event participants.
    fn write_participants(&mut self) -> Result<(), GedcomError> {
        for participant in &self.pending_participants {
            let Some(person_id) = self.id_map.get(participant.xref.as_str()) else {
                self.report
                    .warnings
                    .push(format!("dangling _WITN pointer {}", participant.xref));
                continue;
            };
            let (event_type, principal): (String, Option<String>) = self.tx.query_row(
                "SELECT event_type, person_id FROM events WHERE id = ?1",
                params![participant.event_id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?;
            if principal.as_deref() == Some(person_id.as_str()) {
                self.report.warnings.push(format!(
                    "event principal {} cannot also be a witness",
                    participant.xref
                ));
                continue;
            }
            let role_key = crate::db::facts::ensure_role_label(
                &self.tx,
                &event_type,
                participant.role.as_deref().unwrap_or("Witness"),
            )?;
            let sort_order: i64 = self.tx.query_row(
                "SELECT COALESCE(MAX(sort_order) + 1, 0) FROM event_participants
             WHERE event_id = ?1",
                params![participant.event_id],
                |row| row.get(0),
            )?;
            let changed = self.tx.execute(
                "INSERT OR IGNORE INTO event_participants
             (event_id, person_id, role_key, sort_order)
             VALUES (?1, ?2, ?3, ?4)",
                params![participant.event_id, person_id, role_key, sort_order],
            )?;
            self.report.participants += changed;
        }
        Ok(())
    }

    /// Resolves family and person pointers into spouse slots and child links.
    fn resolve_links(&mut self) -> Result<(), GedcomError> {
        // Pass 2: resolve pointers into spouse slots and the child junction.
        for family in &self.family_links {
            if let Some(husband) = &family.husband {
                match self.id_map.get(husband) {
                    Some(uuid) => {
                        self.tx.execute(
                            "UPDATE families SET husband_id = ?1 WHERE id = ?2",
                            params![uuid, family.id],
                        )?;
                    }
                    None => self.report.warnings.push(format!(
                        "dangling HUSB pointer {husband} on family {}",
                        family.xref
                    )),
                }
            }
            if let Some(wife) = &family.wife {
                match self.id_map.get(wife) {
                    Some(uuid) => {
                        self.tx.execute(
                            "UPDATE families SET wife_id = ?1 WHERE id = ?2",
                            params![uuid, family.id],
                        )?;
                    }
                    None => self.report.warnings.push(format!(
                        "dangling WIFE pointer {wife} on family {}",
                        family.xref
                    )),
                }
            }
            for child in &family.children {
                match self.id_map.get(child) {
                    Some(uuid) => {
                        let changed = self.tx.execute(
                            "INSERT OR IGNORE INTO family_children
                         (family_id, child_id, pedigree) VALUES (?1, ?2, 'birth')",
                            params![family.id, uuid],
                        )?;
                        self.report.child_links += changed;
                    }
                    None => self.report.warnings.push(format!(
                        "dangling CHIL pointer {child} on family {}",
                        family.xref
                    )),
                }
            }
        }

        for person in &self.person_links {
            for link in &person.famc {
                match self.id_map.get(&link.xref) {
                    Some(uuid) => {
                        let pedigree = link.pedigree.unwrap_or(Pedigree::Birth);
                        let updated = self.tx.execute(
                            "UPDATE family_children SET pedigree = ?3
                             WHERE family_id = ?1 AND child_id = ?2",
                            params![uuid, person.id, pedigree.as_str()],
                        )?;
                        if updated == 0 {
                            self.tx.execute(
                                "INSERT INTO family_children (family_id, child_id, pedigree)
                                 VALUES (?1, ?2, ?3)",
                                params![uuid, person.id, pedigree.as_str()],
                            )?;
                            self.report.child_links += 1;
                        }
                    }
                    None => self.report.warnings.push(format!(
                        "dangling FAMC pointer {} on {}",
                        link.xref, person.xref
                    )),
                }
            }
            for family in &person.fams {
                let Some(uuid) = self.id_map.get(family) else {
                    self.report
                        .warnings
                        .push(format!("dangling FAMS pointer {family} on {}", person.xref));
                    continue;
                };
                // Fill an empty spouse slot only when SEX makes it unambiguous.
                if person.gender == "M" {
                    self.tx.execute(
                        "UPDATE families SET husband_id = ?1 WHERE id = ?2 AND husband_id IS NULL",
                        params![person.id, uuid],
                    )?;
                } else if person.gender == "F" {
                    self.tx.execute(
                        "UPDATE families SET wife_id = ?1 WHERE id = ?2 AND wife_id IS NULL",
                        params![person.id, uuid],
                    )?;
                }
            }
        }
        Ok(())
    }

    /// Streams level-0 records into the tables and records xref -> UUID links.
    fn parse_records<R: BufRead>(
        &mut self,
        mut reader: RecordReader<R>,
        base_dir: Option<&Path>,
        tree_base: Option<&Path>,
    ) -> Result<(), GedcomError> {
        // Pass 1: stream records into the tables, recording xref -> UUID mappings.
        let mut records = 0usize;
        while let Some(record) = reader.next_record()? {
            self.write_record(record, base_dir, tree_base)?;
            records += 1;
            if records.is_multiple_of(1000)
                && let Some(progress) = self.progress.as_mut()
                && !progress(records)
            {
                return Err(GedcomError::Cancelled);
            }
        }
        if let Some(progress) = self.progress.as_mut()
            && !progress(records)
        {
            return Err(GedcomError::Cancelled);
        }
        self.report.source_version = reader.source_version();
        self.report.warnings.extend(reader.into_warnings());
        Ok(())
    }
    /// Resolves deferred `_ENCLOSED_BY` place pointers after every place is
    /// known, rejecting dangling pointers and cycles.
    fn resolve_place_parents(&mut self) -> Result<(), GedcomError> {
        for pending in &self.pending_place_parents {
            let Some(parent_id) = self.place_xrefs.get(&pending.parent_xref).cloned() else {
                self.report.warnings.push(format!(
                    "dangling _ENCLOSED_BY pointer {}",
                    pending.parent_xref
                ));
                continue;
            };
            if parent_id == pending.place_id
                || place_parent_creates_cycle(&self.tx, &pending.place_id, &parent_id)?
            {
                self.report.warnings.push(format!(
                    "_ENCLOSED_BY cycle ignored for {}",
                    pending.parent_xref
                ));
                continue;
            }
            self.tx.execute(
                "UPDATE places SET parent_place_id = ?1 WHERE id = ?2",
                params![parent_id, pending.place_id],
            )?;
        }
        Ok(())
    }

    /// Writes one `INDI` record, its events, media, tasks and associations.
    fn write_indi(
        &mut self,
        indi: IndiRecord,
        base_dir: Option<&Path>,
        tree_base: Option<&Path>,
    ) -> Result<(), GedcomError> {
        if self.id_map.contains_key(&indi.xref) {
            let message = format!("duplicate INDI {} skipped", indi.xref);
            self.report.warnings.push(message);
            return Ok(());
        }
        let id = Uuid::new_v4().to_string();
        self.tx.execute(
            "INSERT INTO people
                     (id, given_name, middle_name, surname, nickname, name_prefix,
                      name_suffix, gender, private)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                id,
                indi.given_name,
                indi.middle_name,
                indi.surname,
                indi.nickname,
                indi.name_prefix,
                indi.name_suffix,
                indi.gender,
                indi.private as i64
            ],
        )?;
        insert_notes(
            &self.tx,
            "person_id",
            &id,
            &indi.notes,
            &mut self.pending_shared_notes,
        )?;
        self.collect_media(
            &indi.media,
            MediaOwner::Person(id.clone()),
            base_dir,
            tree_base,
        )?;
        collect_task_refs(
            &indi.tasks,
            TaskOwner::Person(id.clone()),
            &mut self.pending_task_links,
        );
        self.report.people += 1;
        for association in &indi.associations {
            self.pending_associations.push(PendingAssociation {
                person_id: id.clone(),
                xref: association.xref.clone(),
                relationship: association.relationship.clone(),
            });
        }
        for (index, name) in indi.alternate_names.iter().enumerate() {
            self.tx.execute(
                "INSERT INTO alternate_names
                         (id, person_id, name_type, prefix, given_name, middle_name,
                          surname, suffix, nickname, sort_order)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    Uuid::new_v4().to_string(),
                    id,
                    name.name_type.as_deref().unwrap_or("aka"),
                    name.prefix,
                    name.given_name,
                    name.middle_name,
                    name.surname,
                    name.suffix,
                    name.nickname,
                    index as i64
                ],
            )?;
        }
        for event in &indi.events {
            let event_id = self.insert_event(event, Some(&id), None)?;
            for association in &event.associations {
                self.pending_event_associations
                    .push(PendingEventAssociation {
                        event_id: event_id.clone(),
                        xref: association.xref.clone(),
                        relationship: association.relationship.clone(),
                    });
            }
            self.collect_media(
                &event.media,
                MediaOwner::Event(event_id.clone()),
                base_dir,
                tree_base,
            )?;
            collect_task_refs(
                &event.tasks,
                TaskOwner::Event(event_id.clone()),
                &mut self.pending_task_links,
            );
            collect_participants(event, &event_id, &mut self.pending_participants);
            self.collect_source_refs(event, &event_id)?;
        }
        self.id_map.insert(indi.xref.clone(), id.clone());
        self.person_links.push(PersonLinks {
            id,
            xref: indi.xref,
            gender: indi.gender,
            famc: indi.famc,
            fams: indi.fams,
        });
        Ok(())
    }

    /// Writes one `FAM` record and its events.
    fn write_fam(
        &mut self,
        fam: FamRecord,
        base_dir: Option<&Path>,
        tree_base: Option<&Path>,
    ) -> Result<(), GedcomError> {
        if self.id_map.contains_key(&fam.xref) {
            let message = format!("duplicate FAM {} skipped", fam.xref);
            self.report.warnings.push(message);
            return Ok(());
        }
        let id = Uuid::new_v4().to_string();
        self.tx
            .execute("INSERT INTO families (id) VALUES (?1)", [&id])?;
        insert_notes(
            &self.tx,
            "family_id",
            &id,
            &fam.notes,
            &mut self.pending_shared_notes,
        )?;
        self.collect_media(
            &fam.media,
            MediaOwner::Family(id.clone()),
            base_dir,
            tree_base,
        )?;
        collect_task_refs(
            &fam.tasks,
            TaskOwner::Family(id.clone()),
            &mut self.pending_task_links,
        );
        self.report.families += 1;
        for event in &fam.events {
            let event_id = self.insert_event(event, None, Some(&id))?;
            for association in &event.associations {
                self.pending_event_associations
                    .push(PendingEventAssociation {
                        event_id: event_id.clone(),
                        xref: association.xref.clone(),
                        relationship: association.relationship.clone(),
                    });
            }
            self.collect_media(
                &event.media,
                MediaOwner::Event(event_id.clone()),
                base_dir,
                tree_base,
            )?;
            collect_task_refs(
                &event.tasks,
                TaskOwner::Event(event_id.clone()),
                &mut self.pending_task_links,
            );
            collect_participants(event, &event_id, &mut self.pending_participants);
            self.collect_source_refs(event, &event_id)?;
        }
        self.id_map.insert(fam.xref.clone(), id.clone());
        self.family_links.push(FamilyLinks {
            id,
            xref: fam.xref,
            husband: fam.husband,
            wife: fam.wife,
            children: fam.children,
        });
        Ok(())
    }

    /// Writes one record; `Indi`/`Fam` delegate to their dedicated writers.
    fn write_record(
        &mut self,
        record: Record,
        base_dir: Option<&Path>,
        tree_base: Option<&Path>,
    ) -> Result<(), GedcomError> {
        match record {
            Record::Note(note) => {
                if self.shared_notes.contains_key(&note.xref) {
                    self.report
                        .warnings
                        .push(format!("duplicate NOTE {} skipped", note.xref));
                    return Ok(());
                }
                self.shared_notes.insert(note.xref, note.body);
            }
            Record::Media(media) => {
                if self.media_ids.contains_key(&media.xref) {
                    self.report
                        .warnings
                        .push(format!("duplicate OBJE {} skipped", media.xref));
                    return Ok(());
                }
                let mut ids = Vec::new();
                for parsed in &media.media {
                    if let Some(id) =
                        insert_media(&self.tx, parsed, base_dir, tree_base, &mut self.report)?
                    {
                        for xref in &parsed.tasks {
                            self.pending_task_links.push(PendingTaskLink {
                                owner: TaskOwner::Media(id.clone()),
                                xref: xref.clone(),
                            });
                        }
                        ids.push(id);
                    }
                }
                self.media_ids.insert(media.xref, ids);
            }
            Record::Task(task) => {
                if self.task_ids.contains_key(&task.xref) {
                    self.report
                        .warnings
                        .push(format!("duplicate _TASK {} skipped", task.xref));
                    return Ok(());
                }
                let id = Uuid::new_v4().to_string();
                let title = task.title.trim();
                if title.is_empty() {
                    self.report
                        .warnings
                        .push(format!("_TASK {} without TITL skipped", task.xref));
                    return Ok(());
                }
                let status = if task.status == "done" {
                    "done"
                } else {
                    "open"
                };
                self.tx.execute(
                    "INSERT INTO tasks
                     (id, title, description, status, priority, folder, due_date, completed_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        id,
                        title,
                        optional_payload(&task.description),
                        status,
                        task.priority,
                        optional_payload(&task.folder),
                        optional_payload(&task.due_date),
                        optional_payload(&task.completed_at)
                    ],
                )?;
                self.task_ids.insert(task.xref, id);
            }
            Record::Group(group) => {
                let id = Uuid::new_v4().to_string();
                let name = group.name.trim();
                if name.is_empty() {
                    self.report
                        .warnings
                        .push(format!("_GROUP {} without NAME skipped", group.xref));
                    return Ok(());
                }
                if self.tx.execute(
                    "INSERT OR IGNORE INTO groups (id, name, description) VALUES (?1, ?2, ?3)",
                    params![id, name, optional_payload(&group.description)],
                )? == 0
                {
                    self.report
                        .warnings
                        .push(format!("duplicate group name {} skipped", name));
                    return Ok(());
                }
                for member in &group.members {
                    self.pending_group_members.push(PendingGroupMember {
                        group_id: id.clone(),
                        xref: member.clone(),
                    });
                }
            }
            Record::Place(place) => {
                let name = place.name.trim();
                if name.is_empty() {
                    self.report
                        .warnings
                        .push(format!("_PLACE {} without NAME skipped", place.xref));
                    return Ok(());
                }
                if let Some(place_id) = resolve_place(
                    &self.tx,
                    &mut self.place_cache,
                    Some(name),
                    place.latitude,
                    place.longitude,
                )? {
                    if place.latitude.is_some() || place.longitude.is_some() {
                        self.tx.execute(
                            "UPDATE places SET latitude = COALESCE(latitude, ?1),
                                longitude = COALESCE(longitude, ?2) WHERE id = ?3",
                            params![place.latitude, place.longitude, place_id],
                        )?;
                    }
                    let place_type = place
                        .place_type
                        .as_deref()
                        .map(str::trim)
                        .filter(|value| !value.is_empty());
                    let place_date = import_place_date(
                        place.date.as_deref(),
                        &mut self.report.warnings,
                        "place date",
                    );
                    self.tx.execute(
                        "UPDATE places SET place_type = COALESCE(?1, place_type),
                            date = COALESCE(?2, date) WHERE id = ?3",
                        params![place_type, place_date, place_id],
                    )?;
                    for (sort_order, alternate) in place.alternate_names.iter().enumerate() {
                        let alternate_name = alternate.name.trim();
                        if alternate_name.is_empty() {
                            continue;
                        }
                        let name_type = alternate
                            .name_type
                            .as_deref()
                            .map(str::trim)
                            .filter(|value| !value.is_empty());
                        let language = alternate
                            .language
                            .as_deref()
                            .map(str::trim)
                            .filter(|value| !value.is_empty());
                        let date = import_place_date(
                            alternate.date.as_deref(),
                            &mut self.report.warnings,
                            "alternate place name date",
                        );
                        self.tx.execute(
                            "INSERT INTO place_names
                             (id, place_id, name, name_type, date, language, sort_order)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                            params![
                                Uuid::new_v4().to_string(),
                                place_id,
                                alternate_name,
                                name_type,
                                date,
                                language,
                                sort_order as i64
                            ],
                        )?;
                    }
                    self.place_xrefs
                        .insert(place.xref.clone(), place_id.clone());
                    if let Some(parent) = &place.parent {
                        self.pending_place_parents.push(PendingPlaceParent {
                            place_id: place_id.clone(),
                            parent_xref: parent.clone(),
                        });
                    }
                    insert_notes(
                        &self.tx,
                        "place_id",
                        &place_id,
                        &place.notes,
                        &mut self.pending_shared_notes,
                    )?;
                    for xref in &place.media {
                        self.pending_media.push(PendingMedia {
                            owner: MediaOwner::Place(place_id.clone()),
                            xref: xref.clone(),
                        });
                    }
                    for xref in &place.tasks {
                        self.pending_task_links.push(PendingTaskLink {
                            owner: TaskOwner::Place(place_id.clone()),
                            xref: xref.clone(),
                        });
                    }
                }
            }
            Record::Sour(sour) => {
                if self.sour_meta.contains_key(&sour.xref) {
                    let message = format!("duplicate SOUR {} skipped", sour.xref);
                    self.report.warnings.push(message);
                    return Ok(());
                }
                let xref = sour.xref.clone();
                self.sour_meta.insert(xref.clone(), sour);
                self.sour_order.push(xref);
            }
            Record::Repo(repo) => {
                if self.repo_ids.contains_key(&repo.xref) {
                    let message = format!("duplicate REPO {} skipped", repo.xref);
                    self.report.warnings.push(message);
                    return Ok(());
                }
                let id = Uuid::new_v4().to_string();
                self.tx.execute(
                    "INSERT INTO repositories
                     (id, name, repository_type, address, email, web, notes)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        id,
                        repo.name,
                        repo.repository_type,
                        repo.address,
                        repo.email,
                        repo.web,
                        repo.note
                    ],
                )?;
                self.repo_ids.insert(repo.xref, id);
            }
            Record::Indi(indi) => self.write_indi(indi, base_dir, tree_base)?,
            Record::Fam(fam) => self.write_fam(fam, base_dir, tree_base)?,
        }
        Ok(())
    }
}

/// Imports GEDCOM, resolving media against `base_dir` and storing paths
/// relative to `tree_base` when possible.
///
/// The whole import runs inside one transaction; any error rolls it back.
pub fn import_gedcom_with_bases<R: BufRead>(
    conn: &mut Connection,
    reader: R,
    base_dir: Option<&Path>,
    tree_base: Option<&Path>,
) -> Result<ImportReport, GedcomError> {
    import_gedcom_with_bases_progress(conn, reader, base_dir, tree_base, |_| true)
}

/// Imports GEDCOM while reporting record progress and accepting cancellation.
pub fn import_gedcom_with_bases_progress<R, F>(
    conn: &mut Connection,
    reader: R,
    base_dir: Option<&Path>,
    tree_base: Option<&Path>,
    progress: F,
) -> Result<ImportReport, GedcomError>
where
    R: BufRead,
    F: FnMut(usize) -> bool + 'static,
{
    let facts = crate::db::facts::load_fact_lookup(conn)?;
    let reader = RecordReader::new(reader, facts);
    let tx = crate::db::write_transaction(conn)?;
    ImportSession::new(tx)
        .with_progress(Box::new(progress))
        .run(reader, base_dir, tree_base)
}

fn collect_participants(
    event: &ParsedEvent,
    event_id: &str,
    pending: &mut Vec<PendingParticipant>,
) {
    for participant in &event.participants {
        pending.push(PendingParticipant {
            event_id: event_id.to_string(),
            xref: participant.xref.clone(),
            role: participant.role.clone(),
        });
    }
}

impl ImportSession<'_> {
    /// Persists inline source texts immediately and queues `@X@` pointers for
    /// the SOUR resolution pass.
    fn collect_source_refs(&mut self, event: &ParsedEvent, event_id: &str) -> rusqlite::Result<()> {
        for source in &event.source_refs {
            if let Some(xref) = &source.xref {
                self.pending_citations.push(PendingCitation {
                    event_id: event_id.to_string(),
                    xref: xref.clone(),
                    page: source.page.clone(),
                    quality: source.quality.clone(),
                    notes: source.notes.clone(),
                    media: source.media.clone(),
                    tasks: source.tasks.clone(),
                    media_type: source.media_type.clone(),
                    data_date: source.data_date.clone(),
                    data_text: source.data_text.clone(),
                });
            } else if let Some(title) = &source.text {
                let source_id = insert_inline_source(&self.tx, &mut self.inline_sources, title)?;
                self.insert_citation(
                    &source_id,
                    &CitationDraft {
                        page: source.page.as_deref(),
                        quality: source.quality.as_deref(),
                        notes: &source.notes,
                        media: &source.media,
                        tasks: &source.tasks,
                        media_type: source.media_type.as_deref(),
                        data_date: source.data_date.as_deref(),
                        data_text: source.data_text.as_deref(),
                        event_id: Some(event_id),
                    },
                )?;
            }
        }
        Ok(())
    }

    fn insert_citation(
        &mut self,
        source_id: &str,
        draft: &CitationDraft<'_>,
    ) -> rusqlite::Result<()> {
        let citation_id = Uuid::new_v4().to_string();
        self.tx.execute(
            "INSERT INTO citations (id, source_id, page_or_reference,
                 quality_certainty, media_type, data_date, data_text)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                citation_id,
                source_id,
                draft.page,
                draft.quality,
                draft.media_type,
                draft.data_date,
                draft.data_text
            ],
        )?;
        insert_notes(
            &self.tx,
            "citation_id",
            &citation_id,
            draft.notes,
            &mut self.pending_shared_notes,
        )?;
        for xref in draft.media {
            self.pending_media.push(PendingMedia {
                owner: MediaOwner::Citation(citation_id.clone()),
                xref: xref.clone(),
            });
        }
        for xref in draft.tasks {
            self.pending_task_links.push(PendingTaskLink {
                owner: TaskOwner::Citation(citation_id.clone()),
                xref: xref.clone(),
            });
        }
        if let Some(event_id) = draft.event_id {
            self.tx.execute(
                "INSERT INTO citation_links (citation_id, event_id) VALUES (?1, ?2)",
                params![citation_id, event_id],
            )?;
        }
        self.report.citations += 1;
        Ok(())
    }
}

fn insert_source(
    conn: &Connection,
    source: &SourRecord,
    repositories: &HashMap<String, String>,
    report: &mut ImportReport,
) -> rusqlite::Result<String> {
    let id = Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO sources (id, title, author, publication, abbreviation, notes,
             data_date, data_text)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            id,
            source.title,
            source.author,
            source.publication,
            source.abbreviation,
            source.note,
            source.data_date,
            source.data_text
        ],
    )?;
    for repository in &source.repositories {
        match repositories.get(&repository.xref) {
            Some(repository_id) => {
                conn.execute(
                    "INSERT OR IGNORE INTO source_repositories
                     (source_id, repository_id, call_number, media_type)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![
                        id,
                        repository_id,
                        repository.call_number,
                        repository.media_type
                    ],
                )?;
            }
            None => report
                .warnings
                .push(format!("dangling REPO pointer {}", repository.xref)),
        }
    }
    Ok(id)
}

fn insert_inline_source(
    conn: &Connection,
    cache: &mut HashMap<String, String>,
    title: &str,
) -> rusqlite::Result<String> {
    if let Some(id) = cache.get(title) {
        return Ok(id.clone());
    }
    let id = Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO sources (id, title) VALUES (?1, ?2)",
        params![id, title],
    )?;
    cache.insert(title.to_string(), id.clone());
    Ok(id)
}

impl ImportSession<'_> {
    fn insert_event(
        &mut self,
        event: &ParsedEvent,
        person_id: Option<&str>,
        family_id: Option<&str>,
    ) -> rusqlite::Result<String> {
        let id = Uuid::new_v4().to_string();
        let place_id = resolve_place(
            &self.tx,
            &mut self.place_cache,
            event.place.as_deref(),
            event.latitude,
            event.longitude,
        )?;
        self.tx.execute(
            "INSERT INTO events
             (id, event_type, date, place_id, person_id, family_id, description,
              private, temple, lds_status)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                id,
                event.event_type,
                event.date,
                place_id,
                person_id,
                family_id,
                event.description,
                event.private as i64,
                event.temple,
                event.lds_status
            ],
        )?;
        if let Some(xref) = &event.sealing_family_xref {
            self.pending_sealing_families.push(PendingSealingFamily {
                event_id: id.clone(),
                xref: xref.clone(),
            });
        }
        insert_notes(
            &self.tx,
            "event_id",
            &id,
            &event.notes,
            &mut self.pending_shared_notes,
        )?;
        self.report.events += 1;
        Ok(id)
    }
}

fn collect_task_refs(refs: &[String], owner: TaskOwner, pending: &mut Vec<PendingTaskLink>) {
    for xref in refs {
        pending.push(PendingTaskLink {
            owner: owner.clone(),
            xref: xref.clone(),
        });
    }
}

fn resolve_media_path(path: &str, base_dir: Option<&Path>) -> String {
    if Path::new(path).is_absolute() {
        return path.to_string();
    }
    match base_dir {
        Some(base_dir) => base_dir.join(path).to_string_lossy().to_string(),
        None => path.to_string(),
    }
}

fn insert_media(
    conn: &Connection,
    media: &ParsedMedia,
    base_dir: Option<&Path>,
    tree_base: Option<&Path>,
    report: &mut ImportReport,
) -> rusqlite::Result<Option<String>> {
    let Some(file_path) = media
        .file_path
        .as_deref()
        .map(str::trim)
        .filter(|path| !path.is_empty())
    else {
        report
            .warnings
            .push("OBJE without FILE ignored".to_string());
        return Ok(None);
    };
    let resolved = resolve_media_path(file_path, base_dir);
    let file_path = crate::media_path::store(tree_base, &resolved);
    let id = Uuid::new_v4().to_string();
    conn.execute(
        "INSERT INTO media (id, file_path, format, caption, notes)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            id,
            file_path,
            media.format,
            media.caption,
            (!media.notes.is_empty()).then(|| media.notes.join("\n"))
        ],
    )?;
    Ok(Some(id))
}

fn link_media(conn: &Connection, media_id: &str, owner: &MediaOwner) -> rusqlite::Result<()> {
    let sql = format!(
        "INSERT OR IGNORE INTO media_links (media_id, {}) VALUES (?1, ?2)",
        owner.column()
    );
    conn.execute(&sql, params![media_id, owner.id()])?;
    Ok(())
}

impl ImportSession<'_> {
    fn collect_media(
        &mut self,
        media: &[ParsedMediaRef],
        owner: MediaOwner,
        base_dir: Option<&Path>,
        tree_base: Option<&Path>,
    ) -> rusqlite::Result<()> {
        for reference in media {
            match reference {
                ParsedMediaRef::Pointer(xref) => self.pending_media.push(PendingMedia {
                    owner: owner.clone(),
                    xref: xref.clone(),
                }),
                ParsedMediaRef::Inline(media) => {
                    if let Some(media_id) =
                        insert_media(&self.tx, media, base_dir, tree_base, &mut self.report)?
                    {
                        link_media(&self.tx, &media_id, &owner)?;
                        for xref in &media.tasks {
                            self.pending_task_links.push(PendingTaskLink {
                                owner: TaskOwner::Media(media_id.clone()),
                                xref: xref.clone(),
                            });
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

/// Inserts ordered notes for one owner.
fn insert_notes(
    conn: &Connection,
    column: &str,
    owner_id: &str,
    notes: &[String],
    pending_shared: &mut Vec<(String, String)>,
) -> rusqlite::Result<()> {
    let sql = format!("INSERT INTO notes (id, body, sort_order, {column}) VALUES (?1, ?2, ?3, ?4)");
    for (index, body) in notes.iter().enumerate() {
        if body.trim().is_empty() {
            continue;
        }
        let id = Uuid::new_v4().to_string();
        conn.execute(&sql, params![id, body, index as i64, owner_id])?;
        if is_pointer(body) {
            pending_shared.push((id, body.trim().to_string()));
        }
    }
    Ok(())
}

/// Canonicalises a place or alternate-name date, warning on invalid input.
fn import_place_date(
    value: Option<&str>,
    warnings: &mut Vec<String>,
    label: &str,
) -> Option<String> {
    let value = value?.trim();
    if value.is_empty() {
        return None;
    }
    match crate::model::date::canonicalize(value) {
        Ok(date) => Some(date),
        Err(error) => {
            warnings.push(format!("{label}: {error}"));
            None
        }
    }
}

/// Whether setting `parent_id` under `place_id` would create a cycle.
fn place_parent_creates_cycle(
    conn: &Connection,
    place_id: &str,
    parent_id: &str,
) -> rusqlite::Result<bool> {
    let mut current = Some(parent_id.to_string());
    let mut seen = HashSet::new();
    while let Some(id) = current {
        if id == place_id {
            return Ok(true);
        }
        if !seen.insert(id.clone()) {
            return Ok(true);
        }
        current = conn
            .query_row(
                "SELECT parent_place_id FROM places WHERE id = ?1",
                params![id],
                |row| row.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten();
    }
    Ok(false)
}

/// Finds or creates a place for a trimmed non-empty name.
fn resolve_place(
    conn: &Connection,
    cache: &mut HashMap<String, String>,
    name: Option<&str>,
    latitude: Option<f64>,
    longitude: Option<f64>,
) -> rusqlite::Result<Option<String>> {
    let Some(name) = name.map(str::trim).filter(|name| !name.is_empty()) else {
        return Ok(None);
    };
    let id = if let Some(id) = cache.get(name) {
        id.clone()
    } else {
        let id: String = match conn
            .query_row(
                "SELECT id FROM places WHERE name = ?1",
                params![name],
                |row| row.get::<_, String>(0),
            )
            .optional()?
        {
            Some(id) => id,
            None => {
                let id = Uuid::new_v4().to_string();
                conn.execute(
                    "INSERT INTO places (id, name, latitude, longitude)
                     VALUES (?1, ?2, ?3, ?4)",
                    params![id, name, latitude, longitude],
                )?;
                cache.insert(name.to_string(), id.clone());
                return Ok(Some(id));
            }
        };
        cache.insert(name.to_string(), id.clone());
        id
    };
    if latitude.is_some() || longitude.is_some() {
        conn.execute(
            "UPDATE places
             SET latitude = COALESCE(latitude, ?1), longitude = COALESCE(longitude, ?2)
             WHERE id = ?3",
            params![latitude, longitude, id],
        )?;
    }
    Ok(Some(id))
}

fn parse_latitude(text: &str) -> Option<f64> {
    parse_hemisphere(text, 'N', 'S', 90.0)
}

fn parse_longitude(text: &str) -> Option<f64> {
    parse_hemisphere(text, 'E', 'W', 180.0)
}

fn parse_hemisphere(text: &str, positive: char, negative: char, limit: f64) -> Option<f64> {
    let mut chars = text.trim().chars();
    let prefix = chars.next()?;
    let sign = if prefix.to_ascii_uppercase() == positive {
        1.0
    } else if prefix.to_ascii_uppercase() == negative {
        -1.0
    } else {
        return None;
    };
    let value = chars.as_str().trim().parse::<f64>().ok()?;
    if !value.is_finite() || !(0.0..=limit).contains(&value) {
        return None;
    }
    Some(sign * value)
}

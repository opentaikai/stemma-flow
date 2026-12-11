//! Image EXIF metadata reading and safe editing.
//!
//! Reading uses `kamadak-exif`, which streams the metadata block from the
//! container. Writing uses `little_exif` on a temporary copy of the image and
//! atomically replaces the original only after the write succeeds. A one-time
//! `<name>.stemma-original` backup is kept next to the source file.

use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};

use little_exif::exif_tag::ExifTag;
use little_exif::ifd::ExifTagGroup;
use little_exif::metadata::Metadata;

const MAX_WRITE_BYTES: u64 = 100 * 1024 * 1024;
const MAX_VALUE_CHARS: usize = 200;

/// Why EXIF metadata could not be read or written.
#[derive(Debug, thiserror::Error)]
pub enum ExifError {
    #[error("the image file does not exist")]
    NotFound,
    #[error("the path is not a regular file")]
    NotAFile,
    #[error("EXIF editing does not follow symbolic links")]
    Symlink,
    #[error("EXIF metadata is not writable for this file format")]
    UnsupportedFormat,
    #[error("the image is too large to edit metadata")]
    TooLarge,
    #[error("could not read EXIF metadata: {0}")]
    Read(String),
    #[error("could not write EXIF metadata: {0}")]
    Write(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

/// One EXIF field shown in the read-only view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExifField {
    pub ifd: String,
    pub tag: String,
    pub value: String,
}

/// The curated fields the media editor allows changing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExifEditable {
    pub description: String,
    pub artist: String,
    pub copyright: String,
    pub date_time_original: String,
}

/// Everything the media editor needs to render the EXIF section.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExifSummary {
    pub fields: Vec<ExifField>,
    pub editable: ExifEditable,
    pub has_gps: bool,
    pub writable: bool,
    /// Explanation shown when the file has no metadata or cannot be edited.
    pub note: Option<String>,
}

/// A sparse update; `None` leaves a field unchanged and `Some("")` removes it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExifUpdate {
    pub description: Option<String>,
    pub artist: Option<String>,
    pub copyright: Option<String>,
    pub date_time_original: Option<String>,
}

impl ExifUpdate {
    /// Builds an update containing only fields that differ from `summary`.
    pub fn changed_from(summary: &ExifSummary, draft: &ExifEditable) -> Self {
        fn changed(current: &str, next: &str) -> Option<String> {
            (current != next).then(|| next.trim().to_string())
        }
        Self {
            description: changed(&summary.editable.description, &draft.description),
            artist: changed(&summary.editable.artist, &draft.artist),
            copyright: changed(&summary.editable.copyright, &draft.copyright),
            date_time_original: changed(
                &summary.editable.date_time_original,
                &draft.date_time_original,
            ),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.description.is_none()
            && self.artist.is_none()
            && self.copyright.is_none()
            && self.date_time_original.is_none()
    }
}

/// Reads EXIF metadata from `path`.
pub fn read(path: &Path) -> Result<ExifSummary, ExifError> {
    ensure_regular_file(path)?;
    let writable = writable_format(path);
    if !writable {
        return Ok(ExifSummary {
            writable: false,
            note: Some("This format does not support EXIF metadata.".to_string()),
            ..ExifSummary::default()
        });
    }
    let file = File::open(path)?;
    let mut reader = BufReader::new(file);
    let parsed = match exif::Reader::new().read_from_container(&mut reader) {
        Ok(parsed) => parsed,
        Err(exif::Error::NotFound(_) | exif::Error::NotSupported(_)) => {
            return Ok(ExifSummary {
                writable,
                note: Some("No EXIF metadata found.".to_string()),
                ..ExifSummary::default()
            });
        }
        Err(error) => return Err(ExifError::Read(error.to_string())),
    };

    let mut fields = Vec::new();
    for field in parsed.fields() {
        fields.push(ExifField {
            ifd: ifd_label(field.ifd_num.index()),
            tag: field.tag.to_string(),
            value: truncate(field.display_value().with_unit(&parsed).to_string()),
        });
    }
    fields.sort_by(|left, right| {
        left.ifd
            .cmp(&right.ifd)
            .then_with(|| left.tag.cmp(&right.tag))
            .then_with(|| left.value.cmp(&right.value))
    });
    let has_gps = fields
        .iter()
        .any(|field| field.tag.starts_with("GPS") || field.ifd == "GPS");
    let editable = ExifEditable {
        description: ascii_field(&parsed, exif::Tag::ImageDescription),
        artist: ascii_field(&parsed, exif::Tag::Artist),
        copyright: ascii_field(&parsed, exif::Tag::Copyright),
        date_time_original: ascii_field(&parsed, exif::Tag::DateTimeOriginal),
    };
    Ok(ExifSummary {
        note: fields
            .is_empty()
            .then(|| "No EXIF metadata found.".to_string()),
        fields,
        editable,
        has_gps,
        writable,
    })
}

/// Writes the curated metadata fields, keeping every other EXIF tag.
pub fn write(path: &Path, update: &ExifUpdate) -> Result<ExifSummary, ExifError> {
    rewrite(path, |exif| {
        apply(exif, update);
        Ok(())
    })
}

/// Removes GPS location tags and their primary-IFD pointer, keeping the rest.
pub fn remove_gps(path: &Path) -> Result<ExifSummary, ExifError> {
    rewrite(path, |exif| {
        remove_gps_tags(exif);
        Ok(())
    })
}

/// Removes the embedded EXIF block entirely.
pub fn clear_metadata(path: &Path) -> Result<ExifSummary, ExifError> {
    let temp = prepare_temp(path)?;
    Metadata::file_clear_metadata(temp.path())
        .map_err(|error| ExifError::Write(error.to_string()))?;
    read(temp.path()).map_err(|error| ExifError::Write(error.to_string()))?;
    temp.persist(path)
        .map_err(|error| ExifError::Write(error.error.to_string()))?;
    read(path)
}

fn rewrite(
    path: &Path,
    mutate: impl FnOnce(&mut Metadata) -> Result<(), ExifError>,
) -> Result<ExifSummary, ExifError> {
    let temp = prepare_temp(path)?;
    let mut exif = Metadata::new_from_path(temp.path())
        .map_err(|error| ExifError::Write(error.to_string()))?;
    mutate(&mut exif)?;
    exif.write_to_file(temp.path())
        .map_err(|error| ExifError::Write(error.to_string()))?;
    read(temp.path()).map_err(|error| ExifError::Write(error.to_string()))?;
    temp.persist(path)
        .map_err(|error| ExifError::Write(error.error.to_string()))?;
    read(path)
}

fn prepare_temp(path: &Path) -> Result<tempfile::NamedTempFile, ExifError> {
    ensure_regular_file(path)?;
    if !writable_format(path) {
        return Err(ExifError::UnsupportedFormat);
    }
    let metadata = fs::symlink_metadata(path)?;
    if metadata.len() > MAX_WRITE_BYTES {
        return Err(ExifError::TooLarge);
    }

    let backup = backup_path(path);
    if !backup.exists() {
        fs::copy(path, &backup)?;
    }

    let parent = path.parent().ok_or(ExifError::NotAFile)?;
    let suffix = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| format!(".{extension}"))
        .unwrap_or_default();
    let temp = tempfile::Builder::new()
        .prefix(".stemma-exif-")
        .suffix(&suffix)
        .tempfile_in(parent)?;
    fs::copy(path, temp.path())?;
    fs::set_permissions(temp.path(), metadata.permissions())?;
    Ok(temp)
}

fn remove_gps_tags(exif: &mut Metadata) {
    let gps: Vec<(u16, ExifTagGroup)> = (&*exif)
        .into_iter()
        .filter(|tag| tag.get_group() == ExifTagGroup::GPS)
        .map(|tag| (tag.as_u16(), tag.get_group()))
        .collect();
    for (hex, group) in gps {
        exif.remove_tag_by_hex_group(hex, group);
    }
    // Drop the ExifIFD pointer that would otherwise point at the removed IFD.
    let _ = exif.remove_tag_by_hex_group(0x8825, ExifTagGroup::GENERIC);
}

/// The one-time backup path for an image.
pub fn backup_path(path: &Path) -> PathBuf {
    let mut name = path
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_default();
    name.push(".stemma-original");
    path.with_file_name(name)
}

fn apply(exif: &mut Metadata, update: &ExifUpdate) {
    update_text(
        exif,
        &update.description,
        ExifTag::ImageDescription(String::new()),
        ExifTag::ImageDescription,
    );
    update_text(
        exif,
        &update.artist,
        ExifTag::Artist(String::new()),
        ExifTag::Artist,
    );
    update_text(
        exif,
        &update.copyright,
        ExifTag::Copyright(String::new()),
        ExifTag::Copyright,
    );
    update_text(
        exif,
        &update.date_time_original,
        ExifTag::DateTimeOriginal(String::new()),
        ExifTag::DateTimeOriginal,
    );
}

fn update_text(
    exif: &mut Metadata,
    update: &Option<String>,
    empty: ExifTag,
    make: fn(String) -> ExifTag,
) {
    match update.as_deref() {
        Some(value) if value.trim().is_empty() => {
            exif.remove_tag(empty);
        }
        Some(value) => exif.set_tag(make(value.to_string())),
        None => {}
    }
}

fn ensure_regular_file(path: &Path) -> Result<(), ExifError> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(ExifError::NotFound);
        }
        Err(error) => return Err(ExifError::Io(error)),
    };
    if metadata.file_type().is_symlink() {
        return Err(ExifError::Symlink);
    }
    if !metadata.is_file() {
        return Err(ExifError::NotAFile);
    }
    Ok(())
}

fn writable_format(path: &Path) -> bool {
    let extension_ok = matches!(
        path.extension()
            .and_then(|extension| extension.to_str())
            .map(|extension| extension.to_ascii_lowercase())
            .as_deref(),
        Some("jpg" | "jpeg" | "png" | "webp")
    );
    extension_ok
        && matches!(
            image::ImageReader::open(path)
                .ok()
                .and_then(|reader| reader.with_guessed_format().ok())
                .and_then(|reader| reader.format()),
            Some(image::ImageFormat::Jpeg | image::ImageFormat::Png | image::ImageFormat::WebP)
        )
}

/// Whether a non-empty value is a valid EXIF `DateTimeOriginal` string.
pub fn valid_datetime(value: &str) -> bool {
    let value = value.trim();
    value.is_empty() || chrono::NaiveDateTime::parse_from_str(value, "%Y:%m:%d %H:%M:%S").is_ok()
}

fn ascii_field(exif: &exif::Exif, tag: exif::Tag) -> String {
    exif.fields()
        .find(|field| field.tag == tag)
        .and_then(|field| match &field.value {
            exif::Value::Ascii(values) if !values.is_empty() => Some(
                String::from_utf8_lossy(&values[0])
                    .trim_end_matches('\0')
                    .trim()
                    .to_string(),
            ),
            _ => None,
        })
        .unwrap_or_default()
}

fn ifd_label(index: u16) -> String {
    match index {
        0 => "Primary".to_string(),
        1 => "Thumbnail".to_string(),
        2 => "GPS".to_string(),
        other => format!("IFD {other}"),
    }
}

fn truncate(mut value: String) -> String {
    if value.chars().count() > MAX_VALUE_CHARS {
        value = value.chars().take(MAX_VALUE_CHARS).collect::<String>();
        value.push('…');
    }
    value
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgba, RgbaImage};

    fn image_with_exif(extension: &str) -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join(format!("photo.{extension}"));
        let format = match extension {
            "jpg" => ImageFormat::Jpeg,
            "png" => ImageFormat::Png,
            "webp" => ImageFormat::WebP,
            _ => panic!("unsupported test format"),
        };
        if extension == "jpg" {
            image::RgbImage::from_pixel(8, 8, image::Rgb([10, 20, 30]))
                .save_with_format(&path, format)
                .expect("image writes");
        } else {
            RgbaImage::from_pixel(8, 8, Rgba([10, 20, 30, 255]))
                .save_with_format(&path, format)
                .expect("image writes");
        }

        let mut metadata = Metadata::new();
        metadata.set_tag(ExifTag::Make("TestCam".to_string()));
        metadata.set_tag(ExifTag::Model("Model X".to_string()));
        metadata.set_tag(ExifTag::ImageDescription(
            "Original description".to_string(),
        ));
        metadata.set_tag(ExifTag::Artist("Original Artist".to_string()));
        metadata.set_tag(ExifTag::DateTimeOriginal("2020:01:02 03:04:05".to_string()));
        metadata.set_tag(ExifTag::GPSLatitudeRef("N".to_string()));
        metadata.set_tag(ExifTag::GPSLongitudeRef("E".to_string()));
        metadata.write_to_file(&path).expect("metadata writes");
        (dir, path)
    }

    #[test]
    fn reads_and_edits_description_without_losing_other_tags() {
        let (_dir, path) = image_with_exif("jpg");
        let summary = read(&path).expect("metadata reads");
        assert!(summary.writable);
        assert_eq!(summary.editable.description, "Original description");
        assert!(summary.fields.iter().any(|field| field.tag == "Make"));

        let update = ExifUpdate {
            description: Some("Updated description".to_string()),
            artist: Some("New Artist".to_string()),
            copyright: Some("Copyright 2026".to_string()),
            date_time_original: None,
        };
        let summary = write(&path, &update).expect("metadata writes");
        assert_eq!(summary.editable.description, "Updated description");
        assert_eq!(summary.editable.artist, "New Artist");
        assert_eq!(summary.editable.copyright, "Copyright 2026");
        assert!(
            summary.fields.iter().any(|field| field.tag == "Make"),
            "unrelated tags survive the save"
        );
        assert!(backup_path(&path).is_file(), "a backup is created");
    }

    #[test]
    fn empty_values_remove_tags_and_keep_the_first_backup() {
        let (_dir, path) = image_with_exif("png");
        write(
            &path,
            &ExifUpdate {
                description: Some(String::new()),
                ..ExifUpdate::default()
            },
        )
        .expect("first save");
        let backup = backup_path(&path);
        let first_backup = fs::read(&backup).expect("backup reads");

        write(
            &path,
            &ExifUpdate {
                artist: Some("Second Artist".to_string()),
                ..ExifUpdate::default()
            },
        )
        .expect("second save");
        assert_eq!(
            fs::read(&backup).expect("backup rereads"),
            first_backup,
            "the original backup is never overwritten"
        );
        assert!(read(&path).expect("reread").editable.description.is_empty());
    }

    #[test]
    fn validates_exif_datetime_text() {
        assert!(valid_datetime(""));
        assert!(valid_datetime("2020:01:02 03:04:05"));
        assert!(valid_datetime(" 2020:01:02 03:04:05 "));
        assert!(!valid_datetime("2020-01-02"));
        assert!(!valid_datetime("2020:02:31 00:00:00"));
    }

    #[test]
    fn removes_gps_and_all_metadata_with_backups() {
        let (_dir, path) = image_with_exif("jpg");
        let summary = read(&path).expect("metadata reads");
        assert!(summary.has_gps, "the fixture has GPS refs");

        let summary = remove_gps(&path).expect("GPS removes");
        assert!(!summary.has_gps);
        assert!(
            summary.fields.iter().any(|field| field.tag == "Make"),
            "non-GPS tags survive"
        );

        let summary = clear_metadata(&path).expect("metadata clears");
        assert!(summary.fields.is_empty());
        assert!(summary.editable.description.is_empty());
        assert!(backup_path(&path).is_file(), "a backup is created");
    }

    #[test]
    fn unsupported_and_missing_files_are_rejected() {
        let dir = tempfile::tempdir().expect("temp dir");
        let gif = dir.path().join("photo.gif");
        RgbaImage::from_pixel(2, 2, Rgba([1, 2, 3, 255]))
            .save_with_format(&gif, ImageFormat::Gif)
            .expect("gif writes");
        let summary = read(&gif).expect("gif metadata reads");
        assert!(!summary.writable);
        assert!(matches!(
            write(
                &gif,
                &ExifUpdate {
                    description: Some("x".to_string()),
                    ..ExifUpdate::default()
                }
            ),
            Err(ExifError::UnsupportedFormat)
        ));
        assert!(matches!(
            read(dir.path().join("missing.jpg").as_path()),
            Err(ExifError::NotFound)
        ));
    }

    #[cfg(unix)]
    #[test]
    fn symbolic_links_are_rejected() {
        let (_dir, path) = image_with_exif("webp");
        let link = path.with_file_name("linked.webp");
        std::os::unix::fs::symlink(&path, &link).expect("symlink");
        assert!(matches!(
            write(
                &link,
                &ExifUpdate {
                    description: Some("x".to_string()),
                    ..ExifUpdate::default()
                }
            ),
            Err(ExifError::Symlink)
        ));
    }
}

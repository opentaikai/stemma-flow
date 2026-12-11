//! Copies external media files into the tree's `media/` folder.

use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use crate::error::AppError;
use crate::media_path;

/// The result of localising a media file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopiedMedia {
    /// Portable path stored in the media record.
    pub stored_path: String,
    /// Absolute destination only when a new copy was created.
    pub created: Option<PathBuf>,
}

const MAX_SYNC_COPY_BYTES: u64 = 100 * 1024 * 1024;
const MAX_STEM_CHARS: usize = 80;
const MAX_EXTENSION_CHARS: usize = 16;

/// Copies `source` under `<tree_dir>/media/`, choosing a collision-free name.
///
/// Files already inside the tree are returned without being duplicated.
pub fn copy_into_tree(tree_dir: &Path, source: &Path) -> Result<CopiedMedia, AppError> {
    let metadata = fs::metadata(source)?;
    if !metadata.is_file() {
        return Err(AppError::validation("choose a media file"));
    }
    if metadata.len() > MAX_SYNC_COPY_BYTES {
        return Err(AppError::validation(
            "this file is too large to copy into the tree; link it instead",
        ));
    }

    let source_abs = fs::canonicalize(source)?;
    let tree_abs = fs::canonicalize(tree_dir).unwrap_or_else(|_| tree_dir.to_path_buf());
    if let Ok(relative) = source_abs.strip_prefix(&tree_abs)
        && !relative.as_os_str().is_empty()
    {
        return Ok(CopiedMedia {
            stored_path: media_path::store(Some(&tree_abs), &source_abs.to_string_lossy()),
            created: None,
        });
    }

    let media_dir = tree_abs.join("media");
    fs::create_dir_all(&media_dir)?;
    let (stem, extension) = media_file_names(source);

    for index in 0.. {
        let suffix = if index == 0 {
            String::new()
        } else {
            format!("-{index}")
        };
        let target = media_dir.join(format!("{stem}{suffix}{extension}"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
        {
            Ok(mut file) => {
                let result = copy_contents(source, &mut file);
                drop(file);
                if let Err(error) = result {
                    let _ = fs::remove_file(&target);
                    return Err(error);
                }
                if let Err(error) = fs::set_permissions(&target, metadata.permissions()) {
                    let _ = fs::remove_file(&target);
                    return Err(error.into());
                }
                let stored_path = media_path::store(Some(&tree_abs), &target.to_string_lossy());
                return Ok(CopiedMedia {
                    stored_path,
                    created: Some(target),
                });
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error.into()),
        }
    }

    Err(AppError::validation("could not choose a media file name"))
}

fn copy_contents(source: &Path, target: &mut fs::File) -> Result<(), AppError> {
    let mut input = fs::File::open(source)?;
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = input.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        target.write_all(&buffer[..read])?;
    }
    target.flush()?;
    Ok(())
}

fn media_file_names(source: &Path) -> (String, String) {
    let stem = source
        .file_stem()
        .and_then(|stem| stem.to_str())
        .map(sanitize_name)
        .filter(|stem| !stem.is_empty())
        .unwrap_or_else(|| "media".to_string());
    let extension = source
        .extension()
        .and_then(|extension| extension.to_str())
        .map(sanitize_name)
        .filter(|extension| !extension.is_empty())
        .map(|extension| format!(".{}", truncate_chars(&extension, MAX_EXTENSION_CHARS)))
        .unwrap_or_default();
    (truncate_chars(&stem, MAX_STEM_CHARS), extension)
}

fn sanitize_name(value: &str) -> String {
    let mut result = String::with_capacity(value.len());
    for character in value.chars() {
        if character.is_ascii_alphanumeric() || matches!(character, '-' | '_') {
            result.push(character);
        } else if character == '.' {
            result.push('.');
        } else {
            result.push('_');
        }
    }
    result.trim_matches('.').to_string()
}

fn truncate_chars(value: &str, limit: usize) -> String {
    value.chars().take(limit).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree() -> tempfile::TempDir {
        tempfile::tempdir().expect("temp tree")
    }

    fn source(dir: &Path, name: &str, contents: &[u8]) -> PathBuf {
        let path = dir.join(name);
        fs::write(&path, contents).expect("source writes");
        path
    }

    #[test]
    fn copies_external_files_into_media() {
        let tree = tree();
        let outside = tempfile::tempdir().expect("outside");
        let source = source(outside.path(), "photo.jpg", b"jpeg bytes");

        let copied = copy_into_tree(tree.path(), &source).expect("copy");
        assert_eq!(copied.stored_path, "media/photo.jpg");
        assert_eq!(
            fs::read(tree.path().join("media/photo.jpg")).expect("copy reads"),
            b"jpeg bytes"
        );
        assert!(source.is_file(), "the original stays in place");
        assert!(copied.created.is_some());
    }

    #[test]
    fn collisions_get_numeric_suffixes() {
        let tree = tree();
        let outside = tempfile::tempdir().expect("outside");
        let first = source(outside.path(), "photo.jpg", b"one");
        let second_dir = outside.path().join("second");
        fs::create_dir_all(&second_dir).expect("second dir");
        let second = source(&second_dir, "photo.jpg", b"two");

        assert_eq!(
            copy_into_tree(tree.path(), &first)
                .expect("first")
                .stored_path,
            "media/photo.jpg"
        );
        assert_eq!(
            copy_into_tree(tree.path(), &second)
                .expect("second")
                .stored_path,
            "media/photo-1.jpg"
        );
    }

    #[test]
    fn sanitises_names_and_does_not_duplicate_tree_files() {
        let tree = tree();
        let outside = tempfile::tempdir().expect("outside");
        let odd = source(outside.path(), "bad name?.png", b"png");
        assert_eq!(
            copy_into_tree(tree.path(), &odd).expect("copy").stored_path,
            "media/bad_name_.png"
        );

        let inside_dir = tree.path().join("media");
        fs::create_dir_all(&inside_dir).expect("media dir");
        let inside = source(&inside_dir, "already.png", b"already");
        let copied = copy_into_tree(tree.path(), &inside).expect("inside");
        assert_eq!(copied.stored_path, "media/already.png");
        assert!(copied.created.is_none());
    }

    #[test]
    fn rejects_missing_files_and_directories() {
        let tree = tree();
        let outside = tempfile::tempdir().expect("outside");
        assert!(copy_into_tree(tree.path(), &outside.path().join("missing.jpg")).is_err());
        assert!(copy_into_tree(tree.path(), outside.path()).is_err());
    }
}

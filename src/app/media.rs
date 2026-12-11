//! Media and album actions.

use std::fs;
use std::path::{Path, PathBuf};

use crate::db::albums::{self as album_store, AlbumDraft, AlbumSummary};
use crate::db::media::{
    self as media_store, MediaDraft, MediaLinkSummary, MediaOwner, MediaRecord, MediaSummary,
};
use crate::error::AppError;

use super::{StemmaApp, UiStatus};

impl StemmaApp {
    /// Lists every media record.
    pub(crate) fn list_media(&self) -> Result<Vec<MediaSummary>, AppError> {
        let conn = self.tree.conn()?;
        Ok(media_store::list_media_with_base(
            &conn,
            self.active_db().and_then(Path::parent),
        )?)
    }

    /// Loads one media record for editing.
    pub(crate) fn load_media(&self, id: &str) -> Result<Option<MediaRecord>, AppError> {
        let conn = self.tree.conn()?;
        Ok(media_store::load_media(&conn, id)?)
    }

    /// Inserts or updates a media record without copying the file.
    #[cfg(test)]
    pub(crate) fn save_media(&mut self, draft: &MediaDraft) -> Result<String, AppError> {
        self.save_media_with_storage(draft, false)
    }

    /// Inserts or updates a media record, optionally copying the file into the tree.
    pub(crate) fn save_media_with_storage(
        &mut self,
        draft: &MediaDraft,
        copy_into_tree: bool,
    ) -> Result<String, AppError> {
        let tree_base = self.active_db().and_then(Path::parent);
        let (stored_draft, created) = if copy_into_tree {
            let tree_dir = tree_base.ok_or(AppError::NoTree)?;
            let source = crate::media_path::resolve(Some(tree_dir), &draft.file_path);
            let copied = crate::media_copy::copy_into_tree(tree_dir, &source)?;
            (
                MediaDraft {
                    file_path: copied.stored_path,
                    ..draft.clone()
                },
                copied.created,
            )
        } else {
            (draft.clone(), None)
        };

        let conn = self.tree.conn()?;
        let saved = media_store::save_media_with_base(&conn, &stored_draft, tree_base);
        drop(conn);
        match saved {
            Ok(id) => {
                self.set_status(UiStatus::success(if created.is_some() {
                    "status.media_copied"
                } else {
                    "status.media_saved"
                }));
                Ok(id)
            }
            Err(error) => {
                if let Some(path) = created {
                    let _ = fs::remove_file(path);
                }
                Err(error.into())
            }
        }
    }

    /// Points an existing media record at a new file while preserving its links.
    pub(crate) fn relink_media(&mut self, media_id: &str, file_path: &str) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        let record = media_store::load_media(&conn, media_id)?
            .ok_or_else(|| crate::db::DbError::not_found("media", media_id))?;
        let format = media_store::inferred_format(file_path)
            .or(record.format)
            .unwrap_or_default();
        let draft = MediaDraft {
            id: Some(record.id),
            file_path: file_path.to_string(),
            format,
            caption: record.caption.unwrap_or_default(),
            notes: record.notes.unwrap_or_default(),
        };
        media_store::save_media_with_base(&conn, &draft, self.active_db().and_then(Path::parent))?;
        drop(conn);
        self.set_status(UiStatus::success("status.media_relinked"));
        Ok(())
    }

    /// Sets or clears a person's primary portrait.
    pub(crate) fn set_portrait(
        &mut self,
        person_id: &str,
        media_id: Option<&str>,
    ) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        media_store::set_portrait(&conn, person_id, media_id)?;
        drop(conn);
        self.set_status(UiStatus::success("status.portrait_updated"));
        Ok(())
    }

    /// Resolves the best portrait path for each person.
    pub(crate) fn portrait_paths(
        &self,
    ) -> Result<std::collections::HashMap<String, PathBuf>, AppError> {
        let conn = self.tree.conn()?;
        Ok(media_store::portrait_paths(
            &conn,
            self.active_db().and_then(Path::parent),
        )?)
    }

    /// Deletes one media record and its links.
    pub(crate) fn delete_media(&mut self, id: &str) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        media_store::delete_media(&conn, id)?;
        drop(conn);
        self.set_status(UiStatus::success("status.media_deleted"));
        Ok(())
    }

    /// Lists general and per-person media albums.
    pub(crate) fn list_albums(&self, surname_first: bool) -> Result<Vec<AlbumSummary>, AppError> {
        let conn = self.tree.conn()?;
        Ok(album_store::list_albums(&conn, surname_first)?)
    }

    /// Inserts or updates an album.
    pub(crate) fn save_album(&mut self, draft: &AlbumDraft) -> Result<String, AppError> {
        let conn = self.tree.conn()?;
        let id = album_store::save_album(&conn, draft)?;
        drop(conn);
        self.set_status(UiStatus::success("status.album_saved"));
        Ok(id)
    }

    /// Deletes an album; its media records are kept.
    pub(crate) fn delete_album(&mut self, id: &str) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        album_store::delete_album(&conn, id)?;
        drop(conn);
        self.set_status(UiStatus::success("status.album_deleted"));
        Ok(())
    }

    /// Lists the ordered media in one album.
    pub(crate) fn list_album_media(&self, album_id: &str) -> Result<Vec<MediaSummary>, AppError> {
        let conn = self.tree.conn()?;
        Ok(album_store::list_album_media_with_base(
            &conn,
            album_id,
            self.active_db().and_then(Path::parent),
        )?)
    }

    /// Adds a media record to an album.
    pub(crate) fn add_media_to_album(
        &mut self,
        album_id: &str,
        media_id: &str,
    ) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        album_store::add_to_album(&conn, album_id, media_id)?;
        drop(conn);
        self.set_status(UiStatus::success("status.added_to_album"));
        Ok(())
    }

    /// Removes a media record from an album.
    pub(crate) fn remove_media_from_album(
        &mut self,
        album_id: &str,
        media_id: &str,
    ) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        album_store::remove_from_album(&conn, album_id, media_id)?;
        drop(conn);
        self.set_status(UiStatus::success("status.removed_from_album"));
        Ok(())
    }

    /// Moves a media record before another entry, or to the end.
    pub(crate) fn move_media_in_album(
        &mut self,
        album_id: &str,
        media_id: &str,
        before_id: Option<&str>,
    ) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        album_store::move_album_media(&conn, album_id, media_id, before_id)?;
        drop(conn);
        self.set_status(UiStatus::success("status.album_order_updated"));
        Ok(())
    }

    /// Lists the albums containing one media record.
    pub(crate) fn albums_for_media(
        &self,
        media_id: &str,
        surname_first: bool,
    ) -> Result<Vec<AlbumSummary>, AppError> {
        let conn = self.tree.conn()?;
        Ok(album_store::albums_for_media(
            &conn,
            media_id,
            surname_first,
        )?)
    }

    /// Lists media attached to one record.
    pub(crate) fn list_owner_media(
        &self,
        owner: &MediaOwner,
    ) -> Result<Vec<MediaSummary>, AppError> {
        let conn = self.tree.conn()?;
        Ok(media_store::list_owner_media_with_base(
            &conn,
            owner,
            self.active_db().and_then(Path::parent),
        )?)
    }

    /// Attaches media to one record.
    pub(crate) fn attach_media(
        &mut self,
        media_id: &str,
        owner: &MediaOwner,
    ) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        media_store::attach_media(&conn, media_id, owner)?;
        drop(conn);
        self.set_status(UiStatus::success("status.media_attached"));
        Ok(())
    }

    /// Detaches media from one record.
    pub(crate) fn detach_media(
        &mut self,
        media_id: &str,
        owner: &MediaOwner,
    ) -> Result<(), AppError> {
        let conn = self.tree.conn()?;
        media_store::detach_media(&conn, media_id, owner)?;
        drop(conn);
        self.set_status(UiStatus::success("status.media_detached"));
        Ok(())
    }

    /// Lists the records using one media item.
    pub(crate) fn list_media_links(
        &self,
        media_id: &str,
        surname_first: bool,
    ) -> Result<Vec<MediaLinkSummary>, AppError> {
        let conn = self.tree.conn()?;
        Ok(media_store::list_media_links(
            &conn,
            media_id,
            surname_first,
        )?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::create_tree;
    use std::fs;

    #[test]
    fn copy_storage_writes_a_relative_media_path() -> Result<(), AppError> {
        let tree = tempfile::tempdir()?;
        let db = tree.path().join("tree.db");
        create_tree(&db)?;
        let outside = tempfile::tempdir()?;
        let source = outside.path().join("photo.jpg");
        fs::write(&source, b"jpeg bytes")?;

        let mut app = StemmaApp::new();
        app.activate_tree(&db);
        let id = app.save_media_with_storage(
            &MediaDraft {
                file_path: source.to_string_lossy().to_string(),
                caption: "Photo".to_string(),
                ..MediaDraft::default()
            },
            true,
        )?;
        let record = app.load_media(&id)?.expect("media record");
        assert!(record.file_path.starts_with("media/"));
        assert!(tree.path().join(&record.file_path).is_file());
        assert!(source.is_file(), "the original is kept");
        Ok(())
    }

    #[test]
    fn failed_database_save_removes_the_copied_file() -> Result<(), AppError> {
        let tree = tempfile::tempdir()?;
        let db = tree.path().join("tree.db");
        create_tree(&db)?;
        let outside = tempfile::tempdir()?;
        let source = outside.path().join("photo.jpg");
        fs::write(&source, b"jpeg bytes")?;

        let mut app = StemmaApp::new();
        app.activate_tree(&db);
        let result = app.save_media_with_storage(
            &MediaDraft {
                id: Some("missing".to_string()),
                file_path: source.to_string_lossy().to_string(),
                ..MediaDraft::default()
            },
            true,
        );
        assert!(result.is_err());
        let media_dir = tree.path().join("media");
        let entries = fs::read_dir(&media_dir)
            .map(|entries| entries.count())
            .unwrap_or(0);
        assert_eq!(entries, 0, "the copied file is removed on failure");
        Ok(())
    }
}

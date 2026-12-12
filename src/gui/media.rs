//! Media tab, thumbnail cache and reusable attachment dialog.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;

use egui::{
    Color32, ColorImage, Context, Rect, RichText, TextureHandle, TextureOptions, Ui, Vec2, Window,
};
use image::ImageDecoder as _;

use crate::db::Person;
use crate::db::albums::{AlbumDraft, AlbumSummary};
use crate::db::media::{MediaDraft, MediaLinkSummary, MediaOwner, MediaRecord, MediaSummary};
use crate::gui::inspector::person_label;
use crate::gui::media_exif;
use crate::i18n::{tr, tr_args, trn};

const THUMB_SIZE: f32 = 64.0;
const THUMB_PIXELS: u32 = 128;
const THUMB_CACHE_LIMIT: usize = 256;
const THUMB_MAX_IN_FLIGHT: usize = 2;
const THUMB_MAX_SOURCE_PIXELS: u64 = 100_000_000;
const MAX_CHOICES: usize = 24;

/// One decoded thumbnail or a cached failure.
struct CachedThumb {
    texture: Option<TextureHandle>,
    last_used: u64,
}

struct ThumbResult {
    path: PathBuf,
    image: Option<ColorImage>,
}

/// Background decoder for media thumbnails.
struct ThumbWorker {
    requests: Sender<PathBuf>,
    results: Receiver<ThumbResult>,
}

impl ThumbWorker {
    fn spawn() -> Option<Self> {
        let (request_tx, request_rx) = channel::<PathBuf>();
        let (result_tx, result_rx) = channel::<ThumbResult>();
        thread::Builder::new()
            .name("media-thumbnails".to_string())
            .spawn(move || {
                for path in request_rx {
                    let image = load_thumbnail(&path);
                    if result_tx.send(ThumbResult { path, image }).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self {
            requests: request_tx,
            results: result_rx,
        })
    }
}

fn load_thumbnail(path: &Path) -> Option<ColorImage> {
    let (width, height) = image::image_dimensions(path).ok()?;
    if u64::from(width) * u64::from(height) > THUMB_MAX_SOURCE_PIXELS {
        return None;
    }
    let mut decoder = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .into_decoder()
        .ok()?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut image = image::DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(orientation);
    let thumbnail = image.thumbnail(THUMB_PIXELS, THUMB_PIXELS);
    let rgba = thumbnail.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, &rgba.into_raw()))
}

/// Cached image previews keyed by external file path.
#[derive(Default)]
pub struct ThumbnailCache {
    entries: HashMap<PathBuf, CachedThumb>,
    pending: HashSet<PathBuf>,
    worker: Option<ThumbWorker>,
    worker_failed: bool,
    clock: u64,
}

impl ThumbnailCache {
    fn thumbnail(&mut self, ctx: &Context, path: &Path) -> Option<TextureHandle> {
        self.poll(ctx);
        if let Some(entry) = self.entries.get_mut(path) {
            self.clock = self.clock.wrapping_add(1);
            entry.last_used = self.clock;
            return entry.texture.clone();
        }
        if !self.pending.contains(path) && self.pending.len() < THUMB_MAX_IN_FLIGHT {
            if self.worker.is_none() && !self.worker_failed {
                self.worker = ThumbWorker::spawn();
                self.worker_failed = self.worker.is_none();
            }
            let queued = self
                .worker
                .as_ref()
                .is_some_and(|worker| worker.requests.send(path.to_path_buf()).is_ok());
            if queued {
                self.pending.insert(path.to_path_buf());
            } else if !self.worker_failed {
                self.worker = None;
                self.worker_failed = true;
                self.pending.clear();
            }
        }
        if !self.pending.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        None
    }

    fn poll(&mut self, ctx: &Context) {
        let results: Vec<ThumbResult> = match &self.worker {
            Some(worker) => worker.results.try_iter().collect(),
            None => return,
        };
        if results.is_empty() {
            return;
        }
        for result in results {
            self.pending.remove(&result.path);
            let texture = result.image.map(|image| {
                ctx.load_texture(
                    format!("media-thumb:{}", result.path.display()),
                    image,
                    TextureOptions::LINEAR,
                )
            });
            self.insert(result.path, texture);
        }
        ctx.request_repaint();
    }

    /// Drops a cached thumbnail, e.g. after its source metadata changed.
    pub fn invalidate(&mut self, path: &Path) {
        self.entries.remove(path);
        self.pending.remove(path);
    }

    fn insert(&mut self, path: PathBuf, texture: Option<TextureHandle>) {
        self.clock = self.clock.wrapping_add(1);
        let last_used = self.clock;
        self.entries
            .insert(path, CachedThumb { texture, last_used });
        while self.entries.len() > THUMB_CACHE_LIMIT {
            let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(path, _)| path.clone())
            else {
                break;
            };
            self.entries.remove(&oldest);
        }
    }
}

/// A place buffered as text while the media editor is open.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaEdit {
    pub id: Option<String>,
    pub file_path: String,
    pub format: String,
    pub caption: String,
    pub notes: String,
    pub copy_into_tree: bool,
}

impl MediaEdit {
    pub fn from_record(record: &MediaRecord) -> Self {
        Self {
            id: Some(record.id.clone()),
            file_path: record.file_path.clone(),
            format: record.format.clone().unwrap_or_default(),
            caption: record.caption.clone().unwrap_or_default(),
            notes: record.notes.clone().unwrap_or_default(),
            copy_into_tree: false,
        }
    }

    pub fn to_draft(&self) -> MediaDraft {
        MediaDraft {
            id: self.id.clone(),
            file_path: self.file_path.clone(),
            format: self.format.clone(),
            caption: self.caption.clone(),
            notes: self.notes.clone(),
        }
    }
}

/// An album buffered for editing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AlbumEdit {
    pub id: Option<String>,
    pub name: String,
    pub description: String,
    pub person_id: Option<String>,
}

impl AlbumEdit {
    pub fn from_summary(album: &AlbumSummary) -> Self {
        Self {
            id: Some(album.id.clone()),
            name: album.name.clone(),
            description: album.description.clone().unwrap_or_default(),
            person_id: album.person_id.clone(),
        }
    }

    pub fn to_draft(&self) -> AlbumDraft {
        AlbumDraft {
            id: self.id.clone(),
            name: self.name.clone(),
            description: self.description.clone(),
            person_id: self.person_id.clone(),
        }
    }
}

/// Payload used while dragging media rows.
#[derive(Debug, Clone, PartialEq, Eq)]
enum MediaDrag {
    Media(String),
    AlbumEntry { album_id: String, media_id: String },
}

/// What the user asked the shell to do from the Media tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaEvent {
    New,
    Select(String),
    Save {
        draft: Box<MediaDraft>,
        copy_into_tree: bool,
    },
    Delete(String),
    Browse,
    RepairMissing,
    SetPortrait {
        person_id: String,
        media_id: String,
    },
    ClearPortrait {
        person_id: String,
    },
    Detach {
        owner_type: String,
        owner_id: String,
    },
    Tasks {
        media_id: String,
        title: String,
    },
    SelectAlbum(Option<String>),
    NewAlbum,
    EditAlbum(String),
    SaveAlbum(Box<AlbumDraft>),
    DeleteAlbum(String),
    AddToAlbum {
        album_id: String,
        media_id: String,
    },
    RemoveFromAlbum {
        album_id: String,
        media_id: String,
    },
    MoveInAlbum {
        album_id: String,
        media_id: String,
        before_id: Option<String>,
    },
}

/// State owned by the window while the Media tab is open.
#[derive(Default)]
pub struct MediaState {
    pub media: Vec<MediaSummary>,
    pub selected: Option<String>,
    pub draft: MediaEdit,
    pub links: Vec<MediaLinkSummary>,
    pub filter: String,
    pub editing: bool,
    pub error: Option<String>,
    pub loaded: bool,
    pub thumbnails: ThumbnailCache,
    pub albums: Vec<AlbumSummary>,
    pub albums_loaded: bool,
    pub selected_album: Option<String>,
    pub album_media: Vec<MediaSummary>,
    pub album_edit: AlbumEdit,
    pub album_form: bool,
    pub album_person_search: String,
    pub album_confirm_delete: bool,
    pub album_error: Option<String>,
    pub media_albums: Vec<AlbumSummary>,
    pub exif: media_exif::MediaExifState,
}

/// Draws the Media tab and returns the action the window should apply.
pub fn show(
    ui: &mut Ui,
    state: &mut MediaState,
    people: &[Person],
    surname_first: bool,
    db_path: Option<&Path>,
) -> Option<MediaEvent> {
    let mut event = None;
    egui::Panel::left("media_list_panel")
        .resizable(true)
        .default_size(360.0)
        .show(ui, |ui| {
            albums_section(ui, state, people, surname_first, &mut event);
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(tr("common.filter"));
                ui.add(
                    egui::TextEdit::singleline(&mut state.filter)
                        .hint_text(tr("media.filter_hint")),
                );
                if ui
                    .add_enabled(
                        !state.filter.is_empty(),
                        egui::Button::new(tr("common.clear")),
                    )
                    .clicked()
                {
                    state.filter.clear();
                }
            });
            ui.horizontal(|ui| {
                if ui
                    .add(egui::Button::new(
                        RichText::new(tr("media.new_media")).strong(),
                    ))
                    .clicked()
                {
                    event = Some(MediaEvent::New);
                }
                if ui.button(tr("media.repair_missing")).clicked() {
                    event = Some(MediaEvent::RepairMissing);
                }
            });
            ui.separator();
            let filter = state.filter.trim().to_lowercase();
            let source = if state.selected_album.is_some() {
                &state.album_media
            } else {
                &state.media
            };
            let visible: Vec<MediaSummary> = source
                .iter()
                .filter(|media| {
                    filter.is_empty()
                        || media
                            .caption
                            .as_deref()
                            .unwrap_or_default()
                            .to_lowercase()
                            .contains(&filter)
                        || media.file_path.to_lowercase().contains(&filter)
                        || media
                            .format
                            .as_deref()
                            .unwrap_or_default()
                            .to_lowercase()
                            .contains(&filter)
                })
                .cloned()
                .collect();
            egui::ScrollArea::vertical()
                .id_salt("media_list")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if visible.is_empty() {
                        let label = if state.selected_album.is_some() {
                            "No media in this album."
                        } else {
                            "No media yet."
                        };
                        ui.label(RichText::new(label).weak().small());
                    }
                    let album_id = state.selected_album.clone();
                    for media in visible {
                        let selected = state.selected.as_deref() == Some(media.id.as_str());
                        let label = media
                            .caption
                            .clone()
                            .or_else(|| Some(display_path(&media.file_path)))
                            .unwrap_or_else(|| "(no caption)".to_string());
                        let payload = match &album_id {
                            Some(album_id) => MediaDrag::AlbumEntry {
                                album_id: album_id.clone(),
                                media_id: media.id.clone(),
                            },
                            None => MediaDrag::Media(media.id.clone()),
                        };
                        let mut clicked = false;
                        let mut remove = false;
                        let response = ui
                            .dnd_drag_source(
                                egui::Id::unique(("media_drag", media.id.as_str())),
                                payload,
                                |ui| {
                                    ui.horizontal(|ui| {
                                        thumbnail(ui, &mut state.thumbnails, &media);
                                        clicked = ui.selectable_label(selected, label).clicked();
                                        if media.missing {
                                            ui.label(
                                                RichText::new(tr("media.missing"))
                                                    .color(Color32::from_rgb(239, 68, 68))
                                                    .small(),
                                            );
                                        }
                                        ui.label(
                                            RichText::new(trn("media.links", media.link_count))
                                                .weak()
                                                .small(),
                                        );
                                        if album_id.is_some()
                                            && ui.small_button(tr("media.remove")).clicked()
                                        {
                                            remove = true;
                                        }
                                    });
                                },
                            )
                            .response;
                        if clicked {
                            event = Some(MediaEvent::Select(media.id.clone()));
                        }
                        if remove && let Some(album_id) = &album_id {
                            event = Some(MediaEvent::RemoveFromAlbum {
                                album_id: album_id.clone(),
                                media_id: media.id.clone(),
                            });
                        }
                        if let Some(dropped) = response.dnd_release_payload::<MediaDrag>() {
                            match &*dropped {
                                MediaDrag::AlbumEntry {
                                    album_id: source,
                                    media_id,
                                } if album_id.as_deref() == Some(source.as_str())
                                    && media_id != &media.id =>
                                {
                                    event = Some(MediaEvent::MoveInAlbum {
                                        album_id: source.clone(),
                                        media_id: media_id.clone(),
                                        before_id: Some(media.id.clone()),
                                    });
                                }
                                MediaDrag::AlbumEntry { media_id, .. } => {
                                    if let Some(target) = &album_id {
                                        event = Some(MediaEvent::AddToAlbum {
                                            album_id: target.clone(),
                                            media_id: media_id.clone(),
                                        });
                                    }
                                }
                                MediaDrag::Media(media_id) => {
                                    if let Some(target) = &album_id {
                                        event = Some(MediaEvent::AddToAlbum {
                                            album_id: target.clone(),
                                            media_id: media_id.clone(),
                                        });
                                    }
                                }
                            }
                        }
                        ui.separator();
                    }
                });
        });

    egui::CentralPanel::default().show(ui, |ui| {
        if !state.editing {
            ui.label(RichText::new(tr("media.select_prompt")).weak());
            return;
        }
        ui.heading(if state.draft.id.is_some() {
            tr("media.edit_media")
        } else {
            tr("media.new_media_heading")
        });
        if ui.button(tr("media.browse")).clicked() {
            event = Some(MediaEvent::Browse);
        }
        let missing_path = !state.draft.file_path.trim().is_empty()
            && !crate::media_path::resolve(db_path, &state.draft.file_path).is_file();
        if missing_path && ui.button(tr("media.locate")).clicked() {
            event = Some(MediaEvent::Browse);
        }
        egui::Grid::new("media_fields")
            .num_columns(2)
            .spacing([10.0, 6.0])
            .show(ui, |ui| {
                ui.label(RichText::new(tr("media.file_required")).strong());
                ui.text_edit_singleline(&mut state.draft.file_path);
                ui.end_row();

                ui.label(tr("media.storage"));
                if !state.draft.file_path.trim().is_empty()
                    && Path::new(state.draft.file_path.trim()).is_relative()
                {
                    ui.label(RichText::new(tr("media.stored_in_tree")).weak().small());
                } else {
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut state.draft.copy_into_tree, tr("media.copy_into_tree"));
                        ui.label(RichText::new(tr("media.copy_hint")).weak().small());
                    });
                }
                ui.end_row();

                ui.label(tr("media.format"));
                ui.text_edit_singleline(&mut state.draft.format);
                ui.end_row();

                ui.label(tr("media.caption"));
                ui.text_edit_singleline(&mut state.draft.caption);
                ui.end_row();

                ui.label(tr("media.notes"));
                ui.add(
                    egui::TextEdit::multiline(&mut state.draft.notes)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );
                ui.end_row();
            });
        let exif_path = if state.draft.file_path.trim().is_empty() {
            None
        } else {
            Some(crate::media_path::resolve(
                db_path,
                state.draft.file_path.trim(),
            ))
        };
        if let Some(saved) = media_exif::show(ui, &mut state.exif, exif_path.as_deref()) {
            state.thumbnails.invalidate(&saved);
        }
        if !state.draft.file_path.trim().is_empty()
            && !crate::media_path::resolve(db_path, &state.draft.file_path).is_file()
        {
            ui.label(
                RichText::new(tr("media.file_not_found"))
                    .color(Color32::from_rgb(239, 68, 68))
                    .small(),
            );
        }
        if !state.draft.file_path.trim().is_empty()
            && Path::new(state.draft.file_path.trim()).is_relative()
        {
            ui.label(RichText::new(tr("media.stored_relative")).weak().small());
        }
        if let Some(error) = &state.error {
            ui.label(
                RichText::new(error)
                    .color(ui.visuals().error_fg_color)
                    .small(),
            );
        }
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    !state.draft.file_path.trim().is_empty(),
                    egui::Button::new(RichText::new(tr("common.save")).strong()),
                )
                .clicked()
            {
                event = Some(MediaEvent::Save {
                    draft: Box::new(state.draft.to_draft()),
                    copy_into_tree: state.draft.copy_into_tree,
                });
            }
            if let Some(id) = state.draft.id.clone()
                && ui.button(tr("media.tasks")).clicked()
            {
                let label = if state.draft.caption.trim().is_empty() {
                    state.draft.file_path.trim()
                } else {
                    state.draft.caption.trim()
                };
                event = Some(MediaEvent::Tasks {
                    media_id: id,
                    title: tr_args("media.tasks_title", &[("label", label.to_string())]),
                });
            }
            if let Some(id) = state.draft.id.clone()
                && ui.button(tr("common.delete")).clicked()
            {
                event = Some(MediaEvent::Delete(id));
            }
        });
        ui.separator();
        ui.label(RichText::new(tr("media.linked_to")).strong());
        if state.links.is_empty() {
            ui.label(RichText::new(tr("media.not_attached")).weak().small());
        }
        for link in &state.links {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr_args(
                        "media.owner_line",
                        &[("kind", owner_type_label(&link.owner_type).to_string())],
                    ))
                    .weak()
                    .small(),
                );
                ui.label(&link.label);
                if link.owner_type == "person" {
                    if link.portrait {
                        ui.label(RichText::new(tr("media.portrait")).weak().small());
                        if ui.small_button(tr("common.clear")).clicked() {
                            event = Some(MediaEvent::ClearPortrait {
                                person_id: link.owner_id.clone(),
                            });
                        }
                    } else if crate::db::media::is_image_path(
                        &state.draft.file_path,
                        Some(state.draft.format.as_str()),
                    ) && let Some(media_id) = state.draft.id.clone()
                        && ui.small_button(tr("media.set_portrait")).clicked()
                    {
                        event = Some(MediaEvent::SetPortrait {
                            person_id: link.owner_id.clone(),
                            media_id,
                        });
                    }
                }
                if ui.small_button(tr("media.detach")).clicked() {
                    event = Some(MediaEvent::Detach {
                        owner_type: link.owner_type.clone(),
                        owner_id: link.owner_id.clone(),
                    });
                }
            });
        }

        ui.separator();
        ui.label(RichText::new(tr("media.albums")).strong());
        if state.media_albums.is_empty() {
            ui.label(RichText::new(tr("media.not_in_album")).weak().small());
        }
        for album in &state.media_albums {
            ui.horizontal(|ui| {
                ui.label(&album.name);
                if ui.small_button(tr("media.remove")).clicked()
                    && let Some(media_id) = &state.selected
                {
                    event = Some(MediaEvent::RemoveFromAlbum {
                        album_id: album.id.clone(),
                        media_id: media_id.clone(),
                    });
                }
            });
        }
        if let Some(media_id) = state.selected.clone() {
            let available: Vec<AlbumSummary> = state
                .albums
                .iter()
                .filter(|album| {
                    !state
                        .media_albums
                        .iter()
                        .any(|member| member.id == album.id)
                })
                .cloned()
                .collect();
            if !available.is_empty() {
                egui::ComboBox::from_id_salt("media_add_album")
                    .selected_text("Add to album\u{2026}")
                    .show_ui(ui, |ui| {
                        for album in available {
                            if ui.selectable_label(false, &album.name).clicked() {
                                event = Some(MediaEvent::AddToAlbum {
                                    album_id: album.id,
                                    media_id: media_id.clone(),
                                });
                            }
                        }
                    });
            }
        }
    });
    event
}

fn owner_type_label(kind: &str) -> &'static str {
    tr(match kind {
        "person" => "media.owner.person",
        "family" => "media.owner.family",
        "fact" => "media.owner.fact",
        "source" => "media.owner.source",
        "citation" => "media.owner.citation",
        "place" => "media.owner.place",
        _ => "media.owner.other",
    })
}

fn albums_section(
    ui: &mut Ui,
    state: &mut MediaState,
    people: &[Person],
    surname_first: bool,
    event: &mut Option<MediaEvent>,
) {
    ui.label(RichText::new(tr("media.albums")).strong());
    if ui.button(tr("media.new_album")).clicked() {
        *event = Some(MediaEvent::NewAlbum);
    }
    if ui
        .selectable_label(state.selected_album.is_none(), tr("media.all_media"))
        .clicked()
        && state.selected_album.is_some()
    {
        state.selected_album = None;
        *event = Some(MediaEvent::SelectAlbum(None));
    }
    let albums = state.albums.clone();
    egui::ScrollArea::vertical()
        .id_salt("media_album_list")
        .max_height(180.0)
        .show(ui, |ui| {
            for album in &albums {
                let selected = state.selected_album.as_deref() == Some(album.id.as_str());
                let label = match &album.person_name {
                    Some(person) => format!("{} \u{2014} {}", album.name, person),
                    None => album.name.clone(),
                };
                let mut clicked = false;
                let (_, dropped) = ui.dnd_drop_zone::<MediaDrag, _>(
                    egui::Frame::default().inner_margin(2.0),
                    |ui| {
                        ui.horizontal(|ui| {
                            clicked = ui.selectable_label(selected, label).clicked();
                            ui.label(RichText::new(album.media_count.to_string()).weak().small());
                        });
                    },
                );
                if clicked {
                    state.selected_album = Some(album.id.clone());
                    *event = Some(MediaEvent::SelectAlbum(Some(album.id.clone())));
                }
                if let Some(payload) = dropped {
                    match &*payload {
                        MediaDrag::Media(media_id) => {
                            *event = Some(MediaEvent::AddToAlbum {
                                album_id: album.id.clone(),
                                media_id: media_id.clone(),
                            });
                        }
                        MediaDrag::AlbumEntry { album_id, media_id } => {
                            if album_id == &album.id {
                                *event = Some(MediaEvent::MoveInAlbum {
                                    album_id: album.id.clone(),
                                    media_id: media_id.clone(),
                                    before_id: None,
                                });
                            } else {
                                *event = Some(MediaEvent::AddToAlbum {
                                    album_id: album.id.clone(),
                                    media_id: media_id.clone(),
                                });
                            }
                        }
                    }
                }
            }
        });
    if state.album_form {
        album_form(ui, state, people, surname_first, event);
    } else if let Some(error) = &state.album_error {
        ui.label(
            RichText::new(error)
                .color(ui.visuals().error_fg_color)
                .small(),
        );
    }
}

fn album_form(
    ui: &mut Ui,
    state: &mut MediaState,
    people: &[Person],
    surname_first: bool,
    event: &mut Option<MediaEvent>,
) {
    ui.separator();
    ui.label(
        RichText::new(if state.album_edit.id.is_some() {
            tr("media.edit_album")
        } else {
            tr("media.new_album_heading")
        })
        .strong(),
    );
    egui::Grid::new("album_fields")
        .num_columns(2)
        .spacing([8.0, 4.0])
        .show(ui, |ui| {
            ui.label(RichText::new(tr("media.name_required")).strong());
            ui.text_edit_singleline(&mut state.album_edit.name);
            ui.end_row();

            ui.label(tr("media.description"));
            ui.add(
                egui::TextEdit::multiline(&mut state.album_edit.description)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            );
            ui.end_row();
        });

    let selected_name = state
        .album_edit
        .person_id
        .as_deref()
        .and_then(|id| people.iter().find(|person| person.id == id))
        .map(|person| person_label(person, surname_first));
    ui.horizontal(|ui| {
        ui.label(tr("media.person"));
        if let Some(name) = &selected_name {
            ui.label(name);
            if ui.small_button(tr("common.clear")).clicked() {
                state.album_edit.person_id = None;
            }
        } else {
            ui.label(RichText::new(tr("media.general_album")).weak().small());
        }
    });

    ui.add(
        egui::TextEdit::singleline(&mut state.album_person_search)
            .hint_text(tr("media.search_people_hint")),
    );
    let needle = state.album_person_search.trim().to_lowercase();
    if !needle.is_empty() {
        egui::ScrollArea::vertical()
            .id_salt("album_person_choices")
            .max_height(120.0)
            .show(ui, |ui| {
                for person in people
                    .iter()
                    .filter(|person| {
                        person_label(person, surname_first)
                            .to_lowercase()
                            .contains(&needle)
                    })
                    .take(8)
                {
                    if ui
                        .selectable_label(false, person_label(person, surname_first))
                        .clicked()
                    {
                        state.album_edit.person_id = Some(person.id.clone());
                        state.album_person_search.clear();
                    }
                }
            });
    }

    if let Some(error) = &state.album_error {
        ui.label(
            RichText::new(error)
                .color(ui.visuals().error_fg_color)
                .small(),
        );
    }
    ui.horizontal(|ui| {
        if ui
            .add_enabled(
                !state.album_edit.name.trim().is_empty(),
                egui::Button::new(RichText::new(tr("common.save")).strong()),
            )
            .clicked()
        {
            *event = Some(MediaEvent::SaveAlbum(Box::new(state.album_edit.to_draft())));
        }
        if state.album_edit.id.is_some() {
            if state.album_confirm_delete {
                if ui.button(tr("media.delete_album")).clicked()
                    && let Some(id) = &state.album_edit.id
                {
                    *event = Some(MediaEvent::DeleteAlbum(id.clone()));
                }
                if ui.button(tr("media.cancel_delete")).clicked() {
                    state.album_confirm_delete = false;
                }
            } else if ui.button(tr("common.delete")).clicked() {
                state.album_confirm_delete = true;
            }
        }
        if ui.button(tr("common.cancel")).clicked() {
            state.album_form = false;
            state.album_confirm_delete = false;
            state.album_error = None;
        }
    });
    if state.album_confirm_delete {
        ui.label(
            RichText::new(tr("media.delete_album_confirm"))
                .color(ui.visuals().error_fg_color)
                .small(),
        );
    }
}

/// State owned by the reusable attach dialog.
pub struct MediaAttachState {
    pub owner: MediaOwner,
    pub title: String,
    pub attached: Vec<MediaSummary>,
    pub choices: Vec<MediaSummary>,
    pub search: String,
    pub error: Option<String>,
    pub copy_into_tree: bool,
    pub thumbnails: ThumbnailCache,
}

/// What the media attachment dialog asks the shell to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MediaAttachOutcome {
    Attach(String),
    Detach(String),
    AddFromFile { copy_into_tree: bool },
    Close,
}

impl MediaAttachState {
    pub fn new(owner: MediaOwner, title: String) -> Self {
        Self {
            owner,
            title,
            attached: Vec::new(),
            choices: Vec::new(),
            search: String::new(),
            error: None,
            copy_into_tree: false,
            thumbnails: ThumbnailCache::default(),
        }
    }
}

/// Draws the attachment dialog; `None` keeps it open.
pub fn show_attach(ctx: &Context, state: &mut MediaAttachState) -> Option<MediaAttachOutcome> {
    let mut outcome = None;
    let mut open = true;
    Window::new(&state.title)
        .id(egui::Id::unique("media_attach_window"))
        .collapsible(false)
        .resizable(true)
        .default_width(460.0)
        .open(&mut open)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button(tr("media.add_from_file")).clicked() {
                    outcome = Some(MediaAttachOutcome::AddFromFile {
                        copy_into_tree: state.copy_into_tree,
                    });
                }
                ui.checkbox(&mut state.copy_into_tree, tr("media.copy_into_tree"));
            });
            if state.attached.is_empty() {
                ui.label(RichText::new(tr("media.no_media_attached")).weak().small());
            }
            for media in &state.attached {
                ui.horizontal(|ui| {
                    thumbnail(ui, &mut state.thumbnails, media);
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new(
                                media
                                    .caption
                                    .clone()
                                    .unwrap_or_else(|| display_path(&media.file_path)),
                            )
                            .strong(),
                        );
                        ui.label(RichText::new(&media.file_path).weak().small());
                        if media.missing {
                            ui.label(
                                RichText::new(tr("media.file_missing"))
                                    .color(Color32::from_rgb(239, 68, 68))
                                    .small(),
                            );
                        }
                    });
                    if ui.small_button(tr("media.detach")).clicked() {
                        outcome = Some(MediaAttachOutcome::Detach(media.id.clone()));
                    }
                });
                ui.separator();
            }

            ui.label(RichText::new(tr("media.attach_existing")).strong());
            ui.add(
                egui::TextEdit::singleline(&mut state.search).hint_text(tr("media.search_hint")),
            );
            let needle = state.search.trim().to_lowercase();
            let choices: Vec<MediaSummary> = state
                .choices
                .iter()
                .filter(|media| {
                    needle.is_empty()
                        || media
                            .caption
                            .as_deref()
                            .unwrap_or_default()
                            .to_lowercase()
                            .contains(&needle)
                        || media.file_path.to_lowercase().contains(&needle)
                })
                .take(MAX_CHOICES)
                .cloned()
                .collect();
            egui::ScrollArea::vertical()
                .id_salt("media_choices")
                .max_height(180.0)
                .show(ui, |ui| {
                    if choices.is_empty() {
                        ui.label(RichText::new(tr("common.no_matches")).weak().small());
                    }
                    for media in choices {
                        ui.horizontal(|ui| {
                            thumbnail(ui, &mut state.thumbnails, &media);
                            ui.label(
                                media
                                    .caption
                                    .clone()
                                    .unwrap_or_else(|| display_path(&media.file_path)),
                            );
                            if ui.small_button(tr("media.attach")).clicked() {
                                outcome = Some(MediaAttachOutcome::Attach(media.id.clone()));
                            }
                        });
                    }
                });
            if let Some(error) = &state.error {
                ui.label(
                    RichText::new(error)
                        .color(ui.visuals().error_fg_color)
                        .small(),
                );
            }
        });
    if !open {
        return Some(MediaAttachOutcome::Close);
    }
    outcome
}

fn thumbnail(ui: &mut Ui, cache: &mut ThumbnailCache, media: &MediaSummary) {
    // The media list lays out every row; only decode thumbnails that are on screen.
    let probe = Rect::from_min_size(ui.cursor().min, Vec2::splat(THUMB_SIZE));
    let texture = if ui.is_rect_visible(probe) {
        cache.thumbnail(ui.ctx(), &media.resolved_path)
    } else {
        None
    };
    if let Some(texture) = texture {
        ui.add(
            egui::Image::new(&texture)
                .fit_to_exact_size(Vec2::splat(THUMB_SIZE))
                .corner_radius(4.0),
        );
    } else {
        let label = media
            .format
            .clone()
            .or_else(|| {
                std::path::Path::new(&media.file_path)
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .map(str::to_ascii_uppercase)
            })
            .unwrap_or_else(|| "FILE".to_string());
        let _ = ui.add_sized(
            [THUMB_SIZE, THUMB_SIZE],
            egui::Label::new(RichText::new(label).weak().small()),
        );
    }
}

fn display_path(path: &str) -> String {
    std::path::Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path)
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::media::MediaSummary;

    fn state() -> MediaState {
        MediaState {
            media: vec![MediaSummary {
                id: "m1".to_string(),
                file_path: "/definitely/missing/photo.jpg".to_string(),
                resolved_path: std::path::PathBuf::from("/definitely/missing/photo.jpg"),
                format: Some("jpg".to_string()),
                caption: Some("Photo".to_string()),
                link_count: 0,
                missing: true,
            }],
            selected: Some("m1".to_string()),
            draft: MediaEdit {
                id: Some("m1".to_string()),
                file_path: "/definitely/missing/photo.jpg".to_string(),
                format: "jpg".to_string(),
                caption: "Photo".to_string(),
                notes: String::new(),
                copy_into_tree: false,
            },
            editing: true,
            ..MediaState::default()
        }
    }

    #[test]
    fn media_tab_renders_headless() {
        let ctx = Context::default();
        let mut state = state();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            show(ui, &mut state, &[], false, None);
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty(), "the media tab paints");
    }

    #[test]
    fn media_albums_render_headless() {
        let ctx = Context::default();
        let mut state = state();
        state.albums = vec![AlbumSummary {
            id: "a1".to_string(),
            name: "Trip".to_string(),
            description: None,
            person_id: None,
            person_name: None,
            media_count: 1,
        }];
        state.selected_album = Some("a1".to_string());
        state.album_media = state.media.clone();
        state.album_form = true;
        state.album_edit = AlbumEdit {
            id: Some("a1".to_string()),
            name: "Trip".to_string(),
            ..AlbumEdit::default()
        };
        state.media_albums = state.albums.clone();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            show(ui, &mut state, &[], false, None);
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty(), "albums and their form paint");
    }

    #[test]
    fn thumbnails_downscale_and_fail_cleanly() {
        let path =
            std::env::temp_dir().join(format!("stemma-flow-thumb-{}.png", uuid::Uuid::new_v4()));
        image::RgbaImage::from_pixel(1000, 500, image::Rgba([10, 20, 30, 255]))
            .save(&path)
            .expect("png writes");

        let image = load_thumbnail(&path).expect("valid image decodes");
        assert!(image.width() <= THUMB_PIXELS as usize);
        assert!(image.height() <= THUMB_PIXELS as usize);
        assert!(load_thumbnail(std::path::Path::new("/definitely/missing/photo.jpg")).is_none());

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn thumbnails_apply_exif_orientation() {
        let path = std::env::temp_dir().join(format!(
            "stemma-flow-orientation-{}.jpg",
            uuid::Uuid::new_v4()
        ));
        image::RgbImage::from_pixel(40, 20, image::Rgb([10, 20, 30]))
            .save(&path)
            .expect("jpeg writes");
        let mut metadata = little_exif::metadata::Metadata::new();
        metadata.set_tag(little_exif::exif_tag::ExifTag::Orientation(vec![6]));
        metadata.write_to_file(&path).expect("orientation writes");

        let thumbnail = load_thumbnail(&path).expect("oriented image decodes");
        assert!(
            thumbnail.resolution()[1] > thumbnail.resolution()[0],
            "orientation 6 swaps the displayed dimensions"
        );

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn thumbnail_cache_loads_on_a_worker() {
        let path =
            std::env::temp_dir().join(format!("stemma-flow-thumb-{}.png", uuid::Uuid::new_v4()));
        image::RgbaImage::from_pixel(2, 2, image::Rgba([10, 20, 30, 255]))
            .save(&path)
            .expect("png writes");

        let ctx = Context::default();
        let mut cache = ThumbnailCache::default();
        assert!(
            cache.thumbnail(&ctx, &path).is_none(),
            "the first request is asynchronous"
        );
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while cache.thumbnail(&ctx, &path).is_none() {
            assert!(
                std::time::Instant::now() < deadline,
                "thumbnail worker timed out"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn thumbnail_cache_remembers_failed_loads() {
        let path = std::path::PathBuf::from("/definitely/missing/photo.jpg");
        let ctx = Context::default();
        let mut cache = ThumbnailCache::default();
        assert!(cache.thumbnail(&ctx, &path).is_none());

        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while cache.pending.contains(&path) {
            assert!(
                std::time::Instant::now() < deadline,
                "thumbnail worker timed out"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
            let _ = cache.thumbnail(&ctx, &path);
        }
        assert!(
            cache
                .entries
                .get(&path)
                .is_some_and(|entry| entry.texture.is_none()),
            "failed loads are cached so they are not retried"
        );
    }

    #[test]
    fn thumbnail_cache_evicts_the_least_recently_used() {
        let mut cache = ThumbnailCache::default();
        for index in 0..THUMB_CACHE_LIMIT + 5 {
            cache.insert(std::path::PathBuf::from(format!("thumb-{index}.png")), None);
        }
        assert_eq!(cache.entries.len(), THUMB_CACHE_LIMIT);
        assert!(
            !cache
                .entries
                .contains_key(std::path::Path::new("thumb-0.png"))
        );
        let newest = std::path::PathBuf::from(format!("thumb-{}.png", THUMB_CACHE_LIMIT + 4));
        assert!(cache.entries.contains_key(&newest));
    }

    #[test]
    fn attachment_dialog_renders_headless() {
        let ctx = Context::default();
        let mut state = MediaAttachState::new(
            MediaOwner::Person("p1".to_string()),
            "Media — Ada King".to_string(),
        );
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            show_attach(ui.ctx(), &mut state);
        });
        output.textures_delta.clear();
        assert!(!output.shapes.is_empty(), "the attachment dialog paints");
    }
}

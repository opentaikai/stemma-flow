//! Persistent user preferences stored in the OS configuration directory.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::people_columns::{PeopleColumnConfig, default_columns, sanitize_columns};
use crate::model::person_search::SavedPersonSearch;
use crate::model::print_profile::PrintProfiles;
use crate::model::report_format::ReportFormat;

const MAX_SAVED_SEARCHES: usize = 50;
const MAX_SAVED_SEARCH_NAME: usize = 80;

/// How the UI picks its light or dark visuals.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    Light,
    Dark,
    System,
}

/// Minimum interface font size in points.
pub const MIN_FONT_SIZE: f32 = 10.0;
/// Maximum interface font size in points.
pub const MAX_FONT_SIZE: f32 = 30.0;
/// Default interface font size in points.
pub const DEFAULT_FONT_SIZE: f32 = 20.0;

/// User preferences persisted to `stemma-flow/config.toml`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AppConfig {
    pub theme: ThemeMode,
    /// Rendered font size in points; the default is 20.0 and the baseline of
    /// 14.0 maps to zoom 1.0.
    pub font_size: f32,
    /// Show comma-separated place names from largest to smallest in
    /// read-only displays. Stored places and GEDCOM keep the original order.
    pub reverse_place_names: bool,
    /// Allow place-name lookups against OpenStreetMap Nominatim.
    pub allow_online_geocoding: bool,
    /// Allow OpenStreetMap raster tiles for the map tab.
    pub allow_online_map_tiles: bool,
    /// BCP 47-style locale code for the interface language.
    pub language: String,
    /// Visible columns, order and widths for the People view.
    #[serde(default = "default_columns")]
    pub people_columns: Vec<PeopleColumnConfig>,
    /// Named advanced-search rules shared by every tree.
    #[serde(default)]
    pub saved_searches: Vec<SavedPersonSearch>,
    /// Per-report print customization.
    #[serde(default)]
    pub print_profiles: PrintProfiles,
    /// Preferred file format for exported reports.
    #[serde(default)]
    pub report_format: ReportFormat,
    /// Name stamped on audit entries; empty falls back to "Local User".
    #[serde(default = "default_researcher_name")]
    pub researcher_name: String,
}

fn default_researcher_name() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "Local User".to_string())
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Light,
            font_size: DEFAULT_FONT_SIZE,
            reverse_place_names: false,
            allow_online_geocoding: false,
            allow_online_map_tiles: false,
            language: "en".to_string(),
            people_columns: default_columns(),
            saved_searches: Vec::new(),
            print_profiles: PrintProfiles::default(),
            report_format: ReportFormat::Html,
            researcher_name: default_researcher_name(),
        }
    }
}

/// A loaded configuration plus a non-fatal warning when the file was repaired.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadedConfig {
    pub config: AppConfig,
    pub warning: Option<ConfigWarning>,
}

/// Why the configuration file could not be used as-is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigWarning {
    /// The file was corrupt; the original was moved to `backup`.
    Corrupt {
        backup: PathBuf,
        write_error: Option<String>,
    },
    /// The file was corrupt but could not be moved aside; it was not overwritten.
    CorruptBackupFailed { error: String },
    /// The file could not be read for a reason other than corruption.
    ReadFailed { error: String },
    /// The file was missing and the defaults could not be written.
    DefaultWriteFailed { error: String },
}

impl ConfigWarning {
    /// User-facing text, localized with the active UI language.
    pub fn message(&self) -> String {
        match self {
            Self::Corrupt {
                backup,
                write_error,
            } => {
                let path = backup.display().to_string();
                match write_error {
                    Some(error) => crate::i18n::tr_args(
                        "status.config_corrupt_write_failed",
                        &[("path", path), ("error", error.clone())],
                    ),
                    None => crate::i18n::tr_args("status.config_corrupt", &[("path", path)]),
                }
            }
            Self::CorruptBackupFailed { error } => {
                crate::i18n::tr_args("status.config_backup_failed", &[("error", error.clone())])
            }
            Self::ReadFailed { error } => {
                crate::i18n::tr_args("status.config_read_failed", &[("error", error.clone())])
            }
            Self::DefaultWriteFailed { error } => {
                crate::i18n::tr_args("status.config_write_failed", &[("error", error.clone())])
            }
        }
    }
}

impl AppConfig {
    /// Reads `config.toml` from the OS config directory, falling back to
    /// defaults when it is missing or corrupt.
    pub fn load() -> AppConfig {
        Self::load_with_warning().config
    }

    /// Like [`Self::load`], but reports how a corrupt or unreadable file was
    /// handled so the caller can surface it.
    pub fn load_with_warning() -> LoadedConfig {
        match config_path() {
            Some(path) => Self::load_from_with_warning(&path),
            None => LoadedConfig {
                config: AppConfig::default(),
                warning: None,
            },
        }
    }

    /// Writes the config to the OS config directory; the caller surfaces
    /// failures (read-only filesystems, missing config dir) as status text.
    pub fn save(&self) -> Result<(), String> {
        match config_path() {
            Some(path) => self.save_to(&path),
            None => Err("no configuration directory available".to_string()),
        }
    }

    #[cfg(test)]
    fn load_from(path: &Path) -> AppConfig {
        Self::load_from_with_warning(path).config
    }

    fn load_from_with_warning(path: &Path) -> LoadedConfig {
        match fs::read_to_string(path) {
            Ok(text) => match toml::from_str::<AppConfig>(&text) {
                Ok(mut config) => {
                    config.sanitize();
                    LoadedConfig {
                        config,
                        warning: None,
                    }
                }
                Err(error) => Self::repair_corrupt(path, error.to_string()),
            },
            Err(error) if error.kind() == ErrorKind::NotFound => {
                let config = AppConfig::default();
                let warning = config
                    .save_to(path)
                    .err()
                    .map(|error| ConfigWarning::DefaultWriteFailed { error });
                LoadedConfig { config, warning }
            }
            Err(error) if error.kind() == ErrorKind::InvalidData => {
                Self::repair_corrupt(path, error.to_string())
            }
            Err(error) => LoadedConfig {
                config: AppConfig::default(),
                warning: Some(ConfigWarning::ReadFailed {
                    error: error.to_string(),
                }),
            },
        }
    }

    fn repair_corrupt(path: &Path, error: String) -> LoadedConfig {
        let config = AppConfig::default();
        match backup_corrupt(path) {
            Ok(backup) => {
                let write_error = config.save_to(path).err();
                LoadedConfig {
                    config,
                    warning: Some(ConfigWarning::Corrupt {
                        backup,
                        write_error,
                    }),
                }
            }
            Err(backup_error) => LoadedConfig {
                config,
                warning: Some(ConfigWarning::CorruptBackupFailed {
                    error: format!("{error}; backup failed: {backup_error}"),
                }),
            },
        }
    }

    fn save_to(&self, path: &Path) -> Result<(), String> {
        let text = toml::to_string_pretty(self).map_err(|error| error.to_string())?;
        let parent = path
            .parent()
            .ok_or_else(|| "config path has no parent directory".to_string())?;
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        let mut temp = path.as_os_str().to_owned();
        temp.push(".tmp");
        let temp_path = PathBuf::from(temp);
        fs::write(&temp_path, text).map_err(|error| error.to_string())?;
        fs::rename(&temp_path, path).map_err(|error| error.to_string())
    }

    /// Adds a saved search or replaces the rule with the same name.
    pub fn upsert_saved_search(&mut self, saved: SavedPersonSearch) {
        SavedPersonSearch::upsert(&mut self.saved_searches, saved);
        self.saved_searches = sanitize_saved_searches(std::mem::take(&mut self.saved_searches));
        self.print_profiles.sanitize();
    }

    /// Removes a saved search by name, returning whether one was removed.
    pub fn remove_saved_search(&mut self, name: &str) -> bool {
        let removed = SavedPersonSearch::remove(&mut self.saved_searches, name);
        if removed {
            self.saved_searches = sanitize_saved_searches(std::mem::take(&mut self.saved_searches));
        }
        removed
    }

    fn sanitize(&mut self) {
        if !self.font_size.is_finite() || !(MIN_FONT_SIZE..=MAX_FONT_SIZE).contains(&self.font_size)
        {
            self.font_size = DEFAULT_FONT_SIZE;
        }
        if !crate::i18n::is_supported(&self.language) {
            self.language = "en".to_string();
        }
        self.people_columns = sanitize_columns(&self.people_columns);
        self.saved_searches = sanitize_saved_searches(std::mem::take(&mut self.saved_searches));
        self.researcher_name = self.researcher_name.trim().chars().take(120).collect();
    }
}

fn sanitize_saved_searches(items: Vec<SavedPersonSearch>) -> Vec<SavedPersonSearch> {
    let mut sanitized: Vec<SavedPersonSearch> = Vec::new();
    for mut saved in items {
        saved.name = saved
            .name
            .trim()
            .chars()
            .take(MAX_SAVED_SEARCH_NAME)
            .collect();
        saved.criteria.sanitize();
        if saved.name.is_empty() || saved.criteria.is_empty() {
            continue;
        }
        if sanitized
            .iter()
            .any(|item| item.name.to_lowercase() == saved.name.to_lowercase())
        {
            continue;
        }
        sanitized.push(saved);
        if sanitized.len() >= MAX_SAVED_SEARCHES {
            break;
        }
    }
    sanitized
}

/// `<config_dir>/stemma-flow/config.toml`, or `None` without a config dir.
fn config_path() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join("stemma-flow").join("config.toml"))
}

/// Moves a corrupt config aside so the defaults can be written without
/// destroying the user's file. Uses a timestamp plus a counter for uniqueness.
fn backup_corrupt(path: &Path) -> Result<PathBuf, String> {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    for attempt in 0..100 {
        let mut candidate = path.as_os_str().to_owned();
        if attempt == 0 {
            candidate.push(format!(".corrupt-{stamp}"));
        } else {
            candidate.push(format!(".corrupt-{stamp}-{attempt}"));
        }
        let candidate = PathBuf::from(candidate);
        if candidate.exists() {
            continue;
        }
        fs::rename(path, &candidate).map_err(|error| error.to_string())?;
        return Ok(candidate);
    }
    Err("could not find a free backup name".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::print_profile::{PrintFont, PrintProfile, ReportKind};
    use crate::model::report_format::ReportFormat;

    fn temp_dir(tag: &str) -> PathBuf {
        let mut path = std::env::temp_dir();
        path.push(format!(
            "stemma-config-{tag}-{}",
            uuid::Uuid::new_v4().simple()
        ));
        fs::create_dir_all(&path).expect("temp dir");
        path
    }

    #[test]
    fn toml_roundtrip_preserves_every_field() {
        let mut config = AppConfig {
            theme: ThemeMode::Dark,
            font_size: 18.5,
            reverse_place_names: true,
            allow_online_geocoding: true,
            allow_online_map_tiles: true,
            language: "de".to_string(),
            report_format: ReportFormat::Odt,
            saved_searches: vec![SavedPersonSearch::new(
                "London born",
                crate::model::person_search::PersonSearchCriteria {
                    place: "London".to_string(),
                    ..Default::default()
                },
            )],
            ..AppConfig::default()
        };
        config.print_profiles.set(
            ReportKind::PedigreeChart,
            PrintProfile {
                header: "King family".to_string(),
                margin_mm: Some(15),
                font: PrintFont::Serif,
                font_size_pt: Some(10.5),
                ..PrintProfile::default()
            },
        );
        let text = toml::to_string_pretty(&config).expect("serialize");
        let back: AppConfig = toml::from_str(&text).expect("parse");
        assert_eq!(back, config);
    }

    #[test]
    fn missing_file_creates_the_default_config() {
        let dir = temp_dir("missing");
        let path = dir.join("nested").join("config.toml");

        let loaded = AppConfig::load_from_with_warning(&path);

        assert_eq!(loaded.config, AppConfig::default());
        assert!(loaded.warning.is_none());
        assert!(path.is_file(), "the file was written");
        let saved: AppConfig =
            toml::from_str(&fs::read_to_string(&path).expect("read")).expect("parse");
        assert_eq!(saved, AppConfig::default());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_file_is_backed_up_before_restoring_defaults() {
        let dir = temp_dir("corrupt");
        let path = dir.join("config.toml");
        let broken = "theme = [not valid toml";
        fs::write(&path, broken).expect("write");

        let loaded = AppConfig::load_from_with_warning(&path);

        assert_eq!(loaded.config, AppConfig::default());
        let backup = match loaded.warning {
            Some(ConfigWarning::Corrupt {
                backup,
                write_error,
            }) => {
                assert!(write_error.is_none());
                backup
            }
            other => panic!("unexpected warning: {other:?}"),
        };
        assert!(backup.is_file(), "the corrupt file was moved aside");
        assert_eq!(fs::read_to_string(&backup).expect("backup"), broken);
        let rewritten: AppConfig =
            toml::from_str(&fs::read_to_string(&path).expect("read")).expect("parse");
        assert_eq!(rewritten, AppConfig::default(), "defaults restored");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_utf8_config_is_backed_up() {
        let dir = temp_dir("invalid-utf8");
        let path = dir.join("config.toml");
        let bytes = [0xff, 0xfe, 0x00];
        fs::write(&path, bytes).expect("write");

        let loaded = AppConfig::load_from_with_warning(&path);

        assert_eq!(loaded.config, AppConfig::default());
        let backup = match loaded.warning {
            Some(ConfigWarning::Corrupt { backup, .. }) => backup,
            other => panic!("unexpected warning: {other:?}"),
        };
        assert_eq!(fs::read(&backup).expect("backup"), bytes);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn unreadable_config_is_not_overwritten() {
        let dir = temp_dir("unreadable");
        let path = dir.join("config.toml");
        fs::create_dir(&path).expect("directory");

        let loaded = AppConfig::load_from_with_warning(&path);

        assert_eq!(loaded.config, AppConfig::default());
        assert!(matches!(
            loaded.warning,
            Some(ConfigWarning::ReadFailed { .. })
        ));
        assert!(path.is_dir(), "the path is left untouched");

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn warnings_render_with_the_backup_path() {
        let backup = PathBuf::from("/tmp/config.toml.corrupt-20261210");
        let warning = ConfigWarning::Corrupt {
            backup: backup.clone(),
            write_error: None,
        };
        let text = crate::i18n::with_language("en", || warning.message());
        assert!(text.contains(&backup.display().to_string()), "{text}");

        let failed = ConfigWarning::CorruptBackupFailed {
            error: "permission denied".to_string(),
        };
        let text = crate::i18n::with_language("en", || failed.message());
        assert!(text.contains("permission denied"), "{text}");
    }

    #[test]
    fn insane_font_sizes_reset_to_the_default() {
        let dir = temp_dir("sanitize");
        let path = dir.join("config.toml");
        assert_eq!(AppConfig::default().font_size, DEFAULT_FONT_SIZE);
        fs::write(&path, "font_size = -3.0\n").expect("write");
        assert_eq!(AppConfig::load_from(&path).font_size, DEFAULT_FONT_SIZE);

        fs::write(&path, "font_size = nan\n").expect("write");
        assert_eq!(AppConfig::load_from(&path).font_size, DEFAULT_FONT_SIZE);

        fs::write(&path, "font_size = 900.0\n").expect("write");
        assert_eq!(AppConfig::load_from(&path).font_size, DEFAULT_FONT_SIZE);

        fs::write(&path, "font_size = 20.5\n").expect("write");
        assert_eq!(AppConfig::load_from(&path).font_size, 20.5);

        fs::write(&path, "font_size = 30.0\n").expect("write");
        assert_eq!(AppConfig::load_from(&path).font_size, 30.0);

        fs::write(&path, "font_size = 30.5\n").expect("write");
        assert_eq!(AppConfig::load_from(&path).font_size, DEFAULT_FONT_SIZE);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_to_creates_parent_directories() {
        let dir = temp_dir("save");
        let path = dir.join("a").join("b").join("config.toml");
        let config = AppConfig {
            theme: ThemeMode::System,
            font_size: 16.0,
            reverse_place_names: false,
            language: "en".to_string(),
            ..AppConfig::default()
        };

        config.save_to(&path).expect("save");

        let back: AppConfig =
            toml::from_str(&fs::read_to_string(&path).expect("read")).expect("parse");
        assert_eq!(back, config);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_configs_default_reverse_place_names_to_false() {
        let dir = temp_dir("reverse-default");
        let path = dir.join("config.toml");
        fs::write(&path, "theme = \"Dark\"\nfont_size = 14.0\n").expect("write");

        let loaded = AppConfig::load_from(&path);

        assert!(!loaded.reverse_place_names);
        assert!(!loaded.allow_online_geocoding);
        assert!(!loaded.allow_online_map_tiles);
        assert_eq!(loaded.theme, ThemeMode::Dark);
        assert!(loaded.saved_searches.is_empty());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn saved_searches_are_trimmed_deduplicated_and_upserted() {
        use crate::model::person_search::{PersonSearchCriteria, YearRange};

        let dir = temp_dir("saved-searches");
        let path = dir.join("config.toml");
        let config = AppConfig {
            saved_searches: vec![
                SavedPersonSearch::new(
                    "  London  ",
                    PersonSearchCriteria {
                        name: " Ada ".to_string(),
                        birth: YearRange {
                            from: Some(1900),
                            to: Some(1800),
                        },
                        ..PersonSearchCriteria::default()
                    },
                ),
                SavedPersonSearch::new(
                    "london",
                    PersonSearchCriteria {
                        place: "Paris".to_string(),
                        ..PersonSearchCriteria::default()
                    },
                ),
                SavedPersonSearch::new(
                    "Paris",
                    PersonSearchCriteria {
                        place: "Paris".to_string(),
                        ..PersonSearchCriteria::default()
                    },
                ),
                SavedPersonSearch::new(
                    "   ",
                    PersonSearchCriteria {
                        place: "London".to_string(),
                        ..PersonSearchCriteria::default()
                    },
                ),
                SavedPersonSearch::new("Empty", PersonSearchCriteria::default()),
            ],
            ..AppConfig::default()
        };
        config.save_to(&path).expect("save");

        let mut loaded = AppConfig::load_from(&path);
        assert_eq!(loaded.saved_searches.len(), 2);
        assert_eq!(loaded.saved_searches[0].name, "London");
        assert_eq!(loaded.saved_searches[0].criteria.name, "Ada");
        assert_eq!(loaded.saved_searches[0].criteria.birth.from, Some(1800));
        assert_eq!(loaded.saved_searches[0].criteria.birth.to, Some(1900));

        loaded.upsert_saved_search(SavedPersonSearch::new(
            "LONDON",
            PersonSearchCriteria {
                place: "Cambridge".to_string(),
                ..PersonSearchCriteria::default()
            },
        ));
        assert_eq!(
            loaded.saved_searches.len(),
            2,
            "the rule stays at its index"
        );
        assert_eq!(loaded.saved_searches[0].name, "LONDON");
        assert_eq!(loaded.saved_searches[0].criteria.place, "Cambridge");
        assert_eq!(loaded.saved_searches[1].name, "Paris");

        assert!(loaded.remove_saved_search("london"));
        assert_eq!(loaded.saved_searches.len(), 1);
        assert!(loaded.remove_saved_search("paris"));
        assert!(loaded.saved_searches.is_empty());
        assert!(!loaded.remove_saved_search("london"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn language_defaults_to_english_and_rejects_unknown_codes() {
        let dir = temp_dir("language");
        let path = dir.join("config.toml");
        fs::write(&path, "language = \"de\"\n").expect("write");
        assert_eq!(AppConfig::load_from(&path).language, "de");
        fs::write(&path, "language = \"xx\"\n").expect("write");
        assert_eq!(AppConfig::load_from(&path).language, "en");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn config_path_targets_the_app_folder() {
        let path = config_path().expect("config dir exists on this host");
        assert_eq!(
            path.parent().and_then(Path::file_name),
            Some(std::ffi::OsStr::new("stemma-flow"))
        );
        assert_eq!(path.file_name(), Some(std::ffi::OsStr::new("config.toml")));
    }
}

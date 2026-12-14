//! Embedded TOML interface translations with live language switching.

use std::cell::Cell;
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

include!(concat!(env!("OUT_DIR"), "/locales.rs"));

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageInfo {
    pub code: String,
    pub name: String,
}

#[derive(Debug)]
struct Catalog {
    code: String,
    name: String,
    strings: HashMap<String, String>,
}

#[expect(
    clippy::panic,
    reason = "malformed embedded locale TOML is a build defect caught by the catalog tests"
)]
fn load_catalog(code: &str, text: &str) -> Catalog {
    let value: toml::Value =
        toml::from_str(text).unwrap_or_else(|error| panic!("invalid locale {code}: {error}"));
    let mut strings = HashMap::new();
    flatten("", &value, &mut strings);
    let name = strings
        .remove("language.name")
        .unwrap_or_else(|| code.to_string());
    let _ = strings.remove("language.code");
    Catalog {
        code: code.to_string(),
        name,
        strings,
    }
}

fn flatten(prefix: &str, value: &toml::Value, out: &mut HashMap<String, String>) {
    let Some(table) = value.as_table() else {
        return;
    };
    for (key, value) in table {
        let path = if prefix.is_empty() {
            key.clone()
        } else {
            format!("{prefix}.{key}")
        };
        match value {
            toml::Value::Table(_) => flatten(&path, value, out),
            toml::Value::String(text) => {
                out.insert(path, text.clone());
            }
            other => {
                out.insert(path, other.to_string());
            }
        }
    }
}

fn catalogs() -> &'static HashMap<&'static str, Catalog> {
    static CATALOGS: OnceLock<HashMap<&'static str, Catalog>> = OnceLock::new();
    CATALOGS.get_or_init(|| {
        EMBEDDED_LOCALES
            .iter()
            .map(|(code, text)| (*code, load_catalog(code, text)))
            .collect()
    })
}

/// The embedded English catalog, guaranteed by the build script and the
/// catalog tests.
#[expect(
    clippy::expect_used,
    reason = "en.toml is embedded at build time and verified by the catalog tests"
)]
fn english() -> &'static Catalog {
    catalogs().get("en").expect("English locale is embedded")
}

/// The catalog for `code`, falling back to English when it is unsupported.
fn catalog_for(code: &str) -> &'static Catalog {
    catalogs().get(code).unwrap_or_else(english)
}

/// Sorted, immutable catalog list addressed by the process-wide atomic index.
fn catalog_list() -> &'static [&'static Catalog] {
    static LIST: OnceLock<Vec<&'static Catalog>> = OnceLock::new();
    LIST.get_or_init(|| {
        let mut list: Vec<&'static Catalog> = catalogs().values().collect();
        list.sort_by(|left, right| left.code.cmp(&right.code));
        list
    })
}

fn catalog_index(code: &str) -> Option<usize> {
    catalog_list()
        .iter()
        .position(|catalog| catalog.code.as_str() == code)
}

#[expect(
    clippy::expect_used,
    reason = "en.toml is embedded at build time and verified by the catalog tests"
)]
fn english_index() -> usize {
    catalog_index("en").expect("English locale is embedded")
}

/// The process-wide active catalog index, swapped by [`set_language`].
fn active() -> &'static AtomicUsize {
    static ACTIVE: OnceLock<AtomicUsize> = OnceLock::new();
    ACTIVE.get_or_init(|| AtomicUsize::new(english_index()))
}

thread_local! {
    /// Catalog used by [`with_language`] on this thread (background report jobs).
    static LANGUAGE_OVERRIDE: Cell<Option<&'static Catalog>> = const { Cell::new(None) };
}

fn current_catalog() -> &'static Catalog {
    if let Some(catalog) = LANGUAGE_OVERRIDE.with(|current| current.get()) {
        return catalog;
    }
    catalog_list()
        .get(active().load(Ordering::Acquire))
        .copied()
        .unwrap_or_else(english)
}

fn lookup(key: &str) -> Option<&'static str> {
    current_catalog()
        .strings
        .get(key)
        .or_else(|| english().strings.get(key))
        .map(String::as_str)
}

/// Renders `f` using `code` without changing the process-wide UI language.
pub fn with_language<T>(code: &str, f: impl FnOnce() -> T) -> T {
    let previous = LANGUAGE_OVERRIDE.with(|current| current.replace(Some(catalog_for(code))));
    let result = catch_unwind(AssertUnwindSafe(f));
    LANGUAGE_OVERRIDE.with(|current| current.set(previous));
    match result {
        Ok(value) => value,
        Err(payload) => resume_unwind(payload),
    }
}

/// Returns the embedded, sorted language list.
pub fn available_languages() -> Vec<LanguageInfo> {
    let mut languages: Vec<LanguageInfo> = catalogs()
        .values()
        .map(|catalog| LanguageInfo {
            code: catalog.code.clone(),
            name: catalog.name.clone(),
        })
        .collect();
    languages.sort_by(|left, right| left.name.cmp(&right.name));
    languages
}

pub fn is_supported(code: &str) -> bool {
    catalogs().contains_key(code)
}

pub fn current_language() -> String {
    current_catalog().code.clone()
}

/// Switches the process-wide UI language; unknown codes fall back to English.
pub fn set_language(code: &str) {
    let index = catalog_index(code).unwrap_or_else(english_index);
    active().store(index, Ordering::Release);
}

/// Looks up a compile-time key, borrowing the text from the embedded catalogs.
///
/// Falls back to English and then the key itself; the fallback is a static
/// string, so the lookup never allocates.
pub fn tr(key: &'static str) -> &'static str {
    lookup(key).unwrap_or_else(|| {
        debug_assert!(false, "unknown translation key {key}");
        key
    })
}

/// Looks up a key built at runtime, returning owned text.
pub fn tr_dynamic(key: &str) -> String {
    lookup(key).map(str::to_string).unwrap_or_else(|| {
        debug_assert!(false, "unknown translation key {key}");
        key.to_string()
    })
}

/// Localized built-in fact label with the stored DB label as fallback.
pub fn fact_label(key: &str, fallback: &str) -> String {
    lookup(&format!("facts.{key}"))
        .unwrap_or(fallback)
        .to_string()
}

/// Localized built-in source-template name with the stored DB name as fallback.
pub fn template_label(key: &str, fallback: &str) -> String {
    lookup(&format!("templates.{key}"))
        .unwrap_or(fallback)
        .to_string()
}

/// Looks up a string and replaces `{name}` placeholders.
pub fn tr_args<V: AsRef<str>>(key: &str, args: &[(&str, V)]) -> String {
    let template = match lookup(key) {
        Some(template) => template,
        None => {
            debug_assert!(false, "unknown translation key {key}");
            key
        }
    };
    substitute(template, args)
}

/// Replaces `{name}` placeholders in one pass, leaving unknown or malformed
/// braces untouched.
fn substitute<V: AsRef<str>>(template: &str, args: &[(&str, V)]) -> String {
    if args.is_empty() {
        return template.to_string();
    }
    let mut text = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        text.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            text.push_str(&rest[open..]);
            return text;
        };
        let name = &after[..close];
        match args.iter().find(|(arg, _)| *arg == name) {
            Some((_, value)) => text.push_str(value.as_ref()),
            None => {
                text.push('{');
                text.push_str(name);
                text.push('}');
            }
        }
        rest = &after[close + 1..];
    }
    text.push_str(rest);
    text
}

/// Resolves a plural key and replaces additional placeholders.
pub fn trn_args(key: &str, count: i64, args: &[(&str, String)]) -> String {
    let suffix = plural_category(&current_catalog().code, count);
    let mut values = args.to_vec();
    values.push(("count", count.to_string()));
    for candidate in plural_candidates(suffix) {
        let key = format!("{key}_{candidate}");
        if let Some(template) = lookup(&key) {
            return substitute(template, &values);
        }
    }
    tr_args(&format!("{key}_other"), &values)
}

fn plural_category(code: &str, count: i64) -> &'static str {
    let count = count.unsigned_abs();
    match code {
        "ru" => {
            if count % 10 == 1 && count % 100 != 11 {
                "one"
            } else if (2..=4).contains(&(count % 10)) && !(12..=14).contains(&(count % 100)) {
                "few"
            } else {
                "many"
            }
        }
        "fr" if count <= 1 => "one",
        "it" if count == 1 => "one",
        "it" if count != 0 && count.is_multiple_of(1_000_000) => "many",
        "zh-Hans" => "other",
        _ if count == 1 => "one",
        _ => "other",
    }
}

fn plural_candidates(category: &str) -> &'static [&'static str] {
    match category {
        "one" => &["one", "other"],
        "few" => &["few", "other"],
        "many" => &["many", "other"],
        _ => &["other"],
    }
}

/// Resolves a plural key (`key_one` or `key_other`).
pub fn trn(key: &str, count: i64) -> String {
    trn_args(key, count, &[])
}

/// Parses the locale from a TOML file; used by catalog tests.
#[cfg(test)]
fn parse_for_test(code: &str, text: &str) -> Catalog {
    load_catalog(code, text)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::Mutex;

    pub(crate) static TEST_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn catalogs_have_matching_keys_and_placeholders() {
        let _guard = TEST_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let english = catalogs().get("en").expect("English");
        for (code, catalog) in catalogs() {
            if *code == "en" {
                continue;
            }
            assert_catalog_matches(english, catalog, code);
        }
    }

    fn assert_catalog_matches(english: &Catalog, catalog: &Catalog, code: &str) {
        for (key, source) in &english.strings {
            if let Some(category) = plural_category_of(key)
                && !required_plural_categories(code).contains(&category)
            {
                continue;
            }
            let translated = catalog
                .strings
                .get(key)
                .unwrap_or_else(|| panic!("missing {code} key {key}"));
            assert!(
                !translated.trim().is_empty(),
                "empty {code} translation for {key}"
            );
            let mut source_placeholders = placeholders(source);
            let mut translated_placeholders = placeholders(translated);
            source_placeholders.sort();
            translated_placeholders.sort();
            assert_eq!(
                source_placeholders, translated_placeholders,
                "placeholder mismatch for {code}.{key}"
            );
        }
        for key in catalog.strings.keys() {
            if english.strings.contains_key(key) {
                continue;
            }
            let base = key
                .strip_suffix("_few")
                .or_else(|| key.strip_suffix("_many"))
                .unwrap_or_else(|| panic!("unexpected {code} key {key}"));
            assert!(
                english.strings.contains_key(&format!("{base}_one"))
                    || english.strings.contains_key(&format!("{base}_other")),
                "unexpected plural key {code}.{key}"
            );
        }
        let mut plural_bases = Vec::new();
        for key in english.strings.keys() {
            if let Some(base) = key
                .strip_suffix("_one")
                .or_else(|| key.strip_suffix("_other"))
            {
                plural_bases.push(base);
            }
        }
        plural_bases.sort_unstable();
        plural_bases.dedup();
        for base in plural_bases {
            for category in required_plural_categories(code) {
                assert!(
                    catalog.strings.contains_key(&format!("{base}_{category}")),
                    "missing {code} plural form {base}_{category}"
                );
            }
        }
    }

    fn required_plural_categories(code: &str) -> &'static [&'static str] {
        match code {
            "ru" => &["one", "few", "many", "other"],
            "it" => &["one", "many", "other"],
            "zh-Hans" => &["other"],
            _ => &["one", "other"],
        }
    }

    fn plural_category_of(key: &str) -> Option<&'static str> {
        ["one", "few", "many", "other"]
            .into_iter()
            .find(|category| key.ends_with(&format!("_{category}")))
    }

    #[test]
    fn locale_metadata_matches_embedded_codes() {
        for (code, text) in EMBEDDED_LOCALES {
            let value: toml::Value = toml::from_str(text).expect("locale TOML");
            let language = value
                .get("language")
                .and_then(toml::Value::as_table)
                .expect("language table");
            assert_eq!(
                language.get("code").and_then(toml::Value::as_str),
                Some(*code),
                "language.code must match the filename"
            );
            assert!(
                language
                    .get("name")
                    .and_then(toml::Value::as_str)
                    .is_some_and(|name| !name.trim().is_empty()),
                "language.name must be present"
            );
        }
    }

    #[test]
    fn plural_categories_follow_locale_rules() {
        for count in [0, 1, 2, 5, 21, 22, 25, 1_000_000] {
            assert_eq!(
                plural_category("es", count),
                if count == 1 { "one" } else { "other" }
            );
            assert_eq!(
                plural_category("fr", count),
                if count <= 1 { "one" } else { "other" }
            );
            let italian = if count == 1 {
                "one"
            } else if count != 0 && count % 1_000_000 == 0 {
                "many"
            } else {
                "other"
            };
            assert_eq!(plural_category("it", count), italian);
            let russian = if count % 10 == 1 && count % 100 != 11 {
                "one"
            } else if (2..=4).contains(&(count % 10)) && !(12..=14).contains(&(count % 100)) {
                "few"
            } else {
                "many"
            };
            assert_eq!(plural_category("ru", count), russian);
            assert_eq!(plural_category("zh-Hans", count), "other");
        }
    }

    #[test]
    fn localized_plurals_use_locale_forms() {
        let _guard = TEST_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        let cases = [
            ("es", 1, "1 enlace"),
            ("es", 2, "2 enlaces"),
            ("fr", 0, "0 lien"),
            ("fr", 1, "1 lien"),
            ("fr", 2, "2 liens"),
            ("it", 1, "1 collegamento"),
            ("it", 2, "2 collegamenti"),
            ("ru", 1, "1 ссылка"),
            ("ru", 2, "2 ссылки"),
            ("ru", 5, "5 ссылок"),
            ("ru", 21, "21 ссылка"),
            ("ru", 22, "22 ссылки"),
            ("ru", 25, "25 ссылок"),
            ("ru", 1_000_000, "1000000 ссылок"),
            ("zh-Hans", 1, "1 个链接"),
            ("zh-Hans", 2, "2 个链接"),
        ];
        for (code, count, expected) in cases {
            assert_eq!(
                with_language(code, || trn("media.links", count)),
                expected,
                "plural mismatch for {code} at {count}"
            );
        }
        assert_eq!(trn("media.links", 1), "1 link");
    }

    #[test]
    fn switching_languages_changes_lookup_and_rejects_unknown_codes() {
        let _guard = TEST_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        set_language("de");
        assert_eq!(tr("tabs.graph"), "Grafikansicht");
        set_language("xx");
        assert_eq!(current_language(), "en");
        assert_eq!(tr("tabs.graph"), "Graph View");
    }

    #[test]
    fn translations_borrow_from_the_static_catalogs() {
        let _guard = TEST_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        set_language("en");
        // The type annotation is the regression test: `tr` must borrow, not allocate.
        let value: &'static str = tr("tabs.graph");
        assert_eq!(value, "Graph View");
        assert_eq!(tr_dynamic("tabs.graph"), "Graph View");
    }

    #[test]
    fn placeholders_and_plurals_substitute() {
        let _guard = TEST_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        set_language("en");
        assert_eq!(
            tr_args("menu.active_tree", &[("name", "Tree".to_string())]),
            "Active Tree: Tree"
        );
        assert_eq!(
            tr_args("menu.active_tree", &[("name", "Tree")]),
            "Active Tree: Tree",
            "borrowed values are accepted"
        );
        assert_eq!(
            tr_args("menu.active_tree", &[("other", "Tree")]),
            "Active Tree: {name}",
            "unknown placeholders are preserved"
        );
        assert_eq!(trn("media.links", 1), "1 link");
        assert_eq!(trn("media.links", 2), "2 links");
        assert_eq!(
            trn_args("status.coordinates_updated", 2, &[]),
            "Updated coordinates for 2 places"
        );
    }

    #[test]
    fn placeholders_substitute_in_one_pass() {
        let _guard = TEST_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        assert_eq!(
            substitute("a {x} b {y}", &[("x", "1"), ("y", "2")]),
            "a 1 b 2"
        );
        assert_eq!(substitute("{x}{x}", &[("x", "1")]), "11");
        assert_eq!(substitute("{missing}", &[("x", "1")]), "{missing}");
        assert_eq!(substitute("no close {x", &[("x", "1")]), "no close {x");
        assert_eq!(
            substitute("{x}", &[] as &[(&str, &str)]),
            "{x}",
            "empty args leave the template alone"
        );
        assert_eq!(substitute("<empty>", &[] as &[(&str, &str)]), "<empty>");
        assert_eq!(substitute("{x}", &[("x", "borrowed")]), "borrowed");
        assert_eq!(substitute("{x}", &[("x", "owned".to_string())]), "owned");
    }

    #[test]
    fn built_in_labels_localize_and_custom_labels_fall_back() {
        let _guard = TEST_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        set_language("de");
        assert_eq!(fact_label("BIRTH", "Birth"), "Geburt");
        assert_eq!(template_label("book", "Book"), "Buch");
        assert_eq!(fact_label("CUSTOM", "My custom fact"), "My custom fact");
        set_language("en");
    }

    #[test]
    fn scoped_language_restores_global_state() {
        let _guard = TEST_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        set_language("en");
        assert_eq!(with_language("de", || tr("tabs.graph")), "Grafikansicht");
        assert_eq!(tr("tabs.graph"), "Graph View");
        assert_eq!(current_language(), "en");
    }

    #[test]
    fn scoped_language_does_not_leak_across_threads() {
        let _guard = TEST_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        set_language("en");
        let other = with_language("de", || {
            std::thread::spawn(|| tr("tabs.graph"))
                .join()
                .expect("thread")
        });
        assert_eq!(other, "Graph View");
        assert_eq!(with_language("de", || tr("tabs.graph")), "Grafikansicht");
    }

    #[test]
    fn scoped_language_restores_after_panic() {
        let _guard = TEST_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        set_language("en");
        let result = std::panic::catch_unwind(|| {
            with_language("de", || panic!("report panic"));
        });
        assert!(result.is_err());
        assert_eq!(tr("tabs.graph"), "Graph View");
    }

    #[test]
    fn language_metadata_is_available() {
        let languages = available_languages();
        for (code, _) in EMBEDDED_LOCALES {
            assert!(
                languages.iter().any(|language| language.code == *code),
                "missing language metadata for {code}"
            );
        }
    }

    #[test]
    fn parser_flattens_tables_and_reads_metadata() {
        let catalog = parse_for_test(
            "xx",
            "[language]\ncode = \"xx\"\nname = \"Test\"\n[a]\nb = \"B\"\n",
        );
        assert_eq!(catalog.name, "Test");
        assert_eq!(catalog.strings.get("a.b").map(String::as_str), Some("B"));
    }

    fn placeholders(text: &str) -> Vec<String> {
        let mut values = Vec::new();
        let mut rest = text;
        while let Some(start) = rest.find('{') {
            let after = &rest[start + 1..];
            let Some(end) = after.find('}') else {
                break;
            };
            values.push(after[..end].to_string());
            rest = &after[end + 1..];
        }
        values
    }
}

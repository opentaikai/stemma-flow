# Locale catalogs

`locales/*.toml` are embedded by `build.rs` and appear in **Settings →
Language**. Unfinished drafts can be kept in `locales/drafts/`, which is not
embedded by the build.

## Shipped locales

| Code | Language | Status | Plural categories |
|---|---|---|---|
| `en` | English | Source of truth | one, other |
| `de` | Deutsch | Reviewed reference translation | one, other |
| `es` | Español | Machine translation, pending native review | one, other |
| `fr` | Français | Machine translation, pending native review | one (0 and 1), other |
| `it` | Italiano | Machine translation, pending native review | one, many (exact millions), other |
| `ru` | Русский | Machine translation, pending native review | one, few, many, other |
| `zh-Hans` | 简体中文 | Machine translation, pending native review | other |

## Adding or updating a locale

1. Generate a machine-translation draft:

   ```bash
   python3 scripts/i18n_mt_bing.py es
   ```

   The script requires `translators` (`pip install translators`) and writes
   `locales/drafts/<code>.toml`.

2. Check the structure:

   ```bash
   python3 scripts/i18n_status.py --drafts --strict
   ```

3. Review grammar, terminology, plural forms and UI context, then promote the
   catalog:

   ```bash
   python3 scripts/i18n_promote.py es --reviewed-by "Reviewer Name"
   ```

4. Run `cargo test`, `python3 scripts/i18n_status.py --strict`,
   `python3 scripts/i18n_audit.py --strict` and the visual checks below before
   committing the catalog.

## Rules

- Preserve every `{placeholder}` exactly.
- Preserve leading `+`, trailing ellipses, keyboard text and product names.
- Keep terminology consistent with the genealogy glossary: person, family,
  couple, event, fact, source, citation, repository, place, note, task, group,
  label, privacy, living, private, root, tree, record.
- Do not translate product names, file formats, URLs or GEDCOM tags.
- Keep translations concise enough for buttons, tabs, menus and table headers.
- Use the plural categories listed above for each locale.

## Visual review

Check the main window, menus, tabs, People table, inspector, dialogs and status
bar at 10pt, 14pt and 24pt and at 100%, 150% and 200% zoom. Russian and French
are the most likely to expose truncation. Chinese requires a system CJK font on
Linux; Cyrillic normally comes from the system font fallback.

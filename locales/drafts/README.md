# Translation drafts

These catalogs are machine-translation drafts and are **not embedded** by
`build.rs`. They are kept here for native review.

Workflow:

```bash
python3 scripts/i18n_status.py --drafts --strict
python3 scripts/i18n_promote.py es --reviewed-by "Reviewer Name"
```

Promotion moves a reviewed draft into `locales/<code>.toml`, where it becomes
available in **Settings → Language**. Keep unreviewed catalogs here.

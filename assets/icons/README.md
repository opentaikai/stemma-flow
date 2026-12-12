# Toolbar icons

The toolbar icons are from [Google Material Symbols](https://fonts.google.com/icons),
style **Rounded**, and are licensed under the
[Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0).

The unmodified source SVGs live in `source/`:

- `chevron_left.svg`:
  <https://raw.githubusercontent.com/google/material-design-icons/master/symbols/web/chevron_left/materialsymbolsrounded/chevron_left_24px.svg>
- `chevron_right.svg`:
  <https://raw.githubusercontent.com/google/material-design-icons/master/symbols/web/chevron_right/materialsymbolsrounded/chevron_right_24px.svg>
- `star_outline.svg`:
  <https://raw.githubusercontent.com/google/material-design-icons/master/symbols/web/star/materialsymbolsrounded/star_24px.svg>
- `star_filled.svg`:
  <https://raw.githubusercontent.com/google/material-design-icons/master/symbols/web/star/materialsymbolsrounded/star_fill1_24px.svg>

The runtime SVGs in this directory add `fill="#FFFFFF"` so egui can tint them
with the active theme's text color. This gives the same assets correct colors
in both light and dark themes, including custom themes. The filled star is used
for bookmarked people, the outline star otherwise.

To regenerate a runtime SVG from a source file:

```bash
sed 's/<path /<path fill="#FFFFFF" /' source/star_outline.svg > star_outline.svg
```

Keep the attribution comment at the top of each runtime SVG.

# Bluecosm Localization Glossary

## Stack & Domains

Bluecosm uses **Project Fluent** compiled into UI binaries via `i18n-embed`, `i18n-embed-fl`, and `rust-embed` (zero disk I/O in `view()`).

- `crates/bluecosm-ui/i18n/{en,de}/common.ftl` — shared labels, units, and paper sizes
- `crates/bluecosm-shell/i18n/{en,de}/shell.ftl` — panel, dock, hub, launcher, lock screen, and quick settings
- `crates/bluecosm-settings/i18n/{en,de}/settings.ftl` — settings pages and controls

**Key naming:** lowercase kebab-case prefixed by area (`common-*`, `panel-*`, `dock-*`, `lock-*`, `settings-*`).

**Dates, times, weekdays, months, and numbers:** Never put these in Fluent catalogs. Always format them with `bluecosm_core::locale::region::Formats` (ICU4X). Keep `stderr` logs in English.

## QA Override & Pseudo-Locale

- `BLUECOSM_LANG=de` forces German UI strings regardless of system locale.
- `BLUECOSM_LANG=qps-ploc` enables the built-in pseudo-locale (wraps every resolved message in `[...]` with accented Latin glyphs and ~30% padding) to catch hardcoded strings and clipped widgets.

## German (`de`) Tone & Address Rules

1. **Default to neutral, impersonal phrasing:**
   - *„Neu starten“*
   - *„Keine Updates verfügbar“*
   - *„Offline gehen“*
   - *„Passwort eingeben“*
   - *„Wird verbunden …“*
2. **Use informal „du“** only where direct address is genuinely needed for clarity or naturalness.
3. **Never use „Sie“ / „Ihr“ / „Ihnen“** anywhere in `.ftl`, `.desktop`, or Polkit `.policy` files. (Enforced automatically by CI tests.)

## Canonical German Terms

| English | German |
| --- | --- |
| Settings | Einstellungen |
| Quick settings | Schnelleinstellungen |
| Panel | Leiste |
| Dock | Dock |
| Hub | Hub |
| Shelf | Ablage |
| Launcher | Launcher |
| Workspaces | Arbeitsflächen |
| Title bars | Titelleisten |
| Appearance | Erscheinungsbild |
| Wallpaper | Hintergrundbild |
| Do Not Disturb | Nicht stören |
| Quiet hours | Ruhezeiten |
| Previous version / Rollback | Vorherige Version / Zurücksetzen |
| Optional apps | Optionale Apps |
| Virtual machines | Virtuelle Maschinen |
| Lock screen | Sperrbildschirm |

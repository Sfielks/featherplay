# Themes

Settings › Window › Theme sets every colour in the window: the page, the sidebar, the player
bar, cards, menus, text, the accent, and the player bar visualizer. Each theme brings its own
light or dark, so Appearance applies only to the Default theme.

## Built in

| Theme | Light or dark | Accent |
|---|---|---|
| Default | As Appearance | From the cover |
| Catppuccin Mocha, Macchiato, Frappé | Dark | Mauve |
| Catppuccin Latte | Light | Mauve |
| Dracula | Dark | Purple |
| Nord | Dark | Frost |
| Gruvbox Dark | Dark | Orange |
| Gruvbox Light | Light | Orange |

The colours are each theme's published palette. Every text level and the accent keep WCAG AA
contrast (4.5:1) on every surface; where a published colour falls short, it moves the least
it can (`apps/featherplay/src/palettes.rs` notes each one).

Picking a theme makes the accent **From the theme**. Settings › Window › Accent can still
take the cover's colour or a fixed one. While a theme is on:

- The song's cover colours (the player bar while a song plays, Now playing) are toned toward
  the theme's page, so they sit in the theme.
- Mica and Mica Alt are off: themes draw their own colours.

## Your own

**Open themes folder** under the Theme row opens the folder (`themes` in featherplay's settings
folder: `%APPDATA%\featherplay\themes` on Windows, `~/.config/featherplay/themes` on Linux).
Each `.toml` file in it is one theme, shown after the built-in ones. The first time the folder
is opened empty, an `example.toml` is put in it.

```toml
name = "Pink Mocha"
extends = "catppuccin-mocha"
accent = "#F5C2E7"
scope = ["#F5C2E7", "#CBA6F7", "#89B4FA"]
```

- `extends` starts from a built-in theme: `catppuccin-mocha`, `catppuccin-macchiato`,
  `catppuccin-frappe`, `catppuccin-latte`, `dracula`, `nord`, `gruvbox-dark`, `gruvbox-light`,
  `default-dark` or `default-light`. Then set only what you want to change.
- Without `extends`, give every colour below and `dark = true` or `false`.
- `name` is what the card says; without it, the file's name.

The colours, as `"#RRGGBB"` or `"#RGB"` (`-` or `_` in the names):

| Key | What |
|---|---|
| `ground` | The page |
| `sidebar` | The sidebar |
| `bar` | The player bar and the panels |
| `card`, `menu`, `toast` | Raised cards, menus, and the toast at the bottom |
| `field` | The search field and other inputs |
| `cover-empty` | A cover that's loading or has no art |
| `text1`, `text2`, `text3` | Text, from the most to the least prominent |
| `solid`, `on-solid` | The filled button (Play, the picked chip) and its text |
| `ink` | Hover, pressed and selected, as a faint tint |
| `accent` | Progress, the playing marks, focus |
| `error`, `ok` | Something wrong, something working |
| `scope` | The player bar visualizer: three colours, from the bass to the treble |

Settings reads the folder again when it opens, when the window comes back from the tray or
the taskbar, and on **Reload**. A file that can't be used (not TOML, an unknown key, a colour
it can't read, a missing one) says why under the row and isn't applied. A theme whose text
or accent falls below 4.5:1 is still used, and the note lists where.

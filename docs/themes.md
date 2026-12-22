# Themes

In [builds from source](../README.md#build-from-source), choose **Settings > Window >
Theme**. The Default theme follows your choice of Dark, Light or System. Other themes have
their own light or dark colours. For the released interface, see
[Themes in 0.11.1](https://github.com/candygoogy/featherplay/blob/v0.11.1/docs/themes.md).

Built in and your own themes are by [babaruh](https://github.com/babaruh)
([#28](https://github.com/candygoogy/featherplay/pull/28)).

## Built in

| Theme | Light or dark | Accent |
|---|---|---|
| Default | As Appearance | From the cover |
| Catppuccin Mocha | Dark | Mauve |
| Catppuccin Latte | Light | Mauve |
| Dracula | Dark | Purple |
| Nord | Dark | Frost |
| Gruvbox Dark | Dark | Orange |
| Gruvbox Light | Light | Orange |
| High contrast dark | Dark | Yellow |
| High contrast light | Light | Deep blue |

The [built-in palettes](../apps/featherplay/src/ui/theme/palette.rs) adapt each theme's
colours for readability. featherplay can adjust the accent's lightness for contrast.

Under **Accent**, choose **From the cover**, a fixed colour or **Custom…**. If the
theme supplies its own accent, turn off **Use the theme’s accent** to see those choices.
The two high contrast themes always use their own accents.

On Windows 11, [Mica and Mica Alt](features.md#make-it-yours) work with the Default
theme. Other themes use a solid background and keep your choice for when you switch back.

## Your own

Go to **Settings > Window > Custom themes** and choose **Open themes folder**.
featherplay creates the folder if needed.

| System | Folder |
|---|---|
| Windows | `%APPDATA%\featherplay\themes` |
| Linux | `~/.config/featherplay/themes` (or `$XDG_CONFIG_HOME/featherplay/themes`) |
| macOS | `~/Library/Application Support/featherplay/themes` |

With `FEATHERPLAY_HOME` set, it's `config/themes` in that folder. Save the following as
`Pink Mocha.toml`, choose **Refresh** and select **Pink Mocha** under **Custom themes**.

```toml
extends = "catppuccin-mocha"
accent = "#F5C2E7"
```

- `extends` starts from `catppuccin-mocha`, `catppuccin-latte`, `dracula`, `nord`,
  `gruvbox-dark`, `gruvbox-light`, `default-dark`, `default-light`, `high-contrast-dark`
  or `high-contrast-light`. Then set only what you want to change.
- Without `extends`, give every colour below and `dark = true` or `false`.
- Settings lists the file name without `.toml`. An optional `name` must be a non-empty string.

Write colours as `"#RRGGBB"` or `"#RGB"`. Keys accept `-` or `_`.

| Key | What |
|---|---|
| `ground` | The page |
| `bar` | Panels and the player bar |
| `card` | Raised surfaces |
| `text1`, `text2` | Primary and secondary text |
| `solid`, `on-solid` | Filled buttons and their text |
| `ink` | Borders, hover and selection |
| `accent` | Progress, the playing marks, focus |
| `error` | Errors |
| `sidebar`, `menu`, `toast`, `field`, `cover-empty`, `text3`, `ok` | Required for a complete file. Rune checks these colours but doesn't draw them separately. |

featherplay reads themes at startup and when you choose **Refresh**. If a theme doesn't
appear, check that it's a valid `.toml` file of at most 64 KiB. An unknown key, an invalid
colour or a missing required value causes featherplay to skip the file.

### Contrast

Aim for at least 4.5:1 between `text1`, `text2`, `accent` or `error` and each of `ground`,
`bar` and `card`. Check `on-solid` against `solid` too. A theme can load even if the text
is hard to read.

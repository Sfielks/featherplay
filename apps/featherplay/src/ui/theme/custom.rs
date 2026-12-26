//! The user's own theme files, read at startup or on a worker. A theme only
//! needs a copy of the chosen palette, never the disk.

use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::RwLock,
    time::SystemTime,
};

use featherplay_core::tr;
use featherplay_store::AccentColour;
use rune::Color;

use super::contrast;
use super::palette::{self, Palette};

/// One file, whether it can be used or not.
#[derive(Clone, Debug)]
pub struct ThemeFile {
    /// Its name without `.toml`, which the settings keep.
    pub stem: String,
    /// What it calls itself, or else the same.
    pub name: String,
    /// Where text in its colours is hard to read, as "text1 on card: 3.2:1".
    pub faint: Vec<String>,
    /// Or why it cannot be used.
    palette: Result<Palette, String>,
}

impl ThemeFile {
    pub fn wrong(&self) -> Option<&str> {
        self.palette.as_ref().err().map(String::as_str)
    }

    fn refused(stem: &str, why: String) -> Self {
        Self {
            stem: stem.to_owned(),
            name: stem.to_owned(),
            faint: Vec::new(),
            palette: Err(why),
        }
    }
}

/// A file as the folder lists it. Any change of these has it read again.
type Seen = (PathBuf, Option<SystemTime>, u64);

/// The folder as it was found, until the next one is used.
pub struct Themes {
    seen: Option<Vec<Seen>>,
    files: Vec<ThemeFile>,
}

static THEMES: RwLock<Themes> = RwLock::new(Themes {
    seen: None,
    files: Vec::new(),
});

const MAX_FILE: u64 = 64 * 1024;
/// Names, keys and values are cut to this many characters.
const MAX_SHOWN: usize = 40;

pub fn clip(text: &str) -> String {
    match text.char_indices().nth(MAX_SHOWN) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

/// All of them, by the names of the files.
pub fn theme_files() -> Vec<ThemeFile> {
    THEMES
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .files
        .clone()
}

pub(super) fn find(stem: &str) -> Option<Palette> {
    let themes = THEMES.read().unwrap_or_else(|e| e.into_inner());
    let file = themes.files.iter().find(|file| file.stem == stem)?;
    file.palette.as_ref().ok().copied()
}

/// Nothing when no file was added, removed or changed since the last ones that
/// were used, unless `all` of them are to be read whatever they say.
pub fn read_themes(dir: &Path, all: bool) -> Option<Themes> {
    let mut seen: Vec<Seen> = Vec::new();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "toml")
            && let Ok(meta) = fs::metadata(&path)
            && meta.is_file()
        {
            seen.push((path, meta.modified().ok(), meta.len()));
        }
    }
    seen.sort_unstable();
    if !all
        && THEMES
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .seen
            .as_ref()
            == Some(&seen)
    {
        return None;
    }
    let files = seen
        .iter()
        .filter_map(|(path, _, _)| {
            let stem = path.file_stem()?.to_string_lossy();
            Some(match read(path) {
                Ok(text) => parse(&stem, &text),
                Err(why) => ThemeFile::refused(&stem, why),
            })
        })
        .collect();
    let seen = Some(seen);
    Some(Themes { seen, files })
}

/// What somebody finds who has no theme yet.
const EXAMPLE: &str = r##"# A featherplay theme: one .toml file in this folder is one theme in Settings > Look.
# Settings reads the folder again when it opens, when the window comes back, or on Reload.
#
# Start from a theme and change what you like: extends names catppuccin-mocha,
# catppuccin-latte, dracula, nord, gruvbox-dark, gruvbox-light, default-dark or default-light.
# With just extends and an optional name you get the built-in theme's new colours.
# Set even one colour or dark and the base switches back to the original palette.
# Without extends, give every colour below and dark = true or false.
name = "My theme"
extends = "catppuccin-mocha"

# Colours are "#RRGGBB" or "#RGB". All of them:
#   ground (the page), sidebar, bar (the player bar and the panels), card, menu, toast,
#   field (inputs), cover-empty, text1, text2, text3, solid (the filled button), on-solid,
#   ink (hover and selection), accent, error, ok.
# Text and the accent should keep 4.5:1 against what they're on; Settings says where not.
accent = "#F5C2E7"
"##;

/// Make the folder for one's own themes, with an example where it has none.
pub fn open_folder(dir: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let theme = |entry: fs::DirEntry| {
        let path = entry.path();
        path.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("toml"))
    };
    // One that cannot be told may be a theme.
    if fs::read_dir(dir)?.any(|entry| entry.map_or(true, theme)) {
        return Ok(());
    }
    // The folder opens also where nothing can be written, and a file that came
    // meanwhile stays as it is.
    let example = dir.join("example.toml");
    if let Ok(mut file) = fs::File::create_new(&example)
        && file.write_all(EXAMPLE.as_bytes()).is_err()
    {
        drop(file);
        let _ = fs::remove_file(&example);
    }
    Ok(())
}

pub fn use_themes(themes: Themes) {
    *THEMES.write().unwrap_or_else(|e| e.into_inner()) = themes;
}

/// One file with this text, and no other.
#[cfg(any(test, feature = "probe"))]
pub(crate) fn use_text(stem: &str, text: &str) {
    use_themes(Themes {
        seen: None,
        files: vec![parse(stem, text)],
    });
}

fn read(path: &Path) -> Result<String, String> {
    let failed = |e: std::io::Error| tr!("can't read it: {}", e);
    let file = fs::File::open(path).map_err(failed)?;
    let size = file.metadata().map_err(failed)?.len();
    let mut text = String::new();
    if size <= MAX_FILE {
        // It can grow while it is read.
        file.take(MAX_FILE + 1)
            .read_to_string(&mut text)
            .map_err(failed)?;
    }
    let size = size.max(text.len() as u64);
    if size > MAX_FILE {
        let kb = size.div_ceil(1024);
        return Err(tr!("it's {} KB; a theme is a few hundred bytes", kb));
    }
    Ok(text)
}

const COLORS: [&str; 17] = [
    "ground",
    "sidebar",
    "bar",
    "card",
    "menu",
    "toast",
    "field",
    "cover-empty",
    "text1",
    "text2",
    "text3",
    "solid",
    "on-solid",
    "ink",
    "accent",
    "error",
    "ok",
];

fn set(p: &mut Palette, key: &str, rgb: u32) {
    match key {
        "ground" => p.bg = rgb,
        "sidebar" => p.own.sidebar = Some(rgb),
        "bar" => p.panel = rgb,
        "card" => p.raised = rgb,
        "menu" => p.own.menu = Some(rgb),
        "toast" => p.own.toast = Some(rgb),
        "field" => p.own.field = Some(rgb),
        "cover-empty" => p.own.cover = Some(rgb),
        "text1" => p.text = rgb,
        "text2" => p.dim = rgb,
        "text3" => p.own.text3 = Some(rgb),
        "solid" => p.solid = rgb,
        "on-solid" => p.on_solid = rgb,
        "ink" => p.ink = rgb,
        "accent" => p.accent = rgb,
        "error" => p.danger = rgb,
        _ => p.ok = rgb,
    }
}

/// A value as a problem names it: a string in quotes, or else what it is.
fn shown(value: &toml::Value) -> String {
    match value.as_str() {
        Some(text) => format!("\"{}\"", clip(text)),
        None => value.type_str().to_owned(),
    }
}

/// Everything that is wrong is said at once, and then the file is not used.
fn parse(stem: &str, text: &str) -> ThemeFile {
    let table: toml::Table = match text.parse() {
        Ok(table) => table,
        Err(e) => return ThemeFile::refused(stem, tr!("not TOML: {}", e.message())),
    };
    let mut errors = Vec::new();
    let mut name = stem.to_owned();
    match table.get("name").map(|name| name.as_str().map(str::trim)) {
        None => {}
        Some(Some(given)) if !given.is_empty() => name = clip(given),
        Some(_) => errors.push(tr!("name: a name in quotes").to_owned()),
    }
    let base = table.get("extends").and_then(|value| {
        // A file that only names a theme mirrors it. Any edits start from the
        // same colours as before, including the derived ones it leaves out.
        let alias = table
            .keys()
            .all(|k| matches!(k.as_str(), "extends" | "name"));
        let base = value.as_str().and_then(|key| palette::base(key, alias));
        if base.is_none() {
            let known: Vec<_> = palette::BASES.iter().map(|(key, ..)| *key).collect();
            errors.push(tr!(
                "extends: {} isn't a theme; one of {}",
                shown(value),
                known.join(", ")
            ));
        }
        base
    });
    let mut p = base.unwrap_or_else(|| palette::default(true));
    let mut missing: Vec<_> = COLORS.into_iter().chain(["dark"]).collect();
    for (given, value) in &table {
        let key = given.replace('_', "-");
        missing.retain(|k| *k != key);
        let given = clip(given);
        match key.as_str() {
            "name" | "extends" => {}
            "dark" => match value.as_bool() {
                Some(dark) => p.dark = dark,
                None => errors.push(tr!("{}: true or false, not {}", given, shown(value))),
            },
            _ if !COLORS.contains(&key.as_str()) => {
                errors.push(tr!("{}: not a key a theme has", given));
            }
            _ => match value.as_str().and_then(AccentColour::parse) {
                Some(colour) => set(&mut p, &key, colour.0),
                None => errors.push(tr!(
                    "{}: {} isn't a colour; write \"#RRGGBB\"",
                    given,
                    shown(value)
                )),
            },
        }
    }
    if !table.contains_key("extends") && !missing.is_empty() {
        errors.push(tr!(
            "missing {} (or start from a theme with extends = \"catppuccin-mocha\")",
            missing.join(", ")
        ));
    }
    let palette = if errors.is_empty() {
        Ok(p)
    } else {
        Err(errors.join("; "))
    };
    ThemeFile {
        stem: stem.to_owned(),
        name,
        faint: palette.as_ref().map(faint).unwrap_or_default(),
        palette,
    }
}

/// Text needs 4.5:1 on every surface, the accent on those that it marks. What a
/// file leaves out counts as it is drawn.
fn faint(p: &Palette) -> Vec<String> {
    let menu = p.own.menu.unwrap_or(if p.dark { p.raised } else { p.bg });
    let toast = p.own.toast.unwrap_or(menu);
    let surfaces = [
        ("ground", p.bg),
        ("sidebar", p.own.sidebar.unwrap_or(p.panel)),
        ("bar", p.panel),
        ("card", p.raised),
        ("menu", menu),
        ("toast", toast),
        ("field", p.own.field.unwrap_or(p.raised)),
    ];
    let mut faint = Vec::new();
    let mut check = |what: &str, ink: u32, on: &str, surface: u32| {
        let ratio = contrast(Color::srgb(ink), Color::srgb(surface));
        if ratio < 4.5 {
            // Never up to the 4.5 that it misses.
            let ratio = (ratio * 10.).floor() / 10.;
            faint.push(tr!("{} on {}: {}:1", what, on, format_args!("{ratio:.1}")));
        }
    };
    for (on, surface) in surfaces {
        check("text1", p.text, on, surface);
        check("text2", p.dim, on, surface);
        if let Some(text3) = p.own.text3 {
            check("text3", text3, on, surface);
        }
        if !matches!(on, "toast" | "field") {
            check("accent", p.accent, on, surface);
        }
    }
    check("on-solid", p.on_solid, "solid", p.solid);
    check("error", p.danger, "toast", toast);
    faint
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_that_extends_a_theme_changes_only_what_it_names() {
        let file = parse(
            "pink",
            "name = '  Pink Mocha '\nextends = 'catppuccin-latte'\non_solid = '#abc'\nmenu = '#fff'",
        );
        let p = file.palette.unwrap();
        assert_eq!(
            (file.name.as_str(), file.stem.as_str()),
            ("Pink Mocha", "pink")
        );
        assert_eq!((p.on_solid, p.bg, p.dark), (0xAABBCC, 0xEFF1F5, false));
        assert_eq!((p.own.menu, p.own.toast), (Some(0xFFFFFF), None));
        assert_eq!(file.faint, ["on-solid on solid: 4.0:1"]);
        for (key, base, _) in palette::BASES {
            assert!(faint(&base).is_empty(), "{key}: {:?}", faint(&base));
        }
    }

    /// The first look into the folder finds something to start from, and
    /// nobody's files get company.
    #[cfg(feature = "probe")]
    #[test]
    fn only_a_folder_without_themes_gets_the_example() {
        let home = std::env::var_os("FEATHERPLAY_HOME").expect("tests need a home");
        let dir = tempfile::TempDir::new_in(home).unwrap();
        let dir = dir.path().join("themes");
        let names = || {
            let all = fs::read_dir(&dir).unwrap().flatten();
            let mut all: Vec<_> = all.map(|e| e.file_name()).collect();
            all.sort();
            all
        };
        // Not made yet, and then without a theme.
        for _ in 0..2 {
            open_folder(&dir).unwrap();
            assert_eq!(names(), ["example.toml"]);
            let text = fs::read_to_string(dir.join("example.toml")).unwrap();
            let theme = parse("example", &text);
            assert_eq!((theme.wrong(), theme.faint.len()), (None, 0));
            fs::remove_file(dir.join("example.toml")).unwrap();
            fs::write(dir.join("notes.txt"), "mine").unwrap();
            if names().len() == 1 {
                open_folder(&dir).unwrap();
                assert_eq!(names(), ["example.toml", "notes.txt"]);
                fs::remove_file(dir.join("notes.txt")).unwrap();
                fs::remove_file(dir.join("example.toml")).unwrap();
            }
        }
        // One's own, one that cannot be used, and an example that was changed.
        for name in ["mine.toml", "broken.toml", "example.toml"] {
            fs::write(dir.join(name), "not a theme").unwrap();
            open_folder(&dir).unwrap();
            assert_eq!(names(), [name]);
            let text = fs::read_to_string(dir.join(name)).unwrap();
            assert_eq!(text, "not a theme");
            fs::remove_file(dir.join(name)).unwrap();
        }
    }

    #[test]
    fn a_file_that_cannot_be_used_says_all_that_is_wrong() {
        let wrong = |text: &str| parse("x", text).palette.unwrap_err();
        assert_eq!(
            wrong("extends = 'nord'\nname = ''\ndark = 1\nmenu = 'oops'\ntypo = '#fff'"),
            "name: a name in quotes; dark: true or false, not integer; \
             menu: \"oops\" isn't a colour; write \"#RRGGBB\"; typo: not a key a theme has"
        );
        assert!(wrong("extends = 'nrod'").starts_with(
            "extends: \"nrod\" isn't a theme; one of catppuccin-mocha, catppuccin-latte,"
        ));
        assert!(wrong("ground").starts_with("not TOML: "));
        for skip in 0..=COLORS.len() {
            let mut file = String::from("dark = true\n");
            for (i, key) in COLORS.iter().enumerate() {
                if i != skip {
                    file.push_str(&format!("{key} = '#456'\n"));
                }
            }
            for text in [file.clone(), file.replace('-', "_")] {
                let palette = parse("x", &text).palette;
                match COLORS.get(skip) {
                    Some(key) => {
                        let why = palette.unwrap_err();
                        assert!(why.starts_with(&format!("missing {key} (")), "{why}");
                    }
                    None => assert!(palette.is_ok()),
                }
            }
        }
    }

    #[cfg(feature = "probe")]
    #[test]
    fn the_folder_is_only_read_again_when_a_file_in_it_changed() {
        let home = PathBuf::from(std::env::var_os("FEATHERPLAY_HOME").unwrap());
        assert!(home.is_absolute());
        fs::create_dir_all(&home).unwrap();
        let dir = tempfile::TempDir::new_in(home).unwrap();
        let file = |name: &str, text: &str| fs::write(dir.path().join(name), text).unwrap();
        file("one.toml", "extends = 'nord'");
        file("notes.txt", "not a theme");
        file("long.toml", &"#".repeat(MAX_FILE as usize + 1));
        use_themes(read_themes(dir.path(), false).unwrap());
        let files = theme_files();
        assert_eq!(files.len(), 2);
        let why = "it's 65 KB; a theme is a few hundred bytes";
        assert_eq!((files[0].wrong(), files[1].wrong()), (Some(why), None));
        assert!(read_themes(dir.path(), false).is_none());
        // As long as before and from the same moment, only the text tells.
        let kept = fs::metadata(dir.path().join("one.toml")).unwrap();
        file("one.toml", "extends = 'nor'");
        file("one.toml", "extends ='nord' ");
        let written = fs::OpenOptions::new()
            .write(true)
            .open(dir.path().join("one.toml"))
            .unwrap();
        written.set_modified(kept.modified().unwrap()).unwrap();
        drop(written);
        assert!(read_themes(dir.path(), false).is_none());
        assert!(read_themes(dir.path(), true).is_some());
        file("one.toml", "extends = 'dracula'");
        use_themes(read_themes(dir.path(), false).unwrap());
        assert_eq!(find("one").unwrap().bg, 0x282A36);
        fs::remove_file(dir.path().join("one.toml")).unwrap();
        use_themes(read_themes(dir.path(), false).unwrap());
        assert!(find("one").is_none());
    }
}

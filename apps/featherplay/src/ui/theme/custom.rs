//! Read the theme directory at startup or on a worker. Theme construction
//! only needs a copy of the selected palette, never access to the filesystem.

use std::{collections::BTreeMap, sync::RwLock};
#[cfg(not(feature = "probe"))]
use std::{fs, io::Read, path::Path};

#[cfg(any(test, not(feature = "probe")))]
use featherplay_store::AccentColour;

#[cfg(any(test, not(feature = "probe")))]
use super::palette;
use super::palette::Palette;

static THEMES: RwLock<BTreeMap<String, Palette>> = RwLock::new(BTreeMap::new());
#[cfg(not(feature = "probe"))]
const MAX_FILE: u64 = 64 * 1024;

#[cfg(not(feature = "probe"))]
pub fn theme_names() -> Vec<String> {
    THEMES
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .keys()
        .cloned()
        .collect()
}

#[cfg(not(feature = "probe"))]
pub fn load_themes(dir: &Path) {
    let mut themes = BTreeMap::new();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "toml") {
            continue;
        }
        if let Some(stem) = path.file_stem().and_then(|s| s.to_str())
            && let Some(palette) = read(&path)
        {
            themes.insert(stem.to_owned(), palette);
        }
    }
    *THEMES.write().unwrap_or_else(|e| e.into_inner()) = themes;
}

pub(super) fn find(stem: &str) -> Option<Palette> {
    THEMES
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .get(stem)
        .copied()
}

#[cfg(not(feature = "probe"))]
fn read(path: &Path) -> Option<Palette> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        return None;
    }
    let mut value = String::new();
    let len = fs::File::open(path)
        .ok()?
        .take(MAX_FILE + 1)
        .read_to_string(&mut value)
        .ok()?;
    if len as u64 > MAX_FILE {
        return None;
    }
    parse(&value)
}

// Even slots this view does not paint must be valid in a complete theme.
#[cfg(any(test, not(feature = "probe")))]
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

#[cfg(any(test, not(feature = "probe")))]
fn parse(value: &str) -> Option<Palette> {
    let table = value.parse::<toml::Table>().ok()?;
    let base = match table.get("extends") {
        Some(key) => Some(palette::base(key.as_str()?)?),
        None => None,
    };
    let mut p = base.unwrap_or_else(|| palette::default(true));
    let mut present = [false; COLORS.len()];
    for (key, value) in &table {
        let key = key.replace('_', "-");
        match key.as_str() {
            "extends" => continue,
            "name" if !value.as_str()?.trim().is_empty() => continue,
            "dark" => {
                p.dark = value.as_bool()?;
                continue;
            }
            _ => {}
        }
        let index = COLORS.iter().position(|&slot| slot == key)?;
        present[index] = true;
        let rgb = AccentColour::parse(value.as_str()?)?.0;
        match key.as_str() {
            "ground" => p.bg = rgb,
            "bar" => p.panel = rgb,
            "card" => p.raised = rgb,
            "text1" => p.text = rgb,
            "text2" => p.dim = rgb,
            "solid" => p.solid = rgb,
            "on-solid" => p.on_solid = rgb,
            "ink" => p.ink = rgb,
            "accent" => p.accent = rgb,
            "error" => p.danger = rgb,
            _ => {}
        }
    }
    (base.is_some() || (table.contains_key("dark") && present.into_iter().all(|v| v))).then_some(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extended_themes_keep_unspecified_slots_and_validate_every_override() {
        let base = "extends = 'catppuccin-latte'\n";
        let p = parse(&format!("{base}on_solid = '#abc'")).unwrap();
        assert_eq!(p.on_solid, 0xAABBCC);
        assert_eq!(p.bg, 0xEFF1F5);
        assert!(!p.dark);
        for bad in ["name = ''", "dark = 1", "menu = 'oops'", "typo = '#fff'"] {
            assert!(parse(&format!("{base}{bad}")).is_none());
        }
    }

    #[test]
    fn complete_themes_require_every_colour_in_either_spelling() {
        for skip in 0..=COLORS.len() {
            let mut file = String::from("dark = true\n");
            for (i, key) in COLORS.iter().enumerate() {
                if i != skip {
                    file.push_str(&format!("{key} = '#456'\n"));
                }
            }
            for value in [file.clone(), file.replace('-', "_")] {
                assert_eq!(parse(&value).is_some(), skip == COLORS.len());
            }
        }
    }
}

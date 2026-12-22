//! Compile every language into one catalogue shared by the UI and the other crates.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::PathBuf;

use rspolib::prelude::TranslatedEntry;

pub fn build() {
    println!("cargo:rerun-if-changed=po");
    let debug = std::env::var_os("CARGO_CFG_DEBUG_ASSERTIONS").is_some();
    let mut dirs: Vec<_> = std::fs::read_dir("po")
        .expect("read po/")
        .map(|entry| entry.expect("read language directory").path())
        .filter(|dir| debug || !dir.ends_with("qps-ploc"))
        .filter(|dir| dir.join("LC_MESSAGES/featherplay.po").is_file())
        .collect();
    dirs.sort();

    let mut out = String::from("use featherplay_core::i18n::{Catalog, Entry, Language};\n");
    out.push_str("pub static CATALOG: Catalog = Catalog { languages: &[\n");
    // Catalog::text binary-searches (context, id). Each entry has one slot per language,
    // including None for missing, fuzzy, obsolete and untranslated strings.
    let mut entries = BTreeMap::new();
    for (index, dir) in dirs.iter().enumerate() {
        let code = dir
            .file_name()
            .and_then(|s| s.to_str())
            .expect("language tag");
        let path = dir.join("LC_MESSAGES/featherplay.po");
        let file = rspolib::pofile(path.as_path())
            .unwrap_or_else(|e| panic!("parse {}: {e}", path.display()));
        let name = file
            .metadata
            .get("X-Language-Name")
            .map_or(code, String::as_str);
        let plural = file
            .metadata
            .get("Plural-Forms")
            .and_then(|header| {
                header.split(';').find_map(|part| {
                    let (key, value) = part.split_once('=')?;
                    (key.trim() == "plural").then(|| value.trim())
                })
            })
            .unwrap_or("n != 1");
        writeln!(
            out,
            "Language {{ code: {code:?}, name: {name:?}, plural: {plural:?} }},"
        )
        .expect("write language");

        for entry in file
            .entries
            .into_iter()
            .filter(|e| e.translated() && !e.msgid.is_empty())
        {
            let key = (entry.msgctxt.unwrap_or_default(), entry.msgid);
            let forms = match entry.msgid_plural {
                Some(_) => entry.msgstr_plural,
                None => vec![entry.msgstr.expect("translated singular")],
            };
            let (_, translations) = entries.entry(key).or_insert_with(|| {
                (
                    entry.msgid_plural.unwrap_or_default(),
                    vec!["None".to_owned(); dirs.len()],
                )
            });
            translations[index] = format!("Some(&{forms:?})");
        }
    }
    out.push_str("], entries: &[\n");
    for ((context, id), (plural, translations)) in entries {
        writeln!(
            out,
            "Entry {{ context: {context:?}, id: {id:?}, plural: {plural:?}, forms: &[{}] }},",
            translations.join(", ")
        )
        .expect("write translation");
    }
    out.push_str("] };\n");
    let dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(dir.join("catalog.rs"), out).expect("write catalog.rs");
}

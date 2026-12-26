//! Compare the kana we can read and the space left for each run of kanji.
//! Unsupported spellings stay in the song. No dictionary or backtracking.

use std::collections::HashMap;

use super::reading::han;

/// Common kana in Unicode order, indexed from あ. Don't guess contractions.
fn kana(c: char) -> Option<&'static str> {
    const SPELLINGS: &[&str] = &[
        "a", "", "i", "", "u", "", "e", "", "o", "ka", "ga", "ki", "gi", "ku", "gu", "ke", "ge",
        "ko", "go", "sa", "za", "shi", "ji", "su", "zu", "se", "ze", "so", "zo", "ta", "da", "chi",
        "ji", "*", "tsu", "zu", "te", "de", "to", "do", "na", "ni", "nu", "ne", "no", "ha", "ba",
        "pa", "hi", "bi", "pi", "fu", "bu", "pu", "he", "be", "pe", "ho", "bo", "po", "ma", "mi",
        "mu", "me", "mo", "", "ya", "", "yu", "", "yo", "ra", "ri", "ru", "re", "ro", "", "wa", "",
        "", "wo", "n",
    ];
    let i = match c {
        'あ'..='ん' => c as usize - 'あ' as usize,
        'ア'..='ン' => c as usize - 'ア' as usize,
        _ => return None,
    };
    SPELLINGS.get(i).copied().filter(|s| !s.is_empty())
}

/// A copy can have a different line break. Look for an independent kana
/// match on the shared clock, without treating it as an aligned reading.
pub(super) fn plausible(original: &str, lower: &str) -> bool {
    let mut total = 0;
    let mut endings = 0;
    for word in lower
        .split(|c: char| !c.is_alphabetic())
        .filter(|s| !s.is_empty())
    {
        total += 1;
        endings +=
            usize::from(word.ends_with(['a', 'e', 'i', 'o', 'u', 'ā', 'ē', 'ī', 'ō', 'ū', 'n']));
    }
    endings * 2 >= total
        && (original
            .chars()
            .filter_map(kana)
            .any(|s| s != "*" && lower.contains(s))
            || endings == total && morae(&normalize(lower)).is_some())
}

fn normalize(lower: &str) -> String {
    lower
        .replace('ō', "ou")
        .replace('ū', "uu")
        .replace('а', "a")
}

fn morae(text: &str) -> Option<Vec<&str>> {
    const ONSETS: &[&str] = &[
        "", "k", "g", "s", "z", "sh", "j", "t", "d", "ch", "ts", "n", "h", "f", "b", "p", "m", "y",
        "r", "w", "ky", "gy", "ny", "hy", "by", "py", "my", "ry",
    ];
    let mut parts = Vec::new();
    for word in text.split(|c: char| !c.is_alphabetic()) {
        if !word.is_ascii() {
            return None;
        }
        let mut rest = word;
        while !rest.is_empty() {
            let Some(end) = rest.find(['a', 'e', 'i', 'o', 'u']) else {
                if rest != "n" {
                    return None;
                }
                parts.push("n");
                break;
            };
            let (mut part, tail) = rest.split_at(end + 1);
            if end > 1 && part.starts_with('n') && !part.starts_with("ny") {
                parts.push("n");
                part = &part[1..];
            } else if end > 1 && part.as_bytes()[0] == part.as_bytes()[1] {
                parts.push("*"); // small tsu
                part = &part[1..];
            }
            if !ONSETS.contains(&&part[..part.len() - 1]) {
                return None;
            }
            parts.push(part);
            rest = tail;
        }
    }
    Some(parts)
}

#[derive(Default)]
pub(super) struct Readings(HashMap<Vec<char>, String>);

impl Readings {
    pub(super) fn agrees(&mut self, source: &[char], lower: &str) -> bool {
        let lower = normalize(lower);
        let Some(parts) = morae(&lower) else {
            return false;
        };
        let mut rest = parts.as_slice();
        let mut start = 0;
        for (i, &c) in source.iter().enumerate() {
            if han(c) {
                continue;
            }
            let Some(sound) = kana(c) else { return false };
            let same = |part: &str| {
                sound == part || matches!((c, part), ('は', "wa") | ('へ', "e") | ('を', "o"))
            };
            let skipped = i - start;
            let Some(at) = (skipped..=skipped * 4).find(|&n| rest.get(n).is_some_and(|s| same(s)))
            else {
                return false;
            };
            if !self.agrees_on(&source[start..i], &rest[..at]) {
                return false;
            }
            rest = &rest[at + 1..];
            start = i + 1;
        }
        self.agrees_on(&source[start..], rest)
    }

    fn agrees_on(&mut self, kanji: &[char], sound: &[&str]) -> bool {
        if kanji.is_empty() {
            return sound.is_empty();
        }
        let spelling = sound.concat();
        (kanji.len()..=kanji.len() * 4).contains(&sound.len())
            && match self.0.get(kanji) {
                Some(first) => *first == spelling,
                None => {
                    self.0.insert(kanji.to_vec(), spelling);
                    true
                }
            }
    }
}

//! A second alphabet is only a clue. Check the same relation on every line
//! before taking any of them out of the song.

use std::collections::HashMap;

use super::{MIN_PAIRS, is_hangul, is_kana, is_latin};

/// Outer None means unknown. Inner None is the romanization switch.
pub(super) fn kind<'a>(
    lines: impl Iterator<Item = (&'a str, &'a str)>,
) -> Option<Option<&'static str>> {
    let mut count = 0;
    let mut language = None;
    let mut kana = super::japanese::Readings::default();
    let mut tones = HashMap::new();
    let mut originals = HashMap::new();
    let mut readings = HashMap::new();
    for (original, other) in lines {
        let lower = other.trim().to_lowercase();
        let original = original.trim();
        let source: Vec<_> = original.chars().filter(|c| c.is_alphabetic()).collect();
        if source.len() < 3 || source.iter().copied().any(is_latin) || chant(&lower) {
            return None;
        }
        // Repeated lines must agree both ways. A fixed reply to different
        // calls or a different answer each time could be a second voice.
        if originals
            .insert(original, other)
            .is_some_and(|s| s != other)
            || readings
                .insert(other, original)
                .is_some_and(|s| s != original)
            || !numbers(original).eq(numbers(&lower))
        {
            return None;
        }
        let line = if sounds_like(&source, &lower, &mut kana, &mut tones) {
            None
        } else {
            Some(translation(&lower)?)
        };
        if language.replace(line).is_some_and(|prev| prev != line) {
            return None;
        }
        count += 1;
    }
    // Repeating a duet doesn't make it a translation. When the wording
    // changes, require a literal anchor in each pair as well as the language.
    if count < MIN_PAIRS
        || language?.is_some()
            && originals.len() > 1
            && originals.keys().any(|s| numbers(s).next().is_none())
    {
        return None;
    }
    language
}

pub(super) fn chant(lower: &str) -> bool {
    let mut words = lower
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty());
    let first = words.next();
    words.clone().next().is_some() && words.all(|word| Some(word) == first)
}

fn numbers(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !c.is_ascii_digit())
        .filter(|n| !n.is_empty())
}

/// Only use clear markers for the two supported targets. In particular,
/// "para", "que", "está" and "dos" all occur in Spanish as well.
pub(super) fn translation(lower: &str) -> Option<&'static str> {
    let (mut en, mut pt, mut words) = (false, false, 0);
    for word in lower
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty())
    {
        match word {
            "the" | "this" | "that" | "with" | "you" | "your" | "our" | "my" | "and" | "from"
            | "have" | "they" | "will" | "there" | "when" | "their" | "these" | "what" => en = true,
            "não" | "você" | "vocês" | "minha" | "minhas" | "também" | "são" => pt = true,
            "oh" | "ooh" | "ah" | "la" => return None,
            _ => {}
        }
        words += 1;
    }
    match (words >= 3, en, pt) {
        (true, true, false) => Some("en"),
        (true, false, true) => Some("pt-BR"),
        _ => None,
    }
}

pub(super) fn han(c: char) -> bool {
    ('\u{3400}'..='\u{9fff}').contains(&c)
}

fn sounds_like(
    source: &[char],
    lower: &str,
    kana: &mut super::japanese::Readings,
    tones: &mut HashMap<char, String>,
) -> bool {
    if source.iter().copied().any(is_kana) {
        return kana.agrees(source, lower);
    }
    if source.iter().copied().all(han) {
        // Count syllables, require tone marks and check repeated signs.
        let mut syllables = lower.split_whitespace();
        return source.iter().all(|c| {
            let Some(word) = syllables.next() else {
                return false;
            };
            pinyin(word)
                && tones
                    .insert(*c, word.to_owned())
                    .is_none_or(|old| old == word)
        }) && syllables.next().is_none();
    }
    let latin: String = lower.chars().filter(|c| c.is_alphabetic()).collect();
    if source.iter().copied().all(is_hangul) {
        return korean(source, &latin);
    }
    // Require a consonant match throughout, not just the first initial.
    let mut skeleton = String::new();
    for c in source {
        let consonant = match c.to_lowercase().next() {
            Some(
                'а' | 'е' | 'ё' | 'и' | 'о' | 'у' | 'ы' | 'э' | 'ю' | 'я' | 'ь' | 'ъ' | 'ا' | 'أ'
                | 'آ' | 'إ' | 'ي' | 'و',
            ) => "",
            Some('б' | 'ب') => "b",
            Some('в') => "v",
            Some('г') => "g",
            Some('д' | 'د' | 'ض') => "d",
            Some('ж') => "zh",
            Some('з' | 'ز') => "z",
            Some('й') => "y",
            Some('к' | 'ك') => "k",
            Some('ق') => "q",
            Some('л' | 'ل') => "l",
            Some('м' | 'م') => "m",
            Some('н' | 'ن') => "n",
            Some('п') => "p",
            Some('р' | 'ر') => "r",
            Some('с' | 'س' | 'ص') => "s",
            Some('т' | 'ت' | 'ط') => "t",
            Some('ф' | 'ف') => "f",
            Some('х' | 'خ') => "kh",
            Some('ح' | 'ه') => "h",
            Some('ц') => "ts",
            Some('ч') => "ch",
            Some('ш' | 'ش') => "sh",
            Some('ج') => "j",
            _ => return false,
        };
        skeleton.push_str(consonant);
    }
    skeleton.len() >= 3
        && skeleton
            .chars()
            .eq(latin.chars().filter(|c| !"aeiou".contains(*c)))
}

// A tone mark alone also occurs in other languages. After the initial,
// expect only vowels and the optional final n, ng or r.
fn pinyin(word: &str) -> bool {
    let stem = word
        .strip_suffix("ng")
        .or_else(|| word.strip_suffix(['n', 'r']))
        .unwrap_or(word);
    let vowels = ["zh", "ch", "sh"]
        .iter()
        .find_map(|p| stem.strip_prefix(p))
        .or_else(|| stem.strip_prefix(|c: char| "bpmfdtnlgkhjqxrzcswy".contains(c)))
        .unwrap_or(stem);
    let mut tones = 0;
    for c in vowels.chars() {
        if "āáǎàēéěèīíǐìōóǒòūúǔùǖǘǚǜ".contains(c) {
            tones += 1;
        } else if !"aeiouü".contains(c) {
            return false;
        }
    }
    tones == 1 && vowels.chars().count() <= 3
}

/// Each Hangul syllable encodes its onset, vowel and optional final.
fn korean(source: &[char], mut latin: &str) -> bool {
    let onset = [
        "g", "kk", "n", "d", "tt", "r", "m", "b", "pp", "s", "ss", "", "j", "jj", "ch", "k", "t",
        "p", "h",
    ];
    let vowel = [
        "a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo",
        "we", "wi", "yu", "eu", "ui", "i",
    ];
    let final_ = [
        "", "k", "k", "k", "n", "n", "n", "t", "l", "k", "m", "p", "l", "l", "p", "l", "m", "p",
        "p", "t", "t", "ng", "t", "t", "k", "t", "p", "t",
    ];
    for &c in source {
        if !('가'..='힣').contains(&c) {
            return false;
        }
        let i = c as usize - '가' as usize;
        for piece in [onset[i / 588], vowel[(i / 28) % 21], final_[i % 28]] {
            let Some(rest) = latin.strip_prefix(piece) else {
                return false;
            };
            latin = rest;
        }
    }
    latin.is_empty()
}

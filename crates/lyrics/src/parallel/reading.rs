//! A clock identifies candidates. Only a matching pronunciation can remove
//! an individual reply. Translations still need the entire set to agree.

use std::collections::{HashMap, HashSet};

use super::{MIN_PAIRS, is_hangul, is_kana, is_latin};

pub(super) struct Selection {
    pub language: Option<&'static str>,
    pub matched: Vec<bool>,
}

pub(super) fn select<'a>(
    lines: impl Iterator<Item = (&'a str, &'a str)>,
    plain: bool,
) -> Option<Selection> {
    let mut candidates = Vec::new();
    let mut kana = super::japanese::Readings::default();
    let mut tones = HashMap::new();
    let mut translations = Vec::new();
    for (original, other) in lines {
        let lower = other.trim().to_lowercase();
        let original = original.trim();
        let source: Vec<_> = original.chars().filter(|c| c.is_alphabetic()).collect();
        let agrees = !chant(&lower) && numbers(original).eq(numbers(&lower));
        let reading = agrees
            && if source.iter().copied().any(is_kana) {
                kana.agrees(original, &lower)
            } else if source.len() >= 2 && source.iter().copied().all(is_hangul) {
                let latin: String = lower.chars().filter(|c| c.is_alphabetic()).collect();
                korean(original, &latin)
            } else {
                sounds_like(&source, &lower, &mut tones)
            };
        if !reading
            && agrees
            && source.len() >= 3
            && !source.iter().copied().any(is_latin)
            && let Some(language) = translation(&lower)
        {
            translations.push((original, other, language));
        }
        candidates.push(reading.then_some((original, lower)));
    }
    // Four different examples establish a pattern even in plain text or
    // among replies. A repeated chorus can only qualify on a complete clock.
    if candidates.len() < MIN_PAIRS {
        return None;
    }
    // A common answer to different calls could be a second voice. Keep
    // every occurrence of it without invalidating unrelated pairs.
    let mut meanings = HashMap::new();
    for (original, reading) in candidates.iter().flatten() {
        let seen = meanings.entry(reading).or_insert(Some(original));
        if *seen != Some(original) {
            *seen = None;
        }
    }
    let mut originals = HashSet::new();
    let mut matched: Vec<_> = candidates
        .iter()
        .map(|candidate| {
            if let Some((original, reading)) = candidate
                && meanings[reading].is_some()
            {
                originals.insert(original);
                return true;
            }
            false
        })
        .collect();
    if (!plain && matched.iter().all(|m| *m)) || originals.len() >= MIN_PAIRS {
        return Some(Selection {
            language: None,
            matched,
        });
    }
    if plain || translations.len() != matched.len() {
        return None;
    }
    let language = translations[0].2;
    let mut calls = HashMap::new();
    let mut replies = HashMap::new();
    for (original, other, lang) in translations {
        if lang != language
            || calls.insert(original, other).is_some_and(|s| s != other)
            || replies
                .insert(other, original)
                .is_some_and(|s| s != original)
        {
            return None;
        }
    }
    // A varying translation needs a literal anchor in each pair.
    if calls.len() > 1 && calls.keys().any(|s| numbers(s).next().is_none()) {
        return None;
    }
    matched.fill(true);
    Some(Selection {
        language: Some(language),
        matched,
    })
}

fn chant(lower: &str) -> bool {
    let mut words = lower
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| !w.is_empty());
    let first = words.next();
    if words.clone().next().is_none() {
        return matches!(first, Some("oh" | "ooh" | "ah" | "la"));
    }
    words.all(|word| Some(word) == first)
}

fn numbers(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !c.is_ascii_digit())
        .filter(|n| !n.is_empty())
}

/// Only use clear markers for the two supported targets. In particular,
/// "para", "que", "está" and "dos" all occur in Spanish as well.
fn translation(lower: &str) -> Option<&'static str> {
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

fn sounds_like(source: &[char], lower: &str, tones: &mut HashMap<char, String>) -> bool {
    if source.len() < 3 || source.iter().copied().any(is_latin) {
        return false;
    }
    if source.iter().copied().all(han) {
        // Count syllables, require tone marks and check repeated signs.
        let mut syllables = lower.split_whitespace();
        let mut line = HashMap::new();
        for &c in source {
            let Some(word) = syllables.next() else {
                return false;
            };
            if !pinyin(word)
                || tones.get(&c).is_some_and(|old| old != word)
                || line
                    .insert(c, word.to_owned())
                    .is_some_and(|old| old != word)
            {
                return false;
            }
        }
        if syllables.next().is_some() {
            return false;
        }
        tones.extend(line);
        return true;
    }
    let latin: String = lower.chars().filter(|c| c.is_alphabetic()).collect();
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
fn korean(source: &str, mut latin: &str) -> bool {
    let onset = [
        "g", "kk", "n", "d", "tt", "r", "m", "b", "pp", "s", "ss", "", "j", "jj", "ch", "k", "t",
        "p", "h",
    ];
    let vowel = [
        "a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo",
        "we", "wi", "yu", "eu", "ui", "i",
    ];
    // A final before a vowel moves to the following syllable, retaining
    // the first consonant of a cluster. ㅇ stays ng and ㅎ falls silent.
    let closed = [
        "", "k", "k", "k", "n", "n", "n", "t", "l", "k", "m", "l", "l", "l", "p", "l", "m", "p",
        "p", "t", "t", "ng", "t", "t", "k", "t", "p", "t",
    ];
    let linked = [
        "", "g", "kk", "ks", "n", "nj", "n", "d", "r", "lg", "lm", "lb", "ls", "lt", "lp", "r",
        "m", "b", "ps", "s", "ss", "ng", "j", "ch", "k", "t", "p", "",
    ];
    // Keep word boundaries. A final before a space stays with its own word.
    let mut syllables = source.chars().peekable();
    let mut double_l = false;
    while let Some(c) = syllables.next() {
        if !c.is_alphabetic() {
            continue;
        }
        if !('가'..='힣').contains(&c) {
            return false;
        }
        let i = c as usize - '가' as usize;
        let first = if double_l { "l" } else { onset[i / 588] };
        let next = syllables
            .peek()
            .filter(|c| ('가'..='힣').contains(*c))
            .map(|&c| onset[(c as usize - '가' as usize) / 588]);
        let last = closed[i % 28];
        double_l = matches!((last, next), ("l", Some("r" | "n")) | ("n", Some("r")));
        let final_sound = match (last, next) {
            (_, Some("")) => linked[i % 28],
            _ if double_l => "l",
            ("t", Some("n" | "m")) => "n",
            ("k", Some("n" | "m")) => "ng",
            ("p", Some("n" | "m")) => "m",
            _ => last,
        };
        for piece in [first, vowel[(i / 28) % 21], final_sound] {
            let Some(rest) = latin.strip_prefix(piece) else {
                return false;
            };
            latin = rest;
        }
    }
    latin.is_empty()
}

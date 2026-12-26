//! Evidence for the kind of a companion. The app offers English and Brazilian
//! Portuguese. Don't attach another language to either, or assume every Latin
//! alphabet text is a pronunciation.

use super::{MIN_PAIRS, is_hangul, is_kana, is_latin};

/// Outer None means unknown. Inner None is the romanization switch.
pub(super) fn kind<'a>(
    lines: impl Iterator<Item = (&'a str, &'a str)>,
) -> Option<Option<&'static str>> {
    const ENGLISH: &[&str] = &[
        "the", "this", "that", "with", "you", "your", "our", "my", "and", "from", "have", "they",
        "will", "for", "there", "when", "their", "these", "what",
    ];
    const PORTUGUESE: &[&str] = &[
        "não", "uma", "você", "sua", "seu", "meu", "minha", "nós", "que", "está", "com", "para",
        "quando", "das", "dos", "também",
    ];
    let (mut count, mut en, mut pt, mut sound) = (0, 0, 0, 0);
    for (original, other) in lines {
        count += 1;
        let lower = other.trim().to_lowercase();
        let has = |markers: &[&str]| {
            lower
                .split(|c: char| !c.is_alphabetic())
                .any(|w| markers.contains(&w))
        };
        en += usize::from(has(ENGLISH));
        pt += usize::from(has(PORTUGUESE));
        sound += usize::from(sounds_like(original, &lower));
    }
    if count < MIN_PAIRS {
        return None;
    }
    let likely = |n| n >= 3 && n * 4 >= count;
    if likely(en) && !likely(pt) {
        Some(Some("en"))
    } else if likely(pt) && !likely(en) {
        Some(Some("pt-BR"))
    } else if !likely(en) && !likely(pt) && sound * 2 >= count {
        Some(None)
    } else {
        None
    }
}

/// A spelling check, not a transliterator. Look for script-specific clues in
/// several lines. A translation with no recognisable words stays unclassified.
pub(super) fn sounds_like(original: &str, lower: &str) -> bool {
    let Some(c) = original
        .chars()
        .find(|c| c.is_alphabetic() && !is_latin(*c))
    else {
        return false;
    };
    let words = || {
        lower
            .split(|c: char| !c.is_alphabetic())
            .filter(|w| !w.is_empty())
    };
    let Some(first) = words().next() else {
        return false;
    };
    if original.chars().any(is_kana) {
        // Morae end in a vowel or n. Non-Japanese loans in the transcription
        // can fail this check without ruling out the rest of the sheet.
        let mut vowels = 0;
        for word in words() {
            if !word.ends_with(['a', 'e', 'i', 'o', 'u', 'ā', 'ē', 'ī', 'ō', 'ū', 'n'])
                || word.contains(['l', 'q', 'v', 'x'])
            {
                return false;
            }
            vowels += word
                .matches(['a', 'e', 'i', 'o', 'u', 'ā', 'ē', 'ī', 'ō', 'ū'])
                .count();
        }
        let kana = original.chars().filter(|&c| is_kana(c)).count();
        return vowels >= 2 && vowels * 2 >= kana && vowels <= original.chars().count() * 3;
    }
    if is_hangul(c) && ('가'..='힣').contains(&c) {
        const ONSETS: [&str; 19] = [
            "gk", "kg", "n", "dt", "dt", "rl", "m", "bp", "bp", "s", "s", "aeiouwy", "j", "j", "c",
            "k", "t", "p", "h",
        ];
        let onset = (c as usize - '가' as usize) / 588;
        return first.starts_with(|c: char| ONSETS[onset].contains(c))
            && lower.contains(['a', 'e', 'i', 'o', 'u']);
    }
    if ('\u{3400}'..='\u{9fff}').contains(&c) {
        let han = original
            .chars()
            .filter(|c| ('\u{3400}'..='\u{9fff}').contains(c))
            .count();
        return han >= 2
            && words().count() == han
            && words().all(|word| {
                word.chars().count() <= 7
                    && word.trim_end_matches('g').trim_end_matches('n').ends_with([
                        'a', 'ā', 'á', 'ǎ', 'à', 'e', 'ē', 'é', 'ě', 'è', 'i', 'ī', 'í', 'ǐ', 'ì',
                        'o', 'ō', 'ó', 'ǒ', 'ò', 'u', 'ū', 'ú', 'ǔ', 'ù', 'ü', 'ǖ', 'ǘ', 'ǚ', 'ǜ',
                        'r',
                    ])
            });
    }
    // A conservative initial correspondence for Cyrillic and Arabic.
    let starts = match c.to_lowercase().next() {
        Some('а' | 'ا' | 'أ' | 'آ') => "a",
        Some('б' | 'ب') => "b",
        Some('в' | 'ف') => "vf",
        Some('г' | 'غ') => "gh",
        Some('д' | 'د' | 'ض') => "d",
        Some('е' | 'ё' | 'э' | 'ي') => "ey",
        Some('ж' | 'з' | 'ز') => "z",
        Some('и' | 'й' | 'ы') => "iy",
        Some('к' | 'ك' | 'ق') => "kq",
        Some('л' | 'ل') => "l",
        Some('м' | 'م') => "m",
        Some('н' | 'ن') => "n",
        Some('о') => "o",
        Some('п') => "p",
        Some('р' | 'ر') => "r",
        Some('с' | 'ш' | 'щ' | 'س' | 'ش' | 'ص') => "s",
        Some('т' | 'ت' | 'ط' | 'ث') => "t",
        Some('у') => "u",
        Some('ф') => "f",
        Some('х' | 'ح' | 'ه' | 'خ') => "hk",
        Some('ц' | 'ч') => "ct",
        Some('ю' | 'я') => "yij",
        Some('ج') => "jg",
        Some('و') => "w",
        _ => return false,
    };
    first.starts_with(|c: char| starts.contains(c))
        && words().count() == original.split_whitespace().count()
}

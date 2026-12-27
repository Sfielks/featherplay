//! What a title, an artist line and an album name say, word by word, for `matching`.

use std::collections::BTreeSet;

use featherplay_core::text;
use serde::{Deserialize, Serialize};

/// Small letters, without accents on Latin ones and without signs, one space between words.
/// Marks of other scripts stay: there they make another letter. Hyphens, brackets and the
/// `*` of a hidden letter stay too. With `commas`, a comma is a word of its own, which tells
/// names apart.
pub(super) fn plain(text: &str, commas: bool) -> String {
    let letters = letters(text);
    let latin = |at: Option<usize>| {
        at.and_then(|at| letters.get(at))
            .is_some_and(char::is_ascii_lowercase)
    };
    let mut out = String::with_capacity(text.len());
    let mut before = ' ';
    for (i, &c) in letters.iter().enumerate() {
        let (prev, next) = (i.checked_sub(1), Some(i + 1));
        let c = match c {
            '$' if latin(prev) || latin(next) => 's',
            '!' if latin(prev) && latin(next) => 'i',
            '\'' | '‘' | '’' | 'ʼ' | '`' | '´' => continue,
            // Stars around a name, not in it.
            '*' if before != '*' && !before.is_alphanumeric() => continue,
            c => c,
        };
        before = c;
        match c {
            ',' | ';' if commas => out.push_str(" , "),
            '&' => out.push_str(" and "),
            '【' => out.push('['),
            '】' => out.push(']'),
            ',' | ';' | '.' | '?' | '!' | '/' | '\\' | ':' | '"' | '“' | '”' | '„' | '«' | '»'
            | '+' | '#' | '|' | '~' | '<' | '>' | '=' | '_' | '…' | '·' | '•' | '、' | '。'
            | '・' | '–' | '—' | '「' | '」' | '『' | '』' => out.push(' '),
            c => out.push(c),
        }
    }
    let words: Vec<&str> = out.split_whitespace().collect();
    words.join(" ")
}

/// The Latin letters that are a plain one with a mark, by the plain one.
const ACCENTS: [(char, &str); 25] = [
    ('a', "àáâãäåāăąǎǟǡǻȁȃȧḁạảấầẩẫậắằẳẵặ"),
    ('b', "ḃḅḇ"),
    ('c', "çćĉċčḉ"),
    ('d', "ďḋḍḏḑḓđð"),
    ('e', "èéêëēĕėęěȅȇȩḕḗḙḛḝẹẻẽếềểễệ"),
    ('f', "ḟ"),
    ('g', "ĝğġģǧǵḡ"),
    ('h', "ĥȟḣḥḧḩḫẖ"),
    ('i', "ìíîïĩīĭįıǐȉȋḭḯỉị"),
    ('j', "ĵǰ"),
    ('k', "ķǩḱḳḵ"),
    ('l', "ĺļľłḷḹḻḽ"),
    ('m', "ḿṁṃ"),
    ('n', "ñńņňǹṅṇṉṋ"),
    ('o', "òóôõöøōŏőơǒǫǭȍȏȫȭȯȱṍṏṑṓọỏốồổỗộớờởỡợ"),
    ('p', "ṕṗ"),
    ('r', "ŕŗřȑȓṙṛṝṟ"),
    ('s', "śŝşšșṡṣṥṧṩ"),
    ('t', "ţťțṫṭṯṱẗ"),
    ('u', "ùúûüũūŭůűųưǔǖǘǚǜȕȗṳṵṷṹṻụủứừửữự"),
    ('v', "ṽṿ"),
    ('w', "ŵẁẃẅẇẉẘ"),
    ('x', "ẋẍ"),
    ('y', "ýÿŷȳẏẙỳỵỷỹ"),
    ('z', "źżžẑẓẕ"),
];

/// Small letters of one form: no styled or full-width ones, no Latin accents, and a mark that
/// follows its letter joined to it.
fn letters(text: &str) -> Vec<char> {
    let mut out: Vec<char> = Vec::with_capacity(text.len());
    let full_width = |c: char| match c {
        '\u{FF01}'..='\u{FF5E}' => char::from_u32(u32::from(c) - 0xFEE0).unwrap_or(c),
        c => c,
    };
    let text = text::plain(text);
    for c in text.chars().map(full_width).flat_map(char::to_lowercase) {
        match c {
            c if c.is_ascii() => out.push(c),
            'ß' => out.extend(['s', 's']),
            'æ' => out.extend(['a', 'e']),
            'œ' => out.extend(['o', 'e']),
            'þ' => out.extend(['t', 'h']),
            'ĳ' => out.extend(['i', 'j']),
            'ς' => out.push('σ'),
            'ё' => out.push('е'),
            '\u{300}'..='\u{36F}' => match (out.last(), c) {
                (Some('a'..='z'), _) | (Some('е'), '\u{308}') => {}
                (Some('и'), '\u{306}') => {
                    out.pop();
                    out.push('й');
                }
                _ => out.push(c),
            },
            '\u{3099}' | '\u{309A}' => match out.last().and_then(|&kana| voiced(kana, c)) {
                Some(joined) => {
                    out.pop();
                    out.push(joined);
                }
                None => out.push(c),
            },
            c => {
                let base = ACCENTS.iter().find(|(_, with)| with.contains(c));
                out.push(base.map_or(c, |&(base, _)| base));
            }
        }
    }
    out
}

/// Kana with the mark that follows it: か and ゛ are が.
fn voiced(kana: char, mark: char) -> Option<char> {
    let ha = matches!(
        kana,
        'は' | 'ひ' | 'ふ' | 'へ' | 'ほ' | 'ハ' | 'ヒ' | 'フ' | 'ヘ' | 'ホ'
    );
    let step = match (mark, kana) {
        ('\u{309A}', _) if ha => 2,
        ('\u{309A}', _) => return None,
        (_, 'う') => return Some('ゔ'),
        (_, 'ウ') => return Some('ヴ'),
        _ if ha => 1,
        // The plain ones stand in front of the voiced ones.
        (_, 'か' | 'き' | 'く' | 'け' | 'こ' | 'さ' | 'し' | 'す' | 'せ' | 'そ') => 1,
        (_, 'た' | 'ち' | 'つ' | 'て' | 'と') => 1,
        (_, 'カ' | 'キ' | 'ク' | 'ケ' | 'コ' | 'サ' | 'シ' | 'ス' | 'セ' | 'ソ') => 1,
        (_, 'タ' | 'チ' | 'ツ' | 'テ' | 'ト') => 1,
        _ => return None,
    };
    char::from_u32(u32::from(kana) + step)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Script {
    Latin,
    Other,
}

/// The script most letters of a text are in. None for numbers and signs.
pub(super) fn script(text: &str) -> Option<Script> {
    let latin = text.chars().filter(char::is_ascii_lowercase).count();
    let other = text.chars().filter(|c| c.is_alphabetic()).count() - latin;
    match (latin, other) {
        (0, 0) => None,
        _ if latin > other => Some(Script::Latin),
        _ => Some(Script::Other),
    }
}

/// Another recording than the plain song.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Version {
    Live,
    Remix,
    Acoustic,
    Instrumental,
    Karaoke,
    Cover,
    Fast,
    Slow,
    EightD,
    Demo,
    Short,
    Long,
    Acapella,
    /// Recorded once more, or in some other way that has no name here.
    Other,
}

/// How titles say a version: in whole words, and in scripts without spaces also inside one.
struct Signs {
    words: &'static [&'static str],
    inside: &'static [&'static str],
}

const VERSIONS: [(Version, Signs); 14] = [
    (
        Version::Live,
        Signs {
            words: &[
                "live",
                "en vivo",
                "en directo",
                "ao vivo",
                "dal vivo",
                "na zywo",
                "nazivo",
                "uzivo",
                "zive",
                "canli",
                "en public",
                "concert",
                "concerts",
                "in concerto",
                "concierto",
                "im konzert",
                "koncert",
                "unplugged",
            ],
            inside: &[
                "라이브",
                "현장",
                "실황",
                "콘서트",
                "ライブ",
                "ライヴ",
                "コンサート",
                "现场",
                "現場",
                "演唱会",
                "演唱會",
                "концерт",
                "живой",
                "живое",
                "вживую",
                "наживо",
                "ζωντα",
                "בהופעה",
                "حفل",
                "คอนเสิร์ต",
            ],
        },
    ),
    (
        Version::Remix,
        Signs {
            words: &[
                "remix",
                "remixes",
                "remixed",
                "remixe",
                "remixen",
                "remezcla",
                "remezclas",
                "rmx",
                "bootleg",
                "flip",
                "vip",
                "rework",
            ],
            inside: &[
                "リミックス",
                "리믹스",
                "ремикс",
                "混音",
                "רמיקס",
                "ريمكس",
                "รีมิกซ์",
            ],
        },
    ),
    (
        Version::Acoustic,
        Signs {
            words: &[
                "acoustic",
                "acoustics",
                "akustik",
                "akustisch",
                "akustisk",
                "akoestisch",
                "acoustique",
                "acustico",
                "acustica",
                "akusticky",
                "akustycznie",
            ],
            inside: &[
                "アコースティック",
                "어쿠스틱",
                "акусти",
                "ακουστ",
                "אקוסטי",
                "不插电",
                "不插電",
            ],
        },
    ),
    (
        Version::Instrumental,
        Signs {
            words: &[
                "instrumental",
                "instrumentals",
                "instrumentale",
                "instrumentales",
                "strumentale",
                "off vocal",
            ],
            inside: &[
                "インスト",
                "オフボーカル",
                "伴奏",
                "반주",
                "инструментал",
                "纯音乐",
                "純音樂",
            ],
        },
    ),
    (
        Version::Karaoke,
        Signs {
            words: &["karaoke"],
            inside: &[
                "カラオケ",
                "노래방",
                "караоке",
                "伴唱",
                "คาราโอเกะ",
                "קריוקי",
            ],
        },
    ),
    (
        Version::Cover,
        Signs {
            words: &[
                "cover",
                "covers",
                "tribute",
                "tributo",
                "made famous",
                "in the style of",
                "originally performed",
            ],
            inside: &["カバー", "커버", "кавер", "翻唱"],
        },
    ),
    (
        Version::Fast,
        Signs {
            words: &["sped up", "speed up", "spedup", "nightcore"],
            inside: &["스페드업", "스피드업", "スペッドアップ", "ускорен"],
        },
    ),
    (
        Version::Slow,
        Signs {
            words: &["slowed", "daycore", "reverb"],
            inside: &["замедлен", "슬로우"],
        },
    ),
    (
        Version::EightD,
        Signs {
            words: &["8d"],
            inside: &[],
        },
    ),
    (
        Version::Demo,
        Signs {
            words: &["demo", "demos", "maqueta"],
            inside: &["デモ", "데모", "демо"],
        },
    ),
    (
        Version::Short,
        Signs {
            words: &["radio edit", "edit", "short version"],
            inside: &[],
        },
    ),
    (
        Version::Long,
        Signs {
            words: &["extended", "club mix"],
            inside: &[],
        },
    ),
    (
        Version::Acapella,
        Signs {
            words: &[
                "acapella",
                "acappella",
                "a capella",
                "a cappella",
                "acapellas",
            ],
            inside: &["アカペラ", "아카펠라", "акапелла", "阿卡贝拉"],
        },
    ),
    (
        Version::Other,
        Signs {
            words: &[
                "re recorded",
                "re recording",
                "re recordings",
                "rerecorded",
                "rerecording",
                "rerecordings",
                "new recording",
                "new recordings",
            ],
            inside: &["再録", "재녹음", "перезапис", "重录", "重錄"],
        },
    ),
];

/// What only the name of an album says so: the title of a song can be about it.
const ALBUMS: [(Version, Signs); 10] = [
    (
        Version::Live,
        Signs {
            words: &["session", "sessions", "bootlegs"],
            inside: &[],
        },
    ),
    (
        Version::Remix,
        Signs {
            words: &[
                "mix",
                "mixes",
                "mixed",
                "reworks",
                "reworked",
                "reimagined",
                "bootlegs",
            ],
            inside: &[],
        },
    ),
    (
        Version::Acoustic,
        Signs {
            words: &["stripped"],
            inside: &[],
        },
    ),
    (
        Version::Instrumental,
        Signs {
            words: &["backing track", "backing tracks"],
            inside: &[],
        },
    ),
    (
        Version::Cover,
        Signs {
            words: &["covered", "homage", "hommage", "homenaje"],
            inside: &[],
        },
    ),
    (
        Version::Fast,
        Signs {
            words: &["sped", "faster"],
            inside: &[],
        },
    ),
    (
        Version::Slow,
        Signs {
            words: &["slow", "slower"],
            inside: &[],
        },
    ),
    (
        Version::Demo,
        Signs {
            words: &["outtake", "outtakes", "early version", "early versions"],
            inside: &[],
        },
    ),
    (
        Version::Short,
        Signs {
            words: &["edits"],
            inside: &[],
        },
    ),
    (
        Version::Other,
        Signs {
            words: &[
                "version",
                "versions",
                "versione",
                "versioni",
                "versao",
                "versoes",
                "versie",
                "wersja",
                "verze",
                "versiyon",
                "alternate",
                "alternative",
                "lofi",
                "lo fi",
                "8 bit",
                "orchestral",
                "symphonic",
            ],
            inside: &["バージョン", "ヴァージョン", "버전", "版本", "верси"],
        },
    ),
];

/// The same recording all the same. "2017 Remaster" and its kin are in `same_at`.
const SAME: &[&str] = &[
    "explicit",
    "clean",
    "album version",
    "original mix",
    "original version",
    "single version",
    "mono",
    "stereo",
    "bonus track",
    "official music video",
    "official music audio",
    "official video",
    "official audio",
    "official lyric video",
    "lyric video",
    "audio",
    "deluxe edition",
    "deluxe version",
    "deluxe",
    "long live",
];

/// Words that make " - " the start of a tail, and that a bracket in another script can't hold
/// if it's to be the title once more. No version is known by them, so they count as words.
const TAIL: Signs = Signs {
    words: &[
        "version",
        "ver",
        "reprise",
        "interlude",
        "commentary",
        "session",
        "sessions",
        "mixed",
        "medley",
    ],
    inside: &[
        "版",
        "버전",
        "バージョン",
        "ヴァージョン",
        "версия",
        "피아노",
        "ピアノ",
        "钢琴",
        "鋼琴",
        "пианино",
        "オーケストラ",
        "오케스트라",
        "オルゴール",
        "日本語",
        "한국어",
        "영어",
        "英語",
        "英文",
        "中文",
        "国语",
        "國語",
        "粤语",
        "粵語",
    ],
};

const GUESTS: &[&str] = &["feat", "ft", "featuring"];
/// These open a guest's name only in a bracket: "(with Strings)" has none.
const WITH: &[&str] = &["with", "con", "mit", "w"];
const NOT_GUESTS: &[&str] = &[
    "strings",
    "orchestra",
    "choir",
    "lyrics",
    "intro",
    "outro",
    "commentary",
    "symphony",
    "band",
    "piano",
    "applause",
];
/// Words of a tail that say nothing alone.
const EMPTY: &[&str] = &[
    "version", "ver", "edition", "the", "and", "in", "at", "from", "on",
];

/// How many words from `at` on are `phrase`; 0 if they aren't.
fn phrase_at(words: &[String], at: usize, phrase: &str) -> usize {
    let mut here = words[at..].iter();
    if phrase
        .split(' ')
        .all(|p| here.next().is_some_and(|w| w == p))
    {
        phrase.split(' ').count()
    } else {
        0
    }
}

fn any_phrase_at(words: &[String], at: usize, phrases: &[&str]) -> usize {
    phrases
        .iter()
        .map(|p| phrase_at(words, at, p))
        .find(|&n| n > 0)
        .unwrap_or(0)
}

fn version_at(version: Version, signs: &Signs, words: &[String], at: usize) -> usize {
    // Whose mix it is stays with the version's words, as with "<name> remix".
    let mix = version == Version::Remix
        && words[at] == "mix"
        && at
            .checked_sub(1)
            .is_some_and(|before| words[before] != "original");
    match any_phrase_at(words, at, signs.words) {
        0 if mix => 1,
        n => n,
    }
}

/// "2017 Remaster", "Digitally Remastered in 2009", or a phrase of `SAME`.
fn same_at(words: &[String], at: usize) -> usize {
    let is = |i: usize, any: &[&str]| words.get(i).is_some_and(|w| any.contains(&w.as_str()));
    let year = |i: usize| {
        words
            .get(i)
            .is_some_and(|w| w.len() == 4 && w.bytes().all(|b| b.is_ascii_digit()))
    };
    let mut end = at + usize::from(year(at));
    end += usize::from(is(end, &["digital", "digitally"]));
    if is(end, &["remaster", "remastered"]) {
        end += 1;
        if year(end) {
            end += 1;
        } else if is(end, &["in"]) && year(end + 1) {
            end += 2;
        }
        return end - at;
    }
    any_phrase_at(words, at, SAME)
}

/// Takes every match out. `at` says how many words from a place on are one.
fn strike(words: &mut Vec<String>, at: impl Fn(&[String], usize) -> usize) {
    let mut i = 0;
    while i < words.len() {
        match at(words, i) {
            0 => i += 1,
            n => drop(words.drain(i..i + n)),
        }
    }
}

fn has(words: &[String], at: impl Fn(&[String], usize) -> usize) -> bool {
    (0..words.len()).any(|i| at(words, i) > 0)
}

/// The words of a text that `plain` made.
fn words(text: &str) -> Vec<String> {
    text.split([' ', '-', ','])
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect()
}

/// "Pt. II" and "Part 2" are one.
fn numbered(mut words: Vec<String>) -> Vec<String> {
    const ROMAN: [&str; 10] = ["i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x"];
    for i in 0..words.len() {
        if matches!(words[i].as_str(), "pt" | "part" | "teil" | "parte") {
            words[i] = "part".to_owned();
        } else if i > 0
            && words[i - 1] == "part"
            && let Some(n) = ROMAN.iter().position(|r| *r == words[i])
        {
            words[i] = (n + 1).to_string();
        }
    }
    words
}

fn says_version(words: &[String], text: &str) -> bool {
    VERSIONS.iter().any(|(version, signs)| {
        has(words, |w, i| version_at(*version, signs, w, i))
            || signs.inside.iter().any(|s| text.contains(s))
    })
}

/// A shortcut must be stricter than automatic matching. Even a label
/// common to both titles can name a different recording.
pub(super) fn marked(text: &str) -> bool {
    let text = text.replace(['(', ')', '[', ']'], " ");
    let words = words(&text);
    says_version(&words, &text)
        || is_tail(&text)
        || words
            .iter()
            .any(|w| matches!(w.as_str(), "video" | "versao" | "remaster" | "remastered"))
}

/// Whether `text` holds a sign of `TAIL`.
pub(super) fn is_tail(text: &str) -> bool {
    let words = words(text);
    has(&words, |w, i| any_phrase_at(w, i, TAIL.words))
        || TAIL.inside.iter().any(|s| text.contains(s))
}

/// "from The Lion King (Original Motion Picture Soundtrack)": where a song is known from.
/// "From the Vault" is a recording of its own.
fn is_screen(words: &[String]) -> bool {
    let word = |i: usize| words.get(i).map(String::as_str);
    word(0) == Some("from")
        && (word(1), word(2)) != (Some("the"), Some("vault"))
        && (1..words.len()).any(|i| {
            phrase_at(words, i, "motion picture") > 0
                || ["soundtrack", "film", "movie", "series", "musical"]
                    .iter()
                    .any(|end| words[i].ends_with(end))
        })
}

/// A title taken apart.
#[derive(Default)]
pub(super) struct Title {
    /// The name itself, without brackets and tails.
    pub words: Vec<String>,
    pub versions: BTreeSet<Version>,
    /// What stands beside the version's word, sorted: the place, whose remix.
    pub version_words: Vec<String>,
    pub guests: Vec<String>,
    /// Every other bracket or tail: "Taylor's Version", "Reprise", "Part 2".
    pub others: BTreeSet<Vec<String>>,
    /// All words in a row, brackets or not.
    pub flat: Vec<String>,
}

impl Title {
    pub(super) fn new(title: &str) -> Self {
        let mut name = plain(title, true);
        let mut out = Self {
            flat: numbered(words(&name.replace(['(', ')', '[', ']'], " "))),
            ..Self::default()
        };
        let mut tails: Vec<String> = Vec::new();
        while let Some((open, close)) = inner_bracket(&name) {
            tails.push(name[open + 1..close].trim().to_owned());
            name.replace_range(open..=close, " ");
        }
        name = name.replace(['(', ')', '[', ']'], " ");
        while let Some(at) = name.rfind(" - ") {
            let tail = &name[at + 3..];
            let tail_words = words(tail);
            if !(says_version(&tail_words, tail) || has(&tail_words, same_at) || is_tail(tail)) {
                break;
            }
            tails.push(tail.trim().to_owned());
            name.truncate(at);
        }

        let mut guests: Vec<String> = Vec::new();
        let guest = name.match_indices(' ').find_map(|(space, _)| {
            let after = &name[space + 1..];
            let word = after.split(' ').next().unwrap_or_default();
            GUESTS
                .contains(&word)
                .then(|| (space, after[word.len()..].to_owned()))
        });
        if let Some((space, names)) = guest {
            guests.push(names);
            name.truncate(space);
        }
        for tail in tails {
            let (first, rest) = tail.split_once(' ').unwrap_or((&tail, ""));
            let mut tail_words = words(&tail);
            if (GUESTS.contains(&first) || WITH.contains(&first))
                && !tail_words.iter().any(|w| NOT_GUESTS.contains(&w.as_str()))
            {
                guests.push(rest.to_owned());
            } else {
                out.take_tail(&mut tail_words);
            }
        }
        out.version_words.sort_unstable();
        out.guests = names(&guests.join(" , "));
        out.words = numbered(words(&name));
        out
    }

    fn take_tail(&mut self, tail: &mut Vec<String>) {
        let text = tail.join(" ");
        let from = tail.first().is_some_and(|w| w == "from");
        let found: Vec<&(Version, Signs)> = VERSIONS
            .iter()
            .filter(|(version, signs)| {
                has(tail, |w, i| version_at(*version, signs, w, i))
                    || signs.inside.iter().any(|s| text.contains(s))
            })
            .collect();
        for (version, signs) in &found {
            strike(tail, |w, i| version_at(*version, signs, w, i));
            for sign in signs.inside {
                if tail.iter().any(|w| w.contains(sign)) {
                    *tail = words(&tail.join(" ").replace(sign, " "));
                }
            }
        }
        strike(tail, same_at);
        if from && is_screen(tail) {
            tail.clear();
        }
        // In another script the small words aren't these.
        if script(&text) != Some(Script::Other) {
            tail.retain(|w| !EMPTY.contains(&w.as_str()));
        }
        let rest = numbered(std::mem::take(tail));
        if !found.is_empty() {
            self.versions
                .extend(found.iter().map(|(version, _)| *version));
            self.version_words.extend(rest);
        } else if !rest.is_empty() {
            self.others.insert(rest);
        }
    }
}

/// The first bracket that holds no other, by the places of its two signs.
fn inner_bracket(text: &str) -> Option<(usize, usize)> {
    let mut open = None;
    for (at, c) in text.char_indices() {
        match c {
            '(' | '[' => open = Some(at),
            ')' | ']' => {
                if let Some(open) = open {
                    return Some((open, at));
                }
            }
            _ => {}
        }
    }
    None
}

/// The composers whom files and catalogues name in short, by the name in full.
const COMPOSERS: [(&str, &str); 17] = [
    ("beethoven", "ludwigvanbeethoven"),
    ("mozart", "wolfgangamadeusmozart"),
    ("wamozart", "wolfgangamadeusmozart"),
    ("chopin", "fredericchopin"),
    ("debussy", "claudedebussy"),
    ("vivaldi", "antoniovivaldi"),
    ("tchaikovsky", "pyotrilyichtchaikovsky"),
    ("satie", "eriksatie"),
    ("ravel", "mauriceravel"),
    ("liszt", "franzliszt"),
    ("schubert", "franzschubert"),
    ("brahms", "johannesbrahms"),
    ("handel", "georgefriderichandel"),
    ("verdi", "giuseppeverdi"),
    ("jsbach", "johannsebastianbach"),
    ("rachmaninoff", "sergeirachmaninoff"),
    ("grieg", "edvardgrieg"),
];

pub(super) fn is_composer(name: &str) -> bool {
    COMPOSERS.iter().any(|(_, full)| *full == name)
}

/// The names of an artist line, each in one word: "The Weeknd & Daft Punk" is `weeknd` and
/// `daftpunk`.
pub(super) fn names(line: &str) -> Vec<String> {
    let line = line.to_lowercase().replace([',', ';'], " , ");
    let words: Vec<&str> = line.split_whitespace().collect();
    let joins = |w: &str| matches!(w, "," | "&" | "and");
    let mut names = Vec::new();
    let mut name: Vec<&str> = Vec::new();
    let mut done = |name: &mut Vec<&str>| {
        let one = plain(&name.join(" "), false).replace('-', " ");
        let one = one.strip_prefix("the ").unwrap_or(&one).replace(' ', "");
        name.clear();
        if !one.is_empty() {
            let full = COMPOSERS.iter().find(|(short, _)| *short == one);
            names.push(full.map_or(one, |(_, full)| (*full).to_owned()));
        }
    };
    for (i, &word) in words.iter().enumerate() {
        let inside = i > 0 && i + 1 < words.len();
        let between = match word {
            "," | "&" => true,
            "and" | "vs" | "vs." | "feat" | "feat." | "ft" | "ft." | "featuring" => inside,
            // The X of "Lil Nas X, B" is part of the name.
            "x" => inside && !joins(words[i - 1]) && !joins(words[i + 1]),
            _ => false,
        };
        if between {
            done(&mut name);
        } else {
            name.push(word);
        }
    }
    done(&mut name);
    names
}

/// The versions that an album's name can say for its songs, by any word that is one: a
/// needless question is better than a wrong song. `plain_album` is what `plain` made.
pub(super) fn album_versions(plain_album: &str) -> BTreeSet<Version> {
    let text = plain_album.replace(['(', ')', '[', ']'], " ");
    let mut words = words(&text);
    strike(&mut words, same_at);
    let said = VERSIONS.iter().chain(&ALBUMS).filter(|(version, signs)| {
        has(&words, |w, i| version_at(*version, signs, w, i))
            || signs.inside.iter().any(|sign| text.contains(sign))
    });
    said.map(|(version, _)| *version).collect()
}

/// How much of two texts is the same, 0 to 1: twice the letters of the longest stretches they
/// share, in order, against all letters (Ratcliff and Obershelp).
pub(super) fn likeness(a: &str, b: &str) -> f64 {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let all = a.len() + b.len();
    if a == b {
        return 1.0;
    }
    // No name of a song is as long, and it would take seconds.
    if all > 500 {
        return 0.0;
    }
    let mut shared = 0;
    let mut open = vec![(0..a.len(), 0..b.len())];
    // How long the stretch is that ends in front of each place in `b`.
    let mut run = vec![0usize; b.len() + 1];
    while let Some((left, right)) = open.pop() {
        let (mut length, mut at) = (0, (0, 0));
        run[right.start..=right.end].fill(0);
        for i in left.clone() {
            for j in right.clone().rev() {
                run[j + 1] = if a[i] == b[j] { run[j] + 1 } else { 0 };
                let n = run[j + 1];
                // The earliest of the longest ones, in `a` and then in `b`.
                if n > length || (n == length && n > 0 && (i + 1 - n, j + 1 - n) < at) {
                    (length, at) = (n, (i + 1 - n, j + 1 - n));
                }
            }
        }
        if length > 0 {
            shared += length;
            open.push((left.start..at.0, right.start..at.1));
            open.push((at.0 + length..left.end, at.1 + length..right.end));
        }
    }
    2.0 * shared as f64 / all as f64
}

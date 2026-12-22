//! Text as the UI shows it.

use std::borrow::Cow;
use std::iter::FusedIterator;

/// The letters Unicode left out of the Mathematical Alphanumeric Symbols block because
/// Letterlike Symbols already had them (italic h; script, fraktur and double-struck capitals;
/// script e, g and o).
const HOLES: [(char, char); 24] = [
    ('ℎ', 'h'),
    ('ℬ', 'B'),
    ('ℰ', 'E'),
    ('ℱ', 'F'),
    ('ℋ', 'H'),
    ('ℐ', 'I'),
    ('ℒ', 'L'),
    ('ℳ', 'M'),
    ('ℛ', 'R'),
    ('ℯ', 'e'),
    ('ℊ', 'g'),
    ('ℴ', 'o'),
    ('ℭ', 'C'),
    ('ℌ', 'H'),
    ('ℑ', 'I'),
    ('ℜ', 'R'),
    ('ℨ', 'Z'),
    ('ℂ', 'C'),
    ('ℍ', 'H'),
    ('ℕ', 'N'),
    ('ℙ', 'P'),
    ('ℚ', 'Q'),
    ('ℝ', 'R'),
    ('ℤ', 'Z'),
];

const HOLE_START: u32 = 0x2102;
const HOLE_END: u32 = 0x2134;

const HOLE_LUT: [u8; (HOLE_END - HOLE_START + 1) as usize] = {
    let mut lut = [0u8; (HOLE_END - HOLE_START + 1) as usize];
    let mut i = 0;
    while i < HOLES.len() {
        let (h, p) = HOLES[i];
        lut[(h as u32 - HOLE_START) as usize] = p as u8;
        i += 1;
    }
    lut
};

/// `s` with Unicode's styled maths letters and digits (U+1D400-1D7FF: bold, italic, script,
/// fraktur, double-struck, sans-serif, monospace) and their Letterlike holes as plain A-Z,
/// a-z and 0-9: "𝙡𝙪𝙪" shows as "luu". The UI's font has none of them, so Windows draws them
/// in Cambria Math's serif. For display only: scrobbles, searches and anything sent back keep
/// the title as written. The block's Greek is left as it is.
pub fn plain(s: &str) -> Cow<'_, str> {
    if s.is_ascii() {
        return Cow::Borrowed(s);
    }
    let mut chars = s.char_indices();
    let Some((first_idx, first_folded)) = chars.find_map(|(i, c)| fold(c).map(|p| (i, p))) else {
        return Cow::Borrowed(s);
    };
    let mut out = String::with_capacity(s.len());
    out.push_str(&s[..first_idx]);
    out.push(first_folded);
    for (_, c) in chars {
        out.push(fold(c).unwrap_or(c));
    }
    Cow::Owned(out)
}

/// One character as `plain` shows it: a styled maths letter or digit as the plain one.
pub fn plain_char(c: char) -> char {
    fold(c).unwrap_or(c)
}

/// `s` as a filter compares it: as it shows (`plain_char`), in lowercase.
pub fn folded(s: &str) -> impl Iterator<Item = char> + '_ {
    Folded {
        chars: s.chars(),
        pending: None,
    }
}

struct Folded<'a> {
    chars: std::str::Chars<'a>,
    pending: Option<std::char::ToLowercase>,
}

impl Folded<'_> {
    fn next_unicode(&mut self, c: char) -> Option<char> {
        if let Some(p) = fold(c) {
            return Some(p.to_ascii_lowercase());
        }
        let mut lower = c.to_lowercase();
        let first = lower.next();
        if lower.len() != 0 {
            self.pending = Some(lower);
        }
        first
    }
}

impl Iterator for Folded<'_> {
    type Item = char;

    #[inline]
    fn next(&mut self) -> Option<char> {
        if let Some(pending) = &mut self.pending {
            if let Some(c) = pending.next() {
                return Some(c);
            }
            self.pending = None;
        }
        let c = self.chars.next()?;
        if c.is_ascii() {
            return Some(c.to_ascii_lowercase());
        }
        self.next_unicode(c)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let pending = self.pending.as_ref().map_or(0, ExactSizeIterator::len);
        let (lo, _) = self.chars.size_hint();
        (pending.saturating_add(lo), None)
    }
}

impl FusedIterator for Folded<'_> {}

/// Whether `title` holds `query` (`folded`, as `folded(query).collect()` gives it).
pub fn holds(title: &str, query: &[char]) -> bool {
    query.is_empty() || found(title, query).is_some()
}

/// Where `title` first holds `query` (as `holds`), in bytes, from the char where it starts
/// to the end of the char where it ends (a char folding to two can end it halfway); `None`
/// for an empty `query`. Find's match lit in a row.
pub fn found(title: &str, query: &[char]) -> Option<std::ops::Range<usize>> {
    let (&first, rest) = query.split_first()?;
    if title.is_ascii() {
        return found_ascii(title.as_bytes(), first, rest);
    }
    found_unicode(title, first, rest)
}

fn found_ascii(bytes: &[u8], first: char, rest: &[char]) -> Option<std::ops::Range<usize>> {
    if rest.len() >= bytes.len() || !first.is_ascii() || first.is_ascii_uppercase() {
        return None;
    }
    let first_b = first as u8;
    let limit = bytes.len() - rest.len();
    let mut pos = 0;
    if first_b.is_ascii_lowercase() {
        while let Some(offset) = bytes[pos..limit]
            .iter()
            .position(|&b| (b | 0x20) == first_b)
        {
            let at = pos + offset;
            if matches_ascii_rest(&bytes[at + 1..], rest) {
                return Some(at..at + 1 + rest.len());
            }
            pos = at + 1;
        }
    } else {
        while let Some(offset) = bytes[pos..limit].iter().position(|&b| b == first_b) {
            let at = pos + offset;
            if matches_ascii_rest(&bytes[at + 1..], rest) {
                return Some(at..at + 1 + rest.len());
            }
            pos = at + 1;
        }
    }
    None
}

#[inline]
fn matches_ascii_rest(tail: &[u8], rest: &[char]) -> bool {
    tail.iter()
        .zip(rest)
        .all(|(&b, &q)| char::from(b.to_ascii_lowercase()) == q)
}

fn found_unicode(title: &str, first: char, rest: &[char]) -> Option<std::ops::Range<usize>> {
    let mut chars = title.char_indices();
    while let Some((at, c)) = chars.next() {
        let tail = chars.as_str();
        let next = title.len() - tail.len();
        if c.is_ascii() {
            if c.to_ascii_lowercase() != first {
                continue;
            }
            if rest.is_empty() {
                return Some(at..next);
            }
            if let Some(len) = match_rest(tail, rest) {
                return Some(at..next + len);
            }
        } else if let Some(p) = fold(c) {
            if p.to_ascii_lowercase() != first {
                continue;
            }
            if rest.is_empty() {
                return Some(at..next);
            }
            if let Some(len) = match_rest(tail, rest) {
                return Some(at..next + len);
            }
        } else {
            let mut lower = c.to_lowercase();
            if lower.next() != Some(first) {
                continue;
            }
            if let Some(len) = match_after_lower(tail, lower, rest) {
                return Some(at..next + len);
            }
        }
    }
    None
}

fn match_after_lower(
    tail: &str,
    lower: std::char::ToLowercase,
    mut want: &[char],
) -> Option<usize> {
    for f in lower {
        match want.split_first() {
            Some((&w, next_want)) if w == f => want = next_want,
            Some(_) => return None,
            None => break,
        }
    }
    if want.is_empty() {
        return Some(0);
    }
    match_rest(tail, want)
}

fn match_rest(tail: &str, mut want: &[char]) -> Option<usize> {
    let mut chars = tail.chars();
    while let Some(c) = chars.next() {
        if c.is_ascii() {
            let (&w, next_want) = want.split_first()?;
            if c.to_ascii_lowercase() != w {
                return None;
            }
            want = next_want;
        } else if let Some(p) = fold(c) {
            let (&w, next_want) = want.split_first()?;
            if p.to_ascii_lowercase() != w {
                return None;
            }
            want = next_want;
        } else {
            for f in c.to_lowercase() {
                match want.split_first() {
                    Some((&w, next_want)) if w == f => want = next_want,
                    Some(_) => return None,
                    None => break,
                }
            }
        }
        if want.is_empty() {
            return Some(tail.len() - chars.as_str().len());
        }
    }
    None
}

#[inline]
fn fold(c: char) -> Option<char> {
    let u = u32::from(c);
    if u < HOLE_START {
        return None;
    }
    match u {
        // 13 alphabets of A-Z then a-z, bold to monospace.
        0x1D400..=0x1D6A3 => {
            let i = ((u - 0x1D400) % 52) as u8;
            Some(char::from(if i < 26 { b'A' + i } else { b'a' + (i - 26) }))
        }
        0x1D6A4 => Some('i'),
        0x1D6A5 => Some('j'),
        // Five sets of 0-9: bold, double-struck, sans-serif, sans-serif bold, monospace.
        0x1D7CE..=0x1D7FF => Some(char::from(b'0' + ((u - 0x1D7CE) % 10) as u8)),
        HOLE_START..=HOLE_END => {
            let p = HOLE_LUT[(u - HOLE_START) as usize];
            (p != 0).then_some(char::from(p))
        }
        _ => None,
    }
}

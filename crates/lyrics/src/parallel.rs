//! Some files contain two editions on one clock. Decide this in file order,
//! before sorting can put the second edition's blanks between sung lines.
//! Only a whole sheet can establish a pattern. Never remove an isolated pair.

use std::sync::Arc;
use std::time::Duration;

use crate::enrich::{is_hangul, is_kana, is_latin};
use crate::lrc::{Line, MAX_LINES, MAX_UNFOLDED, too_long};

mod japanese;
mod reading;
use reading::kind;

#[cfg(test)]
mod tests;

/// An edition whose breaks agree with the sung lines, gaps included. It belongs
/// to this sheet, even when the same phrase has different readings elsewhere.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Companion {
    /// None for pronunciation. Translations are only used in their own language.
    pub language: Option<&'static str>,
    pub rows: Arc<[Option<String>]>,
}

impl Companion {
    /// A word provider can keep the same sung text with different gaps.
    /// Match the entire sequence, never a few coincident starts or a chorus.
    pub fn for_lines(&self, source: &[Line], target: &[Line]) -> Option<Self> {
        if source.len() != self.rows.len() {
            return None;
        }
        let mut sung = source
            .iter()
            .zip(self.rows.iter())
            .filter(|(l, _)| !l.text.trim().is_empty());
        let mut rows = Vec::with_capacity(target.len());
        for line in target {
            if line.text.trim().is_empty() {
                rows.push(None);
                continue;
            }
            let (original, other) = sung.next()?;
            if !original
                .text
                .split_whitespace()
                .eq(line.text.split_whitespace())
            {
                return None;
            }
            rows.push(other.clone());
        }
        sung.next().is_none().then(|| Self {
            language: self.language,
            rows: rows.into(),
        })
    }
}

const MIN_PAIRS: usize = 4;
const CLOSE: Duration = Duration::from_millis(250);
type Row<'a> = (Duration, &'a str);
type Pair = (usize, Option<usize>);

/// A line with a little English in it still belongs to the original. A Latin
/// spelling with one stray lookalike letter needn't break a complete second clock.
#[derive(Clone, Copy, PartialEq)]
enum Script {
    Gap,
    Symbols,
    Latin,
    Other,
}

fn script(text: &str) -> Script {
    if text.trim().is_empty() {
        return Script::Gap;
    }
    let mut latin = 0;
    let mut other = 0;
    for c in text.chars().filter(|c| c.is_alphabetic()) {
        if is_latin(c) {
            latin += 1;
        } else {
            other += 1;
        }
    }
    let stray =
        other == 1 && latin >= 8 && text.chars().any(|c| ('\u{0400}'..='\u{04ff}').contains(&c));
    if other == 0 && latin == 0 {
        Script::Symbols
    } else if other == 0 || stray {
        Script::Latin
    } else {
        Script::Other
    }
}

/// Match two passes in file order. A missing stamp or blank spelling makes the
/// reading unsafe to display. An extra word in the second pass rules out a split.
fn repeated(rows: &[Row], at: usize) -> Option<(Vec<Pair>, bool)> {
    let (a, b) = rows.split_at(at);
    if b.len() > at
        || b.len() * 5 < at * 4
        || !a.windows(2).all(|p| p[0].0 < p[1].0)
        || !b.windows(2).all(|p| p[0].0 < p[1].0)
    {
        return None;
    }
    let mut pairs = Vec::with_capacity(at);
    let mut j = 0;
    let mut complete = true;
    for (i, &(start, text)) in a.iter().enumerate() {
        let Some(&(time, other)) = b.get(j).filter(|r| r.0.abs_diff(start) <= CLOSE) else {
            pairs.push((i, None));
            complete = false;
            continue;
        };
        let distance = start.abs_diff(time);
        if (i > 0 && a[i - 1].0.abs_diff(time) <= distance)
            || a.get(i + 1).is_some_and(|r| r.0.abs_diff(time) <= distance)
        {
            return None;
        }
        let pair = match (script(text), script(other)) {
            (Script::Other, Script::Latin) => Some(at + j),
            (Script::Latin, Script::Latin) | (Script::Gap, Script::Gap)
                if text.eq_ignore_ascii_case(other) =>
            {
                None
            }
            (_, Script::Gap) => {
                complete = false;
                None
            }
            _ => return None,
        };
        pairs.push((i, pair));
        j += 1;
    }
    // Every line in the second pass must be accounted for.
    (j == b.len()).then_some((pairs, complete))
}

/// A copy with different breaks may be identifiable even though its spelling
/// cannot be used line by line. Require the exact same clock, including rests
/// and unchanged interludes, plus a consistent second text throughout.
fn copied_clock(rows: &[Row], at: usize) -> bool {
    let (a, b) = rows.split_at(at);
    if a.len() != b.len() {
        return false;
    }
    let (mut rests, mut unchanged, mut readings) = (0, 0, 0);
    let mut seen = std::collections::HashMap::new();
    let mut originals = std::collections::HashMap::new();
    for (&(time, original), &(stamp, other)) in a.iter().zip(b) {
        if time != stamp {
            return false;
        }
        if other.trim().is_empty() {
            rests += usize::from(original.trim().is_empty());
        } else if original.eq_ignore_ascii_case(other) {
            unchanged += 1;
        } else {
            let lower = other.to_lowercase().replace('а', "a");
            let letters = original.chars().filter(|c| c.is_alphabetic()).count();
            let vowels = lower
                .matches(['a', 'e', 'i', 'o', 'u', 'ā', 'ē', 'ī', 'ō', 'ū'])
                .count();
            if !original.chars().any(is_kana)
                || vowels < 4
                || vowels * 2 < letters
                || vowels > 4 * letters
                || reading::translation(&lower).is_some()
                || !japanese::plausible(original, &lower)
                || reading::chant(&lower)
                || seen
                    .insert(original, lower.clone())
                    .is_some_and(|s| s != lower)
                || originals
                    .insert(other, original)
                    .is_some_and(|s| s != original)
            {
                return false;
            }
            readings += 1;
        }
    }
    rests > 0 && unchanged > 0 && rests + unchanged >= MIN_PAIRS && readings >= MIN_PAIRS
}

/// Pairs at the same or very nearly the same time, with room between
/// different lines. A stanza in English needn't have a pronunciation.
fn adjacent(rows: &[Row]) -> Option<Vec<Pair>> {
    let mut pairs = Vec::new();
    let mut i = 0;
    let mut previous = None;
    while i < rows.len() {
        let (start, text) = rows[i];
        let kind = script(text);
        let next = rows.get(i + 1);
        let paired = next.is_some_and(|r| r.0.abs_diff(start) <= CLOSE);
        if paired && let Some(&(time, other)) = next {
            let from = start.min(time);
            let until = start.max(time);
            // Reject triplets and dense runs where either neighbour could fit.
            if previous.is_some_and(|p| from.saturating_sub(p) <= CLOSE)
                || rows
                    .get(i + 2)
                    .is_some_and(|r| r.0.saturating_sub(until) <= CLOSE)
            {
                return None;
            }
            match (kind, script(other)) {
                (Script::Other, Script::Latin) => pairs.push((i, Some(i + 1))),
                (Script::Latin, Script::Other) => pairs.push((i + 1, Some(i))),
                _ => return None,
            }
            previous = Some(until);
            i += 2;
        } else {
            if kind == Script::Other || previous.is_some_and(|p| start < p) {
                return None;
            }
            pairs.push((i, None));
            previous = Some(start);
            i += 1;
        }
    }
    let n = pairs.iter().filter(|p| p.1.is_some()).count();
    let sung = pairs
        .iter()
        .filter(|p| script(rows[p.0].1) != Script::Gap)
        .count();
    (n >= MIN_PAIRS && n * 3 >= sung * 2).then_some(pairs)
}

/// Strip a parallel edition from timed rows while keeping any word timings
/// attached to the original. The returned rows are in that same order.
pub fn separate<T>(lines: &mut Vec<T>, read: impl Fn(&T) -> (Duration, &str)) -> Option<Companion> {
    if !(MIN_PAIRS * 2..=MAX_LINES).contains(&lines.len()) {
        return None;
    }
    let rows: Vec<_> = lines.iter().map(read).collect();
    let reset = rows
        .windows(2)
        .position(|r| r[0].0.saturating_sub(r[1].0) > CLOSE);
    let (pairs, complete) = if let Some(reset) = reset {
        repeated(&rows, reset + 1)?
    } else {
        (adjacent(&rows)?, true)
    };
    // A close start alone doesn't distinguish a reading from a reply. Never
    // change the source until the whole edition has been accounted for.
    let companion = companion(&rows, &pairs);
    if companion.is_none() && (complete || !copied_clock(&rows, pairs.len())) {
        return None;
    }
    if companion.as_ref().is_some_and(|c| c.language.is_some())
        && pairs
            .iter()
            .any(|&(i, j)| j.is_some_and(|j| j < i || rows[i].0 != rows[j].0))
    {
        return None;
    }
    let mut keep = pairs.into_iter().map(|p| p.0).peekable();
    let mut index = 0;
    lines.retain(|_| {
        let kept = keep.next_if_eq(&index).is_some();
        index += 1;
        kept
    });
    if complete { companion } else { None }
}

fn companion(rows: &[Row], pairs: &[Pair]) -> Option<Companion> {
    let samples = pairs
        .iter()
        .filter_map(|&(i, j)| Some((rows[i].1, rows[j?].1)));
    let language = kind(samples)?;
    let rows = pairs
        .iter()
        .map(|&(_, j)| j.map(|j| rows[j].1.to_string()))
        .collect();
    Some(Companion { language, rows })
}

/// A separate unstamped spelling immediately below each timed line. These
/// never become sung lines, even in a file with only partial annotations.
pub(crate) fn annotated(timed: &[(i64, &str)], below: &[(usize, &str)]) -> Option<Companion> {
    if below.len() < MIN_PAIRS
        || !timed.is_sorted_by_key(|r| r.0)
        || below.iter().map(|r| r.1.len()).sum::<usize>() > MAX_UNFOLDED
    {
        return None;
    }
    let mut annotations = below.iter().copied().peekable();
    let mut rows = Vec::with_capacity(timed.len());
    for (i, &(_, original)) in timed.iter().enumerate() {
        let line = annotations.next_if(|r| r.0 == i).map(|r| r.1);
        match (script(original), line) {
            (Script::Other, Some(s)) if !too_long(s) && script(s) == Script::Latin => {
                rows.push(Some(s.to_owned()));
            }
            (Script::Other, _) | (_, Some(_)) => return None,
            _ => rows.push(None),
        }
    }
    let language = kind(below.iter().map(|&(i, other)| (timed[i].1, other)))?;
    Some(Companion {
        language,
        rows: rows.into(),
    })
}

/// Without a common clock, alternating scripts alone could just be a duet.
/// Only take whole, repeated pairs whose pronunciation can be corroborated.
pub fn plain(text: &str) -> Option<(String, Companion)> {
    if text.len() > MAX_UNFOLDED {
        return None;
    }
    let rows: Vec<_> = text
        .lines()
        .take(MAX_LINES + 1)
        .map(|s| (Duration::ZERO, s))
        .collect();
    if !(MIN_PAIRS * 2..=MAX_LINES).contains(&rows.len()) || rows.iter().any(|r| too_long(r.1)) {
        return None;
    }
    let mut pairs = Vec::new();
    let mut distinct = std::collections::HashSet::new();
    let mut readings = std::collections::HashSet::new();
    let mut i = 0;
    while i < rows.len() {
        if rows[i].1.trim().is_empty() {
            pairs.push((i, None));
            i += 1;
        } else {
            let other = rows.get(i + 1)?.1.trim().to_lowercase();
            if script(rows[i].1) != Script::Other || script(&other) != Script::Latin {
                return None;
            }
            pairs.push((i, Some(i + 1)));
            distinct.insert(rows[i].1.trim());
            readings.insert(other);
            i += 2;
        }
    }
    // The same reply to several different calls can sound like a spelling.
    if distinct.len() < MIN_PAIRS || readings.len() < MIN_PAIRS {
        return None;
    }
    let edition = companion(&rows, &pairs)?;
    if edition.language.is_some() {
        return None;
    }
    let words: Vec<_> = pairs.iter().map(|p| rows[p.0].1).collect();
    Some((words.join("\n"), edition))
}

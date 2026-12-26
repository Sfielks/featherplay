//! Some files contain two editions on one clock. Decide this in file order,
//! before sorting can put the second edition's blanks between sung lines.
//! Only a whole sheet can establish a pattern. Never remove an isolated pair.

use std::sync::Arc;
use std::time::Duration;

use crate::enrich::{is_hangul, is_kana, is_latin};
use crate::lrc::{Line, MAX_LINES, MAX_UNFOLDED, too_long};

mod reading;
use reading::{kind, sounds_like};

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

/// A second pass starts near the beginning, ends near the end and follows
/// the first clock throughout. Some transcribers split or join a few lines.
fn two_passes(rows: &[Row], at: usize) -> bool {
    let (a, b) = rows.split_at(at);
    if a.len().min(b.len()) < MIN_PAIRS || a.len().min(b.len()) * 5 < a.len().max(b.len()) * 4 {
        return false;
    }
    let follows = |a: &[Row], b: &[Row]| {
        let mut j = 0;
        let mut matches = 0;
        for &(time, _) in a {
            while j + 1 < b.len() && b[j + 1].0.abs_diff(time) <= b[j].0.abs_diff(time) {
                j += 1;
            }
            matches += usize::from(b[j].0.abs_diff(time) <= Duration::from_millis(750));
        }
        matches * 5 >= a.len() * 4
    };
    let count = |pass: &[Row], kind| pass.iter().filter(|r| script(r.1) == kind).count();
    let native = count(a, Script::Other);
    let latin = count(b, Script::Latin);
    a.is_sorted_by_key(|r| r.0)
        && b.is_sorted_by_key(|r| r.0)
        && a[0].0.abs_diff(b[0].0) <= Duration::from_secs(2)
        && a[a.len() - 1].0.abs_diff(b[b.len() - 1].0) <= Duration::from_secs(2)
        && a.windows(2).filter(|r| r[0].0 != r[1].0).count() >= MIN_PAIRS - 1
        && native >= MIN_PAIRS
        && latin >= MIN_PAIRS
        && native >= 4 * count(a, Script::Latin)
        && count(b, Script::Other) == 0
        && follows(a, b)
        && follows(b, a)
}

/// Pairs at the same or very nearly the same time, with room between
/// different lines. A stanza in English needn't have a pronunciation.
fn adjacent(rows: &[Row]) -> Option<Vec<(usize, Option<usize>)>> {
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
                _ if text == other && time == start => pairs.push((i, None)),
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

/// Every gap and every individual stamp must agree to reuse the second text.
/// One differing break can shift all the words that follow it.
fn aligned(rows: &[Row], at: usize) -> Option<Vec<(usize, Option<usize>)>> {
    let (a, b) = rows.split_at(at);
    if a.len() != b.len() {
        return None;
    }
    let mut pairs = Vec::with_capacity(at);
    for (i, (&(start, text), &(time, other))) in a.iter().zip(b).enumerate() {
        let distance = start.abs_diff(time);
        if distance > CLOSE
            || (i > 0 && a[i - 1].0.abs_diff(time) <= distance)
            || a.get(i + 1).is_some_and(|r| r.0.abs_diff(time) <= distance)
        {
            return None;
        }
        match (script(text), script(other)) {
            (Script::Other, Script::Latin) => pairs.push((i, Some(at + i))),
            _ if text.eq_ignore_ascii_case(other) => pairs.push((i, None)),
            _ => return None,
        }
    }
    Some(pairs)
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
    let pairs = if let Some(reset) = reset {
        let at = reset + 1;
        if !two_passes(&rows, at) {
            return None;
        }
        let Some(pairs) = aligned(&rows, at) else {
            lines.truncate(at);
            return None;
        };
        pairs
    } else {
        adjacent(&rows)?
    };
    let companion = companion(&rows, &pairs);
    // A Latin line followed by a line in another script could be the sung
    // one. Only flip the order when we recognize a pronunciation. Near
    // neighbours without an identifiable role could just be close together.
    if reset.is_none() {
        let reversed = pairs.iter().any(|&(i, j)| j.is_some_and(|j| j < i));
        if reversed && !matches!(&companion, Some(c) if c.language.is_none()) {
            return None;
        }
        if companion.is_none()
            && pairs
                .iter()
                .any(|&(i, j)| j.is_some_and(|j| rows[i].0 != rows[j].0))
        {
            return None;
        }
    }
    let mut keep = pairs.into_iter().map(|p| p.0).peekable();
    let mut index = 0;
    lines.retain(|_| {
        let kept = keep.next_if_eq(&index).is_some();
        index += 1;
        kept
    });
    companion
}

fn companion(rows: &[Row], pairs: &[(usize, Option<usize>)]) -> Option<Companion> {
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
            if script(rows[i].1) != Script::Other
                || script(&other) != Script::Latin
                || !sounds_like(rows[i].1, &other)
            {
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

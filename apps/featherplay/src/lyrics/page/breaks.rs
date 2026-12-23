//! Where a line breaks: text and widths in, rows out. Rows are as few as fit,
//! then as even as they can be.
use std::ops::Range;

/// A piece of a line that stays in one row.
#[derive(Clone, Debug)]
pub(super) struct Atom {
    /// Its place in the line's text, without the space before it.
    pub bytes: Range<usize>,
    /// In em, like the widths below.
    pub width: f32,
    spaced: bool,
    cjk: bool,
}

/// Longer than this and a timed part is a phrase, which may break.
const WORD: usize = 6;
/// No line that is sung has more rows or pieces than this. The search for even
/// rows would take longer than anyone waits, so they are filled one by one.
const EVEN: (usize, usize) = (16, 200);
/// Nor has a word more signs. As many are measured, for all of it.
const SIGNS: usize = 200;

pub(super) fn is_cjk(c: char) -> bool {
    matches!(c, '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}')
}

fn not_first(c: char) -> bool {
    "、。，．！？」』）〕】・ーぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮ々".contains(c)
}

fn not_last(c: char) -> bool {
    "「『（〔【".contains(c)
}

fn pause(text: &str) -> bool {
    text.trim_end_matches(['"', '”', '’']).ends_with([
        ',', ';', ':', '.', '!', '?', '…', '،', '؛', '؟', '、', '。', '，',
    ])
}

/// Signs drawn on the one before them.
fn joins(c: char) -> bool {
    matches!(c, '\u{300}'..='\u{36f}' | '\u{e31}' | '\u{e34}'..='\u{e3a}' | '\u{e47}'..='\u{e4e}'
        | '\u{200d}' | '\u{fe00}'..='\u{fe0f}' | '\u{3099}' | '\u{309a}' | '\u{1f3fb}'..='\u{1f3ff}')
}

/// Cut a line at its spaces and, in Japanese and Chinese, between signs. A timed
/// part is a word and stays whole.
pub(super) fn atoms(
    text: &str,
    parts: impl Iterator<Item = Range<usize>>,
    width: impl Fn(&str) -> f32,
) -> Vec<Atom> {
    let words: Vec<_> = parts
        .filter(|p| text[p.clone()].chars().count() <= WORD)
        .collect();
    let mut out: Vec<Atom> = Vec::new();
    let mut space = false;
    let mut last = ' ';
    for (at, c) in text.char_indices() {
        if c.is_whitespace() {
            space = true;
            continue;
        }
        let end = at + c.len_utf8();
        // They follow one another, so only the last one before this can hold it.
        let whole = || {
            let before = words.partition_point(|p| p.start < at);
            before > 0 && at < words[before - 1].end
        };
        let here = !space
            && !out.is_empty()
            && ((!is_cjk(c) || !is_cjk(last))
                && !(is_cjk(c) && pause(last.encode_utf8(&mut [0; 4])))
                || not_first(c)
                || not_last(last)
                || whole());
        match out.last_mut().filter(|_| here) {
            Some(atom) => {
                atom.bytes.end = end;
                atom.cjk |= is_cjk(c);
            }
            None => out.push(Atom {
                bytes: at..end,
                width: 0.,
                spaced: space,
                cjk: is_cjk(c),
            }),
        }
        space = false;
        last = c;
    }
    for atom in &mut out {
        let word = &text[atom.bytes.clone()];
        atom.width = match word.char_indices().nth(SIGNS) {
            Some((at, _)) => width(&word[..at]) * word.chars().count() as f32 / SIGNS as f32,
            None => width(word),
        };
    }
    out
}

/// Cut what no row can hold.
fn cut(text: &str, atoms: &[Atom], max: f32) -> Option<Vec<Atom>> {
    if atoms.iter().all(|a| a.width <= max) {
        return None;
    }
    let mut out = Vec::new();
    for atom in atoms {
        let part = &text[atom.bytes.clone()];
        let count = part.chars().count();
        // An even share for every sign is near enough for a word this long.
        let each = atom.width / count.max(1) as f32;
        let take = ((max / each * 0.9) as usize).max(1);
        if atom.width <= max {
            out.push(atom.clone());
            continue;
        }
        let mut from = 0;
        let mut held = 0;
        for (at, c) in part.char_indices().chain([(part.len(), ' ')]) {
            if at == part.len() || held >= take && !joins(c) {
                out.push(Atom {
                    bytes: atom.bytes.start + from..atom.bytes.start + at,
                    width: each * held as f32,
                    spaced: atom.spaced && from == 0,
                    cjk: atom.cjk,
                });
                (from, held) = (at, 0);
            }
            held += 1;
        }
    }
    Some(out)
}

/// The rows of a line, as places in its text. `space` and `max` are in em.
pub(super) fn rows(text: &str, atoms: &[Atom], space: f32, max: f32) -> Vec<Range<usize>> {
    let cut = cut(text, atoms, max);
    let atoms = cut.as_deref().unwrap_or(atoms);
    let n = atoms.len();
    if n == 0 {
        return Vec::new();
    }
    let gap = |i: usize| if i > 0 && atoms[i].spaced { space } else { 0. };
    let mut sum = vec![0.; n + 1];
    for i in 0..n {
        sum[i + 1] = sum[i] + atoms[i].width + gap(i);
    }
    let long = |i: usize, j: usize| sum[j] - sum[i] - gap(i);
    let row = |i: usize, j: usize| atoms[i].bytes.start..atoms[j - 1].bytes.end;
    let mut starts = vec![0];
    for j in 1..=n {
        let from = starts[starts.len() - 1];
        if long(from, j) > max && j - 1 > from {
            starts.push(j - 1);
        }
    }
    let count = starts.len();
    if count == 1 || count > EVEN.0 || n > EVEN.1 {
        let ends = starts[1..].iter().copied().chain([n]);
        return starts.iter().zip(ends).map(|(&i, j)| row(i, j)).collect();
    }
    let mean = (sum[n] / count as f32).min(max);
    // The cheapest way to put the first `j` pieces in `r` rows, and where its last row starts.
    let mut best = vec![vec![(f32::INFINITY, 0); n + 1]; count + 1];
    best[0][0].0 = 0.;
    for r in 1..=count {
        for j in r..=n {
            for i in (r - 1..j).rev() {
                let len = long(i, j);
                if len > max && j - i > 1 {
                    break;
                }
                if best[r - 1][i].0.is_infinite() {
                    continue;
                }
                let end = &atoms[j - 1];
                let word = &text[end.bytes.clone()];
                let odd = if j == n {
                    // One word alone in the last row.
                    if j - i == 1 && !atoms[i].cjk { 0.3 } else { 0. }
                } else if pause(word) {
                    -0.14
                } else if !end.cjk && word.chars().count() <= 3 {
                    0.035
                } else {
                    0.
                };
                let cost = best[r - 1][i].0 + ((len - mean) / max).powi(2) + odd;
                if cost <= best[r][j].0 {
                    best[r][j] = (cost, i);
                }
            }
        }
    }
    let mut out = Vec::with_capacity(count);
    let mut j = n;
    for r in (1..=count).rev() {
        let i = best[r][j].1;
        out.push(row(i, j));
        j = i;
    }
    out.reverse();
    out
}

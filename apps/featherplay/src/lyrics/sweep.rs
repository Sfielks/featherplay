//! A live clip reveals the sung colour without reflowing text. The two
//! windows share song time but lay text out independently.
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use featherplay_core::sync::LockExt;
use featherplay_lyrics::{Part, tap::Timing};
use rune::{Align, El, Live, Span, Tx, WakeKey, col, el, text};

use super::MiniLines;
use crate::{State, state::Wake, ui::Theme};

const SWEEP: WakeKey = WakeKey::new(u64::from_be_bytes(*b"lyr-word"));

#[derive(Default)]
pub(super) struct Sweep {
    rows: Mutex<Rows>,
}

#[derive(Default)]
struct Rows {
    revision: u64,
    masks: Vec<Mask>,
}

struct Edge {
    start: Duration,
    end: Duration,
    left: f32,
    right: f32,
}

struct Piece {
    bytes: Range<usize>,
    start: Duration,
    end: Duration,
    remaining: Option<usize>,
}

impl Piece {
    // As a timed phrase wraps, divide its remaining time among the
    // remaining characters. Never rescan a long phrase for each row.
    fn through(&mut self, value: &str, until: usize) -> Duration {
        if until == self.bytes.end {
            return self.end;
        }
        let count = self
            .remaining
            .get_or_insert_with(|| value[self.bytes.clone()].chars().count());
        let done = value[self.bytes.start..until].chars().count();
        self.start += (self.end - self.start).mul_f64(done as f64 / *count as f64);
        self.bytes.start = until;
        *count -= done;
        self.start
    }
}

struct Mask {
    edges: Vec<Edge>,
    clip: Live<[f32; 4]>,
    visible: Arc<AtomicBool>,
}

impl Mask {
    fn sample(&self, position: Duration) -> Option<Duration> {
        let n = self.edges.partition_point(|edge| edge.end <= position);
        let mut rect = self.clip.get();
        let x = if let Some(edge) = self.edges.get(n)
            && edge.start <= position
        {
            let fraction = (position - edge.start).div_duration_f32(edge.end - edge.start);
            edge.left + (edge.right - edge.left) * fraction
        } else if n > 0 {
            self.edges[n - 1].right
        } else {
            rect[0]
        };
        rect[2] = x - rect[0];
        self.clip.set(rect);
        self.edges
            .get(n)
            .map(|edge| edge.start.saturating_sub(position))
    }
}

impl Sweep {
    pub(super) fn clear(&self) {
        self.rows.lock_or_recover().masks.clear();
    }

    // A wrapped phrase may begin above the viewport. Sleep until its
    // first visible fragment is due, then continue at the display cadence.
    pub(super) fn sample(&self, position: Duration) -> Option<Duration> {
        self.rows
            .lock_or_recover()
            .masks
            .iter()
            .filter(|mask| mask.visible.load(Ordering::Relaxed))
            .filter_map(|mask| mask.sample(position))
            .min()
    }

    pub(super) fn highlight(
        &self,
        line: El,
        t: &Theme,
        parts: &[Part],
        timing: Timing,
        position: Duration,
        wake: Option<Wake>,
    ) -> El {
        let mut rows = self.rows.lock_or_recover();
        rows.masks.clear();
        let Some(spec) = &line.text else { return line };
        let value = spec.content.as_str();
        let style = spec.style;
        let mut from = 0;
        let ranges = parts.iter().filter_map(|part| {
            let start = from + value[from..].find(&part.text)?;
            from = start + part.text.len();
            Some(Piece {
                bytes: start..from,
                start: timing.to_song(part.start),
                end: timing.to_song(part.end),
                remaining: None,
            })
        });
        let Some(wake) = wake else {
            let spans = ranges
                .filter(|part| part.start <= position)
                .map(|p| Span::new(p.bytes.start, p.bytes.end).color(t.accent))
                .collect::<Vec<_>>();
            return line.spans(spans);
        };
        // Keep the original text as the only layout and accessibility source.
        let key = "lyrics-sweep";
        let mut layer = col().key(key).child(line.clone().w_full());
        let Some([width, _]) = rune::memo::layout_size(key) else {
            return layer;
        };
        // A replaced observer needs a fresh visibility report even if the
        // incoming song puts its line at exactly the old coordinates.
        rows.revision = rows.revision.wrapping_add(1);
        let revision = rows.revision;
        let masks = &mut rows.masks;
        let mut ranges = ranges.peekable();
        for row in rune::text::measure_line_metrics(value, style, Some(width)) {
            let bytes = row.range;
            let source = &value[bytes.clone()];
            let origin = if spec.align == Align::Center {
                (width - rune::text::advance(source.trim_end(), style)) * 0.5
            } else {
                0.
            };
            let x = |byte: usize| {
                rune::text::measure_byte_x_with(
                    source,
                    byte - bytes.start,
                    style,
                    Default::default(),
                )
            };
            let first = masks.len();
            let visible = Arc::new(AtomicBool::new(false));
            while let Some(piece) = ranges.peek_mut() {
                if piece.bytes.start >= bytes.end {
                    break;
                }
                let a = piece.bytes.start.max(bytes.start);
                let b = piece.bytes.end.min(bytes.end);
                if a < b {
                    let left = x(a);
                    let right = x(b);
                    let (left, right) = (left.min(right), left.max(right));
                    let edge = Edge {
                        start: piece.start,
                        end: piece.through(value, b),
                        left: origin + left,
                        right: origin + right,
                    };
                    // Simultaneously sung parts need separate masks.
                    if masks.len() > first
                        && let Some(mask) = masks.last_mut()
                        && let Some(prev) = mask.edges.last()
                        && prev.end <= edge.start
                        && prev.right <= edge.left
                    {
                        mask.edges.push(edge);
                    } else {
                        masks.push(Mask {
                            clip: Live::new([edge.left, 0., 0., row.line_height]),
                            edges: vec![edge],
                            visible: visible.clone(),
                        });
                    }
                }
                if piece.bytes.end > bytes.end {
                    break;
                }
                ranges.next();
            }
            if masks.len() == first {
                continue;
            }
            let wake = wake.clone();
            let mut overlay = el()
                .key(format!("lyrics-ink-{revision}-{}", bytes.start))
                .absolute(0., row.block_min)
                .size(width, row.line_height)
                .inert()
                .a11y_hidden()
                .on_visible_any(move |on, tx| {
                    visible.store(on, Ordering::Relaxed);
                    // The clock belongs to the main window, even in Mini.
                    wake();
                    tx.live_only();
                });
            // Share the whole shaped line to preserve kerning and joins.
            let ink = text(source).font(style).color(t.accent).w(width);
            for mask in &masks[first..] {
                mask.sample(position);
                let [left, _, _, h] = mask.clip.get();
                overlay = overlay.child(
                    el().absolute(left, 0.)
                        .size((width - left).max(0.), h)
                        .clip_x()
                        .live_rect(&mask.clip)
                        .child(ink.clone().absolute(origin - left, 0.)),
                );
            }
            layer = layer.child(overlay);
        }
        layer
    }
}

impl MiniLines {
    pub(crate) fn timing_key(&self) -> (i64, u64) {
        (self.timing.offset_ms, self.timing.speed.to_bits())
    }

    pub(super) fn highlight(&self, line: El, t: &Theme, i: usize, moving: bool) -> El {
        let Some(parts) = self
            .sheet
            .as_ref()
            .and_then(|sheet| sheet.words.get(i))
            .filter(|p| !p.is_empty())
        else {
            return line;
        };
        self.sweep.highlight(
            line,
            t,
            parts,
            self.timing,
            self.position,
            moving.then(|| self.wake.clone()),
        )
    }
}

pub(crate) fn poll_sweep(s: &mut State, tx: &mut Tx) {
    let side = crate::queue::side_lyrics(s);
    move_words(s, side, tx);
}

/// `side` says whether the panel beside the page shows them.
pub(super) fn move_words(s: &mut State, side: bool, tx: &mut Tx) {
    let l = &s.lyrics;
    let position = Duration::from_millis(s.position_ms);
    let main = !s.hidden && s.settings.lyrics && !l.picker.in_side() && side;
    let mini = crate::mini::expanded(s);
    let timed = (main || mini)
        && l.active(s.position_ms)
            .and_then(|i| l.sheet.as_ref()?.words.get(i))
            .is_some_and(|parts| !parts.is_empty());
    let next = [(timed && main, &l.sweep), (timed && mini, &l.mini_sweep)]
        .into_iter()
        .filter(|(visible, _)| *visible)
        .filter_map(|(_, sweep)| sweep.sample(position))
        .min();
    if let Some(wait) = next
        && let Some(p) = &s.player
        && p.audible
        && p.playing
        && !p.loading
        && p.current
            .as_ref()
            .and_then(|t| t.duration)
            .is_none_or(|end| position < end)
    {
        let delay = wait.as_secs_f64() / f64::from(p.speed.clamp(0.1, 4.0));
        tx.wake_at_key(SWEEP, tx.clock() + delay);
        s.lyrics.sweeping = true;
    } else if std::mem::take(&mut s.lyrics.sweeping) {
        tx.cancel_wake(SWEEP);
    }
}

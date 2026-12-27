//! The background turns for at most 1.2 seconds around the equal-power
//! crossing. The displayed track and its sleeve still switch at the crossing.

use super::{Overlay, State, Track, field::Field, playing_entry, prepare_field, track_url};
use featherplay_controller::controller::PlayerState;
use rune::{Color, Pixels};
use std::sync::Arc;
use std::time::Duration;

const TURN: f64 = 1.2;
const FIELD_STEP: f64 = 0.045;

/// Its times are on the window's frame clock.
pub(super) struct Turn {
    from: Arc<str>,
    to: Arc<str>,
    start: f64,
    mid: f64,
    end: f64,
    due: f64,
    /// When the sound begins to change, and how long it does.
    sound: [f64; 2],
    prefetch: Overlay,
    frame: Option<Frame>,
}

impl Turn {
    /// The colours need both covers, though a view draws only one of them.
    pub(super) fn uses(&self, url: &Arc<str>) -> bool {
        *url == self.from || *url == self.to
    }
}

pub(super) struct Frame {
    pub field: Field,
    pub dominant: Color,
    pub accent: u32,
}

fn enabled(s: &State) -> bool {
    !s.hidden && !s.wheel.reduced.get() && !s.theme.high_contrast
}

pub(crate) fn begin_turn(s: &mut State, incoming: &Track, mid: f64, fade: Duration) {
    if !enabled(s) {
        return;
    }
    let (Some((from, _)), Some(to)) = (playing_entry(s), track_url(incoming)) else {
        return;
    };
    if from.as_ref() == to || to.len() > 2048 {
        return;
    }
    let from = from.clone();
    let span = TURN.min(fade.as_secs_f64());
    let start = mid - span / 2.;
    let mut prefetch = Overlay::default();
    prefetch.pixels(s, Some(&to), 120);
    s.art.turn = Some(Turn {
        from,
        to: Arc::from(to.as_ref()),
        start,
        mid,
        end: start + span,
        due: start,
        sound: [mid - fade.as_secs_f64() / 2., fade.as_secs_f64()],
        prefetch,
        frame: None,
    });
}

pub(crate) fn next_turn(s: &State) -> Option<f64> {
    Some(s.art.turn.as_ref()?.due)
}

/// The cover of the song that comes, once it is there, with the time its sound
/// takes: from when, and how long.
pub(crate) fn turning(s: &State) -> Option<(Arc<str>, [f64; 2])> {
    let turn = s.art.turn.as_ref()?;
    s.art.entries.get(&turn.to)?.ready.as_ref()?;
    Some((turn.to.clone(), turn.sound))
}

pub(super) fn frame(s: &State) -> Option<&Frame> {
    s.art.turn.as_ref()?.frame.as_ref()
}

// A controller cut arrives before its player snapshot is displayed.
pub(crate) fn end_turn(s: &mut State, incoming: Option<&PlayerState>) {
    if let Some(turn) = s.art.turn.take() {
        release(s, turn, incoming);
    }
}

fn release(s: &mut State, mut turn: Turn, incoming: Option<&PlayerState>) {
    let destination = incoming.map_or_else(|| s.current(), |p| p.current.as_ref());
    // Rune removes the departing queue row before mounting the new bar.
    // Keep the prefetch subscription through that gap, even if a row is
    // still subscribed now. The first new tile inherits it in Artwork::join.
    if !s.hidden
        && let Some((key, ticket)) = &turn.prefetch.pending
        && destination.and_then(track_url).as_deref() == Some(key.as_ref())
        && let Some(job) = s.art.entries.get_mut(key).and_then(|e| e.loading.as_mut())
        && job.ticket == *ticket
    {
        job.handoff = true;
        return;
    }
    turn.prefetch.pixels(s, None, 0);
}

/// One small field serves Now playing, the bar and Home. Skip missed frames,
/// but always sample the crossing and land on the exact cached destination.
pub(crate) fn advance_turn(s: &mut State, now: f64) -> bool {
    let Some(turn) = &s.art.turn else {
        return false;
    };
    if !enabled(s) || now >= turn.end {
        end_turn(s, None);
        return true;
    }
    let ready = |url: &str| s.art.entries.get(url).is_some_and(|e| e.ready.is_some());
    let arrived = turn.frame.is_none() && now >= turn.start && ready(&turn.to) && ready(&turn.from);
    if now < turn.due && !arrived {
        return false;
    }
    let mut turn = s.art.turn.take().unwrap();
    prepare_field(s, &turn.from);
    prepare_field(s, &turn.to);
    let t = ((now - turn.start) / (turn.end - turn.start)) as f32;
    let amount = 0.5 - 0.5 * (std::f32::consts::PI * t).cos();
    turn.frame = blend(s, &turn, amount);
    // If the sleeve is late, wait for the worker's own wake. Don't poll a
    // missing image or start a second transition after the song changes.
    if turn.frame.is_none() && now >= turn.mid {
        release(s, turn, None);
        return true;
    }
    let boundary = if now < turn.mid { turn.mid } else { turn.end };
    turn.due = if turn.frame.is_some() {
        (now + FIELD_STEP).min(boundary)
    } else {
        boundary
    };
    s.art.turn = Some(turn);
    true
}

fn blend(s: &State, turn: &Turn, amount: f32) -> Option<Frame> {
    let cover = |url: &str| s.art.entries.get(url)?.ready.as_ref();
    let a = cover(&turn.from)?;
    let b = cover(&turn.to)?;
    let index = usize::from(!s.theme.dark);
    let first = &a.fields.as_ref()?[index];
    let last = &b.fields.as_ref()?[index];
    let pixels = first.pixels.with_rgba(|w, h, start| {
        last.pixels.with_rgba(|_, _, end| {
            let bytes = start
                .iter()
                .zip(end)
                .map(|(&from, &to)| {
                    (from as f32 + (to as f32 - from as f32) * amount).round() as u8
                })
                .collect();
            Pixels::from_rgba(w, h, bytes)
        })
    })??;
    let accent = a
        .accent
        .map_or(a.dominant, Color::srgb)
        .mix(b.accent.map_or(b.dominant, Color::srgb), amount);
    let [r, g, b8, _] = accent.premul_srgb(1.).map(|v| (v * 255.).round() as u8);
    Some(Frame {
        field: Field {
            mean: first.mean.mix(last.mean, amount),
            grey: first.grey && last.grey,
            pixels,
        },
        dominant: a.dominant.mix(b.dominant, amount),
        accent: u32::from_be_bytes([0, r, g, b8]),
    })
}

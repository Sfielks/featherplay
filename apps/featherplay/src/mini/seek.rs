//! The line of the song and its times. A drag stays in the window, and only
//! where it ends reaches playback.
use rune::{El, LiveText, Tx, el, row, text};

use super::moves::Moves;
use super::{Command, Frame, Target, WIDTH, view::tr};
use crate::ui::font;
use crate::ui::look::Look;
use crate::ui::parts::slide::{Kind, Range, Shown, Slid, slide};
use crate::ui::parts::{Can, Inks, Say, float};

/// Its middle, from the top of the player.
const Y: f32 = 118.;
/// The foot of the tip stands this far over the line.
const TIP: f32 = 10.;

/// Room for the times at both ends of the line.
fn inset(frame: &Frame) -> f32 {
    if frame.end() >= 3_600_000 { 74. } else { 60. }
}

pub(super) fn width(frame: &Frame) -> f32 {
    WIDTH - 2. * inset(frame)
}

pub(super) fn place(at: f32, end: u64) -> u64 {
    ((f64::from(at) * end as f64).round() as u64).min(end)
}

pub(super) fn clock(ms: u64) -> String {
    let sec = ms / 1_000;
    if sec >= 3_600 {
        format!("{}:{:02}:{:02}", sec / 3_600, sec / 60 % 60, sec % 60)
    } else {
        format!("{}:{:02}", sec / 60, sec % 60)
    }
}

fn slid<T: Target>(m: &mut T, slid: Slid, tx: &mut Tx) {
    let command = match slid {
        Slid::Grab => {
            m.moves().grab();
            Some(Command::Meet)
        }
        Slid::Release(at) => {
            let end = m.moves().lands_in();
            (end > 0).then(|| Command::Seek(place(at, end)))
        }
        Slid::Step(steps) => Some(Command::SeekBy(i64::from(steps) * 1000)),
        Slid::End(end) => Some(Command::Seek(if end { crate::State::END } else { 0 })),
        Slid::To(_) | Slid::Cancel => None,
    };
    if let Some(command) = command {
        m.issue(command);
    }
    tx.request_poll();
}

impl Frame {
    /// How long the song is, or 0.
    pub(super) fn end(&self) -> u64 {
        self.track
            .as_ref()
            .and_then(|track| track.duration)
            .and_then(|d| u64::try_from(d.as_millis()).ok())
            .unwrap_or_default()
    }

    /// How long the song is that a seek lands in.
    pub(super) fn landing(&self) -> u64 {
        self.lands.as_ref().map_or(0, |(_, end)| *end)
    }

    /// Everything on that line, in the player's own box.
    pub(super) fn seek<T: Target>(&self, look: &Look, moves: &Moves, now: u64) -> Vec<El> {
        let end = self.end();
        let inks = Inks::plain(look);
        let said = moves.said(self, now);
        let left = inset(self);
        let wide = width(self);
        let time = |value: &str| {
            text(value)
                .font(font(12., 600.).lh(16.).features("'tnum' 1"))
                .color(look.ink2)
        };
        let box_ = |x: f32| row().absolute(x, Y - 8.).size(left - 18., 16.).center_y();
        let elapsed: &LiveText = moves.elapsed.get_or_init(|| LiveText::new(""));
        elapsed.set(said.as_str());
        let total = if end > 0 { clock(end) } else { String::new() };
        let can = match &self.why {
            Some(why) => Can::No(why),
            None if end == 0 => Can::No(tr("Nothing playing")),
            None => Can::Yes,
        };
        // To a screen reader it is as long as the song that a seek lands in,
        // which in a crossfade is the next one.
        let reach = self.landing();
        let there = (self.there + now).saturating_sub(self.position);
        let told = if self.track.is_none() || moves.seek.held() {
            said.clone()
        } else {
            clock(if reach > 0 { there.min(reach) } else { there })
        };
        let line = slide::<T>(
            look,
            inks,
            Kind::Seek,
            Say::new("mini-seek", tr("Seek")).can(can),
            wide,
            Range {
                now: there.min(reach) as f64 / 1000.,
                end: reach as f64 / 1000.,
                step: 1.,
                said: &told,
            },
            &moves.seek,
            Shown {
                still: self.reduced,
                ..Shown::default()
            },
            |m| &mut m.moves().seek,
            slid::<T>,
        );
        let mut all = vec![
            box_(18.)
                .child(time(&said).live_text(elapsed))
                .a11y_hidden(),
            line.absolute(left, Y - Kind::Seek.height() * 0.5),
            box_(WIDTH - left).justify_end().child(time(&total)),
        ];
        if can == Can::Yes
            && let Some(at) = moves.seek.pointer()
        {
            let there = clock(place(at, self.landing()));
            let tip = float::stamp_width(&there, "");
            let x = (left + at * wide - tip * 0.5).clamp(left, left + wide - tip);
            all.push(
                el().absolute(x, Y - TIP - float::STAMP)
                    .inert()
                    .a11y_hidden()
                    .child(float::stamp(look, &there, "").w(tip)),
            );
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_tracks_keep_hours_in_the_clock() {
        assert_eq!(clock(3_599_999), "59:59");
        assert_eq!(clock(3_600_000), "1:00:00");
    }
}

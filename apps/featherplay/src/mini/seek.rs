//! The line of the song and its times. A drag stays in the window, and only
//! where it ends reaches playback.
use rune::{El, LiveText, Tx, el, row, text};

use super::moves::Moves;
use super::{Command, Frame, Target, view::BESIDE, view::tr};
use crate::ui::look::Look;
use crate::ui::parts::slide::{Kind, Range, Shown, Slid, slide};
use crate::ui::parts::{Can, Inks, Say, float};
use crate::ui::times::{length_ms, moment};
use crate::ui::tokens::Type;

/// Its middle, from the top of the player, and the top of its times.
const Y: f32 = 116.;
const TIMES: f32 = 124.;
/// It is as wide as all that stands beside the cover.
pub(super) const WIDE: f32 = BESIDE[1];
/// The foot of the tip stands this far over the line.
const TIP: f32 = 10.;

pub(super) fn place(at: f32, end: u64) -> u64 {
    ((f64::from(at) * end as f64).round() as u64).min(end)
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
        let [left, wide] = BESIDE;
        let time = |value: &str| {
            text(value)
                .font(crate::ui::figures::style(Type::Label.style()))
                .color(look.ink2)
        };
        let half = |x: f32| row().absolute(x, TIMES).size(wide * 0.5, 16.).center_y();
        let elapsed: &LiveText = moves.elapsed.get_or_init(|| LiveText::new(""));
        elapsed.set(said.as_str());
        let total = if end > 0 {
            length_ms(end)
        } else {
            String::new()
        };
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
            moment(if reach > 0 { there.min(reach) } else { there })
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
            half(left)
                .child(time(&said).live_text(elapsed))
                .a11y_hidden(),
            line.absolute(left, Y - Kind::Seek.height() * 0.5),
            half(left + wide * 0.5).justify_end().child(time(&total)),
        ];
        if can == Can::Yes
            && let Some(at) = moves.seek.pointer()
        {
            let there = moment(place(at, self.landing()));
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

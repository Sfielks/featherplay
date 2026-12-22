//! The words on the song's page: what they are now, and where they go.
use std::sync::Arc;

use featherplay_core::model::TrackId;
use featherplay_core::tr;
use featherplay_lyrics::tap::Timing;
use featherplay_store::Renderer;
use rune::{El, Tx, el, row};

use super::lookup::Sheet;
use super::page::{Body, Host, Page, Place, Stage, Words};
use super::panel::{self, Match};
use super::{press_line, reload, view};
use crate::State;
use crate::song::ground::Spread;
use crate::song::measure::Measures;
use crate::ui::motion::Motion;
use crate::ui::parts::{self, Say};
use crate::ui::tokens::Type;

/// What the page last got its words from.
#[derive(Clone)]
struct Made {
    song: Option<TrackId>,
    state: Match,
    sheet: Option<Arc<Sheet>>,
    revision: u64,
    timing: Timing,
    /// Lines from another version, timed by hand.
    tapped: bool,
}

impl PartialEq for Made {
    fn eq(&self, other: &Self) -> bool {
        let sheet = |made: &Self| made.sheet.as_ref().map(Arc::as_ptr);
        sheet(self) == sheet(other)
            && (&self.song, self.state, self.revision, self.tapped)
                == (&other.song, other.state, other.revision, other.tapped)
            && self.timing == other.timing
    }
}

#[derive(Default)]
pub(super) struct Mount {
    page: Page,
    made: Option<Made>,
}

fn body(s: &State) -> Body {
    let l = &s.lyrics;
    let key = l
        .request
        .as_ref()
        .map_or_else(String::new, |r| r.id.0.clone());
    let sheet = match (panel::status(s), &l.sheet) {
        (Match::Failed, _) => return Body::Failed(key),
        (Match::Missing, _) => return Body::Missing(key),
        (Match::Found, Some(sheet)) => sheet,
        _ => return Body::Looking(key),
    };
    let lines = l.lines();
    let words = if lines.is_empty() {
        Words::plain(&key, &sheet.plain)
    } else {
        Words::new(&key, lines, &sheet.words, l.timing)
    };
    let foot = !sheet.credit.is_empty() || sheet.by.is_some() || l.tapped;
    let words = words
        .with_added(&l.extra.romanized, &l.extra.translated)
        .with_foot(foot || !l.timing.is_identity());
    Body::Words(words.into())
}

/// Give the page the words, and move them. Whether the view changed.
pub(crate) fn poll_page(
    s: &mut State,
    tx: &mut Tx,
    at: Option<(&Measures, Motion, Option<Spread>)>,
) -> bool {
    let at = at.filter(|(m, ..)| !m.hidden && s.settings.lyrics);
    let Some((measures, drive, open)) = at else {
        s.lyrics.mount.page.sleep(tx);
        return false;
    };
    let made = Made {
        song: s.current().map(|t| t.id.clone()),
        state: panel::status(s),
        sheet: s.lyrics.sheet.clone(),
        revision: s.lyrics.extra.revision,
        timing: s.lyrics.timing,
        tapped: s.lyrics.tapped || s.lyrics.taps.is_some(),
    };
    if s.lyrics.mount.made.as_ref() != Some(&made) {
        let body = body(s);
        s.lyrics.mount.page.show(body);
        s.lyrics.mount.made = Some(made);
    }
    let Some(inks) = s.song.inks() else {
        return false;
    };
    let player = s.player.as_deref();
    let stage = Stage {
        inks,
        place: measures.words,
        drive,
        open,
        due: s.controls.names.due * 1000.,
        side: s.controls.names.from,
        reduced: s.wheel.reduced.get(),
        raised: s.lyrics.fit || s.lyrics.taps.is_some(),
        effects: s.settings.lyrics_effects
            && s.settings.renderer == Renderer::Gpu
            && !s.theme.high_contrast
            && s.song.graphics(),
        romanized: s.settings.lyrics_romanization,
        translated: s.settings.lyrics_translation,
        seen: true,
        position_ms: s.position_ms as f64,
        playing: player.is_some_and(|p| p.playing),
        running: player.is_some_and(|p| p.audible && p.playing && !p.loading),
        speed: player.map_or(1., |p| f64::from(p.speed.clamp(0.1, 4.))),
    };
    s.lyrics.mount.page.poll(&stage, tx)
}

/// Where the words lie that are on the page.
pub(crate) fn page_place(s: &State) -> Option<Place> {
    s.lyrics.mount.page.place()
}

/// The wheel turned over a list, which may be the page's.
pub(super) fn wheel(s: &mut State, list: &str, tx: &mut Tx) {
    s.lyrics.mount.page.wheel(list, tx);
}

/// Go back to the line that is sung.
pub(super) fn follow(s: &mut State) {
    s.lyrics.mount.page.follow();
}

pub(crate) fn page_view(s: &State) -> El {
    let host = Host {
        page: |s: &mut State| &mut s.lyrics.mount.page,
        seek: |s, line, ms, _| match line.filter(|_| s.lyrics.taps.is_some()) {
            Some(line) => press_line(s, line),
            None => s.seek(ms.max(0.) as u64),
        },
        retry: |s, _| reload(s),
        menu: |s, line| {
            s.lyrics.asked = Some(line);
            s.lyrics.menu = true;
        },
        copy: |_, text| super::menu::to_clipboard(text),
        scroll: |key| crate::wheel::listen(crate::ui::plain_scroll(key), key),
    };
    let more = |note| more(s, note);
    s.lyrics.mount.page.view(&s.look, host, &more)
}

fn more(s: &State, note: bool) -> El {
    let (Some(sheet), Some(inks)) = (&s.lyrics.sheet, s.song.inks()) else {
        return el();
    };
    if !note {
        let row = row().key("lyrics-sources").center_y().gap(4.);
        return view::credits(s, sheet, row, inks.quiet);
    }
    let say = |text: &str| {
        parts::say(text, Type::SecondLine, inks.quiet)
            .key("lyrics-status")
            .help_when_truncated(text)
    };
    if !sheet.failed {
        return row().child(say(tr!("These lyrics aren't synced to the song.")));
    }
    let why = tr!("Synced lyrics are unavailable right now. Showing plain lyrics instead.");
    let again = s.tr("Try again");
    row()
        .key("lyrics-error")
        .center_y()
        .gap(10.)
        .child(say(why).shrink().min_w(0.))
        .child(parts::float::action(&s.look, Say::new("lyrics-retry", &again)).on_press(reload))
}

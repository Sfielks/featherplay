//! The player bar. Everything has a fixed place in each width class and
//! nothing is laid out by its text, so no title and no state moves a button.
//! What a width has no room for is in More.

use featherplay_controller::controller::Action;
use featherplay_core::model::{RepeatMode, Track, VideoType};
use featherplay_core::tr;
use featherplay_ytm::{ArtistSummary, HomeItem};
use rune::{Color, Cx, El, Tx, el, text};

use super::panels::{self, Panel};
use super::words::{self, Whys};
use super::{artists, light, more, next_repeat, sliders, visualizer};
use crate::scene::Place;
use crate::ui::parts::button::{self, On, PLAY, Spot};
use crate::ui::parts::{self, Can, Glyph, Inks, Say, cover, float};
use crate::ui::size::Class;
use crate::ui::tokens::{self, Type};
use crate::ui::{font, motion};
use crate::{State, lyrics};

/// The target of a round button.
const TOOL: (f32, f32) = (36., 40.);
/// The lyrics and Up next at the right end, and the gap before them.
const VIEWS: f32 = 94.;
/// What floats over the bar starts this far above it.
const CLEAR: f32 = 8.;

/// Where everything stands, from the left and the top edge of the bar.
#[derive(Clone, Copy)]
pub(super) struct Places {
    pub class: Class,
    pub width: f32,
    /// The middle of the buttons, of the seek line and of the cover.
    pub axis: f32,
    /// The left end of the seek line, and its length.
    pub line: (f32, f32),
    /// The width of the song's target, which starts at the left edge.
    pub song: f32,
    /// Where the song's own part ends and the transport's begins.
    transport: f32,
}

impl Places {
    pub(super) fn new(width: f32) -> Self {
        let class = Class::of(width);
        let (song, transport, left, sound) = match class {
            Class::Narrow => {
                // The buttons keep to the right edge.
                let transport = width - 213.;
                return Self {
                    class,
                    width,
                    axis: 40.,
                    line: (0., width),
                    song: transport - 4.,
                    transport,
                };
            }
            Class::Medium => (276., 271., 433., 48.),
            Class::Wide => (276., 318., 558., 204.),
            Class::ExtraWide => (344., 422., 662., 232.),
        };
        Self {
            class,
            width,
            axis: 42.,
            line: (left, width - VIEWS - sound - left),
            song,
            transport,
        }
    }

    fn narrow(&self) -> bool {
        self.class == Class::Narrow
    }

    /// Whether the volume and Play on stand in the bar.
    pub(super) fn sound(&self) -> bool {
        self.class >= Class::Wide
    }

    /// A button this far from the right end of the time and sound.
    fn beside_line(&self, right: f32) -> f32 {
        self.width - VIEWS - right - TOOL.0
    }

    fn before_edge(&self, right: f32) -> f32 {
        self.width - right - TOOL.0
    }

    fn more(&self) -> f32 {
        if self.narrow() {
            self.before_edge(8.)
        } else {
            self.beside_line(0.)
        }
    }

    /// The mute button, and the left end and the length of the line beside it.
    fn volume(&self) -> (f32, f32, f32) {
        let wide = if self.class == Class::ExtraWide {
            102.
        } else {
            76.
        };
        let line = self.width - VIEWS - 82. - wide;
        (line - 6. - TOOL.0, line, wide)
    }
}

/// The bar's own rectangle in a window of this size: x, y, width and height.
/// What stands above the bar asks for its top here.
pub(crate) fn outer((width, height): (f32, f32)) -> [f32; 4] {
    let bar = Class::of(width).bar();
    [0., height - bar, width, bar]
}

/// The middle of the cover, which the song grows out of.
pub(crate) fn cover_middle(width: f32) -> (f32, f32) {
    let p = Places::new(width);
    let x = if p.narrow() { 12. } else { 20. };
    (x + p.class.bar_cover() * 0.5, p.axis)
}

pub(crate) fn measured(text: &str, size: f32, weight: f32) -> f32 {
    rune::text::measure(text, &[], font(size, weight), None)
        .0
        .ceil()
}

/// Menus find the edge above a button by this.
pub(super) fn lid_key(button: &str) -> String {
    format!("{button}-lid")
}

/// Marks the bar's top edge over a control, where its tip and its menu begin.
pub(super) fn lid(s: &State, key: &str, base: El, top: f32) -> El {
    let lid = lid_key(key);
    let base = if s.settings.tooltips {
        base
    } else {
        base.help("")
    };
    base.help_anchor(lid.as_str()).child(
        el().key(lid)
            .absolute(0., -top)
            .w_full()
            .h(1.)
            .inert()
            .a11y_hidden(),
    )
}

/// The buttons of one view of the bar.
struct Tools<'a> {
    s: &'a State,
    inks: Inks,
    axis: f32,
}

impl Tools<'_> {
    fn round(
        &self,
        x: f32,
        say: Say<'_>,
        glyph: Glyph,
        on: On,
        act: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> El {
        let top = self.axis - TOOL.1 * 0.5;
        let base = button::round(&self.s.look, self.inks, Spot::Bar, say, glyph, on);
        let base = lid(self.s, say.key, base, top).absolute(x, top);
        if say.can == Can::Yes {
            base.on_press(act)
        } else {
            base
        }
    }
}

fn transport(b: &Tools<'_>, p: &Places, whys: &Whys, still: bool) -> Vec<El> {
    let s = b.s;
    let player = s.player.as_deref().filter(|p| p.current.is_some());
    let [shuffle_x, previous_x, play_x, next_x, repeat_x] = match p.class {
        Class::Narrow => [None, None, Some(0.), Some(51.), None],
        Class::Medium => [None, Some(13.), Some(55.), Some(107.), None],
        _ => [Some(13.), Some(51.), Some(93.), Some(145.), Some(183.)],
    }
    .map(|x| x.map(|x| p.transport + x));
    let mut out = Vec::new();
    if let Some(x) = shuffle_x {
        let on = player.is_some_and(|p| p.shuffle);
        let name = s.tr(if on { "Shuffle on" } else { "Shuffle off" });
        let say = Say::new("shuffle", &name).hint("Ctrl S").can(whys.order());
        let on_as = if on { On::Tone } else { On::Off };
        out.push(b.round(x, say, Glyph::Shuffle, on_as, move |s, _| {
            s.send(Action::SetShuffle(!on));
        }));
    }
    if let Some(x) = previous_x {
        let name = s.tr("Previous");
        let say = Say::new("previous", &name).hint("Ctrl ←").can(whys.skip());
        out.push(b.round(x, say, Glyph::Previous, On::Never, |s, _| {
            s.send(Action::Previous);
        }));
    }
    if let Some(x) = play_x {
        let playing = player.is_some_and(|p| p.playing);
        let name = s.tr(match (playing, crate::rooms::controls_hidden(s)) {
            (true, true) => "Pause for you",
            (true, false) => "Pause",
            _ => "Play",
        });
        let space = s.tr("Space");
        let say = Say::new("play", &name).hint(&space).can(whys.song());
        let top = p.axis - PLAY * 0.5;
        let play = button::play(&s.look, say, PLAY, playing, still);
        let play = lid(s, "play", play, top).absolute(x, top);
        out.push(if player.is_some() {
            play.on_press(|s: &mut State| {
                s.send(Action::Toggle);
            })
        } else {
            play
        });
    }
    if let Some(x) = next_x {
        let name = s.tr("Next");
        let say = Say::new("next", &name).hint("Ctrl →").can(whys.skip());
        out.push(b.round(x, say, Glyph::Next, On::Never, |s, _| {
            s.send(Action::Next);
        }));
    }
    if let Some(x) = repeat_x {
        let mode = player.map_or(RepeatMode::Off, |p| p.repeat);
        let (name, glyph) = match mode {
            RepeatMode::Off => ("Repeat off", Glyph::Repeat),
            RepeatMode::All => ("Repeat all", Glyph::Repeat),
            RepeatMode::One => ("Repeat one", Glyph::RepeatOne),
        };
        let name = s.tr(name);
        let say = Say::new("repeat", &name).hint("Ctrl R").can(whys.order());
        let on = if mode == RepeatMode::Off {
            On::Off
        } else {
            On::Tone
        };
        out.push(b.round(x, say, glyph, on, move |s, _| {
            s.send(Action::SetRepeat(next_repeat(mode)));
        }));
    }
    out
}

/// The volume, Play on and More. In a narrower bar only More is left.
fn sound(b: &Tools<'_>, p: &Places, hidden: &[String], still: bool) -> Vec<El> {
    let s = b.s;
    let mut out = Vec::new();
    let opened = |from: &str| s.controls.panel.is_some_and(|open| open.from == from);
    if p.sound() {
        let (mute_x, x, wide) = p.volume();
        let (name, glyph) = sliders::mute_label(s);
        let say = Say::new("mute", &name);
        out.push(b.round(mute_x, say, glyph, On::Never, |s, _| {
            sliders::mute(s);
        }));
        out.push(sliders::volume(s, b.inks, wide, false, still).absolute(x, p.axis - 16.));
        let remote = s.controls.speakers.as_ref();
        let remote = remote.and_then(|v| panels::active(&v.output));
        let name = s.tr("Play on");
        let on = if remote.is_some() || opened("play-on") {
            On::Tone
        } else {
            On::Never
        };
        let say = Say::new("play-on", &name);
        let play_on = b.round(p.beside_line(38.), say, Glyph::Speaker, on, |s, _| {
            panels::open(s, Panel::PlayOn, "play-on");
        });
        out.push(play_on.expanded(opened("play-on")));
    }
    let name = s.tr("More");
    let on = if opened("more") { On::Tone } else { On::Never };
    let more = b.round(
        p.more(),
        Say::new("more", &name),
        Glyph::More,
        on,
        |s, _| {
            panels::open(s, Panel::More, "more");
        },
    );
    let mut more = more.expanded(opened("more"));
    if !hidden.is_empty() {
        let hidden = hidden.join(", ");
        more = more.description(&hidden).child(
            el().key("more-dot")
                .absolute(TOOL.0 - 12., 10.)
                .size(7., 7.)
                .radius(3.5)
                .fill(b.inks.ink)
                .inert()
                .a11y_hidden(),
        );
        if s.settings.tooltips {
            more = more.help(&name).help_row(hidden);
        }
    }
    out.push(more);
    out
}

/// What the listener thinks of the song, at the end of its part.
fn marks(b: &Tools<'_>, p: &Places, whys: &Whys) -> Vec<El> {
    let s = b.s;
    let mut out = Vec::new();
    let track = s.current();
    if p.sound() {
        let like = more::like(s, track);
        let say = Say::new("like", &like.name).can(whys.song());
        let x = p.song + 6.;
        out.push(b.round(x, say, like.glyph, like.on, |s, _| more::toggle_like(s)));
        if p.class == Class::ExtraWide {
            let no = more::dislike(s, track);
            let say = Say::new("bar-dislike", &no.name).can(whys.song());
            let x = x + TOOL.0;
            out.push(b.round(x, say, no.glyph, no.on, |s, _| more::toggle_dislike(s)));
        }
    }
    out
}

/// The lyrics and Up next, under what they open.
fn views(b: &Tools<'_>, p: &Places, whys: &Whys) -> [El; 2] {
    let s = b.s;
    let (queue_x, words_x) = if p.narrow() { (46., 82.) } else { (10., 46.) };
    let open = s.queue_visible();
    let name = s.tr(if open { "Close Up next" } else { "Up next" });
    let on = if open { On::Tone } else { On::Off };
    let say = Say::new("queue", &name);
    [
        microphone(b, p.before_edge(words_x), whys),
        b.round(p.before_edge(queue_x), say, Glyph::Queue, on, |s, _| {
            s.toggle_queue();
        }),
    ]
}

/// Its tip shows the line that is being sung.
fn microphone(b: &Tools<'_>, x: f32, whys: &Whys) -> El {
    let s = b.s;
    let on = lyrics::showing(s);
    let name = s.tr(if on { "Hide lyrics" } else { "Show lyrics" });
    let off = s.tr("Lyrics are off in Settings");
    let can = if s.settings.lyrics {
        whys.song()
    } else {
        Can::No(&off)
    };
    let say = Say::new("bar-lyrics", &name).hint("Ctrl L").can(can);
    let on = if on { On::Tone } else { On::Off };
    let base = b.round(x, say, Glyph::Microphone, on, |s, _| lyrics::microphone(s));
    if can != Can::Yes {
        return base;
    }
    let sung = lyrics::sung(s).filter(|_| s.settings.tooltips);
    let base = match sung {
        Some(line) => base.help_row(line),
        None => base,
    };
    // Lines are only looked up while something shows them.
    base.on_hover_change(|s: &mut State, over, _| lyrics::peek(s, over))
        .on_focus_change(|s: &mut State, on, tx| lyrics::peek(s, on && tx.focus_visible()))
}

/// A record that looks out behind its sleeve while it plays. Remove this and
/// its one call to be without it.
fn disc(s: &State, track: &Track, side: f32, still: bool) -> Option<El> {
    if track.video_type == VideoType::Episode
        || s.look.edge.is_some()
        || crate::art::sleeve(s).is_none()
    {
        return None;
    }
    let playing = s.player.as_deref().is_some_and(|p| p.playing);
    let round = side * 0.95;
    let inset = (side - round) * 0.5;
    let disc = el()
        .key("bar-disc")
        .absolute(inset, inset)
        .size(round, round)
        .radius(round * 0.5)
        .fill(Color::srgb(0x19191b))
        .border(1., Color::WHITE.alpha(0.24))
        .inert()
        .a11y_hidden()
        .offset(if playing { side * 0.08 } else { 0. }, 0.);
    Some(if still {
        disc
    } else {
        let slide = rune::Curve::tween(0.42, motion::EASE_OUT);
        motion::moves("disc", disc.offset_motion(slide))
    })
}

/// One target from the cover to the end of the title, as tall as the bar.
fn song(b: &Tools<'_>, p: &Places, under: Option<El>, still: bool) -> El {
    let s = b.s;
    let look = &s.look;
    let wide = p.song;
    let height = p.class.bar();
    let side = p.class.bar_cover();
    let (cover_x, text_x, title_y) = if p.narrow() {
        (12., 76., 19.)
    } else {
        (20., 92., 21.)
    };
    let cover_y = p.axis - side * 0.5;
    let room = wide - text_x - 12.;
    let inset = if p.narrow() { 4. } else { 12. };
    let title = if p.class == Class::ExtraWide {
        Type::SettingTitle
    } else {
        Type::RowTitle
    };
    let ground = el()
        .key("bar-ground")
        .absolute(inset, 6.)
        .size(wide - inset - 4., height - 12.)
        .radius(9.)
        .focus_ring_for("bar-current", 2., 0., b.inks.ink)
        .inert()
        .a11y_hidden();
    let place = |base: El| {
        base.absolute(0., 0.)
            .size(wide, height)
            .radius(0.)
            .no_focus_ring()
    };
    let Some(track) = s.current() else {
        let name = s.tr("Nothing playing");
        let base = parts::target(look, Say::new("bar-current", &name), false);
        return place(base.aria_disabled(true))
            .child(ground)
            .child(cover::cover(look, side, None).absolute(cover_x, cover_y))
            .child(
                parts::say(&name, title, b.inks.ink)
                    .absolute(text_x, p.axis - 11.)
                    .w(room),
            );
    };
    let name = track.display_title();
    let by = artists(track);
    let label = tr!("Now playing: {}", name);
    let up = s.page.is_stage();
    let base = parts::target(look, Say::new("bar-current", &label), false);
    let size = title.style().size;
    let cut = measured(&name, size, 600.) > room || measured(&by, 13., 400.) > room;
    let mut base = parts::felt(place(base), 1.)
        .description(&by)
        .expanded(up)
        .on_secondary_press(crate::menus::opener::secondary(|s| {
            if let Some(track) = s.current().cloned() {
                s.open_track_menu(track, s.source());
            }
        }))
        .on_press(|s: &mut State| {
            if s.page.is_stage() {
                s.back()
            } else {
                s.navigate(lyrics::destination(s))
            }
        });
    if cut {
        base = lid(
            s,
            "bar-current",
            base.help(name.as_ref()).help_row(by.as_str()),
            0.,
        );
    }
    let arrow = if up { Glyph::Down } else { Glyph::Up };
    base = base
        .child(ground.group_fill(look.hover))
        .children(disc(s, track, side, still).map(|d| {
            el().absolute(cover_x, cover_y)
                .size(side, side)
                .inert()
                .child(d)
        }))
        .child(
            tokens::lifted(look, super::cover::view(s, track, side))
                .key("bar-cover")
                .absolute(cover_x, cover_y),
        )
        .child(
            el().absolute(cover_x, cover_y)
                .size(side, side)
                .radius(3.)
                .center()
                .fill(Color::BLACK.alpha(0.42))
                .group_opacity(0., 1.)
                .group_motion(motion::HOVER, motion::HOVER)
                .child(arrow.el(20., Color::WHITE)),
        )
        .child(
            text(name.as_ref())
                .font(title.style())
                .color(b.inks.ink)
                .truncate()
                .absolute(text_x, title_y)
                .w(room),
        );
    let second = under.unwrap_or_else(|| credit(b, track, &by));
    base.child(second.max_w(room).absolute(text_x, title_y + 20.))
}

/// The artist, who has a page when there is just one.
fn credit(b: &Tools<'_>, track: &Track, by: &str) -> El {
    let look = &b.s.look;
    let [artist] = track.artists.as_slice() else {
        return parts::say(by, Type::SecondLine, b.inks.ink2);
    };
    let Some(id) = &artist.id else {
        return parts::say(by, Type::SecondLine, b.inks.ink2);
    };
    let summary = ArtistSummary {
        id: id.clone(),
        name: artist.name.clone(),
        thumbnail: None,
    };
    let say = Say::new("bar-artist", by);
    button::word(b.inks, look, say, Type::SecondLine, false)
        .on_press(move |s: &mut State| s.open_item(HomeItem::Artist(summary.clone())))
}

/// The volume while it changes, over its slider or over More.
fn level(s: &State, p: &Places) -> Option<El> {
    if !sliders::volume_changing(s) || s.controls.panel.is_some() {
        return None;
    }
    let value = sliders::level(s);
    let mut said = sliders::percent(value);
    let middle = if p.sound() {
        let (_, x, wide) = p.volume();
        x + wide * value
    } else {
        said = format!("{} {said}", s.tr("Volume"));
        p.more() + TOOL.0 * 0.5
    };
    let wide = float::stamp_width(&said, "");
    let x = (middle - wide * 0.5).clamp(CLEAR, p.width - CLEAR - wide);
    let stamp = float::stamp(&s.look, &said, "")
        .key("bar-level")
        .w(wide)
        .absolute(x, -CLEAR - float::STAMP)
        .inert();
    Some(motion::pop(stamp, s.wheel.reduced.get()))
}

/// The bar without its parts, and the only place that decides what it is: its
/// rectangle, its corners, its tone, the song's light and the edge of high
/// contrast.
fn ground(s: &State, p: &Places, [x, y, width, height]: [f32; 4]) -> El {
    let look = &s.look;
    #[cfg(all(test, feature = "probe"))]
    let clear = crate::probe::glass::fault() == crate::probe::glass::Fault::ClearBar;
    #[cfg(not(all(test, feature = "probe")))]
    let clear = false;
    let mut bar = el()
        .key("player-bar")
        .absolute(x, y)
        .size(width, height)
        .radius(0.)
        .fill(if clear { look.bar.alpha(0.5) } else { look.bar })
        .hit();
    if !clear {
        let room = match s.scene.place() {
            Place::Bar => None,
            Place::Beside => Some(1. - p.class.song(p.width) / p.width),
            Place::Whole => Some(0.),
        };
        let size = (width, height);
        bar = bar.child(light::view(s, size, p.transport / p.width, room));
    }
    if let Some(edge) = look.edge {
        bar = bar.child(el().absolute(0., 0.).size(width, 1.).fill(edge).inert());
    }
    bar
}

pub(crate) fn bar(s: &State, cx: &mut Cx<State>) -> El {
    let look = &s.look;
    let outer = outer(cx.window_size());
    let p = Places::new(outer[2]);
    let still = cx.is_reduced_motion();
    cx.help_look(float::tips(look));
    let inks = Inks::lit(look);
    let tools = Tools {
        s,
        inks,
        axis: p.axis,
    };
    let bar = crate::wheel::bounded(ground(s, &p, outer), sliders::wheel);
    let whys = Whys::new(s);
    let told = words::view(s, inks, &p);
    // In the order the eye reads, which is the one the keyboard goes in.
    let mut bar = bar
        .children(visualizer::view(s, cx, &p))
        .child(song(&tools, &p, told.song, still))
        .children(marks(&tools, &p, &whys))
        .children(transport(&tools, &p, &whys, still));
    let seek = sliders::seek(s, inks, &p, &whys, still);
    let mut above = None;
    if p.narrow() {
        // The line is the bar's top edge, and reaches past it.
        above = Some(seek.absolute(0., -12.));
        bar =
            bar.children(views(&tools, &p, &whys))
                .children(sound(&tools, &p, &told.hidden, still));
    } else {
        bar = bar
            .child(seek.absolute(p.line.0, p.axis - 15.))
            .children(told.under)
            .children(sound(&tools, &p, &told.hidden, still))
            .children(views(&tools, &p, &whys));
    }
    bar = bar.children(above).children(level(s, &p));
    if let Some(open) = s.controls.panel {
        bar = bar.child(panels::popup(s, open, &p));
    }
    bar
}

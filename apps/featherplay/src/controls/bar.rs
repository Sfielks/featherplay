//! The player bar: a card that floats over the foot of the window, with the
//! song at the left, its transport and its line in the middle and the tools at
//! the right. The times stand beside the line. Everything has a fixed place at
//! each width and no state moves a button. Only the heart goes by a text: it
//! stands after the song's name and what is under it. What a width has no room
//! for is in More.

mod aside;

use featherplay_controller::controller::Action;
use featherplay_core::model::{ArtistId, ArtistRef, RepeatMode, Track, VideoType};
use featherplay_core::tr;
use rune::{BlendMode, Color, Cx, El, Live, Shadow, Tx, canvas_live, el, row, text};

use super::beside::{self, Line};
use super::panels::{self, Panel};
use super::words::{self, Whys};
use super::{artists, light, more, next_repeat, order, sliders, visualizer, volume};
use crate::ui::parts::button::{self, On, PLAY, Spot};
use crate::ui::parts::{self, Can, Glyph, Inks, Say, cover, float};
use crate::ui::size::Class;
use crate::ui::tokens::{self, Type};
use crate::ui::{font, motion, parts::slide::Kind};
use crate::{State, lyrics};

/// The target of a round button.
pub(super) const TOOL: (f32, f32) = (36., 40.);
/// Between the song's line and the time on either side of it.
const BESIDE: f32 = 12.;

/// Where everything stands, from the left and the top edge of the bar.
#[derive(Clone, Copy)]
pub(super) struct Places {
    pub class: Class,
    pub width: f32,
    pub(super) window: f32,
    /// The middle of the cover, the song's words and the tools.
    pub(super) middle: f32,
    /// The left end of the song's line, and its length. Without the times it
    /// is as long as the row they share (`timed`).
    pub line: (f32, f32),
    /// The room of a time beside it, none in a narrow bar.
    clock: f32,
    /// The most the song's name may take.
    pub(super) name: f32,
}

impl Places {
    /// In a window of this width.
    pub(super) fn new(window: f32) -> Self {
        let class = Class::of(window);
        let width = (window - 2. * class.bar_gap()).max(1.);
        let line = match class {
            Class::Narrow => width - 28.,
            Class::Medium => 300.,
            _ => (2. * (width * 0.185).round()).min(600.) + 40.,
        };
        let side = (width - line) * 0.5;
        let name = match class {
            Class::Narrow => width - 268.,
            Class::Medium => side - 114.,
            _ => side - 158.,
        };
        Self {
            class,
            width,
            window,
            middle: if class == Class::Narrow { 34. } else { 46. },
            line: (side.floor(), line),
            clock: 0.,
            name: name.floor().min(340.),
        }
    }

    /// With the times of a song beside its line. Both have the room of its
    /// length, the longest they show, so the line stays while it plays.
    fn timed(mut self, end: &str) -> Self {
        if !self.narrow() {
            let figures: String = end
                .chars()
                .map(|c| if c.is_ascii_digit() { '0' } else { c })
                .collect();
            self.clock = beside::wide(&figures, Type::Time);
            self.line.0 += self.clock + BESIDE;
            self.line.1 -= 2. * (self.clock + BESIDE);
        }
        self
    }

    /// The middle of the song's line, from the bar's top edge.
    fn line_middle(&self) -> f32 {
        if self.narrow() { 66. } else { 73. }
    }

    fn narrow(&self) -> bool {
        self.class == Class::Narrow
    }

    /// Whether the heart stands in the bar.
    pub(super) fn likes(&self) -> bool {
        self.class >= Class::Wide
    }

    /// A button this far from the bar's right end.
    fn before_edge(&self, right: f32) -> f32 {
        self.width - right - TOOL.0
    }

    pub(super) fn more(&self) -> f32 {
        self.before_edge(if self.narrow() { 6. } else { 12. })
    }

    fn queue(&self) -> f32 {
        self.before_edge(52.)
    }

    /// None in a narrow bar, whose volume is in More.
    pub(super) fn volume(&self) -> Option<f32> {
        (!self.narrow()).then(|| self.before_edge(140.))
    }

    /// The left and the top edge of the volume's capsule. Its foot lies on the
    /// button, middle on middle.
    pub(super) fn capsule(&self) -> Option<[f32; 2]> {
        let (wide, high) = volume::SIZE;
        let left = self.volume()? + (TOOL.0 - wide) * 0.5;
        Some([left, self.middle + wide * 0.5 - high])
    }

    /// The middle of Play and of what stands beside it.
    fn play(&self) -> (f32, f32) {
        if self.narrow() {
            (self.width - 138. - 21., 34.)
        } else {
            (self.width * 0.5, 34.)
        }
    }

    /// The middles of the cover and of what turns Shuffle on, as shares of the
    /// width. The song's colour and Shuffle's wave begin there.
    fn along(&self) -> [f32; 2] {
        let (side, inset) = self.cover();
        let shuffle = if self.narrow() {
            self.more() + TOOL.0 * 0.5
        } else {
            self.play().0 - 92.
        };
        [inset + side * 0.5, shuffle].map(|x| x / self.width)
    }

    /// The cover's side, and its distance from the bar's edges.
    fn cover(&self) -> (f32, f32) {
        if self.narrow() {
            (48., 10.)
        } else {
            (64., 14.)
        }
    }

    /// Where the song's words begin, and their two lines.
    fn words(&self) -> (f32, f32) {
        if self.narrow() {
            (74., 12.)
        } else {
            (100., 24.)
        }
    }

    /// The top of the second one.
    pub(super) fn second(&self) -> f32 {
        self.words().1 + 24.
    }

    fn title(&self) -> Type {
        if self.narrow() {
            Type::SmallBarTitle
        } else {
            Type::BarTitle
        }
    }

    /// The room a song's name takes, and the line under it that ends here.
    fn takes(&self, s: &State, end: f32) -> f32 {
        match s.current() {
            Some(track) => beside::wide(&track.display_title(), self.title())
                .max(end)
                .min(self.name),
            None => {
                // There are no times then, and the text has their room.
                let spare = if self.narrow() {
                    0.
                } else {
                    self.clock + BESIDE
                };
                beside::wide(&s.tr("Nothing playing"), self.title()).min(self.name + spare)
            }
        }
    }
}

/// The bar's own rectangle in a window of this size: x, y, width and height.
/// What stands above the bar asks for its top here.
pub(crate) fn outer((width, height): (f32, f32)) -> [f32; 4] {
    let p = Places::new(width);
    let x = ((width - p.width) * 0.5).floor();
    [x, height - p.class.foot(), p.width, p.class.bar()]
}

/// Over this much above the bar a page goes out.
const GOES: f32 = 14.;

/// The end of a page at the bar, from `left` to the window's edge. A shelf runs to
/// that edge and on under the bar, and would show in the gap beside it. The page
/// goes out just above the bar, over its whole width, and is gone beside it. What
/// passes under the bar stays for its glass. `ground` takes the page away, or else
/// it is cut out of the window down to the desktop's material, and `layer` is put
/// back there. Rune gives what holds a cut a surface of its own, so that is only
/// for glass, and any other page ends by itself (`page_stop`).
pub(crate) fn page_end(
    window: (f32, f32),
    left: f32,
    ground: Option<Color>,
    layer: Option<Color>,
) -> Vec<El> {
    let [x, y, w, _] = outer(window);
    let corner = if Class::of(window.0) == Class::Narrow {
        16.
    } else {
        20.
    };
    let foot = window.1 - y;
    let place = |key: &str, x: f32, y: f32, w: f32, h: f32| {
        let place = el().key(key.to_owned()).absolute(x, y).size(w, h);
        place.inert().a11y_hidden()
    };
    let mut out = Vec::new();
    let mut lay = |of: &str, ink: Color, cuts: bool| {
        let key = |part: &str| format!("page-end-{of}{part}");
        let over = place(&key("over"), left, y - GOES, window.0 - left, GOES)
            .linear_gradient(std::f32::consts::PI, [(0., ink.alpha(0.)), (1., ink)]);
        let right = x + w - corner;
        let beside = [("left", left, x + corner), ("right", right, window.0)]
            .into_iter()
            .filter(|(_, from, to)| to > from)
            .map(|(part, from, to)| place(&key(part), from, y, to - from, foot).fill(ink));
        out.extend([over].into_iter().chain(beside).map(|end| {
            if cuts {
                end.blend_mode(BlendMode::DstOut)
            } else {
                end
            }
        }));
    };
    lay("", ground.unwrap_or(Color::BLACK), ground.is_none());
    if let Some(layer) = layer {
        lay("layer-", layer, false);
    }
    out
}

/// How far above its usual end a page is gone that nothing can take away and no
/// glass shows, and over how much.
pub(crate) fn page_stop(width: f32) -> (f32, f32) {
    let class = Class::of(width);
    (class.foot() - class.page_end(), GOES)
}

/// The cover in a window of this size, which the song's page grows out of: its
/// left and its top edge, and its side.
pub(crate) fn cover_slot(window: (f32, f32)) -> [f32; 3] {
    let [x, y, ..] = outer(window);
    let (side, inset) = Places::new(window.0).cover();
    [x + inset, y + inset, side]
}

/// The middle of that cover, which a menu of the song opens out of.
pub(crate) fn cover_middle(window: (f32, f32)) -> (f32, f32) {
    let [x, y, side] = cover_slot(window);
    (x + side * 0.5, y + side * 0.5)
}

/// What the song's page lends the bar while it is out.
pub(crate) struct Lit {
    /// How far the page is out, whose colour the bar takes.
    pub page: Live<f32>,
    /// The cover is on the page, and a small place with the way back stands
    /// for it.
    pub place: Option<Place>,
}

/// Every value follows the cover, so it goes the same way back.
pub(crate) struct Place {
    pub seen: Live<f32>,
    /// How much of the cover is still there, where nothing may travel.
    pub cover: Option<Live<f32>>,
    /// From the cover's size down to its own.
    pub scale: Live<f32>,
    pub arrow: Live<f32>,
    /// How much closer the song's words stand.
    pub words: Live<[f32; 2]>,
    /// Its tone at rest and under the pointer.
    pub tones: [Color; 2],
}

/// What stands with the song's words goes with them.
fn closer(lit: Option<&Lit>, el: El) -> El {
    match lit.and_then(|lit| lit.place.as_ref()) {
        Some(place) => el.live_offset(&place.words),
        None => el,
    }
}

/// The side of that place, and how much closer the song's words come to it.
pub(crate) fn place(window: f32) -> (f32, f32) {
    if Class::of(window) == Class::Narrow {
        (36., 8.)
    } else {
        (44., 16.)
    }
}

/// The middle of the button Up next opens out of. Under 800 that is More.
pub(crate) fn queue_middle(window: (f32, f32)) -> (f32, f32) {
    let [x, y, ..] = outer(window);
    let p = Places::new(window.0);
    let left = if p.narrow() { p.more() } else { p.queue() };
    (x + left + TOOL.0 * 0.5, y + p.middle)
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
}

impl Tools<'_> {
    /// `at` is its left edge and its middle.
    fn round(
        &self,
        spot: Spot,
        at: (f32, f32),
        say: Say<'_>,
        glyph: Glyph,
        on: On,
        act: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> El {
        let base = button::round(&self.s.look, self.inks, spot, say, glyph, on);
        self.place(base, at, say, act)
    }

    /// The same for what is about the song that plays.
    fn of_song(
        &self,
        spot: Spot,
        at: (f32, f32),
        say: Say<'_>,
        glyph: Glyph,
        on: On,
        act: impl Fn(&mut State) + 'static,
    ) -> El {
        let base = button::round(&self.s.look, self.inks, spot, say, glyph, on);
        let base = self.lay(base, at, say);
        if say.can == Can::Yes {
            super::of_song(base, move |s, _| act(s))
        } else {
            base
        }
    }

    fn lay(&self, base: El, at: (f32, f32), say: Say<'_>) -> El {
        let top = at.1 - TOOL.1 * 0.5;
        lid(self.s, say.key, base, top).absolute(at.0, top)
    }

    fn place(
        &self,
        base: El,
        at: (f32, f32),
        say: Say<'_>,
        act: impl Fn(&mut State, &mut Tx) + 'static,
    ) -> El {
        let base = self.lay(base, at, say);
        if say.can == Can::Yes {
            base.on_press(act)
        } else {
            base
        }
    }
}

fn transport(b: &Tools<'_>, p: &Places, whys: &Whys) -> Vec<El> {
    let s = b.s;
    let player = s.player.as_deref().filter(|p| p.current.is_some());
    let (play_x, y) = p.play();
    // From the middle of Play, each by its own middle. A narrow bar has only
    // Next beside it.
    let beside = |x: f32| (play_x + x - TOOL.0 * 0.5, y);
    let wide = |x: f32| (!p.narrow()).then(|| beside(x));
    let (shuffle, previous, repeat) = (wide(-92.), wide(-48.), wide(92.));
    let next = wide(48.).unwrap_or((p.before_edge(96.), y));
    let mut out = Vec::new();
    let moves = s.controls.moves();
    let order = |say: Say<'_>, on, glyph| {
        let inks = (&s.look, b.inks, s.theme.dark);
        order::button(
            inks,
            (&s.controls.followers, &moves, |m| &m.order),
            say,
            on,
            glyph,
        )
    };
    if let Some(at) = shuffle {
        let on = player.is_some_and(|p| p.shuffle);
        let name = s.tr(order::shuffles(on));
        let say = Say::new("shuffle", &name).hint("Ctrl S").can(whys.order());
        let base = order(say, on, Glyph::Shuffle);
        out.push(b.place(base, at, say, move |s, _| {
            s.send(Action::SetShuffle(!on));
        }));
    }
    if let Some(at) = previous {
        let name = s.tr("Previous");
        let say = Say::new("previous", &name).hint("Ctrl ←").can(whys.skip());
        out.push(
            b.of_song(Spot::Skip, at, say, Glyph::Previous, On::Never, |s| {
                s.send(Action::Previous);
            }),
        );
    }
    {
        let side = if p.narrow() { 42. } else { PLAY };
        let heard = crate::imports::bar(s).is_some();
        let playing = heard || player.is_some_and(|p| p.playing);
        let name = s.tr(match (playing, crate::rooms::controls_hidden(s)) {
            (true, true) if !heard => "Pause for you",
            (true, _) => "Pause",
            _ => "Play",
        });
        let space = s.tr("Space");
        let can = if heard { Can::Yes } else { whys.song() };
        let say = Say::new("play", &name).hint(&space).can(can);
        let top = y - side * 0.5;
        let play = button::play(&s.look, say, side, playing, |draw| {
            s.controls.shape(move |m, shape| draw(m.play, shape))
        });
        let play = lid(s, "play", play, top).absolute(play_x - side * 0.5, top);
        out.push(if heard {
            play.on_press(crate::imports::listened)
        } else if player.is_some() {
            play.on_press(|s: &mut State| {
                s.send(Action::Toggle);
            })
        } else {
            play
        });
    }
    let name = s.tr("Next");
    let say = Say::new("next", &name).hint("Ctrl →").can(whys.skip());
    out.push(
        b.of_song(Spot::Skip, next, say, Glyph::Next, On::Never, |s| {
            s.send(Action::Next);
        }),
    );
    if let Some(at) = repeat {
        let mode = player.map_or(RepeatMode::Off, |p| p.repeat);
        let (name, glyph) = order::repeats(mode);
        let name = s.tr(name);
        let say = Say::new("repeat", &name).hint("Ctrl R").can(whys.order());
        let on = mode != RepeatMode::Off;
        let base = order(say, on, glyph);
        out.push(b.place(base, at, say, move |s, _| {
            s.send(Action::SetRepeat(next_repeat(mode)));
        }));
    }
    out
}

/// The tools at the right end: the volume, the lyrics, Up next and More.
fn tools(
    b: &Tools<'_>,
    p: &Places,
    whys: &Whys,
    hidden: &[String],
    capsule: Option<[El; 2]>,
) -> Vec<El> {
    let s = b.s;
    let mut out = Vec::new();
    if let Some(x) = p.volume() {
        let (name, _) = sliders::mute_label(s);
        let say = Say::new("mute", &name);
        let mut inks = b.inks;
        if capsule.is_some() {
            inks = Inks::plain(&s.look);
        }
        if capsule.is_some() || s.look.edge.is_some() {
            inks.ink2 = inks.ink;
        }
        // It is the capsule's foot, and takes all of its width.
        let foot = p.capsule().filter(|_| s.controls.volume_popup.open());
        let (spot, at) = match foot {
            Some([left, top]) => (Spot::Foot, (left, top + volume::SIZE.1 - volume::SIZE.0)),
            None => (Spot::Bar, (x, p.middle - TOOL.1 * 0.5)),
        };
        let base = button::marked(&s.look, inks, spot, say, On::Never, |size, ink| {
            volume::waves(s, [ink, inks.ink], size)
        });
        let button = volume::button(s, base.absolute(at.0, at.1));
        // The slider is next to it for the keyboard too.
        let (ground, slider) = capsule.map(|[a, b]| (a, b)).unzip();
        out.extend(ground);
        out.push(button);
        out.extend(slider);
    }
    let x = p.before_edge(if p.narrow() { 46. } else { 92. });
    out.push(microphone(b, (x, p.middle), whys));
    if !p.narrow() {
        let open = s.queue_visible();
        let name = s.tr(if open { "Close Up next" } else { "Up next" });
        let on = if open { On::Tone } else { On::Off };
        let say = Say::new("queue", &name);
        let at = (p.queue(), p.middle);
        let button = b.round(Spot::Bar, at, say, Glyph::Queue, on, |s, tx| {
            s.toggle_queue_by(tx);
        });
        out.push(crate::queue::on_button(s, button));
    }
    let opened = s.controls.panel.is_some_and(|open| open.from == "more");
    let name = s.tr("More");
    let on = if opened { On::Tone } else { On::Never };
    let say = Say::new("more", &name);
    let at = (p.more(), p.middle);
    let more = b.round(Spot::Bar, at, say, Glyph::More, on, |s, tx| {
        panels::open_by(s, tx, Panel::More, "more");
    });
    let mut more = more.expanded(opened);
    if !hidden.is_empty() {
        let hidden = hidden.join(", ");
        more = more.description(&hidden).child(
            el().key("more-dot")
                .absolute(TOOL.0 - 13., 9.)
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

/// The heart, right after the song's name.
fn heart(b: &Tools<'_>, p: &Places, whys: &Whys, line: &Line) -> Option<El> {
    let like = more::like(b.s, b.s.current());
    let say = Say::new("like", &like.name).can(whys.song());
    p.likes().then(|| {
        let takes = |end: f32| p.takes(b.s, end);
        let at = (p.words().0 + takes(line.end()) + 12., p.middle);
        let (now, moves) = (&b.s.controls.followers, b.s.controls.moves());
        // On its way out it still has to be seen.
        let fills = say.can == Can::Yes && (like.on != On::Off || moves.like > 0.);
        let glyph = if fills { Glyph::Heart } else { like.glyph };
        let base = button::round(&b.s.look, b.inks, Spot::Bar, say, glyph, like.on);
        let mut base = beside::heart(b.s, line, b.lay(base, at, say), takes);
        if say.can == Can::Yes {
            base = super::of_current_rating(base, |s, _| more::toggle_like(s));
        }
        if !fills {
            return base;
        }
        const SIDE: f32 = 19.;
        let ink = b.inks.ink;
        let place = |el: El| {
            el.absolute((TOOL.0 - SIDE) * 0.5, (TOOL.1 - SIDE) * 0.5)
                .size(SIDE, SIDE)
                .inert()
                .a11y_hidden()
        };
        // Drawn while it fills, and an icon like the others once it is full.
        let filling = now.shape(&moves, move |m, shape| {
            if m.like >= 1. {
                return shape;
            }
            button::heart(shape, SIDE, 0.4 + 0.6 * m.like, ink)
        });
        let full = Glyph::Liked.el(SIDE, ink);
        let full = full.live_opacity(&now.live(&moves, |m| f32::from(m.like >= 1.)));
        let filling =
            canvas_live(&filling).live_opacity(&now.live(&moves, |m| (2.5 * m.like).min(1.)));
        base.child(place(filling)).child(place(full))
    })
}

/// Where the words are not on the page, its tip shows the line that is sung.
fn microphone(b: &Tools<'_>, at: (f32, f32), whys: &Whys) -> El {
    let s = b.s;
    let on = lyrics::on_page(s);
    let name = s.tr(if on { "Hide lyrics" } else { "Show lyrics" });
    let off = s.tr("Lyrics are off in Settings");
    let none = s.tr("No lyrics for this song");
    let can = if !s.settings.lyrics {
        Can::No(&off)
    } else if lyrics::none(s) {
        Can::No(&none)
    } else {
        whys.song()
    };
    let say = Say::new("bar-lyrics", &name).hint("Ctrl L").can(can);
    let lit = if on { On::Tone } else { On::Off };
    let base = b.round(Spot::Bar, at, say, Glyph::Microphone, lit, |s, _| {
        lyrics::microphone(s);
    });
    if can != Can::Yes {
        return base;
    }
    let sung = lyrics::sung(s).filter(|_| s.settings.tooltips && !on);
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
fn disc(s: &State, track: &Track, side: f32) -> Option<El> {
    if track.video_type == VideoType::Episode
        || s.look.edge.is_some()
        || crate::art::sleeve(s).is_none()
    {
        return None;
    }
    let round = side * 0.95;
    let inset = (side - round) * 0.5;
    let out = s.controls.live(|m| [7. * m.play, 0.]);
    let disc = el()
        .key("bar-disc")
        .absolute(inset, inset)
        .size(round, round)
        .radius(round * 0.5)
        .fill(Color::srgb(0x19191b))
        .border(1., Color::WHITE.alpha(0.24))
        .inert()
        .a11y_hidden()
        .live_offset(&out);
    Some(disc)
}

/// One target from the cover to the end of the name.
fn song(b: &Tools<'_>, p: &Places, line: &Line, under: Option<El>, lit: Option<&Lit>) -> El {
    let s = b.s;
    let look = &s.look;
    let (side, cover) = p.cover();
    let (text_x, title_y) = p.words();
    let room = if p.narrow() && under.is_some() {
        // A word in the artist's place may be longer than the name.
        p.name
    } else {
        p.takes(s, line.end())
    };
    let out = lit.and_then(|lit| lit.place.as_ref());
    let less = out.map_or(0., |_| place(p.window).1);
    let wide = text_x + room + 10. - less;
    // In a narrow bar the line is under it.
    let (height, inset, corner) = if p.narrow() {
        (57., 5., 11.)
    } else {
        (p.class.bar(), 8., 12.)
    };
    let title = p.title();
    let ground = el()
        .key("bar-ground")
        .absolute(inset, inset)
        .size(
            wide - inset,
            height - inset - if p.narrow() { 0. } else { inset },
        )
        .radius(corner)
        .focus_ring_for("bar-current", 2., 0., b.inks.ink)
        .inert()
        .a11y_hidden();
    let placed = |base: El| {
        base.absolute(0., 0.)
            .size(wide, height)
            .radius(0.)
            .no_focus_ring()
    };
    let Some(track) = s.current() else {
        let name = s.tr("Nothing playing");
        let base = parts::target(look, Say::new("bar-current", &name), false);
        return placed(base.aria_disabled(true))
            .child(ground)
            .child(
                cover::cover(look, side, None)
                    .radius(tokens::radius::BAR_COVER)
                    .absolute(cover, cover),
            )
            .child(
                parts::say(&name, title, b.inks.ink)
                    .absolute(text_x, p.middle - 11.)
                    .w(room),
            );
    };
    let name = track.display_title();
    let by = artists(track);
    let label = tr!("Now playing: {}", name);
    let up = s.page.is_stage();
    let base = parts::target(look, Say::new("bar-current", &label), false);
    let cut = room >= p.name;
    let mut base = parts::felt(placed(base), 1.)
        .press_group()
        .description(&by)
        .expanded(up)
        .on_secondary_press(crate::menus::opener::secondary(|s| {
            if let Some(track) = s.current().cloned() {
                s.open_track_menu(track, s.source());
            }
        }))
        .on_press(|s: &mut State| {
            if lyrics::leave_alone(s) {
                // The words had the page. The cover comes out to them.
            } else if s.page.is_stage() {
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
    let ground = match out {
        // The place itself answers the pointer.
        Some(_) => ground,
        None => ground.group_fill(look.hover),
    };
    base = base.child(ground);
    base = match out {
        Some(out) => {
            let own = place(p.window).0;
            let at = cover + (side - own) * 0.5;
            let [rest, over] = out.tones;
            let ground = el()
                .absolute(0., 0.)
                .size(own, own)
                .radius(if p.narrow() { 9. } else { 10. })
                .fill(rest)
                .group_fill(over)
                .live_scale(&out.scale);
            let ground = match look.edge {
                Some(edge) => ground.border(1., edge),
                None => ground,
            };
            let left = out.cover.as_ref().map(|left| {
                super::cover::view(s, Some(track), side, tokens::radius::BAR_COVER, None)
                    .absolute(cover, cover)
                    .live_opacity(left)
            });
            base.children(left).child(
                el().key("bar-cover")
                    .absolute(at, at)
                    .size(own, own)
                    .center()
                    .live_opacity(&out.seen)
                    .child(ground)
                    .child(
                        Glyph::Down
                            .el(20., b.inks.ink2)
                            .group_color(b.inks.ink)
                            .live_opacity(&out.arrow),
                    ),
            )
        }
        None => {
            let disc = disc(s, track, side);
            let arrow = if up { Glyph::Down } else { Glyph::Up };
            let place = || el().absolute(cover, cover).size(side, side);
            let response = motion::fade(motion::HOVER);
            base.children(disc.map(|d| place().inert().child(d)))
                .child(
                    tokens::lifted(
                        look,
                        super::cover::view(s, Some(track), side, tokens::radius::BAR_COVER, None),
                    )
                    .key("bar-cover")
                    .absolute(cover, cover),
                )
                .child(
                    place()
                        .key("bar-arrow")
                        .radius(tokens::radius::BAR_COVER)
                        .center()
                        .fill(Color::BLACK.alpha(0.42))
                        .group_press()
                        .press_fill(Color::BLACK.alpha(0.6))
                        .press_motion(response, response)
                        .group_opacity(0., 1.)
                        .group_motion(motion::HOVER, motion::HOVER)
                        .child(arrow.el(20., Color::WHITE)),
                )
        }
    };
    let along = |el: El| closer(lit, el);
    // The next song's name is there at once, and then moves to its place.
    let words = el()
        .key("bar-names")
        .absolute(0., 0.)
        .live_offset(&s.controls.names.at[0]);
    let words = words.child(along(
        text(name.as_ref())
            .key("bar-title")
            .font(title.style())
            .color(b.inks.ink)
            .truncate()
            .absolute(text_x, title_y)
            .w(room),
    ));
    let second = under.unwrap_or_else(|| credit(s, b.inks, track, room, true));
    base.child(words.child(along(second.max_w(room).absolute(text_x, p.second()))))
}

/// Each credit keeps its own name and destination even when the line shortens.
/// The old line that fades out behind it has the same layout but no targets.
pub(super) fn credit(s: &State, inks: Inks, track: &Track, room: f32, live: bool) -> El {
    let style = Type::SecondLine;
    let plain = |name: &str| parts::say(name, style, inks.ink2).pt(1.);
    let part = |i: usize, artist: &ArtistRef, name: &str| {
        let id = artist.id.as_ref().map(|id| id.0.trim()).unwrap_or_default();
        if !live || !super::page_id(id) {
            return plain(name);
        }
        let key = if i == 0 {
            "bar-artist".to_owned()
        } else {
            format!("bar-artist-{i}")
        };
        let link = button::word(inks, &s.look, Say::new(&key, name), style, false)
            .role("link")
            .justify_start()
            .label(&artist.name)
            .help(artist.name.as_str());
        let place = featherplay_controller::place::Place::Artist(ArtistId(id.into()));
        super::of_song(link, move |s, _| {
            crate::browse::open_place(s, place.clone())
        })
    };
    super::artist_line(track, style.style(), room, plain, part).h(24.)
}

/// The bar without its parts, and the only place that decides what it is: its
/// corners, its tone, the song's light, its edge and its shadow.
fn ground(s: &State, p: &Places, lit: Option<&Lit>) -> El {
    let look = &s.look;
    #[cfg(all(test, feature = "probe"))]
    let clear = crate::probe::glass::fault() == crate::probe::glass::Fault::ClearBar;
    #[cfg(not(all(test, feature = "probe")))]
    let clear = false;
    let size = (p.width, p.class.bar());
    let corner = if p.narrow() { 16. } else { 20. };
    let bar = el()
        .key("player-bar")
        .size(size.0, size.1)
        .radius(corner)
        .fill(if clear { look.bar.alpha(0.5) } else { look.bar })
        .hit();
    let bar = if clear {
        bar
    } else {
        crate::frosted::Surface::Bar.apply(s, bar)
    };
    let over = el()
        .key("bar-edge")
        .absolute(0., 0.)
        .size(size.0, size.1)
        .radius(corner)
        .inert()
        .a11y_hidden();
    if let Some(edge) = look.edge {
        return bar.child(over.border(1., edge));
    }
    let bar = if clear {
        bar
    } else {
        bar.child(light::view(s, size, corner))
    };
    let page = lit.filter(|_| s.song.bar().is_some()).map(|lit| {
        light::page(s, size, corner)
            .key("bar-page")
            .live_opacity(&lit.page)
    });
    let bar = bar.children(page);
    let (shadows, top, low) = if s.theme.dark {
        let shadows = [
            (0., 0., 0.5, 0x66),
            (10., 32., 0., 0x80),
            (2., 8., 0., 0x4d),
        ];
        (shadows, 0xffffff3d, 0xffffff1f)
    } else {
        let shadows = [(0., 0., 1., 0x1a), (10., 30., 0., 0x26), (2., 6., 0., 0x1a)];
        (shadows, 0xffffffff, 0xffffffa6)
    };
    let (top, low) = (Color::srgba(top), Color::srgba(low));
    let bar = shadows
        .into_iter()
        .fold(bar, |bar, (y, blur, spread, alpha)| {
            bar.box_shadow(Shadow {
                y,
                blur,
                spread,
                color: Color::srgba(alpha),
                ..Shadow::default()
            })
        });
    bar.child(over.border_linear_gradient(
        1.,
        std::f32::consts::PI,
        [(0., top), (0.4, low), (1., low)],
    ))
}

/// The times on either side of the line, on its middle.
fn times(s: &State, inks: Inks, p: &Places) -> Option<[El; 2]> {
    if p.narrow() {
        return None;
    }
    let (live, now, end) = sliders::clocks(s)?;
    let (x, wide) = p.line;
    // The bar has other parts beside the song's page, and these stay what they are.
    let place = |key, x: f32| {
        row()
            .key(key)
            .absolute(x, p.line_middle() - 8.)
            .size(p.clock, 16.)
            .inert()
    };
    let now = text(&now)
        .key("bar-time")
        .font(Type::Time.style())
        .color(inks.ink2)
        .live_text(live);
    Some([
        place("bar-now", x - BESIDE - p.clock)
            .justify_end()
            .child(now),
        place("bar-last", x + wide + BESIDE)
            .child(parts::say(&end, Type::Time, inks.ink2).key("bar-end")),
    ])
}

/// What stays of the bar in full screen while the controls are away: its
/// visualizer, in its place.
pub(crate) fn foot(s: &State, cx: &Cx<State>) -> Option<El> {
    let window = cx.window_size();
    let [x, y, ..] = outer(window);
    let p = Places::new(window.0).timed(&sliders::end(s));
    let place = el().absolute(x, y).size(p.width, p.class.bar()).inert();
    Some(place.child(visualizer::view(s, cx, &p, true)?))
}

pub(crate) fn bar(s: &State, cx: &mut Cx<State>, lit: Option<Lit>) -> El {
    let look = &s.look;
    let window = cx.window_size();
    let [x, y, ..] = outer(window);
    let heard = crate::imports::bar(s);
    let end = heard.as_ref().map_or_else(|| sliders::end(s), aside::end);
    let p = Places::new(window.0).timed(&end);
    s.controls.window.set(window.0);
    let still = cx.is_reduced_motion();
    cx.help_look(float::tips(look));
    let inks = Inks::lit(look);
    let b = Tools { s, inks };
    let whys = Whys::new(s);
    s.controls.followers.clear();
    let line = Line::new(s, &p);
    let (under, hidden) = words::view(s, inks, &p, &line);
    s.controls.along.set(p.along());
    let kind = if p.narrow() { Kind::Edge } else { Kind::Seek };
    let seek_y = p.line_middle() - kind.axis();
    // In the order the eye reads, which is the one the keyboard goes in.
    let bar = crate::wheel::bounded(ground(s, &p, lit.as_ref()), sliders::wheel)
        .children(visualizer::view(s, cx, &p, false))
        .child(match &heard {
            Some(heard) => aside::song(&b, &p, heard),
            None => song(&b, &p, &line, under, lit.as_ref()),
        })
        .children(
            (heard
                .is_none()
                .then(|| heart(&b, &p, &whys, &line))
                .flatten())
            .map(|heart| closer(lit.as_ref(), heart)),
        )
        .children(transport(&b, &p, &whys))
        .child(match &heard {
            Some(heard) => aside::line(inks, &p, heard),
            None => sliders::seek(s, inks, &p, &whys, still).absolute(p.line.0, seek_y),
        })
        .children(
            match &heard {
                Some(heard) => aside::times(inks, &p, heard),
                None => times(s, inks, &p),
            }
            .into_iter()
            .flatten(),
        )
        .children(tools(
            &b,
            &p,
            &whys,
            &hidden,
            volume::view(s, &p, [x, y], still),
        ))
        .children(volume::number(s, &p));
    // A press that just misses the card does nothing, rather than something to
    // the page that runs on under it.
    let around = el()
        .key("bar-around")
        .absolute(0., y)
        .size(window.0, p.class.foot());
    // A row held over it scrolls the list it came from, and the wheel does not.
    around
        .hit()
        .wheel_scrolls(crate::wheel::dragged(s))
        .on_wheel(|_: &mut State, _, _| true)
        .child(bar.absolute(x, 0.))
}

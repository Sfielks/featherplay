//! The song's light on the bar. It is painted once for each cover. A new song's
//! colour flows out of its cover, and Shuffle sends one wave through the bar.
//! Only the bytes of one small picture change for that, and the view stays.

use std::sync::Arc;

use featherplay_core::model::TrackId;
use rune::{El, Pixels, Tx, WakeKey, el};

use crate::ui::light::{Band, Cells, Change, cast};
use crate::ui::motion::{Swell, speed};
use crate::ui::parts::cover;
use crate::{State, art};

const WAKE: WakeKey = WakeKey::new(u64::from_be_bytes(*b"bar-lite"));
/// Songs that change faster than this are skipped through, and the colour
/// waits until so long after the last one.
const HURRY: f64 = 0.26;
const SETTLES: f64 = 0.14;
/// The picture's own size. It is stretched over the bar.
const ACROSS: usize = 128;
const DOWN: usize = 8;

/// Songs faded into each other change as long as the sound does.
const SOUND: Change = Change {
    wide: 3.,
    ..Change::BAR
};
/// Shuffle's wave. It only changes the hue, so nothing gets lighter by it.
const WAVE: Change = Change {
    wide: 0.9,
    glow: 0.,
    ..Change::BAR
};

type Field = Vec<[f32; 3]>;

/// What the light is painted for.
#[derive(Clone, PartialEq)]
struct Goal {
    sleeve: Option<Arc<str>>,
    band: Band,
    ground: rune::Color,
}

/// How the change runs from 0 to 1.
enum Flow {
    /// Out of the cover.
    Out(Swell),
    /// The whole bar at once, for reduced motion.
    Whole(Swell),
    /// As long as the songs are faded into each other: from when, how long.
    Sound([f64; 2]),
}

#[derive(Default)]
pub(super) struct Light {
    pixels: Pixels,
    goal: Option<Goal>,
    from: Field,
    to: Field,
    /// As it is now, without the wave.
    shown: Field,
    flow: Option<Flow>,
    /// The cover's three most different colours, for the wave.
    tones: [[f32; 2]; 3],
    /// The song's own, before and after, and as it is at Shuffle's place.
    song: [[f32; 2]; 3],
    wave: Wave,
    track: Option<TrackId>,
    /// When the song last changed, and until when the colour waits.
    changed: f64,
    due: Option<f64>,
}

#[derive(Default)]
struct Wave {
    on: bool,
    run: Swell,
    /// It fades when Shuffle goes off meanwhile.
    fade: Swell,
}

impl Light {
    pub(super) fn moving(&self) -> bool {
        self.flow.is_some() || self.wave.on
    }

    /// The song's colour at Shuffle's place.
    pub(super) fn song(&self) -> [f32; 2] {
        self.song[2]
    }

    /// One wave out of Shuffle's button, unless one still runs.
    fn wave(&mut self, now: f64) {
        if self.wave.on {
            return;
        }
        self.wave = Wave {
            on: true,
            ..Wave::default()
        };
        self.wave.run.step(true, speed::LIGHT, now, true);
        self.wave.fade.step(true, speed::TOUCH, now, false);
    }
}

fn mix(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

/// The part a place has taken when it does not hurry at first.
fn evenly(law: &Change, way: f32, away: f32) -> f32 {
    1. - (1. - law.at(way, away)).max(0.).sqrt()
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// `u` along the bar from a place on it, 1 at the end that is further away.
fn away(u: f32, from: f32) -> f32 {
    (u - from).abs() / from.max(1. - from)
}

impl Wave {
    fn lit(&self, c: [f32; 3], u: f32, from: f32, tones: &[[f32; 2]; 3], dark: bool) -> [f32; 3] {
        let part = evenly(&WAVE, self.run.value(), away(u, from));
        let crest = smooth(4. * part * (1. - part)) * self.fade.value();
        if crest < 0.003 {
            return c;
        }
        let place = u.clamp(0., 1.) * 2.;
        let i = (place as usize).min(1);
        let k = smooth(place - i as f32);
        let to: [f32; 2] = std::array::from_fn(|n| mix(tones[i][n], tones[i + 1][n], k));
        let lift = if dark { 0.04 } else { -0.016 };
        let [_, x, y] = WAVE.between([0., c[1], c[2]], [0., to[0], to[1]], 0.65 * crest);
        [c[0] + lift * crest, x, y]
    }
}

/// The three colours of a cover that differ most, as strong as the bar can
/// take them, and the hue of all of it for an icon.
fn tones(cells: &Cells, dark: bool) -> ([[f32; 2]; 3], [f32; 2]) {
    let mut all: Vec<[f32; 2]> = cells.iter().map(|&[_, a, b]| [a, b]).collect();
    let chroma = |c: &[f32; 2]| c[0].hypot(c[1]);
    all.sort_by(|a, b| chroma(b).total_cmp(&chroma(a)));
    // One odd cell does not speak for the cover.
    let first = all[6];
    let least = (chroma(&all[0]) * 0.3).max(0.02);
    let mut picked = vec![first];
    while picked.len() < 3 {
        let apart = |c: &[f32; 2]| {
            let far = |p: &[f32; 2]| (c[0] - p[0]).hypot(c[1] - p[1]);
            picked.iter().map(far).fold(f32::MAX, f32::min)
        };
        let next = all
            .iter()
            .filter(|c| chroma(c) > least)
            .max_by(|a, b| apart(a).total_cmp(&apart(b)));
        picked.push(next.copied().unwrap_or(first));
    }
    let (cap, gain) = if dark { (0.1, 0.85) } else { (0.065, 0.5) };
    let fit = |c: [f32; 2]| {
        let own = chroma(&c);
        let k = if own > 0.012 {
            (own * gain).min(cap) / own
        } else {
            0.
        };
        c.map(|v| v * k)
    };
    // Each cell counts by how colourful it is, and grey stays grey.
    let weight: f32 = all.iter().map(chroma).sum::<f32>().max(f32::EPSILON);
    let main: [f32; 2] =
        std::array::from_fn(|i| all.iter().map(|c| c[i] * chroma(c)).sum::<f32>() / weight);
    let own = chroma(&main);
    let ink = if dark { 0.135 } else { 0.15 } * ((own - 0.008) / 0.02).clamp(0., 1.);
    (
        std::array::from_fn(|i| fit(picked[i])),
        main.map(|v| v * ink / own.max(f32::EPSILON)),
    )
}

/// `cover` and `shuffle` are the middles of both along the bar, 0 to 1.
/// `shuffled` says that Shuffle was just turned on.
pub(super) fn poll(s: &mut State, tx: &mut Tx, [cover, shuffle]: [f32; 2], shuffled: bool) {
    let Some(band) = s.look.light.band else {
        s.controls.light = Light::default();
        return;
    };
    let now = tx.clock();
    let turn = art::turning(s);
    let mut sleeve = match &turn {
        Some((to, _)) => Some(to.clone()),
        None => art::sleeve(s),
    };
    if sleeve.is_none() && art::awaited(s) {
        // Not known yet, so the last one holds.
        let goal = s.controls.light.goal.as_ref();
        sleeve = goal.and_then(|goal| goal.sleeve.clone());
    }
    let track = s.current().map(|t| &t.id);
    let reduced = s.wheel.reduced.get();
    // With another song its colour is the answer. During a crossfade the two
    // are still on their way to each other.
    let waves = shuffled
        && !reduced
        && s.controls.light.track.as_ref() == track
        && art::next_turn(s).is_none();
    if s.controls.light.track.as_ref() != track {
        let track = track.cloned();
        let light = &mut s.controls.light;
        if light.track.is_some() && now - light.changed < HURRY {
            light.due = Some(now + SETTLES);
            tx.wake_at_key(WAKE, now + SETTLES);
        }
        light.track = track;
        light.changed = now;
    }
    let seen = super::visible(s);
    if s.controls.light.due.is_some_and(|due| now >= due || !seen) {
        s.controls.light.due = None;
    }
    let goal = &s.controls.light.goal;
    let ground = s.look.bar;
    let same = goal
        .as_ref()
        .is_some_and(|goal| goal.sleeve == sleeve && goal.band == band && goal.ground == ground);
    if !same && s.controls.light.due.is_none() {
        // The same theme, so that the colour comes from another song.
        let flows = seen
            && goal
                .as_ref()
                .is_some_and(|goal| goal.band == band && goal.ground == ground);
        let cells = sleeve.as_deref().and_then(|url| art::sleeve_cells(s, url));
        let light = &mut s.controls.light;
        light.to = match &cells {
            Some(cells) => cover::bar_field(&cast(Some(cells), band), band.dark(), (ACROSS, DOWN)),
            None => {
                let [l, a, b, _] = ground.to_oklab();
                vec![[l, a, b]; ACROSS * DOWN]
            }
        };
        let (tones, song) = cells.map_or_else(Default::default, |c| tones(&c, band.dark()));
        light.tones = tones;
        light.song[0] = light.song[2];
        light.song[1] = song;
        light.goal = Some(Goal {
            sleeve,
            band,
            ground,
        });
        if flows {
            light.from.clone_from(&light.shown);
            let mut run = Swell::default();
            light.flow = Some(match turn {
                // It may have become known only on the way.
                Some((_, [start, long])) => {
                    let from = now.max(start);
                    Flow::Sound([from, (start + long - from).max(0.01)])
                }
                None if reduced => {
                    run.step(true, speed::MARK, now, true);
                    Flow::Whole(run)
                }
                None => {
                    run.step(true, speed::LIGHT, now, true);
                    Flow::Out(run)
                }
            });
        } else {
            light.flow = None;
            light.wave.on = false;
            light.shown.clone_from(&light.to);
            light.song[2] = song;
            light.paint(band.dark(), shuffle);
        }
    }
    let on = s.player.as_deref().is_some_and(|p| p.shuffle);
    let light = &mut s.controls.light;
    if waves {
        light.wave(now);
    }
    if light.moving() {
        light.step(now, on, seen, (cover, shuffle), band.dark());
    }
}

impl Light {
    fn step(&mut self, now: f64, on: bool, seen: bool, places: (f32, f32), dark: bool) {
        if self.wave.on {
            self.wave.run.step(true, speed::LIGHT, now, seen);
            self.wave.fade.step(on, speed::TOUCH, now, true);
            self.wave.on = !Change::over(self.wave.run.value()) && self.wave.fade.value() > 0.;
        }
        let (way, law) = match &mut self.flow {
            Some(Flow::Out(run)) => {
                run.step(true, speed::LIGHT, now, seen);
                (run.value(), Change::BAR)
            }
            Some(Flow::Whole(run)) => {
                run.step(true, speed::MARK, now, seen);
                // All of it at once, so there is no edge that could glow.
                (run.value(), WAVE)
            }
            Some(Flow::Sound([start, long])) => {
                let at = ((now - *start) / *long).clamp(0., 1.) as f32;
                (if seen { at } else { 1. }, SOUND)
            }
            None => return self.paint(dark, places.1),
        };
        let flow = self.flow.as_ref();
        let part = |u: f32| match flow {
            Some(Flow::Out(_)) => law.at(way, away(u, places.0)),
            Some(Flow::Sound(_)) => evenly(&law, way, away(u, places.0)),
            _ => (way * 1.03).min(1.),
        };
        for x in 0..ACROSS {
            let k = part(x as f32 / (ACROSS - 1) as f32);
            for i in (x..ACROSS * DOWN).step_by(ACROSS) {
                self.shown[i] = law.between(self.from[i], self.to[i], k);
            }
        }
        let k = part(places.1);
        self.song[2] = std::array::from_fn(|i| mix(self.song[0][i], self.song[1][i], k));
        if Change::over(way) {
            self.flow = None;
            self.shown.clone_from(&self.to);
            self.song[2] = self.song[1];
        }
        self.paint(dark, places.1);
    }

    fn paint(&self, dark: bool, shuffle: f32) {
        let lit = |i: usize, c: [f32; 3]| {
            if !self.wave.on {
                return c;
            }
            let u = (i % ACROSS) as f32 / (ACROSS - 1) as f32;
            self.wave.lit(c, u, shuffle, &self.tones, dark)
        };
        let field = self.shown.iter().enumerate().map(|(i, &c)| lit(i, c));
        let (w, h) = (ACROSS as u32, DOWN as u32);
        self.pixels.set(w, h, cover::bytes(field));
    }
}

/// It covers the whole card. There is none in high contrast.
pub(super) fn view(s: &State, size: (f32, f32), corner: f32) -> El {
    let base = el()
        .key("bar-light")
        .absolute(0., 0.)
        .size(size.0, size.1)
        .inert()
        .a11y_hidden();
    if s.look.light.band.is_none() {
        return base;
    }
    base.child(
        cover::lay(&s.controls.light.pixels, size, (0., 0.))
            .radius(corner)
            .absolute(0., 0.),
    )
}

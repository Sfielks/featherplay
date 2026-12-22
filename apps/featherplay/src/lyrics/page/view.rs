//! What the page looks like. Everything that moves is a `Live` value.
use rune::{Color, Curve, Easing, El, Live, ScrollSource, Tx, col, el, row, text};

use super::layer::{Layer, Set};
use super::place::{Kind, Place, Rows};
use super::{Body, Host, Inks, Page, key, song, viewport, word};
use crate::ui::Theme;
use crate::ui::look::Look;

const COLOUR: Curve = Curve::tween(0.3, Easing::EASE);
const COLOUR_REDUCED: Curve = Curve::tween(0.18, Easing::EASE);
const GROW: Curve = Curve::tween(0.42, Easing::cubic(0.35, 0., 0.15, 1.));

impl Page {
    /// The words in every place they are seen in, over the layer `Place` counts in.
    pub(crate) fn view<S: 'static>(&self, t: &Theme, host: Host<S>) -> El {
        let mut root = el().key("lyrics-page").absolute(0., 0.).w_full().h_full();
        let Some(inks) = self.inks else { return root };
        if let Some(old) = &self.leaving {
            for set in &old.sets {
                root = root.child(self.set(t, host, old, set, &inks, false));
            }
        }
        let Some(layer) = &self.layer else {
            return root;
        };
        for (i, set) in layer.sets.iter().enumerate() {
            let current = i + 1 == layer.sets.len();
            root = root.child(self.set(t, host, layer, set, &inks, current));
        }
        if let (Some(_), Some(alpha), Some(set)) = (&self.back, &self.back_alpha, layer.sets.last())
        {
            root = root.child(self.back(t, host, set).live_opacity(alpha));
        }
        root
    }

    fn set<S: 'static>(
        &self,
        t: &Theme,
        host: Host<S>,
        layer: &Layer,
        set: &Set,
        inks: &Inks,
        current: bool,
    ) -> El {
        let p = set.place;
        let id = set.id;
        let frame = el()
            .key(format!("lyrics-page-set-{id}"))
            .absolute(p.x, p.y)
            .size(p.w, p.h)
            .live_offset(&set.slid)
            .live_opacity(&set.alpha);
        let frame = if current {
            frame
        } else {
            frame.inert().a11y_hidden()
        };
        let Some(words) = layer.body.words() else {
            return frame.child(self.notice(t, host, layer, &p));
        };
        let mut body = col().w(p.w).h(set.layout.total);
        let count = words
            .verses
            .iter()
            .filter(|v| !v.words.text.is_empty())
            .count();
        for n in set.built.clone() {
            let block = &set.layout.blocks[n];
            let lives = &set.lives[n];
            let content = match block.kind {
                Kind::Note => el().child(
                    text(featherplay_core::tr!(
                        "These lyrics aren't synced to the song."
                    ))
                    .font(crate::ui::font(13., 400.).lh(19.5))
                    .color(inks.second)
                    .absolute(0., 13.),
                ),
                Kind::Credit => el().child(
                    text(words.credit.as_str())
                        .font(crate::ui::font(12., 400.).lh(19.2))
                        .color(inks.second)
                        .absolute(0., 22.),
                ),
                Kind::Gap(i) => self.gap(t, host, layer, i, inks),
                Kind::Line(i) if words.verses[i].words.text.is_empty() => continue,
                Kind::Line(i) => self
                    .line(t, host, layer, set, n, i, inks)
                    .position_in_set(i + 1, count),
            };
            body = body.child(
                content
                    .key(key(id, block.kind))
                    .absolute(p.pads[0], block.y)
                    .size(p.inner(), block.h)
                    .live_offset(&lives.shift),
            );
        }
        if let Some(language) = words.language {
            body = body.lang(language);
        }
        let start = set.y as f32;
        let page = host.page;
        let list = (host.scroll)(&set.key)
            .clip_fade_linear(0., 44., 0., 72.)
            .on_mount(move |_: &mut S, tx| tx.scroll_to_instant(viewport(id), 0., start))
            .on_scroll_offset_state(move |s: &mut S, pos, tx| {
                let by_hand = matches!(pos.source, ScrollSource::Direct | ScrollSource::Momentum);
                if pos.source != ScrollSource::None {
                    page(s).scrolled(id, f64::from(pos.offset[1]), by_hand, tx);
                }
                tx.live_only();
            })
            .child(body);
        frame.child(col().size(p.w, p.h).child(list))
    }

    #[allow(clippy::too_many_arguments, reason = "one line of one set of one song")]
    fn line<S: 'static>(
        &self,
        t: &Theme,
        host: Host<S>,
        layer: &Layer,
        set: &Set,
        n: usize,
        i: usize,
        inks: &Inks,
    ) -> El {
        let Some(words) = layer.body.words() else {
            return el();
        };
        let verse = &words.verses[i];
        let block = &set.layout.blocks[n];
        let lives = &set.lives[n];
        let width = set.place.inner();
        let right = verse.script == song::Script::Right;
        let colour = if self.reduced { COLOUR_REDUCED } else { COLOUR };
        let on = layer.lit.lines.contains(&i);
        let mut group = el()
            .size(width, block.h)
            .origin(f32::from(right), 0.5)
            .live_scale(lives.scale.smooth_with(GROW));
        for pool in set.pools.iter().filter(|p| p.line == i) {
            group = group.child(pool.view(t.dark));
        }
        let rows = &block.words;
        let size = [width, rows.height];
        let style = song::face(rows.size, words.timed, verse.script);
        for (r, range) in rows.list.iter().enumerate() {
            let value = &verse.words.text[range.clone()];
            let letters = word::row(value, style, size, right).a11y_hidden();
            let ink = lives.ink[r].smooth_with(colour);
            let own = letters.clone().color(inks.ahead).live_text_color(ink);
            let own = if words.timed {
                own.group_color(inks.voice)
            } else {
                own
            };
            let mut line = el()
                .absolute(0., rows.y + rows.height * r as f32)
                .size(width, rows.height)
                .child(word::own(own, rows.size, size, right, &lives.rest[r]));
            if on && let Some(run) = set.runs.iter().find(|x| x.line == i && x.row == r) {
                line = line.child(run.view(letters, rows.height, inks.voice));
            }
            group = group.child(line);
        }
        let added = |rows: &Option<Rows>,
                     flow: &Option<song::Flow>,
                     face: fn(f32) -> rune::TextStyle,
                     live: &Live<Color>| {
            let (Some(rows), Some(flow)) = (rows, flow) else {
                return Vec::new();
            };
            let row = |(r, range): (usize, &std::ops::Range<usize>)| {
                word::row(
                    &flow.text[range.clone()],
                    face(rows.size),
                    [width, rows.height],
                    false,
                )
                .align(if right {
                    rune::Align::End
                } else {
                    rune::Align::Start
                })
                .absolute(0., rows.y + rows.height * r as f32)
                .color(inks.second)
                .live_text_color(live.smooth_with(colour))
                .a11y_hidden()
            };
            rows.list.iter().enumerate().map(row).collect()
        };
        let [first, second] = &lives.second;
        for row in added(&block.romanized, &verse.romanized, song::romanized, first) {
            group = group.child(row);
        }
        for row in added(
            &block.translated,
            &verse.translated,
            song::translated,
            second,
        ) {
            group = group.child(row);
        }
        if !words.timed {
            return el()
                .role("text")
                .label(verse.words.text.as_str())
                .child(group);
        }
        let mut label = verse.words.text.clone();
        if let Some(flow) = verse
            .translated
            .as_ref()
            .filter(|_| block.translated.is_some())
        {
            label = format!("{label}. {}", flow.text);
        }
        // Tab reaches one line, the arrows the others.
        let stop = self.stop.or(layer.lit.lead).unwrap_or(0);
        let shown = |i| {
            set.layout
                .find(Kind::Line(i))
                .is_some_and(|n| set.built.contains(&n))
        };
        let first = set.layout.blocks[set.built.clone()]
            .iter()
            .find_map(|b| match b.kind {
                Kind::Line(i) => Some(i),
                _ => None,
            });
        let stop = if shown(stop) { Some(stop) } else { first };
        let line = self
            .target(t, host, Kind::Line(i), &label)
            .tab_index(if stop == Some(i) { 0 } else { -1 })
            .hover_group()
            .child(group);
        if on {
            line.current(rune::Current::True)
        } else {
            line
        }
    }

    /// A line or a gap that goes to its place in the song.
    fn target<S: 'static>(&self, t: &Theme, host: Host<S>, kind: Kind, label: &str) -> El {
        el().role("button")
            .label(label)
            .focusable(true)
            .press_on_return()
            .radius(8.)
            .focus_ring(2., 2., t.accent)
            .on_press(move |s: &mut S, tx: &mut Tx| {
                if let Some(ms) = (host.page)(s).press(kind) {
                    (host.seek)(s, ms, tx);
                    tx.request_poll();
                }
            })
            .on_key(move |s: &mut S, e, tx| (host.page)(s).walk(kind, e, tx))
    }

    fn gap<S: 'static>(
        &self,
        t: &Theme,
        host: Host<S>,
        layer: &Layer,
        i: usize,
        inks: &Inks,
    ) -> El {
        let label = featherplay_core::tr!("Instrumental. Go to the next line");
        let on = layer.lit.gap == Some(i);
        let mut dots = row().h_full().center_y().gap(10.);
        for live in &layer.dots {
            let dot = el().size(9., 9.).radius(4.5).fill(inks.voice);
            dots = dots.child(if on {
                dot.live_opacity(live)
            } else {
                dot.opacity(0.34)
            });
        }
        self.target(t, host, Kind::Gap(i), label)
            .tab_index(-1)
            .child(dots)
    }

    /// What stands where there are no words.
    fn notice<S: 'static>(&self, t: &Theme, host: Host<S>, layer: &Layer, p: &Place) -> El {
        use featherplay_core::tr;
        let look = Look::new(t);
        let width = p.inner();
        let top = p.h * 0.3;
        let (title, more) = match &layer.body {
            Body::Failed(_) => (
                tr!("Couldn't load lyrics"),
                Some(tr!(
                    "The song plays on. Your connection may have dropped for a moment."
                )),
            ),
            Body::Missing(_) => (tr!("No lyrics for this song"), None),
            Body::Looking(_) | Body::Words(_) => {
                let bars = [0.72, 0.88, 0.54, 0.8, 0.63]
                    .map(|share| el().size(width * share, 15.).radius(5.).fill(look.tone));
                return bars
                    .into_iter()
                    .fold(col().absolute(p.pads[0], top).gap(24.), El::child)
                    .role("status")
                    .label(tr!("Finding lyrics…"))
                    .live_opacity(&layer.bars.1);
            }
        };
        let mut notice = col()
            .absolute(p.pads[0], top)
            .w(width)
            .items_start()
            .gap(5.)
            .child(
                text(title)
                    .font(
                        rune::TextStyle::new(20., 700.)
                            .family(rune::Family::Named("Manrope"))
                            .lh(26.),
                    )
                    .color(look.light.ink),
            );
        if let Some(more) = more {
            notice = notice
                .child(
                    text(more)
                        .font(crate::ui::font(14., 400.).lh(20.))
                        .color(look.light.ink2)
                        .wrap()
                        .max_w(290.),
                )
                .child(
                    crate::ui::button(t, "lyrics-page-retry", tr!("Try again"), true)
                        .mt(9.)
                        .on_press(move |s: &mut S, tx: &mut Tx| (host.retry)(s, tx)),
                );
        }
        notice
    }

    fn back<S: 'static>(&self, t: &Theme, host: Host<S>, set: &Set) -> El {
        let look = Look::new(t);
        let p = set.place;
        let up = self.away.is_some_and(|a| a.up);
        let label = featherplay_core::tr!("Back to the line");
        let turn = if up {
            -std::f32::consts::FRAC_PI_2
        } else {
            std::f32::consts::FRAC_PI_2
        };
        let arrow = crate::ui::Icon::Forward
            .element(16., look.on_solid)
            .rotate(turn);
        crate::ui::target(t, "lyrics-page-back", label)
            .absolute(p.x + p.pads[0], p.y + p.h - 16. - 36.)
            .h(36.)
            .pl(12.)
            .pr(16.)
            .gap(6.)
            .radius(18.)
            .fill(look.solid)
            .box_shadow(rune::Shadow {
                y: 4.,
                blur: 16.,
                color: Color::BLACK.alpha(0.27),
                ..rune::Shadow::default()
            })
            .child(arrow)
            .child(
                text(label)
                    .font(crate::ui::font(13., 600.).lh(20.))
                    .color(look.on_solid),
            )
            .on_press(move |s: &mut S, tx: &mut Tx| {
                (host.page)(s).follow();
                tx.request_poll();
            })
    }
}

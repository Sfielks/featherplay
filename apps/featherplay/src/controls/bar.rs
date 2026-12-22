//! Layout of the floating transport. The right edge is fixed. The clocks and
//! transport slide left together only when centring them would hit the tools.

use featherplay_controller::controller::{Action, SpeakerOutput};
use featherplay_core::model::{LikeStatus, RepeatMode, VideoType};
use featherplay_core::tr;
use featherplay_ytm::{ArtistSummary, HomeItem};
use rune::{Color, Cx, El, el, row};

use super::{artists, dislike_action, like_action, next_repeat, panels, sliders, visualizer};
use crate::ui::{Icon, Theme, face, font, hit, meta, motion, play_button, target, title};
use crate::{State, art, lyrics};

const BUTTON: f32 = 36.;
pub(super) const VOLUME_FIXED: f32 = BUTTON + 4. + 12.;
const TRANSPORT: f32 = 4. * BUTTON + 48. + 4. * 12.;
const END: f32 = (88. - BUTTON) / 2.;

struct Layout {
    tools: f32,
    stacked: bool,
    mini: bool,
    output_below: bool,
    mini_below: bool,
    volume_width: f32,
    speed: bool,
    timer: Option<Pill>,
    output: Option<Pill>,
    middle: f32,
    width: f32,
    gap: f32,
}

impl Layout {
    fn new(s: &State, width: f32, lane: f32) -> Self {
        let mini = !crate::desktop::can_hide(s);
        let slots = 3
            + usize::from(mini)
            + usize::from(s.settings.lyrics)
            + usize::from(s.settings.sleep_timer);
        let altered_speed = s.settings.playback_speed != 100 && !crate::rooms::following(s);
        // Keep all enabled actions reachable down to the narrowest window.
        let buttons = slots as f32 * 40.;
        // Five or more leave no room for the volume slider there. Its button
        // stays, and so do the wheel over the bar and the keys.
        let tight = slots > 4 && width < 496.;
        // With all six actions visible, shorten the second row just enough
        // to keep a clickable artist beside the cover at a large zoom. With
        // few of them that row is the longer one, and shrinks for the cover.
        let volume_width = if tight {
            0.
        } else if slots > 5 {
            (width - 512.).clamp(64., 88.)
        } else {
            (width - 392.).clamp(64., 88.)
        };
        let volume = if tight {
            BUTTON
        } else {
            VOLUME_FIXED + volume_width
        };
        let inline = buttons + volume + 40.;
        let speed = altered_speed && width >= END + inline + 464. + 64.;
        let mut inline = inline + if speed { 64. } else { 0. };
        let stacked = width < END + inline + 464.;
        // Grow chips leftward only while the title and clocks retain their room.
        let mut fit = |text: String| {
            let w = measured(&text, 12., 600.).min(140.) + 43.;
            let extra = w - BUTTON;
            if width - lane - END - inline - extra < 512. {
                return None;
            }
            inline += extra;
            Some(Pill { text, w })
        };
        let output = match s.controls.speakers.as_ref().map(|state| &state.output) {
            Some(SpeakerOutput::Playing { name, .. }) => fit(name.clone()),
            _ => None,
        };
        let timer = s
            .controls
            .sleep
            .filter(|_| s.settings.sleep_timer)
            .and_then(|timer| {
                fit(panels::remaining(s, timer)).or_else(|| {
                    if timer.fading {
                        None
                    } else {
                        fit(tr!("{} min", timer.minutes))
                    }
                })
            });
        // Six buttons across would push the transport into the cover at
        // maximum zoom. Put Play on beside the volume on the second row.
        let output_below = stacked && (slots > 5 || tight);
        let mini_below = tight && mini;
        let tools = if stacked {
            let moved = 40. * (usize::from(output_below) + usize::from(mini_below)) as f32;
            width - 12. - (buttons - 4. - moved).max(volume + 40. + moved)
        } else {
            width - END - inline
        };
        let limit = tools - 12. - lane;
        let gap = if limit < 380. { 2. } else { 12. };
        let min = TRANSPORT - 4. * (12. - gap);
        let center = if lane > 0. {
            280.
        } else {
            (width - 2. * (width - tools + 2.))
                .clamp(320., 600.)
                .min(limit - 180.)
                .max(if stacked { min } else { 280. })
        };
        let middle = ((width - center) / 2.).min(limit - center);
        Self {
            tools,
            stacked,
            mini,
            output_below,
            mini_below,
            volume_width,
            speed,
            timer,
            output,
            middle,
            width: center,
            gap,
        }
    }
}

struct Pill {
    text: String,
    w: f32,
}

impl Pill {
    fn view(&self, t: &Theme, id: &str, label: &str, glyph: Icon) -> El {
        hit(t, id, label)
            .size(self.w, 28.)
            .radius(14.)
            .fill(t.selected())
            .px(10.)
            .gap(6.)
            .a11y_selected(true)
            .help(t.tooltip(&self.text))
            .child(glyph.element(15., t.accent))
            .child(title(t, &self.text, 12.).shrink().min_w(0.))
    }
}

pub(crate) fn measured(text: &str, size: f32, weight: f32) -> f32 {
    rune::text::measure(text, &[], font(size, weight), None)
        .0
        .ceil()
}

fn current(s: &State, t: &Theme, layout: &Layout) -> El {
    const TEXT_X: f32 = 76.;
    const END_PAD: f32 = 12.;
    let max_width = (layout.middle - 12.).max(88.);
    let Some(track) = s.current() else {
        return el()
            .size(max_width, 72.)
            .child(
                el().absolute(8., 8.)
                    .size(56., 56.)
                    .radius(10.)
                    .fill(t.hover.alpha(0.065))
                    .center()
                    .child(Icon::Note.element(22., t.dim.alpha(0.55))),
            )
            .child(
                title(t, &s.tr("Nothing playing"), 14.)
                    .absolute(TEXT_X, 16.)
                    .color(t.dim.alpha(0.85))
                    .w(max_width - TEXT_X - END_PAD),
            );
    };
    let name = track.display_title();
    let speaker = match s.controls.speakers.as_ref().map(|state| &state.output) {
        Some(SpeakerOutput::Playing { name, .. } | SpeakerOutput::Connecting { name, .. })
            if layout.output.is_none() =>
        {
            Some(name)
        }
        _ => None,
    };
    let by = speaker.cloned().unwrap_or_else(|| artists(track));
    let text_w = measured(&name, 14., 600.).max(measured(&by, 12., 400.));
    let target_w = (100. + text_w).max(222.).min(max_width);
    // The title and credit share the highlighted target, even when the
    // narrower transport row leaves spare space above the seek slider.
    let available = target_w - TEXT_X - END_PAD;
    let label = tr!("Now playing: {}", name);
    let arrow = if s.page.is_stage() {
        Icon::Down
    } else {
        Icon::Up
    };
    let mut group = hit(t, "bar-current", &label)
        .size(target_w, 72.)
        .radius(12.)
        .description(&by)
        .help(format!("{name}\n{by}"))
        .hover_group_pointer()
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
    if available >= 32.
        && track.video_type != VideoType::Episode
        && !t.high_contrast
        && crate::art::accent(s).is_some()
    {
        group = group.child(
            el().absolute(34., 18.)
                .size(36., 36.)
                .radius(18.)
                .fill(Color::srgb(0x171719))
                .border(1., Color::srgb(0x38383c))
                .center()
                .child(
                    el().size(30., 30.)
                        .radius(15.)
                        .border(1., Color::srgb(0x303033)),
                ),
        );
    }
    group = group
        .child(super::cover::view(s, track).absolute(8., 8.))
        .child(
            el().absolute(8., 8.)
                .size(56., 56.)
                .radius(10.)
                .center()
                .fill(Color::BLACK.alpha(0.42))
                .group_opacity(0., 1.)
                .group_motion(motion::HOVER, motion::HOVER)
                .child(arrow.element(20., Color::WHITE)),
        );
    if available < 32. {
        return group;
    }
    let artist = meta(t, &by).max_w(available);
    let artist = if speaker.is_none()
        && let [a] = track.artists.as_slice()
        && let Some(id) = &a.id
    {
        let summary = ArtistSummary {
            id: id.clone(),
            name: a.name.clone(),
            thumbnail: None,
        };
        hit(t, "bar-artist", &by)
            .max_w(available)
            .help(t.tooltip(&by))
            .hover_group_pointer()
            .h(18.)
            .child(artist.group_color(t.text))
            .child(
                el().absolute(0., 17.)
                    .w_full()
                    .h(1.)
                    .fill(t.text)
                    .group_opacity(0., 1.),
            )
            .on_press(move |s: &mut State| s.open_item(HomeItem::Artist(summary.clone())))
    } else {
        artist
    };
    group
        .child(title(t, &name, 14.).absolute(TEXT_X, 16.).w(available))
        .child(artist.absolute(TEXT_X, 39.))
}

pub(crate) fn button(t: &Theme, id: &str, label: &str, icon: Icon, active: bool) -> El {
    let bright = active || matches!(icon, Icon::Previous | Icon::Next | Icon::Unlike);
    let ink = if bright { t.text } else { t.dim };
    let glyph = match icon {
        Icon::Unlike => {
            const POP: &[rune::Beat] = &[
                rune::Beat::new(0.).scale(0.8),
                rune::Beat::new(0.24).scale(1.).easing(motion::EASE_OUT),
            ];
            icon.element(20., ink)
                .key("liked-heart")
                .sequence(rune::Sequence::new(POP).release())
        }
        Icon::Dislike if active => {
            static FILLED: rune::Icon = rune::Icon {
                name: "bar-disliked",
                view: 24.,
                body: r#"<path fill="currentColor" d="M7.4 3.55 H16.1 V14.45 H15.9 C15.75 14.55 15.65 14.7 15.55 14.85 L12.85 20 C12.6 20.35 12.3 20.45 12 20.45 C9.9 20.45 8.45 18.3 8.8 16.1 L9.15 14.45 H5.9 C4.2 14.45 3 12.95 3.33 11.2 L4.67 5.7 C5 4.4 6.1 3.55 7.4 3.55 Z M17.1 3.55 H18.6 C19.9 3.55 20.95 4.6 20.95 5.9 V12.1 C20.95 13.4 19.9 14.45 18.6 14.45 H17.1 Z"/>"#,
            };
            rune::icon(&FILLED, 20.).color(ink)
        }
        _ => icon.element(20., ink).group_color(t.text),
    };
    let base = face(
        t,
        target(t, id, label),
        18.,
        0.96,
        (t.hover, t.overlay(0.2, 0.169)),
    )
    .size(BUTTON, BUTTON)
    .help(t.tooltip(label));
    if icon == Icon::Dislike {
        base.a11y_selected(active).child(glyph)
    } else if active {
        base.fill(t.selected()).a11y_selected(true).child(glyph)
    } else {
        base.child(glyph)
    }
}

fn inactive(t: &Theme, icon: Icon) -> El {
    let ink = if matches!(icon, Icon::Previous | Icon::Next) {
        t.text
    } else {
        t.dim
    };
    el().size(BUTTON, BUTTON)
        .center()
        .a11y_hidden()
        .child(icon.element(20., ink.alpha(0.4)))
}

fn transport(s: &State, t: &Theme, layout: &Layout, moving: bool) -> El {
    let controls = row().size(layout.width, 48.).center().gap(layout.gap);
    let restricted = crate::rooms::controls_hidden(s);
    let Some(p) = s.player.as_deref().filter(|p| p.current.is_some()) else {
        let play = el()
            .size(48., 48.)
            .radius(24.)
            .center()
            .fill(t.selected())
            .child(Icon::Play.element(24., t.text.alpha(0.4)));
        return if restricted {
            controls.child(play)
        } else {
            controls
                .child(inactive(t, Icon::Shuffle))
                .child(inactive(t, Icon::Previous))
                .child(play)
                .child(inactive(t, Icon::Next))
                .child(inactive(t, Icon::Repeat))
        };
    };
    let label = s.tr(if p.playing { "Pause" } else { "Play" });
    let play = play_button(t, "play", &label, 48., Some(p.playing), moving)
        .help(t.tooltip(&label))
        .on_press(|s: &mut State| {
            s.send(Action::Toggle);
        });
    if restricted {
        return controls.child(play);
    }
    let next = next_repeat(p.repeat);
    let (repeat, repeat_icon) = match p.repeat {
        RepeatMode::Off => ("Repeat off", Icon::Repeat),
        RepeatMode::All => ("Repeat all", Icon::Repeat),
        RepeatMode::One => ("Repeat one", Icon::RepeatOne),
    };
    let shuffle = p.shuffle;
    controls
        .child(
            button(
                t,
                "shuffle",
                &s.tr(if shuffle { "Shuffle on" } else { "Shuffle off" }),
                Icon::Shuffle,
                shuffle,
            )
            .on_press(move |s: &mut State| {
                s.send(Action::SetShuffle(!shuffle));
            }),
        )
        .child(
            button(t, "previous", &s.tr("Previous"), Icon::Previous, false).on_press(
                |s: &mut State| {
                    s.send(Action::Previous);
                },
            ),
        )
        .child(play)
        .child(
            button(t, "next", &s.tr("Next"), Icon::Next, false).on_press(|s: &mut State| {
                s.send(Action::Next);
            }),
        )
        .child(
            button(
                t,
                "repeat",
                &s.tr(repeat),
                repeat_icon,
                p.repeat != RepeatMode::Off,
            )
            .on_press(move |s: &mut State| {
                s.send(Action::SetRepeat(next));
            }),
        )
}

fn tools(s: &State, t: &Theme, rail: Color, layout: &Layout) -> El {
    let mut tools = row().center_y().gap(4.);
    if layout.speed {
        let speed = panels::speed_label(s.settings.playback_speed);
        let label = tr!("Playback speed, {}", speed);
        tools = tools.child(
            hit(t, "bar-speed", &label)
                .size(60., 28.)
                .center()
                .radius(14.)
                .fill(t.hover)
                .help(t.tooltip(&label))
                .child(title(t, &speed, 12.))
                .on_press(|s: &mut State| s.controls.panel = Some(panels::Panel::Speed)),
        );
    }
    let mut tail = row().center_y().gap(4.);
    if layout.mini {
        let label = s.tr("Mini player");
        let mini = button(t, "bar-mini", &label, Icon::MiniPlayer, false)
            .description(s.tr("Opens or closes the mini player"))
            .help(t.tooltip(&format!("{label}\nCtrl+M")))
            .on_press(crate::mini::toggle);
        if layout.mini_below {
            tail = tail.child(mini);
        } else {
            tools = tools.child(mini);
        }
    }
    if s.settings.sleep_timer {
        let label = s
            .controls
            .sleep
            .map_or_else(|| s.tr("Sleep timer"), |timer| panels::remaining(s, timer));
        let timer = match &layout.timer {
            Some(pill) => pill.view(t, "sleep", &label, Icon::Timer),
            None => button(t, "sleep", &label, Icon::Timer, s.controls.sleep.is_some()),
        };
        tools = tools
            .child(timer.on_press(|s: &mut State| s.controls.panel = Some(panels::Panel::Sleep)));
    }
    if s.settings.lyrics {
        let visible = crate::lyrics::showing(s);
        let label = s.tr(if visible {
            "Hide lyrics"
        } else {
            "Show lyrics"
        });
        tools = tools.child(if visible || s.current().is_some() {
            button(t, "bar-lyrics", &label, Icon::Lyrics, visible).on_press(lyrics::toggle)
        } else {
            inactive(t, Icon::Lyrics)
        });
    }
    if let Some(track) = s.current() {
        let disliked = track.like == LikeStatus::Dislike;
        let liked = track.like == LikeStatus::Like;
        let label = s.tr(if disliked {
            "Remove dislike"
        } else {
            "Not for me"
        });
        let dislike = button(t, "bar-dislike", &label, Icon::Dislike, disliked);
        let label = s.tr(if liked { "Remove like" } else { "Like" });
        let like = button(
            t,
            "like",
            &label,
            if liked { Icon::Unlike } else { Icon::Like },
            false,
        );
        tools = tools
            .child(dislike_action(s, track, dislike))
            .child(like_action(s, track, like.a11y_selected(liked)));
    } else {
        tools = tools
            .child(inactive(t, Icon::Dislike))
            .child(inactive(t, Icon::Like));
    }
    let remote = s
        .controls
        .speakers
        .as_ref()
        .and_then(|state| panels::active(&state.output))
        .is_some();
    let label = s.tr("Play on");
    let output = match &layout.output {
        Some(pill) => pill.view(t, "play-on", &label, Icon::Outputs),
        None => button(t, "play-on", &label, Icon::Outputs, remote),
    };
    let output = output.on_press(panels::play_on);
    if layout.output_below {
        tail = tail.child(output);
    } else {
        tools = tools.child(output);
    }
    let label = s.tr(if s.queue_visible() {
        "Close Up next"
    } else {
        "Up next"
    });
    let tail = tail
        .child(sliders::volume(s, t, rail, layout.volume_width))
        .child(
            button(t, "queue", &label, Icon::Queue, s.queue_visible())
                .on_press(State::toggle_queue),
        );
    let group = if layout.stacked {
        rune::col().items_end()
    } else {
        row().center_y()
    };
    group.gap(4.).child(tools).child(tail)
}

pub(crate) fn bar(s: &State, cx: &Cx<State>, width: f32) -> El {
    let mut paint = s.theme;
    let mut rail = if paint.high_contrast {
        paint.border
    } else {
        paint.overlay(0.149, 0.122)
    };
    let t = &s.theme;
    let width = width - 20.;
    let (reserved, scope) = visualizer::view(s, cx, width, 24.);
    let layout = Layout::new(s, width, reserved);
    let mut bar = el()
        .key("player-bar")
        .size(width, 88.)
        .radius(20.)
        .fill(t.panel)
        .border(1., t.border)
        .hit();
    bar = crate::wheel::bounded(bar, sliders::wheel);
    bar = bar.shadow(
        4.,
        14.,
        Color::BLACK.alpha(if t.dark { 0.25 } else { 0.11 }),
    );
    #[cfg(all(test, feature = "probe"))]
    let clear = crate::probe::glass::fault() == crate::probe::glass::Fault::ClearBar;
    #[cfg(not(all(test, feature = "probe")))]
    let clear = false;
    if clear {
        bar = bar.fill(t.panel.alpha(0.5));
    } else if !t.themed
        && let Some(field) = art::current_field(s)
    {
        // Follow the same slice of the window-sized field on every page.
        // Clip the artwork alone so tips and popups can leave the bar.
        let (w, h) = cx.window_size();
        let tone = if t.dark {
            Color::BLACK.alpha(0.3)
        } else {
            Color::WHITE.alpha(0.5)
        };
        let layer = || el().absolute(0., 0.).size(width, 88.);
        bar = bar.child(
            layer()
                .key("bar-field")
                .clip_rounded(20.)
                .child(field.slice(w, h, 10., h - 98.))
                .child(
                    layer()
                        .fill(tone)
                        .radius(20.)
                        .border(1., t.overlay(0.09, 0.129)),
                ),
        );
        let [_, a, b, _] = field.mean.to_oklab();
        let tint = |light, k| Color::from_oklab_mapped([light, a * k, b * k, 1.]);
        paint.panel = field.mean.mix(tone.alpha(1.), tone.a);
        if t.dark {
            paint.dim = tint(0.75, 0.35);
            rail = tint(0.58, 0.35);
        } else {
            paint.text = tint(0.16, 0.6);
            paint.dim = tint(0.385, 0.9);
            rail = tint(0.48, 0.9);
        }
    } else if !t.high_contrast
        && let Some((base, rgb)) = art::playing_colours(s)
    {
        // Use the two cover colours already decoded by the artwork worker.
        // On this surface the rail and secondary ink need more contrast.
        let (light, chroma) = if t.dark { (0.19, 0.035) } else { (0.95, 0.018) };
        let edge = Theme::tone(base, light, chroma);
        let center = Theme::tone(Color::srgb(rgb), light, chroma);
        let ground = edge.mix(center, 0.5);
        paint.panel = ground;
        paint.dim = Theme::tone(ground, if t.dark { 0.75 } else { 0.37 }, 0.022);
        rail = Theme::tone(ground, if t.dark { 0.55 } else { 0.47 }, 0.022);
        paint.accent = t.playback;
        bar = bar
            .linear_gradient(
                std::f32::consts::FRAC_PI_2,
                [(0., edge), (0.5, center), (1., edge)],
            )
            .border(1., t.hover.alpha(if t.dark { 0.09 } else { 0.129 }));
    }
    let t = &paint;
    if let Some(scope) = scope {
        let scope = scope.key("bar-visualizer");
        bar = bar.child(if reserved > 0. {
            scope.absolute(layout.tools - reserved - 12., 16.)
        } else {
            scope
        });
    }
    // The cover field can arrive between pointer down and release. Keep
    // input paths stable when decoration or a stage layer mounts ahead.
    bar = bar
        .child(current(s, t, &layout).absolute(8., 8.))
        .child(
            transport(s, t, &layout, !cx.is_reduced_motion())
                .key("bar-transport")
                .absolute(layout.middle, 8.),
        )
        .child(
            tools(s, t, rail, &layout)
                .key("bar-tools")
                .absolute(layout.tools, if layout.stacked { 6. } else { END }),
        )
        .child(
            sliders::position(s, t, rail, layout.width, !cx.is_reduced_motion())
                .key("bar-position")
                .absolute(layout.middle, 60.),
        );
    if let Some(panel) = s.controls.panel {
        bar = bar.child(panels::popup(s, panel));
    }
    row().key("bar-slot").w_full().h(98.).px(10.).child(bar)
}

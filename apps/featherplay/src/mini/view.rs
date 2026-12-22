use featherplay_core::{i18n, model::LikeStatus, text::plain};
use rune::{Beat, Curve, Easing, El, Family, LoopSpec, Sequence, TextStyle, col, el, row, text};

use super::{Command, Frame, Seek, Stage, Target, panel_key};
use crate::controls::transport_button;
use crate::ui::{
    Icon, Theme, button, face, hit, line, motion, muted, plain_scroll as scroll, play_button,
    target, title,
};

pub(super) fn tr(message: &'static str) -> &'static str {
    i18n::text("", message)
}

const STAGE_HEIGHT: f32 = 202.;
const LINE_ANCHOR: f32 = STAGE_HEIGHT * 0.34;

// Window fades are platform-specific. Keep the two entrances on Rune's
// presentation clock so a paused player needs no polling or view rebuilds.
const CHROME: &[Beat] = &[
    Beat::new(0.).translate(0., 4.).opacity(0.),
    Beat::new(0.18).easing(motion::EASE_OUT),
];
const LYRICS: &[Beat] = &[
    Beat::new(0.).translate(0., 8.).opacity(0.),
    Beat::new(0.2).easing(motion::EASE_OUT),
];
const FADE: &[Beat] = &[
    Beat::new(0.).opacity(0.),
    Beat::new(0.12).easing(motion::EASE_OUT),
];

fn enter(layer: El, moving: bool, frames: &'static [Beat], delay: f64) -> El {
    if moving {
        layer.sequence(Sequence::new(frames).delay(delay))
    } else {
        layer.looping(LoopSpec::sequence(Sequence::new(FADE)).essential(true))
    }
}

impl Frame {
    pub(super) fn cover_size(&self) -> f32 {
        if self.stage.is_some() { 44. } else { 64. }
    }

    pub(super) fn render<T: Target>(
        &self,
        width: f32,
        cover: Option<El>,
        preview: &Seek,
        moving: bool,
    ) -> El {
        let t = &self.theme;
        let size = self.cover_size();
        let cover = cover
            .unwrap_or_else(|| {
                el().size(size, size)
                    .fill(t.raised)
                    .center()
                    .child(Icon::NowPlaying.element(size * 0.55, t.dim))
            })
            .radius(10.);
        let mut panel = col()
            .key("mini-player")
            .size(width, self.size().1)
            .fill(t.panel)
            .radius(8.)
            .border(1., t.border)
            .on_key(panel_key::<T>);
        if self.pinned {
            panel = panel.hit().window_drag_only();
        }
        let (tools, tools_width) = self.tools::<T>();
        let controls = self.controls::<T>(moving);
        let seek = self.seek::<T>(width, preview);
        let chrome = enter(
            col().key("mini-chrome").size(width, self.size().1),
            moving,
            CHROME,
            0.,
        );
        if let Some(stage) = &self.stage {
            // A cached song can replace another without a loading state.
            // Keep the stage mounted for time updates and same-song repeats.
            let track = self.id().map_or("", |id| id.0.as_str());
            let lyrics = col()
                .key("mini-stage")
                .absolute(0., 40.)
                .size(width, STAGE_HEIGHT)
                .px(12.)
                .child(stage.content::<T>(t, moving, track));
            let delay = if self.defer_stage { 0.06 } else { 0. };
            let header = row()
                .size(width - 26., 28.)
                .absolute(16., 8.)
                .center_y()
                .gap(8.)
                .child(
                    line(tr(stage.header()), 12., 600., t.dim)
                        .grow(1.)
                        .min_w(0.),
                )
                .child(tools);
            let footer = row()
                .size(width - 23., 44.)
                .absolute(16., 272.)
                .center_y()
                .child(cover)
                .child(el().w(10.))
                .child(self.metadata())
                .child(el().w(8.))
                .child(controls);
            return panel.child(enter(lyrics, moving, LYRICS, delay)).child(
                chrome
                    .child(header)
                    .child(footer)
                    .child(seek.absolute(16., 248.)),
            );
        }
        let tools_x = width - 8. - tools_width;
        panel.child(
            chrome
                .child(
                    row()
                        .absolute(12., 12.)
                        .size((tools_x - 20.).max(0.), 64.)
                        .gap(12.)
                        .center_y()
                        .child(cover)
                        .child(self.metadata()),
                )
                .child(tools.absolute(tools_x, 6.))
                .child(
                    row()
                        .absolute(0., 114.)
                        .size(width, 44.)
                        .center()
                        .child(controls),
                )
                .child(seek.absolute(12., 82.)),
        )
    }

    fn metadata(&self) -> El {
        let t = &self.theme;
        let expanded = self.stage.is_some();
        let group = col()
            .grow(1.)
            .min_w(0.)
            .shrink()
            .gap(if expanded { 1. } else { 2. });
        let Some(track) = &self.track else {
            return group.child(line(tr("Nothing playing"), 14., 600., t.dim));
        };
        let name = track.display_title();
        let by = track
            .artists
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let size = if expanded { 14.5 } else { 16. };
        let name = plain(&name);
        let name_label = text(name.as_ref())
            .font(
                TextStyle::new(size, 700.)
                    .family(Family::Named("Manrope"))
                    .lh(size * 1.25)
                    .tracking(size * if expanded { -0.015 } else { -0.02 }),
            )
            .color(t.text)
            .help_when_truncated(name.as_ref());
        let group = group.child(if expanded {
            name_label.truncate()
        } else {
            name_label.wrap_anywhere().max_lines(2)
        });
        if by.is_empty() {
            group
        } else {
            let by = plain(&by);
            group.child(line(&by, 12., 400., t.dim).help_when_truncated(by.as_ref()))
        }
    }

    fn tools<T: Target>(&self) -> (El, f32) {
        let t = &self.theme;
        let expanded = self.stage.is_some();
        let gap = if expanded { 4. } else { 2. };
        let count = 2. + f32::from(self.offered) + f32::from(self.pinned);
        let width = count * 28. + (count - 1.) * gap;
        let mut group = row().size(width, 28.).gap(gap).center_y();
        let tool = |key, label, icon: Icon, active, command| {
            let label = tr(label);
            let base = target(t, key, label);
            let base = if active {
                base.fill(t.selected()).a11y_selected(true)
            } else {
                base
            };
            let ink = if active { t.text } else { t.dim };
            let glyph = if icon == Icon::Lyrics {
                static LYRICS_ICON: rune::Icon = rune::Icon {
                    name: "mini-lyrics",
                    view: 24.,
                    body: r#"<path fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" d="M6.5 4.5 H17.5 A2 2 0 0 1 19.5 6.5 V13.5 A2 2 0 0 1 17.5 15.5 H10.2 L6.5 19.5 V15.5 A2 2 0 0 1 4.5 13.5 V6.5 A2 2 0 0 1 6.5 4.5 Z M8.2 8.2 H15.8 M8.2 11.8 H13.2"/>"#,
                };
                rune::icon(&LYRICS_ICON, 16.).color(ink)
            } else {
                icon.element(16., ink)
            };
            face(t, base, 14., 0.96, (t.hover, t.overlay(0.2, 0.169)))
                .size(28., 28.)
                .help(t.tooltip(label))
                .child(glyph.group_color(t.text))
                .on_press(move |model: &mut T, tx: &mut rune::Tx| {
                    if active
                        && matches!(command, Command::Pin)
                        && tx.press_activation() == Some(rune::PressActivation::Activating)
                    {
                        model.issue(Command::Close);
                    } else {
                        model.issue(command);
                    }
                })
        };
        if self.offered {
            group = group.child(tool(
                "mini-lyrics",
                if expanded {
                    "Hide lyrics"
                } else {
                    "Show lyrics"
                },
                Icon::Lyrics,
                expanded,
                Command::Expand,
            ));
        }
        group = group
            .child(tool(
                "mini-open",
                "Open featherplay",
                Icon::Open,
                false,
                Command::Show,
            ))
            .child(tool(
                "mini-pin",
                if self.pinned { "Unpin" } else { "Keep on top" },
                Icon::Pin,
                self.pinned,
                Command::Pin,
            ));
        if self.pinned {
            group = group.child(tool(
                "mini-close",
                "Close",
                Icon::Close,
                false,
                Command::Close,
            ));
        }
        (group, width)
    }

    fn controls<T: Target>(&self, moving: bool) -> El {
        let t = &self.theme;
        let expanded = self.stage.is_some();
        let size = if expanded { 32. } else { 36. };
        let play_size = size + 8.;
        let empty = self.track.is_none();
        let liked = self
            .track
            .as_ref()
            .is_some_and(|t| t.like == LikeStatus::Like);
        let disliked = self
            .track
            .as_ref()
            .is_some_and(|t| t.like == LikeStatus::Dislike);
        let mut group = row().center_y().gap(if expanded { 4. } else { 20. }).child(
            transport_button(
                t,
                "mini-like",
                tr(if liked { "Remove like" } else { "Like" }),
                if liked { Icon::Unlike } else { Icon::Like },
                false,
            )
            .a11y_selected(liked)
            .size(size, size)
            .disabled(empty)
            .on_press(|m: &mut T| m.issue(Command::Rate(LikeStatus::Like))),
        );
        let mut playback = row().center_y().gap(if expanded { 2. } else { 8. });
        if !self.restricted {
            playback = playback.child(
                transport_button(t, "mini-prev", tr("Previous"), Icon::Previous, false)
                    .size(size, size)
                    .disabled(empty)
                    .on_press(|m: &mut T| m.issue(Command::Previous)),
            );
        }
        let label = tr(if self.playing { "Pause" } else { "Play" });
        playback = playback.child(
            play_button(
                t,
                "mini-play",
                label,
                play_size,
                (!empty).then_some(self.playing),
                moving,
            )
            .help(t.tooltip(label))
            .on_press(|m: &mut T| m.issue(Command::Toggle)),
        );
        if !self.restricted {
            playback = playback.child(
                transport_button(t, "mini-next", tr("Next"), Icon::Next, false)
                    .size(size, size)
                    .disabled(empty)
                    .on_press(|m: &mut T| m.issue(Command::Next)),
            );
        }
        group = group.child(playback);
        if !expanded {
            group = group.child(
                transport_button(
                    t,
                    "mini-dislike",
                    tr(if disliked {
                        "Remove dislike"
                    } else {
                        "Not for me"
                    }),
                    Icon::Dislike,
                    disliked,
                )
                .size(size, size)
                .disabled(empty)
                .on_press(|m: &mut T| m.issue(Command::Rate(LikeStatus::Dislike))),
            );
        }
        group
    }
}

impl Stage {
    fn header(&self) -> &'static str {
        if self.synced {
            "Synced lyrics"
        } else if !self.is_empty() {
            "Not synced"
        } else if self.status == "Finding lyrics…" {
            self.status
        } else {
            "Lyrics"
        }
    }

    pub(super) fn presentation(&self) -> (&'static str, Option<usize>) {
        (
            if self.is_empty() {
                self.status
            } else {
                self.header()
            },
            self.active,
        )
    }

    fn content<T: Target>(&self, t: &Theme, moving: bool, track: &str) -> El {
        let fade = Curve::tween(if moving { 0.2 } else { 0.12 }, motion::EASE_OUT);
        motion::crossfade(self.page::<T>(t, moving, track), fade)
    }

    fn page<T: Target>(&self, t: &Theme, moving: bool, track: &str) -> El {
        let stage = col()
            .key(format!("mini-content-{}-{track}", self.presentation().0))
            .w_full()
            .grow(1.)
            .min_h(0.)
            .gap(6.);
        if self.is_empty() {
            if self.status == "Finding lyrics…" {
                let mut bars = col().pt(12.).px(4.).gap(13.).a11y_hidden();
                for (i, width) in [268., 224., 248., 196., 172.].into_iter().enumerate() {
                    bars = bars.child(
                        el().size(width, if i == 0 { 18. } else { 14. })
                            .radius(5.)
                            .fill(t.selected()),
                    );
                }
                return stage.child(bars.sequence(Sequence::new(FADE).delay(0.15)));
            }
            let (action, label) = if self.status == "Couldn't load lyrics" {
                (Command::Retry, "Try again")
            } else {
                (Command::Expand, "Collapse to compact")
            };
            return stage
                .center()
                .child(title(t, tr(self.status), 15.).wrap())
                .child(
                    button(t, "mini-empty", tr(label), false)
                        .on_press(move |m: &mut T| m.issue(action)),
                );
        }
        let version = (
            self.version(moving),
            [t.text, t.dim, t.accent, t.hover],
            moving,
        );
        let rows = rune::memo("mini-rows", version, || self.lines::<T>(t, moving));
        let list = scroll("mini-lines")
            .w_full()
            .scroll_edge_fade(18.)
            .child(rows);
        if self.synced {
            stage.child(
                list.on_scroll_offset_state(|model: &mut T, pos, tx| {
                    use rune::ScrollSource;
                    if matches!(pos.source, ScrollSource::Direct | ScrollSource::Momentum) {
                        model.follow().hold(tx);
                    }
                    tx.live_only();
                })
                .on_unmount(|model: &mut T, tx| {
                    model.follow().resume(tx);
                    tx.live_only();
                }),
            )
        } else {
            stage.child(list).child(
                row()
                    .w_full()
                    .center_y()
                    .gap(6.)
                    .child(muted(t, tr("Scroll to read")).grow(1.).min_w(0.))
                    .child(
                        button(t, "mini-full", tr("Open in featherplay"), false)
                            .on_press(|m: &mut T| m.issue(Command::ShowLyrics)),
                    ),
            )
        }
    }

    fn lines<T: Target>(&self, t: &Theme, moving: bool) -> El {
        let mut list = col().w_full().gap(4.);
        if self.synced {
            list = list.pt(8.).pb(STAGE_HEIGHT / 2.);
        } else {
            list = list.px(4.).pt(8.).pb(12.);
        }
        // Keep stable parents for focus and scroll targets. A word boundary
        // invalidates only the group containing the current line.
        const GROUP: usize = 16;
        for start in (0..self.len()).step_by(GROUP) {
            let range = start..(start + GROUP).min(self.len());
            let focus = self.active.unwrap_or_default();
            let progress = range.contains(&focus).then(|| self.progress(moving));
            let version = (
                self.revision,
                self.synced,
                progress,
                focus >= range.end,
                moving,
                [t.text, t.dim, t.accent, t.hover],
            );
            list = list.child(rune::memo(format!("mini-group-{start}"), version, || {
                self.group::<T>(t, range, moving)
            }));
        }
        list
    }

    fn group<T: Target>(&self, t: &Theme, range: std::ops::Range<usize>, moving: bool) -> El {
        let mut list = col().w_full().gap(if self.synced { 4. } else { 6. });
        for i in range {
            let line = self.text(i);
            let active = self.active == Some(i);
            let style = if self.synced {
                TextStyle::new(17., 700.).lh(24.)
            } else {
                TextStyle::new(14., 600.).lh(20.)
            };
            let label = text(line)
                .wrap()
                .font(style.family(Family::Named("Manrope")))
                .color(if active || !self.synced || t.high_contrast {
                    t.text
                } else if self.active.is_some_and(|at| i < at) {
                    t.text.alpha(0.38)
                } else {
                    t.text.alpha(0.58)
                });
            let label = self.decorate(t, i, label, moving);
            if !self.synced {
                list = list.child(label);
                continue;
            }
            let zoom = if !active {
                0.86
            } else if moving && self.effects {
                1.01
            } else {
                1.
            };
            let label = label
                .origin(0., 0.5)
                .scale(zoom)
                .scale_motion(Curve::tween(0.4, Easing::cubic(0.42, 0., 0.18, 1.)));
            let label = motion::moves("line", label.shrink().min_w(0.));
            let mut item = hit(t, &format!("mini-line-{i}"), line)
                .w_full()
                .padding(4.)
                .a11y_selected(active)
                .child(label)
                .on_press(move |m: &mut T, tx: &mut rune::Tx| {
                    m.follow().resume(tx);
                    m.issue(Command::Line(i));
                });
            if i == self.active.unwrap_or_default() {
                // Centre a marker just below the row, so the sung line sits
                // a third of the way down and the first lines stay at the top.
                let key = format!("mini-follow-{i}-{}", self.revision);
                item = item.child(
                    el().key(&key)
                        .absolute(0., STAGE_HEIGHT * 0.5 - LINE_ANCHOR)
                        .w(1.)
                        .h_full()
                        .on_mount(move |model: &mut T, tx| {
                            model.follow().place(&key, tx);
                            tx.live_only();
                        }),
                );
            }
            list = list.child(item);
        }
        list
    }
}

#[cfg(all(test, feature = "probe"))]
mod tests {
    use super::*;

    #[test]
    fn mini_manual_scroll_holds_across_lines_then_resumes_while_paused() {
        use crate::mini::{EXPANDED, toggle, view};
        use rune::{AppSpec, Env, WheelEvent, tooling::HeadlessScopeGuard};

        let _scope = HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("still-lyrics", true).unwrap();
        s.settings.mini_lyrics = true;
        s.player.as_mut().unwrap().playing = false;
        s.position_ms = 44_780;
        toggle(&mut s);
        let spec = AppSpec {
            poll: Some(|s, _, tx| {
                crate::mini::poll_follow(s, tx);
                false
            }),
            ..AppSpec::without_init("mini", EXPANDED, |s, _| view(s, EXPANDED.0))
        };
        let mut rt = spec
            .with_state(s)
            .headless_runtime(EXPANDED, Env::new(true, 1.));
        rt.frame(0.);
        rt.settle_all();
        rt.frame(0.);
        let anchor = rt.find("mini-line-4").unwrap().1;
        let offset =
            |rt: &rune::Runtime<crate::State>| rt.scroll_offset_f64("mini-lines").unwrap().1;
        let (x, y) = rt.find("mini-lines").unwrap();
        let turn = || WheelEvent::new(0., -120.).precise(true).at(x, y);
        let start = offset(&rt);
        rt.wheel_event(turn());
        rt.frame(0.);
        rt.frame(0.25);
        let held = offset(&rt);
        assert!(held > start + 80., "scroll from {start} to {held}");
        rt.update(|s, _| s.position_ms = 49_870);
        rt.frame(0.);
        rt.frame(0.7);
        assert_eq!(offset(&rt), held, "a line change interrupted reading");
        rt.frame(3.);
        rt.wheel_event(turn());
        rt.frame(0.);
        let second = offset(&rt);
        assert!(second > held);
        rt.frame(4.9);
        assert_eq!(offset(&rt), second, "the last scroll must restart the hold");
        assert!(rt.wake_deadline().is_some(), "paused playback needs a wake");
        rt.frame(0.2);
        rt.frame(1.);
        let landed = rt.find("mini-line-5").unwrap().1;
        assert!((landed - anchor).abs() < 1., "line 5 at {landed}");
        assert_eq!(rt.wake_deadline(), None);

        rt.wheel_event(turn());
        rt.frame(0.);
        rt.click("mini-line-8");
        rt.frame(1.);
        let sought = rt.find("mini-line-8").unwrap().1;
        assert!((sought - anchor).abs() < 1., "line 8 at {sought}");
        assert_eq!(rt.wake_deadline(), None);
    }

    #[test]
    fn mini_unpin_closes_only_when_the_click_activates_the_panel() {
        use crate::mini::{COMPACT, is_open, view};
        use rune::{Env, Runtime, tooling::HeadlessScopeGuard};

        let _scope = HeadlessScopeGuard::enter();
        let s = crate::probe::start("still-mini-player", true).unwrap();
        let mut rt = Runtime::new(s, |s, _| view(s, COMPACT.0), COMPACT, Env::new(true, 1.));
        rt.frame(0.);
        rt.settle_all();
        rt.window_focus(true);
        for focused in [true, false] {
            rt.click("mini-pin");
            rt.frame(0.);
            assert!(rt.state.mini.pinned);
            rt.window_focus(focused);
            let (x, y) = rt.find("mini-pin").unwrap();
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(0.);
            assert!(!rt.state.mini.pinned);
            assert_eq!(is_open(&rt.state), focused, "focused = {focused}");
        }
    }

    #[test]
    fn cached_lyrics_fade_between_songs_but_stay_put_on_a_repeat() {
        use crate::mini::{EXPANDED, toggle, view};
        use rune::{Env, Runtime, tooling::HeadlessScopeGuard};

        let _scope = HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("still-lyrics", true).unwrap();
        s.settings.mini_lyrics = true;
        s.position_ms = 22_900;
        toggle(&mut s);
        let mut rt = Runtime::new(s, |s, _| view(s, EXPANDED.0), EXPANDED, Env::new(true, 1.));
        rt.frame(0.);
        rt.settle_all();
        rt.frame(0.);
        let key =
            |s: &crate::State| format!("mini-content-Synced lyrics-{}", s.current().unwrap().id.0);
        let first = key(&rt.state);
        // Keep the lines, timestamp and status identical, as in a cache hit.
        rt.update(|s, tx| {
            let player = s.player.as_mut().unwrap();
            player.current = Some(player.upcoming[0].clone());
            tx.animated();
        });
        rt.frame(0.);
        rt.frame(0.04);
        let second = key(&rt.state);
        assert_ne!(first, second);
        for layer in [&first, &second] {
            let alpha = rt.presented(layer).unwrap().1;
            assert!(0. < alpha && alpha < 1., "{layer} at {alpha}");
        }
        for _ in 0..24 {
            rt.frame(1. / 60.);
        }
        assert!(rt.presented(&first).is_none());
        rt.update(|s, tx| {
            s.position_ms = 0;
            tx.animated();
        });
        rt.frame(0.);
        assert_eq!(rt.presented(&second).unwrap().1, 1.);
    }

    #[test]
    fn hidden_main_starts_lyrics_at_the_top_then_follows_the_sung_row() {
        use crate::mini::{EXPANDED, toggle, view};
        use featherplay_store::ReduceMotion;
        use rune::{Env, Runtime, tooling::HeadlessScopeGuard};

        let _scope = HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("still-lyrics", true).unwrap();
        s.hidden = true;
        s.settings.mini_lyrics = true;
        s.settings.reduce_motion = ReduceMotion::Off;
        s.position_ms = 22_900;
        toggle(&mut s);
        let mut rt = Runtime::new(
            s,
            |s, cx| {
                cx.reduced_motion(!s.settings.reduce_motion.motion(true));
                view(s, EXPANDED.0)
            },
            EXPANDED,
            Env::new(true, 1.),
        );
        rt.frame(0.);
        rt.settle_all();
        rt.frame(0.);
        let top = rt.presented("mini-lines").unwrap().0[1];
        let first = rt.find("mini-line-0").unwrap().1;
        assert!((top..80.).contains(&first), "first line at {first}");
        let advance = |rt: &mut Runtime<crate::State>, ms| {
            rt.update(|s, tx| {
                s.position_ms = ms;
                tx.animated();
            });
            rt.frame(0.);
        };
        advance(&mut rt, 44_780);
        rt.frame(0.08);
        let mid = rt.scroll_offset_f64("mini-lines").unwrap().1;
        for _ in 0..60 {
            rt.frame(1. / 60.);
        }
        let end = rt.scroll_offset_f64("mini-lines").unwrap().1;
        assert!(0. < mid && mid < end, "glide {mid} to {end}");
        let landed = rt.find("mini-line-4").unwrap().1;
        assert!(
            (landed - top - LINE_ANCHOR).abs() < 1.,
            "line 4 at {landed}"
        );
        rt.state.settings.reduce_motion = ReduceMotion::On;
        advance(&mut rt, 49_870);
        let instant = rt.find("mini-line-5").unwrap().1;
        assert!((instant - landed).abs() < 1., "line 5 at {instant}");
        assert_eq!(rt.wake_deadline(), None);
    }

    #[test]
    fn compact_title_wraps_a_long_first_word_before_the_tools() {
        use crate::mini::{COMPACT, view};
        use rune::{Env, Runtime, tooling::HeadlessScopeGuard};

        let _scope = HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("still-mini-player", true).unwrap();
        let name = format!("{} live", "W".repeat(48));
        s.player.as_mut().unwrap().current.as_mut().unwrap().title = name.clone();
        let mut rt = Runtime::new(s, |s, _| view(s, COMPACT.0), COMPACT, Env::new(true, 1.5));
        rt.frame(0.);
        rt.settle_all();
        rt.frame(0.);
        let elements = rt.elements();
        let title = elements
            .iter()
            .find(|e| e.text.as_ref() == Some(&name))
            .unwrap();
        assert!(title.text_cut && title.wrap);
        assert_eq!(title.help.as_ref(), Some(&name));
        assert!(title.text_size.unwrap()[0] <= title.rect[2] + 1.);
        let tools = rt.presented("mini-lyrics").unwrap().0;
        assert!(title.rect[0] + title.rect[2] <= tools[0]);
    }

    #[test]
    fn lyrics_follow_the_chrome_on_entry_and_reduced_motion_only_fades() {
        use rune::{Env, Runtime, tooling::HeadlessScopeGuard};
        let _scope = HeadlessScopeGuard::enter();
        for moving in [true, false] {
            let mut rt = Runtime::new(
                moving,
                |moving, cx| {
                    cx.reduced_motion(!*moving);
                    let layer = |key| el().key(key).size(40., 20.).fill(rune::Color::WHITE);
                    col()
                        .child(enter(layer("chrome"), *moving, CHROME, 0.))
                        .child(enter(layer("stage"), *moving, LYRICS, 0.06))
                },
                (48., 60.),
                Env::new(true, 1.),
            );
            rt.frame(0.);
            rt.frame(0.03);
            let (chrome, opacity) = rt.presented("chrome").unwrap();
            let (stage, stage_opacity) = rt.presented("stage").unwrap();
            assert!(0. < opacity && opacity < 1.);
            if moving {
                assert!(0. < chrome[1] && chrome[1] < 4.);
                assert_eq!(stage_opacity, 0.);
            } else {
                assert_eq!(chrome[1], 0.);
                assert_eq!(stage[1], 20.);
                assert_eq!(stage_opacity, opacity);
            }
            for _ in 0..24 {
                rt.frame(1. / 60.);
            }
            let (stage, opacity) = rt.presented("stage").unwrap();
            assert_eq!(stage[1], 20.);
            assert_eq!(opacity, 1.);
            assert!(!rt.frame(1. / 60.));
        }
    }
}

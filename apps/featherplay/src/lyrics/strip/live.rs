use super::{Words, apply, change_line, edit_desktop, lines, panel, scale, supported, sync_hint};
use crate::{Post, State, ui::Theme};
use featherplay_core::sync::LockExt;
use featherplay_store::{ReduceMotion, StripPlace, StripSize};
use rune::{
    AppHandle, Availability, Color, ContentSizing, Cx, El, LayoutHandler, OverlayHandle,
    OverlayInput, OverlayOptions, OverlaySpec, ScreenEdge, WindowPointerKind,
};
use std::sync::{Arc, Mutex};

mod place;
pub(crate) use place::flush_place;

#[derive(Default)]
pub(crate) struct Host {
    overlay: Option<OverlayHandle<Strip>>,
    shown: Option<Displayed>,
    drag: Arc<Mutex<place::Drag>>,
    anchor: Option<place::Anchor>,
    pub(super) hint: bool,
}

impl Host {
    pub fn hide(&mut self) {
        self.hint = false;
        if let Some(shown) = self.shown.take()
            && let Some(handle) = &self.overlay
        {
            self.anchor = None;
            handle.update_if(place::cancel);
            handle.fade_out(std::time::Duration::from_millis(
                if shown.reduce_motion == ReduceMotion::Off {
                    140
                } else {
                    100
                },
            ));
        }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        if let Some(overlay) = self.overlay.take() {
            overlay.close();
        }
    }
}

#[derive(Clone, PartialEq)]
struct Displayed {
    at: Option<usize>,
    line: String,
    next: String,
    reduce_motion: ReduceMotion,
    size: StripSize,
    place: Option<StripPlace>,
    locked: bool,
    hint: bool,
    tooltips: bool,
    colors: [Color; 4],
    language: &'static str,
}

struct Strip {
    theme: Theme,
    frame: Displayed,
    turn: u64,
    opening: u64,
    hovering: bool,
    post: Post,
    drag: Arc<Mutex<place::Drag>>,
    settle: Option<f64>,
}

fn dimensions(shown: &Displayed) -> (f32, f32) {
    let (width, size, _) = scale(shown.size);
    let height = rune::text::measure(&shown.line, &[], super::lead(size), Some(width - 56.)).1;
    (width, 56. + height.min(size * 2.5))
}

pub(crate) fn attach(s: &mut State, handle: AppHandle<State>) {
    if !supported() {
        return;
    }
    // A renderer change needs a fresh surface with the current lines and
    // input policy. Leave the lyric request and playback clock untouched.
    let replacing = s.lyrics.strip.overlay.is_some();
    if replacing {
        flush_place(s);
        let hint = s.lyrics.strip.hint;
        let anchor = s.lyrics.strip.anchor.take();
        s.lyrics.strip = Host::default();
        s.lyrics.strip.hint = hint;
        s.lyrics.strip.anchor = anchor;
    }
    let post = s.post();
    let theme = s.theme.for_overlay();
    let frame = displayed(s);
    let renderer = s.overlay_renderer();
    let drag = s.lyrics.strip.drag.clone();
    s.lyrics.strip.overlay =
        Some(handle.overlay(move || {
            let hint = post.clone();
            let press = drag.clone();
            let spec =
                OverlaySpec::new(
                    "featherplay desktop lyrics",
                    (scale(frame.size).0, 0.),
                    overlay,
                )
                .renderer(renderer)
                .animate_reveal()
                .sizing(ContentSizing::Fit)
                .edge(ScreenEdge::Bottom)
                .margin(40.)
                .poll(place::poll)
                .on_window_pointer(move |event| {
                    if event.kind() == WindowPointerKind::Down && event.role() != "button" {
                        press.lock_or_recover().armed = true;
                        hint.send(|s| {
                            if std::mem::take(&mut s.lyrics.strip.hint) {
                                tick(s);
                            }
                        });
                    }
                })
                .options(OverlayOptions {
                    input: OverlayInput::All,
                    ..Default::default()
                })
                .release_gpu_when_hidden()
                .on_availability(|strip, status, _| {
                    if status == Availability::Unavailable {
                        strip.post.send(|s: &mut State| {
                            if s.lyrics.strip.overlay.as_ref().is_none_or(|handle| {
                                handle.availability() != Availability::Unavailable
                            }) {
                                return;
                            }
                            s.notice(s.tr("Desktop lyrics are unavailable on this desktop."));
                            edit_desktop(s, |d| d.on = false);
                        });
                    }
                });
            (
                spec,
                Strip {
                    theme,
                    frame,
                    turn: 0,
                    opening: 0,
                    hovering: false,
                    post,
                    drag,
                    settle: None,
                },
            )
        }));
    if replacing {
        tick(s);
    } else if crate::lyrics::desktop_visible(s) {
        crate::lyrics::sync(s);
    }
}

fn colors(t: &Theme) -> [Color; 4] {
    [t.panel, t.text, t.dim, t.accent]
}

fn displayed(s: &State) -> Displayed {
    let (at, line, next) = lines(s);
    let prefs = &s.settings.desktop_lyrics;
    Displayed {
        at,
        line: line.into(),
        next: next.into(),
        reduce_motion: s.settings.reduce_motion,
        size: prefs.size,
        place: prefs.place,
        locked: prefs.locked,
        hint: s.lyrics.strip.hint,
        tooltips: s.settings.tooltips,
        colors: colors(&s.theme),
        language: featherplay_core::i18n::selected(),
    }
}

pub(crate) fn tick(s: &mut State) {
    if !crate::lyrics::desktop_visible(s) {
        if s.lyrics.strip.shown.is_some() {
            flush_place(s);
        }
        s.lyrics.strip.hide();
        return;
    }
    if s.lyrics.strip.overlay.is_none() {
        return;
    }
    sync_hint(s);
    if s.lyrics.strip.shown.as_ref().is_some_and(|shown| {
        let prefs = &s.settings.desktop_lyrics;
        shown.size != prefs.size || (!shown.locked && prefs.locked)
    }) {
        flush_place(s);
    }
    let host = &s.lyrics.strip;
    let prefs = &s.settings.desktop_lyrics;
    if let Some(shown) = &host.shown {
        let (at, line, next) = super::project(s, &shown.next);
        if shown.at == at
            && shown.line == line
            && shown.next == next
            && shown.reduce_motion == s.settings.reduce_motion
            && shown.locked == prefs.locked
            && shown.hint == host.hint
            && shown.tooltips == s.settings.tooltips
            && shown.size == prefs.size
            && shown.place == prefs.place
            && shown.colors == colors(&s.theme)
            && shown.language == featherplay_core::i18n::selected()
        {
            return;
        }
    }
    let theme = s.theme.for_overlay();
    let frame = displayed(s);
    place::restore(s, &frame);
    let host = &s.lyrics.strip;
    let Some(overlay) = &host.overlay else { return };
    if host
        .shown
        .as_ref()
        .is_none_or(|old| old.locked != frame.locked)
    {
        overlay.set_input(if frame.locked {
            OverlayInput::None
        } else {
            OverlayInput::All
        });
    }
    let shown = frame.clone();
    // Consecutive lines can have the same words. A changed preview alone
    // stays in place, as does the first frame of a replacement surface.
    let turn = host
        .shown
        .as_ref()
        .is_some_and(|old| !old.line.is_empty() && (old.at != frame.at || old.line != frame.line));
    let opening = host.shown.is_none();
    overlay.update(move |strip, tx| {
        if opening {
            strip.opening = strip.opening.wrapping_add(1);
        }
        if opening || frame.locked != strip.frame.locked || frame.size != strip.frame.size {
            place::cancel(strip, tx);
        }
        if opening || frame.locked {
            strip.hovering = false;
        }
        if turn {
            strip.turn = strip.turn.wrapping_add(1);
            change_line(tx, frame.reduce_motion);
        }
        strip.theme = theme;
        strip.frame = frame;
    });
    if host.shown.is_none() {
        overlay.show();
    }
    s.lyrics.strip.shown = Some(shown);
}

fn overlay(strip: &Strip, cx: &mut Cx<Strip>) -> El {
    let f = &strip.frame;
    let moving = f.reduce_motion.motion(!cx.system_reduced_motion());
    cx.reduced_motion(!moving);
    let words = Words {
        line: &f.line,
        next: &f.next,
        quiet: f.at.is_none(),
        hint: f.hint,
        turn: moving.then_some(strip.turn),
        opening: strip.opening,
    };
    let panel = panel(
        &strip.theme,
        words,
        f.size,
        f.locked,
        strip.hovering,
        |strip: &mut Strip, command| {
            strip.post.send(move |s: &mut State| apply(s, command));
        },
        |strip, inside| strip.hovering = inside,
    )
    .on_screen_layout_handler(LayoutHandler::new(place::moved));
    crate::ui::motion::still(panel)
}

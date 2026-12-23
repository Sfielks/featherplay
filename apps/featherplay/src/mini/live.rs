use std::sync::Arc;
use std::time::{Duration, Instant};

use featherplay_core::i18n;
use rune::{
    Align, AppHandle, Availability, Cx, DisplayTarget, El, KeyPolicy, OverlayHandle, OverlayInput,
    OverlayOptions, OverlaySpec, ScreenEdge, Tx, el,
};

use super::cover::{self, Picture};
use super::moves::Moves;
use super::{COMPACT, Command, Frame, Target, close, is_open, panel_key, take_tone};
use crate::ui::small::Clock;
use crate::{Post, State, art};

#[cfg(windows)]
mod taskbar;

#[derive(Default)]
pub(super) struct Host {
    handle: Option<OverlayHandle<Panel>>,
    shown: Option<Arc<Displayed>>,
    backdrop: rune::WindowBackdrop,
    opening: u64,
}

impl Host {
    /// Whether the words go under the player: away from the edge of the screen
    /// that is nearest, so that Play stays where it is. A window that was
    /// carried is held at that edge first.
    fn below(&self, shown: Option<&Displayed>) -> bool {
        #[cfg(windows)]
        {
            let Some(shown) = shown else {
                return taskbar::edge() == ScreenEdge::Top;
            };
            let Some(handle) = &self.handle else {
                return false;
            };
            let place = crate::appearance::overlay_position(handle, shown.frame.size());
            if let Some((display, place)) = place {
                handle.set_display(display);
                handle.set_placement(Some(place));
                return matches!(
                    place,
                    rune::OverlayPlacement::Edge {
                        edge: ScreenEdge::Top,
                        ..
                    }
                );
            }
        }
        shown.is_some_and(|shown| shown.frame.below)
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            handle.close();
        }
    }
}

struct Displayed {
    frame: Frame,
    picture: Picture,
    language: &'static str,
    opening: u64,
    /// When the frame's position was read.
    at: Instant,
}

impl Displayed {
    fn clock(&self) -> Clock {
        Clock {
            ms: self.frame.position as f64,
            since: 0.,
            speed: self.frame.speed,
        }
    }

    /// Where the window's own clock is now.
    fn position(&self) -> f64 {
        self.clock().at(self.at.elapsed().as_secs_f64())
    }

    /// Whether the window shows all of this already, and at the right time.
    fn shows(&self, s: &State, frame: &Frame, picture: &Picture, language: &str) -> bool {
        let old = &self.frame;
        Arc::ptr_eq(&frame.source, &old.source)
            && (self.position() - s.position_ms as f64).abs() < DRIFT
            && frame.track == old.track
            && (frame.playing, frame.speed, frame.reduced) == (old.playing, old.speed, old.reduced)
            && (frame.pinned, frame.offered, frame.below) == (old.pinned, old.offered, old.below)
            && (&frame.why, frame.volume) == (&old.why, old.volume)
            && frame.stage == old.stage
            && frame.tone == old.tone
            && frame.look.ink == old.look.ink
            && frame.look.solid == old.look.solid
            && frame.theme.high_contrast == old.theme.high_contrast
            && language == self.language
            && picture.same(&self.picture)
    }
}

/// The window's clock may be this far off, in milliseconds.
const DRIFT: f64 = 40.;
/// The window fades out in this time, as at `speed::CLOSE`.
const LEAVES: Duration = Duration::from_millis(157);

struct Panel {
    app: AppHandle<State>,
    post: Post,
    shown: Option<Arc<Displayed>>,
    moves: Moves,
    /// It goes away, and may be asked back on the way.
    leaves: bool,
    #[cfg(windows)]
    watch: Option<taskbar::Watch>,
}

fn dismiss(post: &Post, opening: u64) {
    post.send(move |s: &mut State| {
        if is_open(s) && !s.mini.pinned && s.mini.host.opening == opening {
            s.mini.dismissed = Some(Instant::now());
            close(s);
        }
    });
}

impl Target for Panel {
    fn issue(&mut self, command: Command) {
        let Some(shown) = self.shown.clone() else {
            return;
        };
        self.post.send(move |s: &mut State| {
            if !is_open(s) || s.mini.host.opening != shown.opening {
                return;
            }
            shown.frame.apply_posted(s, command);
        });
    }

    fn moves(&mut self) -> &mut Moves {
        &mut self.moves
    }
}

impl Panel {
    fn step(&mut self, tx: &mut Tx) -> bool {
        let Some(shown) = self.shown.clone() else {
            return false;
        };
        self.moves
            .poll(&shown.frame, &shown.picture, !self.leaves, tx)
    }
}

fn overlay(panel: &Panel, cx: &mut Cx<Panel>) -> El {
    let Some(shown) = &panel.shown else {
        return el();
    };
    let frame = &shown.frame;
    cx.reduced_motion(frame.reduced);
    let draw = |picture: &Picture| match picture {
        Picture::Pixels(_, pixels) => el().size(cover::SIDE, cover::SIDE).pixels(pixels),
        Picture::None => el(),
    };
    let glass = crate::frosted::active(cx, &frame.theme);
    let now = shown.position() as u64;
    let view = frame.render::<Panel>(&panel.moves, &draw, now, glass);
    crate::ui::motion::still(view)
}

pub(crate) fn attach(s: &mut State, handle: AppHandle<State>) {
    let host = &mut s.mini.host;
    #[cfg(windows)]
    let placement = host.shown.as_ref().and_then(|shown| {
        crate::appearance::overlay_position(host.handle.as_ref()?, shown.frame.size())
    });
    if let Some(old) = host.handle.take() {
        old.close();
        host.shown = None;
    }
    host.backdrop = rune::WindowBackdrop::None;
    let post = s.post();
    let app = handle.clone();
    let renderer = s.overlay_renderer();
    s.mini.host.handle = Some(handle.overlay(move || {
        let spec = OverlaySpec::new("featherplay mini player", COMPACT, overlay)
            .renderer(renderer)
            .edge(ScreenEdge::Bottom)
            .align(Align::End)
            .margin(8.)
            .inset(8.)
            .options(OverlayOptions {
                display: DisplayTarget::UnderPointer,
                keys: KeyPolicy::OnDemand,
                input: OverlayInput::All,
                ..Default::default()
            })
            .release_gpu_when_hidden()
            .on_focus(|panel, focused, _| {
                if focused {
                    #[cfg(windows)]
                    {
                        panel.watch = None;
                    }
                } else if let Some(shown) = &panel.shown {
                    dismiss(&panel.post, shown.opening);
                }
            })
            .on_key(panel_key::<Panel>)
            .poll(|panel, _clock, tx| {
                #[cfg(windows)]
                taskbar::poll(panel, _clock, tx);
                panel.step(tx)
            })
            .on_availability(|panel, status, _| {
                if status == Availability::Unavailable {
                    // Rune reports transitions only. Recreate the failed host
                    // so another click can retry after a compositor change.
                    let app = panel.app.clone();
                    panel.post.send(move |s: &mut State| {
                        if !is_open(s)
                            || s.mini.host.handle.as_ref().is_none_or(|handle| {
                                handle.availability() != Availability::Unavailable
                            })
                        {
                            return;
                        }
                        close(s);
                        let _ = s
                            .transport
                            .commands
                            .send(featherplay_integrations::UiCommand::Show);
                        attach(s, app);
                    });
                }
            });
        (
            spec,
            Panel {
                app,
                post,
                shown: None,
                moves: Moves::default(),
                leaves: false,
                #[cfg(windows)]
                watch: None,
            },
        )
    }));
    #[cfg(windows)]
    if let (Some((display, position)), Some(handle)) = (placement, &s.mini.host.handle) {
        handle.set_display(display);
        handle.set_placement(Some(position));
    }
    tick(s);
}

pub(super) fn hide(s: &mut State) {
    let host = &mut s.mini.host;
    host.shown = None;
    if let Some(handle) = &host.handle {
        // What is in it fades and sinks with it, and turns round if the window
        // is asked back before it is gone.
        handle.update_if(|panel, tx| {
            #[cfg(windows)]
            {
                panel.watch = None;
            }
            panel.leaves = true;
            tx.request_poll();
            false
        });
        handle.fade_out(LEAVES);
        let opening = host.opening;
        handle.after_hidden(move |panel, tx| {
            if panel
                .shown
                .as_ref()
                .is_some_and(|shown| shown.opening == opening)
            {
                panel.shown = None;
                panel.moves.page.sleep(tx);
                panel.moves = Moves::default();
            }
        });
    }
    let _ = art::mini_pixels(s, false);
}

pub(crate) fn tick(s: &mut State) {
    if !is_open(s) || s.mini.host.handle.is_none() {
        return;
    }
    let backdrop = crate::frosted::overlay(s);
    if backdrop != s.mini.host.backdrop
        && let Some(handle) = &s.mini.host.handle
    {
        handle.set_window_backdrop(backdrop);
        s.mini.host.backdrop = backdrop;
    }
    let pixels = art::mini_pixels(s, true);
    take_tone(s);
    let previous = s.mini.host.shown.as_deref();
    let mut frame = Frame::new(s, previous.map(|d| &d.frame));
    let picture = match (art::sleeve(s), pixels) {
        (Some(url), Some(pixels)) => Picture::Pixels(url, pixels),
        // The last sleeve stays until the next one can slide in. Only a
        // request on its way holds it, so a failed one clears it at once.
        _ => previous
            .filter(|old| art::mini_pending(s) && Arc::ptr_eq(&frame.source, &old.frame.source))
            .map(|old| old.picture.clone())
            .unwrap_or_default(),
    };
    let language = i18n::selected();
    let opening = previous.is_none();
    let resized = previous.is_none_or(|old| old.frame.size() != frame.size());
    frame.below = match previous {
        Some(old) if !resized => old.frame.below,
        _ => s.mini.host.below(previous),
    };
    if previous.is_some_and(|old| old.shows(s, &frame, &picture, language)) {
        return;
    }
    let host = &mut s.mini.host;
    let Some(handle) = &host.handle else { return };
    // Rebuilding a pinned panel after a renderer change must leave focus
    // with the settings window and skip the taskbar dismissal watcher.
    let take_keys = opening && !frame.pinned;
    if opening {
        host.opening = host.opening.wrapping_add(1);
    }
    if resized {
        handle.resize(frame.size());
    }
    let shown = Arc::new(Displayed {
        frame,
        picture,
        language,
        opening: host.opening,
        at: Instant::now(),
    });
    host.shown = Some(shown.clone());
    handle.update(move |panel, tx| {
        #[cfg(windows)]
        if take_keys {
            panel.watch = None;
            panel.watch = Some(taskbar::Watch::start(&panel.post, shown.opening, tx));
        } else if shown.frame.pinned {
            panel.watch = None;
        }
        panel.leaves = false;
        if opening {
            panel.moves.begin();
        }
        if shown.frame.why.is_some() {
            panel.moves.seek.let_go();
        }
        panel.moves.clock = Clock {
            since: tx.clock() - shown.at.elapsed().as_secs_f64(),
            ..shown.clock()
        };
        panel.shown = Some(shown);
        tx.request_poll();
    });
    if opening {
        #[cfg(windows)]
        if take_keys {
            handle.set_placement(None);
            handle.set_display(DisplayTarget::UnderPointer);
            handle.set_edge(taskbar::edge());
        }
        handle.show();
        if take_keys {
            handle.request_keys();
        }
    }
}

use std::sync::Arc;
use std::time::{Duration, Instant};

use featherplay_core::i18n;
use rune::{
    Align, AppHandle, Availability, Color, Cx, DisplayTarget, El, KeyPolicy, OverlayHandle,
    OverlayInput, OverlayOptions, OverlaySpec, Pixels, ScreenEdge, el,
};

use super::{
    COMPACT, Command, Follow, Frame, Seek, Stage, Target, close, cover, is_open, panel_key,
};
use crate::{
    Post, State, art,
    ui::{Theme, motion},
};

#[cfg(windows)]
mod taskbar;

#[derive(Default)]
pub(super) struct Host {
    handle: Option<OverlayHandle<Panel>>,
    shown: Option<Arc<Displayed>>,
    backdrop: rune::WindowBackdrop,
    opening: u64,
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
    pixels: Option<Pixels>,
    language: &'static str,
    opening: u64,
}

struct Panel {
    app: AppHandle<State>,
    post: Post,
    shown: Option<Arc<Displayed>>,
    seek: Seek,
    follow: Follow,
    palette: crate::ui::motion::Palette,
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

    fn seek_preview(&mut self) -> &mut Seek {
        &mut self.seek
    }

    fn follow(&mut self) -> &mut Follow {
        &mut self.follow
    }
}

fn overlay(panel: &Panel, cx: &mut Cx<Panel>) -> El {
    let Some(shown) = &panel.shown else {
        return el();
    };
    let frame = &shown.frame;
    let moving = frame.reduce_motion.motion(!cx.system_reduced_motion());
    cx.reduced_motion(!moving);
    let cover = shown
        .pixels
        .as_ref()
        .map(|pixels| cover::tile(pixels, frame.cover_size(), moving));
    // The host can keep a hidden tree. Replay the entrance only on a fresh opening.
    motion::still(
        frame
            .render::<Panel>(frame.size().0, cover, &panel.seek, moving)
            .fill(crate::frosted::popup(cx, &frame.theme, frame.theme.panel))
            .key(format!("mini-player-{}", shown.opening)),
    )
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
                panel.follow.poll(tx);
                #[cfg(windows)]
                taskbar::poll(panel, _clock, tx);
                false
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
                seek: Seek::default(),
                follow: Follow::default(),
                palette: Default::default(),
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
        #[cfg(windows)]
        handle.update_if(|panel, _| {
            panel.watch = None;
            false
        });
        handle.fade_out(Duration::from_millis(120));
        let opening = host.opening;
        handle.after_hidden(move |panel, tx| {
            if panel
                .shown
                .as_ref()
                .is_some_and(|shown| shown.opening == opening)
            {
                panel.shown = None;
                panel.seek = Seek::default();
                panel.follow.resume(tx);
            }
        });
    }
    let _ = art::mini_pixels(s, false);
}

fn colors(t: &Theme) -> [Color; 11] {
    [
        t.panel,
        t.raised,
        t.text,
        t.dim,
        t.accent,
        t.on_accent,
        t.border,
        t.active,
        t.hover,
        t.solid,
        t.on_solid,
    ]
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
    let previous = s.mini.host.shown.as_deref();
    let frame = Frame::new(s, previous.map(|d| &d.frame));
    let pixels = pixels.or_else(|| {
        let old = previous?;
        cover::waiting(
            &frame,
            &old.frame,
            old.pixels.as_ref(),
            art::mini_pending(s),
        )
    });
    let language = i18n::selected();
    // The overlay resolves the system motion preference. Forward word
    // boundaries even if the overlay can reuse its animated rows.
    let version = |stage: &Stage| stage.version(false);
    if let Some(old) = previous
        && Arc::ptr_eq(&frame.source, &old.frame.source)
        && frame.position / 100 == old.frame.position / 100
        && frame.track == old.frame.track
        && frame.playing == old.frame.playing
        && frame.reduce_motion == old.frame.reduce_motion
        && frame.restricted == old.frame.restricted
        && frame.pinned == old.frame.pinned
        && frame.offered == old.frame.offered
        && frame.stage.as_ref().map(version) == old.frame.stage.as_ref().map(version)
        && language == old.language
        && colors(&frame.theme) == colors(&old.frame.theme)
        && pixels.as_ref().map(Pixels::signature) == old.pixels.as_ref().map(Pixels::signature)
    {
        return;
    }
    let sleeve = art::sleeve(s);
    let host = &mut s.mini.host;
    let Some(handle) = &host.handle else { return };
    let opening = host.shown.is_none();
    // Rebuilding a pinned panel after a renderer change must leave focus
    // with the settings window and skip the taskbar dismissal watcher.
    let take_keys = opening && !frame.pinned;
    if opening {
        host.opening = host.opening.wrapping_add(1);
    }
    if host
        .shown
        .as_ref()
        .is_none_or(|old| old.frame.size() != frame.size())
    {
        handle.resize(frame.size());
    }
    let shown = Arc::new(Displayed {
        frame,
        pixels,
        language,
        opening: host.opening,
    });
    host.shown = Some(shown.clone());
    let reduced = s.wheel.reduced.get();
    handle.update(move |panel, tx| {
        #[cfg(windows)]
        if take_keys {
            panel.watch = None;
            panel.watch = Some(taskbar::Watch::start(&panel.post, shown.opening, tx));
        } else if shown.frame.pinned {
            panel.watch = None;
        }
        let same_track = panel.shown.as_ref().filter(|old| {
            !opening
                && old.frame.id() == shown.frame.id()
                && Arc::ptr_eq(&old.frame.source, &shown.frame.source)
        });
        if shown.frame.restricted
            || same_track.is_none_or(|old| old.frame.size() != shown.frame.size())
        {
            panel.seek = Seek::default();
        }
        if !opening
            && panel.shown.as_ref().is_some_and(|old| {
                Arc::ptr_eq(&old.frame.source, &shown.frame.source)
                    && old.frame.size() == shown.frame.size()
                    && (old.pixels.as_ref().map(Pixels::signature)
                        != shown.pixels.as_ref().map(Pixels::signature)
                        || old.frame.stage.as_ref().map(Stage::presentation)
                            != shown.frame.stage.as_ref().map(Stage::presentation)
                        || (shown.frame.stage.is_some() && same_track.is_none())
                        || (same_track.is_some() && old.frame.playing != shown.frame.playing))
            })
        {
            tx.animated();
        }
        if opening {
            panel.palette = Default::default();
        }
        panel.palette.sync(tx, &shown.frame.theme, reduced, sleeve);
        panel.shown = Some(shown);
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

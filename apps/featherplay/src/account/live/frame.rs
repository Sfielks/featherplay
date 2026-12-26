//! Google's page, in a window of its own beside the words that lead to it.
//! WebView2 owns the page on its COM thread. Rune owns the window and what
//! stands round the page, whose address comes only from WebView2's Source.
use super::{Step, can_open, check, current, methods};
use crate::account::{address::Address, page, session, webview};
use crate::ui::motion;
use crate::ui::parts::{Glyph, Inks, Say, button, say, words};
use crate::ui::tokens::Type;
use crate::{State, chrome};
use featherplay_controller::task;
use featherplay_core::tr;
use featherplay_platform::window::{self, CaptionState, Handle, TitleBar};
use featherplay_store::Paths;
use rune::raw_window_handle::HasWindowHandle;
use rune::{
    CloseResponse, Color, ColorScheme, Cx, El, NativeView, SharedWindowSpec, Tx, WindowHandle,
    WindowOptions, WindowPlacement, col, el, row,
};
use std::sync::{Arc, Mutex};

const KEY: &str = "sign-in";
/// What is inside of it, in points, and the least of that.
const SIZE: (f32, f32) = (540., 780.);
const LEAST: (f32, f32) = (460., 480.);
/// Its title bar.
const TITLE: f32 = 32.;
/// Between the words and the window.
const BESIDE: f32 = 40.;
const TOOLS: f32 = 8. + 2. * (30. + 4.);

pub(super) struct Frame {
    slot: NativeView,
    window: WindowHandle,
    remote: Option<webview::Remote>,
    address: Address,
    back: bool,
    loaded: bool,
    pub(super) closing: bool,
    bar: Arc<Mutex<TitleBar>>,
    caption: Option<CaptionState>,
}

impl Frame {
    // The native child turns white during teardown. Get the frame off screen
    // before the browser thread starts taking the child apart.
    fn hide(&mut self) {
        if !self.closing {
            self.closing = true;
            self.window.hide_now();
        }
    }

    /// The page ends in its own time. The window is out of sight at once.
    pub(super) fn cancel(&mut self) {
        self.hide();
        if let Some(remote) = self.remote.take() {
            remote.close();
        }
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        self.window.close();
    }
}

/// Where it opens and how high it is, on the desktop: right of `words`, inside
/// the work area. All in physical pixels but its height.
fn place(main: &WindowPlacement, words: [f32; 4], foot: f32) -> ((i32, i32), f32) {
    let scale = main.scale as f32;
    let px = |points: f32| (points * scale).round() as i32;
    let ((left, top), (wide, high)) = main
        .work_area
        .unwrap_or((main.content_position, main.content_size));
    let (right, bottom) = (left + wide as i32, top + high as i32);
    let room = high as f32 / scale - TITLE;
    let height = SIZE.1.min(room).max(LEAST.1);
    let (x, y) = main.content_position;
    let x = x + px(words[0] + words[2] + BESIDE);
    let y = y + px((foot - height - TITLE) * 0.5);
    let inside = |at: i32, from: i32, to: i32| at.min(to).max(from);
    let at = (
        inside(x, left, right - px(SIZE.0)),
        inside(y, top, bottom - px(height + TITLE)),
    );
    (at, height)
}

pub(super) fn open(s: &mut State, tx: &mut Tx) {
    if !can_open(s) {
        return;
    }
    let failed = |s: &mut State| {
        s.account.message = Some(s.tr("The sign-in window didn't open"));
    };
    let slot = NativeView::new();
    let Some(parent) = slot
        .window_handle()
        .ok()
        .and_then(|h| Handle::from_raw(h.as_raw()))
    else {
        return failed(s);
    };
    let start = if s.signed_in {
        webview::CHOOSER_URL
    } else {
        session::SIGN_IN_URL
    };
    let zoom = f32::from(s.settings.zoom) / 100.;
    let words = rune::memo::window_layout(page::PLACE).map(|r| r.map(|v| v * zoom));
    let main = s.desktop.window.as_ref().and_then(WindowHandle::placement);
    let mut options = WindowOptions::default();
    let mut size = SIZE;
    if let (Some(main), Some(words)) = (main.filter(|m| !m.minimized), words) {
        let (at, height) = place(&main, words, s.wheel.bar_top.get() * zoom);
        options = options.position(at);
        size.1 = height;
    }
    let dark = s.theme.dark;
    let scheme = if dark {
        ColorScheme::Dark
    } else {
        ColorScheme::Light
    };
    let title = s.tr(/* tr */ "Sign in · featherplay");
    s.account.transition(Step::Window);
    let revision = s.account.revision;
    let integrated = !s.settings.system_title_bar;
    let bar = Arc::new(Mutex::new(TitleBar::default()));
    let hits = bar.clone();
    let post = s.post();
    let window = tx.open_shared_window(
        SharedWindowSpec::new(KEY, title, size, window)
            .options(options)
            .min_size(LEAST)
            .color_scheme(scheme)
            .on_created(move |w| {
                crate::launch::window_icon(&w);
                if !integrated {
                    return;
                }
                let result = w.with_raw_handle(|raw| {
                    let handle = Handle::from_raw(raw.as_raw()).ok_or("missing Win32 handle")?;
                    window::own_title_bar(
                        handle,
                        true,
                        chrome::HEIGHT,
                        move || hits.try_lock().map(|b| b.clone()).unwrap_or_default(),
                        move |caption| {
                            post.send(move |s| {
                                if s.account.revision == revision
                                    && let Some(frame) = &mut s.account.frame
                                {
                                    frame.caption = Some(caption);
                                }
                            })
                        },
                    )
                });
                if let Err(e) = result.flatten() {
                    featherplay_controller::log!("sign-in title bar: {e}");
                }
            })
            .on_close_request(closing),
    );
    s.account.frame = Some(Frame {
        slot,
        window,
        remote: None,
        address: Address::default(),
        back: false,
        loaded: false,
        closing: false,
        bar,
        caption: None,
    });
    let events = s.post();
    let done = s.post();
    let ready = s.post();
    task::blocking_detached(&s.transport.runtime, move || {
        let opened = webview::open(
            parent,
            dark,
            Paths::resolve().cache.join("webview2"),
            start,
            move |event| {
                events.send(move |s: &mut State| {
                    if s.account.revision == revision
                        && let Some(frame) = &mut s.account.frame
                    {
                        match event {
                            webview::Event::Ready => frame.loaded = true,
                            webview::Event::Address(address) => frame.address = address,
                            webview::Event::CanGoBack(can) => frame.back = can,
                            webview::Event::Closing => frame.hide(),
                        }
                    }
                });
            },
            move |result| {
                done.send(move |s: &mut State| finish(s, revision, result));
            },
        );
        ready.send(move |s: &mut State| {
            let Ok(remote) = opened else {
                finish(s, revision, webview::Outcome::Failed);
                return;
            };
            // The user can cancel even before the COM thread reports ready.
            if !current(s, revision) {
                remote.close();
                return;
            }
            if let Some(frame) = &mut s.account.frame {
                frame.remote = Some(remote);
                if featherplay_platform::webview::follow(parent, remote).is_err() {
                    frame.cancel();
                    methods(s);
                    s.account.message = Some(s.tr("The sign-in window didn't open"));
                } else {
                    remote.relayout();
                }
            }
        });
    });
}

/// Closed by hand: the page reads the session first, and `finish` closes the
/// window after that.
fn closing(s: &mut State, _: &mut Tx) -> CloseResponse {
    let Some(frame) = &mut s.account.frame else {
        return CloseResponse::Close;
    };
    if let Some(remote) = frame.remote {
        frame.hide();
        remote.close();
    } else {
        s.account.cancel();
        methods(s);
    }
    CloseResponse::Defer
}

pub(super) fn to_front(s: &State) {
    if let Some(frame) = &s.account.frame
        && !frame.closing
    {
        frame.window.show();
        frame.window.focus();
    }
}

fn finish(s: &mut State, revision: u64, result: webview::Outcome) {
    let loaded = s.account.frame.take().is_some_and(|frame| frame.loaded);
    if !current(s, revision) {
        return;
    }
    let message = match result {
        webview::Outcome::SignedIn(header) => return check(s, header),
        webview::Outcome::Cancelled => None,
        webview::Outcome::NotSignedIn => {
            Some("It closed before you finished signing in. Try again when you're ready.")
        }
        webview::Outcome::Failed if !loaded => Some("The sign-in window didn't open"),
        webview::Outcome::BrowserExited | webview::Outcome::Failed => {
            Some(/* tr */ "The sign-in window closed unexpectedly")
        }
    };
    methods(s);
    s.account.message = message.map(|m| s.tr(m));
}

fn tool(s: &State, key: &str, name: &'static str, glyph: Glyph, act: fn(&Frame)) -> El {
    let look = &s.look;
    let name = s.tr(name);
    let revision = s.account.revision;
    button::round(
        look,
        Inks::plain(look),
        button::Spot::Head,
        Say::new(key, &name),
        glyph,
        button::On::Never,
    )
    .on_press(move |s: &mut State| {
        if current(s, revision)
            && let Some(frame) = &s.account.frame
        {
            act(frame);
        }
    })
}

fn google(s: &State) -> El {
    let ink = if s.theme.high_contrast {
        s.look.ink
    } else {
        Color::srgb(if s.theme.dark { 0x9fd5a6 } else { 0x1a7431 })
    };
    row()
        .gap(6.)
        .center_y()
        .shrink_by(0.)
        .child(el().size(6., 6.).radius(3.).fill(ink))
        .child(say(&s.tr("Google's page"), Type::Label, ink))
}

/// Only the path may give up space. A wide host wraps before its end can be lost.
fn address(s: &State, of: &Address, compact: bool) -> El {
    let look = &s.look;
    let whole = format!("{}{}", of.host, of.path);
    let label = if of.google {
        tr!("Address: {}, Google's page", whole)
    } else {
        tr!("Address: {}", whole)
    };
    let mut pill = row()
        .w(0.)
        .grow(1.)
        .min_w(0.)
        .min_h(32.)
        .px(10.)
        .py(4.)
        .gap(6.)
        .center_y()
        .radius(16.)
        .fill(look.field)
        .border(1., look.field_edge)
        .role("group")
        .label(label);
    if of.host.is_empty() {
        return pill.child(say(&s.tr("Loading"), Type::SecondLine, look.ink2));
    }
    pill = pill.child(if of.secure {
        Glyph::Lock.el(16., look.ink2).shrink_by(0.)
    } else {
        say(&s.tr(/* tr */ "Not secure"), Type::Button, look.ink2).shrink_by(0.)
    });
    let host = rune::text(&of.host)
        .font(Type::Button.style())
        .color(look.ink)
        .shrink()
        .wrap_anywhere()
        .min_w(0.);
    pill.child(host)
        .child(
            say(&of.path, Type::SecondLine, look.ink2)
                .ml(-6.)
                .w(0.)
                .grow(1.)
                .min_w(0.),
        )
        .children((of.google && !compact).then(|| google(s)))
}

fn window(s: &State, cx: &mut Cx<State>) -> El {
    let reduced = s.wheel.reduced.get();
    cx.reduced_motion(reduced);
    let look = &s.look;
    let base = col().w_full().h_full().fill(look.ground);
    let Some(frame) = &s.account.frame else {
        return motion::still(base);
    };
    let width = cx.window_size().0;
    let buttons = frame.caption.map(|state| {
        if let Ok(mut bar) = frame.bar.lock() {
            chrome::layout(&mut bar, &[(0., TOOLS)], width, cx.env().scale);
        }
        chrome::caption(s, width, state, |s| {
            s.account.frame.as_ref().map(|f| &f.window)
        })
    });
    let inset = if buttons.is_some() { chrome::STRIP } else { 0. };
    let compact = width - inset < 420.;
    let back = tool(s, "account-window-back", "Back", Glyph::Left, |frame| {
        if let Some(remote) = frame.remote {
            remote.back();
        }
    })
    .disabled(!frame.back || frame.closing);
    let reload = tool(
        s,
        "account-window-reload",
        "Reload",
        Glyph::Repeat,
        |frame| {
            if let Some(remote) = frame.remote {
                remote.reload();
            }
        },
    )
    .disabled(frame.remote.is_none() || frame.closing);
    let head = row()
        .w_full()
        .min_h(chrome::HEIGHT)
        .pl(8.)
        .pr(8. + inset)
        .py(8.)
        .gap(4.)
        .center_y()
        .child(back)
        .child(reload)
        .child(address(s, &frame.address, compact));
    let line = /* tr */ "This window closes by itself once you're signed in.";
    let foot = row()
        .w_full()
        .min_h(36.)
        .px(14.)
        .py(8.)
        .gap(12.)
        .center_y()
        .children((frame.address.google && compact).then(|| google(s)))
        .child(
            words(&s.tr(line), Type::Label, look.ink2)
                .grow(1.)
                .min_w(0.),
        );
    let mut place = col()
        .key("account-webview")
        .mx(8.)
        .grow(1.)
        .min_h(0.)
        .fill(look.raised)
        .center();
    if !frame.loaded {
        let line = "Loading";
        let status = row()
            .key(line)
            .gap(8.)
            .center_y()
            .role("status")
            .child(Glyph::Window.el(20., look.ink2))
            .child(say(&s.tr(line), Type::RowTitle, look.ink));
        place = place.radius(8.).child(motion::rise(status, reduced));
    } else {
        // A hidden WebView still leaves a white native child. Keep it parked
        // until its document is ready, then focus it after Rune has attached it.
        let revision = s.account.revision;
        place = place
            .key("account-document")
            .native_view(&frame.slot)
            .on_mount(move |_: &mut State, tx| {
                tx.after_presented(move |s: &mut State, outcome, _| {
                    if outcome.is_presented()
                        && current(s, revision)
                        && let Some(frame) = &s.account.frame
                        && !frame.closing
                        && let Some(remote) = frame.remote
                    {
                        remote.relayout();
                        remote.focus_page();
                    }
                });
            });
    }
    let base = base.child(head).child(place).child(foot).children(buttons);
    motion::still(base)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_narrow_caption_keeps_the_end_of_each_host() {
        use crate::{account::address::address as parse, transport::Transport};
        use rune::{Env, Runtime};

        fn view(s: &State, _: &mut Cx<State>) -> El {
            col().w_full().children(
                [
                    "https://accounts.google.com/v3/signin/identifier",
                    "https://accounts.google.com.evil.example/signin",
                    "http://wwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwww.com",
                ]
                .map(|url| row().w_full().child(address(s, &parse(url), true))),
            )
        }
        let s = State::new(Transport::stalled(), crate::state::bridge().1).started();
        let room = LEAST.0 - chrome::STRIP - TOOLS - 8.;
        let mut rt = Runtime::new(s, view, (room, 480.), Env::new(true, 2.));
        rt.frame(0.);
        let mut hosts = 0;
        for el in rt.elements() {
            if el.text.as_deref().is_some_and(|t| t.contains('.')) {
                hosts += 1;
                assert!(
                    !el.text_cut && el.rect[0] + el.rect[2] <= room,
                    "{:?} {:?}",
                    el.text,
                    el.rect
                );
            }
        }
        assert_eq!(hosts, 3);
    }

    #[test]
    fn the_window_opens_beside_the_words_and_stays_on_the_screen() {
        let main = WindowPlacement {
            content_position: (100, 80),
            content_size: (1100, 760),
            scale: 1.,
            work_area: Some(((0, 0), (1920, 1040))),
            ..WindowPlacement::default()
        };
        let words = [272., 60., 440., 500.];
        let ((x, y), height) = place(&main, words, 656.);
        assert_eq!((x, y, height), (100 + 272 + 440 + 40, 2, 780.));
        // At the edge of a small screen of twice the pixels.
        let small = WindowPlacement {
            scale: 2.,
            work_area: Some(((0, 0), (1920, 1040))),
            ..main
        };
        let ((x, y), height) = place(&small, words, 656.);
        assert_eq!((x, y, height), (1920 - 1080, 0, 488.));
    }
}

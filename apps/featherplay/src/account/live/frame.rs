//! WebView2 owns the Google page on its COM thread. Rune owns the host HWND
//! and the toolbar, whose origin comes exclusively from WebView2's Source.
use super::{Step, can_open, check, current, methods};
use crate::account::{address::Address, session, webview};
use crate::ui::{Icon, body, button, icon_button, muted};
use crate::{Page, State};
use featherplay_platform::window::Handle;
use featherplay_store::Paths;
use rune::raw_window_handle::HasWindowHandle;
use rune::{El, NativeView, col, el, row};

pub(super) struct Frame {
    slot: NativeView,
    remote: Option<webview::Remote>,
    address: Address,
    back: bool,
    closing: bool,
}

impl Frame {
    pub(super) fn cancel(&mut self) {
        self.closing = true;
        if let Some(remote) = self.remote.take() {
            remote.close();
        }
    }
}

pub(super) fn open(s: &mut State) {
    if !can_open(s) {
        return;
    }
    let slot = NativeView::new();
    let Some(parent) = slot
        .window_handle()
        .ok()
        .and_then(|h| Handle::from_raw(h.as_raw()))
    else {
        s.account.message = Some(s.tr("The sign-in window didn't open"));
        return;
    };
    let start = if s.signed_in {
        webview::CHOOSER_URL
    } else {
        session::SIGN_IN_URL
    };
    s.account.transition(Step::Window);
    s.account.frame = Some(Frame {
        slot,
        remote: None,
        address: Address::default(),
        back: false,
        closing: false,
    });
    let revision = s.account.revision;
    let events = s.post();
    let done = s.post();
    let ready = s.post();
    s.transport.runtime.spawn_blocking(move || {
        let opened = webview::open(
            parent,
            webview::Room::default(),
            Paths::resolve().cache.join("webview2"),
            start,
            move |event| {
                events.send(move |s: &mut State| {
                    if s.account.revision == revision
                        && let Some(frame) = &mut s.account.frame
                    {
                        match event {
                            webview::Event::Address(address) => frame.address = address,
                            webview::Event::CanGoBack(can) => frame.back = can,
                            webview::Event::Closing => frame.closing = true,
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

fn finish(s: &mut State, revision: u64, result: webview::Outcome) {
    s.account.frame = None;
    if !current(s, revision) {
        return;
    }
    let message = match result {
        webview::Outcome::SignedIn(header) => return check(s, header),
        webview::Outcome::Cancelled => None,
        webview::Outcome::NotSignedIn => {
            Some("It closed before you finished signing in. Try again when you're ready.")
        }
        webview::Outcome::Failed => Some("The sign-in window didn't open"),
    };
    methods(s);
    s.account.message = message.map(|m| s.tr(m));
}

pub(super) fn view(s: &State) -> El {
    let t = &s.theme;
    let Some(frame) = &s.account.frame else {
        return muted(t, &s.tr("Loading"));
    };
    let revision = s.account.revision;
    let mut toolbar = row().gap(8.).center_y();
    if frame.back {
        toolbar = toolbar.child(
            icon_button(t, "account-window-back", &s.tr("Back"), Icon::Back, false).on_press(
                move |s: &mut State| {
                    if current(s, revision)
                        && let Some(remote) = s.account.frame.as_ref().and_then(|f| f.remote)
                    {
                        remote.back();
                    }
                },
            ),
        );
    }
    let address = &frame.address;
    let origin = if address.host.is_empty() {
        s.tr("Loading")
    } else {
        let scheme = if address.secure { "https" } else { "http" };
        format!("{scheme}://{}", address.host)
    };
    let mut status = body(t, &origin).w_full().max_lines(0).wrap_anywhere();
    if !address.secure && !address.host.is_empty() {
        status = status.color(t.danger);
    }
    if address.google {
        toolbar = toolbar.child(muted(t, &s.tr("Google's page")).min_w(0.).grow(1.));
    }
    toolbar = toolbar
        .child(
            button(t, "account-window-reload", &s.tr("Reload"), false).on_press(
                move |s: &mut State| {
                    if current(s, revision)
                        && let Some(remote) = s.account.frame.as_ref().and_then(|f| f.remote)
                    {
                        remote.reload();
                    }
                },
            ),
        )
        .child(
            button(t, "account-window-cancel", &s.tr("Cancel"), false).on_press(
                move |s: &mut State| {
                    if s.page == Page::Account && current(s, revision) {
                        s.account.cancel();
                        methods(s);
                    }
                },
            ),
        );
    let page = col()
        .grow(1.)
        .min_h(0.)
        .gap(8.)
        .child(toolbar)
        .child(status);
    if frame.closing {
        page.child(muted(t, &s.tr("Checking the session…")))
    } else {
        page.child(
            el().key("account-webview")
                .w_full()
                .grow(1.)
                .min_h(0.)
                .native_view(&frame.slot),
        )
    }
}

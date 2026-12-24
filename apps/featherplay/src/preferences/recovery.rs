//! A playback failure keeps its action until dismissed or superseded. The
//! built-in Last.fm key is independent of the current music account.
use std::sync::Arc;

use featherplay_controller::{
    catalog::Source,
    controller::{AccountAction, AccountEvent, Action, Change, UiEvent},
    updates::Help,
};
use featherplay_core::{failure, tr};
use rune::{El, col, row};

use crate::{Page, State, account, menus, ui};

#[derive(Default)]
pub(crate) struct Recovery {
    playback: Option<Arc<Problem>>,
    lastfm: Option<Arc<Problem>>,
    held: Vec<Arc<Problem>>,
    told: bool,
    age_shown: bool,
}

enum Problem {
    Dns(&'static str),
    Helpers(&'static str),
    Stopped(&'static str, Help),
    Age(bool),
    Held(String),
    Lastfm,
}

pub(crate) fn event(s: &mut State, event: &UiEvent) {
    let r = &mut s.recovery;
    if s.settings.dns_over_https && matches!(r.playback.as_deref(), Some(Problem::Dns(_))) {
        r.playback = None;
    }
    match event {
        UiEvent::Account { .. }
        | UiEvent::Identity(_)
        | UiEvent::AskIdentity
        | UiEvent::Unreachable => {
            r.playback = None;
        }
        UiEvent::Stopped {
            text,
            help: Some(help),
        } => {
            r.playback = Some(Arc::new(Problem::Stopped(text, help.clone())));
        }
        UiEvent::Stopped { text, help: None } => s.notice(*text),
        UiEvent::HelpersFailed(text) => r.playback = Some(Arc::new(Problem::Helpers(text))),
        UiEvent::FilesHeld(text) => r.held.push(Arc::new(Problem::Held(text.clone()))),
        UiEvent::RefusedByDns(text) if !s.settings.dns_over_https => {
            r.playback = Some(Arc::new(Problem::Dns(text)));
        }
        UiEvent::AgeRestricted { signed_in } => {
            if matches!(r.playback.as_deref(), Some(Problem::Age(_))) {
                return;
            }
            if r.age_shown || r.playback.is_some() || s.hidden || s.desktop.hidden {
                s.notice(failure::age_restricted(*signed_in));
            } else {
                r.playback = Some(Arc::new(Problem::Age(*signed_in)));
            }
        }
        UiEvent::LastfmKeyRefused if !r.told => {
            r.lastfm.get_or_insert_with(|| Arc::new(Problem::Lastfm));
        }
        UiEvent::AccountNotice(
            AccountEvent::LastfmRefused { builtin: false, .. }
            | AccountEvent::LastfmKeys { custom: true },
        ) => r.lastfm = None,
        _ => {}
    }
}

fn visible(s: &State) -> Option<&Arc<Problem>> {
    let problem = s
        .recovery
        .playback
        .as_ref()
        .or(s.recovery.held.first())
        .or(s.recovery.lastfm.as_ref())?;
    if s.hidden
        || s.desktop.hidden
        || (!cfg!(feature = "probe") && s.desktop.window.is_none())
        || s.confirm_close
        || menus::visible(s)
        || account::pending(s)
        || s.page == Page::Account
        || s.preferences.editing()
        || s.toast.is_some()
    {
        return None;
    }
    Some(problem)
}

fn setting(s: &mut State, label: &'static str) {
    super::search(s, s.tr(label));
    s.navigate(Page::Settings);
}

// Recovery needs no signed-in session. A failed visitor client also yields
// Unreachable, even though there is no session to accept a catalog write.
fn same_account(s: &State, source: &Arc<Source>) -> bool {
    Arc::ptr_eq(source, &s.source())
        && match source.as_ref() {
            Source::Unreachable => matches!(s.transport.catalog.source(), Source::Unreachable),
            _ => s.transport.catalog.accepts_write(source),
        }
}

impl Problem {
    fn shown(self: &Arc<Self>, s: &mut State) {
        if !visible(s).is_some_and(|current| Arc::ptr_eq(current, self)) {
            return;
        }
        match self.as_ref() {
            Self::Lastfm if !s.recovery.told => {
                s.recovery.told = s.send(Action::Account(AccountAction::LastfmRefusalShown));
            }
            Self::Age(_) => s.recovery.age_shown = true,
            _ => {}
        }
    }

    fn labels(&self) -> (&str, &'static str) {
        match self {
            Self::Dns(text) => (text, failure::look_up_directly()),
            Self::Helpers(text) => (text, tr!("Copy diagnostics")),
            Self::Stopped(text, help) => (text, help.label),
            // Only a restart helps, which is the person's to time, or nothing does: no button
            // but Close.
            Self::Held(text) => (text, ""),
            Self::Age(true) => (failure::age_restricted(true), tr!("Verify on YouTube")),
            Self::Age(false) => (failure::age_restricted(false), tr!("Sign in")),
            Self::Lastfm => (
                tr!(
                    "Last.fm refused featherplay's key. Add your own API key under API settings, or use ListenBrainz below."
                ),
                tr!("Last.fm API settings"),
            ),
        }
    }

    fn act(&self, s: &mut State) {
        match self {
            Self::Dns(_) if !s.settings.dns_over_https => {
                super::save(s, Change::DnsOverHttps(true));
            }
            Self::Helpers(_) if !cfg!(feature = "probe") => super::services::copy_diagnostics(s),
            #[cfg(not(feature = "probe"))]
            Self::Stopped(_, help) if help.restart => {
                if !super::update::restart(s) {
                    setting(s, "Check for updates");
                }
            }
            Self::Stopped(_, help) if !cfg!(feature = "probe") => {
                super::services::open(s, &help.url)
            }
            Self::Age(true) if !cfg!(feature = "probe") => {
                super::services::open(s, "https://myaccount.google.com/age-verification");
            }
            Self::Age(false) => s.navigate(Page::Account),
            Self::Lastfm => setting(s, "Last.fm API settings"),
            _ => {}
        }
    }

    // A queued press belongs only to the notice and account it was drawn for.
    fn dismiss(self: &Arc<Self>, s: &mut State) -> bool {
        if !visible(s).is_some_and(|current| Arc::ptr_eq(current, self)) {
            return false;
        }
        match self.as_ref() {
            Self::Lastfm => s.recovery.lastfm = None,
            Self::Held(_) => drop(s.recovery.held.remove(0)),
            _ => s.recovery.playback = None,
        }
        true
    }
}

pub(crate) fn overlay(s: &State, width: f32, _height: f32, above: f32) -> Option<El> {
    let problem = visible(s)?;
    let (text, action) = problem.labels();
    let t = &s.theme;
    let displayed = problem.clone();
    let primary = problem.clone();
    let close = problem.clone();
    let source = s.source();
    let mut actions = row().flex_wrap().gap(6.).center_y().child(
        ui::button(t, "recovery-action", action, true).on_press(move |s: &mut State| {
            if (matches!(primary.as_ref(), Problem::Lastfm) || same_account(s, &source))
                && primary.dismiss(s)
            {
                primary.act(s);
            }
        }),
    );
    if matches!(problem.as_ref(), Problem::Lastfm) {
        let brainz = problem.clone();
        actions = actions.child(
            ui::button(
                t,
                "recovery-brainz",
                &s.tr("Scrobble to ListenBrainz"),
                false,
            )
            .on_press(move |s: &mut State| {
                if brainz.dismiss(s) {
                    setting(s, "ListenBrainz token");
                }
            }),
        );
    }
    let w = (width - 64.).min(560.);
    let key = match problem.as_ref() {
        Problem::Lastfm => "lastfm-refused",
        Problem::Age(_) => "age-restricted",
        Problem::Held(_) => "files-held",
        _ => "playback-failed",
    };
    Some(
        crate::wheel::rises(col(), key, 1)
            .key(key)
            .pin(Some((width - w) * 0.5), None, None, Some(above))
            .w(w)
            .px(16.)
            .py(12.)
            .gap(8.)
            .radius(12.)
            .fill(t.raised)
            .border(1., t.border)
            .hit()
            .role("status")
            .label(text)
            .on_unmount(|s: &mut State, tx| {
                s.wheel.card_rise[1] = 0.;
                tx.live_only();
            })
            .on_visible(move |s: &mut State, on_screen, _| {
                if on_screen {
                    displayed.shown(s);
                }
            })
            .child(
                row()
                    .gap(8.)
                    .center_y()
                    .child(
                        ui::body(t, text)
                            .grow(1.)
                            .min_w(0.)
                            .max_lines(0)
                            .wrap_anywhere(),
                    )
                    .child(
                        ui::icon_button(
                            t,
                            "recovery-close",
                            &s.tr("Close"),
                            ui::Icon::Close,
                            false,
                        )
                        .on_press(move |s: &mut State| {
                            close.dismiss(s);
                        }),
                    ),
            )
            .children((!action.is_empty()).then_some(actions)),
    )
}

#[cfg(all(test, feature = "probe"))]
mod tests {
    use super::*;
    use rune::{Env, tooling::HeadlessScopeGuard};

    #[test]
    fn helper_and_update_actions_survive_ordinary_notices() {
        let mut s = crate::probe::start("settings", true).unwrap();
        s.event(UiEvent::HelpersFailed("helpers"));
        s.event(UiEvent::Toast("other"));
        assert!(visible(&s).is_none());
        s.dismiss_notice();
        assert_eq!(
            visible(&s).unwrap().labels(),
            ("helpers", tr!("Copy diagnostics"))
        );
        for restart in [false, true] {
            let help = Help {
                label: if restart {
                    "Restart to update"
                } else {
                    "Details"
                },
                url: "https://example.invalid/details".into(),
                restart,
            };
            s.event(UiEvent::Stopped {
                text: "stopped",
                help: Some(help.clone()),
            });
            assert!(
                matches!(visible(&s).unwrap().as_ref(), Problem::Stopped("stopped", actual) if actual == &help)
            );
        }
    }

    #[test]
    fn held_files_are_told_until_dismissed() {
        let _scope = HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("still-home", true).unwrap();
        s.event(UiEvent::FilesHeld("damaged".into()));
        s.event(UiEvent::FilesHeld("held".into()));
        s.event(UiEvent::Account { signed_in: true });
        s.event(UiEvent::HelpersFailed("helpers"));
        let mut rt = crate::shell::app(s).headless_runtime((480., 600.), Env::new(true, 1.));
        rt.frame(0.);
        rt.click("recovery-close");
        rt.frame(60.);
        assert!(rt.find("files-held").is_some(), "gone by itself");
        assert!(rt.find("recovery-action").is_none());
        for text in ["damaged", "held"] {
            assert_eq!(visible(&rt.state).unwrap().labels().0, text);
            rt.click("recovery-close");
            rt.frame(0.02);
        }
        assert!(rt.find("files-held").is_none());
    }

    #[test]
    fn direct_lookup_needs_a_current_press_even_when_disconnected() {
        let _scope = HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("settings", true).unwrap();
        let mut actions = s.transport.capture_actions();
        s.dismiss_notice();
        s.settings.dns_over_https = false;
        s.event(UiEvent::RefusedByDns(failure::songs_refused_by_network()));
        let stale = visible(&s).unwrap().clone();
        let old = s.source();
        s.transport.catalog.set(Source::Unreachable);
        assert!(!same_account(&s, &old));
        s.event(UiEvent::Unreachable);
        s.event(UiEvent::RefusedByDns(failure::songs_refused_by_network()));
        assert!(!stale.dismiss(&mut s));
        let mut rt = crate::shell::app(s).headless_runtime((480., 600.), Env::new(true, 1.));
        rt.frame(0.);
        assert!(!rt.state.settings.dns_over_https);
        assert!(actions.is_empty());
        rt.click("recovery-action");
        assert!(rt.state.settings.dns_over_https);
        assert!(matches!(
            actions.try_recv(),
            Ok(Action::Account(AccountAction::Set(Change::DnsOverHttps(
                true
            ))))
        ));
        assert!(rt.find("recovery-action").is_none());
    }

    #[test]
    fn lastfm_waits_for_a_visible_notice_and_only_acknowledges_it_once() {
        let _scope = HeadlessScopeGuard::enter();
        let mut s = crate::probe::start("settings", false).unwrap();
        let mut actions = s.transport.capture_actions();
        s.desktop.hidden = true;
        s.event(UiEvent::LastfmKeyRefused);
        s.event(UiEvent::Account { signed_in: true });
        let mut rt = crate::shell::app(s).headless_runtime((480., 600.), Env::new(false, 1.));
        rt.frame(0.);
        assert!(rt.find("lastfm-refused").is_none());
        while let Ok(action) = actions.try_recv() {
            assert!(!matches!(
                action,
                Action::Account(AccountAction::LastfmRefusalShown)
            ));
        }
        rt.update(|s, _| {
            s.desktop.hidden = false;
            s.confirm_close = true;
        });
        rt.frame(0.02);
        assert!(rt.find("lastfm-refused").is_none());
        rt.update(|s, _| {
            s.confirm_close = false;
            s.dismiss_notice();
        });
        rt.frame(0.02);
        assert!(rt.find("lastfm-refused").is_some());
        // Rune delivers on_visible on the frame after layout.
        rt.frame(0.02);
        let sent = actions.try_recv();
        assert!(
            matches!(sent, Ok(Action::Account(AccountAction::LastfmRefusalShown))),
            "unexpected acknowledgement: {sent:?}"
        );
        rt.click("recovery-brainz");
        assert_eq!(
            rt.state.preferences.search.text,
            rt.state.tr("ListenBrainz token")
        );
        rt.update(|s, _| s.event(UiEvent::LastfmKeyRefused));
        rt.frame(0.02);
        assert!(rt.find("lastfm-refused").is_none());
        assert!(actions.is_empty());
    }
}

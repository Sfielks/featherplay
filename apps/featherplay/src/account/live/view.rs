use super::{Step, current, launch, load, methods, paste_session, pick, send};
use crate::ui::{Icon, body, button, hit, muted, scroll, section, title};
use crate::{Page, State};
use featherplay_controller::{catalog::Source, controller::Action};
use featherplay_core::{text::plain, tr};
use rune::{El, Tx, col, row};

fn press(s: &State, control: El, action: impl Fn(&mut State) + Send + Sync + 'static) -> El {
    let revision = s.account.revision;
    control.on_press(move |s: &mut State| {
        if s.page == Page::Account && current(s, revision) {
            action(s);
        }
    })
}

fn choice(s: &State, id: &str, label: &'static str, action: fn(&mut State)) -> El {
    press(s, button(&s.theme, id, &s.tr(label), false), action)
}

pub(in crate::account) fn page(s: &State, width: f32) -> Option<El> {
    let t = &s.theme;
    let a = &s.account;
    let source = a.source.as_deref()?;
    if matches!(source, Source::Fixtures(_)) {
        return None;
    }
    let heading = match a.step {
        Step::Methods | Step::Browser(_) | Step::Paste | Step::Checking => "Sign in to featherplay",
        Step::ConfirmOut =>
        /* tr */
        {
            "Sign out?"
        }
        _ if a.ask => "Choose an account",
        _ => "Account",
    };
    let mut content = col()
        .w_full()
        .max_w(620.)
        .gap(14.)
        .child(title(t, &s.tr(heading), 28.).w_full().max_lines(0));
    if a.unsaved {
        content = content.child(
            body(
                t,
                &s.tr("Your sign-in works for this run only. featherplay couldn’t save it."),
            )
            .w_full()
            .max_lines(0),
        );
    }
    if let Some(message) = &a.message {
        content = content.child(body(t, message).color(t.danger).w_full().max_lines(0));
    }
    let panel = match &a.step {
        Step::Manage => manage(s, source, width),
        Step::Methods => sign_in(s, source),
        Step::Browser(name) => col().gap(12.)
            .child(body(t, &tr!("Sign in in {}, then close that window. featherplay picks up the session once it's closed.", name)).w_full().max_lines(0))
            .child(choice(s, "account-cancel-browser", "Cancel", |s| {
                s.account.cancel();
                methods(s);
            })),
        Step::Paste => col().gap(12.).child(muted(t, &s.tr("Checking…")))
            .child(choice(s, "account-cancel-paste", "Cancel", methods)),
        Step::Checking | Step::Accepted => muted(t, &s.tr("Checking the session…")),
        Step::Switching(_) => muted(t, &s.tr("Switching accounts…")),
        Step::Reconnecting => muted(t, &s.tr("Reconnecting…")),
        Step::SigningOut => muted(t, &s.tr("Signing out…")),
        Step::ConfirmOut => col().gap(12.)
            .child(body(t, &s.tr("This removes the saved sign-in shared by your featherplay profiles on this device and clears the library cache.")).w_full().max_lines(0))
            .child(choice(s, "account-cancel-out", "Cancel", super::enter))
            .child(choice(s, "account-confirm-out", /* tr */ "Confirm sign out", |s| {
                if let Some(action) = s.account.confirm_out() {
                    send(s, action);
                }
            })),
        #[cfg(windows)]
        Step::Window => return Some(super::frame::view(s)),
    };
    Some(scroll("account-page").child(content.child(panel)))
}

fn manage(s: &State, source: &Source, width: f32) -> El {
    let a = &s.account;
    let t = &s.theme;
    let mut panel = col().gap(12.);
    match source {
        Source::Unreachable => {
            panel = panel
                .child(
                    body(
                        t,
                        &s.tr("Can’t reach the music service. Your sign-in is still saved."),
                    )
                    .w_full()
                    .max_lines(0),
                )
                .child(choice(s, "account-reconnect", "Try again", |s| {
                    s.account.transition(Step::Reconnecting);
                    send(s, Action::Reconnect);
                }));
        }
        Source::Live(_) => {
            if !a.ask {
                panel = panel.child(section(t, &s.tr("Signed in")));
            }
            if a.loading.is_some() {
                panel = panel.child(muted(t, &s.tr("Loading accounts…")));
            } else {
                for item in &a.identities {
                    let name = plain(item.name.trim());
                    let detail = item
                        .handle
                        .as_deref()
                        .or_else(|| (!item.has_channel).then(|| tr!("No channel")))
                        .or(item.byline.as_deref())
                        .unwrap_or_default()
                        .trim();
                    let mut label = name.to_string();
                    let mut lines = col().grow(1.).min_w(0.).child(title(t, &name, 15.));
                    if !detail.is_empty() {
                        label.push_str(" · ");
                        label.push_str(detail);
                        lines = lines.child(muted(t, detail));
                    }
                    if a.ask && item.active {
                        label.push_str(" · ");
                        label.push_str(&s.tr("Default"));
                    }
                    let mut entry = if item.active && !a.ask {
                        let label = format!("{label} · {}", s.tr("Current account"));
                        row().label(&label).center_y().radius(8.).fill(t.active)
                    } else {
                        // The key is the account's own, not the place's, so a press
                        // ends when another comes there.
                        let key = format!("account-pick-{}", item.identity.key());
                        let identity = item.identity.clone();
                        press(s, hit(t, &key, &label), move |s| pick(s, &identity))
                    };
                    // Account photos must stay out of the public cover disk cache.
                    if width >= 240.
                        && let Some(initial) = name.chars().next()
                    {
                        entry = entry.child(
                            row()
                                .size(36., 36.)
                                .center()
                                .radius(18.)
                                .fill(t.raised)
                                .child(title(t, &initial.to_uppercase().to_string(), 16.)),
                        );
                    }
                    entry = entry.child(lines);
                    if item.active {
                        entry = entry.child(Icon::Check.element(20., t.accent));
                    }
                    panel = panel.child(entry.gap(12.).px(12.).py(8.).w_full());
                }
                panel = panel.child(choice(
                    s,
                    "account-refresh",
                    if a.identities.is_empty() {
                        "Try again"
                    } else {
                        /* tr */
                        "Refresh accounts"
                    },
                    load,
                ));
            }
            if a.ask && a.loading.is_none() {
                panel = panel.child(choice(
                    s,
                    "account-default",
                    /* tr */ "Use default account",
                    super::use_default,
                ));
            } else if !a.ask {
                panel = panel.child(choice(
                    s,
                    "account-switch",
                    "Switch Google account",
                    methods,
                ));
            }
        }
        _ => return panel.child(choice(s, "account-sign-in", "Sign in", methods)),
    }
    panel.child(choice(s, "account-out", "Sign out", |s| {
        s.account.transition(Step::ConfirmOut);
    }))
}

fn sign_in(s: &State, source: &Source) -> El {
    let t = &s.theme;
    let a = &s.account;
    let switching = matches!(source, Source::Live(_));
    let intro = if a.expired {
        /* tr */
        "Your session expired. Sign in again to restore your library."
    } else if switching {
        /* tr */
        "Signing in replaces the account shared by your featherplay profiles on this device."
    } else {
        "Bring your library, playlists and likes. Search, radio and everything else already work without an account."
    };
    let mut panel = col()
        .gap(12.)
        .child(body(t, &s.tr(intro)).w_full().max_lines(0));
    #[cfg(windows)]
    {
        panel = panel.child(press(
            s,
            button(t, "account-window", &s.tr("Sign in with Google"), true),
            super::frame::open,
        ));
    }
    panel = panel.child(section(t, &s.tr("Use your browser")));
    if let Some(offers) = &a.offers {
        if offers.found.is_empty() {
            panel = panel.child(
                muted(t, &s.tr("None found that featherplay can open"))
                    .w_full()
                    .max_lines(0),
            );
        } else {
            panel = panel.child(
                muted(t, &s.tr("In your own browser, with a temporary profile"))
                    .w_full()
                    .max_lines(0),
            );
            if offers.default_unusable {
                panel = panel.child(
                    muted(t, &s.tr("Your default browser can't be used to sign in"))
                        .w_full()
                        .max_lines(0),
                );
            }
            for (i, offer) in offers.found.iter().enumerate() {
                let name = offer.browser.name;
                let entry = if offer.blocked.is_some() {
                    muted(t, &tr!("{} on this PC is set to keep apps from reading its sign-in, so featherplay can't use it. Pasting from any browser works without it.", name)).w_full().max_lines(0)
                } else {
                    let label = tr!("Use {}", name);
                    let preferred = offers.preferred == Some(i);
                    press(
                        s,
                        button(
                            t,
                            &format!("account-browser-{}", offer.browser.id),
                            &label,
                            preferred,
                        ),
                        move |s| launch(s, i),
                    )
                };
                panel = panel.child(entry);
            }
        }
        if offers.found.iter().all(|o| o.blocked.is_some()) {
            panel = panel.child(choice(s, "account-rescan", "Try again", methods));
        }
    } else {
        panel = panel.child(muted(t, &s.tr("Looking for browsers…")));
    }
    panel = panel.child(choice(s, "account-paste", "Paste from any browser", |s| {
        s.account.show_paste = !s.account.show_paste;
        s.account.message = None;
    }));
    if a.show_paste {
        let shortcut = if cfg!(target_os = "macos") {
            "⌥⌘I"
        } else {
            "F12"
        };
        let help = tr!(
            "Sign in at music.youtube.com in a private window. Press {} and open Network. Filter for browse, reload the page, then right-click the browse request and choose Copy as cURL.",
            shortcut
        );
        let revision = a.revision;
        panel = panel.child(body(t, &help).w_full().max_lines(0))
            .child(muted(t, &s.tr("A cookie header or cookies.txt works too. Keep this private and clear your clipboard afterwards.")).w_full().max_lines(0))
            .child(button(t, "account-submit-paste", &s.tr("Paste and sign in"), true)
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    if s.page == Page::Account && current(s, revision) && s.account.show_paste {
                        paste_session(s, tx);
                    }
                }));
    }
    if let Some(offers) = &a.offers {
        let storage = if !offers.storage {
            /* tr */
            "The secure store is unavailable. Your session lasts until featherplay closes."
        } else if cfg!(windows) {
            "featherplay never sees your password. It keeps only the session, in Windows Credential Manager, and you can sign out any time."
        } else if cfg!(target_os = "macos") {
            "featherplay never sees your password. It keeps only the session, in your login keychain, and you can sign out any time."
        } else {
            "featherplay never sees your password. It keeps only the session, in your keyring, and you can sign out any time."
        };
        panel = panel.child(muted(t, &s.tr(storage)).w_full().max_lines(0));
    }
    if switching {
        panel.child(choice(s, "account-cancel-switch", "Cancel", |s| {
            s.account.transition(Step::Manage);
            super::enter(s);
        }))
    } else {
        panel.child(choice(
            s,
            "account-guest",
            "Continue without signing in",
            |s| s.navigate(Page::Home),
        ))
    }
}

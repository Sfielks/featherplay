//! Controller notices are the authority on service availability. A stored
//! preference alone does not mean a connection or a local server is running.
mod preview;

use featherplay_controller::{
    controller::{
        AccountAction, AccountEvent, Action, Change, LastfmStatus, ListenBrainzStatus,
        LocalApiNotice, LocalApiStatus, UiEvent,
    },
    diagnostics,
    presence::Status,
    updates,
};
use featherplay_store::{DiscordOptions, DiscordStatusText, DiscordTime, Paths};
use rune::{Cx, El, col, row};

use super::{Form, Page, State, editor::Field, options, save, switch_control};
use crate::ui::{body, button};

#[derive(Default)]
pub(super) struct Services {
    pub(super) discord: Option<Status>,
    local: Option<LocalApiNotice>,
    lastfm: Option<LastfmStatus>,
    custom_keys: bool,
    brainz: Option<ListenBrainzStatus>,
    refused: bool,
    waiting: Option<usize>,
    regenerate: bool,
}

pub(super) fn leave(s: &mut State) {
    s.preferences.services.regenerate = false;
}

pub(super) fn refresh(s: &mut State) {
    if cfg!(feature = "probe") {
        return;
    }
    s.preferences.services.regenerate = false;
    for action in [
        AccountAction::LastfmStatus,
        AccountAction::DiscordCheck,
        AccountAction::LocalApiCheck,
    ] {
        if !s.send(Action::Account(action)) {
            break;
        }
    }
}

pub(super) fn event(s: &mut State, event: &UiEvent) {
    if cfg!(feature = "probe") {
        return;
    }
    let status = &mut s.preferences.services;
    match event {
        UiEvent::Discord(v) => status.discord = Some(*v),
        UiEvent::LocalApi(notice) => status.local = Some(notice.clone()),
        UiEvent::LastfmKeyRefused => status.refused = true,
        UiEvent::AccountNotice(AccountEvent::LastfmKeys { custom }) => status.custom_keys = *custom,
        UiEvent::AccountNotice(AccountEvent::LastfmRefused { builtin, waiting }) => {
            status.refused = *builtin;
            status.waiting = *waiting;
        }
        UiEvent::AccountNotice(AccountEvent::Lastfm(v, message)) => {
            if *v == LastfmStatus::SignedIn && status.lastfm == Some(LastfmStatus::Finishing) {
                s.settings.lastfm_enabled = true;
            }
            status.lastfm = Some(*v);
            if let Some(message) = message {
                s.notice(message.clone());
            }
        }
        UiEvent::AccountNotice(AccountEvent::ListenBrainz(v, message)) => {
            if *v == ListenBrainzStatus::SignedIn
                && status.brainz == Some(ListenBrainzStatus::Checking)
            {
                s.settings.listenbrainz_enabled = true;
            }
            status.brainz = Some(*v);
            if let Some(message) = message {
                s.notice(message.clone());
            }
        }
        _ => {}
    }
}

impl Form<'_> {
    pub(super) fn action(
        &mut self,
        id: &str,
        label: &'static str,
        action: impl Fn(&mut State) + 'static,
    ) {
        self.entries.push(
            button(&self.s.theme, id, &self.s.tr(label), false)
                .self_start()
                .on_press(action),
        );
    }
}

pub(super) fn account(f: &mut Form<'_>) {
    f.link("Music account", Page::Account);
    if !cfg!(feature = "probe") {
        f.toggle(
            "Add what I play to my history",
            |p| p.play_history,
            Change::PlayHistory,
        );
    }
}

pub(super) fn scrobbling(f: &mut Form<'_>) {
    if !cfg!(feature = "probe") {
        scrobblers(f);
        f.finish_group();
    }
    if f.matches("Listening stats")
        || f.matches("Past listens")
        || f.matches("Clear listening stats")
    {
        f.entries.push(crate::stats::settings(f.s, f.width));
    }
    if f.s.settings.keep_listening_stats {
        f.link("Stats", Page::Stats);
    }
}

pub(super) fn connection(f: &mut Form<'_>) {
    f.finish_group();
    if cfg!(feature = "probe") {
        f.link("Listen together", Page::Room);
        return;
    }
    f.heading("Connection");
    f.toggle(
        "Look up YouTube directly",
        |p| p.dns_over_https,
        Change::DnsOverHttps,
    );
    f.edit(Field::Proxy);
    if f.matches("Proxy") {
        f.note(
            &f.s.tr("Enter an HTTP, HTTPS or SOCKS address. Leave blank to use the system proxy."),
        );
        if !f.s.settings.proxy.is_empty() {
            f.action(
                "pref-clear-proxy-auth",
                /* tr */ "Clear proxy credentials",
                |s| {
                    super::save(s, Change::ProxyAuth(None));
                },
            );
        }
    }
    f.finish_group();
    f.link("Listen together", Page::Room);
}

fn scrobblers(f: &mut Form<'_>) {
    let s = f.s;
    let status = &s.preferences.services;
    f.toggle("Scrobble", |p| p.scrobbling, Change::Scrobbling);
    if s.settings.scrobbling {
        f.toggle(
            "Scrobble other media",
            |p| p.scrobble_other_media,
            Change::ScrobbleOtherMedia,
        );
        f.toggle(
            "Use alternative titles",
            |p| p.alternative_titles,
            Change::AlternativeTitles,
        );
        f.toggle(
            "Use alternative artists",
            |p| p.alternative_artists,
            Change::AlternativeArtists,
        );
    }
    f.finish_group();
    if f.matches("Services") {
        f.action("pref-services-refresh", "Refresh", refresh);
    }
    if f.matches("Scrobble to Last.fm") {
        f.entries.push(body(&s.theme, "Last.fm"));
        if let Some(n) = status.waiting {
            f.note(&featherplay_core::trn!(
                "Not sending · {n} scrobble waiting. Last.fm takes scrobbles up to 14 days old."
                    | "Not sending · {n} scrobbles waiting. Last.fm takes them up to 14 days old."
                        % n
            ));
        } else if status.refused {
            f.note(&s.tr("Last.fm isn't taking scrobbles"));
        }
        match status.lastfm {
            None => f.action(
                "pref-lastfm-status",
                /* tr */ "Check connection",
                refresh,
            ),
            Some(LastfmStatus::SignedOut) => f.action("pref-lastfm-connect", "Connect", |s| {
                s.send(Action::Account(AccountAction::LastfmConnect));
            }),
            Some(LastfmStatus::Opening) => f.note(&s.tr("Opening Last.fm in your browser…")),
            Some(LastfmStatus::Waiting) => {
                f.note(&s.tr(
                    "Approve featherplay on the Last.fm page in your browser, then come back here.",
                ));
                f.action("pref-lastfm-approved", "I've approved it", |s| {
                    s.send(Action::Account(AccountAction::LastfmApproved));
                });
                f.action("pref-lastfm-cancel", "Cancel", |s| {
                    s.send(Action::Account(AccountAction::LastfmCancel));
                });
            }
            Some(LastfmStatus::Finishing) => f.note(&s.tr("Connecting…")),
            Some(LastfmStatus::SignedIn) => {
                f.toggle(
                    "Scrobble to Last.fm",
                    |p| p.lastfm_enabled,
                    Change::Scrobble,
                );
                f.action(
                    "pref-lastfm-disconnect",
                    /* tr */ "Disconnect Last.fm",
                    |s| {
                        if s.send(Action::Account(AccountAction::LastfmSignOut)) {
                            s.settings.lastfm_enabled = false;
                        }
                    },
                );
            }
        }
    }
    f.edit(Field::Lastfm);
    if f.matches("Last.fm API settings") {
        f.note(&s.tr("Saving signs you out of Last.fm."));
        if status.custom_keys {
            f.action(
                "pref-keys-remove",
                /* tr */ "Remove API key and disconnect Last.fm",
                |s| {
                    if s.send(Action::Account(AccountAction::LastfmKeys(None))) {
                        s.preferences.editor = None;
                        s.settings.lastfm_enabled = false;
                    }
                },
            );
        }
    }
    if f.matches("Scrobble to ListenBrainz") || f.matches("ListenBrainz token") {
        match status.brainz {
            Some(ListenBrainzStatus::SignedIn) => {
                f.toggle(
                    "Scrobble to ListenBrainz",
                    |p| p.listenbrainz_enabled,
                    Change::ListenBrainz,
                );
                f.action(
                    "pref-brainz-disconnect",
                    /* tr */ "Disconnect ListenBrainz",
                    |s| {
                        if s.send(Action::Account(AccountAction::ListenbrainzRemove)) {
                            s.settings.listenbrainz_enabled = false;
                        }
                    },
                );
            }
            Some(ListenBrainzStatus::Checking) => {
                f.note(&s.tr("Checking the token with ListenBrainz…"))
            }
            None => f.action("pref-brainz-status", "Check connection", refresh),
            Some(ListenBrainzStatus::SignedOut) => f.edit(Field::Brainz),
        }
    }
}

/// Whether there is a card to preview. A build without Discord's application
/// ID can never send one.
pub(super) fn shows_discord(s: &State) -> bool {
    s.preferences.services.discord != Some(Status::Unavailable)
}

pub(super) fn discord(f: &mut Form<'_>, cx: &Cx<State>, searching: bool) {
    let width = f.width;
    let card = preview::width(width, searching).filter(|_| shows_discord(f.s));
    if let Some(card) = card {
        f.width -= card + preview::GAP;
    }
    discord_options(f, card.is_some());
    f.finish_group();
    if let Some(card) = card {
        let rows = col()
            .w(f.width + 2. * f.inset)
            .self_start()
            .gap(20.)
            .children(std::mem::take(&mut f.groups));
        f.groups.push(
            row()
                .gap(preview::GAP)
                .child(rows)
                .child(preview::pane(f.s, cx, card)),
        );
        f.width = width;
    }
}

fn enabled(control: El, enabled: bool, action: impl Fn(&mut State) + 'static) -> El {
    if enabled {
        control.on_press(action)
    } else {
        control.disabled(true).layer_opacity(0.5)
    }
}

fn discord_options(f: &mut Form<'_>, beside: bool) {
    let s = f.s;
    let o = &s.settings.discord_options;
    let status = s.preferences.services.discord;
    let connected = status == Some(Status::Connected);
    // The full section has one entry for each paired option. Filtered
    // results can omit any row and never have a preview alongside them.
    let pair = |f: &mut Form<'_>, part: &'static str| {
        if beside
            && !s.theme.hover_held
            && let Some(entry) = f.entries.pop()
        {
            f.entries.push(crate::ui::motion::row(
                entry
                    .hit()
                    .hover(s.theme.overlay(0.039, 0.031))
                    .radius(8.)
                    .hover_group_shared(part),
            ));
        }
    };
    f.heading("Connection");
    if f.matches("Discord status") {
        let mut controls = options();
        if s.settings.discord && status == Some(Status::NotConnected) {
            controls = controls.child(
                button(&s.theme, "pref-discord-connect", &s.tr("Connect"), false).on_press(
                    |s: &mut State| {
                        s.send(Action::Account(AccountAction::DiscordConnect));
                    },
                ),
            );
        }
        let switch = enabled(
            switch_control(
                s,
                "pref-Discord status",
                "Discord status",
                s.settings.discord,
            ),
            status != Some(Status::Unavailable),
            |s| {
                save(s, Change::Discord(!s.settings.discord));
            },
        );
        let description = s.tr(match status {
            Some(Status::Unavailable) => "This build has no Discord app ID.",
            _ if !s.settings.discord => {
                "Show \"Listening to\" with the track on your Discord profile."
            }
            Some(Status::Connecting) => "Connecting to Discord…",
            Some(Status::Connected) => "Connected to Discord.",
            Some(Status::NotConnected) if o.auto_reconnect => {
                "Not connected. Discord isn't running; featherplay tries again while music plays."
            }
            Some(Status::NotConnected) => "Not connected. Discord isn't running, or it closed.",
            _ => "Off",
        });
        f.described_field(
            "Discord status",
            controls.child(switch),
            f.width < 310.,
            Some(description),
        );
        pair(f, preview::CARD);
    }
    if s.settings.discord {
        f.switch("Reconnect automatically", o.auto_reconnect, |p| {
            Change::DiscordOptions(DiscordOptions {
                auto_reconnect: !p.discord_options.auto_reconnect,
                ..p.discord_options.clone()
            })
        });
    }
    f.edit(Field::DiscordId);
    if !s.settings.discord {
        return;
    }
    f.heading("On your profile");
    f.switch("Play song button", o.play_button, |p| {
        Change::DiscordOptions(DiscordOptions {
            play_button: !p.discord_options.play_button,
            ..p.discord_options.clone()
        })
    });
    pair(f, preview::BUTTON);
    f.switch("Links", o.links, |p| {
        Change::DiscordOptions(DiscordOptions {
            links: !p.discord_options.links,
            ..p.discord_options.clone()
        })
    });
    pair(f, preview::LINKS);
    f.dropdown(
        "Time",
        o.time,
        [
            (DiscordTime::Bar, "Progress bar"),
            (DiscordTime::Elapsed, "Time elapsed only"),
            (DiscordTime::Off, "No time"),
        ],
        |p, time| {
            Change::DiscordOptions(DiscordOptions {
                time,
                ..p.discord_options.clone()
            })
        },
    );
    pair(f, preview::TIME);
    f.dropdown(
        "Status text",
        o.status_text,
        [
            (DiscordStatusText::App, "Listening to featherplay"),
            (DiscordStatusText::Artist, "Listening to the artist"),
            (DiscordStatusText::Title, "Listening to the song title"),
        ],
        |p, status_text| {
            Change::DiscordOptions(DiscordOptions {
                status_text,
                ..p.discord_options.clone()
            })
        },
    );
    pair(f, preview::STATUS);

    f.heading("Clearing");
    f.field(
        "Clear activity",
        enabled(
            button(&s.theme, "pref-discord-clear", &s.tr("Clear"), false)
                .label(s.tr("Clear activity")),
            connected,
            |s| {
                s.send(Action::Account(AccountAction::DiscordClear));
            },
        ),
        false,
    );
    pair(f, preview::ACTIVITY);
    let editing = s
        .preferences
        .editor
        .as_ref()
        .is_some_and(|e| e.field == Field::Minutes);
    if f.matches("Clear after a pause") {
        let switch = switch_control(
            s,
            "pref-Clear after a pause",
            "Clear after a pause",
            o.clear_on_pause,
        )
        .on_press(|s: &mut State| {
            let mut next = s.settings.discord_options.clone();
            next.clear_on_pause = !next.clear_on_pause;
            if save(s, Change::DiscordOptions(next))
                && s.preferences
                    .editor
                    .as_ref()
                    .is_some_and(|e| e.field == Field::Minutes)
            {
                s.preferences.editor = None;
            }
        });
        let mut controls = options().gap(8.).max_w(f.width);
        if !editing {
            controls = controls.child(minutes_stepper(s, f.width, f.filter.is_empty()));
        }
        f.push_field(
            "Clear after a pause",
            controls.child(switch),
            !editing && f.width < 520.,
        );
        pair(f, preview::ACTIVITY);
    }
    // The value between the buttons opens the editor. Keep the dedicated
    // row for searches that match Minutes independently of the pause option.
    if o.clear_on_pause && (editing || !f.filter.is_empty()) {
        f.edit(Field::Minutes);
        pair(f, preview::ACTIVITY);
    }
}

fn minutes_stepper(s: &State, width: f32, editable: bool) -> El {
    let o = &s.settings.discord_options;
    let minutes = o.clear_after_minutes.min(DiscordOptions::MAX_MINUTES);
    let step = |longer: bool| {
        let (id, sign, label) = if longer {
            ("pref-discord-longer", "+", "Longer")
        } else {
            ("pref-discord-shorter", "−", "Shorter")
        };
        enabled(
            button(&s.theme, id, sign, false).px(20.).label(s.tr(label)),
            o.clear_on_pause && step_minutes(minutes, longer) != minutes,
            move |s| {
                let mut next = s.settings.discord_options.clone();
                next.clear_after_minutes = step_minutes(next.clear_after_minutes, longer);
                save(s, Change::DiscordOptions(next));
            },
        )
    };
    let label = if minutes == 0 {
        s.tr("Right away")
    } else {
        featherplay_core::trn!("{n} min" | "{n} min" % minutes)
    };
    let value = body(&s.theme, &label).min_w(84.).align(rune::Align::Center);
    let value = if o.clear_on_pause && editable {
        crate::ui::hit(
            &s.theme,
            "pref-edit-Minutes",
            &format!("{} {}, {label}", s.tr("Edit"), s.tr("Minutes")),
        )
        .h(32.)
        .center()
        .child(value)
        .on_press(|s: &mut State, tx: &mut rune::Tx| Field::Minutes.begin(s, tx))
    } else if o.clear_on_pause {
        value
    } else {
        value.color(s.theme.dim)
    };
    options()
        .gap(8.)
        .max_w(width)
        .child(step(false))
        .child(value)
        .child(step(true))
}

fn step_minutes(minutes: u32, longer: bool) -> u32 {
    let presets = [0, 1, 2, 5, 10, 15, 20, 30, 60, 120];
    let next = if longer {
        presets.into_iter().find(|&m| m > minutes)
    } else {
        presets.into_iter().rev().find(|&m| m < minutes)
    };
    next.unwrap_or(minutes.min(DiscordOptions::MAX_MINUTES))
}

pub(super) fn local_api(f: &mut Form<'_>) {
    let s = f.s;
    let services = &s.preferences.services;
    f.toggle("API server", |p| p.local_api, Change::LocalApi);
    f.edit(Field::Port);
    if let Some(api) = &services.local
        && f.matches("API server")
    {
        match &api.status {
            LocalApiStatus::Running { port } => f.note(&format!("http://127.0.0.1:{port}")),
            LocalApiStatus::Failed(message) => f.note(message),
            LocalApiStatus::Off => {}
        }
        if s.settings.local_api && api.token.is_some() {
            f.action("pref-token-copy", /* tr */ "Copy token", |s| {
                let Some(token) = s
                    .preferences
                    .services
                    .local
                    .as_ref()
                    .and_then(|n| n.token.clone())
                else {
                    return;
                };
                let post = s.post();
                s.transport.runtime.spawn_blocking(move || {
                    let result = featherplay_platform::clipboard::copy_secret(token.as_str());
                    post.send(move |s: &mut State| {
                        s.notice(s.tr(if result.is_ok() {
                            "Token copied"
                        } else {
                            "Couldn't copy the token."
                        }))
                    });
                });
            });
            if services.regenerate {
                f.note(&s.tr("Apps using your current token will be disconnected."));
                f.action("pref-token-confirm", "Regenerate", |s| {
                    if s.send(Action::Account(AccountAction::LocalApiRegenerate)) {
                        s.preferences.services.regenerate = false;
                    }
                });
                f.action("pref-token-cancel", "Cancel", |s| {
                    s.preferences.services.regenerate = false
                });
            } else {
                f.action("pref-token-new", /* tr */ "Regenerate token…", |s| {
                    s.preferences.services.regenerate = true
                });
            }
        }
    }
    f.toggle("Amuse", |p| p.amuse, Change::Amuse);
    if f.matches("Amuse") {
        f.note(&s.tr("Any app on this PC can see what’s playing without a token."));
        if let Some(LocalApiStatus::Failed(message)) = services.local.as_ref().map(|n| &n.amuse) {
            f.note(message);
        }
    }
}

pub(super) fn about(f: &mut Form<'_>, _cx: &rune::Cx<State>) {
    let s = f.s;
    if f.matches("About featherplay") {
        f.entries.push(body(
            &s.theme,
            &format!(
                "featherplay {} · {}",
                env!("CARGO_PKG_VERSION"),
                env!("CARGO_PKG_LICENSE")
            ),
        ));
        f.note(&s.tr("A fast, lightweight desktop player for YouTube Music."));
        if !cfg!(feature = "probe") {
            f.entries.push(
                options()
                    .child(
                        button(&s.theme, "pref-site", &s.tr("Website"), false)
                            .on_press(|s: &mut State| open(s, updates::SITE)),
                    )
                    .child(
                        button(&s.theme, "pref-source", &s.tr("Source code"), false)
                            .on_press(|s: &mut State| open(s, env!("CARGO_PKG_REPOSITORY"))),
                    ),
            );
            f.action("pref-diagnostics", "Copy diagnostics", copy_diagnostics);
            f.action("pref-logs", "Open log folder", |s| {
                let post = s.post();
                s.transport.runtime.spawn_blocking(move || {
                    let dir = diagnostics::log_dir(&Paths::resolve());
                    if std::fs::create_dir_all(&dir).is_err()
                        || featherplay_platform::open::path(&dir).is_err()
                    {
                        post.send(|s: &mut State| s.notice(s.tr("Couldn't open the log folder.")));
                    }
                });
            });
        }
    }
    #[cfg(not(feature = "probe"))]
    super::update::controls(f, _cx);
}

pub(super) fn open(s: &mut State, url: &str) {
    let url = url.to_owned();
    let post = s.post();
    s.transport.runtime.spawn_blocking(move || {
        if featherplay_platform::open::url(&url).is_err() {
            post.send(|s: &mut State| s.notice(s.tr("Couldn't open the link.")));
        }
    });
}

pub(super) fn copy_diagnostics(s: &mut State) {
    let post = s.post();
    let signed_in = s.signed_in;
    let settings = s.settings.clone();
    s.transport.runtime.spawn_blocking(move || {
        let text = diagnostics::report(signed_in, &settings).text();
        let copied = featherplay_platform::clipboard::copy_text(&text).is_ok();
        post.send(move |s: &mut State| {
            s.notice(s.tr(if copied {
                "Diagnostics copied"
            } else {
                "Couldn't copy diagnostics."
            }))
        });
    });
}

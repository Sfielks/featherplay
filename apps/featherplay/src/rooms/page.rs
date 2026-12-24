use std::time::{Duration, Instant};

use featherplay_controller::controller::SitOut;
use featherplay_core::{tr, trn};
use featherplay_integrations::together::NAME_MAX;
use featherplay_store::Settings;
use rune::{Cx, El, Key, KeyEvent, TextEdit, TextStyle, Tx, col, row, secret_input, text_input};

use super::{
    Control, Entry, Intent, Page, Phase, RoomCode, State, TogetherView, details, dismiss, host,
    lookup, perform, save_name,
};
use crate::ui::parts::Say;
use crate::ui::parts::choice::{self, Turn};
use crate::ui::{self, Icon, body, muted, scroll, section, title};

const PRIVACY: &str =
    "https://github.com/candygoogy/featherplay/blob/main/docs/privacy.md#listen-together";

/// The room one is in, or the way into one.
pub(crate) fn label(s: &State) -> String {
    match s.rooms.view.as_deref() {
        Some(v) => match v.phase {
            Phase::Connecting => s.tr("Connecting…"),
            Phase::Reconnecting => s.tr("Reconnecting…"),
            Phase::Lost => s.tr("Lost the room"),
            Phase::Open if v.host => s.tr("Your room"),
            Phase::Open => tr!("With {}", host(v)),
        },
        None => s.tr("Listen together"),
    }
}

pub(crate) fn button(s: &State) -> El {
    let active = s.page == Page::Room || s.rooms.view.is_some();
    let label = label(s);
    ui::icon_button(&s.theme, "room", &label, Icon::Room, active).on_press(
        |s: &mut State, tx: &mut Tx| {
            if s.page == Page::Room {
                s.back();
            } else {
                details(s);
                if tx.focus_visible() {
                    // Connecting can leave End as the only action. Never
                    // put it under a second Enter just for opening details.
                    let key = match s.rooms.view.as_deref() {
                        None => "room-edit-name",
                        Some(v) if v.phase == Phase::Lost => "room-rejoin",
                        Some(_) => "room-copy",
                    };
                    tx.focus(key, true);
                }
            }
        },
    )
}

pub(crate) fn view(s: &State, cx: &mut Cx<State>, width: f32) -> El {
    let t = &s.theme;
    let mut page = scroll("room-page")
        .gap(18.)
        .child(title(t, &s.tr("Listen together"), 28.));
    let content = match s.rooms.view.as_deref() {
        Some(v) => room(s, cx, v),
        None => entry(s),
    };
    page = page.child(content.max_w(640.).min_w(0.));
    let privacy = ui::button(t, "room-privacy", &s.tr("How it works"), false)
        .self_start()
        .on_press(|s: &mut State, tx: &mut Tx| {
            if cfg!(any(test, feature = "probe")) {
                return;
            }
            if tx
                .open_url_then(PRIVACY, |s: &mut State, result, _| {
                    if result.is_err() {
                        s.notice(tr!("Couldn't open the link."));
                    }
                })
                .is_err()
            {
                s.notice(tr!("Couldn't open the link."));
            }
        });
    let disclosure = s.tr("The relay shares your room name, the current and upcoming songs, playback position, play or pause status and room settings. Each listener streams the music separately.");
    let relay = s.settings.listen_together_relay.trim();
    let other = (!relay.is_empty() && relay != Settings::LISTEN_TOGETHER_RELAY).then(|| {
        let said = tr!(
            "Rooms go through the relay at {}, set in the settings file.",
            relay
        );
        muted(t, &said).max_lines(0).wrap_anywhere()
    });
    page.child(
        col()
            .max_w(580.)
            .gap(10.)
            .py(if width < 500. { 6. } else { 14. })
            .children(other)
            .child(muted(t, &disclosure).max_lines(0))
            .child(privacy),
    )
}

fn action(s: &State, id: &str, label: &str, active: bool, intent: Intent) -> El {
    let mut button = ui::button(&s.theme, id, label, active);
    if matches!(intent, Intent::Control(_)) {
        button = button.checked(active);
    }
    does(s, button, intent)
}

/// Something about the room that is on or off, and what that means now.
fn turns(s: &State, id: &str, name: &str, now: &str, on: bool, intent: Intent) -> El {
    let t = &s.theme;
    let turn = choice::switch(&s.look, Say::new(id, name), Turn::of(s, id, on)).description(now);
    let words = col()
        .grow(1.)
        .min_w(0.)
        .gap(3.)
        .child(body(t, name).max_lines(0))
        .child(muted(t, now).max_lines(0));
    row()
        .w_full()
        .gap(16.)
        .center_y()
        .child(words)
        .child(does(s, turn, intent))
}

fn does(s: &State, el: El, intent: Intent) -> El {
    let revision = s.rooms.revision;
    el.on_press(move |s: &mut State, tx: &mut Tx| {
        if s.page == Page::Room && revision == s.rooms.revision {
            perform(s, intent);
            if matches!(intent, Intent::Remove(_)) && tx.focus_visible() {
                tx.focus("room-copy", true);
                tx.scroll_into_view("room-copy");
            }
        }
    })
}

fn field(s: &State, input: El) -> El {
    row()
        .h(40.)
        .center_y()
        .px(12.)
        .radius(8.)
        .fill(s.theme.raised)
        .border(1., s.theme.border)
        .child(input.grow(1.).min_w(0.).color(s.theme.text))
}

fn name(s: &State) -> El {
    let t = &s.theme;
    let label = s.tr("Your name in the room");
    let group = col().gap(6.).child(muted(t, &label));
    let Some(edit) = &s.rooms.name else {
        let current = &s.settings.listen_together_name;
        let value = if current.is_empty() {
            if matches!(s.rooms.entry, Entry::Confirm(_)) {
                s.tr("Optional. Left empty, you're “Guest 2”.")
            } else {
                s.tr("Left empty, friends see “Host”.")
            }
        } else {
            current.clone()
        };
        return group.child(
            row()
                .key("room-name-summary")
                .gap(10.)
                .center_y()
                .child(body(t, &value).max_lines(0).wrap_anywhere())
                .child(
                    ui::button(t, "room-edit-name", &s.tr("Change"), false).on_press(
                        |s: &mut State, tx: &mut Tx| {
                            s.rooms.name =
                                Some(TextEdit::new(s.settings.listen_together_name.clone()));
                            tx.focus("room-name", true);
                        },
                    ),
                ),
        );
    };
    let input = text_input(edit, TextStyle::new(15., 400.).lh(22.))
        .key("room-name")
        .label(label)
        .single_line()
        .max_len(NAME_MAX)
        .on_edit_opt(|s: &mut State| s.rooms.name.as_mut())
        .on_submit(|s: &mut State, tx: &mut Tx| {
            if save_name(s) {
                tx.blur();
            }
        });
    group.child(field(s, input).key("room-name-field")).child(
        row()
            .key("room-name-actions")
            .gap(8.)
            .flex_wrap()
            .child(
                ui::button(t, "room-save-name", &s.tr("Save"), true).on_press(|s: &mut State| {
                    save_name(s);
                }),
            )
            .child(
                ui::button(t, "room-cancel-name", &s.tr("Cancel"), false)
                    .on_press(|s: &mut State| s.rooms.name = None),
            ),
    )
}

fn check_invite(s: &mut State) {
    if s.page != Page::Room || !matches!(s.rooms.entry, Entry::Ready) || s.rooms.view.is_some() {
        return;
    }
    if let Some(code) = s.rooms.input.expose_secret(RoomCode::parse) {
        lookup(s, code);
    } else {
        s.rooms.bad_code = true;
    }
}

fn entry(s: &State) -> El {
    let t = &s.theme;
    let group = col().gap(14.);
    if s.settings.listen_together_relay.trim().is_empty() {
        return group
            .child(body(t, &s.tr("Listen together isn't available right now")).max_lines(0));
    }
    let cancel = ui::button(t, "room-cancel", &s.tr("Cancel"), false).on_press(dismiss);
    match &s.rooms.entry {
        Entry::Ready => {
            let group = group.key("room-entry");
            let label = s.tr("Link or code");
            let input = secret_input(&s.rooms.input, TextStyle::new(15., 400.).lh(22.))
                .key("room-code")
                .label(label.clone())
                .max_len(512)
                .placeholder(label, t.dim)
                .on_secret_edit_opt(|s: &mut State| {
                    (s.page == Page::Room
                        && s.rooms.view.is_none()
                        && matches!(s.rooms.entry, Entry::Ready))
                    .then(|| {
                        s.rooms.bad_code = false;
                        &mut s.rooms.input
                    })
                })
                .on_submit(|s: &mut State, tx: &mut Tx| {
                    tx.blur();
                    check_invite(s);
                });
            group
                .child(name(s))
                .child(
                    action(s, "room-start", &s.tr("Start a room"), true, Intent::Start)
                        .self_start(),
                )
                .child(section(t, &s.tr("Join a room")))
                .child(if s.rooms.bad_code {
                    body(
                        t,
                        &s.tr("No room with that code. Check it with your friend, or ask for the link."),
                    )
                    .role("status")
                } else {
                    body(t, &s.tr("Paste the link a friend sent, or type their code."))
                }.max_lines(0))
                .child(field(s, input))
                .child(
                    ui::button(t, "room-preview", &s.tr("Check invitation"), false)
                        .self_start()
                        .on_press(check_invite),
                )
        }
        Entry::Looking(_) => group
            .child(body(t, &s.tr("Checking…")))
            .child(cancel.self_start()),
        Entry::Starting => group.child(body(t, &s.tr("Opening the room…"))),
        Entry::Joining => group.child(body(t, &s.tr("Joining…"))),
        Entry::Confirm(peek) => {
            let question = match &peek.host {
                Some(host) => tr!("Join {}'s room?", host),
                None => s.tr("Join a room"),
            };
            let detail = match peek.members {
                0 | 1 => s.tr("You'll hear what they play, at the same moment."),
                n => trn!(
                    "{n} listening. You'll hear what they play, at the same moment."
                        | "{n} listening. You'll hear what they play, at the same moment." % n
                ),
            };
            group
                .key("room-confirm")
                .child(section(t, &question).max_lines(0).wrap_anywhere())
                .child(body(t, &detail).max_lines(0))
                .child(name(s))
                .child(
                    row()
                        .gap(8.)
                        .flex_wrap()
                        .child(action(s, "room-join", &s.tr("Join"), true, Intent::Join))
                        .child(cancel),
                )
        }
    }
}

const REMOVE: &str = "room-remove-";

fn remove_key(s: &State, index: usize) -> String {
    format!("{REMOVE}{}-{index}", s.rooms.roster)
}

// A roster refresh retires every removal button. Move keyboard focus to a
// safe action before the new rows replace them, even on a short window.
pub(crate) fn restore_focus(s: &State, tx: &mut Tx) {
    let Some(key) = tx.focused().and_then(|key| key.strip_prefix(REMOVE)) else {
        return;
    };
    let target = match s.rooms.view.as_deref() {
        Some(view) if view.phase == Phase::Open => {
            if view.host
                && key
                    .split_once('-')
                    .is_some_and(|(n, _)| n.parse() == Ok(s.rooms.roster))
            {
                return;
            }
            "room-copy"
        }
        Some(view) if view.phase == Phase::Lost => "room-rejoin",
        _ => "room",
    };
    tx.focus(target, true);
    tx.scroll_into_view(target);
}

// Keep Leave last for the arrow keys even though it sits beside Copy.
// Tab follows visual order and can continue to How it works.
fn room_key(s: &mut State, event: &KeyEvent, tx: &mut Tx) -> bool {
    if !event.mods.is_empty()
        || s.page != Page::Room
        || !matches!(
            event.key,
            Key::Home | Key::End | Key::Up | Key::Down | Key::Escape
        )
    {
        return false;
    }
    let last = s
        .rooms
        .view
        .as_ref()
        .filter(|v| v.host && v.phase == Phase::Open)
        .map(|v| {
            v.members
                .iter()
                .rposition(|m| !m.host && v.you.as_ref() != Some(&m.id))
                .map_or_else(|| "room-lock".to_owned(), |i| remove_key(s, i))
        });
    let focus = |tx: &mut Tx, key: &str| {
        tx.focus(key, true);
        tx.scroll_into_view(key);
    };
    match (&event.key, tx.focused(), last.as_deref()) {
        (Key::Home, _, _) => focus(tx, "room-sharing"),
        (Key::End, _, _) => focus(tx, "room-leave"),
        (Key::Up, Some("room-leave"), Some(key)) => focus(tx, key),
        (Key::Up, Some("room-host"), _) => focus(tx, "room-reveal"),
        (Key::Down, Some("room-reveal"), Some(_)) => focus(tx, "room-host"),
        (Key::Down, Some(key), Some(end)) if key == end => focus(tx, "room-leave"),
        (Key::Down, Some("room-leave"), _) => return true,
        (Key::Up, _, _) => tx.focus_previous_in("room-actions", true),
        (Key::Down, _, _) => tx.focus_next_in("room-actions", true),
        (Key::Escape, _, _) if !tx.key_repeat() => {
            s.back();
            if s.page != Page::Room {
                tx.return_focus("room", true);
            }
        }
        _ => return false,
    }
    s.wheel.stop();
    true
}

fn room(s: &State, cx: &Cx<State>, v: &TogetherView) -> El {
    let t = &s.theme;
    let heading = if v.host {
        s.tr("Your room")
    } else {
        tr!("{}'s room", host(v))
    };
    let mut group = col()
        .key("room-actions")
        .on_key(room_key)
        .gap(12.)
        .child(section(t, &heading).max_lines(0).wrap_anywhere())
        .child(body(t, &summary(cx, v)).max_lines(0).wrap_anywhere());
    let mut buttons = row().key("room-sharing").gap(8.).flex_wrap();
    if v.phase == Phase::Open {
        if !v.host {
            if !s.hidden
                && let Some(line) = guest_status(cx, v)
            {
                group = group.child(body(t, &line).max_lines(0));
            }
            if !v.following {
                buttons = buttons.child(action(
                    s,
                    "room-catch",
                    &s.tr("Catch up"),
                    true,
                    Intent::CatchUp,
                ));
            }
        }
        if let Some(code) = v.code.as_deref().and_then(RoomCode::parse) {
            if v.host {
                group = group.child(muted(t, &s.tr("Send this to friends. They hear what you play, at the same moment, each from their own app.")).max_lines(0));
            }
            buttons = buttons.child(copy(s));
            let revision = s.rooms.revision;
            let show = ui::button(
                t,
                "room-reveal",
                &s.tr("Or read out the code"),
                s.rooms.show_code,
            )
            .checked(s.rooms.show_code)
            .on_press(move |s: &mut State| {
                if revision == s.rooms.revision && s.page == Page::Room {
                    s.rooms.show_code = !s.rooms.show_code;
                }
            });
            buttons = buttons.child(show);
            if s.rooms.show_code {
                group = group.child(body(t, code.as_str()).secure().revealed(true));
            }
        }
    } else if v.phase == Phase::Lost && v.code.is_some() {
        buttons = buttons.child(action(
            s,
            "room-rejoin",
            &s.tr("Rejoin"),
            true,
            Intent::Rejoin,
        ));
    }
    let leave = s.tr(if v.host {
        "End the room"
    } else {
        "Leave the room"
    });
    group = group.child(buttons.child(action(s, "room-leave", &leave, false, Intent::Leave)));
    if v.phase == Phase::Open && v.host {
        group = group.child(settings(s, v));
    }
    if !v.members.is_empty() {
        group = group.child(people(s, v));
    }
    group
}

fn copy(s: &State) -> El {
    let revision = s.rooms.revision;
    ui::button(&s.theme, "room-copy", &s.tr("Copy invite link"), false).on_press(
        move |s: &mut State, tx: &mut Tx| {
            if cfg!(any(test, feature = "probe"))
                || s.page != Page::Room
                || revision != s.rooms.revision
            {
                return;
            }
            if let Some(code) = s
                .rooms
                .view
                .as_deref()
                .filter(|v| v.phase == Phase::Open)
                .and_then(|v| v.code.as_deref())
                .and_then(RoomCode::parse)
            {
                tx.copy_then(code.link(), move |s: &mut State, result, _| {
                    if revision == s.rooms.revision {
                        s.copied(
                            result.is_ok(),
                            /* tr */ "Copied",
                            /* tr */ "Couldn't copy the link. Try again.",
                        );
                    }
                });
            }
        },
    )
}

fn settings(s: &State, v: &TogetherView) -> El {
    let t = &s.theme;
    let current = v.settings;
    let skip = s.tr(if current.skip_unplayable {
        "On: skipped when most can't hear it"
    } else {
        "Off: they sit it out and rejoin"
    });
    let lock = s.tr(if v.suggest_lock && !current.locked {
        "Lock the room to keep them out"
    } else {
        "No one new can join"
    });
    col()
        .gap(10.)
        .child(section(t, &s.tr("Who can pause and skip")).max_lines(0))
        .child(muted(t, &s.tr("Anyone can pause for themselves.")).max_lines(0))
        .child(
            row()
                .gap(8.)
                .flex_wrap()
                .child(action(
                    s,
                    "room-host",
                    &s.tr("Only me"),
                    current.control == Control::Host,
                    Intent::Control(Control::Host),
                ))
                .child(action(
                    s,
                    "room-everyone",
                    &s.tr("Everyone"),
                    current.control == Control::Everyone,
                    Intent::Control(Control::Everyone),
                )),
        )
        .child(turns(
            s,
            "room-skip",
            &s.tr("Skip songs someone can't hear"),
            &skip,
            current.skip_unplayable,
            Intent::Skip,
        ))
        .child(turns(
            s,
            "room-lock",
            &s.tr("Lock the room"),
            &lock,
            current.locked,
            Intent::Lock,
        ))
}

fn people(s: &State, v: &TogetherView) -> El {
    let t = &s.theme;
    let count = trn!("{n} listening" | "{n} listening" % v.members.len());
    let mut people = col().gap(10.).child(section(t, &count));
    for (i, person) in v.members.iter().enumerate() {
        let you = v.you.as_ref() == Some(&person.id);
        let role = match (you, person.host) {
            (true, true) => tr!("You, host"),
            (true, false) => tr!("You"),
            (false, true) => tr!("Host"),
            _ => "",
        };
        let mut info = col()
            .gap(3.)
            .min_w(0.)
            .grow(1.)
            .child(body(t, &person.name).max_lines(0).wrap_anywhere());
        if !role.is_empty() {
            info = info.child(muted(t, role));
        }
        if v.host && v.cant_hear.contains(&person.id) {
            info = info.child(
                muted(
                    t,
                    &s.tr("Can't hear this song in their country. Back at the next one."),
                )
                .max_lines(0),
            );
        }
        let mut line = row().gap(10.).center_y().child(info);
        if v.phase == Phase::Open && v.host && !you && !person.host {
            let key = remove_key(s, i);
            line = line.child(
                action(s, &key, &s.tr("Remove"), false, Intent::Remove(i))
                    .label(tr!("Remove {}", person.name)),
            );
        }
        people = people.child(line);
    }
    people
}

fn summary(cx: &Cx<State>, v: &TogetherView) -> String {
    match v.phase {
        Phase::Connecting => tr!("Connecting…").to_owned(),
        Phase::Reconnecting => tr!("Reconnecting…").to_owned(),
        Phase::Lost => tr!("Lost the room. Your music keeps playing.").to_owned(),
        Phase::Open if v.host_away => match v.host_due {
            Some(due) => tr!(
                "Waiting for {} to come back… {}",
                host(v),
                countdown(cx, due)
            ),
            None => tr!("Waiting for {} to come back…", host(v)),
        },
        Phase::Open if v.settings.control == Control::Everyone => {
            tr!("Everyone can pause and skip").to_owned()
        }
        Phase::Open if v.host => tr!("Only you can pause and skip").to_owned(),
        Phase::Open => tr!("Only {} can pause and skip", host(v)),
    }
}

fn guest_status(cx: &Cx<State>, v: &TogetherView) -> Option<String> {
    Some(match &v.sitting_out {
        _ if !v.following => tr!("Paused for you. The room plays on.").to_owned(),
        Some(status) => {
            let line = sit_out_text(cx, status, v.rejoin_due);
            if *status == SitOut::NoCopy {
                format!("{} {line}", no_copy_reason())
            } else {
                line
            }
        }
        None if v.catching_up => tr!("Catching up…").to_owned(),
        None if v.other_copy => tr!("Playing another copy of this song").to_owned(),
        None => return None,
    })
}

fn no_copy_reason() -> &'static str {
    tr!("Not available in your country, and no other copy found.")
}

fn sit_out_text(cx: &Cx<State>, status: &SitOut, due: Option<Instant>) -> String {
    match (status, due) {
        (SitOut::Looking, _) => {
            tr!("Not available in your country. Looking for another copy…").to_owned()
        }
        (SitOut::NoCopy, Some(due)) => {
            tr!("You'll rejoin at the next song, in {}.", countdown(cx, due))
        }
        (SitOut::NoCopy, None) => tr!("You'll rejoin at the next song.").to_owned(),
    }
}

fn sitting_out(s: &State) -> Option<&SitOut> {
    let v = s.rooms.view.as_deref()?;
    if s.page != Page::NowPlaying || s.hidden || v.phase != Phase::Open || v.host || !v.following {
        return None;
    }
    v.sitting_out.as_ref()
}

pub(crate) fn sit_out_line(s: &State, cx: &Cx<State>, t: &ui::Theme) -> Option<El> {
    let status = sitting_out(s)?;
    let line = sit_out_text(cx, status, s.rooms.view.as_deref()?.rejoin_due);
    let mut details = col().min_w(0.).grow(1.).gap(2.);
    let mut message = row().gap(4.).center_y().child(
        ui::line(&line, 12., 400., t.dim)
            .max_lines(0)
            .wrap_anywhere(),
    );
    let mark = match status {
        SitOut::Looking => {
            static SPINNER: rune::Icon = rune::Icon {
                name: "looking-for-copy",
                view: 24.,
                body: r#"<path fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" d="M12 4.5 A7.5 7.5 0 1 1 4.5 12"/>"#,
            };
            rune::icon(&SPINNER, 16.)
                .color(t.dim)
                .key("sit-out-looking")
                .looping(rune::LoopSpec::rotation(0.9).fps(30.))
        }
        SitOut::NoCopy => {
            static LOST: rune::Icon = rune::Icon {
                name: "room-unavailable",
                view: 24.,
                body: r#"<path fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" d="M4.5 9.5 A11 11 0 0 1 9 7 M12 6.6 A11 11 0 0 1 19.5 9.5 M7.3 12.6 A6.5 6.5 0 0 1 10.3 11.2 M14.2 11.5 A6.5 6.5 0 0 1 16.7 12.6 M12 17 V17.01 M4.5 4.5 L19.5 19.5"/>"#,
            };
            details = details
                .child(ui::line(tr!("Sitting this one out"), 12., 600., t.text).max_lines(0));
            let revision = s.rooms.revision;
            let why = tr!("Why?");
            let action = ui::hit(t, "sit-out-why", why)
                .child(ui::line(why, 12., 600., t.text))
                .on_press(move |s: &mut State| {
                    if revision == s.rooms.revision && sitting_out(s) == Some(&SitOut::NoCopy) {
                        s.notice(no_copy_reason());
                    }
                });
            message = message.child(action);
            rune::icon(&LOST, 16.).color(t.dim)
        }
    };
    Some(
        row()
            .key("sit-out-line")
            .w_full()
            .pt(12.)
            .gap(8.)
            .child(col().pt(1.).child(mark))
            .child(details.child(message)),
    )
}

// Schedule the next change of the displayed second only while the page is visible.
fn countdown(cx: &Cx<State>, due: Instant) -> String {
    let (label, wake) = time_left(due.saturating_duration_since(Instant::now()));
    if let Some(delay) = wake {
        cx.wake_at_wall_time(cx.wall_time() + delay);
    }
    label
}

fn time_left(left: Duration) -> (String, Option<Duration>) {
    let secs = left.as_secs() + u64::from(left.subsec_nanos() != 0);
    let delay = (secs > 0).then(|| left - Duration::from_secs(secs - 1));
    (format!("{}:{:02}", secs / 60, secs % 60), delay)
}

#[test]
fn countdown_wakes_at_the_next_visible_second_and_stops_at_zero() {
    for (ms, label, wake) in [
        (151_200, "2:32", Some(200)),
        (60_000, "1:00", Some(1_000)),
        (1, "0:01", Some(1)),
        (0, "0:00", None),
    ] {
        assert_eq!(
            time_left(Duration::from_millis(ms)),
            (label.to_owned(), wake.map(Duration::from_millis)),
        );
    }
}

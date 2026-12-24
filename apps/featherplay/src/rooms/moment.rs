//! The room without one: each of its moments, to be looked at. Nothing here
//! reaches a relay.

use std::time::{Duration, Instant};

use featherplay_controller::controller::TogetherPhase as Phase;
use featherplay_integrations::together::{Member, RoomCode, socket::Peek};

use super::{Entry, Notice, notice};
use crate::{Page, State};

pub(crate) fn moment(s: &mut State, step: &str) -> Result<(), String> {
    s.settings.listen_together_name = "Maren".into();
    let host = !matches!(step, "guest" | "away" | "paused" | "lost" | "waiting");
    let names: &[&str] = match step {
        "alone" => &[],
        "two" => &["Ana"],
        "left" => &["", "Tom"],
        "four" => &["Ana", "Tom", "Ilse"],
        "five" => &["Ana", "Tom", "Ilse", "Kaito"],
        "many" => &[
            "Ana",
            "Tom",
            "Ilse",
            "Kaito",
            "Bexley",
            "Nadia",
            "Scott",
            "June",
            "Marguerite-Anne",
        ],
        _ => &["Ana", "Tom"],
    };
    let one = |id: usize, name: &str, host| Member {
        id: id.to_string(),
        name: name.into(),
        host,
    };
    let mut members = vec![one(0, "Maren", host)];
    members.extend(
        names
            .iter()
            .enumerate()
            .map(|(i, name)| one(i + 1, name, !host && i == 0)),
    );
    members.retain(|m| !m.name.is_empty());
    members.sort_by_key(|m| !m.host);
    let mut view = super::preview(host, Phase::Open);
    view.you = Some("0".into());
    view.members = members;
    let code = RoomCode::parse("ABCD-2345").ok_or("No code")?;
    match step {
        "none" | "open" => {
            s.rooms.changed(None);
            if step == "open" {
                s.navigate(Page::Room);
            }
            return Ok(());
        }
        "wrong" => {
            s.navigate(Page::Room);
            s.rooms.refuse();
            return Ok(());
        }
        "ask" => {
            s.rooms.changed(None);
            s.rooms.lookup(code.clone());
            let peek = Peek {
                code: code.to_string(),
                host: Some("Ana".into()),
                members: 2,
                locked: false,
            };
            notice(s, &Notice::Ask(peek));
            return Ok(());
        }
        "looking" => {
            s.navigate(Page::Room);
            s.rooms.changed(None);
            s.rooms.lookup(code);
            return Ok(());
        }
        "start" => {
            s.navigate(Page::Room);
            s.rooms.entry = Entry::Starting;
            return Ok(());
        }
        "connecting" => view.phase = Phase::Connecting,
        "lost" => view.phase = Phase::Lost,
        "paused" => view.following = false,
        "waiting" => {
            view.host_away = true;
            view.host_due = Some(Instant::now() + Duration::from_secs(95));
        }
        "away" | "deaf" => view.cant_hear = vec!["2".into()],
        "locked" => view.settings.locked = true,
        "removed" => {
            view.members.pop();
            view.suggest_lock = true;
        }
        "alone" | "two" | "left" | "host" | "four" | "five" | "many" | "guest" => {}
        _ => return Err(format!("No room {step}")),
    }
    if s.page != Page::Room {
        s.navigate(Page::Room);
    }
    s.rooms.changed(Some(view));
    Ok(())
}

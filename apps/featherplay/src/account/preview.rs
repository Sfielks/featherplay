//! The account page without an account: each of its steps, to be looked at.
//! Nothing here signs in or out.

use rune::{El, Tx};

use super::page::{self, Act, Browser, Page, People, Person, Step, Ways};
use crate::State;

#[derive(Default)]
pub(crate) struct Account {
    pub(super) shown: Option<String>,
    pub(super) which: bool,
    pub(super) menu: bool,
    pub(super) clear: bool,
    out: bool,
    /// The account has not said yet who is signed in.
    pub(crate) unnamed: bool,
}

/// A cover of the examples, in the place of somebody's photo.
const PHOTO: &str = "demo://watching-seabirds-soar";

pub(crate) fn named(s: &State) -> Option<(&str, Option<&str>)> {
    (s.signed_in && !s.account.unnamed).then_some(("Listener", Some(PHOTO)))
}

pub(crate) fn preview(s: &mut State, step: &str) {
    let over = matches!(step, "menu" | "out");
    s.signed_in = over || matches!(step, "choose" | "account" | "offline");
    if !over {
        s.navigate(crate::Page::Account);
    }
    s.account.shown = Some(step.to_owned());
    s.account.menu = step == "menu";
    s.account.out = step == "out";
}

pub(super) fn people(s: &State) -> People {
    let one = |name: &str, detail: &str, photo: Option<&str>, active| Person {
        id: name.to_lowercase().replace(' ', "-"),
        name: name.into(),
        detail: detail.into(),
        photo: photo.map(Into::into),
        active,
    };
    let many = matches!(s.account.shown.as_deref(), Some("choose" | "menu"));
    let mut list = vec![one("Maren Holt", "@marenholt", Some(PHOTO), true)];
    if many {
        list.push(one("Harbour Kitchen", "@harbourkitchen", None, false));
        list.push(one("Maren, tapes", &s.tr("No channel"), None, false));
    }
    People {
        list: if s.signed_in { list } else { Vec::new() },
        loading: false,
    }
}

pub(super) fn page(s: &State, width: f32, gutter: f32) -> Option<El> {
    let shown = s.account.shown.as_deref()?;
    let browser = |name, blocked| Browser { name, blocked };
    let ways = |browsers| {
        Step::Ways(Ways {
            intro: page::INTRO,
            google: true,
            browsers,
            preferred: 0,
            default_unusable: false,
            which: s.account.which,
            switching: false,
        })
    };
    let step = match shown {
        "looking" => ways(None),
        "blocked" => ways(Some(vec![browser("Vivaldi", true)])),
        "browser" => Step::Browser("Firefox"),
        "window" => Step::Window,
        "paste" => Step::Paste,
        "wait" => Step::Wait("Checking the session…", false),
        "choose" => Step::Choose(people(s)),
        "account" | "menu" | "out" => Step::Account(people(s)),
        "offline" => Step::Offline,
        _ => ways(Some(vec![
            browser("Firefox", false),
            browser("Chromium", false),
            browser("Vivaldi", true),
        ])),
    };
    let of = Page {
        step,
        message: (shown == "failed")
            .then_some("It closed before you finished signing in. Try again when you're ready."),
        unsaved: false,
        storage: Some(
            "featherplay never sees your password. It keeps only the session, in Windows Credential Manager, and you can sign out any time.",
        ),
        revision: 0,
    };
    Some(page::view(s, &of, width, gutter))
}

pub(super) fn act(s: &mut State, _: &mut Tx, _: u64, act: Act) {
    s.account.menu = false;
    s.account.which = act == Act::Which(true);
    let to = match act {
        Act::Google => "window",
        Act::Browser(_) => "browser",
        Act::Paste => "paste",
        Act::Ways | Act::Rescan | Act::Switch => "ways",
        Act::Guest => return s.navigate(crate::Page::Home),
        Act::AskOut => {
            s.account.out = true;
            s.account.clear = false;
            return;
        }
        Act::Clear(on) => {
            s.account.clear = on;
            return;
        }
        Act::Stay | Act::Out => {
            if act == Act::Out && s.account.clear {
                crate::imports::clear(s);
            }
            s.account.out = false;
            return;
        }
        _ => return,
    };
    s.account.shown = Some(to.into());
}

pub(crate) fn asks_out(s: &State) -> bool {
    s.account.out
}

pub(crate) fn stay(s: &mut State) {
    s.account.out = false;
}

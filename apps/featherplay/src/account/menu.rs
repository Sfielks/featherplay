//! What the account's row in the sidebar opens, and the question before a
//! person is signed out.

use rune::{Align, El, Side, col, row};

use super::page::{self, Act, People};
use super::{people, revision};
use crate::State;
use crate::ui::motion;
use crate::ui::parts::choice::{self, Turn};
use crate::ui::parts::menu::{self, Row as Item};
use crate::ui::parts::pop::Entry;
use crate::ui::parts::{Glyph, Say, dialog, words};
use crate::ui::tokens::Type;

/// Who is signed in, as the row and the question name them.
pub(crate) fn who(people: &People) -> Option<&str> {
    let mut list = people.list.iter();
    let person = list.find(|p| p.active)?;
    Some(person.name.trim())
}

pub(super) fn menu(s: &State) -> El {
    let look = &s.look;
    let revision = revision(s);
    let people = people(s);
    let label = s.tr("Account");
    let mut panel = menu::menu(look, "account-menu", &label, "account", 264.)
        .modal(true, |s: &mut State| s.post().send(super::close_menu))
        .modal_wheel_outside(true)
        .anchored_fit("account", Side::Top, Align::Start, 4.);
    for person in &people.list {
        let key = format!("account-menu-{}", person.id);
        let face = || page::face(s, person.name.trim(), person.photo.as_deref(), 28.);
        let of = Item {
            face: Some(&face),
            small: &person.detail,
            chosen: Some(person.active),
            ..Item::default()
        };
        let item = menu::item(look, Say::new(&key, person.name.trim()), of);
        panel = panel.child(page::on(item, revision, Act::Pick(person.id.clone())));
    }
    if people.list.is_empty() {
        panel = panel.child(if people.loading {
            menu::sub(look, &s.tr("Loading accounts…")).role("status")
        } else {
            let again = s.tr("Refresh accounts");
            let item = menu::item(
                look,
                Say::new("account-menu-refresh", &again),
                Item::default(),
            );
            page::on(item, revision, Act::Refresh)
        });
    }
    panel = panel.child(menu::line(look));
    for (key, name, glyph, act) in [
        (
            "account-menu-switch",
            "Switch Google account",
            Glyph::Artist,
            Act::Switch,
        ),
        ("account-menu-out", "Sign out", Glyph::Close, Act::AskOut),
    ] {
        let of = Item {
            glyph: Some(glyph),
            ..Item::default()
        };
        let item = menu::item(look, Say::new(key, &s.tr(name)), of);
        panel = panel.child(page::on(item, revision, act));
    }
    let panel = crate::frosted::Surface::Menu.apply(s, panel);
    motion::pop(panel, s.wheel.reduced.get())
}

pub(crate) fn question(s: &State, window: f32) -> El {
    let people = people(s);
    let name = who(&people);
    let on = people.list.iter().find(|p| p.active);
    let photo = on.and_then(|p| p.photo.as_deref());
    let revision = revision(s);
    let title = s.tr("Sign out?");
    let (stay, out) = (s.tr(/* tr */ "Stay signed in"), s.tr("Sign out"));
    let line = s.tr("This removes the saved sign-in shared by your featherplay profiles on this device and clears the library cache.");
    let stays = s.tr("Last.fm and ListenBrainz stay connected if you use them.");
    let on = |answer: El, act: Act| {
        answer.on_entry(move |s, tx| super::act(s, tx, revision, act.clone()))
    };
    let answers = dialog::answers(
        dialog::wide(window) - 2. * dialog::PAD,
        [
            (
                &stay,
                on(
                    dialog::answer(s, "account-cancel-out", &stay, false),
                    Act::Stay,
                ),
            ),
            (
                &out,
                on(
                    dialog::answer(s, "account-confirm-out", &out, true),
                    Act::Out,
                ),
            ),
        ],
    );
    let face = page::face(s, name.unwrap_or("?"), photo, 56.);
    dialog::panel(s, "account-out-panel", &title, window)
        .child(dialog::head(s, face, &title, name))
        .child(
            col()
                .w_full()
                .gap(8.)
                .children([&line, &stays].map(|l| words(l, Type::Text, s.look.ink2))),
        )
        .child(clearing(s, revision))
        .child(answers)
        .on_mount(|s: &mut State, tx| {
            s.presses.opened();
            tx.focus("account-cancel-out", tx.focus_visible());
        })
}

/// What a sign-out may take along, off until chosen.
fn clearing(s: &State, revision: u64) -> El {
    const KEY: &str = "account-clear";
    let name = s.tr("Also clear the queue, pins, listening stats and unfinished imports");
    let on = s.account.clear;
    let switch = choice::switch(&s.look, Say::new(KEY, &name), Turn::of(s, KEY, on));
    let label = words(&name, Type::Text, s.look.ink).grow(1.).min_w(0.);
    row()
        .w_full()
        .gap(16.)
        .center_y()
        .child(label)
        .child(page::on(switch, revision, Act::Clear(!on)))
}

//! The surface for a new playlist grows out of the button that asked for it
//! and goes back into it. What stands on it hangs on its corners, and each part
//! shows as soon as there is room for it.
use std::cell::Cell;

use featherplay_core::trn;
use featherplay_ytm::PlaylistPrivacy;
use rune::{El, Tx, col, el, row};

use super::{Mode, State};
use crate::chrome;
use crate::ui::motion::Followers;
use crate::ui::parts::choice::{self, Chips};
use crate::ui::parts::opening::Opening;
use crate::ui::parts::{Glyph, Say, button, float, say};
use crate::ui::tokens::{Type, height};

const WIDE: f32 = 440.;
const HIGH: f32 = 262.;
const CORNER: f32 = 20.;
const PAD: f32 = 24.;
const FIELD: f32 = 66.;
const CHOICE: f32 = 126.;
/// Its foot, with the buttons.
const FOOT: f32 = PAD + height::TAB;
/// Below this Rune gives an element no presses.
const LEAST: f32 = 0.002;

const WHO: [(PlaylistPrivacy, &str); 3] = [
    (PlaylistPrivacy::Private, "Private"),
    (PlaylistPrivacy::Unlisted, "Unlisted"),
    (PlaylistPrivacy::Public, "Public"),
];

#[derive(Default)]
pub(crate) struct Sheet {
    open: bool,
    opening: Opening,
    /// The button it came out of. Without one, and by keyboard, it is there at
    /// once.
    from: Option<String>,
    /// What had the focus, which goes back there.
    back: Option<String>,
    /// What stood on it, while it leaves.
    left: (String, PlaylistPrivacy),
    followers: Followers<[f32; 2]>,
    /// What the last view was built for.
    built: Cell<(bool, bool)>,
}

impl Sheet {
    /// Remember the button before its press opens the form.
    pub(super) fn grow_from(&mut self, tx: &Tx) {
        let pressed = tx.press_point().is_some() && !tx.focus_visible();
        self.back = tx.focused().map(str::to_owned);
        self.from = self.back.clone().filter(|_| pressed);
    }

    pub(super) fn leave(&mut self, name: &str, privacy: PlaylistPrivacy) {
        self.left = (name.to_owned(), privacy);
    }

    fn marks(&self) -> (bool, bool) {
        (self.open, self.opening.moving())
    }
}

fn asked(s: &State) -> bool {
    let dialog = s.playlists.dialog.as_ref();
    dialog.is_some_and(|d| matches!(d.mode, Mode::Create(_)) && crate::menus::current(s, &d.source))
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let open = asked(s);
    let still = s.hidden || s.wheel.reduced.get();
    let sheet = &mut s.playlists.sheet;
    if open || sheet.open || sheet.opening.moving() {
        sheet.open = open;
        let still = still || sheet.from.is_none();
        sheet.opening.step(open, (&*tx).into(), still);
        sheet.followers.at(&sheet.opening.at());
        if sheet.opening.moving() {
            tx.wake_after(std::time::Duration::ZERO);
        } else if !open {
            sheet.from = None;
        }
    }
    sheet.marks() != sheet.built.get()
}

/// How much of a part there is room for, between two sizes of the surface.
fn room(now: f32, from: f32, to: f32) -> f32 {
    ((now - from) / (to - from)).clamp(0., 1.)
}

/// Over the whole window, which it dims.
pub(crate) fn view(s: &State, window: (f32, f32), bar_top: f32) -> Option<El> {
    let look = &s.look;
    let sheet = &s.playlists.sheet;
    let open = asked(s);
    sheet.built.set((open, sheet.opening.moving()));
    sheet.followers.clear();
    let [size, ink] = sheet.opening.at();
    if !open && size <= 0. && ink <= 0. {
        return None;
    }
    let (w, h) = (WIDE.min(window.0 - 32.), HIGH);
    let x = ((window.0 - w) * 0.5).round();
    // A little over the middle of what the bar leaves.
    let y = ((bar_top - h) * 0.4).round().max(chrome::HEIGHT + 8.);
    let button = sheet.from.as_deref().and_then(rune::memo::window_layout);
    let still = button.is_none() || s.wheel.reduced.get();
    let from = button.map_or([0., 0., w, h], |[a, b, c, d]| [a - x, b - y, c, d]);
    let to = [0., 0., w, h];
    let shape =
        move |k: f32| -> [f32; 4] { std::array::from_fn(|i| from[i] + (to[i] - from[i]) * k) };
    let now = sheet.opening.at();
    let rect = sheet.followers.live(&now, move |at| shape(at[0]));
    // At rest it is a button, which it lies over. Without one it dissolves.
    let there = move |at: &[f32; 2]| if still { at[1] } else { 20. * at[0] };
    let there = sheet
        .followers
        .live(&now, move |at| there(at).clamp(LEAST, 1.));
    let shown = |part: El, ink: fn(f32, f32) -> f32| {
        let live = sheet.followers.live(&now, move |at| {
            let [_, _, w, h] = shape(at[0]);
            ink(w, h).clamp(LEAST, 1.)
        });
        part.live_opacity(&live)
    };
    let hung = |part: El, place: fn(f32, f32) -> [f32; 2]| {
        let end = place(w, h);
        let live = sheet.followers.live(&now, move |at| {
            let [_, _, w, h] = shape(at[0]);
            let now = place(w, h);
            [now[0] - end[0], now[1] - end[1]]
        });
        part.live_offset(&live)
    };

    let name = s.tr("New playlist");
    let count = match s.playlists.dialog.as_ref().map(|d| &d.mode) {
        Some(Mode::Create(ids)) => ids.len(),
        _ => 0,
    };
    let title = row()
        .absolute(PAD, 20.)
        .w(w - 2. * PAD)
        .h(28.)
        .gap(12.)
        .center_y()
        .child(say(&name, Type::Empty, look.ink).role("heading"))
        .children((count > 0).then(|| {
            say(
                &trn!("{n} song" | "{n} songs" % count),
                Type::SecondLine,
                look.ink2,
            )
        }));
    let title = shown(title, |w, h| room(w, 160., 194.) * room(h, 60., 90.));

    let label = s.tr("Name");
    let empty = s.tr("Playlist name");
    let leaving = rune::TextEdit::new(sheet.left.0.as_str());
    let draft = if open { &s.playlists.draft } else { &leaving };
    let revision = s.playlists.revision;
    let submit = move |s: &mut State| {
        if s.playlists.revision == revision {
            super::dialog::submit(s);
        }
    };
    let field = choice::field(look, Say::new("playlist-name", &label), draft, &empty, None)
        .w(w - 2. * PAD)
        .on_edit(|s: &mut State| &mut s.playlists.draft)
        .on_submit(move |s: &mut State, _: &mut Tx| submit(s));
    let across = sheet
        .followers
        .live(&now, move |at| (shape(at[0])[2] - 2. * PAD).max(1.));
    let field = el()
        .absolute(PAD, FIELD)
        .w(w - 2. * PAD)
        .child(field.live_width(&across));
    let field = shown(field, |w, h| room(h, 118., 144.) * room(w, 180., 220.));

    let privacy = if open {
        s.playlists.privacy
    } else {
        sheet.left.1
    };
    let names = WHO.map(|(_, name)| s.tr(name));
    let words = names.each_ref().map(|name| name.as_str());
    let chosen = WHO.iter().position(|(who, _)| *who == privacy);
    let reduced = s.wheel.reduced.get();
    let chips = Chips {
        key: "playlist-privacy",
        names: &words,
        chosen,
        tab: false,
        room: w - 2. * PAD,
        still: reduced,
    };
    let group = row().role("radiogroup").label(s.tr("Who can see it"));
    let who = choice::chips(look, group, &chips, |i| {
        let key = format!("playlist-privacy-{i}");
        choice::chip_of(look, Say::new(&key, words[i]), chosen == Some(i), reduced)
            .role("radio")
            .on_press(move |s: &mut State| s.playlists.privacy = WHO[i].0)
    });
    let who = el().absolute(PAD, CHOICE).child(who);
    let who = shown(who, |w, h| room(h, 170., 200.) * room(w, 260., 320.));

    let (cancel, create) = (s.tr("Cancel"), s.tr("Create"));
    let buttons = row()
        .absolute(PAD, h - FOOT)
        .w(w - 2. * PAD)
        .justify_end()
        .gap(8.)
        .child(
            button::pill(look, Say::new("playlist-cancel", &cancel), false, None)
                .on_press(|s: &mut State| _ = crate::menus::close(s)),
        )
        .child(
            button::pill(look, Say::new("playlist-submit", &create), true, None).on_press(submit),
        );
    let buttons = hung(buttons, |w, h| [w, h]);
    let buttons = shown(buttons, |_, h| room(h, 224., 250.));

    let plus = (!still).then(|| {
        let plus = Glyph::Plus.el(20., look.ink2);
        let plus = el().absolute(w * 0.5 - 10., h * 0.5 - 10.).child(plus);
        shown(hung(plus, |w, h| [w * 0.5, h * 0.5]), |_, h| {
            1. - room(h, 44., 114.)
        })
        .inert()
        .a11y_hidden()
    });
    let all = |el: El| el.absolute(0., 0.).size(w, h);
    let ground = all(float::surface(look, CORNER)).key("playlist-ground");
    let ground = crate::frosted::Surface::Dialog.apply(s, ground);
    let surface = el()
        .key("playlist-sheet")
        .role("dialog")
        .label(name.as_str())
        .absolute(x, y)
        .size(w, h)
        .live_opacity(&there)
        .child(ground.live_rect(&rect))
        .child(
            all(el())
                .clip_rounded(CORNER)
                .live_rect(&rect)
                .children(plus)
                .child(title)
                .child(field)
                .child(who)
                .child(buttons),
        );
    let scrim = look.scrim;
    let dim = sheet
        .followers
        .live(&now, move |at| scrim.alpha(scrim.a * at[1]));
    // Another one once it leaves, so that the focus goes back at once.
    let layer = col()
        .key(if open {
            "playlist-layer"
        } else {
            "playlist-leaving"
        })
        .absolute(0., 0.)
        .size(window.0, window.1)
        .child(
            el().absolute(0., 0.)
                .size(window.0, window.1)
                .live_fill(&dim)
                .hit()
                .on_press(move |s: &mut State, tx: &mut Tx| {
                    // Not with the second click on the button it came out of.
                    if open && tx.press_clicks() < 2 {
                        crate::menus::close(s);
                    }
                }),
        );
    if !open {
        // Until it is gone, a second click on it reaches nothing below.
        return Some(layer.child(surface.inert()));
    }
    let layer = layer
        // Or a press beside its buttons would reach the scrim.
        .child(surface.hit().on_press(|_: &mut State| ()))
        .modal(true, |s: &mut State| _ = crate::menus::close(s));
    Some(match &sheet.back {
        Some(back) => layer.focus_return(back),
        None => layer,
    })
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn it_grows_out_of_its_button_and_turns_round_where_it_is() {
    use featherplay_store::ReduceMotion;
    use rune::{Env, Key, Runtime, tooling::HeadlessScopeGuard};

    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("library", true).unwrap();
    s.settings.reduce_motion = ReduceMotion::Off;
    let mut rt = crate::shell::app(s).headless_runtime((1100., 760.), Env::new(true, 1.));
    for _ in 0..12 {
        rt.frame(1. / 60.);
    }
    let wide = |rt: &Runtime<State>| rt.presented("playlist-ground").map_or(0., |(r, _)| r[2]);
    let press = |rt: &mut Runtime<State>, key: &str| {
        let (x, y) = rt.find(key).unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
    };
    let button = rt.presented("sidebar-create").unwrap().0;
    press(&mut rt, "sidebar-create");
    let mut last = 0.;
    for n in 0..5 {
        rt.frame(1. / 60.);
        let now = wide(&rt);
        assert!(now >= last && now < WIDE, "{now} after {last}");
        assert!(n > 0 || now < 3. * button[2], "it began {now} wide");
        last = now;
    }
    rt.key(Key::Escape.into());
    rt.key_up(Key::Escape.into());
    rt.frame(1. / 240.);
    let turned = wide(&rt);
    assert!((turned - last).abs() < 60., "from {last} to {turned}");
    for _ in 0..40 {
        rt.frame(1. / 60.);
    }
    assert!(rt.find("playlist-ground").is_none(), "it stays");

    // By keyboard the focus goes back to the button.
    rt.update(|_, tx| tx.focus("sidebar-create", true));
    for key in [Key::Enter, Key::Escape] {
        rt.key(key.clone().into());
        rt.key_up(key.into());
        rt.frame(0.5);
        rt.frame(0.5);
    }
    let on = rt.elements().into_iter().find(|e| e.focused);
    assert_eq!(on.and_then(|e| e.key).as_deref(), Some("sidebar-create"));

    // The name and who can see it are asked for, and nothing goes without one.
    // The second click of two does not close it again.
    let (x, y) = rt.find("sidebar-create").unwrap();
    for _ in 0..2 {
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1. / 60.);
    }
    for _ in 0..40 {
        rt.frame(1. / 60.);
    }
    assert_eq!(wide(&rt), WIDE);
    let [x, y, w, _] = rt.presented("playlist-ground").unwrap().0;
    rt.pointer_down(x + w - 60., y + 30.);
    rt.pointer_up(x + w - 60., y + 30.);
    rt.frame(1.);
    assert!(asked(&rt.state), "a press on the surface closed it");
    rt.click("playlist-privacy-1");
    assert_eq!(rt.state.playlists.privacy, PlaylistPrivacy::Unlisted);
    rt.click("playlist-submit");
    assert!(asked(&rt.state), "it went without a name");
}

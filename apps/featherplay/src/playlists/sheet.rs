//! The surface for a new playlist grows out of the button that asked for it
//! and goes back into it. What stands on it hangs on its corners, and each part
//! shows as soon as there is room for it.
use std::cell::{Cell, RefCell};

use featherplay_core::trn;
use featherplay_ytm::PlaylistPrivacy;
use rune::{El, Live, Tx, col, el, row};

use super::{Mode, State};
use crate::chrome;
use crate::ui::motion::Followers;
use crate::ui::parts::opening::Opening;
use crate::ui::parts::{self, choice, dialog, pop, pop::Entry};
use crate::ui::parts::{Glyph, Say, say};
use crate::ui::tokens::Type;

use dialog::{CORNER, PAD};
const FIELD: f32 = 126.;
const CHOICE: f32 = 186.;
/// How much of the air between them the parts can do without.
const AIR: f32 = 26.;
const FOOT: f32 = PAD + dialog::ANSWER;
/// Below this Rune gives an element no presses.
const LEAST: f32 = 0.002;

const WHO: [(PlaylistPrivacy, &str); 3] = [
    (PlaylistPrivacy::Private, "Private"),
    (PlaylistPrivacy::Unlisted, "Unlisted"),
    (PlaylistPrivacy::Public, "Public"),
];

/// What depends on what it asks for.
#[derive(Clone, Default)]
struct Said {
    art: Option<String>,
    detail: Option<String>,
    action: String,
}

#[derive(Default)]
pub(crate) struct Sheet {
    open: bool,
    initial: String,
    rename: bool,
    count: usize,
    /// The cover of the first song it starts with.
    pub(super) art: Option<String>,
    opening: Opening,
    /// The press that closed it. The rest of a double click is not for the page.
    closed: Option<[f32; 2]>,
    /// What it came out of. Without one it fades.
    from: Option<Origin>,
    /// By keyboard it is there, and gone, at once.
    by_key: bool,
    /// What had the focus, which goes back there.
    back: Option<String>,
    /// The picker's number, and what had the focus when that opened.
    picker: Option<(u64, Option<String>)>,
    /// It came out of the picker, whose shade is still going.
    shaded: bool,
    /// What stood on it, while it leaves.
    left: (String, PlaylistPrivacy),
    said: RefCell<Said>,
    followers: Followers<[f32; 2]>,
    /// What the last view was built for: whether it is asked for, whether it
    /// moves, and whether any of it is there.
    built: Cell<[bool; 3]>,
}

#[derive(Clone, PartialEq)]
enum Origin {
    Button(String),
    /// Where a button of the picker was, which goes with that.
    Place([f32; 4]),
}

fn pressed(tx: &Tx) -> bool {
    tx.press_point().is_some() && !tx.focus_visible()
}

impl Sheet {
    pub(super) fn prepare(&mut self, mode: &Mode, draft: &str) {
        if !matches!(mode, Mode::Create(_)) {
            self.from = None;
            self.back = None;
        }
        self.initial = draft.to_owned();
        self.art = None;
        self.rename = matches!(mode, Mode::Rename(_));
        self.count = if let Mode::Create(ids) = mode {
            ids.len()
        } else {
            0
        };
    }

    /// Remember the button before its press opens the form.
    pub(super) fn grow_from(&mut self, tx: &Tx) {
        self.shaded = false;
        self.back = tx.focused().map(str::to_owned);
        self.from = self
            .back
            .clone()
            .filter(|_| pressed(tx))
            .map(Origin::Button);
    }

    /// Songs were let go on this button.
    pub(super) fn grow_out_of(&mut self, button: &str) {
        self.shaded = false;
        self.back = Some(button.to_owned());
        self.from = Some(Origin::Button(button.to_owned()));
    }

    /// Out of the picker's button at `place`. The focus goes back to what the
    /// picker was opened from, or to the button of the `menu` it came from.
    pub(super) fn grow_from_picker(
        &mut self,
        place: Option<[f32; 4]>,
        menu: Option<String>,
        tx: &Tx,
    ) {
        let opener = self.picker.take().and_then(|(_, key)| key);
        self.back = menu.or(opener);
        self.shaded = true;
        self.from = place.filter(|_| pressed(tx)).map(Origin::Place);
    }

    /// Out of the row of a menu, which goes with it.
    pub(super) fn grow_from_row(&mut self, place: [f32; 4], back: Option<String>, tx: &Tx) {
        self.shaded = false;
        self.back = back;
        self.from = pressed(tx).then_some(Origin::Place(place));
    }

    /// Before what a press on it does.
    fn pressed(&mut self, tx: &Tx) {
        self.closed = tx.press_point().map(|at| [at.window_x, at.window_y]);
    }

    pub(super) fn leave(&mut self, name: &str, privacy: PlaylistPrivacy) {
        self.left = (name.to_owned(), privacy);
    }

    fn marks(&self) -> [bool; 3] {
        let there = self.opening.at() != [0.; 2];
        [self.open, self.opening.moving(), there]
    }
}

pub(crate) fn asked(s: &State) -> bool {
    let dialog = s.playlists.dialog.as_ref();
    dialog.is_some_and(|d| {
        matches!(d.mode, Mode::Create(_) | Mode::SaveQueue | Mode::Rename(_))
            && crate::menus::current(s, &d.source)
    })
}

pub(crate) fn poll(s: &mut State, tx: &mut Tx) -> bool {
    let open = asked(s);
    let still = s.hidden || s.wheel.reduced.get();
    let picks = s.playlists.dialog.as_ref();
    let picks = picks.is_some_and(|d| matches!(d.mode, Mode::Add(_)));
    let picker = picks.then_some(s.playlists.revision);
    let sheet = &mut s.playlists.sheet;
    if picker != sheet.picker.as_ref().map(|(id, _)| *id) {
        // Try again makes another one of it.
        let first = sheet.picker.take().map(|(_, key)| key);
        let key = || tx.focused().map(str::to_owned);
        sheet.picker = picker.map(|id| (id, first.unwrap_or_else(key)));
    }
    if sheet.open && !open && sheet.opening.at()[0] >= 1. {
        // The picker is gone. What that was opened from may still be there.
        if let Some(Origin::Place(_)) = sheet.from {
            sheet.from = sheet.back.clone().map(Origin::Button);
        }
    }
    if open || sheet.open || sheet.opening.moving() {
        sheet.open = open;
        if open {
            sheet.closed = None;
        }
        if open && !sheet.opening.open() {
            sheet.by_key = tx.focus_visible();
            if sheet.by_key {
                sheet.opening.jump(true);
            }
        }
        let tick = (&*tx).into();
        let still = still || sheet.by_key;
        if still || sheet.from.is_some() {
            sheet.opening.step(open, tick, still);
        } else {
            sheet.opening.fade(open, tick);
        }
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
    let there = sheet.opening.at() != [0.; 2];
    sheet.built.set([open, sheet.opening.moving(), there]);
    sheet.followers.clear();
    if !open && !there {
        return None;
    }
    let w = dialog::wide(window.0);
    let inside = w - 2. * PAD;
    let names = WHO.map(|(_, name)| s.tr(name));
    let words = names.each_ref().map(|name| name.as_str());
    let whole: f32 = if sheet.rename { 254. } else { 358. };
    // Less air between its parts where the window is too low for all of it.
    let less = (whole - (window.1 - chrome::BELOW - 8.)).clamp(0., AIR);
    let h = whole - less;
    let x = ((window.0 - w) * 0.5).round();
    // In the middle of what the bar leaves.
    let y = ((bar_top - h) * 0.5).round().max(chrome::BELOW);
    let button = match &sheet.from {
        Some(Origin::Button(key)) => rune::memo::window_layout(key),
        Some(Origin::Place(place)) => Some(*place),
        None => None,
    };
    let reduced = s.wheel.reduced.get();
    let still = button.is_none() || reduced;
    // Turned round on its way out of the picker it has no button to end in.
    let lost = !open && matches!(sheet.from, Some(Origin::Place(_)));
    let from = button.map_or([0., 0., w, h], |[a, b, c, d]| [a - x, b - y, c, d]);
    let to = [0., 0., w, h];
    let shape =
        move |k: f32| -> [f32; 4] { std::array::from_fn(|i| from[i] + (to[i] - from[i]) * k) };
    let now = sheet.opening.at();
    let rect = sheet.followers.live(&now, move |at| shape(at[0]));
    // At rest it is a button, which it lies over. Without one it dissolves, and
    // with reduced motion it is there or gone at once.
    let there = move |at: &[f32; 2]| match () {
        () if reduced => at[0],
        () if still => at[1],
        () if lost => at[1].min(20. * at[0]),
        () => 20. * at[0],
    };
    let there = sheet
        .followers
        .live(&now, move |at| there(at).clamp(LEAST, 1.));
    // Glass that dissolved would show the page through it.
    let stands = Live::new(1.);
    let under = if s.frosted.get() && still {
        &stands
    } else {
        &there
    };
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

    let mode = s.playlists.dialog.as_ref().map(|d| &d.mode);
    let name = if sheet.rename {
        s.tr("Rename playlist")
    } else {
        s.tr("New playlist")
    };
    let (art, detail) = match mode {
        Some(Mode::Rename(target)) => super::dialog::edit_head(s, target),
        _ => {
            let saving = matches!(mode, Some(Mode::SaveQueue));
            let count = if saving {
                s.player
                    .as_deref()
                    .map_or(0, |p| usize::from(p.current.is_some()) + p.upcoming.len())
            } else {
                sheet.count
            };
            let detail =
                (count > 0).then(|| trn!("Starts with {n} song" | "Starts with {n} songs" % count));
            let playing = s.current().filter(|_| saving);
            let art = playing.and_then(crate::art::track_url);
            let art = art.map(|url| url.into_owned());
            (art.or_else(|| sheet.art.clone()), detail)
        }
    };
    let action = match mode {
        Some(Mode::SaveQueue) => s.tr("Save"),
        _ if sheet.rename => s.tr("Rename"),
        _ => s.tr("Create"),
    };
    if mode.is_some() {
        let said = Said {
            art,
            detail,
            action,
        };
        sheet.said.replace(said);
    }
    let Said {
        art,
        detail,
        action,
    } = sheet.said.borrow().clone();
    let picture = dialog::sleeve(s, art.as_deref(), 56.);
    let title = dialog::head(s, picture, &name, detail.as_deref())
        .absolute(PAD, PAD)
        .w(inside)
        .h(56.);
    // A translated heading must fit before any part of it is visible.
    let measure = |text: &str, style: Type| parts::slots::wide(text, style.style(), 0.);
    let letters = measure(&name, Type::Section).max(
        detail
            .as_deref()
            .map_or(0., |text| measure(text, Type::SecondLine)),
    );
    let fits = (PAD + 56. + 16. + letters + 4.).min(w - PAD + 4.);
    let visible = sheet.followers.live(&now, move |at| {
        let [_, _, width, height] = shape(at[0]);
        (room(width, fits, (fits + 40.).min(w)) * room(height, 80., 100.)).max(LEAST)
    });
    let title = title.live_opacity(&visible);

    let label = s.tr("Name");
    let empty = s.tr("Playlist name");
    let leaving = rune::TextEdit::new(sheet.left.0.as_str());
    let draft = if open { &s.playlists.draft } else { &leaving };
    let revision = s.playlists.revision;
    let submit = move |s: &mut State, tx: &mut Tx| {
        if s.playlists.revision == revision {
            s.playlists.sheet.pressed(tx);
            super::dialog::submit(s);
        }
    };
    let field = choice::field(look, Say::new("playlist-name", &label), draft, &empty, None)
        .w(inside)
        .h(40.)
        .py(11.)
        .autofocus()
        .select_all_on_focus(true)
        // Also after a press: it is where the letters go.
        .focus_ring_always()
        .on_edit(|s: &mut State| &mut s.playlists.draft)
        .on_submit(submit);
    let across = sheet
        .followers
        .live(&now, move |at| (shape(at[0])[2] - 2. * PAD).max(1.));
    let field = col()
        .absolute(PAD, FIELD - 26. - less * 0.4)
        .gap(8.)
        .w(inside)
        .child(say(&label, Type::Button, look.ink))
        .child(field.live_width(&across));
    let text = if draft.text.is_empty() {
        &empty
    } else {
        &draft.text
    };
    let need = (measure(&label, Type::Button).max(measure(text, Type::SecondLine) + 24.)
        + PAD * 2.)
        .min(w - 12.);
    let field_ink = sheet.followers.live(&now, move |at| {
        let [_, _, width, height] = shape(at[0]);
        (room(width, need, (need + 28.).min(w))
            * room(height, 168., 188.)
            * room(width, fits, (fits + 40.).min(w)))
        .max(LEAST)
    });
    let field = field.live_opacity(&field_ink);

    let privacy = if open {
        s.playlists.privacy
    } else {
        sheet.left.1
    };
    let chosen = WHO.iter().position(|(who, _)| *who == privacy);
    let reduced = s.wheel.reduced.get();
    let who = (!sheet.rename).then(|| {
        let prompt = s.tr("Who can see it");
        let group = row().role("radiogroup").label(&prompt);
        let answers = choice::answers(
            look,
            group,
            choice::Room::All(inside),
            "playlist-privacy",
            &words,
            chosen,
            reduced,
            |i| {
                let key = format!("playlist-privacy-{i}");
                choice::answer(look, Say::new(&key, words[i]), chosen == Some(i), reduced).on_entry(
                    move |s, _| {
                        if s.playlists.revision == revision {
                            s.playlists.privacy = WHO[i].0;
                        }
                    },
                )
            },
        );
        let detail = match privacy {
            PlaylistPrivacy::Private => s.tr("Only you."),
            PlaylistPrivacy::Unlisted => s.tr("Anyone with the link."),
            PlaylistPrivacy::Public => s.tr("Everyone."),
        };
        let who = col()
            .absolute(PAD, CHOICE - less * 0.7)
            .w(inside)
            .gap(8.)
            .child(say(&prompt, Type::Button, look.ink))
            .child(answers)
            .child(parts::words(&detail, Type::SecondLine, look.ink2));
        let fade = sheet.followers.live(&now, move |at| {
            let [_, _, width, height] = shape(at[0]);
            (room(height, h - 24., h) * room(width, 260., 320.)).max(LEAST)
        });
        who.live_opacity(&fade)
    });

    let cancel = s.tr("Cancel");
    let empty = draft.text.trim().is_empty();
    let mut submit_label = Say::new("playlist-submit", &action);
    let why = s.tr("Enter a playlist name.");
    if empty {
        submit_label = submit_label.can(parts::Can::No(&why));
    }
    let buttons = dialog::answers(inside, [&cancel, &action])
        .absolute(PAD, h - FOOT)
        .w(inside)
        .child(
            dialog::leave(s, "playlist-cancel", &cancel).on_entry(move |s, tx| {
                if s.playlists.revision == revision {
                    s.playlists.sheet.pressed(tx);
                    crate::menus::close(s);
                }
            }),
        )
        .child(
            dialog::submit(s, submit_label, true)
                .disabled(empty)
                .on_entry(submit),
        );
    let buttons = hung(buttons, |w, h| [w, h]);
    let buttons = shown(buttons, |_, h| room(h, 224., 250.));

    let plus = (!still).then(|| {
        let plus = Glyph::Plus.el(20., look.ink2);
        let plus = el().absolute(w * 0.5 - 10., h * 0.5 - 10.).child(plus);
        let plus_ink = sheet.followers.live(&now, move |at| {
            let width = shape(at[0])[2];
            (1. - room(width, fits - 24., fits + 12.)).max(LEAST)
        });
        hung(plus, |w, h| [w * 0.5, h * 0.5])
            .live_opacity(&plus_ink)
            .inert()
            .a11y_hidden()
    });
    let all = |el: El| el.absolute(0., 0.).size(w, h);
    let ground = all(dialog::ground(s, "playlist-ground"));
    let surface = el()
        .key("playlist-sheet")
        .role("dialog")
        .label(name.as_str())
        .absolute(x, y)
        .size(w, h)
        // Each by itself, or the glass finds nothing behind it.
        .child(ground.live_rect(&rect).live_opacity(under))
        .child(
            all(el())
                .clip_rounded(CORNER)
                .live_rect(&rect)
                .live_opacity(&there)
                .children(plus)
                .child(title)
                .child(field)
                .children(who)
                .child(buttons),
        );
    let (scrim, shaded) = (look.scrim, sheet.shaded);
    let dim = sheet.followers.live(&now, move |at| {
        let ink = at[usize::from(!reduced)];
        // The page would light up between the picker's shade and this one.
        let part = match (shaded, open) {
            (true, true) => 0.6 + 0.4 * ink,
            (true, false) => (0.6 + 0.4 * ink).min(3. * ink),
            _ => ink,
        };
        scrim.alpha(scrim.a * part)
    });
    // Another one once it leaves, so that the focus goes back at once.
    let over = |el: El| el.absolute(0., 0.).size(window.0, window.1);
    let shade = over(el()).live_fill(&dim);
    if !open {
        // The page has the presses again, but for a second one in the same place.
        let again = sheet.closed.map(|[x, y]| {
            let near = 2. * pop::APART;
            el().key("playlist-again")
                .absolute(x - pop::APART, y - pop::APART)
                .size(near, near)
                .a11y_hidden()
                .on_press(|_: &mut State| ())
        });
        let layer = over(col()).key("playlist-leaving");
        return Some(
            layer
                .child(shade.inert())
                .child(surface.inert())
                .children(again),
        );
    }
    let layer = over(col())
        .key("playlist-layer")
        // Not with the second click on the button it came out of.
        .child(shade.hit().on_entry(move |s, tx| {
            if s.playlists.revision == revision
                && s.playlists.draft.text == s.playlists.sheet.initial
            {
                s.playlists.sheet.pressed(tx);
                crate::menus::close(s);
            }
        }))
        // Or a press beside its buttons would reach the scrim.
        .on_mount(|s: &mut State, _| s.presses.opened())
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
    use crate::ui::tokens::width::DIALOG as WIDE;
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

    assert!(rt.find("playlist-sheet").is_none(), "it stays, unseen");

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
    rt.update(|s, _| s.playlists.draft = rune::TextEdit::new("Keep this draft"));
    rt.frame(0.);
    rt.pointer_down(60., 250.);
    rt.pointer_up(60., 250.);
    rt.frame(0.);
    assert!(asked(&rt.state), "a press outside lost the draft");

    // It leaves, and the page has the presses again at once.
    press(&mut rt, "playlist-cancel");
    rt.frame(1. / 60.);
    assert!(!asked(&rt.state) && rt.find("playlist-ground").is_some());
    press(&mut rt, "home");
    rt.frame(0.);
    assert_eq!(rt.state.page, crate::Page::Home, "the page lost a press");
}

/// The button of the picker goes with that, so it ends in what the picker was
/// opened from, and the focus goes there too.
#[cfg(all(test, feature = "probe"))]
#[test]
fn out_of_the_picker_it_goes_back_to_what_opened_that() {
    use featherplay_store::ReduceMotion;
    use rune::{Env, Key, Runtime, tooling::HeadlessScopeGuard};

    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("long-playlist", true).unwrap();
    s.settings.reduce_motion = ReduceMotion::Off;
    let mut rt = crate::shell::app(s).headless_runtime((1100., 800.), Env::new(true, 1.));
    let play = |rt: &mut Runtime<State>, n: usize| {
        for _ in 0..n {
            rt.frame(1. / 60.);
        }
    };
    let ground = |rt: &Runtime<State>| rt.presented("playlist-ground").map(|(r, _)| r);
    let near = |a: [f32; 4], b: [f32; 4]| {
        let middle = |r: [f32; 4]| [r[0] + r[2] * 0.5, r[1] + r[3] * 0.5];
        let (a, b) = (middle(a), middle(b));
        (a[0] - b[0]).hypot(a[1] - b[1])
    };
    let press = |rt: &mut Runtime<State>, key: &str| {
        let (x, y) = rt.find(key).unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
    };
    let escape = |rt: &mut Runtime<State>| {
        rt.key(Key::Escape.into());
        rt.key_up(Key::Escape.into());
    };
    play(&mut rt, 12);
    // An earlier one, from another button.
    press(&mut rt, "sidebar-create");
    play(&mut rt, 40);
    escape(&mut rt);
    play(&mut rt, 40);

    const OPENER: &str = "browse-add-0-1";
    let opener = rt.presented(OPENER).unwrap().0;
    press(&mut rt, OPENER);
    play(&mut rt, 20);
    let button = rt.presented("destination-new").unwrap().0;
    press(&mut rt, "destination-new");
    play(&mut rt, 1);
    let first = ground(&rt).unwrap();
    assert!(near(first, button) < 60., "{first:?} came from {button:?}");
    play(&mut rt, 60);
    let open = ground(&rt).unwrap();
    escape(&mut rt);
    let mut last = open;
    for _ in 0..60 {
        play(&mut rt, 1);
        let Some(now) = ground(&rt) else { break };
        last = now;
    }
    assert!(near(last, opener) < 40., "{last:?} went to {opener:?}");
    assert!(ground(&rt).is_none(), "it stays");
    let on = rt.elements().into_iter().find(|e| e.focused);
    assert_eq!(on.and_then(|e| e.key).as_deref(), Some(OPENER));

    // The second click on Cancel does not pick the song below it.
    press(&mut rt, "sidebar-create");
    play(&mut rt, 40);
    let (x, y) = rt.find("playlist-cancel").unwrap();
    for _ in 0..2 {
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1. / 60.);
    }
    assert!(!asked(&rt.state) && ground(&rt).is_some());
    let picked = |rt: &Runtime<State>| (0..12).find(|i| super::selected(&rt.state, *i));
    assert_eq!(picked(&rt), None);
    play(&mut rt, 60);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    play(&mut rt, 1);
    assert!(picked(&rt).is_some(), "there is no song below it");
}

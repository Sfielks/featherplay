//! The page on which a person signs in or chooses an account. It is told what
//! to show, so it can be looked at without one.

use featherplay_core::{text::plain, tr};
use rune::{Align, El, Side, Tx, col, el, row};

use crate::State;
use crate::ui::motion;
use crate::ui::parts::menu::{self, Row as Item};
use crate::ui::parts::{Can, Glyph, Inks, Say, button, say, target, words};
use crate::ui::tokens::{Type, lifted, radius};

/// What a control of the page asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Act {
    Google,
    /// One of the browsers found.
    Browser(usize),
    /// The list of the others, open or closed.
    Which(bool),
    Rescan,
    Paste,
    PasteNow,
    /// Out of a way that was begun, to all of them.
    Ways,
    Front,
    Guest,
    Keep,
    /// The account with this `Person::id`, wherever it is by now.
    Pick(String),
    Default,
    Refresh,
    Switch,
    Reconnect,
    AskOut,
    /// Whether signing out clears the queue, pins and stats as well.
    Clear(bool),
    /// The two answers to that.
    Stay,
    Out,
}

pub(crate) const INTRO: &str = "Sign in, and your playlists and likes come with you. Search, radio and everything else already work without an account.";

pub(crate) struct Browser<'a> {
    pub name: &'a str,
    /// It keeps apps from reading its sign-in.
    pub blocked: bool,
}

pub(crate) struct Ways<'a> {
    pub intro: &'static str,
    /// Google's page can be opened from here.
    pub google: bool,
    /// None while they are looked for.
    pub browsers: Option<Vec<Browser<'a>>>,
    pub preferred: usize,
    pub default_unusable: bool,
    pub which: bool,
    /// Someone is signed in, and stays so until another one is.
    pub switching: bool,
}

pub(crate) struct Person {
    /// The account's own, so that a press ends when another comes to its place.
    pub id: String,
    pub name: String,
    pub detail: String,
    pub photo: Option<String>,
    pub active: bool,
}

pub(crate) enum Step<'a> {
    Ways(Ways<'a>),
    Browser(&'a str),
    #[cfg_attr(
        not(any(windows, feature = "probe")),
        allow(dead_code, reason = "the sign-in window is Windows-only")
    )]
    Window,
    Paste,
    Wait(&'static str, bool),
    /// After a sign-in, among several.
    Choose(People),
    /// Who is signed in.
    Account(People),
    Offline,
}

pub(crate) struct People {
    pub list: Vec<Person>,
    pub loading: bool,
}

pub(crate) struct Page<'a> {
    pub step: Step<'a>,
    /// What went wrong.
    pub message: Option<&'a str>,
    pub unsaved: bool,
    /// Where the session is kept. None until that is known.
    pub storage: Option<&'static str>,
    /// Presses made for an earlier one do nothing.
    pub revision: u64,
}

const ART: f32 = 220.;
/// Leave space for the browser controls to stay on one line.
const BESIDE: f32 = 400. + GAP * 0.5 + ART;
const WORDS: f32 = 440.;
const GAP: f32 = 56.;
/// The key of the words, beside which Google's window opens.
pub(crate) const PLACE: &str = "account-words";

pub(super) fn on(control: El, revision: u64, act: Act) -> El {
    control.on_press(move |s: &mut State, tx: &mut Tx| super::act(s, tx, revision, act.clone()))
}

struct Draw<'a> {
    s: &'a State,
    revision: u64,
}

impl Draw<'_> {
    fn pill(&self, key: &str, label: &'static str, solid: bool, act: Act) -> El {
        let label = self.s.tr(label);
        let pill = button::pill(&self.s.look, Say::new(key, &label), solid, None);
        on(pill.h(36.).radius(18.), self.revision, act)
    }

    /// A button without a ground, whose word stands in line with the text.
    fn plain(&self, key: &str, label: &'static str, act: Act) -> El {
        let look = &self.s.look;
        let label = self.s.tr(label);
        let base = target(look, Say::new(key, &label), false)
            .h(36.)
            .px(14.)
            .radius(18.)
            .hover_fill(look.hover)
            .child(say(&label, Type::Button, look.ink2).group_color(look.ink));
        on(base, self.revision, act)
    }

    fn title(&self, name: &str, big: bool) -> El {
        let look = &self.s.look;
        let title = words(name, Type::PageTitle, look.ink);
        let title = if big {
            title.font(rune::TextStyle {
                size: 34.,
                ..Type::PageTitle.style().lh(42.)
            })
        } else {
            title
        };
        title.role("heading").label(name)
    }

    fn sub(&self, line: &str) -> El {
        words(line, Type::Text, self.s.look.ink2).pt(6.)
    }

    /// What becomes of the password and the session, beside a lock.
    fn promise(&self, storage: Option<&'static str>) -> Option<El> {
        let look = &self.s.look;
        let line = words(&self.s.tr(storage?), Type::SecondLine, look.ink2)
            .grow(1.)
            .min_w(0.);
        Some(
            row()
                .w_full()
                .gap(10.)
                .items_start()
                .child(Glyph::Lock.el(16., look.ink2))
                .child(line),
        )
    }

    fn trouble(&self, message: &str) -> El {
        let look = &self.s.look;
        row()
            .w_full()
            .mt(18.)
            .px(14.)
            .py(12.)
            .gap(12.)
            .items_start()
            .radius(radius::SURFACE)
            .fill(look.raised)
            .role("alert")
            .label(message)
            .child(Glyph::Info.el(20., look.ink2))
            .child(words(message, Type::Text, look.ink).grow(1.).min_w(0.))
    }

    fn panel(&self) -> El {
        col()
            .w_full()
            .radius(radius::SURFACE)
            .fill(self.s.look.raised)
    }

    /// Numbered steps. The numbers are read with their words.
    fn steps(&self, list: &[(String, String)]) -> El {
        let look = &self.s.look;
        let mut steps = col().w_full().pt(22.).pb(20.).gap(18.).role("list");
        for (i, (name, line)) in list.iter().enumerate() {
            let number = (i + 1).to_string();
            let place = row()
                .size(24., 24.)
                .radius(12.)
                .center()
                .fill(look.tone)
                .child(say(&number, Type::Label, look.ink));
            let text = col()
                .grow(1.)
                .min_w(0.)
                .child(words(name, Type::RowTitle, look.ink))
                .child(words(line, Type::Text, look.ink2));
            steps = steps.child(
                row()
                    .w_full()
                    .gap(16.)
                    .items_start()
                    .role("listitem")
                    .label(format!("{number}. {name}. {line}"))
                    .child(place)
                    .child(text),
            );
        }
        steps
    }

    fn row(&self, picture: El, name: &str, line: &str) -> El {
        let look = &self.s.look;
        // What it says can change by itself.
        let said = (!line.is_empty()).then(|| {
            let said = words(line, Type::SecondLine, look.ink2).wrap_anywhere();
            motion::answers(said.key(line), self.s.wheel.reduced.get())
        });
        let lines = col()
            .grow(1.)
            .min_w(0.)
            .mount_whole()
            .child(say(name, Type::RowTitle, look.ink).help_when_truncated(name))
            .children(said);
        row()
            .w_full()
            .min_h(58.)
            .px(14.)
            .py(10.)
            .gap(14.)
            .center_y()
            .child(row().w(24.).center().child(picture))
            .child(lines)
    }

    fn ways(&self, of: &Ways<'_>, page: &Page<'_>, room: f32) -> El {
        let look = &self.s.look;
        let s = self.s;
        let mut base = col()
            .w_full()
            .child(self.title(&s.tr(/* tr */ "Bring your library"), true))
            .child(self.sub(&s.tr(of.intro)))
            .children(page.message.map(|m| self.trouble(m)));
        if of.google {
            let google = self
                .pill("account-window", "Sign in with Google", true, Act::Google)
                .h(44.)
                .px(22.)
                .radius(22.);
            base = base.child(row().pt(22.).child(google));
        }
        base = base.children(self.promise(page.storage).map(|p| p.pt(14.)));
        let line = el().h(1.).mx(14.).fill(look.hair);
        base = base.child(
            self.panel()
                .mt(26.)
                .child(self.browsers(of, room))
                .child(line)
                .child(self.paste_row()),
        );
        let last = if of.switching {
            self.plain("account-cancel-switch", "Cancel", Act::Keep)
        } else {
            self.plain("account-guest", "Continue without signing in", Act::Guest)
        };
        base.child(row().pt(16.).ml(-14.).child(last))
    }

    fn browsers(&self, of: &Ways<'_>, room: f32) -> El {
        let s = self.s;
        let look = &s.look;
        let name = s.tr("Use your browser");
        let globe = || Glyph::Globe.el(20., look.ink2);
        let Some(list) = &of.browsers else {
            return self.row(globe(), &name, &s.tr("Looking for browsers…"));
        };
        let open = |i: &usize| list.get(*i).is_some_and(|b| !b.blocked);
        let first = Some(of.preferred)
            .filter(open)
            .or_else(|| list.iter().position(|b| !b.blocked));
        let Some(first) = first else {
            let line = match list.first() {
                None => s.tr("None found that featherplay can open"),
                Some(b) => tr!(
                    "{} on this PC is set to keep apps from reading its sign-in, so featherplay can't use it. Pasting from any browser works without it.",
                    b.name
                ),
            };
            let again = self.small("account-rescan", &s.tr("Try again"), Act::Rescan);
            return self.with_end(self.row(globe(), &name, &line), again, room);
        };
        let of_first = list[first].name;
        let mut line = tr!("{}, with a temporary profile", of_first);
        if of.default_unusable {
            line = format!(
                "{line}. {}",
                s.tr("Your default browser can't be used to sign in")
            );
        }
        let mut end = row().gap(4.).center_y().child(self.small(
            "account-browser",
            &tr!("Use {}", of_first),
            Act::Browser(first),
        ));
        if list.len() > 1 {
            let other = s.tr(/* tr */ "Another browser");
            let which = button::round(
                look,
                Inks::plain(look),
                button::Spot::Head,
                Say::new("account-which", &other),
                Glyph::Down,
                if of.which {
                    button::On::Tone
                } else {
                    button::On::Never
                },
            )
            .expanded(of.which);
            let mut which = on(which, self.revision, Act::Which(!of.which));
            if of.which {
                which = which.portal("home-popup", self.which(list, first));
            }
            end = end.child(which);
        }
        self.with_end(self.row(globe(), &name, &line), end, room)
    }

    /// What can be done about a row, under its words where there is no room beside them.
    fn with_end(&self, line: El, end: El, room: f32) -> El {
        let end = row().key("account-end").child(end);
        let end = motion::answers(end, self.s.wheel.reduced.get());
        if room < 400. {
            col()
                .w_full()
                .child(line)
                .child(row().pl(52.).pb(12.).child(end))
        } else {
            line.child(end)
        }
    }

    fn small(&self, key: &str, label: &str, act: Act) -> El {
        let pill = button::pill(&self.s.look, Say::new(key, label), false, None);
        on(pill, self.revision, act)
    }

    fn which(&self, list: &[Browser<'_>], first: usize) -> El {
        let s = self.s;
        let revision = self.revision;
        let label = s.tr("Another browser");
        let mut panel = menu::menu(&s.look, "account-browsers", &label, "account-which", 240.)
            .modal(true, |s: &mut State| s.post().send(super::close_menu))
            .modal_wheel_outside(true)
            .anchored_fit("account-which", Side::Bottom, Align::End, 4.);
        let why = s.tr(/* tr */ "It keeps apps from reading its sign-in");
        for (i, browser) in list.iter().enumerate() {
            let key = format!("account-browser-{i}");
            let mut say = Say::new(&key, browser.name);
            if browser.blocked {
                say = say.can(Can::No(&why));
            }
            let of = Item {
                chosen: Some(i == first),
                ..Item::default()
            };
            let item = menu::item(&s.look, say, of);
            panel = panel.child(if browser.blocked {
                item
            } else {
                on(item, revision, Act::Browser(i))
            });
        }
        let panel = crate::frosted::Surface::Menu.apply(s, panel);
        motion::pop(panel, s.wheel.reduced.get())
    }

    fn paste_row(&self) -> El {
        let look = &self.s.look;
        let name = self.s.tr("Paste from any browser");
        let line = self.s.tr(/* tr */ "If neither of these works");
        let base = target(look, Say::new("account-paste", &name), true)
            .w_full()
            .justify_start()
            .radius(radius::SURFACE)
            .hover_fill(look.hover)
            .child(
                self.row(Glyph::Pen.el(20., look.ink2), &name, &line)
                    .grow(1.)
                    .min_w(0.)
                    .a11y_hidden(),
            )
            .child(row().pr(14.).child(Glyph::Right.el(16., look.ink2)));
        on(base, self.revision, Act::Paste)
    }

    fn paste(&self, page: &Page<'_>) -> El {
        let s = self.s;
        let keys = if cfg!(target_os = "macos") {
            "⌥⌘I"
        } else {
            "F12"
        };
        let list = [
            (
                s.tr(/* tr */ "Sign in at music.youtube.com"),
                s.tr(/* tr */ "In a private window of your browser"),
            ),
            (
                tr!("Press {} and open Network", keys),
                s.tr(/* tr */ "Filter for “browse”, then reload the page"),
            ),
            (
                s.tr(/* tr */ "Right-click the browse request"),
                s.tr(/* tr */ "Choose Copy as cURL"),
            ),
        ];
        let now = self.pill(
            "account-submit-paste",
            "Paste and sign in",
            true,
            Act::PasteNow,
        );
        let back = self.plain(
            "account-ways",
            /* tr */ "Back to the other ways",
            Act::Ways,
        );
        let note = s.tr("A cookie header or cookies.txt works too. Keep this private and clear your clipboard afterwards.");
        col()
            .w_full()
            .child(self.title(&s.tr("Paste from any browser"), false))
            .child(self.sub(&s.tr(
                /* tr */ "For when featherplay can't open a sign-in itself.",
            )))
            .children(page.message.map(|m| self.trouble(m)))
            .child(self.steps(&list))
            .child(row().flex_wrap().gap(8.).child(now).child(back))
            .child(words(&note, Type::SecondLine, s.look.ink2).pt(22.))
    }

    fn browser(&self, name: &str, page: &Page<'_>) -> El {
        let s = self.s;
        let list = [
            (
                s.tr(/* tr */ "Sign in there"),
                s.tr(/* tr */ "On Google's own page"),
            ),
            (
                s.tr(/* tr */ "Close that window"),
                s.tr(
                    /* tr */ "featherplay picks up the session once it's closed",
                ),
            ),
        ];
        col()
            .w_full()
            .child(self.title(&tr!("Finish in {}", name), false))
            .child(self.sub(&tr!(
                "A {} window has opened, with a profile only for this.",
                name
            )))
            .child(self.steps(&list))
            .child(row().child(self.pill("account-cancel-browser", "Cancel", false, Act::Ways)))
            .children(self.promise(page.storage).map(|p| p.pt(28.)))
    }

    fn window(&self, page: &Page<'_>) -> El {
        let s = self.s;
        let front = self.pill(
            "account-front",
            /* tr */ "Bring it to the front",
            false,
            Act::Front,
        );
        let cancel = self.plain("account-window-cancel", "Cancel", Act::Ways);
        col()
            .w_full()
            .child(self.title(&s.tr(/* tr */ "Finish in the sign-in window"), false))
            .child(self.sub(&s.tr(/* tr */ "Google's page opened in a window of its own. It closes by itself once you're signed in.")))
            .child(row().flex_wrap().pt(24.).gap(8.).child(front).child(cancel))
            .children(self.promise(page.storage).map(|p| p.pt(28.)))
    }

    fn people(&self, of: &People, choose: bool) -> Option<El> {
        let s = self.s;
        let look = &s.look;
        if of.loading {
            let line = words(&s.tr("Loading accounts…"), Type::Text, look.ink2);
            return Some(line.pt(22.).role("status"));
        }
        if of.list.is_empty() {
            return None;
        }
        let mut panel = self.panel().mt(22.);
        for (i, person) in of.list.iter().enumerate() {
            if i > 0 {
                panel = panel.child(el().h(1.).mx(14.).fill(look.hair));
            }
            let name = plain(person.name.trim());
            let end = if !person.active {
                None
            } else if choose {
                Some(say(&s.tr("Default"), Type::SecondLine, look.ink2))
            } else {
                Some(Glyph::Check.el(20., look.ink))
            };
            let mut label = name.to_string();
            let told = match (person.active, choose) {
                (true, true) => s.tr("Default"),
                (true, false) => s.tr("Current account"),
                _ => String::new(),
            };
            for part in [&person.detail, &told] {
                if !part.is_empty() {
                    label = format!("{label} · {part}");
                }
            }
            let key = format!("account-pick-{}", person.id);
            let lines = col()
                .grow(1.)
                .min_w(0.)
                .child(say(&name, Type::RowTitle, look.ink).help_when_truncated(name.as_ref()))
                .children((!person.detail.is_empty()).then(|| {
                    say(&person.detail, Type::SecondLine, look.ink2)
                        .help_when_truncated(&person.detail)
                }));
            let fill = |base: El| {
                base.w_full()
                    .min_h(60.)
                    .px(14.)
                    .py(10.)
                    .gap(14.)
                    .justify_start()
                    .center_y()
                    .radius(radius::SURFACE)
                    .child(face(s, &name, person.photo.as_deref(), 40.))
                    .child(lines)
                    .children(end)
            };
            panel = panel.child(if person.active && !choose {
                fill(row().key(key.as_str()).label(&label))
            } else {
                let base = target(look, Say::new(&key, &label), true).hover_fill(look.hover);
                on(fill(base), self.revision, Act::Pick(person.id.clone()))
            });
        }
        Some(panel)
    }

    fn choose(&self, of: &People, page: &Page<'_>) -> El {
        let s = self.s;
        let line = if of.loading || of.list.is_empty() {
            String::new()
        } else {
            tr!(
                "This Google account has {}. Each has its own library.",
                of.list.len()
            )
        };
        let mut acts = row().flex_wrap().pt(16.).gap(8.);
        if !of.loading {
            if of.list.is_empty() {
                acts = acts.child(self.pill("account-refresh", "Try again", true, Act::Refresh));
            }
            acts = acts.child(self.pill(
                "account-default",
                "Use default account",
                false,
                Act::Default,
            ));
        }
        let later = s.tr(
            /* tr */ "You can change it later, from your name in the sidebar.",
        );
        col()
            .w_full()
            .child(self.title(&s.tr("Choose an account"), false))
            .children((!line.is_empty()).then(|| self.sub(&line)))
            .children(page.message.map(|m| self.trouble(m)))
            .children(self.people(of, true))
            .child(acts.child(self.plain("account-out", "Sign out", Act::AskOut)))
            .child(words(&later, Type::SecondLine, s.look.ink2).pt(16.))
    }

    fn account(&self, of: &People, page: &Page<'_>) -> El {
        let s = self.s;
        let refresh = if of.list.is_empty() {
            "Try again"
        } else {
            "Refresh accounts"
        };
        let mut acts = row().flex_wrap().pt(16.).gap(8.);
        if !of.loading {
            acts = acts.child(self.pill("account-refresh", refresh, false, Act::Refresh));
        }
        acts = acts
            .child(self.pill(
                "account-switch",
                "Switch Google account",
                false,
                Act::Switch,
            ))
            .child(self.plain("account-out", "Sign out", Act::AskOut));
        col()
            .w_full()
            .child(self.title(&s.tr("Account"), false))
            .children(page.message.map(|m| self.trouble(m)))
            .children(self.people(of, false))
            .child(acts)
    }

    fn offline(&self, page: &Page<'_>) -> El {
        let s = self.s;
        let line = s.tr("Can’t reach the music service. Your sign-in is still saved.");
        let again = self.pill("account-reconnect", "Try again", true, Act::Reconnect);
        let out = self.plain("account-out", "Sign out", Act::AskOut);
        col()
            .w_full()
            .child(self.title(&s.tr("Account"), false))
            .child(self.sub(&line))
            .children(page.message.map(|m| self.trouble(m)))
            .child(row().flex_wrap().pt(22.).gap(8.).child(again).child(out))
    }

    fn wait(&self, line: &'static str, cancel: bool) -> El {
        let s = self.s;
        let cancel = cancel.then(|| {
            row()
                .pt(20.)
                .child(self.pill("account-cancel-paste", "Cancel", false, Act::Ways))
        });
        col()
            .w_full()
            .role("status")
            .child(self.title(&s.tr(line), false))
            .children(cancel)
    }
}

/// Somebody's photo. The first letters of the name stand there until it comes, and where
/// there is none.
pub(crate) fn face(s: &State, name: &str, photo: Option<&str>, side: f32) -> El {
    let mut parts = name.split_whitespace().filter_map(|w| w.chars().next());
    let first = parts.next().unwrap_or('?');
    let last = parts.next_back().filter(|_| side >= 32.);
    let letters = [Some(first), last];
    let letters: String = letters
        .into_iter()
        .flatten()
        .flat_map(char::to_uppercase)
        .collect();
    let style = match side {
        ..32. => Type::Label,
        32. ..48. => Type::Button,
        _ => Type::Section,
    };
    let letters = row()
        .size(side, side)
        .radius(side * 0.5)
        .center()
        .fill(s.look.tone)
        .a11y_hidden()
        .child(say(&letters, style, s.look.ink));
    match photo {
        Some(photo) => row()
            .size(side, side)
            .a11y_hidden()
            // Whoever places the face gives it a key of its own.
            .child(s.portrait(photo, side, letters).key("account-photo")),
        None => letters,
    }
}

/// The sleeve of a kind that is still to come.
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    Liked,
    Playlists,
    Albums,
    Artists,
}

pub(crate) fn sleeve(s: &State, kind: Kind, side: f32) -> El {
    let look = &s.look;
    let corner = match kind {
        Kind::Artists => side * 0.5,
        _ => radius::cover(side),
    };
    let base = el().size(side, side).radius(corner).center();
    let edge = look.edge.unwrap_or(look.hair);
    let glyph = match kind {
        Kind::Liked => Glyph::Heart,
        Kind::Albums => Glyph::Disc,
        Kind::Artists => Glyph::Artist,
        Kind::Playlists => {
            let half = (side - 3.) * 0.5;
            let part = || el().size(half, half).fill(look.no_cover);
            let line = || row().gap(3.).child(part()).child(part());
            let parts = col().gap(3.).child(line()).child(line());
            return base.clip_rounded(corner).border(1., edge).child(parts);
        }
    };
    let jacket = base
        .fill(look.no_cover)
        .border(1., edge)
        .child(glyph.el((side * 0.25).clamp(22., 34.), look.ink2));
    lifted(look, jacket)
}

/// Three sample sleeves from Home. This never reads the listener's library.
fn samples() -> rune::Shape {
    use rune::{Color, LineCap, Shape};
    let ink = Color::srgb;
    let paper = ink(0xf8ecd6);
    let sun = ink(0xe98b46);
    let night = ink(0x39212c);
    Shape::new().view_box(240., 232.)
        .fill_svg("M95 6 Q96 0 102 1 L235 25 Q241 26 239 33 L214 171 Q213 178 206 176 L67 152 Z", ink(0x4052a8))
        .fill_svg("M100 75 Q151 57 170 137 Q194 126 222 130 L214 171 Q213 178 206 176 L90 156 Z", ink(0x2d3b82))
        .stroke_svg("M98 11 L131 55 M114 5 L134 55 M132 8 L140 55 M157 13 L144 55 M186 18 L155 55 \
                     M210 23 L160 58 M235 48 L163 62 M228 84 L164 68 M221 119 L165 74", 2., LineCap::Round, ink(0x5767b8))
        .fill_svg("M6 60 L143 35 Q151 33 152 41 L177 179 L26 207 L0 68 Q-1 61 6 60 Z", ink(0x4ca3a3))
        .fill_svg("M14 141 L45 135 L43 211 L26 207 Z", ink(0x317d81))
        .stroke_svg("M90 76 Q96 68 111 73 M100 66 Q106 60 114 63 M120 60 Q127 56 135 59", 2., LineCap::Round, paper)
        .rounded_rect([25., 77., 154., 154.], 6., night)
        .fill_svg("M57 167 A45 46 0 0 1 147 167 Z", sun)
        .fill_svg("M146 93 A11 11 0 0 0 156 113 A14 14 0 0 1 146 93 Z", paper)
        .stroke_svg("M95 14h1 M116 19h1 M172 28h1 M190 50h1 M208 43h1 M226 37h1 M202 77h1 M187 96h1 M196 102h1", 1.5, LineCap::Round, paper)
        .stroke_svg("M25 169h154 M25 176h154 M25 183h154 M25 190h154 M25 197h154 \
                     M25 204h154 M25 211h154 M25 218h154 M26 225h152", 4., LineCap::Butt, ink(0x291a23))
        .stroke_svg("M74 170h16 m4 0h16 m4 0h16 M77 177h14 m4 0h14 m4 0h14 \
                     M79 184h14 m2 0h14 m2 0h14 M80 191h12 m4 0h12 m4 0h12 \
                     M81 198h12 m3 0h12 m3 0h12 M83 205h10 m4 0h10 m4 0h10 \
                     M85 212h10 m2 0h10 m2 0h10 M86 219h8 m4 0h8 m4 0h8 \
                     M88 226h8 m2 0h8 m2 0h8", 2., LineCap::Butt, sun)
}

fn library(s: &State, room: f32, beside: bool) -> El {
    /// The room between the two columns of names.
    const BETWEEN: f32 = 28.;
    let width = room.min(240.);
    let label = |name| {
        words(&s.tr(name), Type::Label, s.look.ink2)
            .max_w((room.min(292.) - BETWEEN) * 0.5)
            .wrap_anywhere()
    };
    let column = |names: [&'static str; 3]| col().gap(12.).children(names.map(label));
    col()
        .w(if beside { room.min(292.) } else { room })
        .items_center()
        .pt(if beside { 50. } else { 0. })
        .gap(12.)
        .a11y_hidden()
        .inert()
        .child(
            rune::canvas(samples())
                .size(width, width * 232. / 240.)
                .mb(18.),
        )
        .child(
            row()
                .gap(BETWEEN)
                .items_start()
                .child(column(["Liked songs", "Albums", "Podcasts"]))
                .child(column(["Playlists", "Artists", "History"])),
        )
}

pub(crate) fn view(s: &State, page: &Page<'_>, width: f32, gutter: f32) -> El {
    let draw = Draw {
        s,
        revision: page.revision,
    };
    let beside = width >= BESIDE;
    let gap = (width - WORDS - ART).clamp(GAP * 0.5, GAP);
    let room = if beside {
        WORDS.min(width - gap - ART)
    } else {
        width
    };
    let (key, words) = match &page.step {
        Step::Ways(of) => ("ways", draw.ways(of, page, room)),
        Step::Browser(name) => ("browser", draw.browser(name, page)),
        Step::Window => ("window", draw.window(page)),
        Step::Paste => ("paste", draw.paste(page)),
        Step::Wait(line, cancel) => ("wait", draw.wait(line, *cancel)),
        Step::Choose(of) => ("choose", draw.choose(of, page)),
        Step::Account(of) => ("account", draw.account(of, page)),
        Step::Offline => ("offline", draw.offline(page)),
    };
    let unsaved = page.unsaved.then(|| {
        draw.trouble(&s.tr("Your sign-in works for this run only. featherplay couldn’t save it."))
    });
    // Google's window opens where they would stand.
    let bare = matches!(page.step, Step::Window | Step::Account(_) | Step::Offline);
    let words = col()
        .key(format!("account-{key}"))
        .w_full()
        .child(words)
        .children(unsaved);
    let words = col()
        .key(PLACE)
        .w(room)
        .max_w(WORDS.max(if beside { 0. } else { width.min(560.) }))
        .child(motion::answers(words, s.wheel.reduced.get()));
    let mut base = if beside {
        row().gap(gap).items_start()
    } else {
        col().gap(50.)
    };
    base = base.w_full().child(words);
    if !bare {
        let space = if beside { width - room - gap } else { width };
        base = base.child(library(s, space, beside));
    }
    crate::ui::scroll("account-page")
        .ml(-gutter)
        .w(width + 2. * gutter)
        .px(gutter)
        .pt(12.)
        .pb(32.)
        .child(base)
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn the_library_labels_fit_beside_sign_in_above_the_bar() {
    use rune::{Env, tooling::HeadlessScopeGuard};
    let _scope = HeadlessScopeGuard::enter();
    let mut s = crate::probe::start("still-home", true).unwrap();
    super::preview(&mut s, "ways");
    let mut rt = crate::shell::app(s).headless_runtime((1100., 600.), Env::new(true, 1.));
    rt.set_system_reduced_motion(true);
    rt.frame(0.);
    rt.frame(0.25);
    let [x, _, w, _] = rt.presented(PLACE).unwrap().0;
    let mut labels = rt
        .elements()
        .into_iter()
        .filter(|e| e.path.contains("account-page") && e.rect[0] >= x + w && e.text.is_some())
        .peekable();
    assert!(labels.peek().is_some());
    for label in labels {
        assert!(
            !label.text_cut && label.rect[1] + label.rect[3] <= rt.state.wheel.bar_top.get(),
            "{:?} at {:?}",
            label.text,
            label.rect
        );
    }
}

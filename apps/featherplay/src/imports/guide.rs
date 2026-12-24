//! Where the playlist is now, and how it gets here from there.
use std::borrow::Cow;

use featherplay_controller::link::elsewhere::Service;
use featherplay_core::tr;
use rune::{col, el, row};

use super::*;
use crate::ui::motion::{self, Followers, Motion, speed};
use crate::ui::parts::choice::{Room, answer, answers};
use crate::ui::parts::{Glyph, Say, button, say, target, words as text};
use crate::ui::tokens::{Type, radius};

/// Every address that the app opens for an import. Each was looked at on 24 December
/// 2026, and is to be looked at again before a larger release: the steps go by them.
mod address {
    pub const EXPORTIFY: &str = "https://exportify.app/";
    pub const OTHER_EXPORTIFY: &str = "https://exportify.net/";
    pub const SPOTIFY: &str = "https://www.spotify.com/account/privacy/";
    pub const APPLE: &str = "https://privacy.apple.com/";
    pub const TAKEOUT: &str = "https://takeout.google.com/";
    pub const FREE_YOUR_MUSIC: &str = "https://freeyourmusic.com/";
    pub const ITS_PRIVACY: &str = "https://freeyourmusic.com/privacy-policy";
}

/// Where a playlist can be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Origin {
    At(Service),
    /// In another account of the service that featherplay plays from.
    Here,
}

const ORIGINS: [Origin; 9] = [
    Origin::At(Service::Spotify),
    Origin::At(Service::AppleMusic),
    Origin::Here,
    Origin::At(Service::Deezer),
    Origin::At(Service::Tidal),
    Origin::At(Service::AmazonMusic),
    Origin::At(Service::SoundCloud),
    Origin::At(Service::Qobuz),
    Origin::At(Service::Pandora),
];

type Words = Cow<'static, str>;

impl Origin {
    fn name(self) -> Words {
        let name = match self {
            Self::At(Service::Spotify) => "Spotify",
            Self::At(Service::AppleMusic) => "Apple Music",
            Self::At(Service::Deezer) => "Deezer",
            Self::At(Service::Tidal) => "TIDAL",
            Self::At(Service::AmazonMusic) => "Amazon Music",
            Self::At(Service::SoundCloud) => "SoundCloud",
            Self::At(Service::Qobuz) => "Qobuz",
            Self::At(Service::Pandora) => "Pandora",
            Self::Here => return tr!("Another account here").into(),
        };
        name.into()
    }

    /// What is special about it, in the list.
    fn hint(self) -> Option<Words> {
        match self {
            Self::At(Service::AppleMusic) => Some(tr!("Apple can copy them for you").into()),
            Self::Here => Some(tr!("The exact songs").into()),
            Self::At(_) => None,
        }
    }
}

/// What happens beside the steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ends {
    /// A file is brought.
    File,
    /// The playlists come by themselves.
    Comes,
    /// A link opens the playlist.
    Link,
}

/// One way from there to here.
struct Way {
    name: Words,
    time: Words,
    steps: Vec<(Words, Option<Words>)>,
    ends: Ends,
    /// The page that the first step is about.
    opens: Option<(&'static str, Words)>,
    also: Vec<(&'static str, Words)>,
    foot: Option<Words>,
}

fn step(what: impl Into<Words>, more: impl Into<Words>) -> (Words, Option<Words>) {
    (what.into(), Some(more.into()))
}

fn bare(what: impl Into<Words>) -> (Words, Option<Words>) {
    (what.into(), None)
}

fn its_privacy() -> (&'static str, Words) {
    (address::ITS_PRIVACY, tr!("Its privacy page").into())
}

/// For the services that neither save a file themselves nor have a free tool of their own.
fn by_tool(origin: Origin) -> Way {
    let plain = tr!(
        "Without a tool, a text file works too: one song a line, the artist, a dash, then the title."
    );
    let foot = if origin == Origin::At(Service::SoundCloud) {
        let missing = tr!("Many songs there exist nowhere else, so expect some to be missing.");
        format!("{missing} {plain}").into()
    } else {
        plain.into()
    };
    Way {
        name: tr!("With a web tool").into(),
        time: tr!("A few minutes").into(),
        steps: vec![
            step(
                tr!("Open Free Your Music and connect {}", origin.name()),
                tr!("A company runs it, not featherplay. It sees your playlists once you connect."),
            ),
            step(
                tr!("Export the playlist as a CSV file"),
                tr!("It's in the playlist's menu. Up to 200 songs are free on the web."),
            ),
            bare(tr!("Bring the CSV file here")),
        ],
        ends: Ends::File,
        opens: Some((address::FREE_YOUR_MUSIC, tr!("Open Free Your Music").into())),
        also: vec![its_privacy()],
        foot: Some(foot),
    }
}

fn from_spotify() -> Vec<Way> {
    let tool = Way {
        name: tr!("With a web tool").into(),
        time: tr!("A few minutes").into(),
        steps: vec![
            step(
                tr!("Open Exportify and sign in to Spotify there"),
                tr!(
                    "Free and open source. It only reads your playlists. It isn't part of featherplay."
                ),
            ),
            step(
                tr!("Export the playlist you want"),
                tr!("Exporting all of them gives a zip file. Unpack it first."),
            ),
            bare(tr!("Bring the CSV file here")),
        ],
        ends: Ends::File,
        opens: Some((address::EXPORTIFY, tr!("Open Exportify").into())),
        also: vec![(
            address::OTHER_EXPORTIFY,
            tr!("Or use {}", "exportify.net").into(),
        )],
        foot: None,
    };
    let own = Way {
        name: tr!("From Spotify itself").into(),
        time: tr!("Some days").into(),
        steps: vec![
            bare(tr!("Open your account's privacy page and sign in")),
            step(
                tr!("Ask for a copy of your account data"),
                tr!("The full listening history isn't needed."),
            ),
            step(
                tr!("Wait for Spotify's email"),
                tr!("It takes some days. Come back here when it's there."),
            ),
            step(
                tr!("Unpack the zip and bring the file called Playlist here"),
                tr!("It has all your own playlists."),
            ),
        ],
        ends: Ends::File,
        opens: Some((address::SPOTIFY, tr!("Open the privacy page").into())),
        also: Vec::new(),
        foot: None,
    };
    vec![tool, own]
}

fn from_apple() -> Vec<Way> {
    let copies = Way {
        name: tr!("Apple copies them").into(),
        time: tr!("Minutes to hours").into(),
        steps: vec![
            bare(tr!("Open Apple's Data and Privacy page and sign in")),
            step(
                tr!("Ask to transfer a copy of your data, and pick your playlists"),
                tr!("Only playlists you made yourself. Needs an active subscription."),
            ),
            step(
                tr!("Sign in to the account you use in featherplay"),
                tr!("Apple asks for it on the way."),
            ),
        ],
        ends: Ends::Comes,
        opens: Some((address::APPLE, tr!("Open Apple's page").into())),
        also: Vec::new(),
        foot: None,
    };
    let file = Way {
        name: tr!("With a file").into(),
        time: tr!("A few minutes").into(),
        steps: vec![
            bare(tr!("On a Mac, open the Music app and select the playlist")),
            step(
                tr!("Export the playlist from the File menu"),
                tr!("As a text file, not XML."),
            ),
            bare(tr!("Bring the text file here")),
        ],
        ends: Ends::File,
        opens: None,
        also: vec![
            (
                address::FREE_YOUR_MUSIC,
                tr!("Open Free Your Music").into(),
            ),
            its_privacy(),
        ],
        foot: Some(
            tr!("No Mac? Free Your Music saves a CSV file, free for up to 200 songs. A company runs it, and it sees your playlists once you connect.").into(),
        ),
    };
    vec![copies, file]
}

fn from_here() -> Vec<Way> {
    let link = Way {
        name: tr!("With a link").into(),
        time: tr!("A minute").into(),
        steps: vec![
            step(
                tr!("In the other account, set the playlist to Unlisted"),
                tr!("Unlisted means anyone with the link can open it."),
            ),
            bare(tr!("Copy its link and paste it into the search here")),
            step(
                tr!("Copy it to a new playlist"),
                tr!("It's in the playlist's menu. Afterwards the other one can be private again."),
            ),
        ],
        ends: Ends::Link,
        opens: None,
        also: Vec::new(),
        foot: None,
    };
    let file = Way {
        name: tr!("With a file").into(),
        time: tr!("Mostly the same day").into(),
        steps: vec![
            bare(tr!("Open Google Takeout, signed in to the other account")),
            bare(tr!(
                "Keep only the playlists selected, and start the export"
            )),
            bare(tr!("Wait for the email, then unpack the zip")),
            step(
                tr!("Bring the playlist's CSV file here"),
                tr!("It has the exact songs, so nothing needs checking."),
            ),
        ],
        ends: Ends::File,
        opens: Some((address::TAKEOUT, tr!("Open Takeout").into())),
        also: Vec::new(),
        foot: None,
    };
    vec![link, file]
}

fn ways(origin: Origin) -> Vec<Way> {
    match origin {
        Origin::At(Service::Spotify) => from_spotify(),
        Origin::At(Service::AppleMusic) => from_apple(),
        Origin::Here => from_here(),
        Origin::At(Service::Pandora) => vec![Way {
            name: tr!("As a text file").into(),
            time: tr!("As long as it takes to type").into(),
            steps: vec![
                step(
                    tr!("Make a text file with one song a line"),
                    tr!("The artist, a dash, then the title: Maren Holt - Grey Weather"),
                ),
                bare(tr!("Save it as a TXT file")),
                bare(tr!("Bring the text file here")),
            ],
            ends: Ends::File,
            opens: None,
            also: Vec::new(),
            foot: Some(tr!("We found no tool for Pandora that we can recommend.").into()),
        }],
        Origin::At(_) => vec![by_tool(origin)],
    }
}

/// What is chosen on the page.
pub(super) struct Guide {
    pub from: Option<Origin>,
    way: usize,
    /// A link brought us here, and whether it named a playlist.
    link: Option<bool>,
    /// The steps come one after the other.
    comes: Motion,
    followers: Followers<f32>,
}

impl Default for Guide {
    fn default() -> Self {
        Self {
            from: None,
            way: 0,
            link: None,
            comes: Motion::paced(speed::REVEAL, speed::REVEAL),
            followers: Followers::default(),
        }
    }
}

impl Guide {
    pub(super) fn ends(&self) -> Ends {
        let ways = self.from.map(ways);
        ways.and_then(|ways| Some(ways.get(self.way)?.ends))
            .unwrap_or(Ends::File)
    }

    fn again(&mut self) {
        self.comes = Motion::paced(speed::REVEAL, speed::REVEAL);
    }
}

/// The page with the steps of the service that a pasted link is of.
pub(crate) fn from_link(s: &mut State, service: Service, playlist: bool) {
    open(s);
    s.imports.start.guide = Guide {
        from: Some(Origin::At(service)),
        link: Some(playlist),
        ..Guide::default()
    };
}

pub(super) fn choose(s: &mut State, origin: Option<Origin>, tx: &mut Tx) {
    let was = s.imports.start.guide.from;
    s.imports.start.guide = Guide {
        from: origin,
        ..Guide::default()
    };
    let back = was.and_then(|was| ORIGINS.iter().position(|o| *o == was));
    let key = match (origin, back) {
        (None, Some(at)) => format!("import-from-{at}"),
        _ => "import-services".into(),
    };
    tx.scroll_to_instant(page::PAGE, 0., 0.);
    s.imports.page.focus = Some(key);
}

fn turn_to(s: &mut State, way: usize) {
    let guide = &mut s.imports.start.guide;
    if guide.way != way {
        guide.way = way;
        guide.again();
    }
}

pub(super) fn poll(s: &mut State, tx: &mut Tx) {
    let still = s.hidden || s.wheel.reduced.get();
    let guide = &mut s.imports.start.guide;
    if guide.from.is_none() {
        return;
    }
    guide.comes.follow(true, (&*tx).into(), !still);
    guide.followers.at(&guide.comes.value());
    if guide.comes.moving() {
        tx.wake_after(Duration::ZERO);
    }
}

#[cfg(feature = "probe")]
pub(super) fn hold(s: &mut State, what: &str) -> Result<(), String> {
    let mut numbers = what.split('-').skip(1).map(str::parse::<usize>);
    let mut next = || numbers.next().and_then(Result::ok);
    let from = next().and_then(|i| ORIGINS.get(i).copied());
    let guide = &mut s.imports.start.guide;
    guide.from = Some(from.ok_or("No such service")?);
    guide.way = next().unwrap_or(0);
    Ok(())
}

fn browse(address: &'static str) -> impl Fn(&mut State, &mut Tx) + 'static {
    move |s, tx| {
        // The pictures and the tests open nothing.
        if cfg!(any(test, feature = "probe")) {
            return;
        }
        let opened = tx.open_url_then(address, |s: &mut State, result, _| {
            if result.is_err() {
                s.notice(tr!("Couldn't open the link."));
            }
        });
        if opened.is_err() {
            s.notice(tr!("Couldn't open the link."));
        }
    }
}

/// The services, or the steps from one of them. `between` stands over the services.
pub(super) fn view(s: &State, width: f32, between: Option<El>) -> El {
    let still = s.wheel.reduced.get();
    let guide = &s.imports.start.guide;
    match guide.from {
        Some(origin) => {
            let key = format!("import-guide-{}", origin.name());
            motion::pane(steps_from(s, origin, width).key(key), still)
        }
        None => {
            let page = col()
                .w_full()
                .key("import-guide")
                .child(start::title(s, &s.tr("Import playlists")))
                .children(between)
                .child(services(s));
            motion::pane(page, still)
        }
    }
}

/// The question over the services, and them.
fn services(s: &State) -> El {
    let look = &s.look;
    let ask = s.tr("Where is your playlist now?");
    let mut list = col().ml(-12.).mr(-12.).role("list").label(&ask);
    for (i, origin) in ORIGINS.into_iter().enumerate() {
        let (key, name) = (format!("import-from-{i}"), origin.name());
        let hint = origin.hint();
        let one = target(look, Say::new(&key, &name), true)
            .w_full()
            .h(46.)
            .px(12.)
            .gap(12.)
            .radius(radius::ROW)
            .hover_fill(look.hover)
            .child(say(&name, Type::RowTitle, look.ink).grow(1.).min_w(0.))
            .children(
                hint.as_ref()
                    .map(|hint| say(hint, Type::SecondLine, look.ink2)),
            )
            .child(Glyph::Right.el(16., look.ink3));
        let one = match &hint {
            Some(hint) => one.description(hint.as_ref()),
            None => one,
        };
        list =
            list.child(one.on_press(move |s: &mut State, tx: &mut Tx| choose(s, Some(origin), tx)));
    }
    let ask = text(&ask, Type::Section, look.ink)
        .role("heading")
        .label(&ask)
        .pt(22.)
        .pb(10.);
    col().w_full().child(ask).child(list)
}

/// A pill whose sign says that it leaves the app.
fn leaves(s: &State, key: &str, name: &str, solid: bool) -> El {
    let look = &s.look;
    let ink = if solid { look.on_solid } else { look.ink };
    button::pill(look, Say::new(key, name), solid, None)
        .h(36.)
        .radius(18.)
        .role("link")
        .child(Glyph::Open.el(16., ink))
}

fn steps_from(s: &State, origin: Origin, width: f32) -> El {
    let look = &s.look;
    let still = s.wheel.reduced.get();
    let guide = &s.imports.start.guide;
    let ways = ways(origin);
    let chosen = guide.way.min(ways.len() - 1);
    let name = origin.name();
    let (title, lead) = match guide.link {
        Some(playlist) => {
            let title = if playlist {
                tr!("This playlist is on {}", name)
            } else {
                tr!("This link is from {}", name)
            };
            let lead = if origin == Origin::At(Service::AppleMusic) {
                tr!(
                    "featherplay can't read playlists from there. Apple can copy your own ones for you, or you bring them as a file."
                )
            } else {
                tr!(
                    "featherplay can't read playlists from there. Save it as a file, then bring it here."
                )
            };
            (title, Some(lead))
        }
        None if origin == Origin::Here => (tr!("From another account here").to_owned(), None),
        None => (tr!("From {}", name), None),
    };
    let mut page = col().w_full();
    if guide.link.is_none() {
        let all = s.tr("All services");
        page = page.child(
            target(look, Say::new("import-services", &all), false)
                .self_start()
                .h(32.)
                .ml(-8.)
                // Its ring needs the room over it.
                .mt(3.)
                .mb(-3.)
                .pl(8.)
                .pr(12.)
                .gap(6.)
                .radius(16.)
                .hover_fill(look.hover)
                .child(Glyph::Left.el(16., look.ink2))
                .child(say(&all, Type::SecondLine, look.ink2))
                .on_press(|s: &mut State, tx: &mut Tx| choose(s, None, tx)),
        );
    }
    page = page
        .child(start::title(s, &title))
        .children(lead.map(|lead| text(lead, Type::Text, look.ink2).max_w(440.).pt(6.)));
    if ways.len() > 1 {
        let names: Vec<&str> = ways.iter().map(|way| way.name.as_ref()).collect();
        let room = width.min(if s.class() == crate::ui::size::Class::Narrow {
            width
        } else {
            380.
        });
        let base = row()
            .role("radiogroup")
            .label(s.tr("Which way"))
            .focus_group();
        let row = answers(
            look,
            base,
            Room::All(room),
            "import-ways",
            &names,
            Some(chosen),
            still,
            |i| {
                let key = format!("import-way-{i}");
                answer(look, Say::new(&key, names[i]), chosen == i, still)
                    .on_press(move |s: &mut State, _: &mut Tx| turn_to(s, i))
            },
        );
        page = page.child(el().pt(20.).child(row));
    }
    page.child(steps(s, &ways[chosen]).key(format!("import-steps-{chosen}")))
}

fn steps(s: &State, way: &Way) -> El {
    let look = &s.look;
    let guide = &s.imports.start.guide;
    guide.followers.clear();
    let now = guide.comes.value();
    // The buttons and what is under them come last. Each has the time of two.
    let parts = way.steps.len() + 3;
    let comes = |el: El, i: usize| {
        let ink = move |at: &f32| motion::seen(*at, (i, parts), [0., 2.]);
        let up = move |at: &f32| [0., motion::RISE * (1. - ink(at))];
        el.live_opacity(&guide.followers.live(&now, ink))
            .live_offset(&guide.followers.live(&now, up))
    };
    let time = row()
        .gap(8.)
        .center_y()
        .pt(18.)
        .pb(14.)
        .child(Glyph::Timer.el(16., look.ink2))
        .child(say(&way.time, Type::SecondLine, look.ink2));
    let mut list = col().w_full().role("list");
    for (i, (what, more)) in way.steps.iter().enumerate() {
        let number = el()
            .size(26., 26.)
            .shrink_by(0.)
            .mt(-3.)
            .radius(13.)
            .fill(look.tone)
            .center()
            .child(say(&(i + 1).to_string(), Type::Button, look.ink));
        let words = col()
            .grow(1.)
            .min_w(0.)
            .gap(2.)
            .child(text(what, Type::RowTitle, look.ink))
            .children(
                more.as_ref()
                    .map(|more| text(more, Type::SecondLine, look.ink2)),
            );
        let one = row()
            .role("listitem")
            .w_full()
            .items_start()
            .gap(14.)
            .pt(3.)
            .pb(11.)
            .child(number)
            .child(words);
        list = list.child(comes(one, i));
    }
    let foot = way
        .foot
        .as_ref()
        .map(|foot| text(foot, Type::SecondLine, look.ink2).max_w(440.));
    let mut buttons = row().flex_wrap().gap(8.);
    let mut any = false;
    if let Some((address, name)) = &way.opens {
        any = true;
        buttons = buttons.child(leaves(s, "import-open", name, true).on_press(browse(address)));
    } else if way.ends == Ends::Link {
        any = true;
        let name = s.tr("Paste the link");
        buttons = buttons.child(
            button::pill(look, Say::new("import-paste", &name), true, None)
                .h(36.)
                .radius(18.)
                .on_press(|s: &mut State, tx: &mut Tx| crate::search::focus(s, tx)),
        );
    }
    for (i, (address, name)) in way.also.iter().enumerate() {
        any = true;
        let key = format!("import-also-{i}");
        buttons = buttons.child(leaves(s, &key, name, false).on_press(browse(address)));
    }
    // What a button is for stands over it, and what else there is under it.
    let first = way.opens.is_none();
    let (over, under) = if first { (foot, None) } else { (None, foot) };
    let changes = way.opens.is_some().then(|| {
        let line = if way.ends == Ends::Comes {
            tr!("Pages change. If a name is different, look for “transfer”.")
        } else {
            tr!("Pages change. If a name is different, look for “export” or “file”.")
        };
        text(line, Type::SecondLine, look.ink2)
    });
    let acts = col()
        .w_full()
        .pl(40.)
        .pt(6.)
        .gap(12.)
        .children(over)
        .children(any.then_some(buttons));
    let notes = col()
        .w_full()
        .pl(40.)
        .pt(14.)
        .gap(10.)
        .children(under)
        .children(changes);
    let at = way.steps.len();
    col()
        .w_full()
        .child(time)
        .child(list)
        .child(comes(acts, at))
        .child(comes(notes, at + 1))
}

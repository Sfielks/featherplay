//! The page's ground: a sheet on the frame that the sidebar and the top row make.
use rune::{Color, El, el};

use super::sidebar::{TRAVEL, under};
use crate::{State, appearance, chrome};

const CORNER: f32 = 14.;

/// From `left`, where the sidebar's edge comes to rest, to the window's right edge
/// and foot. It is wider by what that edge travels, so it has no end on the way.
pub(super) fn view(s: &State, left: f32, (width, height): (f32, f32)) -> El {
    let (corner, side) = if left > 0. { (CORNER, 1.) } else { (0., 0.) };
    el().key("page-sheet")
        .absolute(left, chrome::HEIGHT)
        .size(width - left + TRAVEL, height - chrome::HEIGHT)
        .corners([corner, 0., 0., 0.])
        .fill(ground(s))
        .border_sides([1., 0., 0., side], s.look.hair)
        .a11y_hidden()
}

fn ground(s: &State) -> Color {
    let frame = under(s);
    if frame.a == 1. {
        s.look.ground
    } else {
        through(appearance::mica_page(s.theme.dark), frame)
    }
}

/// `page` as it looks on the window's material alone, with the frame between them.
/// Two things are out of reach. A page weaker than the frame would have to take some
/// of it away: then the frame alone is there. And no ink is lighter than white or
/// darker than black: the light page is about three levels darker than asked for.
fn through(page: Color, frame: Color) -> Color {
    let a = 1. - (1. - page.a) / (1. - frame.a);
    if a <= 0. {
        return Color::TRANSPARENT;
    }
    let [of, under] = [page, frame].map(|c| c.alpha(1.).premul_srgb(1.));
    let [r, g, b] = std::array::from_fn(|i| {
        let ink = (of[i] * page.a - under[i] * frame.a * (1. - a)) / a;
        (ink * 255.).round().clamp(0., 255.) as u8
    });
    Color::srgb_u8(r, g, b).alpha(a)
}

/// A page at one of its moments, what it begins with, and what the line of a title has
/// over its letters. Then the column that has this in a wider window, and what the list
/// beside it begins with.
#[cfg(all(test, feature = "probe"))]
type Begins = (
    &'static str,
    &'static str,
    f32,
    Option<(&'static str, &'static str)>,
);
#[cfg(all(test, feature = "probe"))]
const BEGINS: [Begins; 16] = [
    ("home", "home-feature", 0., None),
    ("home, bad offline", "home-name", 6., None),
    ("home, guest", "Start with a song", 6., None),
    ("explore", "Explore", 6., None),
    ("history", "History", 6., None),
    ("library", "Library", 6., None),
    ("stats", "Stats", 6., None),
    ("room", "Listen together", 6., None),
    ("account", "Account", 6., None),
    ("home, import start", "Import playlists", 6., None),
    ("home, import which", "Which playlists?", 6., None),
    (
        "search",
        "header-cover",
        0.,
        Some(("browse-head", "search-all")),
    ),
    (
        "artist",
        "header-cover",
        0.,
        Some(("browse-head", "Top songs")),
    ),
    ("album", "header-cover", 0., Some(("browse-head", "1 song"))),
    (
        "playlist",
        "header-cover",
        0.,
        Some(("browse-head", "playlist-find")),
    ),
    (
        "home, import done",
        "import-cover",
        0.,
        Some(("import-head", "import-tab-0")),
    ),
];

#[cfg(all(test, feature = "probe"))]
#[test]
fn every_page_begins_as_far_below_the_edge() {
    use rune::{Env, tooling::HeadlessScopeGuard};

    let _scope = HeadlessScopeGuard::enter();
    for (moment, first, over, beside) in BEGINS {
        let (page, what) = moment.split_once(", ").unwrap_or((moment, ""));
        let mut s = crate::probe::start(&format!("still-{page}"), true).unwrap();
        match what.split_once(' ') {
            Some(("bad", what)) => crate::home::preview(&mut s, what).unwrap(),
            None if what == "guest" => s.signed_in = false,
            _ => (),
        }
        let mut rt = super::app(s).headless_runtime((480., 800.), Env::new(true, 1.));
        rt.set_system_reduced_motion(true);
        if let Some(what) = what.strip_prefix("import ") {
            rt.update(|s, tx| crate::imports::preview(s, what, tx).unwrap());
        }
        for (width, lead, side) in [
            (480., 20., 20.),
            (799., 20., 20.),
            (800., 24., 24.),
            (1039., 24., 24.),
            (1040., 24., 40.),
            (1440., 32., 40.),
        ] {
            rt.set_viewport((width, 800.), 1.);
            for _ in 0..20 {
                rt.frame(1. / 60.);
            }
            let all = rt.elements();
            let [sheet, edge, ..] = rt.presented("page-sheet").unwrap().0;
            let [_, y, _, h] = rt.presented("page-header").unwrap().0;
            assert_eq!(
                [y, h, edge],
                [0., chrome::HEIGHT, chrome::HEIGHT],
                "{moment} at {width}"
            );
            // Where a column begins, and what is there.
            let begins = |column: &str| {
                let inside = all.iter().filter(|e| {
                    let shows = e.visible[2] > 0. && e.visible[3] > 0.;
                    shows && e.path.split('/').rev().skip(1).any(|part| part == column)
                });
                let inside: Vec<_> = inside.collect();
                let top = inside.iter().map(|e| e.visible[1]).reduce(f32::min)?;
                let there = inside.into_iter().filter(|e| e.rect[1] <= top + 24.);
                Some((top - chrome::HEIGHT, there.collect::<Vec<_>>()))
            };
            let list = crate::scene::list(&rt.state);
            let mut columns = vec![(list.as_str(), first)];
            if let Some((head, second)) = beside.filter(|_| width >= 799.) {
                columns = vec![(head, first), (list.as_str(), second)];
            }
            for (at, (column, first)) in columns.into_iter().enumerate() {
                let place = format!("{column} of {moment} at {width}");
                let (top, there) = begins(column).unwrap_or_else(|| panic!("no {place}"));
                assert_eq!(top, lead - over, "{place}");
                let is = |name: &Option<String>| name.as_deref() == Some(first);
                let mut there = there.iter();
                let it = there.find(|e| is(&e.key) || is(&e.label) || is(&e.text));
                let it = it.unwrap_or_else(|| panic!("no {first} in {place}"));
                if at == 0 {
                    assert_eq!(it.rect[0] - sheet, side, "{place}");
                    if page == "explore" {
                        let [tab, y, ..] = rt.presented("tab-releases").unwrap().0;
                        assert_eq!(tab + crate::ui::tokens::space::TAB_REACH, it.rect[0]);
                        assert!(y > it.rect[1] + it.rect[3]);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[test]
fn a_page_over_the_frame_comes_as_near_as_it_can() {
    // The first channel, over a material that has this one.
    let on = |ground: Color, back: f32| {
        let [ink, .., a] = ground.premul_srgb(1.);
        ink * 255. + back * (1. - a)
    };
    let frame = [Color::BLACK.alpha(0.43), Color::BLACK.alpha(0.035)];
    for (dark, back, darker) in [(true, 32., 0.), (false, 243., 3.)] {
        let page = appearance::mica_page(dark);
        let frame = frame[usize::from(!dark)];
        let between = through(page, frame);
        let missing = on(page, back) - on(between, on(frame, back));
        assert!((missing - darker).abs() < 1., "{dark}: {missing}");
    }
    // Neither lighter than white nor darker than black.
    let white = through(Color::WHITE.alpha(0.65), frame[1]);
    assert_eq!(white.alpha(1.), Color::WHITE);
    let black = through(Color::BLACK.alpha(0.5), Color::WHITE.alpha(0.3));
    assert_eq!(black.alpha(1.), Color::BLACK);
    // A page as weak as the frame, or weaker, leaves the frame alone there.
    for page in [0., 0.2, 0.43] {
        let page = through(Color::WHITE.alpha(page), frame[0]);
        assert_eq!(page, Color::TRANSPARENT);
    }
}

#[cfg(all(test, feature = "probe"))]
#[test]
fn settings_keeps_the_top_row_and_sheet_in_every_section() {
    use rune::{Env, tooling::HeadlessScopeGuard};

    let _scope = HeadlessScopeGuard::enter();
    let s = crate::probe::start("still-settings", true).unwrap();
    let mut rt = super::app(s).headless_runtime((1568., 960.), Env::new(true, 1.));
    rt.set_system_reduced_motion(true);
    for width in [1568., 480., 800., 1100., 2560.] {
        rt.set_viewport((width, 960.), 1.);
        for section in [
            "Playback",
            "Sound",
            "Lyrics",
            "Scrobbling",
            "Discord",
            "Look",
            "General",
            "Keyboard",
            "Network",
            "Account",
            "About",
        ] {
            rt.update(move |s, _| assert!(crate::preferences::preview_section(s, section)));
            rt.frame(1. / 60.);
            let rect = |key| {
                rt.presented(key)
                    .unwrap_or_else(|| panic!("no {key} in {section} at {width}"))
                    .0
            };
            let [x, y, ..] = rect("page-sheet");
            let [left, top, ..] = rect("preferences-top");
            assert_eq!(
                [left, top, y],
                [x, 0., chrome::HEIGHT],
                "{section} at {width}"
            );
            let [_, back, _, h] = rect("back");
            assert!(back >= 0. && back + h <= y, "back outside the top row");
            let [x, y, w, h] = rect("preferences-field");
            let [title, top, ..] = rect("preferences-title");
            assert_eq!(
                [x, y, h],
                [title, crate::search::TOP, 36.],
                "{section} at {width}"
            );
            assert!(
                x >= 0. && x + w <= width && (200. ..=460.).contains(&w),
                "search at {width}"
            );
            assert!(top >= chrome::HEIGHT, "{section} at {width}");
        }
    }
}

/// Over the window's material a second ground would make another shade.
#[cfg(all(test, feature = "probe"))]
#[test]
fn the_sidebar_and_the_top_row_are_one_frame() {
    use rune::{Env, tooling::HeadlessScopeGuard};

    let _scope = HeadlessScopeGuard::enter();
    let s = crate::probe::start("still-home", true).unwrap();
    let mut rt = super::app(s).headless_runtime((1100., 760.), Env::new(true, 1.));
    rt.frame(1. / 60.);
    let all = rt.elements();
    let fill = |key: &str| {
        let e = all.iter().find(|e| e.key.as_deref() == Some(key));
        e.unwrap_or_else(|| panic!("no {key}")).fill
    };
    assert_eq!(fill("featherplay"), under(&rt.state));
    assert_eq!([fill("sidebar-panel").a, fill("sidebar-top").a], [0., 0.]);
}

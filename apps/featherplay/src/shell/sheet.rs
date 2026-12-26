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

/// Settings has the whole height beside its sections, without an edge.
pub(super) fn plain(s: &State, left: f32, (width, height): (f32, f32)) -> El {
    el().key("settings-sheet")
        .absolute(left, 0.)
        .size(width - left, height)
        .fill(ground(s))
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

#[cfg(all(test, feature = "probe"))]
#[test]
fn every_page_begins_as_far_below_the_edge() {
    use rune::{Env, tooling::HeadlessScopeGuard};

    let _scope = HeadlessScopeGuard::enter();
    for page in [
        "home", "library", "explore", "history", "stats", "playlist", "album", "artist", "search",
        "room", "account", "import",
    ] {
        for (width, lead) in [(480., 20.), (860., 24.), (1100., 24.), (1440., 32.)] {
            let imports = page == "import";
            let page = if imports { "home" } else { page };
            let mut s = crate::probe::start(&format!("still-{page}"), true).unwrap();
            if imports {
                crate::imports::open(&mut s);
            }
            let mut rt = super::app(s).headless_runtime((width, 800.), Env::new(true, 1.));
            for _ in 0..90 {
                rt.frame(1. / 60.);
            }
            let list = crate::scene::list(&rt.state);
            let titled = super::lead(&rt.state) < rt.state.class().lead();
            let all = rt.elements();
            let first = all
                .iter()
                .filter(|e| e.path.split('/').rev().skip(1).any(|part| part == list))
                .filter(|e| e.visible[2] > 0. && e.visible[3] > 0.)
                .map(|e| e.visible[1])
                .fold(f32::INFINITY, f32::min);
            let wanted = chrome::HEIGHT + if titled { lead - 6. } else { lead };
            assert_eq!(first, wanted, "{list} at {width}");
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

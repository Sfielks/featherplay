//! Every shared part of the new design and every named movement, by name, on a
//! page of its own. `--page gallery/seek` shows one, `--gallery DIR` draws all
//! of them in both themes, and `tests` walks them. An entry is one line in
//! `parts::ENTRIES` or `moves::ENTRIES`.

mod draw;
mod moves;
mod parts;
#[cfg(test)]
mod tests;

pub(crate) use draw::{join, pictures};

use rune::{Cx, El, Pixels, Runtime, TextEdit, col, el, row, text};

use crate::State;
use crate::ui::light::{self, Cells, SIDE};
use crate::ui::look::Look;
use crate::ui::parts::{cover, slide::Slide};
use crate::ui::tokens::Type;

/// What the parts of an entry stand on.
#[derive(Clone, Copy, PartialEq)]
enum Ground {
    Page,
    Bar,
    Song,
}

/// What a hand does to a specimen before it is looked at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Hand {
    Off,
    /// The pointer lies on it, at this share of its width.
    Over(f32),
    Down(f32),
    /// The keyboard is on it.
    Keys,
}

/// One state of a part.
struct Shown {
    state: &'static str,
    hand: Hand,
    /// What the hand is on: its key.
    key: String,
    el: El,
}

pub(crate) struct Entry {
    pub name: &'static str,
    ground: Ground,
    /// It opens and closes, or goes from one to the other, on `Gallery::open`.
    pub moves: bool,
    view: fn(&State, &Gallery) -> Vec<Shown>,
}

pub(crate) fn entries() -> impl Iterator<Item = &'static Entry> {
    parts::ENTRIES.iter().chain(moves::ENTRIES)
}

/// A painted cover, so that no picture has to be fetched, and its colours.
struct Sleeve {
    picture: Pixels,
    cells: Cells,
}

pub(crate) struct Gallery {
    /// All of them when it is none.
    pub only: Option<&'static Entry>,
    pub open: bool,
    pub presses: usize,
    slides: [Slide; 12],
    edits: [TextEdit; 5],
    sleeves: [Sleeve; 3],
}

impl Gallery {
    pub(crate) fn new(name: Option<&str>) -> Result<Self, String> {
        let only = match name {
            Some(name) => Some(
                entries()
                    .find(|e| e.name == name)
                    .ok_or_else(|| format!("No {name} in the gallery"))?,
            ),
            None => None,
        };
        Ok(Self {
            only,
            open: false,
            presses: 0,
            slides: Default::default(),
            edits: [
                TextEdit::new(""),
                TextEdit::new("Late night"),
                TextEdit::new("Late night"),
                TextEdit::new("70000"),
                TextEdit::new("Late night"),
            ],
            sleeves: [
                sleeve(hills),
                sleeve(|x, y| {
                    if (x - 0.5).hypot(y - 0.42) < 0.27 {
                        [242, 198, 208]
                    } else {
                        [15, 123, 108]
                    }
                }),
                sleeve(|x, y| {
                    if ((x * 6. + y * 3.) as u32).is_multiple_of(2) {
                        [28, 48, 120]
                    } else {
                        [18, 26, 60]
                    }
                }),
            ],
        })
    }
}

impl Gallery {
    /// Another entry, as it is when nobody has touched it.
    pub(crate) fn show(&mut self, entry: &'static Entry) {
        self.only = Some(entry);
        self.open = false;
        self.slides = Default::default();
    }
}

/// A red sun over dark hills.
fn hills(x: f32, y: f32) -> [u8; 3] {
    let far = 0.62 + 0.06 * (x * 7.).sin();
    let near = 0.78 + 0.05 * (x * 5. + 2.).sin();
    if y > near {
        [38, 22, 40]
    } else if y > far {
        [96, 38, 58]
    } else if (x - 0.64).hypot(y - 0.4) < 0.17 {
        [255, 92, 60]
    } else {
        let k = y / 0.62;
        [
            (236. - 20. * k) as u8,
            (150. + 30. * k) as u8,
            (96. + 50. * k) as u8,
        ]
    }
}

fn sleeve(at: fn(f32, f32) -> [u8; 3]) -> Sleeve {
    const N: usize = SIDE * 25;
    let picture: Vec<u8> = (0..N * N)
        .flat_map(|i| {
            // Four samples a pixel, for edges as smooth as a photograph's.
            let mut sum = [0_u32; 3];
            for (dx, dy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let place = |p: usize, d: f32| (p as f32 + d) / N as f32;
                let c = at(place(i % N, dx), place(i / N, dy));
                for (sum, c) in sum.iter_mut().zip(c) {
                    *sum += u32::from(c);
                }
            }
            let [r, g, b] = sum.map(|v| (v / 4) as u8);
            [r, g, b, 255]
        })
        .collect();
    let small = image::RgbaImage::from_raw(N as u32, N as u32, picture.clone())
        .map(|image| crate::art::cells(&image))
        .expect("a square picture");
    Sleeve {
        picture: Pixels::from_rgba(N as u32, N as u32, picture),
        cells: small,
    }
}

const WIDE: f32 = 1000.;
const INSET: f32 = 32.;

fn sheet(s: &State, g: &Gallery, entry: &Entry) -> El {
    let look = &s.look;
    let shown = (entry.view)(s, g);
    let (title, note) = if entry.ground == Ground::Page {
        (look.ink, look.ink2)
    } else {
        (look.light.ink, look.light.ink2)
    };
    let mut specimens = row()
        .flex_wrap()
        .w(WIDE - 2. * INSET)
        .gap(28.)
        .items_start();
    for (i, it) in shown.into_iter().enumerate() {
        specimens = specimens.child(
            col()
                .gap(10.)
                .items_start()
                .child(
                    text(it.state)
                        .font(Type::Time.style())
                        .color(note)
                        .a11y_hidden(),
                )
                .child(el().key(format!("{}-{i}", entry.name)).child(it.el)),
        );
    }
    let base = col()
        .key(format!("sheet-{}", entry.name))
        .w(WIDE)
        .px(INSET)
        .pt(24.)
        .pb(36.)
        .gap(20.);
    ground(look, g, entry.ground, base)
        .child(
            row()
                .gap(16.)
                .center_y()
                .child(text(entry.name).font(Type::Section.style()).color(title))
                .children(entry.moves.then(|| moves::turn(s, g))),
        )
        .child(specimens)
}

fn ground(look: &Look, g: &Gallery, on: Ground, base: El) -> El {
    let light = look
        .light
        .band
        .map(|band| light::cast(Some(&g.sleeves[0].cells), band));
    let lay = |pixels: Pixels| el().absolute(0., 0.).w_full().h_full().pixels(&pixels);
    match (on, light) {
        (Ground::Page, _) => base.fill(look.ground),
        (Ground::Bar, None) => base.fill(look.bar),
        (Ground::Bar, Some(light)) => base.fill(look.bar).child(lay(cover::bar(
            &light,
            look.light.band.is_some_and(|b| b.dark()),
        ))),
        (Ground::Song, None) => base.fill(look.ground),
        (Ground::Song, Some(light)) => base.fill(look.ground).child(lay(cover::room(&light))),
    }
}

pub(super) fn view(s: &State, g: &Gallery, cx: &mut Cx<State>) -> El {
    let mut tips = crate::ui::parts::float::tips(&s.look, cx.window_size().0);
    if g.only.is_some_and(|only| only.name != "tip") {
        // The next specimen would be under it.
        tips.delay = Some(3600.);
    }
    cx.help_look(tips);
    let mut page = col().w_full().h_full().fill(s.look.ground);
    for entry in entries().filter(|e| g.only.is_none_or(|only| only.name == e.name)) {
        page = page.child(sheet(s, g, entry));
    }
    // Menus and dialogs lie over the sheet, as they do in the window.
    page.child(
        el().absolute(0., 0.)
            .w_full()
            .h_full()
            .overlay_target("gallery")
            .hover_passes_below(),
    )
}

/// Everything an entry shows, with what a hand would do to it.
fn specimens(s: &State) -> Vec<(String, Hand, String)> {
    let g = s.gallery.as_ref().expect("the gallery");
    let entry = g.only.expect("one entry");
    (entry.view)(s, g)
        .into_iter()
        .enumerate()
        .map(|(i, it)| (format!("{}-{i}", entry.name), it.hand, it.key))
        .collect()
}

fn act(rt: &mut Runtime<State>, within: &str, key: &str, hand: Hand) {
    let at = |rt: &Runtime<State>, k: f32| {
        let [x, y, w, h] = rt.presented(key).unwrap_or_else(|| panic!("no {key}")).0;
        (x + w * k, y + h * 0.5)
    };
    match hand {
        Hand::Off => {}
        Hand::Over(k) => {
            let (x, y) = at(rt, k);
            rt.pointer_move(x, y);
        }
        Hand::Down(k) => {
            let (x, y) = at(rt, k);
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
        }
        Hand::Keys => {
            let it = rt
                .elements()
                .into_iter()
                .find(|e| e.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("no {key}"));
            rt.focus_by_role_in(within, it.role, it.label.as_deref().unwrap_or_default());
        }
    }
}

fn let_go(rt: &mut Runtime<State>, hand: Hand) {
    if let Hand::Down(_) = hand {
        // Away from the control first, so that it is not pressed.
        rt.pointer_move(2., 2.);
        rt.pointer_up(2., 2.);
    }
    rt.pointer_move(2., 2.);
}

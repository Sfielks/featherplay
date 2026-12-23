//! Pictures of the gallery, drawn offscreen by a real GPU. Each specimen is
//! under a real pointer or the real keyboard when it is drawn, and a movement
//! is a strip of the same place at a few moments, there, back, and turned round
//! on its way.

use std::path::Path;

use image::{RgbaImage, imageops};
use rune::tooling::{HeadlessScopeGuard, HeadlessStepper, HeadlessStepperConfig};

use super::{Entry, WIDE, act, entries, let_go, specimens};
use crate::{State, shell};

const SCALE: f32 = 2.;
const FPS: f64 = 120.;
/// The moments of a movement that are drawn, in frames after it was turned.
const FILM: [usize; 6] = [0, 3, 6, 10, 15, 30];
/// When the last strip turns round.
const HALFWAY: usize = 6;

struct Table {
    stepper: HeadlessStepper<State>,
}

impl Table {
    fn new(dark: bool) -> Result<Self, String> {
        let state = crate::probe::start("gallery", dark)?;
        let config = HeadlessStepperConfig::default()
            .size(WIDE, 1100.)
            .scale(SCALE)
            .fps(FPS)
            .dark(dark);
        let stepper = HeadlessStepper::new(shell::app(state), config)
            .map_err(|e| format!("The gallery is drawn on a GPU: {e}"))?;
        Ok(Self { stepper })
    }

    fn steps(&mut self, n: usize) -> Result<(), String> {
        for _ in 0..n {
            self.stepper.step_frame()?;
        }
        Ok(())
    }

    /// The part of the window that an element takes, and a little around it.
    fn cut(&mut self, key: &str, around: f32) -> Result<(RgbaImage, i64, i64), String> {
        let frame = self.stepper.read_rgba_buffer()?;
        let [x, y, w, h] = self
            .stepper
            .runtime()
            .presented(key)
            .ok_or_else(|| format!("No {key} to draw"))?
            .0;
        let (width, height) = frame.size();
        let all =
            RgbaImage::from_raw(width, height, frame.bytes).ok_or("The frame came back short")?;
        let edge = |v: f32, most: u32| ((v * SCALE).round().max(0.) as u32).min(most);
        let (left, top) = (edge(x - around, width), edge(y - around, height));
        let (right, bottom) = (edge(x + w + around, width), edge(y + h + around, height));
        let part = imageops::crop_imm(&all, left, top, right - left, bottom - top).to_image();
        Ok((part, i64::from(left), i64::from(top)))
    }

    fn draw(&mut self, entry: &'static Entry) -> Result<RgbaImage, String> {
        self.stepper.runtime_mut().update(|s, _| {
            if let Some(g) = &mut s.gallery {
                g.show(entry);
            }
        });
        self.steps(60)?;
        let sheet = format!("sheet-{}", entry.name);
        let (mut whole, left, top) = self.cut(&sheet, 0.)?;
        if entry.moves {
            return self.film(entry);
        }
        for (place, hand, key) in specimens(self.stepper.state()) {
            if hand == super::Hand::Off {
                continue;
            }
            act(self.stepper.runtime_mut(), &place, &key, hand);
            // Long enough for a tip to come.
            self.steps(90)?;
            let (part, x, y) = self.cut(&place, 7.)?;
            imageops::replace(&mut whole, &part, x - left, y - top);
            let_go(self.stepper.runtime_mut(), hand);
            self.stepper.runtime_mut().update(|_, tx| tx.blur());
            self.steps(60)?;
        }
        Ok(whole)
    }

    fn turn(&mut self, open: bool) {
        self.stepper.runtime_mut().update(move |s, tx| {
            tx.animated();
            if let Some(g) = &mut s.gallery {
                g.open = open;
            }
        });
    }

    fn film(&mut self, entry: &Entry) -> Result<RgbaImage, String> {
        let place = format!("{}-0", entry.name);
        let mut rows = Vec::new();
        for (open, back) in [(true, false), (false, false), (true, true)] {
            self.turn(open);
            let (mut now, mut strip) = (0, Vec::new());
            for at in FILM {
                if back && now == HALFWAY + 1 {
                    self.turn(!open);
                }
                self.steps(at + 1 - now)?;
                now = at + 1;
                strip.push(self.cut(&place, 0.)?.0);
            }
            rows.push(join(&strip, false));
        }
        Ok(join(&rows, true))
    }
}

pub(crate) fn join(parts: &[RgbaImage], down: bool) -> RgbaImage {
    let (sum, most) = parts.iter().fold((0, 0), |(sum, most), p| {
        let (long, wide) = if down {
            (p.height(), p.width())
        } else {
            (p.width(), p.height())
        };
        (sum + long, most.max(wide))
    });
    let mut out = if down {
        RgbaImage::new(most, sum)
    } else {
        RgbaImage::new(sum, most)
    };
    let mut at = 0;
    for part in parts {
        let (x, y) = if down { (0, at) } else { (at, 0) };
        imageops::replace(&mut out, part, x, y);
        at += i64::from(if down { part.height() } else { part.width() });
    }
    out
}

/// `NAME-dark.png` and `NAME-light.png` for each entry, or for those named.
pub(crate) fn pictures(folder: &Path, names: &[String]) -> Result<(), String> {
    let _scope = HeadlessScopeGuard::enter();
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    for name in names {
        if !entries().any(|e| e.name == name) {
            return Err(format!("No {name} in the gallery"));
        }
    }
    for (dark, theme) in [(true, "dark"), (false, "light")] {
        let mut table = Table::new(dark)?;
        for entry in entries() {
            if !names.is_empty() && !names.iter().any(|n| n == entry.name) {
                continue;
            }
            let picture = table.draw(entry)?;
            let path = folder.join(format!("{}-{theme}.png", entry.name));
            picture.save(path).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

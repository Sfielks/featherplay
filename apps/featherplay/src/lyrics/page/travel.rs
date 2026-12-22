//! How the page travels: from its present place, speed and acceleration to rest
//! at a given moment, on the smoothest curve between the two.

/// How much later than the page the farthest line follows, in ms.
const RIPPLE: f64 = 90.;

#[derive(Clone, Copy, Debug)]
pub(super) struct Travel {
    start: f64,
    time: f64,
    pub to: f64,
    curve: [f64; 6],
}

impl Travel {
    /// `now` is the place with its speed per ms and its acceleration.
    pub fn new(start: f64, mut time: f64, now: [f64; 3], to: f64) -> Self {
        let [x, v, a] = now;
        let h = to - x;
        // Already so fast that it would overshoot: arrive sooner.
        if v * h > 0. && (v * time).abs() > 2.4 * h.abs() {
            time = (2.4 * (h / v).abs()).max(90.);
        }
        let (b, c) = (v * time, a * time * time / 2.);
        let curve = [
            x,
            b,
            c,
            10. * h - 6. * b - 3. * c,
            -15. * h + 8. * b + 3. * c,
            6. * h - 3. * b - c,
        ];
        Self {
            start,
            time,
            to,
            curve,
        }
    }

    pub fn end(&self) -> f64 {
        self.start + self.time
    }

    pub fn at(&self, now: f64) -> [f64; 3] {
        let u = (now - self.start) / self.time;
        if u >= 1. {
            return [self.to, 0., 0.];
        }
        if u <= 0. {
            return [self.curve[0], 0., 0.];
        }
        let [x, b, c, d, e, f] = self.curve;
        [
            ((((f * u + e) * u + d) * u + c) * u + b) * u + x,
            ((((5. * f * u + 4. * e) * u + 3. * d) * u + 2. * c) * u + b) / self.time,
            (((20. * f * u + 12. * e) * u + 6. * d) * u + 2. * c) / self.time / self.time,
        ]
    }
}

/// The last few travels: lines that follow late still move on the one before.
#[derive(Clone, Debug, Default)]
pub(super) struct Trips {
    list: Vec<Travel>,
}

impl Trips {
    pub fn clear(&mut self) {
        self.list.clear();
    }

    pub fn target(&self) -> Option<f64> {
        self.list.last().map(|t| t.to)
    }

    pub fn moving(&self, now: f64) -> bool {
        self.list.last().is_some_and(|t| now < t.end() + RIPPLE)
    }

    /// Set off from where the page is, or turn towards a new end on the way.
    pub fn go(&mut self, now: f64, time: f64, rest: f64, to: f64) {
        let from = self.list.last().map_or([rest, 0., 0.], |t| t.at(now));
        if self.list.len() == 3 {
            self.list.remove(0);
        }
        self.list.push(Travel::new(now, time, from, to));
    }

    pub fn place(&self, now: f64) -> Option<f64> {
        let on = self.list.iter().rev().find(|t| t.start <= now);
        on.or(self.list.first()).map(|t| t.at(now)[0])
    }

    /// How far behind the page a line is that stands `away` of the way to the
    /// farthest one from the reading place, negative above it.
    pub fn behind(&self, now: f64, away: f64) -> f64 {
        let Some((page, late)) = self
            .place(now)
            .zip(self.place(now - RIPPLE * away.abs().min(1.)))
        else {
            return 0.;
        };
        // A line only ever trails into the open space, never into its neighbour.
        if away > 0. {
            (page - late).max(0.)
        } else {
            (page - late).min(0.)
        }
    }
}

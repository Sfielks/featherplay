//! How the page travels: from its present place, speed and acceleration to rest
//! at a given moment, on the smoothest curve between the two.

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

/// The page on its way.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Trips(Option<Travel>);

impl Trips {
    pub fn clear(&mut self) {
        self.0 = None;
    }

    /// Everything it travels over lies this much further down.
    pub fn shift(&mut self, by: f64) {
        if let Some(travel) = &mut self.0 {
            travel.to += by;
            travel.curve[0] += by;
        }
    }

    pub fn target(&self) -> Option<f64> {
        self.0.map(|t| t.to)
    }

    pub fn moving(&self, now: f64) -> bool {
        self.0.is_some_and(|t| now < t.end())
    }

    /// Set off from where the page is, or turn towards a new end on the way.
    pub fn go(&mut self, now: f64, time: f64, rest: f64, to: f64) {
        let from = self.0.map_or([rest, 0., 0.], |t| t.at(now));
        self.0 = Some(Travel::new(now, time, from, to));
    }

    pub fn place(&self, now: f64) -> Option<f64> {
        self.0.map(|t| t.at(now)[0])
    }
}

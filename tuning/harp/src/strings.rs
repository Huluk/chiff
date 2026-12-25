//! The strings and the body of the folk harp, all fitted at once: what each
//! partial's level says of where a string is plucked, how the fingertip
//! softens it, what it loses and what the body radiates.

use chiff_tune::least_squares::{cost, fit};
use chiff_tune::measure::median;
use chiff_tune::measure::plucked::{Fall, Plucked};
use chiff_tune::{Error, Result};
use std::collections::BTreeMap;
use std::f64::consts::PI;

/// The keys the curves are fitted at.
const KEYS: [f64; 8] = [36.0, 44.0, 52.0, 60.0, 68.0, 76.0, 84.0, 92.0];
const N: usize = KEYS.len();

/// The times compared, as indices into `plucked::TIMES`: 0.06, 0.17, 0.5 and
/// 1.2 s after the pluck.
const AT: [(usize, f64); 4] = [(1, 0.06), (3, 0.17), (5, 0.5), (7, 1.2)];

/// A partial this many dB over what lies between the partials is heard.
const CLEAR: f64 = 6.0;

/// The deviation in dB that counts 1.
const OFF: f64 = 6.0;

/// A value that differs from string to string.
struct Bend {
    name: &'static str,
    /// Where it starts at each of [`KEYS`].
    from: [f64; N],
    bounds: (f64, f64),
    /// How much a bend from key to key costs.
    stiff: f64,
}

const CURVES: [Bend; 4] = [
    Bend {
        name: "strike",
        from: [0.33; N],
        bounds: (0.12, 0.5),
        stiff: 60.0,
    },
    Bend {
        name: "corner",
        from: [12.0, 10.0, 8.0, 6.0, 5.0, 4.0, 3.0, 2.5],
        bounds: (1.0, 40.0),
        stiff: 20.0,
    },
    Bend {
        name: "upper_loss",
        from: [0.5, 0.6, 0.8, 1.2, 2.0, 3.5, 6.0, 9.0],
        bounds: (0.05, 60.0),
        stiff: 12.0,
    },
    Bend {
        name: "treble_loss",
        from: [2.0, 2.0, 3.0, 3.0, 4.0, 4.0, 4.0, 4.0],
        bounds: (0.02, 15.0),
        stiff: 12.0,
    },
];

/// Which of them the loss of the upper partials is.
const UPPER: usize = 2;

/// Where fits start: the strike point, and a factor on the loss of the upper
/// partials.
const STARTS: [(f64, f64); 4] = [(0.33, 1.0), (0.38, 1.0), (0.42, 1.0), (0.42, 2.0)];

/// The values all strings share: their names, starts and bounds. The hill is
/// in dB here.
const SHARED: [(&str, f64, (f64, f64)); 9] = [
    ("spread_width", 0.15, (0.03, 0.4)),
    ("softening", 8.0, (3.0, 30.0)),
    ("treble_from", 400.0, (50.0, 1500.0)),
    ("loss_ramp", 1.0, (0.3, 6.0)),
    ("body.lowest", 150.0, (60.0, 260.0)),
    ("body.highest", 3000.0, (1200.0, 12_000.0)),
    ("body.hill_hz", 260.0, (150.0, 450.0)),
    ("body.hill_db", 6.0, (0.01, 14.0)),
    ("body.hill_quality", 1.0, (0.5, 3.0)),
];

/// One partial at one time.
struct Heard {
    note: usize,
    key: f64,
    n: f64,
    hz: f64,
    f0: f64,
    seconds: f64,
    level: f64,
    clear: bool,
}

/// The model.
struct Model<'a> {
    /// Its parameters, as logarithms: the curves, then what is shared.
    x: &'a [f64],
    /// What the fundamentals lose per second, at each of [`KEYS`], as
    /// logarithms.
    own: &'a [f64],
}

impl Model<'_> {
    fn curve(&self, i: usize, key: f64) -> f64 {
        interpolated(&self.x[i * N..(i + 1) * N], key).exp()
    }

    fn shared(&self, i: usize) -> f64 {
        self.x[CURVES.len() * N + i].exp()
    }

    /// The level of `h` in dB, but for the loudness of its note; as chiff's
    /// `synth/plucked.rs` and `synth/modal_string.rs` make it.
    fn level(&self, h: &Heard) -> f64 {
        let strike = self.curve(0, h.key);
        let width = self.shared(0);
        let (a, b) = ((1.0 - width) * strike, (1.0 + width) * strike);
        let w = 2.0 * PI * h.n;
        let spread = 0.5 - ((w * b).sin() - (w * a).sin()) / (2.0 * w * (b - a));
        let corner = h.f0 * self.curve(1, h.key);
        let soft = 1.0 / (1.0 + (h.hz / corner).powf(self.shared(1) / 3.0)).sqrt();
        let own = interpolated(self.own, h.key).exp();
        let upper = (self.curve(UPPER, h.key) - own).max(0.0);
        let treble = self.curve(3, h.key) * (h.hz - self.shared(2)).max(0.0) / 1000.0;
        let ramp = 1.0 - (-(h.hz / h.f0 - 1.0) / self.shared(3)).exp();
        let loss = own + (upper + treble) * ramp;
        let string = spread.max(1e-6).sqrt() / h.n * soft;
        20.0 * (string * self.body(h.hz)).log10() - 8.686 * loss * h.seconds
    }

    /// The body: a second-order fall below, one above, and a hill.
    fn body(&self, hz: f64) -> f64 {
        let low = (hz / self.shared(4)).powi(2);
        let high = (hz / self.shared(5)).powi(4);
        let x = hz / self.shared(6);
        let a = 10f64.powf(self.shared(7) / 40.0);
        let q = self.shared(8);
        let near = (1.0 - x * x).powi(2);
        let hill = (near + (a * x / q).powi(2)) / (near + (x / (a * q)).powi(2));
        low / (1.0 + low * low).sqrt() / (1.0 + high).sqrt() * hill.sqrt()
    }
}

/// `values` at [`KEYS`], at `key`.
fn interpolated(values: &[f64], key: f64) -> f64 {
    let i = KEYS.partition_point(|&k| k <= key).clamp(1, N - 1);
    let t = (key - KEYS[i - 1]) / (KEYS[i] - KEYS[i - 1]);
    values[i - 1] + (values[i] - values[i - 1]) * t.clamp(0.0, 1.0)
}

/// Every constant of the strings and the body from `notes`, named as chiff
/// names them, before any is adjusted by hand. A curve is given at chiff's
/// notes, `shipped`'s.
pub fn fitted(notes: &[&Plucked], shipped: &[(String, f64)]) -> Vec<(String, f64)> {
    let own: Vec<f64> = KEYS.iter().map(|&key| -decay(notes, key).ln()).collect();
    let x = parameters(notes, &own);
    let model = Model { x: &x, own: &own };
    let mut fields = Vec::new();
    for (field, _) in shipped {
        let (name, at) = field.rsplit_once('.').unwrap_or((field, ""));
        let key: f64 = at.parse().unwrap_or(f64::NAN);
        let value = if name == "decay" {
            decay(notes, key)
        } else if name == "stiffness" {
            stiffness(notes, key)
        } else if name == CURVES[UPPER].name {
            // Below the fundamental's loss it does nothing.
            model.curve(UPPER, key).max(interpolated(&own, key).exp())
        } else if let Some(i) = CURVES.iter().position(|c| c.name == name) {
            model.curve(i, key)
        } else if field == "body.hill_gain" {
            10f64.powf(model.shared(7) / 20.0)
        } else if let Some(i) = SHARED.iter().position(|s| s.0 == field) {
            model.shared(i)
        } else {
            continue;
        };
        fields.push((field.clone(), value));
    }
    fields
}

/// How long the fundamental rings at `key`, in s to 1/e: the median over the
/// strings near of its loss over the first 15 dB, as it falls fast at first.
fn decay(notes: &[&Plucked], key: f64) -> f64 {
    let near = near(notes, key, 4.0);
    let first = near.filter_map(|n| n.partials.first()?.fall.as_ref().map(Fall::loss));
    1.0 / median(&first.collect::<Vec<_>>()).unwrap_or(f64::NAN)
}

/// The inharmonicity at `key`, the median of the strings near.
fn stiffness(notes: &[&Plucked], key: f64) -> f64 {
    let near: Vec<f64> = near(notes, key, 5.0).map(|n| n.stiffness).collect();
    median(&near).unwrap_or(f64::NAN)
}

/// How far from the partials heard of `notes` the model with `constants`,
/// named as chiff names them, lies: the median in dB.
pub fn error(notes: &[&Plucked], constants: &BTreeMap<String, f64>) -> Result<f64> {
    let curve = |name: &str| {
        let start = format!("{name}.");
        let points: Vec<(f64, f64)> = constants
            .iter()
            .filter_map(|(field, v)| Some((field.strip_prefix(&start)?.parse().ok()?, v.ln())))
            .collect();
        KEYS.map(|key| {
            let after = points.iter().filter(|p| p.0 >= key);
            let after = after.min_by(|a, b| a.0.total_cmp(&b.0));
            let before = points.iter().filter(|p| p.0 <= key);
            let before = before.max_by(|a, b| a.0.total_cmp(&b.0));
            match (before, after) {
                (Some(a), Some(b)) if b.0 > a.0 => a.1 + (b.1 - a.1) * (key - a.0) / (b.0 - a.0),
                (Some(p), _) | (_, Some(p)) => p.1,
                (None, None) => f64::NAN,
            }
        })
    };
    let mut x: Vec<f64> = CURVES.iter().flat_map(|c| curve(c.name)).collect();
    for (name, _, _) in SHARED {
        let value = match name {
            "body.hill_db" => constants.get("body.hill_gain").map(|v| 20.0 * v.log10()),
            _ => constants.get(name).copied(),
        };
        x.push(value.unwrap_or(f64::NAN).ln());
    }
    let own = curve("decay").map(|v| -v);
    if x.iter().chain(&own).any(|v| v.is_nan()) {
        return Err(Error::new("a constant of the strings is missing"));
    }
    let heard = heard(notes);
    let left = left(&heard, notes.len(), &Model { x: &x, own: &own });
    let clear = heard.iter().zip(&left).filter(|(h, _)| h.clear);
    let off: Vec<f64> = clear.map(|(_, left)| left.abs()).collect();
    median(&off).ok_or_else(|| Error::new("no partials"))
}

fn near<'a>(notes: &'a [&Plucked], key: f64, by: f64) -> impl Iterator<Item = &'a Plucked> {
    let near = move |n: &&&Plucked| (f64::from(n.key) - key).abs() <= by;
    notes.iter().filter(near).copied()
}

/// The partials of `notes` at each of [`AT`].
fn heard(notes: &[&Plucked]) -> Vec<Heard> {
    let mut heard = Vec::new();
    for (note, played) in notes.iter().enumerate() {
        for (i, partial) in played.partials.iter().enumerate() {
            for (at, seconds) in AT {
                let (Some(level), Some(between)) = (partial.levels[at], partial.between[at]) else {
                    continue;
                };
                heard.push(Heard {
                    note,
                    key: f64::from(played.key),
                    n: (i + 1) as f64,
                    hz: partial.hz,
                    f0: played.hz,
                    seconds,
                    level,
                    clear: level - between > CLEAR,
                });
            }
        }
    }
    heard
}

/// What `model` leaves of `heard` in dB, each of `notes` levelled first.
fn left(heard: &[Heard], notes: usize, model: &Model<'_>) -> Vec<f64> {
    let mut left: Vec<f64> = heard.iter().map(|h| h.level - model.level(h)).collect();
    // How loud a note is recorded says nothing.
    let mut whole = vec![Vec::new(); notes];
    for (h, left) in heard.iter().zip(&left) {
        if h.clear && h.n <= 8.0 {
            whole[h.note].push(*left);
        }
    }
    let whole: Vec<f64> = whole.iter().map(|w| middle(w)).collect();
    for (h, left) in heard.iter().zip(&mut left) {
        *left -= whole[h.note];
        // Of one not heard it is known only that it is no louder.
        if !h.clear {
            *left = left.min(0.0);
        }
    }
    left
}

fn parameters(notes: &[&Plucked], own: &[f64]) -> Vec<f64> {
    let heard = heard(notes);
    let mut start = Vec::new();
    let mut bounds = Vec::new();
    for curve in &CURVES {
        let (low, high) = curve.bounds;
        start.extend(curve.from.map(f64::ln));
        bounds.extend([(low.ln(), high.ln()); N]);
    }
    for (_, from, (low, high)) in &SHARED {
        start.push(from.ln());
        bounds.push((low.ln(), high.ln()));
    }
    let residuals = |x: &[f64]| {
        let mut left = left(&heard, notes.len(), &Model { x, own });
        for (h, left) in heard.iter().zip(&mut left) {
            *left /= OFF * (h.n / 4.0).max(1.0).sqrt();
        }
        for (i, Bend { stiff, .. }) in CURVES.iter().enumerate() {
            let curve = &x[i * N..(i + 1) * N];
            left.extend(curve.windows(3).map(|w| stiff * (w[2] - 2.0 * w[1] + w[0])));
        }
        left
    };
    // Several minima lie close together: the lowest found from a few starts.
    let starts: Vec<Vec<f64>> = STARTS
        .iter()
        .map(|&(strike, upper)| {
            let mut start = start.clone();
            start[..N].fill(strike.ln());
            start[UPPER * N..(UPPER + 1) * N]
                .iter_mut()
                .for_each(|x| *x += upper.ln());
            start
        })
        .collect();
    let found: Vec<Vec<f64>> = std::thread::scope(|s| {
        let fits: Vec<_> = starts
            .iter()
            .map(|start| s.spawn(|| fit(start, &bounds, residuals)))
            .collect();
        let joined = fits.into_iter().map(|f| f.join());
        joined
            .map(|x| x.unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect()
    });
    let lowest = found
        .into_iter()
        .min_by(|a, b| cost(&residuals(a)).total_cmp(&cost(&residuals(b))));
    lowest.unwrap_or(start)
}

/// The median, of an even count the mean of the two in the middle, so that it
/// moves smoothly.
fn middle(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    match sorted.len() {
        0 => 0.0,
        n if n % 2 == 1 => sorted[n / 2],
        n => (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0,
    }
}

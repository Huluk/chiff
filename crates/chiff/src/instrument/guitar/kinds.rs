//! The three guitars: their strings, bodies and how they are played.

use crate::instrument::{GuitarAttack, GuitarKind};
use crate::math;

/// Values by Hz, read between them over the logarithm of the Hz and held
/// beyond their ends.
pub(super) type Response = [(f64, f64)];

/// A kind of guitar.
pub(super) struct Kind {
    /// From the lowest to the highest.
    pub(super) strings: [GuitarString; 6],
    /// How far from the bridge the hand plucks, in m.
    pub(super) reach: f64,
    /// Over which share of [`Kind::reach`] either way a partial's level is
    /// averaged, so that none falls into the gap of a single point.
    pub(super) width: f64,
    /// The body's lowest modes.
    pub(super) modes: &'static [Mode],
    /// What the body radiates beside its modes, in dB over Hz.
    pub(super) radiation: &'static Response,
    pub(super) finger: Touch,
    pub(super) pick: Touch,
    /// What strums it unless another attack is chosen.
    pub(super) strum: GuitarAttack,
}

/// A string.
pub(super) struct GuitarString {
    /// The key it sounds at open.
    pub(super) open: f64,
    /// Its inharmonicity, open.
    pub(super) stiffness: f64,
    /// Loss per s of its partials over Hz, around the ninth fret.
    pub(super) losses: &'static Response,
    /// How its partials' starting levels differ from the other strings', in
    /// dB over Hz.
    pub(super) tone: &'static Response,
    /// Its level in a strum in dB.
    pub(super) level: f64,
}

/// A mode of the body: a resonance at `hz` of quality `q`, `gain` times the
/// radiation around it at its peak, negative in opposite phase.
pub(super) struct Mode {
    pub(super) hz: f64,
    pub(super) q: f64,
    pub(super) gain: f64,
}

/// What a finger or a pick does to a string.
#[derive(Clone, Copy)]
pub(super) struct Touch {
    /// How it shapes the partials' starting levels, in dB over Hz, against
    /// what the strings and the body were fitted with.
    pub(super) tone: &'static Response,
    /// How far its rustle or tick lies below the string's force, in dB.
    pub(super) noise: f64,
}

impl GuitarString {
    /// Loss per s of a partial at `hz`, `fret` frets up the neck. The
    /// recorded strings lose their partials faster the further up they are
    /// stopped: by a quarter at the open string less, by a half at the
    /// twentieth fret more.
    pub(super) fn loss(&self, hz: f64, fret: f64) -> f64 {
        let (a, b, t) = around(self.losses, hz);
        let up = 0.032 * (fret.clamp(0.0, 24.0) - 9.0);
        a * math::pow(b / a, t) * math::exp(up)
    }
}

/// `response`, in dB, at `hz`.
pub(super) fn db_at(response: &Response, hz: f64) -> f64 {
    let (a, b, t) = around(response, hz);
    a + (b - a) * t
}

/// The values of `response` around `hz` and how far it lies from the first
/// to the second, from 0 to 1.
fn around(response: &Response, hz: f64) -> (f64, f64, f64) {
    let last = response.len() - 1;
    let next = response.partition_point(|&(at, _)| at < hz).clamp(1, last);
    let ((from, a), (to, b)) = (response[next - 1], response[next]);
    let t = math::ln(hz / from) / math::ln(to / from);
    (a, b, t.clamp(0.0, 1.0))
}

pub(super) fn kind(of: GuitarKind) -> &'static Kind {
    match of {
        GuitarKind::ArchTop => &ARCH_TOP,
        GuitarKind::FlatTop => &FLAT_TOP,
        GuitarKind::Classical => &CLASSICAL,
    }
}

/// A western flat-top with steel strings.
static FLAT_TOP: Kind = Kind {
    strings: [
        GuitarString {
            open: 40.0,
            stiffness: 112e-6,
            losses: &[
                (85.0, 0.984),
                (130.0, 1.02),
                (190.0, 2.66),
                (280.0, 0.992),
                (500.0, 1.4),
                (1000.0, 2.85),
                (2000.0, 5.72),
                (3000.0, 10.1),
                (4500.0, 21.7),
                (7000.0, 28.6),
                (10000.0, 33.1),
            ],
            tone: &[
                (600.0, 1.9),
                (1200.0, 1.1),
                (2400.0, 0.8),
                (4800.0, -3.7),
                (9000.0, -14.0),
            ],
            level: 0.0,
        },
        GuitarString {
            open: 45.0,
            stiffness: 56e-6,
            losses: &[
                (85.0, 0.797),
                (130.0, 0.851),
                (190.0, 2.31),
                (280.0, 0.897),
                (500.0, 1.24),
                (1000.0, 2.27),
                (2000.0, 4.2),
                (3000.0, 7.83),
                (4500.0, 18.8),
                (7000.0, 25.9),
                (10000.0, 33.1),
            ],
            tone: &[
                (600.0, 1.1),
                (1200.0, 0.0),
                (2400.0, 0.9),
                (4800.0, -1.7),
                (9000.0, -11.2),
            ],
            level: 0.0,
        },
        GuitarString {
            open: 50.0,
            stiffness: 42e-6,
            losses: &[
                (85.0, 0.871),
                (130.0, 0.871),
                (190.0, 2.09),
                (280.0, 0.729),
                (500.0, 0.984),
                (1000.0, 1.74),
                (2000.0, 2.93),
                (3000.0, 5.62),
                (4500.0, 15.4),
                (7000.0, 26.5),
                (10000.0, 34.2),
            ],
            tone: &[
                (600.0, 0.5),
                (1200.0, -0.6),
                (2400.0, 0.8),
                (4800.0, 0.7),
                (9000.0, -6.6),
            ],
            level: 0.0,
        },
        GuitarString {
            open: 55.0,
            stiffness: 32e-6,
            losses: &[
                (85.0, 0.958),
                (130.0, 1.0),
                (190.0, 2.41),
                (280.0, 0.821),
                (500.0, 1.03),
                (1000.0, 1.54),
                (2000.0, 2.19),
                (3000.0, 3.29),
                (4500.0, 4.9),
                (7000.0, 7.8),
                (10000.0, 13.3),
            ],
            tone: &[
                (600.0, -1.8),
                (1200.0, -0.5),
                (2400.0, -0.3),
                (4800.0, 2.3),
                (9000.0, 2.0),
            ],
            level: 3.0,
        },
        GuitarString {
            open: 59.0,
            stiffness: 51e-6,
            losses: &[
                (85.0, 0.914),
                (130.0, 0.958),
                (190.0, 2.39),
                (280.0, 0.879),
                (500.0, 1.17),
                (1000.0, 1.83),
                (2000.0, 2.32),
                (3000.0, 3.0),
                (4500.0, 4.45),
                (7000.0, 7.29),
                (10000.0, 12.5),
            ],
            tone: &[
                (600.0, -0.5),
                (1200.0, 1.8),
                (2400.0, -0.5),
                (4800.0, 3.3),
                (9000.0, 2.0),
            ],
            level: 4.0,
        },
        GuitarString {
            open: 64.0,
            stiffness: 18e-6,
            losses: &[
                (85.0, 0.879),
                (130.0, 1.0),
                (190.0, 2.73),
                (280.0, 1.13),
                (500.0, 1.55),
                (1000.0, 2.23),
                (2000.0, 2.51),
                (3000.0, 2.93),
                (4500.0, 3.78),
                (7000.0, 5.24),
                (10000.0, 8.26),
            ],
            tone: &[
                (600.0, -1.2),
                (1200.0, -1.8),
                (2400.0, -1.6),
                (4800.0, -1.0),
                (9000.0, 2.0),
            ],
            level: 5.0,
        },
    ],
    reach: 0.11,
    width: 0.2,
    modes: &[
        Mode {
            hz: 104.0,
            q: 8.0,
            gain: 6.0,
        },
        Mode {
            hz: 192.0,
            q: 7.0,
            gain: -9.0,
        },
        Mode {
            hz: 385.0,
            q: 20.0,
            gain: 0.6,
        },
    ],
    radiation: &[
        (70.0, -24.0),
        (100.0, -24.0),
        (150.0, -24.0),
        (220.0, -24.0),
        (320.0, -24.0),
        (480.0, -24.0),
        (750.0, -23.4),
        (1200.0, -23.9),
        (2000.0, -27.0),
        (3200.0, -26.0),
        (5000.0, -31.1),
        (7500.0, -43.2),
        (10000.0, -54.0),
    ],
    finger: Touch {
        tone: &[
            (300.0, 0.0),
            (600.0, -5.0),
            (1000.0, -8.5),
            (1600.0, -9.0),
            (2500.0, -9.0),
            (4000.0, -7.0),
            (6500.0, -6.0),
        ],
        noise: 42.0,
    },
    pick: Touch {
        tone: &[(300.0, 0.0), (1000.0, 0.0)],
        noise: 9.0,
    },
    strum: GuitarAttack::Pick,
};

/// A classical guitar with nylon strings.
static CLASSICAL: Kind = Kind {
    strings: [
        GuitarString {
            open: 40.0,
            stiffness: 17e-6,
            losses: &[
                (85.0, 1.0),
                (130.0, 1.1),
                (190.0, 2.69),
                (280.0, 1.29),
                (500.0, 1.62),
                (1000.0, 3.08),
                (2000.0, 6.63),
                (3000.0, 12.0),
                (4500.0, 21.0),
                (7000.0, 28.7),
                (10000.0, 33.0),
            ],
            tone: &[
                (600.0, 2.4),
                (1200.0, 2.2),
                (2400.0, 0.5),
                (4800.0, 0.3),
                (9000.0, -14.0),
            ],
            level: 0.0,
        },
        GuitarString {
            open: 45.0,
            stiffness: 13e-6,
            losses: &[
                (85.0, 0.928),
                (130.0, 1.23),
                (190.0, 3.38),
                (280.0, 1.7),
                (500.0, 1.94),
                (1000.0, 2.87),
                (2000.0, 5.11),
                (3000.0, 8.81),
                (4500.0, 15.8),
                (7000.0, 24.0),
                (10000.0, 27.8),
            ],
            tone: &[
                (600.0, 1.3),
                (1200.0, 2.1),
                (2400.0, 1.4),
                (4800.0, 0.4),
                (9000.0, 1.1),
            ],
            level: 0.0,
        },
        GuitarString {
            open: 50.0,
            stiffness: 12e-6,
            losses: &[
                (85.0, 0.868),
                (130.0, 1.03),
                (190.0, 2.6),
                (280.0, 1.32),
                (500.0, 1.59),
                (1000.0, 2.33),
                (2000.0, 4.42),
                (3000.0, 8.08),
                (4500.0, 14.3),
                (7000.0, 22.9),
                (10000.0, 30.4),
            ],
            tone: &[
                (600.0, -2.0),
                (1200.0, -0.3),
                (2400.0, -0.8),
                (4800.0, 1.3),
                (9000.0, 4.1),
            ],
            level: 0.0,
        },
        GuitarString {
            open: 55.0,
            stiffness: 140e-6,
            losses: &[
                (85.0, 0.928),
                (130.0, 1.19),
                (190.0, 3.21),
                (280.0, 1.74),
                (500.0, 2.32),
                (1000.0, 3.87),
                (2000.0, 7.51),
                (3000.0, 13.7),
                (4500.0, 23.2),
                (7000.0, 29.7),
                (10000.0, 34.2),
            ],
            tone: &[
                (600.0, 0.0),
                (1200.0, -0.3),
                (2400.0, 2.1),
                (4800.0, -4.4),
                (9000.0, -9.8),
            ],
            level: 0.0,
        },
        GuitarString {
            open: 59.0,
            stiffness: 63e-6,
            losses: &[
                (85.0, 0.91),
                (130.0, 1.19),
                (190.0, 3.3),
                (280.0, 1.86),
                (500.0, 2.38),
                (1000.0, 3.58),
                (2000.0, 5.89),
                (3000.0, 9.82),
                (4500.0, 17.7),
                (7000.0, 27.4),
                (10000.0, 34.1),
            ],
            tone: &[
                (600.0, -0.2),
                (1200.0, 0.2),
                (2400.0, -0.5),
                (4800.0, 1.9),
                (9000.0, 1.8),
            ],
            level: 0.0,
        },
        GuitarString {
            open: 64.0,
            stiffness: 44e-6,
            losses: &[
                (85.0, 0.897),
                (130.0, 1.2),
                (190.0, 3.42),
                (280.0, 1.99),
                (500.0, 2.59),
                (1000.0, 3.71),
                (2000.0, 5.27),
                (3000.0, 7.43),
                (4500.0, 11.8),
                (7000.0, 18.6),
                (10000.0, 26.8),
            ],
            tone: &[
                (600.0, -1.5),
                (1200.0, -3.9),
                (2400.0, -2.8),
                (4800.0, 0.4),
                (9000.0, 6.0),
            ],
            level: 0.0,
        },
    ],
    reach: 0.13,
    width: 0.5,
    modes: &[
        Mode {
            hz: 100.0,
            q: 26.0,
            gain: 9.8,
        },
        Mode {
            hz: 200.0,
            q: 16.0,
            gain: -17.0,
        },
        Mode {
            hz: 414.0,
            q: 30.0,
            gain: 2.3,
        },
    ],
    radiation: &[
        (70.0, -23.6),
        (100.0, -24.2),
        (150.0, -24.5),
        (220.0, -25.3),
        (320.0, -25.4),
        (480.0, -27.2),
        (750.0, -34.3),
        (1200.0, -36.6),
        (2000.0, -36.3),
        (3200.0, -37.0),
        (5000.0, -42.8),
        (7500.0, -54.7),
        (10000.0, -69.1),
    ],
    finger: Touch {
        tone: &[(300.0, 0.0), (1000.0, 0.0)],
        noise: 42.0,
    },
    pick: Touch {
        tone: &[
            (300.0, 0.0),
            (600.0, 5.0),
            (1000.0, 8.5),
            (1600.0, 10.0),
            (2500.0, 10.0),
            (4000.0, 9.0),
            (6500.0, 8.5),
        ],
        noise: 14.0,
    },
    strum: GuitarAttack::Finger,
};

/// An archtop with steel strings.
static ARCH_TOP: Kind = Kind {
    strings: [
        GuitarString {
            open: 40.0,
            stiffness: 200e-6,
            losses: &[
                (85.0, 0.384),
                (130.0, 0.794),
                (190.0, 1.73),
                (280.0, 2.63),
                (500.0, 4.2),
                (1000.0, 11.6),
                (2000.0, 12.6),
                (3000.0, 16.4),
                (4500.0, 18.8),
                (7000.0, 21.7),
                (10000.0, 24.9),
            ],
            tone: &[
                (600.0, 2.3),
                (1200.0, -0.5),
                (2400.0, -4.8),
                (4800.0, -4.2),
                (9000.0, -3.5),
            ],
            level: 0.0,
        },
        GuitarString {
            open: 45.0,
            stiffness: 160e-6,
            losses: &[
                (85.0, 0.453),
                (130.0, 0.845),
                (190.0, 1.55),
                (280.0, 1.79),
                (500.0, 2.36),
                (1000.0, 7.03),
                (2000.0, 10.6),
                (3000.0, 15.6),
                (4500.0, 18.8),
                (7000.0, 21.5),
                (10000.0, 24.8),
            ],
            tone: &[
                (600.0, 1.0),
                (1200.0, 1.4),
                (2400.0, -0.6),
                (4800.0, -3.3),
                (9000.0, -3.0),
            ],
            level: 0.0,
        },
        GuitarString {
            open: 50.0,
            stiffness: 60e-6,
            losses: &[
                (85.0, 0.515),
                (130.0, 0.902),
                (190.0, 1.49),
                (280.0, 1.4),
                (500.0, 1.49),
                (1000.0, 3.79),
                (2000.0, 6.39),
                (3000.0, 11.0),
                (4500.0, 14.3),
                (7000.0, 16.4),
                (10000.0, 18.8),
            ],
            tone: &[
                (600.0, 0.5),
                (1200.0, 1.9),
                (2400.0, 4.6),
                (4800.0, 2.4),
                (9000.0, 2.5),
            ],
            level: 0.0,
        },
        GuitarString {
            open: 55.0,
            stiffness: 62e-6,
            losses: &[
                (85.0, 0.492),
                (130.0, 0.828),
                (190.0, 1.35),
                (280.0, 1.33),
                (500.0, 1.37),
                (1000.0, 2.86),
                (2000.0, 3.96),
                (3000.0, 7.46),
                (4500.0, 9.58),
                (7000.0, 11.0),
                (10000.0, 12.7),
            ],
            tone: &[
                (600.0, -1.9),
                (1200.0, -2.5),
                (2400.0, 1.6),
                (4800.0, 3.2),
                (9000.0, 3.6),
            ],
            level: 1.0,
        },
        GuitarString {
            open: 59.0,
            stiffness: 50e-6,
            losses: &[
                (85.0, 0.475),
                (130.0, 0.793),
                (190.0, 1.29),
                (280.0, 1.32),
                (500.0, 1.39),
                (1000.0, 2.71),
                (2000.0, 3.0),
                (3000.0, 5.76),
                (4500.0, 6.86),
                (7000.0, 8.53),
                (10000.0, 10.6),
            ],
            tone: &[
                (600.0, -1.6),
                (1200.0, -0.8),
                (2400.0, 1.8),
                (4800.0, 7.8),
                (9000.0, 10.4),
            ],
            level: 1.0,
        },
        GuitarString {
            open: 64.0,
            stiffness: 22e-6,
            losses: &[
                (85.0, 0.49),
                (130.0, 0.828),
                (190.0, 1.35),
                (280.0, 1.33),
                (500.0, 1.36),
                (1000.0, 2.61),
                (2000.0, 2.52),
                (3000.0, 3.92),
                (4500.0, 4.56),
                (7000.0, 6.57),
                (10000.0, 9.67),
            ],
            tone: &[
                (600.0, -1.8),
                (1200.0, -0.3),
                (2400.0, 0.9),
                (4800.0, 9.4),
                (9000.0, 13.3),
            ],
            level: 1.0,
        },
    ],
    reach: 0.06,
    width: 0.35,
    modes: &[
        Mode {
            hz: 171.0,
            q: 6.0,
            gain: 3.5,
        },
        Mode {
            hz: 255.0,
            q: 6.0,
            gain: -6.0,
        },
        Mode {
            hz: 395.0,
            q: 12.0,
            gain: 0.3,
        },
        Mode {
            hz: 448.0,
            q: 12.0,
            gain: -0.3,
        },
    ],
    radiation: &[
        (70.0, -5.4),
        (100.0, -7.0),
        (150.0, -8.7),
        (220.0, -10.4),
        (320.0, -11.0),
        (480.0, -9.0),
        (750.0, -9.3),
        (1200.0, -12.4),
        (2000.0, -16.9),
        (3200.0, -22.7),
        (5000.0, -28.8),
        (7500.0, -34.7),
        (10000.0, -40.6),
    ],
    finger: Touch {
        tone: &[
            (300.0, 0.0),
            (600.0, -5.0),
            (1000.0, -8.5),
            (1600.0, -9.0),
            (2500.0, -9.0),
            (4000.0, -7.0),
            (6500.0, -6.0),
        ],
        noise: 42.0,
    },
    pick: Touch {
        tone: &[(300.0, 0.0), (1000.0, 0.0)],
        noise: 9.0,
    },
    strum: GuitarAttack::Pick,
};

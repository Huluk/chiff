//! Which signs stand where in the scores, and a logistic regression of it.

use std::f64::consts::E;

use chiff::arrange::tuning::{Odds, WAYS, way};
use chiff_tune::score::{Note, Piece, Sign};
use chiff_tune::{Error, Result};

/// A tune's ornaments: no turn, of which the scores have one on a note that stands out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Trill,
    SmallNote,
    Mordent,
}

pub const KINDS: [Kind; 3] = [Kind::Trill, Kind::SmallNote, Kind::Mordent];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Composer {
    Couperin,
    Rameau,
    Bach,
}

pub fn composer(piece: &Piece) -> Result<Composer> {
    let names = [
        ("F. Couperin", Composer::Couperin),
        ("J.-Ph. Rameau", Composer::Rameau),
        ("J. S. Bach", Composer::Bach),
    ];
    let mut names = names.into_iter();
    let found = names.find(|(name, _)| piece.title.starts_with(name));
    found
        .map(|(_, composer)| composer)
        .ok_or_else(|| Error::new(format!("whose is {}?", piece.title)))
}

/// The shortest note that stands out, and a beat from which a piece is slow, as in
/// `crates/chiff/src/arrange/galant.rs`, in µs.
const QUICK: i64 = 300_000;
const PULSE: i64 = 750_000;

/// How long an ornament is remembered, as there.
const REMEMBERED: f64 = 8_000_000.0;

/// A note on a beat that is not quick.
#[derive(Debug, Clone)]
pub struct Place {
    pub from: usize,
    pub to: usize,
    pub after_short: bool,
    pub slow: bool,
    /// How much it leads into the last note of a phrase, as chiff hears it.
    pub closes: f64,
    /// Whether the note before has a sign.
    pub in_a_row: bool,
    /// How well each kind is remembered.
    pub again: [f64; 3],
    pub composer: Composer,
    pub written: Option<Kind>,
}

/// What `note` has, and whether it is a turn.
fn sign(note: &Note) -> (Option<Kind>, bool) {
    let kind = match (note.sign, note.small) {
        (Some(Sign::Trill), _) => Kind::Trill,
        (Some(Sign::Turn), _) => return (None, true),
        (Some(Sign::Lean), _) | (Some(Sign::Mordent), Some(_)) => Kind::SmallNote,
        (Some(Sign::Mordent), None) => Kind::Mordent,
        (None, _) => return (None, false),
    };
    (Some(kind), false)
}

/// `length` of `piece` in µs.
pub fn lasts(piece: &Piece, length: i64) -> i64 {
    length * 60_000_000 / (piece.beat * i64::from(piece.tempo))
}

/// Whether a note on a beat is not quick.
pub fn stands_out(piece: &Piece, note: &Note) -> bool {
    lasts(piece, note.length) >= QUICK
}

/// The notes of `piece` that stand out, and how many turns are on them. `closing` is how
/// much each note leads into the last of a phrase.
pub fn places(piece: &Piece, closing: &[f64]) -> Result<(Vec<Place>, u32)> {
    let composer = composer(piece)?;
    let sung: Vec<(&Note, i16)> = piece
        .notes
        .iter()
        .filter_map(|note| Some((note, i16::from(note.key?))))
        .collect();
    let mut turns = 0;
    let mut places = Vec::new();
    // The kinds remembered, as of the last sign.
    let (mut again, mut since) = ([0.0; 3], 0);
    for (i, &(note, key)) in sung.iter().enumerate() {
        let before = i.checked_sub(1).map(|i| sung[i]);
        let next = sung.get(i + 1);
        let (kind, turn) = sign(note);
        let start = lasts(piece, note.start);
        let left = E.powf(-((start - since) as f64) / REMEMBERED);
        let on_beat = (note.start - piece.upbeat).rem_euclid(piece.beat) == 0;
        if on_beat && stands_out(piece, note) {
            turns += u32::from(turn);
            places.push(Place {
                from: way(before.map(|(_, before)| key - before)),
                to: way(next.map(|(_, next)| next - key)),
                after_short: before.is_some_and(|(before, _)| 3 * before.length <= 2 * note.length),
                closes: closing[i],
                slow: lasts(piece, piece.beat) >= PULSE,
                in_a_row: before.is_some_and(|(before, _)| before.sign.is_some()),
                again: again.map(|again| again * left),
                composer,
                written: kind,
            });
        }
        if let Some(kind) = kind {
            again = again.map(|again| again * left);
            again[kind as usize] += 1.0;
            since = start;
        }
    }
    Ok((places, turns))
}

/// Where what each kind has stands: its odds on any note, by the way from the note
/// before and to the next, after a short note, in a slow piece and where a phrase closes;
/// what Couperin has more, on any note and by the way from the one before; and what
/// Bach has more than Rameau.
const FROM: usize = 1;
const TO: usize = FROM + WAYS;
const AFTER_SHORT: usize = TO + WAYS;
const SLOW: usize = AFTER_SHORT + 1;
const CLOSES: usize = SLOW + 1;
const RICH: usize = CLOSES + 1;
const RICH_FROM: usize = RICH + 1;
const BACH: usize = RICH_FROM + WAYS;
const OWN: usize = BACH + 1;

/// And what all kinds have, in a row and again.
const IN_A_ROW: usize = 3 * OWN;
const AGAIN: usize = IN_A_ROW + 1;
const ALL: usize = AGAIN + 1;

/// The odds that make what is written likeliest.
pub struct Fitted([f64; ALL]);

/// Whether chiff plays a kind on a note: small notes on those a step up, a step down or a
/// third down from the one before; mordents on neither of the last two, where
/// C. P. E. Bach rules them out and the scores have 2 of 35; trills not on the first of
/// all, where the scores have none.
fn may(kind: Kind, place: &Place) -> bool {
    match kind {
        Kind::Trill => place.from != 0,
        Kind::SmallNote => matches!(place.from, 2..=4),
        Kind::Mordent => !matches!(place.from, 3 | 4),
    }
}

/// The place in [`Fitted`] of what plays a part for `kind` on a note, each with how much.
fn parts(kind: Kind, place: &Place) -> [(usize, f64); 11] {
    let own = kind as usize * OWN;
    let when = |yes: bool| if yes { 1.0 } else { 0.0 };
    let rich = when(place.composer == Composer::Couperin);
    let bach = match place.composer {
        Composer::Couperin => 0.0,
        Composer::Rameau => -0.5,
        Composer::Bach => 0.5,
    };
    [
        (own, 1.0),
        (own + FROM + place.from, 1.0),
        (own + TO + place.to, 1.0),
        (own + AFTER_SHORT, when(place.after_short)),
        (own + SLOW, when(place.slow)),
        (own + CLOSES, place.closes),
        (own + RICH, rich),
        (own + RICH_FROM + place.from, rich),
        (own + BACH, bach),
        (IN_A_ROW, when(place.in_a_row)),
        (AGAIN, place.again[kind as usize]),
    ]
}

impl Fitted {
    /// How likely each kind is on a note.
    fn shares(&self, place: &Place) -> [f64; 3] {
        let odds = KINDS.map(|kind| {
            let sum: f64 = parts(kind, place).iter().map(|(i, x)| self.0[*i] * x).sum();
            if may(kind, place) { sum.exp() } else { 0.0 }
        });
        let all = 1.0 + odds.iter().sum::<f64>();
        odds.map(|odds| odds / all)
    }

    /// Those of `kind`.
    pub fn odds(&self, kind: Kind) -> Odds {
        let own = &self.0[kind as usize * OWN..][..OWN];
        let ways = |from: usize| -> [f64; WAYS] { std::array::from_fn(|i| own[from + i]) };
        Odds {
            from: ways(FROM).map(|odds| odds + own[0]),
            rich: ways(RICH_FROM).map(|odds| odds + own[RICH]),
            to: ways(TO),
            after_short: own[AFTER_SHORT],
            slow: own[SLOW],
            closes: own[CLOSES],
        }
    }

    pub fn in_a_row(&self) -> f64 {
        self.0[IN_A_ROW]
    }

    pub fn again(&self) -> f64 {
        self.0[AGAIN]
    }

    /// How unlikely what is written is: the mean of the negative logarithms.
    pub fn surprise(&self, places: &[Place]) -> f64 {
        let each = places.iter().map(|place| {
            let shares = self.shares(place);
            match place.written {
                Some(kind) if may(kind, place) => -shares[kind as usize].ln(),
                _ => -(1.0 - shares.iter().sum::<f64>()).ln(),
            }
        });
        each.sum::<f64>() / places.len() as f64
    }
}

/// Newton's method for the likeliest odds, each held to 0 as by a normal distribution
/// of the variance 1/`ridge`, but for those on any note.
pub fn fit(places: &[Place], ridge: f64) -> Fitted {
    let mut fitted = Fitted([0.0; ALL]);
    for _ in 0..30 {
        let mut slope = [0.0; ALL];
        let mut curve = vec![[0.0; ALL]; ALL];
        for i in 0..ALL {
            let held = if i < IN_A_ROW && i % OWN == 0 {
                1e-6
            } else {
                ridge
            };
            slope[i] = -held * fitted.0[i];
            curve[i][i] = held;
        }
        for place in places {
            let shares = fitted.shares(place);
            for one in KINDS.into_iter().filter(|kind| may(*kind, place)) {
                let share = shares[one as usize];
                let is = if place.written == Some(one) { 1.0 } else { 0.0 };
                for (i, x) in parts(one, place) {
                    slope[i] += (is - share) * x;
                    for other in KINDS.into_iter().filter(|kind| may(*kind, place)) {
                        let same = if one == other { 1.0 } else { 0.0 };
                        let bend = share * (same - shares[other as usize]);
                        for (j, y) in parts(other, place) {
                            curve[i][j] += bend * x * y;
                        }
                    }
                }
            }
        }
        let step = solved(curve, slope);
        let most = step.iter().fold(0.0f64, |most, step| most.max(step.abs()));
        // Not too far at once.
        let by = f64::min(2.0 / most, 1.0);
        for (odds, step) in fitted.0.iter_mut().zip(step) {
            *odds += by * step;
        }
        if most < 1e-10 {
            break;
        }
    }
    fitted
}

/// The solution of `a` x = `b`, `a` symmetric and positive definite.
fn solved(mut a: Vec<[f64; ALL]>, mut b: [f64; ALL]) -> [f64; ALL] {
    for i in 0..ALL {
        let row = a[i];
        for j in i + 1..ALL {
            let times = a[j][i] / row[i];
            for k in i..ALL {
                a[j][k] -= times * row[k];
            }
            b[j] -= times * b[i];
        }
    }
    for i in (0..ALL).rev() {
        let known: f64 = (i + 1..ALL).map(|j| a[i][j] * b[j]).sum();
        b[i] = (b[i] - known) / a[i][i];
    }
    b
}

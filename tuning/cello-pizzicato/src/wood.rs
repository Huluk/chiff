//! The wood of chiff's bowed cello in place of the recorded one's. The plucks are of the
//! cello whose bowed scales give chiff its bowed strings but not its wood, which has
//! humps near 800 Hz and from 1.8 to 2.8 kHz and little below 170 Hz: it sounds as if
//! heard from inside. What tells the two apart by Hz is added to every partial and
//! resonance, so that bowed and plucked are one cello.

use crate::body::{Tap, strength};
use chiff::tuning::cello;
use chiff_tune::measure::{db, median};
use chiff_tune::{Error, Result};
use tune_cello::scales::Bowed;
use tune_cello::wood::{curve, gain_at};
use tune_harp::partials::Swing;

/// The two woods are compared over thirds of an octave: two cellos have their resonances
/// at other Hz, and what lies between two near ones says nothing of either's sound.
const OVER: f64 = 1.0 / 3.0;

/// The mean of `points` within half of `octaves` to either side of `hz`, or the nearest.
fn mean(points: &[(f64, f64)], hz: f64, octaves: f64) -> f64 {
    let far = |p: &(f64, f64)| (p.0 / hz).log2().abs();
    let near: Vec<f64> = points
        .iter()
        .filter(|p| far(p) <= octaves / 2.0)
        .map(|p| p.1)
        .collect();
    let nearest = points.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
    if near.is_empty() {
        nearest.map_or(0.0, |p| p.1)
    } else {
        near.iter().sum::<f64>() / near.len() as f64
    }
}

/// What is added by Hz.
pub struct Wood {
    /// Hz and dB, rising.
    points: Vec<(f64, f64)>,
}

impl Wood {
    /// `share` of what chiff's bowed cello has beyond the one of the `bowed` notes, within
    /// `reach` in Hz, and beyond it as at its ends.
    pub fn between(bowed: &[&Bowed], reach: (f64, f64), share: f64) -> Result<Wood> {
        let recorded = curve(bowed).ok_or_else(|| Error::new("the wood does not fit"))?;
        let modes = cello::modes();
        let within = recorded.points.iter();
        let within = within.filter(|p| (reach.0..=reach.1).contains(&p.0));
        let points = within.map(|&(hz, level)| (hz, share * (gain_at(&modes, hz) - level)));
        let points: Vec<_> = points.collect();
        if points.is_empty() {
            return Err(Error::new("wood_hz holds nothing of the wood"));
        }
        let over = points.iter().map(|&(hz, _)| (hz, mean(&points, hz, OVER)));
        Ok(Wood {
            points: over.collect(),
        })
    }

    /// What is added at `hz`, in dB.
    pub fn at(&self, hz: f64) -> f64 {
        let after = self.points.partition_point(|p| p.0 <= hz);
        if after == 0 || after == self.points.len() {
            return self.points[after.saturating_sub(1)].1;
        }
        let ((from, a), (to, b)) = (self.points[after - 1], self.points[after]);
        a + (b - a) * (hz - from) / (to - from)
    }

    /// The string at `hz` of `swings` on this wood.
    pub fn string(&self, hz: f64, swings: &[Swing]) -> Vec<Swing> {
        let on = |s: &Swing| Swing {
            size: s.size * 10f64.powf(self.at(s.ratio * hz) / 20.0),
            ..*s
        };
        swings.iter().map(on).collect()
    }

    /// `taps` on this wood, against the strings of `plucks`, Hz and swings, on it too.
    /// A tap is a resonance of the recorded cello itself, and that of the other lies a few
    /// Hz beside it: what the two have at one Hz would count it twice.
    pub fn taps(&self, taps: &[Tap], plucks: &[(f64, &[Swing])]) -> Vec<Tap> {
        let stronger = |&(hz, swings): &(f64, &[Swing])| {
            let gain = strength(&self.string(hz, swings)) / strength(swings);
            db(gain * gain)
        };
        let stronger: Vec<f64> = plucks.iter().map(stronger).collect();
        let stronger = median(&stronger).unwrap_or(0.0);
        let on = |&(hz, loss, level, phase): &Tap| {
            (
                hz,
                loss,
                level + mean(&self.points, hz, 1.0) - stronger,
                phase,
            )
        };
        taps.iter().map(on).collect()
    }

    /// The start of a recorded note, as [`tune_harp::notes::start`] gives it, on this wood.
    pub fn start(&self, bands: &[f64]) -> Vec<f64> {
        let middle = |band: i32| 40.0 * ((f64::from(band) + 0.5) / 3.0).exp2();
        let bands = (0..).zip(bands);
        let bands: Vec<f64> = bands.map(|(b, level)| level + self.at(middle(b))).collect();
        let whole = db(bands.iter().map(|b| 10f64.powf(b / 10.0)).sum());
        bands.iter().map(|b| (b - whole).max(-50.0)).collect()
    }

    /// What is added, every third of an octave from 80 Hz to 8 kHz.
    pub fn thirds(&self) -> Vec<(f64, f64)> {
        let hz = (0..21).map(|third| 80.0 * (f64::from(third) / 3.0).exp2());
        hz.map(|hz| (hz, self.at(hz))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WOOD: [(f64, f64); 3] = [(100.0, 6.0), (200.0, 0.0), (400.0, -6.0)];

    #[test]
    fn changes_partials_and_taps_by_their_hz() {
        let wood = Wood {
            points: WOOD.to_vec(),
        };
        let swing = |partial: u32| Swing {
            partial,
            ratio: f64::from(partial),
            loss: 0.0,
            size: 1.0,
            phase: 0.0,
        };
        let string = [swing(1), swing(2), swing(4)];
        let on = wood.string(100.0, &string);
        for (swing, (_, level)) in on.iter().zip(WOOD) {
            assert!((db(swing.size * swing.size) - level).abs() < 1e-9);
        }
        assert_eq!(wood.at(50.0), 6.0);
        assert_eq!(wood.at(150.0), 3.0);
        assert_eq!(wood.at(5000.0), -6.0);
        // A string of 100 Hz alone is 6 dB stronger, so a tap at 400 Hz is 12 weaker beside it.
        let taps = wood.taps(&[(400.0, 9.0, -3.0, 0.5)], &[(100.0, &string[..1])]);
        assert!((taps[0].2 + 15.0).abs() < 1e-9, "{taps:?}");
    }
}

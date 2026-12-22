//! How far a sound is from its reference, and the limits beyond which
//! that is a fault.

use crate::measure::{Measures, cents};

/// The limits of [`Distance::faults`]: wide enough that a meant change of
/// timbre or a numerical change passes, narrow enough to catch a wrong
/// pitch, silence, clipping or a large jump in brightness.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    /// Each probe's pitch against the reference's: Tontreffer's bar for
    /// its instruments against their targets.
    pub pitch_cents: f64,
    /// Each probe's power at its pitch and below it against the
    /// reference's, where either is above [`Limits::partial_floor_db`].
    pub partial_db: f64,
    pub partial_floor_db: f64,
    pub level_db: f64,
    /// The onset against the reference's, at most this share of the
    /// reference's length: a click's onset is held closer than a note's.
    pub onset_ms: f64,
    pub onset_share: f64,
    pub length_ms: f64,
    pub centroid_cents: f64,
    /// Each band's level against the reference's, among the bands within
    /// [`Limits::band_floor_db`] of the strongest in the reference or in
    /// the sound.
    pub band_db: f64,
    pub band_floor_db: f64,
    /// The highest peak, dBFS: above full scale is clipping.
    pub peak_db: f64,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            pitch_cents: 3.0,
            partial_db: 6.0,
            partial_floor_db: -30.0,
            level_db: 3.0,
            onset_ms: 20.0,
            onset_share: 0.1,
            length_ms: 5.0,
            centroid_cents: 400.0,
            band_db: 6.0,
            band_floor_db: -30.0,
            peak_db: 0.0,
        }
    }
}

/// A sound's distance from its reference on each measure, and its own
/// peak. NaN where a measure is missing in the sound; `None` where there
/// is nothing to compare (no probes).
#[derive(Debug, Clone, PartialEq)]
pub struct Distance {
    pub length_ms: f64,
    pub level_db: f64,
    pub peak_db: f64,
    pub onset_ms: f64,
    /// The onset's limit for this reference.
    pub onset_limit_ms: f64,
    /// The probe farthest from the reference's, signed.
    pub pitch_cents: Option<f64>,
    /// The probe farthest from its nominal pitch, signed: for reading,
    /// not limited.
    pub nominal_cents: Option<f64>,
    /// The probe whose power at its pitch is farthest from the
    /// reference's, signed, in dB.
    pub partial_db: Option<f64>,
    /// The same below the probes' pitches.
    pub below_db: Option<f64>,
    pub centroid_cents: f64,
    /// The band farthest from the reference's, signed.
    pub band_db: Option<f64>,
    /// Whether the samples are those of the reference, bit for bit (as far
    /// as their hash tells); on another platform than the reference's,
    /// rarely so.
    pub same_bits: bool,
    /// Whether the sound has as many probes and bands as the reference.
    pub same_counts: bool,
    pub finite: bool,
}

/// The value of `values` largest in magnitude: NaN if any is, `None` if
/// there are none.
fn farthest(values: impl Iterator<Item = f64>) -> Option<f64> {
    values.fold(None, |m, v| match m {
        None => Some(v),
        Some(m) if m.is_nan() || v.is_nan() => Some(f64::NAN),
        Some(m) => Some(if v.abs() > m.abs() { v } else { m }),
    })
}

/// Whether `got` against `want` counts: either above `floor`, or either
/// missing.
fn above(got: f64, want: f64, floor: f64) -> bool {
    got.is_nan() || want.is_nan() || got.max(want) >= floor
}

/// The differences of `got` from `want` where either is above `floor`.
fn levels(got: &[f64], want: &[f64], floor: f64) -> Option<f64> {
    farthest(
        got.iter()
            .zip(want)
            .filter(|&(g, w)| above(*g, *w, floor))
            .map(|(g, w)| g - w),
    )
}

impl Distance {
    /// `got` against `want`; `nominal` holds the probes' pitches.
    pub fn between(got: &Measures, want: &Measures, nominal: &[f64], limits: &Limits) -> Distance {
        let probes = want.pitches.len();
        let same_counts = [got.pitches.len(), got.partials.len(), got.below.len()]
            .iter()
            .chain([want.partials.len(), want.below.len(), nominal.len()].iter())
            .all(|&n| n == probes)
            && got.bands.len() == want.bands.len();
        let strongest = |bands: &[f64]| bands.iter().fold(f64::NEG_INFINITY, |m, &b| m.max(b));
        let (got_floor, want_floor) = (
            strongest(&got.bands) + limits.band_floor_db,
            strongest(&want.bands) + limits.band_floor_db,
        );
        let band_db = farthest(
            got.bands
                .iter()
                .zip(&want.bands)
                .filter(|&(g, w)| g.is_nan() || w.is_nan() || *g >= got_floor || *w >= want_floor)
                .map(|(g, w)| g - w),
        );
        Distance {
            length_ms: got.length_ms - want.length_ms,
            level_db: got.level_db - want.level_db,
            peak_db: got.peak_db,
            onset_ms: got.onset_ms - want.onset_ms,
            onset_limit_ms: limits.onset_ms.min(limits.onset_share * want.length_ms),
            pitch_cents: farthest(
                got.pitches
                    .iter()
                    .zip(&want.pitches)
                    .map(|(g, w)| cents(*g, *w)),
            ),
            nominal_cents: farthest(got.pitches.iter().zip(nominal).map(|(g, n)| cents(*g, *n))),
            partial_db: levels(&got.partials, &want.partials, limits.partial_floor_db),
            below_db: levels(&got.below, &want.below, limits.partial_floor_db),
            centroid_cents: cents(got.centroid_hz, want.centroid_hz),
            band_db,
            same_bits: got.hash == want.hash,
            same_counts,
            finite: got.finite,
        }
    }

    /// Each measure beyond its limit or missing, named with its value.
    pub fn faults(&self, limits: &Limits) -> Vec<String> {
        let mut faults = Vec::new();
        if !self.same_counts {
            faults.push("probes or bands unlike the reference's in number".to_string());
        }
        if !self.finite {
            faults.push("samples not finite".to_string());
        }
        let mut over = |name: &str, value: Option<f64>, limit: f64| match value {
            Some(v) if v.is_nan() => faults.push(format!("{name} not measured")),
            Some(v) if v.abs() > limit => faults.push(format!("{name} {v:+.2} beyond {limit}")),
            _ => {}
        };
        over("length ms", Some(self.length_ms), limits.length_ms);
        over("level dB", Some(self.level_db), limits.level_db);
        over("onset ms", Some(self.onset_ms), self.onset_limit_ms);
        over("pitch cents", self.pitch_cents, limits.pitch_cents);
        over("partial dB", self.partial_db, limits.partial_db);
        over("below dB", self.below_db, limits.partial_db);
        over(
            "centroid cents",
            Some(self.centroid_cents),
            limits.centroid_cents,
        );
        over("band dB", self.band_db, limits.band_db);
        if self.peak_db.is_nan() || self.peak_db > limits.peak_db {
            faults.push(format!("peak {:+.2} dBFS: clipping", self.peak_db));
        }
        faults
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn measures() -> Measures {
        Measures {
            length_ms: 1000.0,
            peak_db: -6.0,
            level_db: -18.0,
            onset_ms: 10.0,
            pitches: vec![440.0, 660.0],
            partials: vec![-2.0, -9.0],
            below: vec![-70.0, -12.0],
            centroid_hz: 1500.0,
            bands: vec![-50.0, -3.0, -10.0],
            finite: true,
            hash: 0,
        }
    }

    #[test]
    fn passes_itself_and_catches_each_gross_fault() {
        let limits = Limits::default();
        let want = measures();
        let faults = |got: &Measures| {
            Distance::between(got, &want, &[440.0, 660.0], &limits).faults(&limits)
        };
        assert!(faults(&want).is_empty());
        let off = 2f64.powf(4.0 / 1200.0);
        let nan = f64::NAN;
        let one_fault = [
            Measures {
                pitches: vec![440.0, 660.0 * off],
                ..measures()
            },
            Measures {
                pitches: vec![nan, 660.0],
                ..measures()
            },
            Measures {
                partials: vec![-40.0, -9.0],
                ..measures()
            },
            Measures {
                below: vec![-20.0, -12.0],
                ..measures()
            },
            Measures {
                length_ms: 1010.0,
                ..measures()
            },
            Measures {
                onset_ms: 40.0,
                ..measures()
            },
            Measures {
                centroid_hz: 2400.0,
                ..measures()
            },
            Measures {
                centroid_hz: nan,
                ..measures()
            },
            Measures {
                peak_db: 0.5,
                ..measures()
            },
            Measures {
                bands: vec![-50.0, -3.0, -3.5],
                ..measures()
            },
            Measures {
                bands: vec![-20.0, -3.0, -10.0],
                ..measures()
            },
            Measures {
                bands: vec![-50.0, nan, -10.0],
                ..measures()
            },
            Measures {
                bands: vec![-50.0, -3.0],
                ..measures()
            },
            Measures {
                finite: false,
                ..measures()
            },
        ];
        for got in &one_fault {
            assert_eq!(faults(got).len(), 1, "{got:?}: {:?}", faults(got));
        }
        let silent = Measures {
            level_db: -300.0,
            onset_ms: nan,
            ..measures()
        };
        assert_eq!(faults(&silent).len(), 2, "{:?}", faults(&silent));
        let below_the_floors = Measures {
            bands: vec![-40.0, -3.0, -10.0],
            below: vec![-45.0, -12.0],
            ..measures()
        };
        assert!(faults(&below_the_floors).is_empty());

        let short = Measures {
            length_ms: 30.0,
            ..measures()
        };
        let late = Measures {
            onset_ms: 14.0,
            ..short.clone()
        };
        let d = Distance::between(&late, &short, &[440.0, 660.0], &limits);
        assert_eq!(d.faults(&limits).len(), 1, "{:?}", d.faults(&limits));

        let hit = Measures {
            pitches: vec![],
            partials: vec![],
            below: vec![],
            ..measures()
        };
        let d = Distance::between(&hit, &hit, &[], &limits);
        assert_eq!((d.pitch_cents, d.partial_db), (None, None));
        assert!(d.faults(&limits).is_empty());
    }
}

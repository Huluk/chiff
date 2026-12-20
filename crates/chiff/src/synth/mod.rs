//! Shared pieces of the models, ported from Tontreffer's `lib/synth`.

pub(crate) mod filters;
pub(crate) mod loudness;
pub(crate) mod tone_synth;

/// A raised-cosine rise from 0 at `x` = 0 to 1 at `x` = 1.
pub(crate) fn rise(x: f64) -> f64 {
    0.5 - 0.5 * crate::math::cos(core::f64::consts::PI * x)
}

#[cfg(test)]
mod tests {
    #[test]
    fn rises_from_0_to_1() {
        assert_eq!((super::rise(0.0), super::rise(1.0)), (0.0, 1.0));
    }
}

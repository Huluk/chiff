//! The draw that decides on an ornament: as chiff seeds a sound, by SplitMix64.

use chiff::{Micros, Pitch};

/// A number from 0 to below 1, the same for the same seed, start and pitch on
/// every platform.
pub(crate) fn draw(seed: u64, start: Micros, pitch: Pitch) -> f64 {
    const STEP: f64 = 1.0 / (1u64 << 53) as f64;
    let (key, cents) = match pitch {
        Pitch::Key(key) => (u64::from(key), 0),
        Pitch::Exact { key, cents } => (u64::from(key) | 1 << 8, cents.to_bits()),
        other => unreachable!("a pitch without a key: {other:?}"),
    };
    let seed = hash(seed ^ start.0 as u64);
    let seed = hash(hash(seed ^ key) ^ cents);
    (hash(seed) >> 11) as f64 * STEP
}

/// `z` hashed: the first number SplitMix64 gives from it.
fn hash(z: u64) -> u64 {
    let z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first number of SplitMix64 from 1234567, as published with it.
    #[test]
    fn hashes_as_splitmix64() {
        assert_eq!(hash(1_234_567), 6_457_827_717_110_365_317);
    }

    #[test]
    fn draws_evenly() {
        let draws: Vec<f64> = (0..100_000)
            .map(|i| draw(i % 7, Micros(i as i64 * 1000), Pitch::Key((i % 128) as u8)))
            .collect();
        assert!(draws.iter().all(|x| (0.0..1.0).contains(x)));
        let mean = draws.iter().sum::<f64>() / 1e5;
        assert!((mean - 0.5).abs() < 0.005, "{mean}");
    }
}

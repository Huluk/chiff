//! The seeded random generator: SplitMix64.

use core::f64::consts::PI;

/// Random numbers, the same for the same seed on every platform.
#[derive(Debug, Clone)]
pub(crate) struct Random {
    state: u64,
}

impl Random {
    pub(crate) fn new(seed: i64) -> Random {
        Random { state: seed as u64 }
    }

    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_add(GAMMA);
        mixed(self.state)
    }

    /// A number from 0 to below 1, in steps of 2^-53.
    pub(crate) fn next_double(&mut self) -> f64 {
        const STEP: f64 = 1.0 / (1u64 << 53) as f64;
        (self.next() >> 11) as f64 * STEP
    }

    pub(crate) fn next_bool(&mut self) -> bool {
        self.next() >> 63 == 0
    }
}

/// How far SplitMix64 steps its state for each number.
const GAMMA: u64 = 0x9e37_79b9_7f4a_7c15;

/// SplitMix64's mix of its state.
fn mixed(z: u64) -> u64 {
    let z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// `z` hashed: the first number SplitMix64 gives from it.
pub(crate) fn hash(z: u64) -> u64 {
    mixed(z.wrapping_add(GAMMA))
}

/// Puts `items` in a random order.
pub(crate) fn shuffle<T>(items: &mut [T], random: &mut Random) {
    for left in (2..=items.len()).rev() {
        let at = (random.next_double() * left as f64) as usize;
        items.swap(left - 1, at);
    }
}

/// A number from a bell curve of standard deviation 1, drawn again beyond 2.
pub(crate) fn bell(random: &mut Random) -> f64 {
    loop {
        let (a, b) = (1.0 - random.next_double(), random.next_double());
        let value = (-2.0 * a.ln()).sqrt() * (2.0 * PI * b).cos();
        if value.abs() <= 2.0 {
            return value;
        }
    }
}

/// A seed that differs from note to note, as at `hz`.
pub(crate) fn seed_of(hz: f64) -> i64 {
    (hz * 100.0).round() as i64
}

/// The seed `base` of something random in a sound with `seed`.
pub(crate) fn seed_for(base: i64, seed: i64) -> i64 {
    base.wrapping_add(1_000_003i64.wrapping_mul(seed))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first numbers of SplitMix64 from 1234567, as published with it.
    #[test]
    fn draws_as_splitmix64() {
        let mut random = Random::new(1_234_567);
        for want in [
            6_457_827_717_110_365_317,
            3_203_168_211_198_807_973,
            9_817_491_932_198_370_423,
            4_593_380_528_125_082_431,
            16_408_922_859_458_223_821,
        ] {
            assert_eq!(random.next(), want);
        }
        assert_eq!(hash(1_234_567), 6_457_827_717_110_365_317);
    }

    #[test]
    fn draws_evenly() {
        let mut random = Random::new(-7);
        let draws: Vec<f64> = (0..100_000).map(|_| random.next_double()).collect();
        assert!(draws.iter().all(|x| (0.0..1.0).contains(x)));
        let mean = draws.iter().sum::<f64>() / 1e5;
        let square = draws.iter().map(|x| x * x).sum::<f64>() / 1e5;
        assert!((mean - 0.5).abs() < 0.005, "{mean}");
        assert!((square - 1.0 / 3.0).abs() < 0.005, "{square}");
        let heads = (0..100_000).filter(|_| random.next_bool()).count();
        assert!((49_000..51_000).contains(&heads), "{heads}");
    }

    #[test]
    fn shuffles_every_item_everywhere() {
        let mut random = Random::new(3);
        let mut first = [0; 5];
        for _ in 0..5000 {
            let mut items = [0, 1, 2, 3, 4];
            shuffle(&mut items, &mut random);
            first[items[0]] += 1;
            items.sort_unstable();
            assert_eq!(items, [0, 1, 2, 3, 4]);
        }
        assert!(first.iter().all(|n| (900..1100).contains(n)), "{first:?}");
    }

    #[test]
    fn seeds_differ_by_pitch_and_seed() {
        assert_eq!((seed_of(440.0), seed_of(261.6256)), (44_000, 26_163));
        assert_eq!(seed_for(53, 2), 2_000_059);
        assert_ne!(seed_for(1, i64::MAX), seed_for(1, i64::MIN));
    }
}

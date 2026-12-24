//! The Dart VM's `Random`, so that ported models draw the same numbers.
//!
//! Ported from the Dart SDK's `sdk/lib/_internal/vm/lib/math_patch.dart`
//! (`_Random`), Copyright (c) 2012, and `sdk/lib/collection/list.dart`
//! (`ListBase.shuffle`), Copyright (c) 2013, the Dart project authors.
//! Used under the BSD 3-clause licence; its text is in `NOTICE`.

/// A multiply-with-carry generator with base 2^32, seeded as the Dart VM's
/// `Random(seed)`.
// parity: 3
#[derive(Debug, Clone)]
pub(crate) struct Random {
    state: u64,
}

const POW2_32: u64 = 1 << 32;
const POW2_27_D: f64 = (1u64 << 27) as f64;
const POW2_53_D: f64 = (1u64 << 53) as f64;

impl Random {
    /// The generator Dart's `Random(seed)` makes.
    pub(crate) fn new(seed: i64) -> Random {
        let mut random = Random {
            state: setup_seed(seed as u64),
        };
        for _ in 0..4 {
            random.next_state();
        }
        random
    }

    fn next_state(&mut self) {
        const A: u64 = 0xffff_da61;
        let lo = self.state & 0xFFFF_FFFF;
        let hi = self.state >> 32;
        self.state = A.wrapping_mul(lo).wrapping_add(hi);
    }

    /// A number from 0 to `max` - 1; `max` from 1 to 2^32.
    pub(crate) fn next_int(&mut self, max: u64) -> u64 {
        assert!(
            (1..=POW2_32).contains(&max),
            "max must be from 1 to 2^32, is {max}"
        );
        if max.is_power_of_two() {
            self.next_state();
            return self.state & 0xFFFF_FFFF & (max - 1);
        }
        loop {
            self.next_state();
            let rnd32 = self.state & 0xFFFF_FFFF;
            let result = rnd32 % max;
            if rnd32 - result + max <= POW2_32 {
                return result;
            }
        }
    }

    /// A number from 0 to below 1, in steps of 2^-53.
    pub(crate) fn next_double(&mut self) -> f64 {
        let high = self.next_int(1 << 26) as f64;
        let low = self.next_int(1 << 27) as f64;
        (high * POW2_27_D + low) / POW2_53_D
    }

    pub(crate) fn next_bool(&mut self) -> bool {
        self.next_int(2) == 0
    }
}

/// Thomas Wang's 64-bit mix, as Dart scrambles a seed.
fn setup_seed(seed: u64) -> u64 {
    let mut n = seed;
    n = (!n).wrapping_add(n << 21);
    n ^= n >> 24;
    n = n.wrapping_mul(265);
    n ^= n >> 14;
    n = n.wrapping_mul(21);
    n ^= n >> 28;
    n = n.wrapping_add(n << 31);
    if n == 0 { 0x5a17 } else { n }
}

/// Shuffles `items` as Dart's `List.shuffle(random)` does.
// parity: 3
pub(crate) fn shuffle<T>(items: &mut [T], random: &mut Random) {
    let mut length = items.len();
    while length > 1 {
        let pos = random.next_int(length as u64) as usize;
        length -= 1;
        items.swap(length, pos);
    }
}

/// One of `items`, each as likely as its `weight` is large, as
/// Tontreffer's `weightedOf` draws it. Panics if `items` is empty.
// parity: 3
pub(crate) fn weighted_of<'a, T>(
    random: &mut Random,
    items: &'a [T],
    weight: impl Fn(&T) -> f64,
) -> &'a T {
    let mut total = 0.0;
    for item in items {
        total += weight(item);
    }
    let mut at = random.next_double() * total;
    for item in items {
        at -= weight(item);
        if at < 0.0 {
            return item;
        }
    }
    &items[items.len() - 1]
}

/// A seed that differs from note to note, as at `hz`: Tontreffer's
/// `seedOf`.
// parity: 4
pub(crate) fn seed_of(hz: f64) -> i64 {
    (hz * 100.0).round() as i64
}

/// The seed `base` of something random in a sound with `seed`:
/// Tontreffer's `seedFor`, in wrapping 64-bit arithmetic.
// parity: 4
pub(crate) fn seed_for(base: i64, seed: i64) -> i64 {
    base.wrapping_add(1_000_003i64.wrapping_mul(seed))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures::{bit, double, fields, int};

    const RANDOM: &str = include_str!("../fixtures/random.txt");
    const SHUFFLE: &str = include_str!("../fixtures/shuffle.txt");
    const VALUES: &str = include_str!("../fixtures/values.txt");

    #[test]
    fn draws_as_expected() {
        let mut seed = 0;
        let mut checked = 0;
        for line in fields(RANDOM) {
            let context = line.join(" ");
            let mut random = Random::new(seed);
            match line[0] {
                "seed" => seed = int(line[1]),
                "int" => {
                    let max = int(line[1]) as u64;
                    for &v in &line[2..] {
                        assert_eq!(random.next_int(max), int(v) as u64, "{context}");
                    }
                }
                "double" => {
                    for &v in &line[1..] {
                        let got = random.next_double().to_bits();
                        assert_eq!(got, double(v).to_bits(), "{context}");
                    }
                }
                "bool" => {
                    for &v in &line[1..] {
                        assert_eq!(random.next_bool(), bit(v), "{context}");
                    }
                }
                "mixed" => {
                    for call in &line[1..] {
                        let parts: Vec<&str> = call.split(':').collect();
                        match parts[0] {
                            "i" => {
                                let got = random.next_int(int(parts[1]) as u64);
                                assert_eq!(got, int(parts[2]) as u64, "{context}");
                            }
                            "d" => {
                                let got = random.next_double().to_bits();
                                assert_eq!(got, double(parts[1]).to_bits(), "{context}");
                            }
                            "b" => assert_eq!(random.next_bool(), bit(parts[1]), "{context}"),
                            other => panic!("unknown call {other}"),
                        }
                    }
                }
                other => panic!("unknown line {other}"),
            }
            checked += 1;
        }
        assert_eq!(checked, 6 * 14);
    }

    #[test]
    fn shuffles_and_picks_as_expected() {
        let mut checked = 0;
        for line in fields(SHUFFLE) {
            let mut random = Random::new(int(line[1]));
            match line[0] {
                "shuffle" => {
                    let n = int(line[2]) as usize;
                    let mut items: Vec<usize> = (0..n).collect();
                    shuffle(&mut items, &mut random);
                    let want: Vec<usize> = line[3..].iter().map(|v| int(v) as usize).collect();
                    assert_eq!(items, want, "{}", line.join(" "));
                }
                "weighted" => {
                    let weights: Vec<f64> = line[2].split(',').map(double).collect();
                    let indices: Vec<usize> = (0..weights.len()).collect();
                    for &want in &line[3..] {
                        let got = weighted_of(&mut random, &indices, |&i| weights[i]);
                        assert_eq!(*got, int(want) as usize, "{}", line.join(" "));
                    }
                }
                other => panic!("unknown line {other}"),
            }
            checked += 1;
        }
        assert_eq!(checked, 6 * 8 + 6 * 6 + 1);
    }

    #[test]
    fn seeds_as_expected() {
        let mut checked = 0;
        for line in fields(VALUES) {
            match line[0] {
                "hz" => {
                    let hz = double(line[1]);
                    assert_eq!(seed_of(hz), int(line[2]), "{hz}");
                    assert_eq!(seed_for(53, seed_of(hz)), int(line[4]), "{hz}");
                }
                "seedFor" => {
                    let got = seed_for(int(line[1]), int(line[2]));
                    assert_eq!(got, int(line[3]), "{}", line.join(" "));
                }
                other => panic!("unknown line {other}"),
            }
            checked += 1;
        }
        assert_eq!(checked, 78 + 8 + 7);
    }
}

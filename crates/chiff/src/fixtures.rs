//! Reading the fixtures written by Tontreffer's Dart.

/// The fields of each line of `text`, without comments and blank lines.
pub(crate) fn fields(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.split(' ').collect())
}

pub(crate) fn int(field: &str) -> i64 {
    field
        .parse()
        .unwrap_or_else(|_| panic!("not an int: {field}"))
}

/// A bool written as 1 or 0.
pub(crate) fn bit(field: &str) -> bool {
    match field {
        "1" => true,
        "0" => false,
        _ => panic!("not a bool: {field}"),
    }
}

/// A double written as its IEEE 754 bits in hex.
pub(crate) fn double(field: &str) -> f64 {
    let bits = u64::from_str_radix(field, 16).unwrap_or_else(|_| panic!("not hex: {field}"));
    f64::from_bits(bits)
}

/// Whether this is the fixtures' platform (macOS arm64), where results of
/// libm match Dart's bit for bit.
// parity: 8
pub(crate) const BIT_EXACT: bool = cfg!(all(target_os = "macos", target_arch = "aarch64"));

/// Whether `got` is `want`, a libm result Dart recorded: bit for bit on
/// the fixtures' platform, elsewhere within 2^-20 of `want`, relative.
/// NaN and the infinities match by class.
pub(crate) fn libm_matches(got: f64, want: f64) -> bool {
    if BIT_EXACT {
        got.to_bits() == want.to_bits()
    } else {
        within(got, want, want.abs() * TOLERANCE)
    }
}

/// Whether `got` is `want`, a sample Dart rendered: bit for bit on the
/// fixtures' platform, elsewhere within 2^-20 (−120 dBFS), chiff's promise
/// across targets (doc/concepts.md). NaN and the infinities match by
/// class.
fn sample_matches(got: f32, want: f32) -> bool {
    if BIT_EXACT {
        got.to_bits() == want.to_bits()
    } else {
        within(f64::from(got), f64::from(want), TOLERANCE)
    }
}

/// Whether `got` is at most `bound` from `want`.
fn within(got: f64, want: f64, bound: f64) -> bool {
    if got.is_nan() || want.is_nan() {
        return got.is_nan() && want.is_nan();
    }
    if got.is_infinite() || want.is_infinite() {
        return got == want;
    }
    (got - want).abs() <= bound
}

const TOLERANCE: f64 = 1.0 / (1u64 << 20) as f64;

/// FNV-1a 64 of the samples' bits, little-endian, as the fixture scripts
/// hash them.
pub(crate) fn fnv(samples: &[f32]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in samples.iter().flat_map(|s| s.to_bits().to_le_bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// An f32 written as its bits in hex.
fn sample(field: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(field, 16).unwrap_or_else(|_| panic!("not hex: {field}")))
}

/// The first sample of `got` from `from` that differs from `want`.
fn first_miss(got: &[f32], from: usize, want: &[&str]) -> Option<String> {
    want.iter().enumerate().find_map(|(k, w)| {
        let g = got[from + k];
        let w = sample(w);
        (!sample_matches(g, w)).then(|| format!("sample {}: {g} against {w}", from + k))
    })
}

/// How `got` differs from a golden sound, if it does: `kind` "full" with
/// every sample in `fields`, or "hashed" with the count, the hash of the
/// samples' bits and the first, middle and last 16 samples, the middle
/// ones after where they start.
pub(crate) fn sound_miss(got: &[f32], kind: &str, fields: &[&str]) -> Option<String> {
    match kind {
        "full" if got.len() != fields.len() => {
            Some(format!("{} samples, not {}", got.len(), fields.len()))
        }
        "full" => first_miss(got, 0, fields),
        "hashed" => {
            let count = int(fields[0]) as usize;
            let (head, rest) = fields[2..].split_at(16);
            let (middle, last) = rest[1..].split_at(16);
            if got.len() != count {
                Some(format!("{} samples, not {count}", got.len()))
            } else {
                first_miss(got, 0, head)
                    .or_else(|| first_miss(got, int(rest[0]) as usize, middle))
                    .or_else(|| first_miss(got, count - 16, last))
                    .or_else(|| {
                        (format!("{:016x}", fnv(got)) != fields[1])
                            .then(|| "hash differs".to_string())
                    })
            }
        }
        other => panic!("unknown kind {other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn within_tolerance() {
        let want = 3.0;
        let relative = |got: f64, want: f64| within(got, want, want.abs() * TOLERANCE);
        assert!(relative(want, want));
        assert!(relative(want * (1.0 + TOLERANCE), want));
        assert!(relative(want * (1.0 - TOLERANCE), want));
        assert!(!relative(want * (1.0 + 2.0 * TOLERANCE), want));
        assert!(!relative(-want, want));
        assert!(relative(-0.0, 0.0));
        assert!(!relative(f64::MIN_POSITIVE, 0.0));
        assert!(relative(f64::NAN, -f64::NAN));
        assert!(!relative(f64::NAN, want));
        assert!(!relative(want, f64::NAN));
        assert!(relative(f64::INFINITY, f64::INFINITY));
        assert!(!relative(f64::NEG_INFINITY, f64::INFINITY));
        assert!(!relative(f64::MAX, f64::INFINITY));
        let absolute = |got: f64, want: f64| within(got, want, TOLERANCE);
        assert!(absolute(TOLERANCE, 0.0));
        assert!(absolute(0.5 - TOLERANCE, 0.5));
        assert!(!absolute(2.0 * TOLERANCE, 0.0));
    }
}

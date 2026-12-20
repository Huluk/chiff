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
/// the fixtures' platform, elsewhere within 2^-20 of `want`, relative,
/// chiff's promise across targets. NaN and the infinities match by class.
pub(crate) fn libm_matches(got: f64, want: f64) -> bool {
    if BIT_EXACT {
        got.to_bits() == want.to_bits()
    } else {
        within(got, want)
    }
}

fn within(got: f64, want: f64) -> bool {
    if got.is_nan() || want.is_nan() {
        return got.is_nan() && want.is_nan();
    }
    if got.is_infinite() || want.is_infinite() {
        return got == want;
    }
    (got - want).abs() <= want.abs() * TOLERANCE
}

const TOLERANCE: f64 = 1.0 / (1u64 << 20) as f64;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn within_tolerance() {
        let want = 3.0;
        assert!(within(want, want));
        assert!(within(want * (1.0 + TOLERANCE), want));
        assert!(within(want * (1.0 - TOLERANCE), want));
        assert!(!within(want * (1.0 + 2.0 * TOLERANCE), want));
        assert!(!within(-want, want));
        assert!(within(-0.0, 0.0));
        assert!(!within(f64::MIN_POSITIVE, 0.0));
        assert!(within(f64::NAN, -f64::NAN));
        assert!(!within(f64::NAN, want));
        assert!(!within(want, f64::NAN));
        assert!(within(f64::INFINITY, f64::INFINITY));
        assert!(!within(f64::NEG_INFINITY, f64::INFINITY));
        assert!(!within(f64::MAX, f64::INFINITY));
    }
}

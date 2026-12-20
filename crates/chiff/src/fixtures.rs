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

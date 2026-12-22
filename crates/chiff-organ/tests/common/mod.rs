//! Helpers shared by the organ's test files.

use chiff::{OrganStop, Registration};

/// The FNV-1a hash of `samples`' bits, little-endian.
pub fn fnv(samples: &[f32]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in samples.iter().flat_map(|s| s.to_bits().to_le_bytes()) {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// The stops of `field`, named by `names` in the order of
/// [`OrganStop::ALL`] and joined by `+`.
#[allow(dead_code)]
pub fn registration(field: &str, names: &[&str; 8]) -> Registration {
    let stops: Vec<OrganStop> = field
        .split('+')
        .map(|name| OrganStop::ALL[names.iter().position(|&n| n == name).expect(name)])
        .collect();
    Registration::new(&stops)
}

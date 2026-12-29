//! Helpers shared by the organ's test files.

use chiff::{OrganStop, Registration};

/// The stops of `field`, named by `names` in the order of
/// [`OrganStop::ALL`] and joined by `+`.
pub fn registration(field: &str, names: &[&str; 10]) -> Registration {
    let stops: Vec<OrganStop> = field
        .split('+')
        .map(|name| OrganStop::ALL[names.iter().position(|&n| n == name).expect(name)])
        .collect();
    Registration::new(&stops)
}

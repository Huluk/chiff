// chiff::improvise
//
// What this module offers a caller: every public type, function and constant,
// without documentation or bodies. An overview to read, not compiled; how
// things work is in rustdoc.
//
// Written from the source, not by hand. After a change to the interface:
//
//     CHIFF_WRITE_INTERFACE=1 cargo test -p chiff-check --test interface
//
// Left out: attributes, among them `#[non_exhaustive]`, which nearly every type
// has; the values of a type's constants; the traits Debug, Display, Error,
// Clone, Copy, PartialEq, Eq, PartialOrd, Ord and Hash; and what is outside
// semver (the features `tuning` and `testing`, hidden items).

// improvise/mod.rs

pub fn expression(track: Track, strength: f64) -> Track;

pub fn emphasis_for(gain_db: f64) -> f64;

pub fn unevenness(track: Track, strength: f64) -> Track;

pub fn rubato(track: &Track, style: impl Into<RubatoStyle>) -> Rubato;

#[derive(Default)]
pub struct Rubato {
    // private fields
}
impl Rubato {
    pub fn at(&self, time: Micros) -> Micros;
    pub fn apply(&self, track: Track) -> Track;
}

pub struct RubatoStyle {
    pub strength: f64,
    pub slow_ending: bool,
    pub melody_lead: Option<Micros>,
}
impl RubatoStyle {
    pub fn new(strength: f64) -> RubatoStyle;
    pub fn slow_ending(self, slow_ending: bool) -> RubatoStyle;
    pub fn melody_lead(self, melody_lead: Micros) -> RubatoStyle;
}
impl From<f64> for RubatoStyle;

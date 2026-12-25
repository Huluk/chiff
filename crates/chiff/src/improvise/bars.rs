//! Where the bars and the beats of a piece are.

use crate::time::Micros;

/// The bars of a piece, to make up [`ornaments`](super::ornaments()) in, and
/// the left hand of the package `chiff-score`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bars {
    /// Where each bar starts, and at last where the last one ends: at least
    /// two, each later than the one before, none before 0.
    pub starts: Vec<Micros>,
    /// Beats in a bar, 1 to 16.
    pub beats: u8,
    /// Notes the figures divide a beat into: 2, or 3 in a compound metre.
    pub division: u8,
}

impl Bars {
    /// Bars of `beats` beats from `starts` on, the last of them the end of
    /// the last bar, each beat divided in two: of 4/4, 4 beats.
    pub fn new(starts: Vec<Micros>, beats: u8) -> Bars {
        Bars {
            starts,
            beats,
            division: 2,
        }
    }

    /// Notes a beat is divided into, 1 to 4: 3 in 6/8, whose bars have two
    /// beats.
    pub fn division(self, division: u8) -> Bars {
        Bars { division, ..self }
    }

    /// Whether they are as their fields say; what is made up in bars that are
    /// not is nothing.
    pub fn are_valid(&self) -> bool {
        self.starts.len() >= 2
            && self.starts[0].0 >= 0
            && self.starts.windows(2).all(|w| w[0] < w[1])
            && (1..=16).contains(&self.beats)
            && (1..=4).contains(&self.division)
    }
}

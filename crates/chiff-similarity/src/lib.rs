//! How far chiff's renders are from reference sounds.
//!
//! Each case of [`cases`] is rendered, [`measure`]d and compared with
//! its line in a reference file ([`mod@reference`]); [`compare`] says how
//! far it is on each measure and which are beyond their limits. The
//! references were measured on the renders of chiff when it matched
//! Tontreffer's Dart sample by sample; see README.md.

pub mod cases;
pub mod compare;
pub mod measure;
pub mod reference;

use std::path::PathBuf;

use chiff::Renderer;

use cases::Case;

/// Cases sharing a reference file and a renderer, made for a rate.
pub struct Set {
    pub name: &'static str,
    pub references: PathBuf,
    pub cases: Vec<Case>,
    pub renderer: fn(u32) -> Renderer,
}

/// Renders `case` at its rate with `set`'s renderer and measures it.
pub fn render(set: &Set, case: &Case) -> Result<(Vec<f32>, measure::Measures), chiff::Error> {
    let samples = (set.renderer)(case.rate).render(&case.sound)?.samples;
    let measures = measure::measure(&samples, case.rate, &case.probes);
    Ok((samples, measures))
}

/// The nominal pitch of each of `case`'s probes.
pub fn nominal(case: &Case) -> Vec<f64> {
    case.probes.iter().map(|p| p.hz).collect()
}

fn plain(rate: u32) -> Renderer {
    Renderer::new(rate).expect("a case's rate is valid")
}

#[cfg(feature = "organ")]
fn with_organ(rate: u32) -> Renderer {
    plain(rate).with_data(chiff_organ::data())
}

/// The sets this build renders: chiff's instruments, and with the feature
/// `organ` the organ's, whose references are chiff-organ's (CC BY-SA 4.0).
pub fn sets() -> Vec<Set> {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    #[allow(unused_mut)]
    let mut sets = vec![Set {
        name: "chiff",
        references: here.join("references.tsv"),
        cases: cases::chiff(),
        renderer: plain,
    }];
    #[cfg(feature = "organ")]
    sets.push(Set {
        name: "organ",
        references: here.join("../chiff-organ/tests/similarity.tsv"),
        cases: cases::organ(),
        renderer: with_organ,
    });
    sets
}

//! The clarinet's runs: Tontreffer's `SequenceRequest` of the clarinet
//! (`tone/request.dart`) with its `clarinetArticulation`
//! (`instrument/articulation.dart`), played as [`crate::synth::run`]
//! has it.

use crate::instrument::{ClarinetKind, ClarinetSound};
use crate::pitch::Key;
use crate::renderer::Scratch;
use crate::sound::Step;
use crate::synth::run::{self, Articulation};
use crate::time::Micros;

use super::{attack_at, render_note};

/// How a clarinettist parts and joins the notes of a run. A tongued note
/// following another closely speaks in 0.4 of the clarinet's own attack,
/// however long it is, as the staccato notes of VSCO 2 CE (CC0) rise 0.41
/// and the tongued notes of the ChoraleBricks chorales (CC BY 4.0) 0.44 as
/// fast as the clarinet's own attack (the URMP pieces, CC0, are fitted
/// too), which is fitted to isolated notes, as TinySOL's (CC BY 4.0)
/// rise; any other in 0.4, 0.63 or the whole of it. A tongued note's start goes on as the note of the clarinet's own
/// attack from 500 ms, past that attack (330 ms at most) and the build-up
/// of its middle partials (340 ms at most), over 50 ms. A note shorter
/// than 120 ms is slurred, by a crossfade fitted to the slurred pairs of
/// the ChoraleBricks chorales and the URMP pieces (CC0): 20 ms out, 30 in
/// and 20 shared below A4, 50, 40 and 40 from A4, where the clarion
/// register begins. A note of its own attack is rendered 1.5 s long at
/// least, Tontreffer's default note length.
const ARTICULATION: &Articulation = &Articulation {
    tongued_shares: &[0.4],
    phrase_shares: &[0.4, 0.63, 1.0],
    tongued_start: Micros(500_000),
    tongued_crossfade: Micros(50_000),
    slur_limit: Micros(120_000),
    slur_crossfades: &[
        (Key::Cm1, Micros(20_000), Micros(30_000), Micros(20_000)),
        (Key::A4, Micros(50_000), Micros(40_000), Micros(40_000)),
    ],
    // parity: 61
    shortest_layer: Micros(1_500_000),
};

/// The bass clarinet's: the B♭ clarinet's crossfades from A3 instead of A4,
/// where its clarion register begins; not fitted, as no slurs of its own
/// were recorded.
const BASS: &Articulation = &Articulation {
    slur_crossfades: &[
        (Key::Cm1, Micros(20_000), Micros(30_000), Micros(20_000)),
        (Key::A3, Micros(50_000), Micros(40_000), Micros(40_000)),
    ],
    ..*ARTICULATION
};

/// How the clarinet `sound` says parts and joins notes.
pub(crate) fn articulation(sound: ClarinetSound) -> &'static Articulation {
    match sound {
        ClarinetSound::Only(ClarinetKind::Bass) => BASS,
        ClarinetSound::Blend | ClarinetSound::Only(ClarinetKind::BFlat) => ARTICULATION,
        #[cfg(test)]
        ClarinetSound::Tontreffer => ARTICULATION,
    }
}

/// Appends the run of `steps`, already checked, to `out` at `rate`, by the
/// kinds of clarinet `sound` says, its random parts drawn from `seed`;
/// returns how many samples it appended.
pub(crate) fn render(
    steps: &[Step],
    sound: ClarinetSound,
    seed: i64,
    rate: u32,
    scratch: &mut Scratch,
    out: &mut Vec<f32>,
) -> usize {
    run::render(
        steps,
        articulation(sound),
        rate,
        out,
        |hz| attack_at(hz, sound),
        |hz, length, share, start_only, samples| {
            // parity: 42
            render_note(
                hz, length, sound, share, start_only, seed, rate, scratch, samples,
            );
        },
    )
}

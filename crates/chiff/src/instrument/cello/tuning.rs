//! What the cello's recipe (`tuning/cello`) sees of the constants here.

use super::bow::*;
use super::hand::{CROSSED, HIGHEST as HIGHEST_FINGER, SPAN, THUMB};
use super::phrase::*;
use super::recorded;
use super::strings::VOICES;
use super::wood::{FINE, FINE_LEVEL, FINE_RINGS, FINES};
use super::{LONGEST_BOW, RELEASE, SHORT_REST, SLUR_LIMIT, TURN, attack_at};
use crate::plan::together::{BREAKS, BROKEN_DB, LATE, UNDER_DB};

/// The resonances of the wood as measured: of each its Hz, its quality, and
/// what it answers in phase with the string and a quarter of a period off.
pub fn modes() -> Vec<[f64; 4]> {
    let modes = recorded::MODES.iter();
    modes.map(|&(hz, q, a, b)| [hz, q, a, b]).collect()
}

/// Of each string, the lowest first: the levels of its harmonics and its
/// brightness, in dB.
pub fn strings() -> &'static [([f64; 16], [f64; 4]); 4] {
    &recorded::STRINGS
}

/// What was chosen by hand or by ear, by name; pairs one after another.
pub fn chosen() -> Vec<(&'static str, Vec<f64>)> {
    let pair = |(a, b): (f64, f64)| vec![a, b];
    let three = |(a, b, c): (f64, f64, f64)| vec![a, b, c];
    let pairs = |of: &[(f64, f64)]| of.iter().flat_map(|&(a, b)| [a, b]).collect();
    let ms = |us: i64| vec![us as f64 / 1000.0];
    let attack = |key: f64| attack_at(440.0 * ((key - 69.0) / 12.0).exp2()).0;
    vec![
        ("rings", VOICES.iter().map(|v| v.rings).collect()),
        ("hiss", VOICES.iter().map(|v| v.hiss).collect()),
        ("hiss_share", vec![HISS]),
        ("catch", pair(CATCH)),
        ("catches", vec![CATCHES]),
        ("scratch", pair(SCRATCH)),
        ("scratches", vec![SCRATCHES]),
        ("scratch_own", pair(SCRATCH_OWN)),
        ("scratches_own", vec![SCRATCHES_OWN]),
        ("scratch_before_own", vec![SCRATCH_BEFORE_OWN]),
        ("catch_own", vec![CATCH_OWN]),
        ("eased_own", vec![EASED_OWN]),
        ("scratch_before", vec![SCRATCH_BEFORE]),
        ("scratch_dulls", vec![SCRATCH_DULLS]),
        ("stays_on", vec![STAYS_ON]),
        ("brushes", vec![BRUSHES]),
        ("held_back", pair(HELD_BACK)),
        ("short_rest_ms", ms(SHORT_REST.0)),
        ("fine_hz", pair(FINE)),
        ("fines", vec![FINES]),
        ("fine_level", pair(FINE_LEVEL)),
        ("fine_rings", three(FINE_RINGS)),
        ("vibrato_cents", pair(VIBRATO)),
        ("vibrato_hz", vec![VIBRATO_RATE]),
        ("vibrato_own", pair(VIBRATO_OWN)),
        ("vibrato_uneven", three(VIBRATO_UNEVEN)),
        ("trembles", three(TREMBLES)),
        ("vibrato_after", vec![VIBRATO_AFTER]),
        ("vibrato_grows", vec![VIBRATO_GROWS]),
        ("vibrato_on", vec![VIBRATO_ON]),
        ("stray", three(STRAY)),
        ("flat", vec![FLAT]),
        ("uneven", three(UNEVEN)),
        ("swell", pair(SWELL)),
        ("bites", pair(BITES)),
        ("fullest", pair(FULLEST)),
        ("falls", vec![FALLS]),
        ("eased", pair(EASED)),
        ("eased_dulls", vec![EASED_DULLS]),
        ("own_level", vec![OWN_LEVEL]),
        ("led_strays", vec![LED_STRAYS]),
        ("phrase", pair(PHRASE)),
        ("ends", three(ENDS)),
        ("arcs", vec![ARCS]),
        ("climax", three(CLIMAX)),
        ("higher", vec![HIGHER]),
        ("grows", pair(GROWS)),
        ("rounds", three(ROUNDS)),
        ("fades", three(FADES)),
        ("leans", three(LEANS)),
        ("leans_below", vec![LEANS_BELOW]),
        (
            "detached",
            vec![DETACHED.0, DETACHED.1, REPEATED, AROUND as f64],
        ),
        ("detached_fades", pair(DETACHED_FADES)),
        ("has_time", vec![HAS_TIME]),
        ("bow_own", vec![BOW_OWN]),
        ("together", pair(TOGETHER)),
        ("pressed", vec![PRESSED]),
        (
            "attack_ms",
            [36.0, 69.0].map(|k| attack(k) as f64 / 1e3).to_vec(),
        ),
        ("turn", vec![TURN]),
        ("turns", vec![TURNS]),
        ("finger", vec![FINGER]),
        ("slur_limit_ms", ms(SLUR_LIMIT.0)),
        ("longest_bow_ms", ms(LONGEST_BOW.0)),
        ("release_ms", ms(RELEASE.0)),
        ("edge_hz", vec![EDGE]),
        ("edge_level", vec![EDGE_LEVEL]),
        ("edge_strays", vec![EDGE_STRAYS]),
        ("edge_own", vec![EDGE_OWN]),
        ("flares", pair(FLARES)),
        ("loose", vec![LOOSE, LOOSE_FROM]),
        ("stays", vec![STAYS]),
        ("loosens", pair(LOOSENS)),
        ("squeak", pairs(&SQUEAK)),
        ("wavers", pair(WAVERS)),
        ("comes", vec![COMES]),
        ("note_strength", vec![NOTE_STRENGTH]),
        ("under_db", vec![UNDER_DB]),
        ("calm", pair(CALM)),
        ("late_ms", ms(LATE.0)),
        ("breaks_ms", ms(BREAKS.0)),
        ("broken_db", vec![BROKEN_DB]),
        ("span", vec![SPAN.0, SPAN.1, THUMB]),
        ("highest_finger", vec![HIGHEST_FINGER]),
        ("crossed", vec![CROSSED]),
    ]
}

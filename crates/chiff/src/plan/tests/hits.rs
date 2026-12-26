//! Hits of the percussion.

use super::*;

/// Hits 100 ms apart ring over each other, each whole and as level 1's, at
/// its gain and the track's.
#[test]
fn places_hits_whole() {
    let accented = hit(100).strength(Strength::Accented).gain_db(-6.0);
    let events = vec![
        Event::Hit(hit(200)),
        Event::Hit(hit(0)),
        Event::Hit(accented),
    ];
    let track = Track::new(claves(), Style::Hits, events)
        .seed(3)
        .gain_db(-3.0);
    let (plan, out) = mixed(&track);
    let ids: Vec<_> = plan.clips().iter().map(|c| c.id().as_str()).collect();
    assert_eq!(
        ids,
        ["k1-claves-r1-48000-hit-s3", "k1-claves-r1-48000-hit-acc-s3"]
    );
    let placed: Vec<_> = plan
        .placements()
        .iter()
        .map(|p| (p.clip, p.at, p.count, p.fade_out))
        .collect();
    assert_eq!(
        placed,
        [
            (0, 0, 12_000, 0),
            (1, 4_800, 12_000, 0),
            (0, 9_600, 12_000, 0)
        ]
    );
    let mut sum = vec![0.0f64; 21_600];
    for (at, strength, gain) in [
        (0, Strength::Plain, 1.0),
        (4_800, Strength::Accented, from_db(-6.0)),
        (9_600, Strength::Plain, 1.0),
    ] {
        let alone = Hit::new(claves()).strength(strength).seed(3);
        let alone = Renderer::new(48_000)
            .unwrap()
            .render(&Sound::Hit(alone))
            .unwrap();
        for (out, x) in sum[at..].iter_mut().zip(alone.samples) {
            *out += f64::from(x) * (gain * from_db(-3.0));
        }
    }
    assert_eq!(out.len(), sum.len());
    assert!(
        out.iter()
            .zip(&sum)
            .all(|(a, b)| (f64::from(*a) - b).abs() < 1e-6)
    );
}

/// Each hit of the claves with a seed of its own is a clip of its own,
/// the metronome's are one; the track's fade-out cuts the last.
#[test]
fn varies_and_cuts_hits() {
    let clips = |instrument: Instrument| {
        let events = (0..4).map(|i| Event::Hit(hit(i * 500))).collect();
        let track = Track::new(instrument, Style::Hits, events).variation(Variation::PerSound);
        session().plan(&track).unwrap().clips().len()
    };
    assert_eq!(clips(claves()), 4);
    assert_eq!(clips(Instrument::Metronome(Metronome::default())), 1);
    let events = [1_900, 2_000].map(|at| Event::Hit(hit(at))).to_vec();
    let track = Track::new(claves(), Style::Hits, events).fade_out_at(ms(0));
    let plan = session().plan(&track).unwrap();
    let [last] = plan.placements() else {
        panic!("one hit before the end")
    };
    assert_eq!((last.at, last.count), (91_200, 4_800));
    assert_eq!(plan.clips()[0].samples(), 12_000);
}

#[test]
fn takes_hits_in_their_style_alone() {
    let refused = |instrument: Instrument, style: Style, event: Event| {
        session()
            .plan(&Track::new(instrument, style, vec![event]))
            .unwrap_err()
    };
    let struck = || Event::Hit(hit(0));
    for style in [
        Style::Single,
        Style::Melody,
        Style::Harmony(Lead::Highest),
        Style::Strums,
    ] {
        assert_eq!(
            refused(guitar(), style, struck()),
            Error::InvalidEvent { at: 0 }
        );
    }
    for event in [note(60, 0, 100), Event::Chord(chord(&[60], 0, 100))] {
        assert_eq!(
            refused(claves(), Style::Hits, event),
            Error::InvalidEvent { at: 0 }
        );
    }
    assert_eq!(
        refused(piano(), Style::Hits, struck()),
        Error::Unsupported {
            instrument: InstrumentKind::Piano,
            what: Capability::Hit
        }
    );
    assert_eq!(
        refused(claves(), Style::Hits, Event::Hit(hit(-1))),
        Error::InvalidStart {
            start: ms(-1),
            at: 0
        }
    );
    assert_eq!(
        refused(claves(), Style::Hits, Event::Hit(hit(0).gain_db(49.0))),
        Error::InvalidGain {
            gain_db: 49.0,
            at: Some(0)
        }
    );
}

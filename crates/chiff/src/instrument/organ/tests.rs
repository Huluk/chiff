use super::*;
use crate::error::{DataSet, Error};
use crate::instrument::Instrument;
use crate::instrument::{Capability, InstrumentKind};
use crate::renderer::Renderer;
use crate::sound::{Chord, Hit, Note, Onset, Run, Sound, Step};

#[test]
fn draws_stops_as_a_set() {
    use OrganStop::*;
    let drawn = Registration::new(&[Octave4, Principal8, Octave4]);
    assert_eq!(drawn, Registration::LIGHT);
    assert_eq!(Registration::default(), Registration::LIGHT);
    assert_eq!(
        drawn.with(Quint2_2_3).with(Superoctave2),
        Registration::BRIGHT
    );
    assert_eq!(
        Registration::PLENUM.without(MixtureIV),
        Registration::BRIGHT
    );
    assert!(Registration::SOFT.contains(Gedackt8) && !Registration::SOFT.contains(Principal8));
    assert_eq!(
        Registration::PLENUM.stops().collect::<Vec<_>>(),
        [Principal8, Octave4, Quint2_2_3, Superoctave2, MixtureIV]
    );
    assert!(Registration::new(&[]).is_empty() && !Registration::OBOE.is_empty());
}

#[test]
fn debugs_as_its_stops() {
    use OrganStop::*;
    let drawn = Registration::new(&[Octave4, Gedackt8]);
    assert_eq!(format!("{drawn:?}"), "Registration[Gedackt8, Octave4]");
    assert_eq!(format!("{:?}", Registration::new(&[])), "Registration[]");
}

#[test]
fn tells_each_stop_its_footage() {
    let footages: Vec<f64> = OrganStop::ALL.iter().map(|stop| stop.footage()).collect();
    assert_eq!(
        footages,
        [8.0, 8.0, 4.0, 8.0 / 3.0, 2.0, 4.0 / 3.0, 8.0, 8.0]
    );
    let reeds: Vec<OrganStop> = OrganStop::ALL
        .iter()
        .copied()
        .filter(|s| s.is_reed())
        .collect();
    assert_eq!(reeds, [OrganStop::Trumpet8, OrganStop::Oboe8]);
}

#[test]
fn needs_the_stops_first() {
    let mut renderer = Renderer::new(44_100).unwrap();
    let empty = Instrument::Organ(Organ::default().registration(Registration::new(&[])));
    let tongued = Onset::Tongued {
        attack_fraction: 0.5,
    };
    let sounds = [
        Sound::Note(Note::new(empty.clone(), f64::NAN, Micros(0))),
        Sound::Note(Note::new(empty.clone(), 440.0, Micros(1000)).onset(tongued)),
        Sound::Run(Run::new(empty.clone(), vec![Step::note(1.0, Micros(-1))])),
    ];
    for sound in sounds {
        assert_eq!(
            renderer.render(&sound),
            Err(Error::MissingData(DataSet::Organ))
        );
    }
    let unsupported = |what| {
        Err(Error::Unsupported {
            instrument: InstrumentKind::Organ,
            what,
        })
    };
    let chord = Chord::new(empty.clone(), vec![440.0], Micros(1000));
    assert_eq!(
        renderer.render(&Sound::Chord(chord)),
        unsupported(Capability::Chord)
    );
    assert_eq!(
        renderer.render(&Sound::Hit(Hit::new(empty))),
        unsupported(Capability::Hit)
    );
}

#[test]
fn keys_its_compass_by_the_nearest_note() {
    let hz = |note: f64| 440.0 * 2f64.powf((note - 69.0) / 12.0);
    assert!(in_compass(hz(28.5)) && in_compass(hz(96.49)));
    assert!(!in_compass(hz(28.49)) && !in_compass(hz(96.5)) && !in_compass(f64::NAN));
}

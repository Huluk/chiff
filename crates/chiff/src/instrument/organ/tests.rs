use super::*;
use crate::error::{DataSet, Error};
use crate::instrument::Instrument;
use crate::renderer::Renderer;
use crate::sound::{Chord, Hit, Note, Onset, Run, Sound, Step};
use crate::time::Micros;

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
    assert_eq!(Registration::FULL.without(Bourdon16), Registration::PLENUM);
    assert!(Registration::FLUTES.contains(Flute4) && !Registration::LIGHT.contains(Flute4));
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
        [
            8.0,
            8.0,
            4.0,
            8.0 / 3.0,
            2.0,
            4.0 / 3.0,
            8.0,
            8.0,
            16.0,
            4.0,
            8.0
        ]
    );
    let reeds: Vec<OrganStop> = OrganStop::ALL
        .iter()
        .copied()
        .filter(|s| s.is_reed())
        .collect();
    assert_eq!(
        reeds,
        [OrganStop::Trumpet8, OrganStop::Oboe8, OrganStop::Krummhorn8]
    );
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
        Sound::Chord(Chord::new(empty.clone(), vec![f64::NAN], Micros(0))),
        Sound::Hit(Hit::new(empty)),
    ];
    for sound in sounds {
        assert_eq!(
            renderer.render(&sound),
            Err(Error::MissingData(DataSet::Organ))
        );
    }
}

#[test]
fn reads_a_key_past_its_compass_at_the_edge_key() {
    let keyed = [0, 28, 29, 73, 96, 97, 255].map(|key| key_of(440.0, Some(key)));
    assert_eq!(keyed, [29.0, 29.0, 29.0, 73.0, 96.0, 96.0, 96.0]);
}

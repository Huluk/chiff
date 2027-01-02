//! A live instrument against the same notes rendered whole.

use crate::live::slurs::Slurs;
use crate::live::sounds::VOICES;
use crate::live::voice::Voice;
use crate::synth::loudness::MAX_PEAK;
use crate::time::sample_from;
use crate::{
    Capability, Cello, CelloTechnique, Clarinet, Error, Event, Flute, Guitar, Harp, Harpsichord,
    Instrument, InstrumentKind, Join, Live, LiveEvent, LiveNote, LivePlayer, Micros, Note, Piano,
    PianoPedal, Pitch, PlainTone, Session, Singer, Sound, Style, Track, TrackNote, TuningTable,
};

const RATE: u32 = 48_000;
const BLOCK: usize = 480;

/// The player gives a cell of 1 ms one cell late.
const DELAY: usize = 48;

fn piano() -> Instrument {
    Instrument::Piano(Piano::default())
}

fn live(instrument: &Instrument) -> (Live, LivePlayer) {
    Live::new(&Session::new(RATE).unwrap(), instrument).unwrap()
}

/// `blocks` blocks, all that is asked for rendered between them.
fn play(live: &Live, player: &mut LivePlayer, blocks: usize, out: &mut Vec<f32>) {
    for _ in 0..blocks {
        let mut block = [0.0; BLOCK];
        player.fill(&mut block);
        out.extend(block);
        answer(live);
    }
}

/// Renders what the player asked for, without the starts rendered ahead.
fn answer(live: &Live) {
    let ahead = live.sounds.order_len();
    live.sounds.skip_to(ahead);
    while live.render_next().unwrap() {}
}

fn whole(instrument: &Instrument, key: u8, held: usize) -> (Vec<f32>, usize) {
    let hz = 440.0 * 2f64.powf((f64::from(key) - 69.0) / 12.0);
    let length = crate::plan::shortest_of(held, RATE).unwrap();
    let note = Note::new(instrument.clone(), hz, length);
    let mut renderer = Session::new(RATE).unwrap().renderer();
    let sound = renderer.render(&Sound::Note(note)).unwrap();
    (sound.samples, sound.held)
}

/// Where `out`, from `from` on, first differs from `sound`.
fn differs(out: &[f32], sound: &[f32]) -> Option<usize> {
    out.iter()
        .zip(sound)
        .position(|(a, b)| (a - b).abs() > 1e-6)
}

#[test]
fn a_note_is_the_note_rendered_whole() {
    let instruments = [
        piano(),
        Instrument::Harp(Harp::default()),
        Instrument::Harpsichord(Harpsichord::default()),
        Instrument::Guitar(Guitar::default()),
        Instrument::Cello(Cello::default().technique(CelloTechnique::Pizzicato)),
    ];
    for instrument in instruments {
        for (key, blocks) in [(40, 20), (60, 90), (72, 450)] {
            let (live, mut player) = live(&instrument);
            player.play(LiveEvent::On(LiveNote::new(key)));
            let mut out = Vec::new();
            // The start is not there yet: asked for in this block.
            play(&live, &mut player, 1, &mut out);
            assert!(out.iter().all(|s| *s == 0.0));
            out.clear();
            play(&live, &mut player, blocks, &mut out);
            player.play(LiveEvent::Off(key));
            play(&live, &mut player, 250, &mut out);
            assert!(player.is_silent());
            let out = &out[DELAY..];

            // Asked for in the block after the key is up, rendered after that
            // block, and let go a block and 10 ms later.
            let start = live.sounds.start(live.sounds.struck(key, 0.0).unwrap());
            let silent = start.unwrap().iter().take_while(|s| **s == 0.0).count();
            let silent = silent - silent % DELAY;
            // A finger lies on the string first.
            let touched = matches!(
                instrument.kind(),
                InstrumentKind::Harp | InstrumentKind::PluckedCello
            );
            assert_eq!(silent > RATE as usize / 100, touched);
            let held = (blocks + 3) * BLOCK + silent;
            let (sound, at) = whole(&instrument, key, held);
            assert_eq!(at, held);
            let sound = &sound[silent..];
            assert_eq!(differs(out, sound), None, "{:?} {key}", instrument.kind());
            assert!(out[sound.len()..].iter().all(|s| *s == 0.0));
        }
    }
}

#[test]
fn a_key_sounds_at_once_at_the_nearest_emphasis_there_is() {
    let (live, mut player) = live(&piano());
    live.sounds.prepare(60);
    player.play(LiveEvent::On(LiveNote::new(60).emphasis(1.0)));
    let mut block = [0.0; BLOCK];
    player.fill(&mut block);
    assert!(block.iter().any(|s| *s != 0.0));
}

#[test]
fn strings_are_tuned_as_in_a_track() {
    let session = Session::new(RATE).unwrap().a4(415.0);
    let instrument = Instrument::Guitar(Guitar::default());
    let (live, _player) = Live::new(&session, &instrument).unwrap();
    // E2, an open string of the guitar.
    live.sounds.prepare(40);
    let start = live.sounds.start(live.sounds.struck(40, 0.0).unwrap());
    let start = start.unwrap();
    let hz = 415.0 * 2f64.powf((40.0 - 69.0) / 12.0);
    let note = |instrument| {
        let note = Note::new(instrument, hz, crate::Micros(1_000_000)).key(40);
        let mut renderer = session.renderer();
        renderer.render(&Sound::Note(note)).unwrap().samples
    };
    assert_eq!(
        differs(start, &note(session.strung(instrument.clone()))),
        None
    );
    assert!(differs(start, &note(instrument)).is_some());
}

#[test]
fn a_breath_a_pipe_and_a_tone_fade_out_at_once() {
    for instrument in [
        Instrument::PlainTone(PlainTone::default()),
        Instrument::Flute(Flute::default()),
        Instrument::Clarinet(Clarinet::default()),
    ] {
        let (live, mut player) = live(&instrument);
        let mut out = Vec::new();
        player.play(LiveEvent::On(LiveNote::new(72)));
        play(&live, &mut player, 1, &mut out);
        out.clear();
        play(&live, &mut player, 500, &mut out);
        player.play(LiveEvent::Off(72));
        play(&live, &mut player, 20, &mut out);
        assert!(player.is_silent());
        let (sound, _) = whole(&instrument, 72, 500 * BLOCK);
        assert_eq!(differs(&out[DELAY..500 * BLOCK], &sound), None);
        assert!(out[501 * BLOCK..].iter().any(|s| *s != 0.0));
        assert_eq!(out.last(), Some(&0.0));
    }
}

#[test]
fn a_long_note_goes_on_until_the_longest() {
    let (live, mut player) = live(&Instrument::Flute(Flute::default()));
    player.play(LiveEvent::On(LiveNote::new(72)));
    let mut out = Vec::new();
    play(&live, &mut player, 5_900, &mut out);
    for second in out[BLOCK * 10..].as_chunks::<{ RATE as usize / 10 }>().0 {
        assert!(second.iter().any(|s| s.abs() > 0.01));
    }
    play(&live, &mut player, 200, &mut out);
    assert!(player.is_silent());
}

#[test]
fn blocks_of_any_size_give_the_same() {
    let sounds: Vec<Vec<f32>> = [1, 7, 48, 333, 480]
        .into_iter()
        .map(|size| {
            let (live, mut player) = live(&piano());
            for key in [60, 64] {
                live.sounds.prepare(key);
            }
            player.play(LiveEvent::On(LiveNote::new(60)));
            player.play(LiveEvent::On(LiveNote::new(64).gain_db(-6.0)));
            let mut out = vec![0.0; 9_600];
            out.chunks_mut(size).for_each(|block| player.fill(block));
            out
        })
        .collect();
    assert!(sounds[0].iter().any(|s| *s != 0.0));
    assert!(sounds.iter().all(|s| *s == sounds[0]));
}

#[test]
fn the_pedal_holds_a_piano_and_nothing_else() {
    for (instrument, holds) in [(piano(), true), (Instrument::Harp(Harp::default()), false)] {
        let (live, mut player) = live(&instrument);
        let mut out = Vec::new();
        player.play(LiveEvent::Pedal(PianoPedal::DOWN));
        player.play(LiveEvent::On(LiveNote::new(60)));
        play(&live, &mut player, 20, &mut out);
        player.play(LiveEvent::Off(60));
        play(&live, &mut player, 100, &mut out);
        assert_eq!(player.is_silent(), !holds);
        player.play(LiveEvent::Pedal(PianoPedal::UP));
        play(&live, &mut player, 60, &mut out);
        assert!(player.is_silent());
    }
}

#[test]
fn all_can_be_let_go_and_silenced() {
    for (event, blocks) in [(LiveEvent::AllOff, 80), (LiveEvent::Silence, 2)] {
        let (live, mut player) = live(&piano());
        let mut out = Vec::new();
        for key in 50..70 {
            player.play(LiveEvent::On(LiveNote::new(key)));
        }
        play(&live, &mut player, 30, &mut out);
        assert!(!player.is_silent());
        player.play(event);
        play(&live, &mut player, blocks, &mut out);
        assert!(player.is_silent(), "{event:?}");
    }
}

#[test]
fn a_key_struck_again_and_again_neither_stacks_nor_runs_out() {
    let (live, mut player) = live(&piano());
    let mut out = Vec::new();
    for _ in 0..20 {
        for key in 0..=127 {
            player.play(LiveEvent::On(LiveNote::new(key)));
        }
        play(&live, &mut player, 1, &mut out);
        assert!(player.sounding() <= VOICES);
    }
    play(&live, &mut player, 20, &mut out);
    // One note for each key the piano has.
    assert!(player.sounding() <= 128);
    player.play(LiveEvent::AllOff);
    play(&live, &mut player, 300, &mut out);
    assert!(player.is_silent());
}

#[test]
fn the_peak_is_held() {
    let (live, mut player) = live(&piano());
    let mut out = Vec::new();
    for key in [48, 52, 55, 60, 64, 67, 72] {
        player.play(LiveEvent::On(
            LiveNote::new(key).gain_db(12.0).emphasis(1.0),
        ));
    }
    play(&live, &mut player, 60, &mut out);
    let peak = out.iter().fold(0f32, |peak, s| peak.max(s.abs()));
    assert!(f64::from(peak) <= MAX_PEAK + 1e-6, "{peak}");
    assert!(f64::from(peak) > MAX_PEAK - 0.05, "{peak}");
}

#[test]
fn a_release_that_is_late_starts_later() {
    let (live, mut player) = live(&piano());
    let mut out = Vec::new();
    player.play(LiveEvent::On(LiveNote::new(60)));
    play(&live, &mut player, 50, &mut out);
    player.play(LiveEvent::Off(60));
    // Nobody renders for 60 ms, then all is as ever.
    for _ in 0..6 {
        player.fill(&mut [0.0; BLOCK]);
    }
    play(&live, &mut player, 80, &mut out);
    assert!(player.is_silent());
}

#[test]
fn a_note_ends_though_nobody_renders() {
    let (live, mut player) = live(&piano());
    live.sounds.prepare(60);
    player.play(LiveEvent::On(LiveNote::new(60)));
    let mut out = vec![0.0; RATE as usize];
    out.chunks_mut(BLOCK).for_each(|block| player.fill(block));
    assert!(player.is_silent());
    // It fades out over the end of its start, without a click.
    let steps = out.windows(2).map(|two| (two[1] - two[0]).abs());
    assert!(steps.skip(14_000).all(|step| step < 0.05));
}

#[test]
fn a_gain_glides() {
    let (live, mut player) = live(&Instrument::PlainTone(PlainTone::default()));
    let mut out = Vec::new();
    player.play(LiveEvent::On(LiveNote::new(69)));
    play(&live, &mut player, 30, &mut out);
    player.play(LiveEvent::Gain(-20.0));
    play(&live, &mut player, 30, &mut out);
    let peak =
        |range: std::ops::Range<usize>| out[range].iter().fold(0f32, |peak, s| peak.max(s.abs()));
    let (before, after) = (peak(20 * BLOCK..29 * BLOCK), peak(40 * BLOCK..50 * BLOCK));
    assert!((after / before - 0.1).abs() < 1e-3, "{before} {after}");
}

#[test]
fn what_cannot_be_played_live_is_refused() {
    let session = Session::new(RATE).unwrap();
    let voice = Instrument::Voice(crate::Voice::new(Singer::female()));
    assert_eq!(
        Live::new(&session, &voice).err(),
        Some(Error::Unsupported {
            instrument: InstrumentKind::Voice,
            what: Capability::Live,
        })
    );
    assert_eq!(
        Live::new(&session.clone().a4(1.0), &piano()).err(),
        Some(Error::InvalidA4(1.0))
    );
    let flat = [f64::NAN; 12];
    let untuned = session.tuning(crate::Tuning::Table(TuningTable::twelve(flat)));
    assert!(Live::new(&untuned, &piano()).is_err());
}

#[test]
fn strange_events_do_nothing() {
    let (live, mut player) = live(&piano());
    for event in [
        LiveEvent::Off(60),
        LiveEvent::Off(255),
        LiveEvent::On(LiveNote::new(255)),
        LiveEvent::AllOff,
        LiveEvent::Silence,
        LiveEvent::Gain(f64::NAN),
    ] {
        player.play(event);
    }
    assert!(player.is_silent());
    player.play(LiveEvent::On(
        LiveNote::new(60).gain_db(f64::NAN).emphasis(f64::NAN),
    ));
    let mut out = Vec::new();
    play(&live, &mut player, 10, &mut out);
    assert!(out.iter().all(|s| s.is_finite()));
    assert!(out.iter().any(|s| *s != 0.0));
}

#[test]
fn the_keys_get_ready_on_several_threads() {
    let (live, _player) = live(&Instrument::PlainTone(PlainTone::default()));
    assert!(!live.ready());
    std::thread::scope(|scope| {
        for _ in 0..3 {
            scope.spawn(|| while live.render_next().unwrap() {});
        }
    });
    assert!(live.ready());
    assert_eq!(live.sounds.start_len(60), Some(19_200));
}

fn winds() -> [Instrument; 2] {
    [
        Instrument::Flute(Flute::default()),
        Instrument::Clarinet(Clarinet::default()),
    ]
}

const MS: usize = RATE as usize / 1000;

/// An instrument with the starts of `keys` rendered, what it asks for rendered each ms.
struct Hands {
    live: Live,
    player: LivePlayer,
    out: Vec<f32>,
}

impl Hands {
    fn on(instrument: &Instrument, keys: &[u8]) -> Hands {
        let (live, player) = live(instrument);
        keys.iter().for_each(|&key| live.sounds.prepare(key));
        Hands {
            live,
            player,
            out: Vec::new(),
        }
    }

    fn down(&mut self, key: u8) {
        self.player.play(LiveEvent::On(LiveNote::new(key)));
    }

    fn up(&mut self, key: u8) {
        self.player.play(LiveEvent::Off(key));
    }

    fn wait(&mut self, ms: usize) {
        for _ in 0..ms {
            let mut cell = [0.0; MS];
            self.player.fill(&mut cell);
            self.out.extend(cell);
            answer(&self.live);
        }
    }

    /// The note that sounds and does not end.
    fn voice(&self) -> &Voice {
        let voices = self.player.voices.iter().flatten();
        let mut voices = voices.filter(|voice| voice.token != 0 && !voice.is_ending());
        let voice = voices.next().expect("one sounds");
        assert!(voices.next().is_none());
        voice
    }

    fn key(&self) -> u8 {
        self.voice().struck.key
    }

    /// The most `self` goes from one sample to the next from `from` ms on.
    fn step(&self, from: usize) -> f32 {
        let steps = self.out[from * MS..].windows(2);
        steps.map(|two| (two[1] - two[0]).abs()).fold(0.0, f32::max)
    }
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |peak, s| peak.max(s.abs()))
}

#[test]
fn a_slur_is_that_of_a_track_from_the_key_on() {
    for instrument in winds() {
        for (from, to) in [(62, 64), (67, 72), (76, 74), (84, 86), (88, 81)] {
            let mut hands = Hands::on(&instrument, &[from, to]);
            hands.down(from);
            hands.wait(1_000);
            hands.down(to);
            hands.wait(700);
            hands.up(from);
            hands.wait(100);
            assert_eq!(hands.player.sounding(), 1);

            let hz = 440.0 * 2f64.powf((f64::from(to) - 69.0) / 12.0);
            let join = Slurs::of(&instrument).unwrap();
            let join = join.join(hz, Micros(1_000_000));
            let sooner = join.out_from.min(join.in_from);
            let render = |length: i64| {
                let note = |key, start, length| {
                    TrackNote::new(Pitch::Key(key), Micros(start), Micros(length))
                };
                let second = note(to, length, 1_500_000).join(Join::Slur);
                let events = vec![Event::Note(note(from, 0, length)), Event::Note(second)];
                let track = Track::new(instrument.clone(), Style::Melody, events);
                Session::new(RATE).unwrap().render(&track).unwrap()
            };
            // In the track the slur begins before its time: so much later that the
            // first note has sounded for whole ms by then.
            let sounded = |length: i64, lead_in: usize| {
                let begins = sample_from(Micros(length + sooner.0), RATE);
                begins as usize + lead_in
            };
            let lead_in = render(1_000_000).lead_in;
            let length = (1_000_000..).find(|&length| sounded(length, lead_in) % MS == 0);
            let sound = render(length.unwrap());

            let mut hands = Hands::on(&instrument, &[from, to]);
            hands.down(from);
            hands.wait(sounded(length.unwrap(), lead_in) / MS);
            hands.down(to);
            hands.wait(300);
            hands.up(from);
            hands.wait(200);
            assert_eq!(hands.player.sounding(), 1);
            let off = hands.out[DELAY..].iter().zip(&sound.samples);
            let off = off.map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(
                off < 2e-3 * peak(&hands.out),
                "{:?} {from} {to}: {off}",
                instrument.kind()
            );
        }
    }
}

#[test]
fn keys_struck_while_others_are_held_sound_one_at_a_time() {
    for instrument in winds() {
        let mut hands = Hands::on(&instrument, &[60, 64, 67]);
        let alone = |key| {
            let mut hands = Hands::on(&instrument, &[key]);
            hands.down(key);
            hands.wait(800);
            hands.step(0)
        };
        let plain = [60, 64, 67].map(alone).into_iter().fold(0.0, f32::max);
        // A trill: 67 tapped, slurred back to 64, the key struck before it.
        hands.down(60);
        hands.wait(300);
        hands.down(64);
        hands.wait(300);
        assert_eq!(hands.key(), 64);
        for _ in 0..4 {
            hands.down(67);
            hands.wait(60);
            assert_eq!(hands.key(), 67);
            hands.up(67);
            hands.wait(60);
            assert_eq!(hands.key(), 64);
        }
        // One let go that does not sound changes nothing.
        hands.up(60);
        hands.wait(200);
        assert_eq!((hands.key(), hands.player.sounding()), (64, 1));
        hands.up(64);
        hands.wait(100);
        assert!(hands.player.is_silent());
        // No click, and no gap, all along.
        assert!(hands.step(0) < 1.5 * plain, "{} {plain}", hands.step(0));
        for quarter in hands.out[200 * MS..1_200 * MS].chunks(20 * MS) {
            assert!(peak(quarter) > 0.2 * peak(&hands.out));
        }
    }
}

#[test]
fn a_key_is_slurred_to_up_to_15_ms_after_the_last() {
    for (gap, slurred) in [(0, true), (14, true), (30, false)] {
        for instrument in winds() {
            let mut hands = Hands::on(&instrument, &[60, 64]);
            hands.down(60);
            hands.wait(500);
            hands.up(60);
            hands.wait(gap);
            hands.down(64);
            hands.wait(2);
            assert_eq!(hands.voice().slurs_over().is_some(), slurred, "{gap}");
            // The same key is never slurred to.
            hands.wait(300);
            hands.down(64);
            hands.wait(2);
            assert_eq!(hands.voice().slurs_over(), None);
        }
    }
}

#[test]
fn keys_struck_nearly_together_start_anew_as_the_last() {
    for apart in [0, 10] {
        for instrument in winds() {
            let mut hands = Hands::on(&instrument, &[60, 64, 67]);
            for key in [60, 64, 67] {
                hands.down(key);
                hands.wait(apart);
            }
            hands.wait(300);
            assert_eq!((hands.key(), hands.player.sounding()), (67, 1));
            assert_eq!(hands.voice().slurs_over(), None);
        }
    }
}

#[test]
fn a_crossing_cut_short_by_the_next_key_goes_on() {
    for instrument in winds() {
        for apart in [1, 7, 33, 45] {
            let mut hands = Hands::on(&instrument, &[84, 86, 88]);
            hands.down(84);
            hands.wait(400);
            hands.down(86);
            hands.wait(apart);
            hands.down(88);
            hands.wait(300);
            assert_eq!((hands.key(), hands.player.sounding()), (88, 1));
            assert!(hands.voice().slurs_over().is_some());
            let held = peak(&hands.out[350 * MS..400 * MS]);
            assert!(peak(&hands.out[400 * MS..]) < 2.0 * held);
        }
    }
}

#[test]
fn slurs_can_be_left_out() {
    for instrument in winds() {
        let mut hands = Hands::on(&instrument, &[60, 64]);
        hands.player.play(LiveEvent::Slurs(false));
        hands.down(60);
        hands.wait(100);
        hands.down(64);
        hands.wait(100);
        assert_eq!(hands.player.sounding(), 2);
        // Said again it changes nothing; a change lets all go.
        hands.player.play(LiveEvent::Slurs(false));
        hands.wait(100);
        assert_eq!(hands.player.sounding(), 2);
        hands.player.play(LiveEvent::Slurs(true));
        hands.wait(100);
        assert!(hands.player.is_silent());
    }
    // The others do not slur live.
    let (live, mut player) = live(&piano());
    player.play(LiveEvent::Slurs(true));
    player.play(LiveEvent::On(LiveNote::new(60)));
    player.play(LiveEvent::On(LiveNote::new(64)));
    play(&live, &mut player, 5, &mut Vec::new());
    assert_eq!(player.sounding(), 2);
}

#[test]
fn a_note_fades_on_from_where_it_is_when_struck_again() {
    for instrument in winds() {
        for slurs in [true, false] {
            let mut hands = Hands::on(&instrument, &[60]);
            hands.player.play(LiveEvent::Slurs(slurs));
            hands.down(60);
            hands.wait(300);
            let held = hands.step(200);
            hands.up(60);
            hands.wait(40);
            hands.down(60);
            hands.wait(15);
            assert!(hands.step(300) <= 1.1 * held, "{} {held}", hands.step(300));
        }
    }
}

#[test]
fn a_note_slurred_to_lasts_on() {
    for instrument in winds() {
        let mut hands = Hands::on(&instrument, &[72, 96]);
        hands.down(72);
        hands.wait(200);
        hands.down(96);
        hands.wait(5_000);
        for tenth in hands.out[400 * MS..].chunks(100 * MS) {
            assert!(peak(tenth) > 0.01);
        }
    }
}

/// A guitar with its keys slurred.
fn slurring(keys: &[u8]) -> Hands {
    let mut hands = Hands::on(&Instrument::Guitar(Guitar::default()), keys);
    hands.player.play(LiveEvent::Slurs(true));
    hands
}

/// Each slur of a string, and a trill, sound as in a track whose notes start where
/// they do, whatever the fingers overlap.
#[test]
fn a_string_is_slurred_as_in_a_track() {
    // The ms each key goes down or up at.
    let down = |ms, key| (ms, key, true);
    let up = |ms, key| (ms, key, false);
    let trill = (0..48).map(|i| (500 + 90 * (i / 2) + 50 * (i % 2), 66, i % 2 == 0));
    let played: [Vec<(usize, u8, bool)>; 5] = [
        vec![down(0, 52), down(300, 54), up(900, 54), up(2_000, 52)],
        // Let go a little before and after the next is struck, in any order.
        vec![
            down(0, 64),
            down(200, 66),
            up(190, 64),
            down(400, 67),
            up(430, 66),
            up(1_500, 67),
        ],
        // A finger that only touches the string, before its slur is heard.
        vec![down(0, 64), down(300, 66), up(302, 66), up(900, 64)],
        // Held on into longer renders.
        vec![down(0, 65), down(1_000, 69), up(7_000, 69), up(13_000, 65)],
        [down(0, 64)].into_iter().chain(trill).collect(),
    ];
    for mut played in played {
        played.sort();
        let keys: Vec<u8> = played.iter().map(|event| event.1).collect();
        let mut hands = slurring(&keys);
        let mut notes = vec![(0, keys[0])];
        let end = played.last().unwrap().0.max(2_700);
        let mut slurs = 0;
        for ms in 0..=end {
            for &(_, key, down) in played.iter().filter(|event| event.0 == ms) {
                match down {
                    true => hands.down(key),
                    false => hands.up(key),
                }
            }
            hands.wait(1);
            let voices = hands.player.voices.iter().flatten();
            for (step, since) in voices.map(Voice::slurred_since) {
                if step > slurs {
                    slurs = step;
                    notes.push((since, hands.key()));
                }
            }
        }
        assert!(slurs as usize >= 2);

        // A track slurs as late after its note's start as its first pluck slips off,
        // and 16 samples at half the rate are for the way back to the whole.
        let late = crate::time::samples_for(Micros(8_000), RATE / 2) as usize;
        let at = |since: usize| match since {
            0 => Micros(0),
            _ => sample_start(since / 2 + 16 - late),
        };
        let starts: Vec<Micros> = notes.iter().map(|note| at(note.0)).collect();
        let last = Micros::from_millis(60_000);
        let ends = starts[1..].iter().copied().chain([last]);
        let events = notes.iter().zip(&starts).zip(ends).enumerate();
        let events = events.map(|(i, ((&(_, key), &start), end))| {
            let note = TrackNote::new(Pitch::Key(key), start, Micros(end.0 - start.0));
            let join = if i == 0 { Join::Auto } else { Join::Slur };
            Event::Note(note.join(join))
        });
        let guitar = Instrument::Guitar(Guitar::default());
        let track = Track::new(guitar, Style::Melody, events.collect());
        let sound = Session::new(RATE).unwrap().render(&track).unwrap();
        // Until the last key comes up, or the trill ends.
        let until = (played.last().unwrap().0 - 10) * MS;
        let track = sound.samples.iter();
        let off = hands.out[DELAY..until].iter().zip(track);
        let off = off.map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
        assert!(
            off < 1e-5 * peak(&hands.out),
            "{} notes: {off}",
            notes.len()
        );
    }
}

/// The first microsecond of `sample` at half the rate.
fn sample_start(sample: usize) -> Micros {
    let about = sample as i64 * 1_000_000 / i64::from(RATE / 2);
    let counts = |micros: &i64| crate::time::samples_for(Micros(*micros), RATE / 2) as usize;
    let first = (about - 30..about + 60).find(|micros| counts(micros) == sample);
    Micros(first.unwrap())
}

#[test]
fn a_guitar_slurs_only_while_asked_to_and_in_reach() {
    let sounding = |slurs, keys: &[u8]| {
        let mut hands = Hands::on(&Instrument::Guitar(Guitar::default()), keys);
        hands.player.play(LiveEvent::Slurs(slurs));
        for &key in keys {
            hands.down(key);
            hands.wait(100);
        }
        hands.player.sounding()
    };
    assert_eq!(sounding(true, &[64, 66]), 1);
    assert_eq!(sounding(false, &[64, 66]), 2);
    assert_eq!(sounding(true, &[64, 68, 65]), 1);
    // Out of a hand's reach, and below the open string that sounds.
    assert_eq!(sounding(true, &[64, 69]), 2);
    assert_eq!(sounding(true, &[64, 62]), 2);
    assert_eq!(sounding(true, &[66, 64]), 1);
    // To the nearer of two strings.
    let mut hands = slurring(&[52, 64, 66]);
    hands.down(52);
    hands.down(64);
    hands.wait(100);
    hands.down(66);
    hands.wait(100);
    let keys = |hands: &Hands| -> Vec<u8> {
        let voices = hands.player.voices.iter().flatten();
        let held = voices.filter(|voice| voice.is_held());
        held.map(|voice| voice.struck.key).collect()
    };
    assert_eq!(keys(&hands), [52, 66]);
    // Without slurs again what sounds goes on, and its keys act as before.
    hands.player.play(LiveEvent::Slurs(false));
    hands.wait(50);
    assert_eq!(keys(&hands), [52, 66]);
    hands.up(66);
    hands.wait(50);
    assert_eq!(keys(&hands), [52, 64]);
    hands.up(64);
    hands.up(52);
    hands.wait(600);
    assert!(hands.player.is_silent());
}

#[test]
fn a_string_is_plucked_anew_where_it_is_not_slurred() {
    // The same key again, struck while another is held below it.
    let mut hands = slurring(&[64, 66]);
    hands.down(64);
    hands.wait(200);
    hands.down(66);
    hands.wait(200);
    hands.down(66);
    hands.wait(200);
    assert_eq!(hands.voice().slurred_since().0, 0);
    hands.up(66);
    hands.wait(200);
    assert_eq!((hands.key(), hands.voice().slurred_since().0), (64, 1));
    // Keys struck together are a chord.
    let mut hands = slurring(&[64, 66]);
    hands.down(64);
    hands.wait(10);
    hands.down(66);
    hands.wait(200);
    assert_eq!(hands.player.sounding(), 2);
    // 14 ms after the last came up it still slurs, and 20 no longer.
    for (gap, slurs) in [(14, 1), (20, 0)] {
        let mut hands = slurring(&[64, 66]);
        hands.down(64);
        hands.wait(300);
        hands.up(64);
        hands.wait(gap);
        hands.down(66);
        hands.wait(600);
        assert_eq!(hands.key(), 66);
        assert_eq!(hands.voice().slurred_since().0, slurs, "{gap}");
    }
}

/// Where nobody renders in time the key is plucked, from what is rendered ahead.
#[test]
fn a_slur_that_is_late_is_a_pluck() {
    let mut hands = slurring(&[64, 66]);
    hands.down(64);
    hands.wait(200);
    hands.down(66);
    let mut block = [0.0; BLOCK];
    for _ in 0..7 {
        hands.player.fill(&mut block);
    }
    assert_eq!(hands.player.sounding(), 2);
    // What was asked for is rendered after all, and left out.
    hands.wait(300);
    assert_eq!((hands.key(), hands.voice().slurred_since().0), (66, 0));
    hands.up(66);
    hands.wait(200);
    assert_eq!((hands.key(), hands.voice().slurred_since().0), (64, 1));
    // Let go before it is plucked, it ends.
    hands.down(66);
    hands.up(66);
    hands.up(64);
    for _ in 0..7 {
        hands.player.fill(&mut block);
    }
    hands.wait(1_000);
    assert!(hands.player.is_silent());
}

/// A slur rendered after it was due goes on from where it should be by then, without
/// a click.
#[test]
fn a_slur_a_little_late_is_caught_up_with() {
    let mut hands = slurring(&[64, 66]);
    hands.down(64);
    hands.wait(300);
    let held = hands.step(200);
    hands.down(66);
    let mut block = [0.0; BLOCK];
    for _ in 0..4 {
        hands.player.fill(&mut block);
        hands.out.extend(block);
    }
    hands.wait(300);
    assert_eq!((hands.key(), hands.voice().slurred_since().0), (66, 1));
    assert!(hands.step(200) < 2.0 * held);
}

#[test]
fn each_key_of_a_string_keeps_its_gain() {
    let mut hands = slurring(&[64, 66]);
    hands.down(64);
    hands.wait(300);
    let note = LiveNote::new(66).gain_db(-40.0);
    hands.player.play(LiveEvent::On(note));
    hands.wait(200);
    hands.up(66);
    hands.wait(200);
    let level = |ms: usize| peak(&hands.out[ms * MS..][..100 * MS]);
    assert!(level(380) < 0.05 * level(150));
    assert!(level(600) > 0.2 * level(150));
}

/// Whatever is struck and let go, rendered in time or not, no string sounds on
/// without a key, and none jumps.
#[test]
fn no_string_is_left_sounding() {
    let keys: Vec<u8> = (57..69).collect();
    for seed in 1..=6 {
        let mut random = crate::random::Random::new(seed);
        let mut below = |count: f64| (random.next_double() * count) as usize;
        let mut hands = slurring(&keys);
        let mut down = Vec::new();
        for _ in 0..250 {
            let key = keys[below(12.0)];
            match down.iter().position(|held| *held == key) {
                Some(at) => {
                    down.remove(at);
                    hands.up(key);
                }
                None if down.len() < 4 => {
                    down.push(key);
                    hands.down(key);
                }
                None => hands.up(down.remove(0)),
            }
            if below(20.0) == 0 {
                let on = below(3.0) > 0;
                hands.player.play(LiveEvent::Slurs(on));
            }
            for _ in 0..[2, 7, 40, 90][below(4.0)] {
                let mut cell = [0.0; MS];
                hands.player.fill(&mut cell);
                hands.out.extend(cell);
                if below(25.0) > 0 {
                    answer(&hands.live);
                }
            }
        }
        for key in down {
            hands.up(key);
        }
        hands.wait(1_000);
        assert!(hands.player.is_silent(), "{seed}");
        assert!(hands.out.iter().all(|sample| sample.is_finite()));
        assert!(hands.step(0) < 0.3 * peak(&hands.out), "{seed}");
    }
}

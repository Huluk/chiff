//! What a keyboard sends, as events and as sound.

use chiff::improvise::emphasis_for;
use chiff::{
    Guitar, Harpsichord, Instrument, Live, LiveEvent, LiveNote, Piano, PianoPedal, PlainTone,
    Session,
};
use chiff_midi::LiveInput;

fn piano() -> Instrument {
    Instrument::Piano(Piano::default())
}

fn events(input: &mut LiveInput, bytes: &[u8]) -> Vec<LiveEvent> {
    let mut events = Vec::new();
    input.read(bytes, |event| events.push(event));
    events
}

fn read(bytes: &[u8]) -> Vec<LiveEvent> {
    events(&mut LiveInput::new(&piano()), bytes)
}

fn on(key: u8) -> LiveEvent {
    LiveEvent::On(LiveNote::new(key))
}

#[test]
fn keys_go_down_and_up() {
    // Off by its own message, and by a velocity of 0.
    let bytes = [0x90, 60, 80, 0x80, 60, 64, 0x91, 62, 80, 0x91, 62, 0];
    let off = LiveEvent::Off;
    assert_eq!(read(&bytes), [on(60), off(60), on(62), off(62)]);
}

#[test]
fn a_velocity_is_as_loud_as_in_a_file() {
    let struck = |instrument, velocity| {
        let mut input = LiveInput::new(&instrument);
        match events(&mut input, &[0x90, 60, velocity])[..] {
            [LiveEvent::On(note)] => (note.gain_db, note.emphasis),
            ref other => panic!("{other:?}"),
        }
    };
    let loud = 40.0 * (127.0f64 / 80.0).log10();
    assert_eq!(struck(piano(), 127), (loud, emphasis_for(loud)));
    let plain = Instrument::PlainTone(PlainTone::default());
    assert_eq!(struck(plain, 127), (loud, 0.0));
    let harpsichord = Instrument::Harpsichord(Harpsichord::default());
    assert_eq!(struck(harpsichord, 127), (0.0, 0.0));
}

#[test]
fn a_status_may_be_left_out_and_messages_cut() {
    let mut input = LiveInput::new(&piano());
    let bytes = [0x90, 60, 80, 64, 80, 60, 0];
    let mut whole = Vec::new();
    for byte in bytes {
        whole.extend(events(&mut input, &[byte]));
    }
    assert_eq!(whole, [on(60), on(64), LiveEvent::Off(60)]);
}

#[test]
fn the_clock_and_other_messages_are_left_out() {
    let clock_within = [0x90, 0xf8, 60, 0xfe, 80];
    assert_eq!(read(&clock_within), [on(60)]);
    // A maker's own, its data not taken for keys.
    assert_eq!(read(&[0x90, 0xf0, 60, 80, 0xf7, 60, 80]), []);
    // Program, pressure on the channel and on a key, the wheel.
    let others = [
        0xc0, 5, 0xd0, 60, 70, 0xa0, 60, 80, 0xe0, 0, 64, 0x90, 60, 80,
    ];
    assert_eq!(read(&others), [on(60)]);
    // Data before any message.
    assert_eq!(read(&[60, 80, 0x90, 60, 80]), [on(60)]);
}

#[test]
fn controllers_act_at_once() {
    use LiveEvent::{AllOff, Gain, Pedal, Silence, Slurs};
    assert_eq!(
        read(&[0xb0, 64, 64, 64, 63, 120, 0, 123, 0, 1, 90]),
        [
            Pedal(PianoPedal::DOWN),
            Pedal(PianoPedal::UP),
            Silence,
            AllOff
        ]
    );
    // One note at a time, and several.
    assert_eq!(
        read(&[0xb0, 126, 1, 127, 0]),
        [AllOff, Slurs(true), AllOff, Slurs(false)]
    );
    let half = 40.0 * (50.0f64 / 100.0).log10();
    assert_eq!(
        read(&[0xb0, 7, 50, 11, 0, 121, 0]),
        [
            Gain(half),
            Gain(half - 120.0),
            Gain(half),
            Pedal(PianoPedal::UP)
        ]
    );
}

#[test]
fn either_pedal_slurs_a_guitar() {
    use LiveEvent::{AllOff, Gain, Slurs};
    let mut input = LiveInput::new(&Instrument::Guitar(Guitar::default()));
    let bytes = [0xb0, 64, 127, 68, 127, 64, 0, 68, 0];
    let slurs = [true, true, true, false].map(Slurs);
    assert_eq!(events(&mut input, &bytes), slurs);
    // The modes leave them alone; all controllers anew lift both.
    let bytes = [0xb0, 68, 64, 126, 1, 127, 0, 121, 0];
    let then = [Slurs(true), AllOff, AllOff, Gain(0.0), Slurs(false)];
    assert_eq!(events(&mut input, &bytes), then);
}

#[test]
fn one_channel_alone_can_be_read() {
    let mut input = LiveInput::new(&piano()).channel(3);
    let bytes = [0x90, 60, 80, 0x93, 62, 80];
    assert_eq!(events(&mut input, &bytes), [on(62)]);
}

#[test]
fn a_gain_is_added_to_the_velocity() {
    let mut input = LiveInput::new(&piano()).gain_db(-9.0);
    let quieter = LiveEvent::On(LiveNote::new(60).gain_db(-9.0));
    assert_eq!(events(&mut input, &[0x90, 60, 80]), [quieter]);
}

#[test]
fn a_keyboard_is_heard() {
    let instrument = piano();
    let session = Session::new(48_000).unwrap();
    let (live, mut player) = Live::new(&session, &instrument).unwrap();
    while !live.ready() {
        live.render_next().unwrap();
    }
    let mut input = LiveInput::new(&instrument);
    let mut block = [0.0; 480];
    input.read(&[0x90, 60, 100], |event| player.play(event));
    player.fill(&mut block);
    assert!(block.iter().any(|sample| *sample != 0.0));
    input.read(&[0x80, 60, 0], |event| player.play(event));
    for _ in 0..100 {
        player.fill(&mut block);
        live.render_next().unwrap();
    }
    assert!(player.is_silent());
}

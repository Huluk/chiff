//! The arrangement through C: notes written for a track, returned as JSON, in the
//! shape of a track's events, its ornaments, chords, a key and strums for a tune, and the
//! keys to play chords on. Nothing is planned or rendered.

use std::ffi::{c_char, c_int};

use crate::session::{ChiffErrorPlace, UNKNOWN, guarded_at, text};
use crate::written::{free, put};
use crate::{CHIFF_ERROR_NULL_ARGUMENT, CHIFF_OK, Failure, fail};

/// Writes a left hand under the track `json` describes, as `left_hand` says,
/// and puts its notes into `out`: a JSON array of events, in order of start,
/// then of pitch; empty without a note or a chord in its bars.
///
/// # Safety
///
/// - `json` and `left_hand` are null or point to NUL-terminated strings that
///   stay unchanged during the call.
/// - `out` is null or points to a `char *` writable during the call; `place`
///   is null or points to a writable `ChiffErrorPlace`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_arrange_left_hand(
    json: *const c_char,
    left_hand: *const c_char,
    out: *mut *mut c_char,
    place: *mut ChiffErrorPlace,
) -> c_int {
    // SAFETY: the contract above is `written`'s.
    unsafe {
        written(
            (json, left_hand, "left_hand"),
            chiff_json::left_hand_json,
            out,
            place,
        )
    }
}

/// Writes notes for the right hand under the melody of the track `json`
/// describes, as `right_hand` says, and puts them into `out`, as
/// [`chiff_arrange_left_hand`] does.
///
/// # Safety
///
/// As [`chiff_arrange_left_hand`], with `right_hand` for `left_hand`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_arrange_right_hand(
    json: *const c_char,
    right_hand: *const c_char,
    out: *mut *mut c_char,
    place: *mut ChiffErrorPlace,
) -> c_int {
    // SAFETY: the contract above is `written`'s.
    unsafe {
        written(
            (json, right_hand, "right_hand"),
            chiff_json::right_hand_json,
            out,
            place,
        )
    }
}

/// Writes the notes with which a guitar accompanies the tune of the track `json`
/// describes, as `fingerstyle` says, and puts them into `out`, as
/// [`chiff_arrange_left_hand`] does.
///
/// # Safety
///
/// As [`chiff_arrange_left_hand`], with `fingerstyle` for `left_hand`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_arrange_fingerstyle(
    json: *const c_char,
    fingerstyle: *const c_char,
    out: *mut *mut c_char,
    place: *mut ChiffErrorPlace,
) -> c_int {
    // SAFETY: the contract above is `written`'s.
    unsafe {
        written(
            (json, fingerstyle, "fingerstyle"),
            chiff_json::fingerstyle_json,
            out,
            place,
        )
    }
}

/// Puts the ornaments the track `json` describes is played with into `out`: a
/// JSON array of places of events and ornaments, the shape of its `given` ones;
/// empty without any.
///
/// # Safety
///
/// - `json` is null or points to a NUL-terminated string that stays unchanged
///   during the call.
/// - `out` is null or points to a `char *` writable during the call; `place`
///   is null or points to a writable `ChiffErrorPlace`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_arrange_ornaments(
    json: *const c_char,
    out: *mut *mut c_char,
    place: *mut ChiffErrorPlace,
) -> c_int {
    // SAFETY: by the contract above.
    unsafe {
        put_at(out, place, || {
            chiff_json::ornaments_json(text(json, "json")?)
        })
    }
}

/// Finds chords for the tune `tune` describes and puts them into `out`: a JSON
/// array of ticks and chords; empty for a tune without notes.
///
/// # Safety
///
/// - `tune` is null or points to a NUL-terminated string that stays unchanged
///   during the call.
/// - `out` is null or points to a `char *` writable during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_arrange_chords(tune: *const c_char, out: *mut *mut c_char) -> c_int {
    let mut wrong = UNKNOWN;
    // SAFETY: by the contract above.
    unsafe {
        put(out, &mut wrong, || {
            chiff_json::chords_json(text(tune, "tune")?)
        })
    }
}

/// Guesses the key of the tune `tune` describes and puts it into `out`, as JSON
/// in the shape of its `key`; `null` for a tune without notes.
///
/// # Safety
///
/// As [`chiff_arrange_chords`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_arrange_key(tune: *const c_char, out: *mut *mut c_char) -> c_int {
    let mut wrong = UNKNOWN;
    // SAFETY: by the contract above.
    unsafe {
        put(out, &mut wrong, || {
            chiff_json::key_json(text(tune, "tune")?)
        })
    }
}

/// Finds the keys to play each of the chords `chords` describes on and puts them into
/// `out`: a JSON array of arrays of MIDI keys; empty without any.
///
/// # Safety
///
/// As [`chiff_arrange_chords`], with `chords` for `tune`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_arrange_voicings(
    chords: *const c_char,
    out: *mut *mut c_char,
) -> c_int {
    let mut wrong = UNKNOWN;
    // SAFETY: by the contract above.
    unsafe {
        put(out, &mut wrong, || {
            chiff_json::voicings_json(text(chords, "chords")?)
        })
    }
}

/// Has a guitar strum the tune `tune` describes as `strumming` says, by its chords,
/// and puts the strums into `out`: a JSON array in order; empty without notes or
/// chords.
///
/// # Safety
///
/// As [`chiff_arrange_chords`], with `strumming` as `tune`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_arrange_strums(
    tune: *const c_char,
    strumming: *const c_char,
    out: *mut *mut c_char,
) -> c_int {
    let mut wrong = UNKNOWN;
    // SAFETY: by the contract above.
    unsafe {
        put(out, &mut wrong, || {
            chiff_json::strums_json(text(tune, "tune")?, text(strumming, "strumming")?)
        })
    }
}

/// Puts the keys a guitar plays the chord `grip` describes with into `out`: a JSON
/// array, rising.
///
/// # Safety
///
/// As [`chiff_arrange_chords`], with `grip` for `tune`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_arrange_grip(grip: *const c_char, out: *mut *mut c_char) -> c_int {
    let mut wrong = UNKNOWN;
    // SAFETY: by the contract above.
    unsafe {
        put(out, &mut wrong, || {
            chiff_json::grip_json(text(grip, "grip")?)
        })
    }
}

/// Finds the first bar line of the tune `tune` describes and puts its tick into
/// `out`, 0 on failure.
///
/// # Safety
///
/// - `tune` is null or points to a NUL-terminated string that stays unchanged
///   during the call.
/// - `out` is null or points to an `int64_t` writable during the call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_arrange_downbeat(tune: *const c_char, out: *mut i64) -> c_int {
    if out.is_null() {
        return fail(CHIFF_ERROR_NULL_ARGUMENT, "out is NULL".into());
    }
    let mut wrong = UNKNOWN;
    let found = guarded_at(&mut wrong, || {
        // SAFETY: by the contract above.
        chiff_json::downbeat(unsafe { text(tune, "tune") }?)
    });
    let (downbeat, code) = match found {
        Ok(downbeat) => (downbeat, CHIFF_OK),
        Err(code) => (0, code),
    };
    // SAFETY: not null and writable, by the contract above.
    unsafe { out.write(downbeat) };
    code
}

/// Puts into `out` what `write` makes of a track and of the hand asked for,
/// the argument of the name given.
///
/// # Safety
///
/// As [`chiff_arrange_left_hand`], with `hand` for `left_hand`.
unsafe fn written(
    (json, hand, name): (*const c_char, *const c_char, &str),
    write: fn(&str, &str) -> Result<String, Failure>,
    out: *mut *mut c_char,
    place: *mut ChiffErrorPlace,
) -> c_int {
    // SAFETY: by the contract above.
    unsafe { put_at(out, place, || write(text(json, "json")?, text(hand, name)?)) }
}

/// [`put`], and where an error lies into `place`.
///
/// # Safety
///
/// `out` is null or points to a `char *` writable during the call; `place` is
/// null or points to a writable `ChiffErrorPlace`.
unsafe fn put_at(
    out: *mut *mut c_char,
    place: *mut ChiffErrorPlace,
    write: impl FnOnce() -> Result<String, Failure>,
) -> c_int {
    let mut wrong = UNKNOWN;
    // SAFETY: by the contract above.
    let code = unsafe { put(out, &mut wrong, write) };
    if !place.is_null() {
        // SAFETY: not null and writable, by the contract above.
        unsafe { place.write(wrong) };
    }
    code
}

/// Frees what a `chiff_arrange_...` function put into its `out`; nothing for
/// null.
///
/// # Safety
///
/// `notes` is null or what such a function put there, unchanged and not freed
/// since.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn chiff_arrange_free(notes: *mut c_char) {
    // SAFETY: the contract above is `free`'s.
    unsafe { free(notes) }
}

#[cfg(test)]
mod tests {
    use std::ffi::{CStr, CString};
    use std::ptr;

    use chiff::arrange::{
        Bars, Chord, ChordKind, Figure, Harmony, Key, Mode, RightFigure, left_hand, right_hand,
        track_chords,
    };
    use chiff::{Event, Micros, Pitch, Track, TrackNote};
    use serde_json::{Value, json};

    use super::*;
    use crate::tests::last_error;
    use crate::{CHIFF_ERROR_BAD_JSON, CHIFF_ERROR_INVALID_HAND, CHIFF_ERROR_INVALID_KEY};

    /// Two bars of 4/4 in C major.
    const GOOD: &str =
        r#"{"bars": [0, 4000000], "beats": 4, "key": {"tonic": 0, "mode": "major"}}"#;

    /// Two bars of 4/4, for `instrument`, with `more` fields.
    fn melody(instrument: &str, more: &str) -> String {
        format!(
            r#"{{"instrument": {{"{instrument}": {{}}}}, "style": "melody"{more}, "events": [
                {{"note": {{"pitch": {{"key": 77}}, "start": 0, "length": 1000000}}}},
                {{"note": {{"pitch": {{"key": 74}}, "start": 1000000, "length": 1000000}}}},
                {{"note": {{"pitch": {{"key": 76}}, "start": 2000000, "length": 2000000}}}}]}}"#
        )
    }

    fn c(text: &str) -> CString {
        CString::new(text).unwrap()
    }

    type Arrange = unsafe extern "C" fn(
        *const c_char,
        *const c_char,
        *mut *mut c_char,
        *mut ChiffErrorPlace,
    ) -> c_int;

    fn call(arrange: Arrange, json: &str, hand: &str) -> (c_int, Option<String>, ChiffErrorPlace) {
        let mut out = ptr::dangling_mut();
        let mut place = ChiffErrorPlace { track: 3, event: 3 };
        // SAFETY: C strings and locals; what is put out is freed once.
        unsafe {
            let (json, hand) = (c(json), c(hand));
            let code = arrange(json.as_ptr(), hand.as_ptr(), &mut out, &mut place);
            let notes = (!out.is_null()).then(|| CStr::from_ptr(out).to_str().unwrap().to_owned());
            chiff_arrange_free(out);
            (code, notes, place)
        }
    }

    fn written_by(arrange: Arrange, json: &str, hand: &str) -> String {
        let (code, notes, place) = call(arrange, json, hand);
        assert_eq!((code, place), (CHIFF_OK, UNKNOWN), "{}", last_error());
        notes.unwrap()
    }

    fn written(json: &str, left_hand: &str) -> String {
        written_by(chiff_arrange_left_hand, json, left_hand)
    }

    /// The notes `left_hand` adds in Rust, by start and pitch.
    fn expected(track: Track, bars: &Bars, figure: Figure, given: &Harmony) -> Value {
        let len = track.events.len();
        let events = left_hand(track, bars, figure, given).unwrap().events;
        let mut notes: Vec<(i64, u8, i64, f64)> = events[len..]
            .iter()
            .map(|event| match event {
                Event::Note(TrackNote {
                    pitch: Pitch::Key(key),
                    start,
                    length,
                    gain_db,
                    ..
                }) => (start.0, *key, length.0, *gain_db),
                other => panic!("{other:?}"),
            })
            .collect();
        notes.sort_by_key(|n| (n.0, n.1));
        let event = |(start, key, length, gain_db)| {
            json!({"note": {"pitch": {"key": key}, "start": start, "length": length,
                "gain_db": gain_db, "hand": "lower"}})
        };
        notes.into_iter().map(event).collect()
    }

    #[test]
    fn writes_a_left_hand_as_the_rust_api() {
        let bars = Bars::new([0, 2_000_000, 4_000_000].map(Micros).to_vec(), 4);
        let kinds = [
            ("major", ChordKind::Major),
            ("minor", ChordKind::Minor),
            ("7", ChordKind::Seventh),
            ("m7", ChordKind::MinorSeventh),
            ("maj7", ChordKind::MajorSeventh),
            ("dim", ChordKind::Diminished),
            ("6", ChordKind::Sixth),
            ("m6", ChordKind::MinorSixth),
            ("m7b5", ChordKind::HalfDiminished),
            ("7b5", ChordKind::SeventhFlatFive),
            ("sus2", ChordKind::SuspendedSecond),
            ("sus4", ChordKind::SuspendedFourth),
            ("add9", ChordKind::AddedNinth),
            ("aug", ChordKind::Augmented),
            ("dim7", ChordKind::DiminishedSeventh),
            ("9", ChordKind::Ninth),
            ("m9", ChordKind::MinorNinth),
            ("maj9", ChordKind::MajorNinth),
        ];
        let modes = [
            ("major", Mode::Major),
            ("minor", Mode::Minor),
            ("dorian", Mode::Dorian),
            ("mixolydian", Mode::Mixolydian),
        ];
        for instrument in ["piano", "organ", "harp", "harpsichord"] {
            let json = melody(instrument, "");
            let track = || chiff_json::track(&json).unwrap();
            let usual = Figure::usual(&track().instrument);
            let check = |more: &str, figure, given: &Harmony| {
                let request = format!(r#"{{"bars": [0, 2000000, 4000000], "beats": 4{more}}}"#);
                let notes = written(&json, &request);
                let got: Value = serde_json::from_str(&notes).unwrap();
                assert_eq!(got, expected(track(), &bars, figure, given), "{more}");
                notes
            };
            for (name, mode) in modes {
                let key = Key::new(2, mode);
                let given = Harmony::new(key, track_chords(&track(), &bars, key).unwrap());
                let key = format!(r#", "key": {{"tonic": 2, "mode": "{name}"}}"#);
                assert_ne!(check(&key, usual, &given), "[]");
                let broken = format!(r#"{key}, "figure": "broken", "chords": null"#);
                check(&broken, Figure::Broken, &given);
                for (name, kind) in kinds {
                    let chord = (Micros(1_000_000), Chord::new(11, kind));
                    let given = Harmony::new(given.key, vec![chord]);
                    let chords =
                        format!(r#", "chords": [[1000000, {{"root": 11, "kind": "{name}"}}]]"#);
                    let notes = check(&format!("{key}{chords}"), usual, &given);
                    assert!(notes.contains(r#""start":1000000,"#), "{notes}");
                }
            }
        }
    }

    /// Added to the melody in a harmony, the notes are the left hand a track
    /// asks for.
    #[test]
    fn writes_the_left_hand_a_track_asks_for() {
        let request = r#"{"bars": [0, 2000000, 4000000], "beats": 4, "figure": "held",
            "key": {"tonic": 2, "mode": "dorian"},
            "chords": [[0, {"root": 2, "kind": "m7"}], [2000000, {"root": 0, "kind": "6"}]]}"#;
        let asked = melody(
            "piano",
            &format!(r#", "left_hand": {{"improvised": {request}}}"#),
        );
        let asked = chiff_json::track(&asked).unwrap();
        let plain = melody("piano", "");
        let mut both: Value = serde_json::from_str(&plain).unwrap();
        both["style"] = json!({"harmony": {"lead": "highest"}});
        let notes: Value = serde_json::from_str(&written(&plain, request)).unwrap();
        let events = both["events"].as_array_mut().unwrap();
        events.extend(notes.as_array().unwrap().iter().cloned());
        assert_eq!(chiff_json::track(&both.to_string()).unwrap(), asked);
        assert!(asked.events.len() > 3);
    }

    /// Added to the melody in a harmony, the notes are the right hand a track
    /// asks for, and with a left hand written under both, both hands.
    #[test]
    fn writes_the_right_hand_a_track_asks_for() {
        let bars = r#""bars": [0, 2000000, 4000000], "beats": 4"#;
        let known = r#""key": {"tonic": 2, "mode": "dorian"},
            "chords": [[0, {"root": 2, "kind": "m7"}], [2000000, {"root": 0, "kind": "6"}]]"#;
        let right = format!(r#"{{{bars}, "amount": 0.9, {known}}}"#);
        let left = format!(r#"{{{bars}, {known}}}"#);
        let plain = melody("piano", "").replacen(
            r#""length": 1000000"#,
            r#""length": 1000000, "gain_db": -2.5, "weight": 0.5, "emphasis": 0.25"#,
            1,
        );
        let with = |more: &str| plain.replacen(r#""melody""#, &format!(r#""melody"{more}"#), 1);
        let track = |json: &str| chiff_json::track(json).unwrap();
        let add = |json: &str, notes: &str| {
            let mut both: Value = serde_json::from_str(json).unwrap();
            both["style"] = json!({"harmony": {"lead": "highest"}});
            let notes: Value = serde_json::from_str(notes).unwrap();
            let events = both["events"].as_array_mut().unwrap();
            events.extend(notes.as_array().unwrap().iter().cloned());
            both.to_string()
        };
        // The order of the events is the notes' in the array.
        let sorted = |mut track: Track| {
            track.events.sort_by_key(|event| match event {
                Event::Note(TrackNote {
                    pitch: Pitch::Key(key),
                    start,
                    ..
                }) => (*start, *key),
                other => panic!("{other:?}"),
            });
            track
        };

        let notes = written_by(chiff_arrange_right_hand, &plain, &right);
        let fuller = add(&plain, &notes);
        let given = Harmony::new(
            Key::new(2, Mode::Dorian),
            vec![
                (Micros(0), Chord::new(2, ChordKind::MinorSeventh)),
                (Micros(2_000_000), Chord::new(0, ChordKind::Sixth)),
            ],
        );
        let starts = [0, 2_000_000, 4_000_000].map(Micros).to_vec();
        let in_rust = right_hand(
            track(&plain),
            &Bars::new(starts, 4),
            RightFigure::Fuller { amount: 0.9 },
            &given,
        )
        .unwrap();
        assert!(in_rust.events.len() > 3);
        assert_eq!(sorted(track(&fuller)), sorted(in_rust));
        assert!(notes.contains(r#""gain_db":-2.5,"weight":0.5,"hand":"upper","emphasis":0.25"#));

        let asked = format!(r#", "right_hand": {{"improvised": {right}}}"#);
        assert_eq!(sorted(track(&with(&asked))), sorted(track(&fuller)));
        let lower = written(&fuller, &left);
        assert_ne!(lower, "[]");
        assert_eq!(written(&with(&asked), &left), lower);
        let both = format!(r#"{asked}, "left_hand": {{"improvised": {left}}}"#);
        assert_eq!(
            sorted(track(&with(&both))),
            sorted(track(&add(&fuller, &lower)))
        );
    }

    /// The chords found are the same with the right hand's notes under the
    /// melody as without.
    #[test]
    fn finds_the_same_chords_for_both_hands() {
        let plain = melody("piano", "");
        let asked = plain.replacen(
            r#""melody""#,
            &format!(r#""melody", "right_hand": {{"improvised": {GOOD}}}"#),
            1,
        );
        let held = GOOD.replacen('{', r#"{"figure": "held", "#, 1);
        assert_ne!(written_by(chiff_arrange_right_hand, &plain, GOOD), "[]");
        let chords = |json: &str| {
            let notes: Vec<Value> = serde_json::from_str(&written(json, &held)).unwrap();
            let class = |n: &Value| n["note"]["pitch"]["key"].as_i64().unwrap() % 12;
            let of = notes
                .iter()
                .map(|n| (n["note"]["start"].as_i64(), class(n)));
            of.collect::<std::collections::BTreeSet<_>>()
        };
        assert!(chords(&asked).is_subset(&chords(&plain)));
    }

    /// The voice named, and without a name the instrument's.
    #[test]
    fn writes_the_voice_a_right_hand_names() {
        for instrument in ["organ", "harp", "harpsichord", "piano"] {
            let plain = melody(instrument, "");
            let with = |figure: &str| {
                let hand = GOOD.replacen('{', &format!(r#"{{"figure": {figure}, "#), 1);
                written_by(chiff_arrange_right_hand, &plain, &hand)
            };
            let voices = [
                "\"second_voice\"",
                "\"moving_voice\"",
                "\"suspensions\"",
                "\"lute_style\"",
            ]
            .map(with);
            assert!(voices.iter().all(|voice| voice != "[]"));
            assert_ne!(voices[0], voices[1]);
            let usual = written_by(chiff_arrange_right_hand, &plain, GOOD);
            assert_eq!(with("null"), usual);
            let at = match instrument {
                "piano" => None,
                "harpsichord" => Some(3),
                _ => Some(0),
            };
            assert_eq!(
                voices.iter().position(|voice| *voice == usual),
                at,
                "{instrument}"
            );
        }
    }

    #[test]
    fn refuses_hands_it_cannot_write() {
        let at = |event| ChiffErrorPlace { track: 0, event };
        let nowhere = ChiffErrorPlace {
            track: 0,
            ..UNKNOWN
        };
        let backwards = GOOD.replacen("[0, 4000000]", "[4000000, 0]", 1);
        let hands: [(Arrange, &str, &str, &[&str]); 3] = [
            (
                chiff_arrange_left_hand,
                "left_hand: ",
                "piano",
                &["flute", "guitar"],
            ),
            (
                chiff_arrange_right_hand,
                "right_hand: ",
                "piano",
                &["flute", "guitar"],
            ),
            (
                chiff_arrange_fingerstyle,
                "fingerstyle: ",
                "guitar",
                &["piano"],
            ),
        ];
        for (arrange, name, on, others) in hands {
            let tune = melody(on, "");
            assert_ne!(written_by(arrange, &tune, GOOD), "[]");
            let split = tune.replacen("77}", r#"77}, "hand": "lower""#, 1);
            let early = tune.replacen("\"start\": 1000000", "\"start\": -1", 1);
            let mut cases = vec![
                (split, GOOD, at(0)),
                (early, GOOD, at(1)),
                (tune, &*backwards, nowhere),
            ];
            cases.extend(others.iter().map(|on| (melody(on, ""), GOOD, nowhere)));
            for (json, hand, place) in cases {
                let got = call(arrange, &json, hand);
                assert_eq!(got, (CHIFF_ERROR_INVALID_HAND, None, place), "{json}");
                assert!(last_error().starts_with(name), "{}", last_error());
            }
        }
    }

    fn signs(json: &str) -> (c_int, Option<String>, ChiffErrorPlace) {
        let mut out = ptr::dangling_mut();
        let mut place = ChiffErrorPlace { track: 3, event: 3 };
        let json = c(json);
        // SAFETY: a C string and locals; what is put out is freed once.
        unsafe {
            let code = chiff_arrange_ornaments(json.as_ptr(), &mut out, &mut place);
            let signs = (!out.is_null()).then(|| CStr::from_ptr(out).to_str().unwrap().to_owned());
            chiff_arrange_free(out);
            (code, signs, place)
        }
    }

    #[test]
    fn returns_the_ornaments_of_a_track() {
        let asked = |more: &str| melody("harp", more);
        let improvised = r#", "ornaments": {"improvised":
            {"bars": [0, 2000000, 4000000], "beats": 4, "amount": 1}}"#;
        let (code, found, place) = signs(&asked(improvised));
        assert_eq!((code, place), (CHIFF_OK, UNKNOWN), "{}", last_error());
        let given = format!(r#", "ornaments": {{"given": {}}}"#, found.unwrap());
        let track = |more: &str| chiff_json::track(&asked(more)).unwrap();
        assert_eq!(track(&given), track(improvised));
        assert_ne!(track(&given), track(""));

        assert_eq!(signs(&asked("")), (CHIFF_OK, Some("[]".into()), UNKNOWN));
        let at = ChiffErrorPlace { track: 0, event: 1 };
        let bad = asked(improvised).replace("74", "300");
        assert_eq!(signs(&bad), (CHIFF_ERROR_INVALID_KEY, None, at));
        assert_eq!(signs("{"), (CHIFF_ERROR_BAD_JSON, None, UNKNOWN));
        // SAFETY: nulls.
        let code =
            unsafe { chiff_arrange_ornaments(ptr::null(), ptr::null_mut(), ptr::null_mut()) };
        assert_eq!(code, CHIFF_ERROR_NULL_ARGUMENT);
    }

    #[test]
    fn writes_nothing_where_nothing_is_asked() {
        let song = melody("piano", "");
        let with = |more: &str| GOOD.replacen('{', &format!("{{{more}, "), 1);
        let none = with(r#""chords": []"#);
        assert_eq!(written(&song, &none), "[]");
        for request in [none, with(r#""amount": 0"#)] {
            let notes = written_by(chiff_arrange_right_hand, &song, &request);
            assert_eq!(notes, "[]", "{request}");
        }
    }

    #[test]
    fn refuses_a_right_hand_it_cannot_read() {
        let song = melody("piano", "");
        let at = ChiffErrorPlace { track: 0, event: 1 };
        let figure = &GOOD.replacen('{', r#"{"figure": "held", "#, 1);
        let no_key = r#"{"bars": [0, 4000000], "beats": 4}"#;
        for (json, request, code, place, says) in [
            (
                &song,
                "{}",
                CHIFF_ERROR_BAD_JSON,
                UNKNOWN,
                "right_hand: missing",
            ),
            (
                &song,
                figure,
                CHIFF_ERROR_BAD_JSON,
                UNKNOWN,
                "unknown variant `held`",
            ),
            (
                &song,
                no_key,
                CHIFF_ERROR_BAD_JSON,
                UNKNOWN,
                "missing field `key`",
            ),
            (
                &song.replace("74", "300"),
                GOOD,
                CHIFF_ERROR_INVALID_KEY,
                at,
                "key 300",
            ),
        ] {
            let (got, notes, error) = call(chiff_arrange_right_hand, json, request);
            assert_eq!((got, notes, error), (code, None, place), "{request}");
            assert!(last_error().contains(says), "{}", last_error());
        }
        let json = c(&song);
        let mut out = ptr::dangling_mut();
        // SAFETY: a C string, nulls and a local.
        let code = unsafe {
            chiff_arrange_right_hand(json.as_ptr(), ptr::null(), &mut out, ptr::null_mut())
        };
        assert_eq!(code, CHIFF_ERROR_NULL_ARGUMENT);
        assert_eq!(last_error(), "right_hand is NULL");
        assert!(out.is_null());
    }

    #[test]
    fn finds_the_chords_of_the_doc() {
        let doc = include_str!("../../../doc/dev/json.md");
        let (_, tunes) = doc.split_once("\n## Chords for a tune\n").unwrap();
        let mut blocks = tunes.split("```json\n").skip(1);
        let mut block = || blocks.next().unwrap().split_once("```").unwrap().0;
        let tune = c(block());
        let mut out = ptr::dangling_mut();
        // SAFETY: a C string and a local; what is put out is freed once.
        let found = unsafe {
            assert_eq!(chiff_arrange_chords(tune.as_ptr(), &mut out), CHIFF_OK);
            let found = serde_json::from_slice::<Value>(CStr::from_ptr(out).to_bytes());
            chiff_arrange_free(out);
            found.unwrap()
        };
        assert_eq!(found, serde_json::from_str::<Value>(block()).unwrap());
    }

    #[test]
    fn voices_the_chords_of_the_doc() {
        let doc = include_str!("../../../doc/dev/json.md");
        let (_, blocks) = doc.split_once("\n## Voicings\n").unwrap();
        let mut blocks = blocks.split("```json\n").skip(1);
        let mut block = || blocks.next().unwrap().split_once("```").unwrap().0;
        let chords = c(block());
        let mut out = ptr::dangling_mut();
        // SAFETY: a C string and a local; what is put out is freed once.
        let keys = unsafe {
            let code = chiff_arrange_voicings(chords.as_ptr(), &mut out);
            assert_eq!(code, CHIFF_OK);
            let keys = serde_json::from_slice::<Value>(CStr::from_ptr(out).to_bytes());
            chiff_arrange_free(out);
            keys.unwrap()
        };
        assert_eq!(keys, serde_json::from_str::<Value>(block()).unwrap());
        for (chords, code) in [
            (c"{}".as_ptr(), CHIFF_ERROR_BAD_JSON),
            (ptr::null(), CHIFF_ERROR_NULL_ARGUMENT),
        ] {
            let mut out = ptr::dangling_mut();
            // SAFETY: null or a C string, and a local.
            assert_eq!(unsafe { chiff_arrange_voicings(chords, &mut out) }, code);
            assert!(out.is_null());
        }
        // SAFETY: a C string and null.
        let code = unsafe { chiff_arrange_voicings(chords.as_ptr(), ptr::null_mut()) };
        assert_eq!(code, CHIFF_ERROR_NULL_ARGUMENT);
    }

    #[test]
    fn strums_a_tune_of_the_doc() {
        let doc = include_str!("../../../doc/dev/json.md");
        let (_, strums) = doc.split_once("\n## Strums for a tune\n").unwrap();
        let mut blocks = strums.split("```json\n").skip(1);
        let mut block = || c(blocks.next().unwrap().split_once("```").unwrap().0);
        let (tune, strumming, expected) = (block(), block(), block());
        let (grip, keys) = (block(), block());
        let read = |json: &CStr| serde_json::from_slice::<Value>(json.to_bytes()).unwrap();
        let mut out = ptr::dangling_mut();
        // SAFETY: C strings, nulls and a local; what is put out is freed once.
        unsafe {
            let code = chiff_arrange_strums(tune.as_ptr(), strumming.as_ptr(), &mut out);
            assert_eq!(code, CHIFF_OK, "{}", last_error());
            assert_eq!(read(CStr::from_ptr(out)), read(&expected));
            chiff_arrange_free(out);
            assert_eq!(chiff_arrange_grip(grip.as_ptr(), &mut out), CHIFF_OK);
            assert_eq!(read(CStr::from_ptr(out)), read(&keys));
            chiff_arrange_free(out);
            for (code, says) in [
                (
                    chiff_arrange_strums(ptr::null(), strumming.as_ptr(), &mut out),
                    "tune",
                ),
                (
                    chiff_arrange_strums(tune.as_ptr(), ptr::null(), &mut out),
                    "strumming",
                ),
                (chiff_arrange_grip(ptr::null(), &mut out), "grip"),
            ] {
                assert_eq!(code, CHIFF_ERROR_NULL_ARGUMENT, "{says}");
                assert!(out.is_null());
            }
            assert_eq!(last_error(), "grip is NULL");
            let code = chiff_arrange_grip(grip.as_ptr(), ptr::null_mut());
            assert_eq!(code, CHIFF_ERROR_NULL_ARGUMENT);
        }
    }

    #[test]
    fn finds_the_key_of_a_tune() {
        let note = |(i, key): (usize, &u8)| json!({"key": key, "start": 4 * i, "length": 4});
        let keys = [62, 65, 69, 71, 69, 72, 69, 67, 65, 64, 62];
        let notes: Value = keys.iter().enumerate().map(note).collect();
        let tune = c(&json!({"quarter": 4, "notes": notes, "signature": 0}).to_string());
        for (tune, code, key) in [
            (
                tune.as_ptr(),
                CHIFF_OK,
                Some(c"{\"tonic\":2,\"mode\":\"dorian\"}"),
            ),
            (
                c"{\"quarter\": 4, \"notes\": []}".as_ptr(),
                CHIFF_OK,
                Some(c"null"),
            ),
            (c"{}".as_ptr(), CHIFF_ERROR_BAD_JSON, None),
            (ptr::null(), CHIFF_ERROR_NULL_ARGUMENT, None),
        ] {
            let mut out = ptr::dangling_mut();
            // SAFETY: null or a C string, and a local; what is put out is freed once.
            unsafe {
                assert_eq!(chiff_arrange_key(tune, &mut out), code);
                assert_eq!((!out.is_null()).then(|| CStr::from_ptr(out)), key);
                chiff_arrange_free(out);
            }
        }
        // SAFETY: a C string and null.
        let code = unsafe { chiff_arrange_key(tune.as_ptr(), ptr::null_mut()) };
        assert_eq!(code, CHIFF_ERROR_NULL_ARGUMENT);
    }

    #[test]
    fn finds_the_downbeat_of_a_tune() {
        let note = |(key, start, length): (u8, i64, i64)| json!({"key": key, "start": start, "length": length});
        let notes = [
            (55, 0, 4),
            (60, 4, 8),
            (64, 12, 4),
            (67, 16, 4),
            (60, 20, 16),
        ];
        let notes: Value = notes.into_iter().map(note).collect();
        let tune = c(&json!({"quarter": 4, "notes": notes}).to_string());
        for (tune, code, downbeat) in [
            (tune.as_ptr(), CHIFF_OK, 4),
            (c"{}".as_ptr(), CHIFF_ERROR_BAD_JSON, 0),
            (ptr::null(), CHIFF_ERROR_NULL_ARGUMENT, 0),
        ] {
            let mut out = -1;
            // SAFETY: null or a C string, and a local.
            assert_eq!(unsafe { chiff_arrange_downbeat(tune, &mut out) }, code);
            assert_eq!(out, downbeat);
        }
        // SAFETY: a C string and null.
        let code = unsafe { chiff_arrange_downbeat(tune.as_ptr(), ptr::null_mut()) };
        assert_eq!(code, CHIFF_ERROR_NULL_ARGUMENT);
    }

    #[test]
    fn refuses_a_tune_it_cannot_read() {
        let bad = c("{}");
        for (tune, code, says) in [
            (ptr::null(), CHIFF_ERROR_NULL_ARGUMENT, "tune is NULL"),
            (bad.as_ptr(), CHIFF_ERROR_BAD_JSON, "tune: missing field"),
        ] {
            let mut out = ptr::dangling_mut();
            // SAFETY: null or a C string, and a local.
            assert_eq!(unsafe { chiff_arrange_chords(tune, &mut out) }, code);
            assert!(last_error().contains(says), "{}", last_error());
            assert!(out.is_null());
        }
        // SAFETY: a C string and null.
        let code = unsafe { chiff_arrange_chords(bad.as_ptr(), ptr::null_mut()) };
        assert_eq!(code, CHIFF_ERROR_NULL_ARGUMENT);
        assert_eq!(last_error(), "out is NULL");
    }

    #[test]
    fn refuses_what_it_cannot_read() {
        let no_key = r#"{"bars": [0, 4000000], "beats": 4}"#;
        let song = melody("piano", "");
        let bad_key = song.replace("74", "300");
        let with = |more: &str| format!(r#"{{"bars": [0, 4000000], "beats": 4, {more}}}"#);
        let at = ChiffErrorPlace { track: 0, event: 1 };
        for (json, request, code, place, says) in [
            (
                &*song,
                "{}".into(),
                CHIFF_ERROR_BAD_JSON,
                UNKNOWN,
                "left_hand: missing",
            ),
            ("{", GOOD.into(), CHIFF_ERROR_BAD_JSON, UNKNOWN, "EOF"),
            (
                &song,
                no_key.into(),
                CHIFF_ERROR_BAD_JSON,
                UNKNOWN,
                "left_hand: missing field `key`",
            ),
            (
                &bad_key,
                GOOD.into(),
                CHIFF_ERROR_INVALID_KEY,
                at,
                "key 300",
            ),
            (
                &song,
                with(r#""key": {"tonic": 12, "mode": "major"}"#),
                CHIFF_ERROR_BAD_JSON,
                UNKNOWN,
                "a pitch class, 0 to 11",
            ),
            (
                &song,
                with(r#""key": {"tonic": 0, "mode": "lydian"}"#),
                CHIFF_ERROR_BAD_JSON,
                UNKNOWN,
                "unknown variant `lydian`",
            ),
            (
                &song,
                with(r#""chords": [[0, {"root": 0, "kind": "sus"}]]"#),
                CHIFF_ERROR_BAD_JSON,
                UNKNOWN,
                "unknown variant `sus`",
            ),
            (
                &song,
                with(r#""keys": 1"#),
                CHIFF_ERROR_BAD_JSON,
                UNKNOWN,
                "unknown field",
            ),
        ] {
            let (got, notes, error) = call(chiff_arrange_left_hand, json, &request);
            assert_eq!((got, notes, error), (code, None, place), "{request}");
            assert!(last_error().contains(says), "{}", last_error());
        }
        let (json, request) = (c(&song), c(GOOD));
        let mut out = ptr::dangling_mut();
        // SAFETY: C strings, nulls and a local.
        unsafe {
            for (json, request, name) in [
                (ptr::null(), request.as_ptr(), "json"),
                (json.as_ptr(), ptr::null(), "left_hand"),
            ] {
                let code = chiff_arrange_left_hand(json, request, &mut out, ptr::null_mut());
                assert_eq!(code, CHIFF_ERROR_NULL_ARGUMENT);
                assert_eq!(last_error(), format!("{name} is NULL"));
                assert!(out.is_null());
            }
            let (json, request) = (json.as_ptr(), request.as_ptr());
            assert_eq!(
                chiff_arrange_left_hand(json, request, ptr::null_mut(), ptr::null_mut()),
                CHIFF_ERROR_NULL_ARGUMENT
            );
            chiff_arrange_free(ptr::null_mut());
        }
    }
}

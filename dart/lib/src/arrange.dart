import 'dart:convert';

import 'native.dart' if (dart.library.js_interop) 'web.dart';
import 'timeline.dart';
import 'types.dart';

/// The notes of a left hand written under the melody of [track], JSON as
/// [ChiffTimeline.addTrack] takes it: events to add to a track, each a map
/// `{'note': ...}`, in order of start, then of pitch. The melody is not among
/// them. Empty without a note or a chord in the bars.
///
/// [leftHand] is JSON too (`doc/dev/json.md`, "Sessions and tracks"): the `bars`
/// and their `beats`, the `key`, and as far as known the `figure` and the
/// `chords`; chiff chooses the rest. Throws a [ChiffException] if chiff cannot
/// read one of the two, [ChiffError.invalidHand] where there is no such hand,
/// as on a flute.
List<Map<String, Object?>> arrangeLeftHand(
  Map<String, Object?> track,
  Map<String, Object?> leftHand,
) => _events(leftHandJson(jsonEncode(track), jsonEncode(leftHand)));

/// Notes written under many of the melody's of [track], one or two for the hand
/// that plays it, so that it sounds fuller: events to add to the track, as
/// [arrangeLeftHand] returns them.
///
/// [rightHand] is JSON too (`doc/dev/json.md`, "Sessions and tracks"): the
/// `bars` and their `beats`, the `key`, the `figure` if one is
/// wanted, such as `moving_voice`, and the `chords` if known. On a piano without
/// a figure the `amount` from 0 to 1, 0.5 if left out, says how many notes. For a left hand as well, add these notes to
/// the track first, then call [arrangeLeftHand] with it. Throws a
/// [ChiffException] if chiff cannot read one of the two,
/// [ChiffError.invalidHand] on every instrument but the piano, the harpsichord,
/// the organ and the harp, and where the track has a lower hand already.
List<Map<String, Object?>> arrangeRightHand(
  Map<String, Object?> track,
  Map<String, Object?> rightHand,
) => _events(rightHandJson(jsonEncode(track), jsonEncode(rightHand)));

/// The notes with which a guitar accompanies its own tune, that of [track]: a bass
/// and broken chords, where one hand can hold them, as events to add to the track,
/// as [arrangeLeftHand] returns them.
///
/// [fingerstyle] is JSON too (`doc/dev/json.md`, "Sessions and tracks"): the
/// `bars` and their `beats`, the `key`, and the `chords` if known. Throws a
/// [ChiffException] if chiff cannot read one of the two, [ChiffError.invalidHand]
/// on every instrument but the guitar.
List<Map<String, Object?>> arrangeFingerstyle(
  Map<String, Object?> track,
  Map<String, Object?> fingerstyle,
) => _events(fingerstyleJson(jsonEncode(track), jsonEncode(fingerstyle)));

/// The ornaments [track] is played with, JSON as [ChiffTimeline.addTrack] takes
/// it, those its `ornaments` improvise or give: each with the place of its event
/// in the track, counted from 0, and named as JSON does, `(7, 'short_shake')` or
/// `(3, {'second_voice': 5})`. Empty without any.
///
/// To show or change them, or to play the track in parts: a harp chooses its
/// ornaments over the whole tune it is given, so let it choose for the song and
/// give each part its own, `{'given': [[7, 'short_shake']]}`, counted from the
/// part's first event. Throws a [ChiffException] if chiff cannot read the track.
List<(int, Object)> findOrnaments(Map<String, Object?> track) => [
  for (final sign in jsonDecode(ornamentsJson(jsonEncode(track))) as List)
    if (sign case [final int event, final Object ornament]) (event, ornament),
];

/// Chords to accompany [tune], each with its tick, until the next one's:
/// `(960, {'root': 7, 'kind': 'major'})`. Empty for a tune without notes.
///
/// [tune] is JSON (`doc/dev/json.md`, "Chords for a tune"): its `key`, its
/// `notes`, its `metre` and what else its score says, in ticks, `quarter` of them
/// to a quarter note. For the `chords` of a hand, give their ticks as times.
/// Throws a [ChiffException] if chiff cannot read it, [ChiffError.invalidTune]
/// if its notes overlap or its times are not in order.
List<(int, Map<String, Object?>)> findChords(Map<String, Object?> tune) => [
  for (final chord in jsonDecode(chordsJson(jsonEncode(tune))) as List<Object?>)
    if (chord case [final int tick, final Map<String, Object?> chord])
      (tick, chord),
];

/// The likeliest key of [tune], as its `key` takes it:
/// `{'tonic': 2, 'mode': 'dorian'}`, `major`, `minor` or `dorian`. Null for a
/// tune without notes.
///
/// [tune] is JSON as [findChords] takes it, but without a `key`, which is not
/// read here, and with its key `signature` if known: its sharps, or its flats
/// below 0. A signature of 0 is passed over where the notes speak against it.
/// Throws as [findChords].
Map<String, Object?>? findKey(Map<String, Object?> tune) =>
    jsonDecode(keyJson(jsonEncode(tune))) as Map<String, Object?>?;

/// The MIDI keys to play each of [chords] on, from the lowest up, for each chord
/// a list: `[[48, 52, 55, 60], [45, 52, 57, 60]]` for C and A minor.
///
/// A chord is as [findChords] returns it, `{'root': 9, 'kind': 'minor'}`. The
/// root is the bass, from E2 up; the whole chord lies close above it, from E3
/// up, in the inversion nearest the chord before. So give a song as one list,
/// not phrase by phrase. When and how they are played is yours to choose.
/// Throws a [ChiffException] if chiff cannot read them.
List<List<int>> findVoicings(List<Map<String, Object?>> chords) => [
  for (final keys in jsonDecode(voicingsJson(jsonEncode(chords))) as List)
    (keys as List).cast(),
];

/// The tick of the first bar line of [tune], JSON as [findChords] takes it,
/// but without a `key`: 0, or where an upbeat before it ends. It is the
/// `downbeat` of the tune, which is not read here. Throws as [findChords].
int findDownbeat(Map<String, Object?> tune) => downbeatOf(jsonEncode(tune));

/// The strums of a guitar that accompany [tune], in order, one at a time:
/// `{'keys': [48, 52, 55, 60, 64], 'start': 0, 'length': 480, 'direction':
/// 'rising', 'gain_db': 0.0, 'emphasis': 0.0}`, in ticks, where muted with a
/// `palm_mute` and where plucked at once with a `spread`. Empty without notes or
/// chords.
///
/// [tune] is JSON as [findChords] takes it, but without a `key`. [strumming] is
/// JSON too (`doc/dev/json.md`, "Strums for a tune"): the `chords`, as
/// [findChords] returns them or as you know them, each a list `[tick, chord]`;
/// `from`, the tick to start at, below 0 to play before the tune; the `style`,
/// `'folk'` if left out, `'jig'`, `'calm'`, `'bass_and_strum'`, `'rock'`,
/// `'bossa_nova'` or `'habanera'`; and the `tuning`, as a session's. Throws as [findChords], and
/// [ChiffError.invalidTuning] for a tuning chiff cannot read.
List<Map<String, Object?>> arrangeStrums(
  Map<String, Object?> tune,
  Map<String, Object?> strumming,
) => _events(strumsJson(jsonEncode(tune), jsonEncode(strumming)));

/// The keys a guitar plays [chord] with, `{'root': 0, 'kind': 'major'}`, rising
/// from its root or its own `bass`: a whole grip, but two strings in a [tuning], as a session's,
/// other than equal temperament. Throws a [ChiffException] if chiff cannot read
/// one of the two.
List<int> findGrip(
  Map<String, Object?> chord, {
  Map<String, Object?>? tuning,
}) =>
    (jsonDecode(gripJson(jsonEncode({'chord': chord, 'tuning': tuning})))
            as List<Object?>)
        .cast();

List<Map<String, Object?>> _events(String json) =>
    (jsonDecode(json) as List<Object?>).cast();

import 'dart:convert';

import 'native.dart' if (dart.library.js_interop) 'web.dart';
import 'timeline.dart';
import 'types.dart';

/// The notes of a left hand written under the melody of [track], JSON as
/// [ChiffTimeline.addTrack] takes it: events to add to a track, each a map
/// `{'note': ...}`, in order of start, then of pitch. The melody is not among
/// them. Empty without a note or a chord in the bars.
///
/// [leftHand] is JSON too (`doc/c-interface.md`, "The arrangement"): the `bars`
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
/// [rightHand] is JSON too (`doc/c-interface.md`, "The arrangement"): the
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

/// The ornaments [track] is played with, JSON as [ChiffTimeline.addTrack] takes
/// it, those its `ornaments` improvise or give: each with the place of its event
/// in the track, counted from 0, and named as JSON does, `(7, 'short_shake')` or
/// `(3, {'second_voice': 5})`. Empty without any.
///
/// To show or change them, or to play the track in parts: a harp chooses its
/// ornaments over the whole tune it is given, so let it choose for the song and
/// give each part its own, `{'given': [[7, 'short_shake']]}`, counted from the
/// part's first event. Throws a [ChiffException] if chiff cannot read the track.
List<(int, Object)> arrangeOrnaments(Map<String, Object?> track) => [
  for (final sign in jsonDecode(ornamentsJson(jsonEncode(track))) as List)
    if (sign case [final int event, final Object ornament]) (event, ornament),
];

/// Chords to accompany [tune], each with its tick, until the next one's:
/// `(960, {'root': 7, 'kind': 'major'})`. Empty for a tune without notes.
///
/// [tune] is JSON (`doc/c-interface.md`, "Chords for a tune"): its `key`, its
/// `notes`, its `metre` and what else its score says, in ticks, `quarter` of them
/// to a quarter note. For the `chords` of a hand, give their ticks as times.
/// Throws a [ChiffException] if chiff cannot read it, [ChiffError.invalidTune]
/// if its notes overlap or its times are not in order.
List<(int, Map<String, Object?>)> findChords(Map<String, Object?> tune) => [
  for (final chord in jsonDecode(chordsJson(jsonEncode(tune))) as List<Object?>)
    if (chord case [final int tick, final Map<String, Object?> chord])
      (tick, chord),
];

/// The tick of the first bar line of [tune], JSON as [findChords] takes it,
/// but without a `key`: 0, or where an upbeat before it ends. It is the
/// `downbeat` of the tune, which is not read here. Throws as [findChords].
int findDownbeat(Map<String, Object?> tune) => downbeatOf(jsonEncode(tune));

List<Map<String, Object?>> _events(String json) =>
    (jsonDecode(json) as List<Object?>).cast();

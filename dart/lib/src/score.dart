import 'dart:convert';
import 'dart:ffi';

import 'package:ffi/ffi.dart';

import 'bindings.dart';
import 'render.dart';
import 'session.dart';

/// The notes of a left hand written under the melody of [track], JSON as
/// [ChiffTimeline.addTrack] takes it: events to add to a track, each a map
/// `{'note': ...}`, in order of start, then of pitch. The melody is not among
/// them. Empty where there is none to write, as on a flute.
///
/// [leftHand] is JSON too (`doc/c-interface.md`, "The score"): the `bars` and
/// their `beats`, and as far as known the `figure`, the `key` and the `chords`;
/// chiff chooses the rest. Throws a [ChiffException] if chiff cannot read one of
/// the two.
List<Map<String, Object?>> scoreLeftHand(
  Map<String, Object?> track,
  Map<String, Object?> leftHand,
) => _written(chiff_score_left_hand, track, leftHand);

/// Notes written under many of the melody's of [track], one or two for the hand
/// that plays it, so that it sounds fuller: events to add to the track, as
/// [scoreLeftHand] returns them. Empty on every instrument but the piano, and
/// where the track has a lower hand already.
///
/// [rightHand] is JSON too (`doc/c-interface.md`, "The score"): the `bars` and
/// their `beats`, the `amount` from 0 to 1, 0.5 if left out, and as far as known
/// the `key` and the `chords`. For a left hand as well, add these notes to the
/// track first, then call [scoreLeftHand] with it. Throws a [ChiffException] if
/// chiff cannot read one of the two.
List<Map<String, Object?>> scoreRightHand(
  Map<String, Object?> track,
  Map<String, Object?> rightHand,
) => _written(chiff_score_right_hand, track, rightHand);

/// What [write], a `chiff_score_` function, writes for [track] as [hand] says.
List<Map<String, Object?>> _written(
  int Function(
    Pointer<Utf8>,
    Pointer<Utf8>,
    Pointer<Pointer<Utf8>>,
    Pointer<ChiffErrorPlace>,
  )
  write,
  Map<String, Object?> track,
  Map<String, Object?> hand,
) => using((arena) {
  final out = arena<Pointer<Utf8>>();
  final place = arena<ChiffErrorPlace>();
  final code = write(
    jsonEncode(track).toNativeUtf8(allocator: arena),
    jsonEncode(hand).toNativeUtf8(allocator: arena),
    out,
    place,
  );
  checkPlaced(code, place);
  try {
    final events = jsonDecode(out.value.toDartString()) as List<Object?>;
    return events.cast<Map<String, Object?>>();
  } finally {
    chiff_score_free(out.value);
  }
});

import 'dart:convert';
import 'dart:ffi';

import 'package:ffi/ffi.dart';

import 'bindings.dart';
import 'plan.dart';
import 'render.dart';

/// The notes of a left hand written under the melody of [track], JSON as
/// [ChiffSession.plan] takes it: events to add to a track, each a map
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
) => using((arena) {
  final out = arena<Pointer<Utf8>>();
  final place = arena<ChiffErrorPlace>();
  final code = chiff_score_left_hand(
    jsonEncode(track).toNativeUtf8(allocator: arena),
    jsonEncode(leftHand).toNativeUtf8(allocator: arena),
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

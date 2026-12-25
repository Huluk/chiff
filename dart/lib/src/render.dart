import 'dart:ffi';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import 'bindings.dart';

/// A sound rendered: its [samples], a note's sounding on past its length
/// for the instrument's release (`doc/concepts.md`, "A note's length").
final class Rendered {
  final Float32List samples;

  /// The sample where the sound is let go, its length; its release
  /// follows. In a run, where the last note ends. A release alone has 0, a
  /// hit all its samples.
  final int held;

  const Rendered(this.samples, this.held);
}

/// Renders the sound [request] describes at [sampleRate] Hz.
///
/// [request] is a sound as JSON, in the shape of chiff's C interface
/// (`doc/c-interface.md`, "The request"). [organ] passes the organ's
/// measured data, which an organ needs. Every build of this package
/// embeds that data (chiff-organ, shared under CC BY-SA 4.0), so every app
/// that ships the package must carry the credit (in the package's
/// `LICENSE`, which Flutter shows on its licence page), whether or not
/// [organ] is passed.
///
/// Returns the samples in a list of their own, and where the sound is let
/// go in them ([Rendered.held]). Throws an [ArgumentError]
/// for a [sampleRate] outside 32 bits or a NUL character in [request],
/// and a [ChiffException] if chiff refuses the request or cannot render
/// it.
Rendered render(String request, int sampleRate, {bool organ = false}) {
  RangeError.checkValueInInterval(sampleRate, 0, 0xFFFFFFFF, 'sampleRate');
  _checkNul(request, 'request');
  return using((arena) {
    final json = request.toNativeUtf8(allocator: arena);
    final out = arena<ChiffSamples>();
    final data = organ ? chiff_organ_data() : nullptr;
    final code = chiff_render(json, sampleRate, data, out);
    if (code != 0) throw ChiffException(code, lastError());
    final samples = out.ref;
    if (samples.samples == nullptr) return Rendered(Float32List(0), 0);
    try {
      return Rendered(
        Float32List.fromList(samples.samples.asTypedList(samples.len)),
        samples.held,
      );
    } finally {
      chiff_free(out);
    }
  });
}

void _checkNul(String text, String name) {
  if (text.contains('\u0000')) {
    throw ArgumentError('holds a NUL character', name);
  }
}

/// This thread's last error message of chiff.
String lastError() {
  final length = chiff_last_error(nullptr, 0);
  final buf = calloc<Uint8>(length + 1);
  try {
    chiff_last_error(buf.cast(), length + 1);
    return buf.cast<Utf8>().toDartString(length: length);
  } finally {
    calloc.free(buf);
  }
}

/// A request, a session or a track chiff refused, or a sound it could
/// not render.
final class ChiffException implements Exception {
  /// The code chiff returned, one of [ChiffError]'s or a newer chiff's.
  final int code;

  /// chiff's message, for people: its wording may change.
  final String message;

  /// The track of a planning error (its index in the piece), if known.
  final int? track;

  /// The event of a planning error (its index in its track's events), if
  /// known.
  final int? event;

  const ChiffException(this.code, this.message, {this.track, this.event});

  /// The kind of failure, or null for a code this package does not know.
  ChiffError? get error => ChiffError.ofCode(code);

  @override
  String toString() {
    final track = this.track == null ? '' : ', track ${this.track}';
    final event = this.event == null ? '' : ', event ${this.event}';
    return 'ChiffException($code: $message$track$event)';
  }
}

/// The failures chiff names, by their codes in chiff.h (`CHIFF_ERROR_`
/// and the name in capitals). 18 to 20, the voice's, 21, the key's, and
/// 22 to 32, the planner's and the timeline's, and 33, the emphasis's, are
/// unstable: what they refuse may change in any release.
enum ChiffError {
  nullArgument(1),
  invalidData(2),
  invalidUtf8(3),
  badJson(4),
  panic(5),
  invalidSampleRate(6),
  invalidPitch(7),
  invalidLength(8),
  invalidOnset(9),
  accentOutOfRange(10),
  invalidSpread(11),
  missingData(12),
  unsupported(13),
  other(14),
  invalidBoost(15),
  invalidVibrato(16),
  invalidRegistration(17),
  invalidSinger(18),
  invalidVowel(19),
  invalidApproach(20),
  invalidKey(21),
  invalidA4(22),
  invalidTuning(23),
  invalidStart(24),
  invalidGain(25),
  invalidWeight(26),
  invalidEvent(27),
  invalidIndex(28),
  invalidBuffer(29),
  invalidTempoFactor(30),
  invalidClip(31),
  invalidAudio(32),
  invalidEmphasis(33);

  final int code;

  const ChiffError(this.code);

  /// The failure of [code], or null for none this package knows.
  static ChiffError? ofCode(int code) =>
      values.where((error) => error.code == code).firstOrNull;
}

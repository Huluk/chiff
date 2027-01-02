import 'dart:typed_data';

/// A sound rendered: its [samples], a note's sounding on past its length
/// for the instrument's release (`doc/concepts.md`, "A note's length").
final class Rendered {
  final Float32List samples;

  /// The sample where the sound is let go, its length; its release
  /// follows. In a track, where the last note ends. A release alone
  /// has 0, a hit all its samples.
  final int held;

  /// The sample where the time of a track (`ChiffSession.render`)
  /// starts: put this one, not the first, at the time it is to start at, and
  /// its notes are heard on time. 0 for any other sound.
  final int leadIn;

  const Rendered(this.samples, this.held, [this.leadIn = 0]);
}

/// How loud a piece is (`ChiffTimeline.measure`): the loudness of its
/// loudest 400 ms in LUFS, and its peak in dB, 0 at full scale; both
/// negative infinity for silence.
typedef Loudness = ({double loudest, double peak});

/// A request, a session or a track chiff refused, or a sound it could
/// not render.
final class ChiffException implements Exception {
  /// The code chiff returned, one of [ChiffError]'s or a newer chiff's.
  final int code;

  /// chiff's message, for people: its wording may change.
  final String message;

  /// The track of an error in a track (its index in the piece), if known.
  final int? track;

  /// The event of an error in a track (its index in its track's events), if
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

/// The web module could not be loaded (`loadChiff`).
final class ChiffLoadException implements Exception {
  /// Where it was looked for.
  final Uri module;

  /// What the browser says, for people.
  final String message;

  const ChiffLoadException(this.module, this.message);

  @override
  String toString() => 'ChiffLoadException($module: $message)';
}

/// The failures chiff names, by their codes in chiff.h (`CHIFF_ERROR_`
/// and the name in capitals). 18 to 20, the voice's, 21, the key's, and
/// 22 to 32, those of tracks and the timeline, 33, the emphasis's, 34, the
/// tune's, 35, MIDI's, 36, a hand's, 37 to 39, a pan's, stereo's and a room's, and
/// 40, a chord's that one player cannot hold, are unstable: what they refuse may
/// change in any release.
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
  invalidTempoFactor(30),
  invalidAudio(32),
  invalidEmphasis(33),
  invalidTune(34),
  invalidMidi(35),
  invalidHand(36),
  invalidPan(37),
  invalidStereo(38),
  invalidRoom(39),
  unreachableChord(40);

  final int code;

  const ChiffError(this.code);

  /// The failure of [code], or null for none this package knows.
  static ChiffError? ofCode(int code) =>
      values.where((error) => error.code == code).firstOrNull;
}

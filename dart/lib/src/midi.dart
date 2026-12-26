import 'dart:convert';
import 'dart:typed_data';

import 'native.dart' if (dart.library.js_interop) 'web.dart';
import 'timeline.dart';
import 'types.dart';

/// A MIDI file read by [readMidi].
class ChiffMidi {
  /// Where each bar starts, and at last where the last one ends; empty for a
  /// file timed in frames of a film.
  final List<Duration> bars;

  /// The metre from each time on, `(beats: 6, unit: 8)` for 6/8.
  final List<(Duration, ({int beats, int unit}))> metres;

  /// One for each instrument of each track of the file.
  final List<ChiffMidiPart> parts;

  ChiffMidi._(this.bars, this.metres, this.parts);
}

/// The notes of one instrument in a MIDI file.
class ChiffMidiPart {
  /// The name of its track in the file, if it has one.
  final String? name;

  /// Its track in the file, from 0.
  final int fileTrack;

  /// From 0 to 15.
  final int channel;

  /// General MIDI's instrument, from 0 to 127.
  final int program;

  /// On the percussion's channel, General MIDI's key of its instrument.
  final int? percussion;

  /// JSON as [ChiffTimeline.addTrack] takes it, to change or to play; null
  /// where chiff has no such instrument and none was chosen.
  final Map<String, Object?>? track;

  ChiffMidiPart._(Map<String, Object?> json)
    : name = json['name'] as String?,
      fileTrack = json['file_track']! as int,
      channel = json['channel']! as int,
      program = json['program']! as int,
      percussion = json['percussion'] as int?,
      track = json['track'] as Map<String, Object?>?;
}

/// Reads the MIDI file of [bytes], its parts as tracks
/// (`doc/c-interface.md`, "MIDI files").
///
/// Each part is played by the instrument at its place in [instruments], JSON
/// as a track's, or where that is null or left out by the one the file names,
/// if chiff has it. To choose, read the file, look at its parts, and read it
/// again with the choice.
///
/// Throws a [ChiffException] of [ChiffError.invalidMidi] for bytes that are no
/// MIDI file, or a broken one.
ChiffMidi readMidi(
  Uint8List bytes, {
  List<Map<String, Object?>?> instruments = const [],
}) {
  final choices = jsonEncode({'instruments': instruments});
  final file = jsonDecode(midiJson(bytes, choices)) as Map<String, Object?>;
  return ChiffMidi._(
    [
      for (final at in file['bars']! as List<Object?>)
        Duration(microseconds: at! as int),
    ],
    [
      for (final metre in file['metres']! as List<Object?>)
        if (metre case [
          final int at,
          {'beats': final int beats, 'unit': final int unit},
        ])
          (Duration(microseconds: at), (beats: beats, unit: unit)),
    ],
    [
      for (final part in file['parts']! as List<Object?>)
        ChiffMidiPart._(part! as Map<String, Object?>),
    ],
  );
}

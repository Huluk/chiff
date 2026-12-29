import 'dart:typed_data';

import 'package:chiff/chiff.dart';
import 'package:test/test.dart';

import 'loaded.dart';

/// Two bars in 3/4, a quarter 500 ms: C4 on a piano, then E4 on a violin.
final _file = Uint8List.fromList([
  ...'MThd'.codeUnits, 0, 0, 0, 6, 0, 0, 0, 1, 0, 96, //
  ...'MTrk'.codeUnits, 0, 0, 0, 39,
  0, 0xff, 3, 4, ...'Lied'.codeUnits,
  0, 0xff, 0x58, 4, 3, 2, 24, 8,
  0, 0x90, 60, 90, 0x82, 0x20, 60, 0,
  0, 0xc1, 40, 0, 0x91, 64, 80, 0x82, 0x20, 64, 0, //
  0, 0xff, 0x2f, 0,
]);

void main() {
  loadBeforeTests();

  test('reads a file into tracks to play', () {
    final file = readMidi(_file);
    const bar = Duration(milliseconds: 1500);
    expect(file.bars, [Duration.zero, bar, bar * 2]);
    expect(file.metres, [(Duration.zero, (beats: 3, unit: 4))]);
    final [piano, violin] = file.parts;
    expect((piano.name, piano.fileTrack, piano.channel), ('Lied', 0, 0));
    expect((violin.program, violin.percussion), (40, null));
    expect(violin.track, isNull);

    final chosen = readMidi(
      _file,
      instruments: [
        null,
        {'flute': <String, Object?>{}},
      ],
    );
    final session = ChiffSession({'sample_rate': 8000});
    final timeline = ChiffTimeline(8000);
    for (final part in chosen.parts) {
      timeline.addTrack(session, part.track!);
    }
    expect(timeline.held, timeline.leadIn + 3 * 8000);
    timeline.dispose();
    session.dispose();
  });

  test('refuses what is no MIDI file', () {
    Matcher refused(ChiffError error) =>
        throwsA(isA<ChiffException>().having((e) => e.error, 'error', error));
    for (final length in [0, 3, 30]) {
      expect(
        () => readMidi(Uint8List.sublistView(_file, 0, length)),
        refused(ChiffError.invalidMidi),
      );
    }
    expect(
      () => readMidi(
        _file,
        instruments: [
          {'oboe': <String, Object?>{}},
        ],
      ),
      refused(ChiffError.badJson),
    );
  });
}

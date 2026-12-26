import 'package:chiff/chiff.dart';
import 'package:chiff/src/session.dart' show knownIndex;
import 'package:test/test.dart';

const _harp = {
  'instrument': {'harp': <String, Object?>{}},
  'style': 'strums',
  'events': [
    {
      'note': {
        'pitch': {'key': 60},
        'start': 0,
        'length': 100000,
      },
    },
  ],
};

void main() {
  test('reads SIZE_MAX of 4 and 8 bytes as an index not known', () {
    expect([knownIndex(-1, 8), knownIndex(0xffffffff, 4)], [null, null]);
    expect([knownIndex(0xffffffff, 8), knownIndex(3, 4)], [0xffffffff, 3]);
  });

  test('throws the code, message and place of what chiff refuses', () {
    final session = ChiffSession({'sample_rate': 24000});
    final timeline = ChiffTimeline(24000);
    final late = {
      ..._harp,
      'events': [
        ...(_harp['events']! as List),
        {
          'note': {
            'pitch': {'key': 62},
            'start': -1,
            'length': 100000,
          },
        },
      ],
    };
    final voice = {
      ..._harp,
      'instrument': {
        'voice': {
          'singer': {'base': 'male'},
        },
      },
    };
    Matcher refused(ChiffError error, int? track, int? event) => throwsA(
      isA<ChiffException>()
          .having((e) => e.error, 'error', error)
          .having((e) => e.message, 'message', isNotEmpty)
          .having((e) => (e.track, e.event), 'place', (track, event)),
    );
    expect(
      () => timeline.addTrack(session, late),
      refused(ChiffError.invalidStart, 0, 1),
    );
    expect(
      () => timeline.addTrack(session, voice),
      refused(ChiffError.unsupported, 0, null),
    );
    expect(
      () => timeline.addTrack(session, {}),
      refused(ChiffError.badJson, null, null),
    );
    session.dispose();
    expect(() => timeline.addTrack(session, _harp), throwsStateError);
    expect(timeline.samples, 0);
    timeline.dispose();
    expect(
      () => ChiffSession({'sample_rate': 4000}),
      refused(ChiffError.invalidSampleRate, null, null),
    );
  });
}

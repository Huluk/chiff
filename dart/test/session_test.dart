import 'package:chiff/chiff.dart';
import 'package:test/test.dart';

import 'loaded.dart';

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
  loadBeforeTests();

  test('renders a track as a timeline of it does', () {
    final session = ChiffSession({'sample_rate': 24000});
    final timeline = ChiffTimeline(24000)..addTrack(session, _harp);
    final Rendered(:samples, :held, :leadIn) = session.render(_harp);
    expect(samples, hasLength(timeline.samples));
    expect((held, leadIn), (timeline.held, timeline.leadIn));
    expect(held, leadIn + 2400);
    expect(samples.any((sample) => sample != 0), isTrue);
    expect(session.render({..._harp, 'events': <Object>[]}).samples, isEmpty);
    timeline.dispose();
    session.dispose();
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
    expect(() => session.render(late), refused(ChiffError.invalidStart, 0, 1));
    session.dispose();
    expect(() => timeline.addTrack(session, _harp), throwsStateError);
    expect(() => session.render(_harp), throwsStateError);
    expect(timeline.samples, 0);
    timeline.dispose();
    expect(
      () => ChiffSession({'sample_rate': 4000}),
      refused(ChiffError.invalidSampleRate, null, null),
    );
  });
}

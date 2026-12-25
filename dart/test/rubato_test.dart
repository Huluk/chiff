import 'dart:typed_data';

import 'package:chiff/chiff.dart';
import 'package:test/test.dart';

void main() {
  const rate = 24000;
  Map<String, Object?> melody({int key = 67, Object? expression}) => {
    'instrument': {'piano': <String, Object?>{}},
    'style': 'melody',
    'expression': ?expression,
    'events': [
      for (final (key, start, length) in [
        (60, 0, 400000),
        (64, 400000, 400000),
        (key, 800000, 1200000),
      ])
        {
          'note': {
            'pitch': {'key': key},
            'start': start,
            'length': length,
            'weight': start == 400000 ? 0.5 : 1,
          },
        },
    ],
  };
  const arrival = Duration(milliseconds: 800);

  Future<int> firstSound(ChiffRubato? rubato) async {
    final session = ChiffSession({'sample_rate': rate});
    final timeline = ChiffTimeline(rate)
      ..addTrack(session, {
        'instrument': {'claves': <String, Object?>{}},
        'style': 'hits',
        'events': [
          {
            'hit': {'start': arrival.inMicroseconds},
          },
        ],
      }, rubato: rubato);
    session.dispose();
    await timeline.render();
    final mixer = timeline.mixer();
    final out = Float32List(timeline.samples);
    mixer
      ..fill(out)
      ..dispose();
    timeline.dispose();
    return out.indexWhere((sample) => sample != 0);
  }

  test('moves a track and tells where to', () async {
    final rubato = ChiffRubato(melody(), strength: 1);
    final played = rubato.at(arrival);
    expect(played, greaterThan(arrival));
    expect(rubato.at(Duration.zero), Duration.zero);
    final moved = await firstSound(rubato) - await firstSound(null);
    expect(moved, closeTo((played - arrival).inMicroseconds * rate / 1e6, 1));
    rubato.dispose();
    expect(() => rubato.at(arrival), throwsStateError);
    expect(firstSound(rubato), throwsStateError);
  });

  test('takes its style', () {
    const end = Duration(seconds: 2);
    Duration ends({bool slow = true, double strength = 1}) {
      final rubato = ChiffRubato(
        melody(),
        strength: strength,
        slowEnding: slow,
        melodyLead: Duration.zero,
      );
      final at = rubato.at(end);
      rubato.dispose();
      return at;
    }

    expect(ends(), greaterThan(end));
    expect(ends(slow: false), end);
    expect(ends(strength: 0), end);
  });

  test('names the note it cannot read', () {
    expect(
      () => ChiffRubato(melody(key: 300)),
      throwsA(
        isA<ChiffException>()
            .having((e) => e.error, 'error', ChiffError.invalidKey)
            .having((e) => (e.track, e.event), 'place', (0, 2)),
      ),
    );
  });

  test('plays an expression as strongly as asked', () {
    final session = ChiffSession({'sample_rate': rate});
    List<double> gains(Object? expression) {
      final plans = session.plan(melody(expression: expression));
      final gains = [for (final p in plans.tracks[0].placements) p.gain];
      plans.dispose();
      return gains;
    }

    Object strength(double strength) => {
      'improvised': {'strength': strength},
    };
    expect(gains(strength(0)), gains(null));
    expect(gains(strength(0.5)), gains('improvised'));
    expect(gains(strength(1)), isNot(gains('improvised')));
    session.dispose();
  });
}

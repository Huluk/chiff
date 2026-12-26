import 'package:chiff/chiff.dart';
import 'package:test/test.dart';

void main() {
  Map<String, Object?> melody({int key = 77, String instrument = 'piano'}) => {
    'instrument': {instrument: <String, Object?>{}},
    'style': 'melody',
    'events': [
      for (final (key, start) in [(key, 0), (76, 2000000)])
        {
          'note': {
            'pitch': {'key': key},
            'start': start,
            'length': 2000000,
          },
        },
    ],
  };
  const bars = {
    'bars': [0, 2000000, 4000000],
    'beats': 4,
    'figure': 'held',
  };
  const given = {
    ...bars,
    'key': {'tonic': 2, 'mode': 'dorian'},
    'chords': [
      [
        0,
        {'root': 2, 'kind': 'minor'},
      ],
      [
        2000000,
        {'root': 0, 'kind': 'major'},
      ],
    ],
  };

  test('writes the chords given', () {
    final events = scoreLeftHand(melody(), given);
    final notes = [for (final event in events) event['note']! as Map];
    expect(
      [
        for (final note in notes)
          (note['start'], (note['pitch'] as Map)['key'] as int),
      ],
      [
        for (final (start, keys) in [
          (0, [50, 53, 57]),
          (1000000, [50, 53, 57]),
          (2000000, [48, 52, 55]),
          (3000000, [48, 52, 55]),
        ])
          for (final key in keys) (start, key),
      ],
    );
    expect(notes.map((note) => note['hand']).toSet(), {'lower'});
  });

  test('writes events a track takes', () {
    final session = ChiffSession({'sample_rate': 24000});
    List<int> starts(Map<String, Object?> track) {
      final plans = session.plan(track);
      final starts = [for (final p in plans.tracks[0].placements) p.at];
      plans.dispose();
      return starts;
    }

    final song = melody();
    final both = {
      ...song,
      'style': {
        'harmony': {'lead': 'highest'},
      },
      'events': [
        ...song['events']! as List<Object?>,
        ...scoreLeftHand(song, bars),
      ],
    };
    expect(
      starts(both),
      starts({
        ...song,
        'left_hand': {'improvised': bars},
      }),
    );
    expect(starts(both).length, greaterThan(starts(song).length));
    session.dispose();
  });

  test('writes a right hand, and a left one under both', () {
    final session = ChiffSession({'sample_rate': 24000});
    List<(int, double)> placed(Map<String, Object?> track) {
      final plans = session.plan(track);
      final placed = [
        for (final p in plans.tracks[0].placements) (p.at, p.gain),
      ];
      plans.dispose();
      return placed;
    }

    Map<String, Object?> add(
      Map<String, Object?> track,
      List<Map<String, Object?>> events,
    ) => {
      ...track,
      'style': {
        'harmony': {'lead': 'highest'},
      },
      'events': [...track['events']! as List<Object?>, ...events],
    };

    final right = {...given, 'amount': 0.9}..remove('figure');
    final song = melody();
    final added = scoreRightHand(song, right);
    expect(added, isNotEmpty);
    expect(scoreRightHand(song, {...right, 'amount': 0}), isEmpty);
    expect(added.map((event) => (event['note']! as Map)['hand']).toSet(), {
      'upper',
    });
    final fuller = add(song, added);
    final asked = {
      ...song,
      'right_hand': {'improvised': right},
    };
    expect(placed(asked), unorderedEquals(placed(fuller)));
    expect(
      placed({
        ...asked,
        'left_hand': {'improvised': given},
      }),
      unorderedEquals(placed(add(fuller, scoreLeftHand(fuller, given)))),
    );
    session.dispose();
  });

  test('writes no right hand for a harp, nor one it cannot read', () {
    expect(
      scoreRightHand(melody(instrument: 'harp'), {
        'bars': [0, 4000000],
        'beats': 4,
      }),
      isEmpty,
    );
    expect(
      () => scoreRightHand(melody(), bars),
      throwsA(
        isA<ChiffException>().having(
          (e) => e.error,
          'error',
          ChiffError.badJson,
        ),
      ),
    );
  });

  test('writes nothing for a flute', () {
    expect(scoreLeftHand(melody(instrument: 'flute'), given), isEmpty);
  });

  test('names what it cannot read', () {
    expect(
      () => scoreLeftHand(melody(key: 300), bars),
      throwsA(
        isA<ChiffException>()
            .having((e) => e.error, 'error', ChiffError.invalidKey)
            .having((e) => (e.track, e.event), 'place', (0, 0)),
      ),
    );
    expect(
      () => scoreLeftHand(melody(), {...bars, 'key': 'C'}),
      throwsA(
        isA<ChiffException>().having(
          (e) => e.error,
          'error',
          ChiffError.badJson,
        ),
      ),
    );
  });
}

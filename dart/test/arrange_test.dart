import 'package:chiff/chiff.dart';
import 'package:test/test.dart';

import 'loaded.dart';
import 'played.dart';

/// The same but for the last bits, by the order notes are summed in.
Matcher sounds(List<double> want) => pairwiseCompare<double, double>(
  want,
  (want, got) => (got - want).abs() < 1e-6,
  'within 1e-6 of',
);

void main() {
  loadBeforeTests();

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
    'key': {'tonic': 2, 'mode': 'dorian'},
  };
  const given = {
    ...bars,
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
    final events = arrangeLeftHand(melody(), given);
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
    final song = melody();
    final both = {
      ...song,
      'style': {
        'harmony': {'lead': 'highest'},
      },
      'events': [
        ...song['events']! as List<Object?>,
        ...arrangeLeftHand(song, bars),
      ],
    };
    expect(
      played(both),
      played({
        ...song,
        'left_hand': {'improvised': bars},
      }),
    );
    expect(played(both), isNot(played(song)));
  });

  test('writes a right hand, and a left one under both', () {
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
    final added = arrangeRightHand(song, right);
    expect(added, isNotEmpty);
    expect(arrangeRightHand(song, {...right, 'amount': 0}), isEmpty);
    expect(added.map((event) => (event['note']! as Map)['hand']).toSet(), {
      'upper',
    });
    final fuller = add(song, added);
    final asked = {
      ...song,
      'right_hand': {'improvised': right},
    };
    expect(played(asked), sounds(played(fuller)));
    expect(
      played({
        ...asked,
        'left_hand': {'improvised': given},
      }),
      sounds(played(add(fuller, arrangeLeftHand(fuller, given)))),
    );
  });

  test('writes the voice a right hand names', () {
    final hand = {...given}..remove('figure');
    final song = melody(instrument: 'organ');
    final usual = arrangeRightHand(song, hand);
    expect(usual, isNotEmpty);
    expect(arrangeRightHand(song, {...hand, 'figure': 'second_voice'}), usual);
    expect(
      arrangeRightHand(song, {...hand, 'figure': 'moving_voice'}),
      isNot(usual),
    );
  });

  test('returns the ornaments chosen, to give them back', () {
    final song = melody(instrument: 'harp');
    final asked = {
      ...song,
      'ornaments': {
        'improvised': {'bars': bars['bars'], 'beats': 4, 'amount': 1},
      },
    };
    final chosen = findOrnaments(asked);
    expect(chosen, isNotEmpty);
    expect(
      played({
        ...song,
        'ornaments': {
          'given': [
            for (final (event, ornament) in chosen) [event, ornament],
          ],
        },
      }),
      played(asked),
    );
    expect(findOrnaments(song), isEmpty);
    expect(
      () => findOrnaments(melody(key: 300)),
      throwsA(isA<ChiffException>().having((e) => e.event, 'event', 0)),
    );
  });

  final refusesTheHand = throwsA(
    isA<ChiffException>()
        .having((e) => e.error, 'error', ChiffError.invalidHand)
        .having((e) => (e.track, e.event), 'place', (0, null)),
  );

  test('refuses a right hand for a flute, and one it cannot read', () {
    expect(
      () => arrangeRightHand(
        melody(instrument: 'flute'),
        {...bars}..remove('figure'),
      ),
      refusesTheHand,
    );
    expect(
      () => arrangeRightHand(melody(), bars),
      throwsA(
        isA<ChiffException>().having(
          (e) => e.error,
          'error',
          ChiffError.badJson,
        ),
      ),
    );
  });

  test('has a guitar accompany its tune, and no other instrument', () {
    final request = {...bars}..remove('figure');
    final song = melody(instrument: 'guitar');
    final added = arrangeFingerstyle(song, request);
    expect(added, isNotEmpty);
    final both = {
      ...song,
      'style': {
        'harmony': {'lead': 'highest'},
      },
      'events': [...song['events']! as List<Object?>, ...added],
    };
    expect(
      played(both),
      played({
        ...song,
        'fingerstyle': {'improvised': request},
      }),
    );
    expect(() => arrangeFingerstyle(melody(), request), refusesTheHand);
    expect(() => arrangeLeftHand(song, request), refusesTheHand);
  });

  test('refuses a left hand for a flute', () {
    expect(
      () => arrangeLeftHand(melody(instrument: 'flute'), given),
      refusesTheHand,
    );
  });

  test('finds chords for a tune', () {
    final tune = {
      'key': {'tonic': 7, 'mode': 'mixolydian'},
      'quarter': 480,
      'notes': [
        for (final (i, key) in [
          ...[67, 71, 74, 71, 72, 76, 79, 76],
          ...[65, 69, 65, 62, 67],
        ].indexed)
          {'key': key, 'start': i * 480, 'length': 480},
      ],
    };
    final chords = findChords(tune);
    expect(
      [for (final (tick, chord) in chords) (tick, chord['root'])],
      [(0, 7), (1920, 0), (3840, 2), (5760, 7)],
    );
    expect(
      [for (final (_, chord) in chords) chord['kind']],
      ['major', 'major', 'minor', 'major'],
    );
    expect(findChords({...tune, 'notes': <Object?>[]}), isEmpty);
    expect(
      () => findChords({...tune, 'key': 'G'}),
      throwsA(
        isA<ChiffException>().having(
          (e) => e.error,
          'error',
          ChiffError.badJson,
        ),
      ),
    );
    expect(
      () => findChords({...tune, 'end': 480}),
      throwsA(
        isA<ChiffException>().having(
          (e) => e.error,
          'error',
          ChiffError.invalidTune,
        ),
      ),
    );
  });

  test('finds the keys to play chords on', () {
    final chords = [
      {'root': 0, 'kind': 'major'},
      {'root': 9, 'kind': 'minor'},
    ];
    expect(findVoicings(chords), [
      [48, 52, 55, 60],
      [45, 52, 57, 60],
    ]);
    expect(findVoicings([]), isEmpty);
    expect(
      () => findVoicings([
        {'root': 0, 'kind': 'sus'},
      ]),
      throwsA(
        isA<ChiffException>().having(
          (e) => e.error,
          'error',
          ChiffError.badJson,
        ),
      ),
    );
  });

  test('finds the key of a tune', () {
    final keys = [62, 65, 69, 71, 69, 72, 69, 67, 65, 64, 62];
    final tune = {
      'quarter': 480,
      'notes': [
        for (final (i, key) in keys.indexed)
          {'key': key, 'start': i * 480, 'length': 480},
      ],
    };
    expect(findKey(tune), {'tonic': 2, 'mode': 'dorian'});
    expect(findKey({...tune, 'signature': -1}), {'tonic': 2, 'mode': 'minor'});
    expect(findKey({...tune, 'notes': <Object?>[]}), isNull);
    expect(
      () => findKey({...tune, 'signature': 8}),
      throwsA(
        isA<ChiffException>().having(
          (e) => e.error,
          'error',
          ChiffError.invalidTune,
        ),
      ),
    );
  });

  test('strums a tune by its chords', () {
    final tune = {
      'quarter': 480,
      'metre': {'beats': 3, 'unit': 4},
      'notes': [
        for (var i = 0; i < 6; i++)
          {'key': 60, 'start': i * 480, 'length': 480},
      ],
    };
    const c = {'root': 0, 'kind': 'major'}, g = {'root': 7, 'kind': '7'};
    final chords = [
      [0, c],
      [1440, g],
    ];
    final strums = arrangeStrums(tune, {'chords': chords});
    expect(
      [for (final s in strums) (s['start'], s['direction'])],
      [
        (0, 'rising'),
        (480, 'rising'),
        (960, 'rising'),
        (1200, 'falling'),
        (1440, 'rising'),
        (1920, 'rising'),
        (2400, 'rising'),
      ],
    );
    expect(strums.first['keys'], findGrip(c));
    expect(strums[4]['keys'], findGrip(g));
    expect(strums.last['length'], 480);
    final rock = arrangeStrums(tune, {'chords': chords, 'style': 'rock'});
    expect([for (final s in rock.take(4)) s['palm_mute']], [50, 50, null, 50]);
    final tuning = {
      'table': {
        'twelve': [0, 0, 0, 0, 0, 0, 0, -20, 0, 0, 0, 0],
      },
    };
    expect(findGrip(c, tuning: tuning), [48, 52]);
    final early = {'chords': chords, 'from': -480, 'tuning': tuning};
    expect(arrangeStrums(tune, early).first, {
      'keys': [48, 52],
      'start': -480,
      'length': 240,
      'direction': 'rising',
      'gain_db': -3.1,
      'emphasis': -0.1,
    });
    expect(arrangeStrums(tune, {'chords': <Object?>[]}), isEmpty);
    expect(
      () => arrangeStrums(tune, {}),
      throwsA(
        isA<ChiffException>().having(
          (e) => e.error,
          'error',
          ChiffError.badJson,
        ),
      ),
    );
  });

  test('finds the downbeat of a tune', () {
    var start = 0;
    final notes = <Object?>[];
    for (final (key, length) in [
      ...[(55, 480), (60, 960), (64, 480), (67, 480), (60, 1920)],
    ]) {
      notes.add({'key': key, 'start': start, 'length': length});
      start += length;
    }
    expect(findDownbeat({'quarter': 480, 'notes': notes}), 480);
    expect(
      () => findDownbeat({'quarter': 5, 'notes': notes}),
      throwsA(
        isA<ChiffException>().having(
          (e) => e.error,
          'error',
          ChiffError.invalidTune,
        ),
      ),
    );
  });

  test('names what it cannot read', () {
    expect(
      () => arrangeLeftHand(melody(key: 300), bars),
      throwsA(
        isA<ChiffException>()
            .having((e) => e.error, 'error', ChiffError.invalidKey)
            .having((e) => (e.track, e.event), 'place', (0, 0)),
      ),
    );
    expect(
      () => arrangeLeftHand(melody(), {...bars, 'key': 'C'}),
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

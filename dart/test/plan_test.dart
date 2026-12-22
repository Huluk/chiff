import 'dart:collection';
import 'dart:convert';
import 'dart:ffi';
import 'dart:io';
import 'dart:typed_data';

import 'package:chiff/chiff.dart';
import 'package:chiff/src/plan.dart' show knownIndex;
import 'package:test/test.dart';

/// Whether this is the fixtures' platform, where libm matches theirs.
final _exact = Abi.current() == Abi.macosArm64;

double _f64(String hex) =>
    (ByteData(8)..setUint64(0, int.parse(hex, radix: 16))).getFloat64(0);

double _f32(String hex) =>
    (ByteData(4)..setUint32(0, int.parse(hex, radix: 16))).getFloat32(0);

String _hex(double sample) => (ByteData(
  4,
)..setFloat32(0, sample)).getUint32(0).toRadixString(16).padLeft(8, '0');

String _fnv(Float32List samples) {
  var hash = 0xcbf29ce484222325;
  for (final byte in samples.buffer.asUint8List(
    samples.offsetInBytes,
    samples.lengthInBytes,
  )) {
    hash = (hash ^ byte) * 0x100000001b3;
  }
  String half(int bits) => bits.toRadixString(16).padLeft(8, '0');
  return half(hash >>> 32) + half(hash & 0xffffffff);
}

/// The first of [want] (f32 bits) that [got] from [from] misses: bit for
/// bit on the fixtures' platform, elsewhere by more than 2^-20.
String? _miss(Float32List got, int from, List<String> want) {
  for (var k = 0; k < want.length; k++) {
    final (g, w) = (got[from + k], _f32(want[k]));
    final same = _exact ? _hex(g) == want[k] : (g - w).abs() <= 1 / (1 << 20);
    if (!same) return 'sample ${from + k}: $g against $w';
  }
  return null;
}

List<List<String>> _lines(String path) => [
  for (final line in File(path).readAsLinesSync())
    if (line.isNotEmpty && !line.startsWith('#')) line.split(' '),
];

Placement _placement(List<String> f) {
  final skip = f[3].split(':');
  final on = f[9].split(':').map(int.tryParse).toList();
  return Placement(
    clip: int.parse(f[1]),
    at: int.parse(f[2]),
    skip: skip[0] == 'rising'
        ? SkipRisingFrom(from: int.parse(skip[1]), within: int.parse(skip[2]))
        : SkipAt(int.parse(skip[0])),
    count: int.parse(f[4]),
    fadeOut: int.parse(f[5]),
    gain: _f64(f[6]),
    level: _f64(f[7]),
    glides: [
      if (f[8] != '-')
        for (final g in f[8].split(','))
          Glide(
            at: int.parse(g.split(':')[0]),
            over: int.parse(g.split(':')[1]),
            to: _f64(g.split(':')[2]),
          ),
    ],
    goesOn: f[9] == '-'
        ? null
        : GoesOn(clip: on[0]!, from: on[1]!, over: on[2]!),
  );
}

Float32List _mixed(TrackPlan plan, List<Float32List> clips, int from, int to) {
  final out = Float32List(to - from);
  mixSpan(plan, clips, from, out);
  return out;
}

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

/// Placements that count how often one is read.
final class _Counted extends ListBase<Placement> {
  final List<Placement> _of;
  int reads = 0;

  _Counted(this._of);

  @override
  int get length => _of.length;

  @override
  set length(int length) => throw UnsupportedError('fixed');

  @override
  Placement operator [](int index) {
    reads++;
    return _of[index];
  }

  @override
  void operator []=(int index, Placement value) =>
      throw UnsupportedError('fixed');
}

void main() {
  test('mixes as mix.txt, whole and by stretches', () {
    final lines = _lines('../crates/chiff/fixtures/mix.txt');
    var cases = 0;
    for (var l = 0; l < lines.length; cases++) {
      final head = lines[l++];
      expect(head[0], 'case');
      final clips = <Float32List>[];
      final placements = <Placement>[];
      final spans = <List<String>>[];
      for (; l < lines.length && lines[l][0] != 'case'; l++) {
        final line = lines[l];
        switch (line[0]) {
          case 'layer':
            clips.add(Float32List.fromList(line.skip(1).map(_f32).toList()));
          case 'place':
            placements.add(_placement(line));
          case 'span':
            spans.add(line);
        }
      }
      final plan = TrackPlan(
        sampleRate: 48000,
        samples: int.parse(head[2]),
        clips: const [],
        placements: placements,
        fade: head[3] == '-'
            ? null
            : TrackFade(from: int.parse(head[3]), over: int.parse(head[4])),
      );
      for (final span in spans) {
        final (from, to) = (int.parse(span[1]), int.parse(span[2]));
        final middle = (from + to) ~/ 2;
        final whole = _mixed(plan, clips, from, to);
        final halves = Float32List.fromList([
          ..._mixed(plan, clips, from, middle),
          ..._mixed(plan, clips, middle, to),
        ]);
        for (final got in [whole, halves]) {
          expect(got, hasLength(span.length - 3));
          expect(_miss(got, 0, span.sublist(3)), isNull, reason: head[1]);
        }
      }
    }
    expect(cases, 7);
  });

  test('mixes a span reading only the placements that sound in it', () {
    final placements = _Counted([
      for (var i = 0; i < 1000; i++)
        Placement(
          clip: 0,
          at: 10 * i,
          skip: const SkipAt(0),
          count: 5,
          gain: 1,
          level: 1,
          fadeOut: 0,
        ),
    ]);
    final plan = TrackPlan(
      sampleRate: 8000,
      samples: 9995,
      clips: const [],
      placements: placements,
    );
    placements.reads = 0;
    final out = _mixed(
      plan,
      [Float32List(5)..fillRange(0, 5, 0.5)],
      5000,
      5010,
    );
    expect(out, [...List.filled(5, 0.5), ...List.filled(5, 0.0)]);
    expect(placements.reads, 2);
  });

  test('mixes a long placement past a later one that ends sooner', () {
    Placement place(int clip, int at, int count) => Placement(
      clip: clip,
      at: at,
      skip: const SkipAt(0),
      count: count,
      gain: 1,
      level: 1,
      fadeOut: 0,
    );
    final plan = TrackPlan(
      sampleRate: 8000,
      samples: 100,
      clips: const [],
      placements: [place(0, 0, 100), place(1, 10, 5)],
    );
    final out = _mixed(
      plan,
      [Float32List(100)..fillRange(0, 100, 0.25), Float32List(5)],
      50,
      60,
    );
    expect(out, List.filled(10, 0.25));
  });

  test('plans a piece through JSON and mixes it as the Rust plan', () async {
    final piece =
        jsonDecode(
              File('../crates/chiff-c/fixtures/piece.json').readAsStringSync(),
            )
            as Map<String, Object?>;
    final session = ChiffSession(piece['session']! as Map<String, Object?>);
    final plans = session.planAll([
      for (final track in piece['tracks']! as List<Object?>)
        track! as Map<String, Object?>,
    ]);
    session.dispose();
    final want = _lines('../crates/chiff-c/fixtures/piece.txt');
    expect(plans.tracks, hasLength(want.length));
    for (final (t, plan) in plans.tracks.indexed) {
      final f = want[t];
      expect(
        [plan.clips.length, plan.placements.length, plan.samples],
        [for (final field in f.sublist(2, 5)) int.parse(field)],
      );
      final clips = await Future.wait([
        for (final (i, clip) in plan.clips.indexed)
          plans.render(t, i).then((samples) {
            expect(samples, hasLength(clip.samples));
            return samples;
          }),
      ]);
      final out = _mixed(plan, clips, 0, plan.samples);
      if (_exact) expect(_fnv(out), f[5], reason: 'track $t');
      final middle = int.parse(f[22]);
      for (final (from, at) in [(0, 6), (middle, 23), (out.length - 16, 39)]) {
        expect(_miss(out, from, f.sublist(at, at + 16)), isNull);
      }
    }
    plans.dispose();
  });

  test('reads SIZE_MAX of 4 and 8 bytes as an index not known', () {
    expect([knownIndex(-1, 8), knownIndex(0xffffffff, 4)], [null, null]);
    expect([knownIndex(0xffffffff, 8), knownIndex(3, 4)], [0xffffffff, 3]);
  });

  test('throws the code, message and place of what chiff refuses', () {
    final session = ChiffSession({'sample_rate': 24000});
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
      () => session.planAll([_harp, late]),
      refused(ChiffError.invalidStart, 1, 1),
    );
    expect(() => session.plan(late), refused(ChiffError.invalidStart, 0, 1));
    expect(() => session.plan(voice), refused(ChiffError.unsupported, 0, null));
    expect(
      () => session.planAll([{}]),
      refused(ChiffError.badJson, null, null),
    );
    session.dispose();
    expect(() => session.plan(_harp), throwsStateError);
    expect(
      () => ChiffSession({'sample_rate': 4000}),
      refused(ChiffError.invalidSampleRate, null, null),
    );
  });

  test('frees the plans once disposed and no render runs', () async {
    final session = ChiffSession({'sample_rate': 24000});
    final plans = session.plan(_harp);
    session.dispose();
    expect(plans.render(1, 0), throwsRangeError);
    expect(plans.render(0, 1), throwsRangeError);
    final rendering = plans.render(0, 0);
    plans.dispose();
    expect(
      await rendering,
      hasLength(plans.tracks.single.clips.single.samples),
    );
    expect(plans.render(0, 0), throwsStateError);
    plans.dispose();
  });
}

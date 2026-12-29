import 'dart:convert';
import 'dart:typed_data';

import 'package:chiff/chiff.dart';
import 'package:test/test.dart';

import 'loaded.dart';

double _f32(String hex) =>
    (ByteData(4)..setUint32(0, int.parse(hex, radix: 16))).getFloat32(0);

/// The first of [want] (f32 bits) that [got] from [from] misses by more
/// than 2^-20.
String? _miss(Float32List got, int from, List<String> want) {
  for (var k = 0; k < want.length; k++) {
    final (g, w) = (got[from + k], _f32(want[k]));
    if ((g - w).abs() > 1 / (1 << 20)) {
      return 'sample ${from + k}: $g against $w';
    }
  }
  return null;
}

Uint32List _bits(Float32List samples) => Uint32List.sublistView(samples);

Float32List _read(ChiffMixer mixer, int size) {
  final out = Float32List(mixer.samples);
  for (var at = 0; at < out.length; at += size) {
    final end = at + size < out.length ? at + size : out.length;
    expect(mixer.fill(Float32List.sublistView(out, at, end)), end - at);
  }
  return out;
}

double _peak(Float32List samples) =>
    samples.fold(0, (p, s) => s.abs() > p ? s.abs() : p);

Matcher _refused(ChiffError error) =>
    throwsA(isA<ChiffException>().having((e) => e.error, 'error', error));

void main() {
  late int rate;
  late String mixed;
  late Map<String, Object?> sessionJson;
  late List<Map<String, Object?>> tracks;

  setUpAll(() async {
    final served = await serve();
    await loadChiff(module: served['chiff.js']);
    mixed = served.mixed;
    final piece = jsonDecode(served.piece) as Map<String, Object?>;
    sessionJson = piece['session']! as Map<String, Object?>;
    tracks = (piece['tracks']! as List<Object?>).cast();
    rate = sessionJson['sample_rate']! as int;
  });

  ChiffTimeline onDemand({
    ChiffTimeline? from,
    Iterable<int>? only,
    bool unlimited = false,
    double gainDb = 0,
  }) {
    final timeline = from == null
        ? ChiffTimeline(rate, unlimited: unlimited)
        : ChiffTimeline.sharing(from);
    final session = ChiffSession(sessionJson);
    for (final (t, track) in tracks.indexed) {
      if (only == null || only.contains(t)) {
        timeline.addTrack(session, track, gainDb: gainDb);
      }
    }
    session.dispose();
    return timeline;
  }

  ChiffTimeline piece({required bool unlimited, double gainDb = 0}) =>
      onDemand(unlimited: unlimited, gainDb: gainDb)..renderSync();

  test('renders tracks while they are read, as if rendered before', () async {
    final whole = piece(unlimited: false);
    final want = whole.mixer();
    final expected = _read(want, 4801);
    final timeline = onDemand();
    expect(timeline.samples, whole.samples);
    expect(timeline.held, whole.held);
    expect(timeline.leadIn, whole.leadIn);
    expect(timeline.leadIn, inExclusiveRange(0, rate ~/ 10));
    expect(timeline.sampleAt(Duration.zero), timeline.leadIn);
    expect(timeline.held, inExclusiveRange(0, timeline.samples));
    expect(timeline.readyTo(), 0);
    expect(await timeline.ready(const Duration(milliseconds: 1)), isFalse);
    expect(await timeline.measure(), isNull);

    final mixer = timeline.mixer();
    final got = Float32List(expected.length);
    expect(mixer.fill(Float32List(100)), 0);
    final done = timeline.render();
    expect(
      () => timeline.addAudio(ChiffAudio(Float32List(1), rate)),
      throwsStateError,
    );
    var at = 0;
    while (at < got.length) {
      expect(
        await timeline.ready(const Duration(milliseconds: 100), from: at),
        isTrue,
      );
      final to = timeline.readyTo(from: at);
      expect(mixer.fill(Float32List.sublistView(got, at, to)), to - at);
      at = to;
    }
    await done;
    expect(_bits(got), _bits(expected));
    expect(timeline.readyTo(), timeline.samples);
    expect(await timeline.ready(const Duration(days: 1)), isTrue);
    await timeline.render();

    final fewer = onDemand(from: timeline, only: [0, 3]);
    timeline.dispose();
    expect(fewer.readyTo(), fewer.samples);
    for (final free in [
      whole.dispose,
      want.dispose,
      mixer.dispose,
      fewer.dispose,
    ]) {
      free();
    }
  });

  test('renders in this isolate, as in others', () async {
    final others = onDemand();
    final done = others.render();
    expect(others.renderSync, throwsStateError);
    await done;
    final timeline = onDemand()..renderSync();
    expect(timeline.readyTo(), timeline.samples);
    final want = others.mixer();
    final got = timeline.mixer();
    expect(_bits(_read(got, 4801)), _bits(_read(want, 4801)));
    timeline.renderSync();
    timeline.dispose();
    expect(timeline.renderSync, throwsStateError);
    for (final free in [others.dispose, want.dispose, got.dispose]) {
      free();
    }
  });

  test('goes on from where a seek went, and renders the rest', () async {
    final timeline = onDemand();
    final last = timeline.samples - 10;
    final done = timeline.render(workers: 1);
    expect(timeline.render(from: last), same(done));
    expect(await timeline.ready(const Duration(seconds: 1), from: last), true);
    await done;
    expect(timeline.readyTo(), timeline.samples);
    expect(() => timeline.render(from: -1), throwsRangeError);
    expect(() => timeline.render(workers: 0), throwsRangeError);
    timeline.dispose();
  });

  test('estimates how loud a track is before it is rendered', () async {
    for (var t = 0; t < tracks.length; t++) {
      final alone = onDemand(only: [t], unlimited: true);
      final estimate = alone.estimate();
      await alone.render();
      final measured = await alone.measure();
      expect(estimate, closeTo(measured!.loudest, 2), reason: '$t');
      alone.dispose();
    }
  });

  test('stops rendering once disposed', () async {
    final timeline = onDemand();
    final done = timeline.render();
    final ready = timeline.ready(const Duration(days: 1));
    timeline.dispose();
    expect(await ready, isFalse);
    await done;
    expect(timeline.render, throwsStateError);
    expect(timeline.readyTo, throwsStateError);
    expect(timeline.measure, throwsStateError);
  });

  test('names the event of a track it cannot plan', () {
    final timeline = ChiffTimeline(rate);
    final session = ChiffSession({'sample_rate': rate});
    Map<String, Object?> track(int start) => {
      'instrument': {'harp': <String, Object?>{}},
      'style': 'strums',
      'events': [
        {
          'note': {
            'pitch': {'key': 60},
            'start': start,
            'length': 500000,
          },
        },
      ],
    };
    expect(
      () => timeline.addTrack(session, track(-1)),
      throwsA(
        isA<ChiffException>()
            .having((e) => e.error, 'error', ChiffError.invalidStart)
            .having((e) => (e.track, e.event), 'place', (0, 0)),
      ),
    );
    expect(
      () => timeline.addTrack(session, track(0), gainDb: 100),
      _refused(ChiffError.invalidGain),
    );
    expect(timeline.samples, 0);
    session.dispose();
    expect(() => timeline.addTrack(session, track(0)), throwsStateError);
    timeline.dispose();
  });

  test('plays each track of a piece as the Rust API', () {
    final want = [
      for (final line in const LineSplitter().convert(mixed))
        if (!line.startsWith('#')) line.split(' '),
    ];
    expect(tracks, hasLength(want.length));
    for (final (t, f) in want.indexed) {
      final timeline = onDemand(only: [t], unlimited: true)..renderSync();
      final mixer = timeline.mixer();
      timeline.dispose();
      expect(mixer.sampleRate, rate);
      final out = _read(mixer, 4801);
      mixer.dispose();
      expect(out, hasLength(int.parse(f[2])));
      final middle = int.parse(f[20]);
      for (final (from, at) in [(0, 4), (middle, 21), (out.length - 16, 37)]) {
        expect(_miss(out, from, f.sublist(at, at + 16)), isNull);
      }
    }
  });

  test('holds the peak, the same from any start, silent past its end', () {
    final loud = piece(unlimited: true, gainDb: 9);
    final held = piece(unlimited: false, gainDb: 9);
    final (free, limited) = (loud.mixer(), held.mixer());
    expect(_peak(_read(free, 1024)), greaterThan(0.89));
    final whole = _read(limited, 1024);
    expect(_peak(whole), lessThanOrEqualTo(0.89));
    expect(limited.position, whole.length);

    limited.seek(20001);
    final block = Float32List(700);
    expect(limited.fill(block), 700);
    expect(_bits(block), _bits(whole.sublist(20001, 20701)));
    limited.seek(whole.length - 10);
    expect(limited.fill(block), 10);
    expect(block.skip(10), everyElement(0));
    expect(() => limited.seek(-1), throwsRangeError);
    for (final free in [
      loud.dispose,
      held.dispose,
      free.dispose,
      limited.dispose,
    ]) {
      free();
    }
  });

  test('measures the peak a mixer gives', () async {
    for (final unlimited in [false, true]) {
      final timeline = piece(unlimited: unlimited, gainDb: 9);
      final mixer = timeline.mixer();
      final peak = await timeline.peak();
      expect(peak, _peak(_read(mixer, 4801)));
      expect(peak, unlimited ? greaterThan(0.89) : lessThanOrEqualTo(0.89));
      mixer.dispose();
      timeline.dispose();
    }
    final empty = ChiffTimeline(rate);
    expect(await empty.peak(), 0);
    empty.dispose();
  });

  test('adds nothing while it measures, and is freed after', () async {
    final timeline = piece(unlimited: true);
    final session = ChiffSession(sessionJson);
    final audio = ChiffAudio(Float32List.fromList([-4]), rate);
    final peaks = [timeline.peak(), timeline.peak()];
    expect(() => timeline.addAudio(audio), throwsStateError);
    expect(() => timeline.addTrack(session, tracks.first), throwsStateError);
    session.dispose();
    final [peak, again] = await Future.wait(peaks);
    expect(again, peak);
    expect(peak, lessThan(3));
    timeline.addAudio(audio);
    expect(await timeline.peak(), greaterThan(3));

    final measuring = timeline.peak();
    timeline
      ..dispose()
      ..dispose();
    expect(timeline.peak(), throwsStateError);
    expect(() => timeline.addAudio(audio), throwsStateError);
    expect(() => timeline.samples, throwsStateError);
    expect(await measuring, greaterThan(3));
    timeline.dispose();
    audio.dispose();
  });

  test('adds audio at its start and gain, shared and freed early', () {
    final timeline = ChiffTimeline(48000);
    final click = ChiffAudio(Float32List.fromList([0.5, -0.25]), 48000);
    timeline
      ..addAudio(click)
      ..addAudio(click, at: const Duration(microseconds: 100), gainDb: -120);
    click.dispose();
    expect(timeline.samples, 6);
    expect(timeline.sampleAt(const Duration(milliseconds: 1)), 48);
    final mixer = timeline.mixer();
    final out = Float32List(8);
    expect(mixer.fill(out), 6);
    expect(out.take(4), [0.5, -0.25, 0, 0]);
    expect(out[4], closeTo(0.5e-6, 1e-12));
    expect(out.skip(6), [0, 0]);
    mixer.dispose();
    timeline.dispose();
  });

  test('adds a track of no events and audio of no samples', () {
    final session = ChiffSession({'sample_rate': rate});
    final timeline = ChiffTimeline(rate);
    final silence = ChiffAudio(Float32List(0), rate);
    timeline
      ..addTrack(session, {
        'instrument': {'harp': <String, Object?>{}},
        'style': 'melody',
        'events': <Object?>[],
      })
      ..addAudio(silence, at: const Duration(seconds: 1));
    expect(timeline.samples, 0);
    session.dispose();
    silence.dispose();
    timeline.dispose();
  });

  test('throws for what does not fit and once disposed', () {
    final timeline = ChiffTimeline(rate);
    final audio = ChiffAudio(Float32List(3), rate);
    final other = ChiffAudio(Float32List(3), rate * 2);
    expect(
      () => timeline.addAudio(other),
      _refused(ChiffError.invalidSampleRate),
    );
    expect(
      () => timeline.addAudio(audio, at: const Duration(seconds: -1)),
      _refused(ChiffError.invalidStart),
    );
    expect(
      () => timeline.addAudio(audio, gainDb: double.infinity),
      _refused(ChiffError.invalidGain),
    );
    expect(
      () => ChiffAudio(Float32List.fromList([double.nan]), rate),
      _refused(ChiffError.invalidAudio),
    );
    expect(() => ChiffTimeline(4000), _refused(ChiffError.invalidSampleRate));
    expect(() => ChiffTimeline(-1), throwsRangeError);
    expect(() => ChiffTimeline(0x100000000), throwsRangeError);
    expect(timeline.samples, 0);

    final mixer = timeline.mixer();
    expect(mixer.fill(Float32List(0)), 0);
    for (final free in [mixer.dispose, audio.dispose, other.dispose]) {
      free();
      free();
    }
    expect(() => mixer.fill(Float32List(1)), throwsStateError);
    expect(() => timeline.addAudio(audio), throwsStateError);
    timeline.dispose();
    timeline.dispose();
    expect(timeline.mixer, throwsStateError);
  });

  test('rings on in a room, and as before without it', () {
    List<double> mixed(ChiffTimeline timeline) {
      final mixer = timeline.mixer();
      final out = Float32List(mixer.samples);
      expect(mixer.fill(out), out.length);
      mixer.dispose();
      return out;
    }

    final click = ChiffAudio(Float32List.fromList([1]), rate);
    final timeline = ChiffTimeline(rate, unlimited: true)..addAudio(click);
    final dry = mixed(timeline);
    expect(dry, [1]);
    const church = ChiffRoom(ChiffRoomKind.church, amount: 0.5);
    timeline.setRoom(church);
    expect(timeline.held, 1);
    expect(timeline.samples, greaterThan(2 * rate));
    final rung = mixed(timeline);
    expect(rung[0], inExclusiveRange(0.5, 1));
    expect(rung.skip(rate ~/ 2).any((s) => s.abs() > 1e-4), isTrue);
    final same = ChiffTimeline(rate, unlimited: true, room: church)
      ..addAudio(click);
    expect(mixed(same), rung);
    for (final kind in ChiffRoomKind.values) {
      timeline.setRoom(ChiffRoom(kind));
      expect(timeline.samples, greaterThan(rate));
    }
    timeline.setRoom(null);
    expect(mixed(timeline), dry);
    const loud = ChiffRoom(ChiffRoomKind.hall, amount: 1.1);
    expect(() => timeline.setRoom(loud), _refused(ChiffError.invalidRoom));
    expect(
      () => ChiffTimeline(rate, room: loud),
      _refused(ChiffError.invalidRoom),
    );
    for (final free in [timeline.dispose, same.dispose, click.dispose]) {
      free();
    }
  });

  test('mixes in stereo, a part louder and sooner on its side', () {
    const stereo = ChiffStereo(levelDb: 6);
    final timeline = ChiffTimeline(48000, unlimited: true, stereo: stereo);
    final click = ChiffAudio(Float32List.fromList([1, 1]), 48000);
    timeline.addAudio(click, pan: 1);
    final mixer = timeline.mixer();
    expect([mixer.channels, mixer.samples], [2, 2 + 19]);
    final out = Float32List(2 * mixer.samples);
    expect(mixer.fill(out), out.length);
    final left = [for (var i = 0; i < out.length; i += 2) out[i]];
    final right = [for (var i = 1; i < out.length; i += 2) out[i]];
    expect(left.indexWhere((s) => s != 0), 19);
    expect(right.indexWhere((s) => s != 0), 0);
    expect(right[0] / left[19], closeTo(1.9953, 1e-3));

    final session = ChiffSession(sessionJson);
    final apart = ChiffTimeline(rate, stereo: const ChiffStereo())
      ..addTrack(session, tracks.first, pan: -0.5)
      ..renderSync();
    final shared = ChiffTimeline.sharing(apart).mixer();
    expect(shared.channels, 2);
    expect(
      () => timeline.addAudio(click, pan: 1.5),
      _refused(ChiffError.invalidPan),
    );
    expect(
      () => ChiffTimeline(rate, stereo: const ChiffStereo(levelDb: -1)),
      _refused(ChiffError.invalidStereo),
    );
    for (final free in [
      mixer.dispose,
      shared.dispose,
      timeline.dispose,
      apart.dispose,
      click.dispose,
      session.dispose,
    ]) {
      free();
    }
  });
}

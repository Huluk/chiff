import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'package:chiff/chiff.dart';
import 'package:test/test.dart';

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
  late Plans plans;
  late List<List<Float32List>> clips;
  late int rate;
  late Map<String, Object?> sessionJson;
  late List<Map<String, Object?>> tracks;

  setUpAll(() async {
    final piece =
        jsonDecode(
              File('../crates/chiff-c/fixtures/piece.json').readAsStringSync(),
            )
            as Map<String, Object?>;
    sessionJson = piece['session']! as Map<String, Object?>;
    tracks = (piece['tracks']! as List<Object?>).cast();
    final session = ChiffSession(sessionJson);
    plans = session.planAll(tracks);
    session.dispose();
    rate = plans.tracks.first.sampleRate;
    clips = [
      for (final (t, track) in plans.tracks.indexed)
        [for (var c = 0; c < track.clips.length; c++) await plans.render(t, c)],
    ];
  });

  tearDownAll(() => plans.dispose());

  ChiffTimeline piece({required bool unlimited, double gainDb = 0}) {
    final timeline = ChiffTimeline(rate, unlimited: unlimited);
    for (final (t, track) in clips.indexed) {
      final audio = [for (final clip in track) ChiffAudio(clip, rate)];
      timeline.addPlan(plans, t, audio, gainDb: gainDb);
      for (final clip in audio) {
        clip.dispose();
      }
    }
    return timeline;
  }

  ChiffTimeline onDemand({
    ChiffTimeline? from,
    Iterable<int>? only,
    bool unlimited = false,
  }) {
    final timeline = from == null
        ? ChiffTimeline(rate, unlimited: unlimited)
        : ChiffTimeline.sharing(from);
    final session = ChiffSession(sessionJson);
    for (final (t, track) in tracks.indexed) {
      if (only == null || only.contains(t)) timeline.addTrack(session, track);
    }
    session.dispose();
    return timeline;
  }

  test('renders tracks while they are read, as their plans sound', () async {
    final whole = piece(unlimited: false);
    final want = whole.mixer();
    final expected = _read(want, 4801);
    final timeline = onDemand();
    expect(timeline.samples, whole.samples);
    expect(timeline.held, whole.held);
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

  test('estimates how loud a track is from its plan', () async {
    for (final (t, plan) in plans.tracks.indexed) {
      final alone = onDemand(only: [t], unlimited: true);
      final estimate = alone.estimate();
      await alone.render();
      final measured = await alone.measure();
      expect(plan.loudness, closeTo(measured!.loudest, 2), reason: '$t');
      expect(estimate, closeTo(measured.loudest, 2), reason: '$t');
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

  test('sums a piece as mixSpan does, bit for bit', () {
    final timeline = piece(unlimited: true);
    final want = Float32List(timeline.samples);
    for (final (t, plan) in plans.tracks.indexed) {
      final track = Float32List(want.length);
      mixSpan(plan, clips[t], 0, track);
      for (var i = 0; i < want.length; i++) {
        want[i] += track[i];
      }
    }
    final mixer = timeline.mixer();
    timeline.dispose();
    expect(mixer.sampleRate, rate);
    expect(_bits(_read(mixer, 4801)), _bits(want));
    mixer.dispose();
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
    final audio = ChiffAudio(Float32List.fromList([-4]), rate);
    final peaks = [timeline.peak(), timeline.peak()];
    expect(() => timeline.addAudio(audio), throwsStateError);
    expect(
      () => timeline.addPlan(plans, 0, [for (final _ in clips[0]) audio]),
      throwsStateError,
    );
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

  test('mixes clips rendered to audio as those rendered to lists', () async {
    final session = ChiffSession({'sample_rate': rate});
    final own = session.planAll([
      for (final (key, instrument) in [(60, 'harp'), (64, 'flute')])
        {
          'instrument': {instrument: <String, Object?>{}},
          'style': 'melody',
          'events': [
            for (final i in [0, 1])
              {
                'note': {
                  'pitch': {'key': key + i},
                  'start': i * 200000,
                  'length': 200000,
                },
              },
          ],
        },
    ]);
    session.dispose();
    final [byList, byAudio] = [
      for (var i = 0; i < 2; i++) ChiffTimeline(rate, unlimited: true),
    ];
    for (final (t, track) in own.tracks.indexed) {
      final lists = [
        for (var c = 0; c < track.clips.length; c++)
          ChiffAudio(await own.render(t, c), rate),
      ];
      final audios = await Future.wait([
        for (var c = 0; c < track.clips.length; c++) own.renderAudio(t, c),
      ]);
      byList.addPlan(own, t, lists);
      byAudio.addPlan(own, t, audios);
      for (final audio in [...lists, ...audios]) {
        audio.dispose();
      }
    }
    expect(own.renderAudio(2, 0), throwsRangeError);
    expect(own.renderAudio(0, 99), throwsRangeError);
    final list = ChiffAudio(await own.render(0, 0), rate);
    final rendering = own.renderAudio(0, 0);
    own.dispose();
    expect(own.renderAudio(0, 0), throwsStateError);
    final audio = await rendering;
    byList.addAudio(list, at: const Duration(milliseconds: 300));
    byAudio.addAudio(audio, at: const Duration(milliseconds: 300));
    list.dispose();
    audio.dispose();

    final (want, got) = (byList.mixer(), byAudio.mixer());
    final whole = _read(want, 4801);
    expect(whole.any((sample) => sample != 0), isTrue);
    expect(_bits(_read(got, 4801)), _bits(whole));
    for (final free in [
      byList.dispose,
      byAudio.dispose,
      want.dispose,
      got.dispose,
    ]) {
      free();
    }
  });

  test('adds a plan of no clips and audio of no samples', () {
    final session = ChiffSession({'sample_rate': rate});
    final empty = session.plan({
      'instrument': {'harp': <String, Object?>{}},
      'style': 'melody',
      'events': <Object?>[],
    });
    session.dispose();
    final timeline = ChiffTimeline(rate);
    final silence = ChiffAudio(Float32List(0), rate);
    timeline
      ..addPlan(empty, 0, [])
      ..addAudio(silence, at: const Duration(seconds: 1));
    expect(timeline.samples, 0);
    empty.dispose();
    expect(() => timeline.addPlan(empty, 0, []), throwsStateError);
    silence.dispose();
    timeline.dispose();
  });

  test('throws for what does not fit and once disposed', () {
    final timeline = ChiffTimeline(rate);
    final audio = ChiffAudio(Float32List(3), rate);
    final other = ChiffAudio(Float32List(3), rate * 2);
    expect(
      () => timeline.addPlan(plans, 0, []),
      _refused(ChiffError.invalidClip),
    );
    expect(
      () => timeline.addPlan(plans, 0, [for (final _ in clips[0]) audio]),
      _refused(ChiffError.invalidClip),
    );
    expect(() => timeline.addPlan(plans, 99, []), throwsRangeError);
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
    expect(() => ChiffTimeline(1 << 32), throwsRangeError);
    expect(timeline.samples, 0);

    final mixer = timeline.mixer();
    expect(mixer.fill(Float32List(0)), 0);
    for (final free in [mixer.dispose, audio.dispose, other.dispose]) {
      free();
      free();
    }
    expect(() => mixer.fill(Float32List(1)), throwsStateError);
    expect(() => timeline.addAudio(audio), throwsStateError);
    expect(
      () => timeline.addPlan(plans, 0, [for (final _ in clips[0]) audio]),
      throwsStateError,
    );
    timeline.dispose();
    timeline.dispose();
    expect(timeline.mixer, throwsStateError);
  });
}

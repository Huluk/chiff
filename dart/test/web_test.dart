@TestOn('browser')
library;

import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';

import 'package:chiff/chiff.dart';
import 'package:chiff/src/web.dart' show codeNamed;
import 'package:test/test.dart';

import 'loaded.dart';
import 'sounds.dart';

const _tone =
    '{"note": {"instrument": {"plain_tone": {}}, "hz": 440.0, '
    '"length": 300000}}';

Matcher _refused(ChiffError error) =>
    throwsA(isA<ChiffException>().having((e) => e.error, 'error', error));

/// Notes of a second, each a sound of its own.
ChiffTimeline _notes(int count) {
  final session = ChiffSession({'sample_rate': 48000});
  final timeline = ChiffTimeline(48000)
    ..addTrack(session, {
      'instrument': {'piano': <String, Object?>{}},
      'style': 'melody',
      'events': [
        for (var i = 0; i < count; i++)
          {
            'note': {
              'pitch': {'key': 40 + i},
              'start': i * 1000000,
              'length': 1000000,
            },
          },
      ],
    });
  session.dispose();
  return timeline;
}

void main() {
  late Served served;
  setUpAll(() async => served = await serve());

  // In this order: a page loads chiff once.
  group('loading', () {
    test('comes before all else', () {
      expect(() => render(_tone, 24000), throwsStateError);
      expect(() => ChiffTimeline(24000), throwsStateError);
      expect(() => ChiffSession({}), throwsStateError);
      expect(() => ChiffRubato({}), throwsStateError);
      expect(() => ChiffAudio(Float32List(1), 24000), throwsStateError);
      expect(() => arrangeLeftHand({}, {}), throwsStateError);
      expect(() => arrangeRightHand({}, {}), throwsStateError);
      expect(() => arrangeFingerstyle({}, {}), throwsStateError);
      expect(() => findOrnaments({}), throwsStateError);
      expect(() => findVoicings([]), throwsStateError);
      expect(() => findChords({}), throwsStateError);
      expect(() => findDownbeat({}), throwsStateError);
      expect(() => findKey({}), throwsStateError);
      expect(() => arrangeStrums({}, {}), throwsStateError);
      expect(() => findGrip({}), throwsStateError);
      expect(() => readMidi(Uint8List(0)), throwsStateError);
    });

    test('says what it does not find, and may be tried again', () async {
      final missing = served['missing.js'];
      for (var i = 0; i < 2; i++) {
        await expectLater(
          loadChiff(module: missing),
          throwsA(
            isA<ChiffLoadException>().having(
              (e) => e.module.path,
              'module',
              missing.path,
            ),
          ),
        );
      }
      expect(() => render(_tone, 24000), throwsStateError);
    });

    test('starts anew once chiff broke', () async {
      await loadChiff(module: served['broken.js']);
      expect(
        () => render(_tone, 24000, organ: true),
        _refused(ChiffError.missingData),
      );
      expect(() => render(_tone, 24000), _refused(ChiffError.panic));
      expect(() => render(_tone, 24000), throwsStateError);
      await Future.wait([
        loadChiff(module: served['chiff.js']),
        loadChiff(module: served['chiff.js']),
      ]);
      expect(render(_tone, 24000).samples, isNotEmpty);
      await loadChiff(module: served['missing.js']);
    });
  });

  test("knows the module's names of all codes", () {
    // chiff.h's names, as the module writes them.
    const names = {
      'null_argument': 1,
      'invalid_data': 2,
      'invalid_utf8': 3,
      'bad_json': 4,
      'panic': 5,
      'invalid_sample_rate': 6,
      'invalid_pitch': 7,
      'invalid_length': 8,
      'invalid_onset': 9,
      'accent_out_of_range': 10,
      'invalid_spread': 11,
      'missing_data': 12,
      'unsupported': 13,
      'other': 14,
      'invalid_boost': 15,
      'invalid_vibrato': 16,
      'invalid_registration': 17,
      'invalid_singer': 18,
      'invalid_vowel': 19,
      'invalid_approach': 20,
      'invalid_key': 21,
      'invalid_a4': 22,
      'invalid_tuning': 23,
      'invalid_start': 24,
      'invalid_gain': 25,
      'invalid_weight': 26,
      'invalid_event': 27,
      'invalid_tempo_factor': 30,
      'invalid_audio': 32,
      'invalid_emphasis': 33,
      'invalid_tune': 34,
      'invalid_midi': 35,
      'invalid_hand': 36,
      'invalid_pan': 37,
      'invalid_stereo': 38,
      'invalid_room': 39,
      'unreachable_chord': 40,
    };
    expect(names.values, ChiffError.values.map((error) => error.code));
    expect({for (final name in names.keys) name: codeNamed(name)}, names);
    expect(codeNamed('of_a_newer_chiff'), ChiffError.other.code);
  });

  test('sounds as natively, within 2^-20', () async {
    final native =
        await spawnHybridUri('native_sounds.dart').stream.first as Map;
    final here = sounds();
    expect(here.keys, native.keys);
    for (final MapEntry(key: name, value: samples) in here.entries) {
      final want = base64Decode(native[name] as String).buffer.asFloat32List();
      expect(samples, hasLength(want.length), reason: name);
      var (most, loudest) = (0.0, 0.0);
      for (var i = 0; i < want.length; i++) {
        final by = (samples[i] - want[i]).abs();
        if (by > most) most = by;
        if (want[i].abs() > loudest) loudest = want[i].abs();
      }
      expect(loudest, greaterThan(0.01), reason: name);
      expect(most, lessThanOrEqualTo(1 / (1 << 20)), reason: name);
      printOnFailure('$name: $most');
    }
  });

  test('fills a part of a list, and that alone', () {
    final timeline = ChiffTimeline(24000);
    final audio = ChiffAudio(Float32List.fromList([0.5, 0.25]), 24000);
    timeline.addAudio(audio);
    final mixer = timeline.mixer();
    final out = Float32List(5)..fillRange(0, 5, 1);
    expect(mixer.fill(Float32List.sublistView(out, 1, 4)), 2);
    expect(out, [1, 0.5, 0.25, 0, 1]);
    for (final free in [mixer.dispose, audio.dispose, timeline.dispose]) {
      free();
    }
  });

  group('rendering', () {
    test('lets timers in between two sounds', () async {
      final timeline = _notes(20);
      var fired = 0;
      final seen = <int>{};
      final timer = Timer.periodic(Duration.zero, (_) {
        fired++;
        seen.add(timeline.readyTo());
      });
      final done = timeline.render();
      expect(timeline.readyTo(), 0);
      await done;
      timer.cancel();
      expect(fired, greaterThan(1));
      expect(seen.length, greaterThan(2));
      timeline.dispose();
    });

    test('goes on from a seek between two sounds', () async {
      final timeline = _notes(20);
      final late = timeline.sampleAt(const Duration(seconds: 15));
      final done = timeline.render();
      expect(await timeline.ready(const Duration(milliseconds: 1)), isTrue);
      unawaited(timeline.render(from: late));
      expect(
        await timeline.ready(const Duration(milliseconds: 1), from: late),
        isTrue,
      );
      expect(timeline.readyTo(), lessThan(late));
      await done;
      expect(timeline.readyTo(), timeline.samples);
      timeline.dispose();
    });

    test('stops at a dispose between two sounds, mixers staying', () async {
      final timeline = _notes(20);
      final mixer = timeline.mixer();
      final done = timeline.render();
      expect(await timeline.ready(const Duration(milliseconds: 1)), isTrue);
      final ready = timeline.ready(const Duration(days: 1));
      timeline
        ..dispose()
        ..dispose();
      expect(await ready, isFalse);
      await done;
      final out = Float32List(mixer.samples);
      expect(mixer.fill(out), inExclusiveRange(0, out.length));
      mixer.dispose();
    });
  });
}

import 'dart:typed_data';

import 'package:chiff/chiff.dart';

const _rate = 24000;

const _requests = {
  'an organ':
      '{"note": {"instrument": {"organ": {}}, "hz": 261.63, "length": 400000}}',
  'a voice':
      '{"note": {"instrument": {"voice": {"singer": {"base": "female"}}}, "hz": 220.0, "length": 600000}}',
  'a run':
      '{"run": {"instrument": {"flute": {}}, "steps": ['
      '{"note": {"hz": 440.0, "length": 200000}}, '
      '{"note": {"hz": 494.0, "length": 200000}}, '
      '{"note": {"hz": 523.25, "length": 300000}}]}}',
};

Map<String, Object?> _track(String instrument, List<int> keys) => {
  'instrument': {instrument: <String, Object?>{}},
  'style': 'melody',
  'events': [
    for (final (i, key) in keys.indexed)
      {
        'note': {
          'pitch': {'key': key},
          'start': i * 300000,
          'length': 300000,
        },
      },
  ],
};

/// Sounds of many kinds by their names, to be compared between platforms.
Map<String, Float32List> sounds() => {
  for (final MapEntry(key: name, value: request) in _requests.entries)
    name: render(request, _rate, organ: true).samples,
  'a timeline': _timeline(),
};

Float32List _timeline() {
  final session = ChiffSession({'sample_rate': _rate}, organ: true);
  final melody = _track('piano', [72, 74, 76]);
  final rubato = ChiffRubato(melody, strength: 1);
  final click = ChiffAudio(Float32List.fromList([0.5, -0.5, 0.25]), _rate);
  final timeline = ChiffTimeline(_rate)
    ..addTrack(session, melody, rubato: rubato)
    ..addTrack(session, _track('organ', [48, 50, 52]), gainDb: -6)
    ..addTrack(session, _track('harp', [60, 62, 64]), rubato: rubato)
    ..addAudio(click, at: const Duration(milliseconds: 500), gainDb: 3)
    ..renderSync();
  final mixer = timeline.mixer();
  final out = Float32List(mixer.samples);
  mixer.fill(out);
  for (final free in [
    session.dispose,
    rubato.dispose,
    click.dispose,
    timeline.dispose,
    mixer.dispose,
  ]) {
    free();
  }
  return out;
}

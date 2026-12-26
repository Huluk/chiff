import 'dart:typed_data';

import 'package:chiff/chiff.dart';

/// [track] played alone, its peaks as they are.
Float32List played(Map<String, Object?> track, {int sampleRate = 24000}) {
  final session = ChiffSession({'sample_rate': sampleRate});
  final timeline = ChiffTimeline(sampleRate, unlimited: true)
    ..addTrack(session, track)
    ..renderSync();
  session.dispose();
  final mixer = timeline.mixer();
  timeline.dispose();
  final out = Float32List(mixer.samples);
  mixer
    ..fill(out)
    ..dispose();
  return out;
}

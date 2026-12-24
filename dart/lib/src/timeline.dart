import 'dart:ffi';
import 'dart:isolate';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import 'bindings.dart';
import 'plan.dart';
import 'render.dart';

/// Mono samples at their rate, held once by chiff and shared by every
/// [ChiffTimeline] and [ChiffMixer] they sound in: a rendered clip
/// ([Plans.renderAudio]), or any finished audio. Free it by [dispose]; what it
/// was added to keeps it.
final class ChiffAudio {
  Pointer<NativeAudio> _handle;

  /// Copies [samples], full scale at 1, at [sampleRate] Hz. Throws a
  /// [ChiffException] if one is NaN or an infinity.
  factory ChiffAudio(Float32List samples, int sampleRate) {
    RangeError.checkValueInInterval(sampleRate, 0, 0xFFFFFFFF, 'sampleRate');
    return using((arena) {
      final out = arena<Pointer<NativeAudio>>();
      _check(chiff_audio_new(samples.address, samples.length, sampleRate, out));
      return ChiffAudio._(out.value);
    });
  }

  ChiffAudio._(this._handle);

  Pointer<NativeAudio> get _live =>
      _handle == nullptr ? throw StateError('audio disposed') : _handle;

  /// Frees it, but for what it was added to.
  void dispose() {
    chiff_audio_free(_handle);
    _handle = nullptr;
  }
}

/// The audio at [address], made by chiff in another isolate: the caller's
/// from here on.
ChiffAudio audioAt(int address) => ChiffAudio._(Pointer.fromAddress(address));

/// A piece: plans and finished audio on one time axis from 0, at one
/// sample rate, mono, as chiff's `Timeline`. Read by a [ChiffMixer]
/// ([mixer]). Free it by [dispose]; its mixers stay.
final class ChiffTimeline {
  Pointer<NativeTimeline> _handle;
  int _measuring = 0;

  /// Empty, at [sampleRate] Hz. Where its sum goes above 0.89 (−1 dBFS) it
  /// is held there, unless [unlimited]. Throws a [ChiffException] for a
  /// rate chiff does not render at.
  factory ChiffTimeline(int sampleRate, {bool unlimited = false}) {
    RangeError.checkValueInInterval(sampleRate, 0, 0xFFFFFFFF, 'sampleRate');
    return using((arena) {
      final out = arena<Pointer<NativeTimeline>>();
      _check(chiff_timeline_new(sampleRate, unlimited, out));
      return ChiffTimeline._(out.value);
    });
  }

  ChiffTimeline._(this._handle);

  Pointer<NativeTimeline> get _live =>
      _handle == nullptr ? throw StateError('timeline disposed') : _handle;

  /// The handle to add to: no other call on it may run meanwhile.
  Pointer<NativeTimeline> get _idle => _measuring > 0
      ? throw StateError('the peak of the timeline is being measured')
      : _live;

  /// Adds track [track] of [plans], its 0 at [at], louder by [gainDb].
  /// [clips] are the samples of its clips ([TrackPlan.clips]), in their
  /// order, each at least as long as its clip. [plans] and [clips] may be
  /// disposed after. Throws a [ChiffException] if chiff refuses it; the
  /// timeline is then as it was. Throws a [StateError] while a [peak] is
  /// measured.
  void addPlan(
    Plans plans,
    int track,
    List<ChiffAudio> clips, {
    Duration at = Duration.zero,
    double gainDb = 0,
  }) {
    RangeError.checkValidIndex(track, plans.tracks, 'track');
    using((arena) {
      final handles = clips.isEmpty
          ? nullptr
          : arena<Pointer<NativeAudio>>(clips.length);
      for (final (i, clip) in clips.indexed) {
        handles[i] = clip._live;
      }
      _check(
        chiff_timeline_add_plan(
          _idle,
          handleOf(plans),
          track,
          handles,
          clips.length,
          at.inMicroseconds,
          gainDb,
        ),
      );
    });
  }

  /// Adds [audio], whole, from [at] on, louder by [gainDb]. It may be
  /// disposed after. Throws a [ChiffException] if chiff refuses it, and a
  /// [StateError] while a [peak] is measured.
  void addAudio(
    ChiffAudio audio, {
    Duration at = Duration.zero,
    double gainDb = 0,
  }) => _check(
    chiff_timeline_add_audio(_idle, audio._live, at.inMicroseconds, gainDb),
  );

  /// Samples from 0 to the end of what ends last.
  int get samples => chiff_timeline_samples(_live);

  /// The sample that something added at [at] starts on, to
  /// [ChiffMixer.seek] to; 0 for a time before 0.
  int sampleAt(Duration at) =>
      chiff_timeline_sample_at(_live, at.inMicroseconds);

  /// A mixer at the start, of what the timeline holds now.
  ChiffMixer mixer() => using((arena) {
    final out = arena<Pointer<NativeMixer>>();
    _check(chiff_mixer_new(_live, out));
    return ChiffMixer._(out.value);
  });

  /// The largest absolute sample a [mixer] gives from 0 to the end, 0
  /// without samples: held as they are, or of the plain sum, which may be
  /// above 1, if the timeline is unlimited. Mixes the whole piece, in
  /// another isolate; until it ends nothing can be added. Throws a
  /// [StateError] once disposed.
  Future<double> peak() async {
    final handle = _live;
    _measuring++;
    try {
      return await _peakInIsolate(handle.address);
    } finally {
      _measuring--;
      if (_handle == nullptr && _measuring == 0) chiff_timeline_free(handle);
    }
  }

  /// Frees the timeline now, or once the peaks being measured are; its
  /// mixers stay.
  void dispose() {
    if (_measuring == 0) chiff_timeline_free(_handle);
    _handle = nullptr;
  }
}

/// A play head on a [ChiffTimeline], from [ChiffTimeline.mixer]: the same
/// samples, bit for bit, in blocks of any size and from any start. Free it
/// by [dispose].
final class ChiffMixer {
  Pointer<NativeMixer> _handle;

  ChiffMixer._(this._handle);

  Pointer<NativeMixer> get _live =>
      _handle == nullptr ? throw StateError('mixer disposed') : _handle;

  /// Fills [out] with the next samples and goes on after them; returns how
  /// many were the piece's: past its end [out] is silence. The isolate
  /// waits meanwhile, so fill a long stretch in blocks.
  int fill(Float32List out) => chiff_mixer_fill(_live, out.address, out.length);

  /// Goes to [sample], not below 0.
  void seek(int sample) {
    RangeError.checkNotNegative(sample, 'sample');
    chiff_mixer_seek(_live, sample);
  }

  /// The sample the next [fill] starts with.
  int get position => chiff_mixer_position(_live);

  /// The timeline's samples when the mixer was made.
  int get samples => chiff_mixer_samples(_live);

  int get sampleRate => chiff_mixer_sample_rate(_live);

  /// Frees the mixer.
  void dispose() {
    chiff_mixer_free(_handle);
    _handle = nullptr;
  }
}

Future<double> _peakInIsolate(int timeline) =>
    Isolate.run(() => _peak(timeline));

double _peak(int timeline) => using((arena) {
  final peak = arena<Float>();
  _check(chiff_timeline_peak(Pointer.fromAddress(timeline), peak));
  return peak.value;
});

void _check(int code) {
  if (code != 0) throw ChiffException(code, lastError());
}

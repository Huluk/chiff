import 'dart:async';
import 'dart:convert';
import 'dart:ffi';
import 'dart:isolate';
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import 'bindings.dart';
import 'plan.dart';
import 'render.dart';
import 'rubato.dart';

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

/// How loud a piece is ([ChiffTimeline.measure]): the loudness of its
/// loudest 400 ms in LUFS, and its peak in dB, 0 at full scale; both
/// negative infinity for silence.
typedef Loudness = ({double loudest, double peak});

/// A piece: tracks and finished audio on one time axis from 0, at one
/// sample rate, mono, as chiff's `Timeline`. Its tracks are rendered by
/// [render], and a [ChiffMixer] ([mixer]) can read it meanwhile, once it
/// is [ready]. Free it by [dispose]; its mixers stay.
///
/// ```dart
/// final timeline = ChiffTimeline(48000)..addTrack(session, track);
/// unawaited(timeline.render());
/// await timeline.ready(const Duration(seconds: 1));
/// final mixer = timeline.mixer();
/// ```
final class ChiffTimeline {
  final Pointer<NativeTimeline> _handle;

  /// Isolates' work on it under way.
  int _uses = 0;
  bool _disposed = false;
  _Rendering? _rendering;

  /// Empty, at [sampleRate] Hz. Where its sum goes above 0.89 (−1 dBFS) it
  /// is held there, unless [unlimited]. Throws a [ChiffException] for a
  /// rate chiff does not render at.
  factory ChiffTimeline(int sampleRate, {bool unlimited = false}) {
    RangeError.checkValueInInterval(sampleRate, 0, 0xFFFFFFFF, 'sampleRate');
    return _made((out) => chiff_timeline_new(sampleRate, unlimited, out));
  }

  /// Empty, at the rate of [other] and unlimited or not as it is: tracks
  /// added take the sounds they have in common with those of [other] from
  /// there, rendered or not. For a piece built anew with little changed: a
  /// track muted or at another gain, other bars. [other] may be disposed
  /// after.
  factory ChiffTimeline.sharing(ChiffTimeline other) =>
      _made((out) => chiff_timeline_sharing(other._live, out));

  ChiffTimeline._(this._handle);

  static ChiffTimeline _made(
    int Function(Pointer<Pointer<NativeTimeline>> out) make,
  ) => using((arena) {
    final out = arena<Pointer<NativeTimeline>>();
    _check(make(out));
    return ChiffTimeline._(out.value);
  });

  Pointer<NativeTimeline> get _live =>
      _disposed ? throw StateError('timeline disposed') : _handle;

  /// [_live], with no isolate at work on it.
  Pointer<NativeTimeline> get _unused {
    final handle = _live;
    if (_uses > 0) throw StateError('timeline being rendered or measured');
    return handle;
  }

  /// What [work] gives, the timeline kept until then.
  Future<T> _use<T>(Future<T> Function(Pointer<NativeTimeline>) work) async {
    final handle = _live;
    _uses++;
    try {
      return await work(handle);
    } finally {
      _uses--;
      if (_disposed && _uses == 0) chiff_timeline_free(handle);
    }
  }

  /// Adds [track], JSON as [ChiffSession.plan] takes it, planned under
  /// [session] and not rendered yet, its 0 at [at], louder by [gainDb],
  /// played in [rubato] if given. [session] and [rubato] may be disposed
  /// after. Throws a [ChiffException] if chiff
  /// refuses it, its [ChiffException.track] 0 for an error in the track;
  /// the timeline is then as it was. Nothing may be added while [render],
  /// [measure] or [peak] runs: a [StateError].
  void addTrack(
    ChiffSession session,
    Map<String, Object?> track, {
    ChiffRubato? rubato,
    Duration at = Duration.zero,
    double gainDb = 0,
  }) => using((arena) {
    final place = arena<ChiffErrorPlace>();
    final code = chiff_timeline_add_track(
      _unused,
      handleOfSession(session),
      jsonEncode(track).toNativeUtf8(allocator: arena),
      rubato == null ? nullptr : handleOfRubato(rubato),
      at.inMicroseconds,
      gainDb,
      place,
    );
    checkPlaced(code, place);
  });

  /// Adds track [track] of [plans], its 0 at [at], louder by [gainDb].
  /// [clips] are the samples of its clips ([TrackPlan.clips]), in their
  /// order, each at least as long as its clip. [plans] and [clips] may be
  /// disposed after. Throws a [ChiffException] if chiff refuses it; the
  /// timeline is then as it was. Throws a [StateError] as [addTrack].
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
          _unused,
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
  /// [StateError] as [addTrack].
  void addAudio(
    ChiffAudio audio, {
    Duration at = Duration.zero,
    double gainDb = 0,
  }) => _check(
    chiff_timeline_add_audio(_unused, audio._live, at.inMicroseconds, gainDb),
  );

  /// Renders the tracks in [workers] other isolates: what is needed first
  /// when playing from sample [from] on, then what sounds only before it.
  /// Completes once all is rendered, or stopped by [dispose]. Throws a
  /// [ChiffException] if chiff cannot render a sound, after which it can be
  /// called again.
  ///
  /// Called while it runs, after a seek say, it goes on from [from]
  /// instead, with the workers it has, and completes with the first call.
  Future<void> render({int from = 0, int workers = 2}) {
    RangeError.checkNotNegative(from, 'from');
    RangeError.checkValueInInterval(workers, 1, 64, 'workers');
    final handle = _live;
    if (_rendering case final running?) {
      running.from = from;
      return running.done;
    }
    final rendering = _rendering = _Rendering(from);
    return rendering.done = _use((_) async {
      try {
        await rendering.run(handle, workers);
      } finally {
        _rendering = null;
        rendering.free();
      }
    });
  }

  /// Renders the tracks in this isolate, which waits until all is rendered:
  /// for tests, where [render]'s isolates are in the way. Throws a
  /// [ChiffException] as [render], and a [StateError] while [render],
  /// [measure] or [peak] runs.
  void renderSync() => using((arena) {
    final handle = _unused;
    final rendered = arena<Bool>();
    do {
      _check(chiff_timeline_render_next(handle, 0, rendered));
    } while (rendered.value);
  });

  /// The sample up to which a [ChiffMixer] that starts at sample [from] can
  /// be read now without stopping short, at most [samples]; [from] where it
  /// cannot start yet.
  int readyTo({int from = 0}) {
    RangeError.checkNotNegative(from, 'from');
    return chiff_timeline_ready(_live, from);
  }

  /// Completes with true once [ahead] from sample [from] on, or all to the
  /// end, is there to be read, with false where it won't be: no [render]
  /// runs, or it stops before.
  Future<bool> ready(Duration ahead, {int from = 0}) async {
    final to = math.min(from + sampleAt(ahead), samples);
    while (!_disposed) {
      if (readyTo(from: from) >= to) return true;
      final rendering = _rendering;
      if (rendering == null) return false;
      await rendering.next;
    }
    return false;
  }

  /// About how loud the piece is, rendered or not: the loudness of its
  /// loudest 400 ms in LUFS, within about 2 dB, negative infinity for
  /// silence. Taken from the notes of all its tracks at once, and from
  /// finished audio as it is.
  double estimate() => chiff_timeline_estimate(_live);

  /// How loud the piece is, mixed whole in another isolate; null before all
  /// of it is rendered, when [estimate] tells about how loud it is.
  Future<Loudness?> measure() =>
      _use((handle) => _measureInIsolate(handle.address));

  /// Samples from 0 to the end of what ends last.
  int get samples => chiff_timeline_samples(_live);

  /// Samples from 0 to where the last note is let go, or audio ends if that
  /// is later: a repeat of the piece starts there, as past it only releases
  /// sound, up to [samples].
  int get held => chiff_timeline_held(_live);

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
  /// another isolate, but only up to the first sound not rendered yet;
  /// until it ends nothing can be added. Throws a [StateError] once
  /// disposed.
  Future<double> peak() => _use((handle) => _peakInIsolate(handle.address));

  /// Frees the timeline once no [measure] or [peak] runs, and a [render]
  /// running has stopped after the sounds it is at; its mixers stay, but
  /// get no more sounds.
  void dispose() {
    if (_disposed) return;
    _disposed = true;
    _rendering?.stop();
    if (_uses == 0) chiff_timeline_free(_handle);
  }
}

/// A [ChiffTimeline.render] under way.
final class _Rendering {
  /// The sample to render from, and whether to stop, read by the workers.
  final Pointer<Int64> _shared = malloc<Int64>(2);
  final _told = ReceivePort();
  Completer<void> _next = Completer();
  late final Future<void> done;

  _Rendering(int from) {
    this.from = from;
    _shared[1] = 0;
    _told.listen((_) => _tell());
  }

  set from(int sample) => _shared[0] = sample;

  void stop() => _shared[1] = 1;

  /// Completes with the next sound, or when it ends.
  Future<void> get next => _next.future;

  void _tell() {
    final next = _next;
    _next = Completer();
    next.complete();
  }

  Future<void> run(Pointer<NativeTimeline> timeline, int workers) =>
      Future.wait([
        for (var i = 0; i < workers; i++)
          _renderInIsolate(
            timeline.address,
            _shared.address,
            _told.sendPort,
          ).onError((Object error, StackTrace trace) {
            stop();
            Error.throwWithStackTrace(error, trace);
          }),
      ]);

  void free() {
    _told.close();
    malloc.free(_shared);
    _tell();
  }
}

Future<void> _renderInIsolate(int timeline, int shared, SendPort told) =>
    Isolate.run(() => _renderAll(timeline, shared, told));

void _renderAll(int timeline, int shared, SendPort told) => using((arena) {
  final place = Pointer<Int64>.fromAddress(shared);
  final rendered = arena<Bool>();
  bool next(int from) {
    _check(
      chiff_timeline_render_next(Pointer.fromAddress(timeline), from, rendered),
    );
    if (rendered.value) told.send(null);
    return rendered.value;
  }

  while (place[1] == 0 && (next(place[0]) || next(0))) {}
});

Future<Loudness?> _measureInIsolate(int timeline) =>
    Isolate.run(() => _measure(timeline));

Loudness? _measure(int timeline) => using((arena) {
  final loudest = arena<Double>();
  final peak = arena<Double>();
  final measured = chiff_timeline_measure(
    Pointer.fromAddress(timeline),
    loudest,
    peak,
  );
  return measured ? (loudest: loudest.value, peak: peak.value) : null;
});

/// A play head on a [ChiffTimeline], from [ChiffTimeline.mixer]: the same
/// samples, bit for bit, in blocks of any size and from any start. Free it
/// by [dispose].
final class ChiffMixer {
  Pointer<NativeMixer> _handle;

  ChiffMixer._(this._handle);

  Pointer<NativeMixer> get _live =>
      _handle == nullptr ? throw StateError('mixer disposed') : _handle;

  /// Fills [out] with the next samples and goes on after them; returns how
  /// many were the piece's: past its end, and from a sound not rendered yet
  /// on, [out] is silence, and the next fill goes on where the piece
  /// stopped. The end is where [position] is [samples]. The isolate waits
  /// meanwhile, so fill a long stretch in blocks.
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

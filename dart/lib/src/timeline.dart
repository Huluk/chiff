import 'dart:async';
import 'dart:convert';
import 'dart:math' as math;
import 'dart:typed_data';

import 'native.dart' if (dart.library.js_interop) 'web.dart';
import 'rubato.dart';
import 'session.dart';
import 'types.dart';

/// Finished audio: mono samples at their rate, held once by chiff and shared
/// by every [ChiffTimeline] and [ChiffMixer] they sound in. Free it by
/// [dispose]; what it was added to keeps it.
final class ChiffAudio {
  AudioHandle? _handle;

  /// Copies [samples], full scale at 1, at [sampleRate] Hz. Throws a
  /// [ChiffException] if one is NaN or an infinity.
  factory ChiffAudio(Float32List samples, int sampleRate) {
    RangeError.checkValueInInterval(sampleRate, 0, 0xFFFFFFFF, 'sampleRate');
    return ChiffAudio._(newAudio(samples, sampleRate));
  }

  ChiffAudio._(this._handle);

  AudioHandle get _live => _handle ?? (throw StateError('audio disposed'));

  /// Frees it, but for what it was added to.
  void dispose() {
    if (_handle case final handle?) freeAudio(handle);
    _handle = null;
  }
}

/// How a [ChiffTimeline] sounds in stereo: a part panned wholly to one side is
/// quieter by [levelDb], from 0 to 48, and later by [delay], from 0 to 10 ms,
/// on the other, and one between by less. A [delay] of 0 keeps the sound's
/// colour where both sides are added into one again.
final class ChiffStereo {
  final double levelDb;
  final Duration delay;

  const ChiffStereo({
    this.levelDb = 8,
    this.delay = const Duration(microseconds: 400),
  });
}

/// A room a [ChiffTimeline] can sound in: a [small] one without furniture, a
/// concert [hall] or a wooden [church].
enum ChiffRoomKind { small, hall, church }

/// The room a [ChiffTimeline] sounds in: which [kind], and how much of it
/// is heard, from 0, nothing, to 1, as from a seat in it.
final class ChiffRoom {
  final ChiffRoomKind kind;
  final double amount;

  const ChiffRoom(this.kind, {this.amount = 1});
}

/// A piece: tracks and finished audio on one time axis from 0, at one
/// sample rate, mono unless asked for in stereo, as chiff's `Timeline`. Its tracks are rendered by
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
  final TimelineHandle _handle;

  /// Work on it under way, in other isolates or between turns of this one.
  int _uses = 0;
  bool _disposed = false;
  Rendering? _rendering;

  /// Empty, at [sampleRate] Hz. Where its sum goes above 0.89 (−1 dBFS) it
  /// is held there, unless [unlimited]. Mono, or in [stereo] if given: its
  /// mixers then give a left and a right sample in turns. In [room] if given
  /// ([setRoom]). Throws a [ChiffException] for a rate chiff does not render
  /// at, or a [stereo] or [room] it refuses.
  factory ChiffTimeline(
    int sampleRate, {
    bool unlimited = false,
    ChiffStereo? stereo,
    ChiffRoom? room,
  }) {
    RangeError.checkValueInInterval(sampleRate, 0, 0xFFFFFFFF, 'sampleRate');
    final handle = newTimeline(sampleRate, unlimited: unlimited);
    try {
      if (stereo != null) {
        setStereo(handle, stereo.levelDb, stereo.delay.inMicroseconds);
      }
      if (room != null) setRoomIn(handle, room.kind.name, room.amount);
    } catch (_) {
      freeTimeline(handle);
      rethrow;
    }
    return ChiffTimeline._(handle);
  }

  /// Empty, at the rate of [other], unlimited or not, in stereo or
  /// not and in its room if any: tracks
  /// added take the sounds they have in common with those of [other] from
  /// there, rendered or not. For a piece built anew with little changed: a
  /// track muted or at another gain, other bars. [other] may be disposed
  /// after.
  factory ChiffTimeline.sharing(ChiffTimeline other) =>
      ChiffTimeline._(newTimelineSharing(other._live));

  ChiffTimeline._(this._handle);

  TimelineHandle get _live =>
      _disposed ? throw StateError('timeline disposed') : _handle;

  /// [_live], with no work on it under way.
  TimelineHandle get _unused {
    final handle = _live;
    if (_uses > 0) throw StateError('timeline being rendered or measured');
    return handle;
  }

  /// What [work] gives, the timeline kept until then.
  Future<T> _use<T>(Future<T> Function(TimelineHandle) work) async {
    final handle = _live;
    _uses++;
    try {
      return await work(handle);
    } finally {
      _uses--;
      if (_disposed && _uses == 0) freeTimeline(handle);
    }
  }

  /// Puts the piece in [room], or in none for null, as it is at first, for the
  /// mixers made from then on. It then rings on after its last sound, which
  /// [samples] counts in and [held] does not. Takes some 10 ms. Throws a
  /// [ChiffException] if chiff refuses it, and a [StateError] while [render],
  /// [measure] or [peak] runs.
  void setRoom(ChiffRoom? room) =>
      setRoomIn(_unused, room?.kind.name, room?.amount ?? 0);

  /// Adds [track], JSON in the shape of chiff's C interface
  /// (`doc/dev/json.md`, "Sessions and tracks"), tuned by [session] and not rendered yet, its 0 at [at], louder by [gainDb],
  /// played in [rubato] if given. [pan], heard in stereo alone, goes from
  /// −1, left, over 0, the middle, to 1, right. [session] and [rubato] may be disposed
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
    double pan = 0,
  }) => addTrackTo(
    _unused,
    handleOfSession(session),
    jsonEncode(track),
    rubato == null ? null : handleOfRubato(rubato),
    at.inMicroseconds,
    gainDb,
    pan,
  );

  /// Adds [audio], whole, from [at] on, louder by [gainDb], at [pan] as
  /// [addTrack]. It may be
  /// disposed after. Throws a [ChiffException] if chiff refuses it, and a
  /// [StateError] as [addTrack].
  void addAudio(
    ChiffAudio audio, {
    Duration at = Duration.zero,
    double gainDb = 0,
    double pan = 0,
  }) => addAudioTo(_unused, audio._live, at.inMicroseconds, gainDb, pan);

  /// Renders the tracks in [workers] other isolates: what is needed first
  /// when playing from sample [from] on, then what sounds only before it.
  /// Completes once all is rendered, or stopped by [dispose]. Throws a
  /// [ChiffException] if chiff cannot render a sound, after which it can be
  /// called again.
  ///
  /// Called while it runs, after a seek say, it goes on from [from]
  /// instead, with the workers it has, and completes with the first call.
  ///
  /// On the web, which has no isolates, it renders in this one: a sound at a
  /// time, going back to the event loop before each. The longest sound is how
  /// long all else waits. [workers] is of no use there.
  Future<void> render({int from = 0, int workers = 2}) {
    RangeError.checkNotNegative(from, 'from');
    RangeError.checkValueInInterval(workers, 1, 64, 'workers');
    final handle = _live;
    if (_rendering case final running?) {
      running.from = from;
      return running.done;
    }
    final rendering = _rendering = Rendering(from);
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
  void renderSync() {
    final handle = _unused;
    while (renderNext(handle, 0)) {}
  }

  /// The sample up to which a [ChiffMixer] that starts at sample [from] can
  /// be read now without stopping short, at most [samples]; [from] where it
  /// cannot start yet.
  int readyTo({int from = 0}) {
    RangeError.checkNotNegative(from, 'from');
    return readyFrom(_live, from);
  }

  /// Completes with true once [ahead] from sample [from] on, or all to the
  /// end, is there to be read, with false where it won't be: no [render]
  /// runs, or it stops before.
  Future<bool> ready(Duration ahead, {int from = 0}) async {
    final to = math.min(from + sampleAt(ahead) - leadIn, samples);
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
  double estimate() => estimateOf(_live);

  /// How loud the piece is, mixed whole in another isolate, on the web in
  /// this one; null before all of it is rendered, when [estimate] tells about
  /// how loud it is.
  Future<Loudness?> measure() => _use(measureOf);

  /// Samples from the first to the end of what ends last.
  int get samples => samplesOf(_live);

  /// Samples from the first to where the last note is let go, or audio ends if
  /// that is later: 0:00 of a repeat of the piece falls there, as past it only
  /// releases sound, up to [samples].
  int get held => heldOf(_live);

  /// The sample that 0:00 falls on: a [mixer] starts this much sooner, so that
  /// the first notes are heard on time. Start whatever plays along, a click or
  /// a picture, this many samples after the mixer. It can grow as tracks are
  /// added.
  int get leadIn => leadInOf(_live);

  /// The sample that the time [at] falls on, to [ChiffMixer.seek] to,
  /// [leadIn] counted; 0 for a time before the first sample.
  int sampleAt(Duration at) => sampleAtIn(_live, at.inMicroseconds);

  /// A mixer at the start, of what the timeline holds now.
  ChiffMixer mixer() => ChiffMixer._(newMixer(_live));

  /// The largest absolute sample a [mixer] gives from 0 to the end, 0
  /// without samples: held as they are, or of the plain sum, which may be
  /// above 1, if the timeline is unlimited. Mixes the whole piece, in
  /// another isolate, on the web in this one, but only up to the first sound
  /// not rendered yet; until it ends nothing can be added. Throws a
  /// [StateError] once disposed.
  Future<double> peak() => _use(peakOf);

  /// Frees the timeline once no [measure] or [peak] runs, and a [render]
  /// running has stopped after the sounds it is at; its mixers stay, but
  /// get no more sounds.
  void dispose() {
    if (_disposed) return;
    _disposed = true;
    _rendering?.stop();
    if (_uses == 0) freeTimeline(_handle);
  }
}

/// A play head on a [ChiffTimeline], from [ChiffTimeline.mixer]: the same
/// samples, bit for bit, in blocks of any size and from any start. Free it
/// by [dispose].
final class ChiffMixer {
  MixerHandle? _handle;

  ChiffMixer._(this._handle);

  MixerHandle get _live => _handle ?? (throw StateError('mixer disposed'));

  /// Fills [out] with the next samples and goes on after them; returns how
  /// many were the piece's: past its end, and from a sound not rendered yet
  /// on, [out] is silence, and the next fill goes on where the piece
  /// stopped. The end is where [position] is [samples]. The isolate waits
  /// meanwhile, so fill a long stretch in blocks.
  ///
  /// In stereo [out] takes a left and a right sample in turns: both count,
  /// and its length should be even.
  int fill(Float32List out) => fillFrom(_live, out);

  /// Goes to [sample], not below 0.
  void seek(int sample) {
    RangeError.checkNotNegative(sample, 'sample');
    seekIn(_live, sample);
  }

  /// The sample the next [fill] starts with.
  int get position => positionOf(_live);

  /// The timeline's samples when the mixer was made.
  int get samples => mixerSamplesOf(_live);

  int get sampleRate => sampleRateOf(_live);

  /// 1, or 2 for a timeline in stereo.
  int get channels => channelsOf(_live);

  /// Frees the mixer.
  void dispose() {
    if (_handle case final handle?) freeMixer(handle);
    _handle = null;
  }
}

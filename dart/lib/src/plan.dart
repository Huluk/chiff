import 'dart:convert';
import 'dart:ffi';
import 'dart:isolate';
import 'dart:math' as math;
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import 'bindings.dart';
import 'render.dart';
import 'timeline.dart';

/// What tracks are planned under: the sample rate, A4, the tuning and the
/// organ's data, as chiff's `Session`.
///
/// [session] and the tracks are JSON in the shape of chiff's C interface
/// (`doc/c-interface.md`, "Sessions and plans"). [organ] passes the
/// organ's measured data (see [render]). Free it by [dispose]; plans made
/// under it stay.
final class ChiffSession {
  Pointer<NativeSession> _handle;

  /// Throws a [ChiffException] if chiff refuses [session].
  ChiffSession(Map<String, Object?> session, {bool organ = false})
    : _handle = using((arena) {
        final out = arena<Pointer<NativeSession>>();
        final code = chiff_session_new(
          jsonEncode(session).toNativeUtf8(allocator: arena),
          organ ? chiff_organ_data() : nullptr,
          out,
        );
        if (code != 0) throw ChiffException(code, lastError());
        return out.value;
      });

  /// One [track] planned alone: plans of one track. Throws a
  /// [ChiffException] if chiff refuses it, its [ChiffException.track] 0.
  Plans plan(Map<String, Object?> track) =>
      _plan(jsonEncode(track), all: false);

  /// The [tracks] of one piece, planned together on one time axis: one
  /// plan per track, in their order. Throws a [ChiffException] if chiff
  /// refuses one, naming its track and event where known.
  Plans planAll(List<Map<String, Object?>> tracks) =>
      _plan(jsonEncode(tracks), all: true);

  Plans _plan(String tracks, {required bool all}) {
    if (_handle == nullptr) throw StateError('session disposed');
    return using((arena) {
      final json = tracks.toNativeUtf8(allocator: arena);
      final out = arena<Pointer<NativePlans>>();
      final place = arena<ChiffErrorPlace>();
      final code = all
          ? chiff_plan_all(_handle, json, out, place)
          : chiff_plan(_handle, json, out, place);
      checkPlaced(code, place);
      final handle = out.value;
      try {
        return Plans._(handle);
      } catch (_) {
        chiff_plans_free(handle);
        rethrow;
      }
    });
  }

  /// Frees the session; plans made under it stay. Once only.
  void dispose() {
    chiff_session_free(_handle);
    _handle = nullptr;
  }
}

/// The plans of one planning call, one per track: where each clip sounds,
/// mixed by [mixSpan]. Its clips are rendered by [render], or for a
/// [ChiffTimeline] by [renderAudio]; it is freed once disposed and no render
/// runs.
final class Plans {
  final Pointer<NativePlans> _handle;
  int _running = 0;
  bool _disposed = false;

  /// One per track, in the order planned.
  final List<TrackPlan> tracks;

  Plans._(this._handle)
    : tracks = [
        for (final plan
            in jsonDecode(chiff_plans_json(_handle).toDartString())
                as List<Object?>)
          TrackPlan.fromJson(plan! as Map<String, Object?>),
      ];

  /// Clip [clip] of track [track], rendered in another isolate. Throws a
  /// [StateError] once disposed, a [RangeError] for an index past the
  /// plans, and a [ChiffException] if chiff cannot render it.
  Future<Float32List> render(int track, int clip) => _rendering(
    track,
    clip,
    (plans) =>
        _inIsolate(plans, track, clip, tracks[track].clips[clip].samples),
  );

  /// Clip [clip] of track [track] as audio for a [ChiffTimeline]: the
  /// samples of [render], bit for bit, never copied into Dart. Rendered in
  /// another isolate; the audio is the caller's to dispose of, and stays
  /// when the plans are disposed. Throws as [render].
  Future<ChiffAudio> renderAudio(int track, int clip) async => audioAt(
    await _rendering(
      track,
      clip,
      (plans) => _audioInIsolate(plans, track, clip),
    ),
  );

  /// What [render] gives for the address of the plans, which stay until it
  /// ends.
  Future<T> _rendering<T>(
    int track,
    int clip,
    Future<T> Function(int plans) render,
  ) async {
    if (_disposed) throw StateError('plans disposed');
    RangeError.checkValidIndex(track, tracks, 'track');
    RangeError.checkValidIndex(clip, tracks[track].clips, 'clip');
    _running++;
    try {
      return await render(_handle.address);
    } finally {
      _running--;
      if (_disposed && _running == 0) chiff_plans_free(_handle);
    }
  }

  /// Frees the plans now, or once the renders running end.
  void dispose() {
    if (_disposed) return;
    _disposed = true;
    if (_running == 0) chiff_plans_free(_handle);
  }
}

/// Throws a [ChiffException] with its [place] if [code] is an error.
void checkPlaced(int code, Pointer<ChiffErrorPlace> place) {
  if (code == 0) return;
  final bytes = sizeOf<Size>();
  throw ChiffException(
    code,
    lastError(),
    track: knownIndex(place.ref.track, bytes),
    event: knownIndex(place.ref.event, bytes),
  );
}

/// The handle of [session], for the timeline; throws a [StateError] once
/// disposed.
Pointer<NativeSession> handleOfSession(ChiffSession session) =>
    session._handle == nullptr
    ? throw StateError('session disposed')
    : session._handle;

/// The handle of [plans], for the timeline; throws a [StateError] once
/// disposed.
Pointer<NativePlans> handleOf(Plans plans) =>
    plans._disposed ? throw StateError('plans disposed') : plans._handle;

Future<Float32List> _inIsolate(int plans, int track, int clip, int samples) =>
    Isolate.run(() => _renderClip(plans, track, clip, samples));

Float32List _renderClip(int plans, int track, int clip, int samples) {
  final buf = samples == 0 ? nullptr : malloc<Float>(samples);
  try {
    final code = chiff_render_clip(
      Pointer.fromAddress(plans),
      track,
      clip,
      buf,
      samples,
    );
    if (code != 0) throw ChiffException(code, lastError());
    return samples == 0
        ? Float32List(0)
        : Float32List.fromList(buf.asTypedList(samples));
  } finally {
    if (buf != nullptr) malloc.free(buf);
  }
}

Future<int> _audioInIsolate(int plans, int track, int clip) =>
    Isolate.run(() => _renderClipAudio(plans, track, clip));

/// The address of the audio made.
int _renderClipAudio(int plans, int track, int clip) => using((arena) {
  final out = arena<Pointer<NativeAudio>>();
  final code = chiff_render_clip_audio(
    Pointer.fromAddress(plans),
    track,
    clip,
    out,
  );
  if (code != 0) throw ChiffException(code, lastError());
  return out.value.address;
});

/// [index], a C `size_t` of [bytes] bytes as Dart reads it, or null for
/// `SIZE_MAX`, an index not known.
int? knownIndex(int index, int bytes) =>
    index == (bytes >= 8 ? -1 : (1 << (bytes * 8)) - 1) ? null : index;

/// One track planned: its distinct clips and where each sounds, as
/// chiff's `Plan`; positions in samples at [sampleRate].
final class TrackPlan {
  final int sampleRate;

  /// From 0 to the end of the last sound at most.
  final int samples;

  /// From 0 to where the last note is let go; past it only its release
  /// sounds.
  final int held;

  /// About how loud the track is, in LUFS over its loudest 400 ms, from its
  /// plan alone: some 1 dB off for a single line, 2 dB for chords. Negative
  /// infinity where nothing sounds, or not given.
  final double loudness;
  final List<PlanClip> clips;

  /// By [Placement.at]. Read once at construction; do not change it
  /// afterwards.
  final List<Placement> placements;

  /// The track's own fade-out, if any.
  final TrackFade? fade;

  /// The latest end of [placements] up to each.
  final List<int> _ends;

  TrackPlan({
    required this.sampleRate,
    required this.samples,
    required this.held,
    required this.clips,
    required this.placements,
    this.loudness = double.negativeInfinity,
    this.fade,
  }) : _ends = _runningEnds(placements);

  /// A plan of chiff's JSON (`chiff_plans_json`).
  factory TrackPlan.fromJson(Map<String, Object?> json) {
    final fade = json['fade_out'] as Map<String, Object?>?;
    return TrackPlan(
      sampleRate: json['sample_rate']! as int,
      samples: json['samples']! as int,
      held: json['held']! as int,
      loudness:
          (json['loudness'] as num?)?.toDouble() ?? double.negativeInfinity,
      clips: [
        for (final clip in json['clips']! as List<Object?>)
          PlanClip._fromJson(clip! as Map<String, Object?>),
      ],
      placements: [
        for (final placement in json['placements']! as List<Object?>)
          Placement._fromJson(placement! as Map<String, Object?>),
      ],
      fade: fade == null
          ? null
          : TrackFade(from: fade['from']! as int, over: fade['over']! as int),
    );
  }
}

/// A clip of a plan: a sound to render, by its id.
final class PlanClip {
  /// What its samples depend on: equal ids, equal samples up to where the
  /// shorter fades out (chiff's `ClipId`).
  final String id;

  /// How many samples it renders to.
  final int samples;

  /// Whether it is worth keeping.
  final bool keep;

  const PlanClip({required this.id, required this.samples, required this.keep});

  factory PlanClip._fromJson(Map<String, Object?> json) => PlanClip(
    id: json['id']! as String,
    samples: json['samples']! as int,
    keep: json['keep']! as bool,
  );
}

/// One clip sounding once in a plan, as chiff's `Placement`.
final class Placement {
  /// Its clip: an index into [TrackPlan.clips].
  final int clip;

  /// The plan's sample it starts on.
  final int at;
  final Skip skip;

  /// How many samples it sounds at most.
  final int count;
  final double gain;

  /// Its level at its start.
  final double level;

  /// Later levels, in the order of their [Glide.at].
  final List<Glide> glides;

  /// How many of its last samples fade out by a raised cosine.
  final int fadeOut;

  /// The clip it goes on as, if any: the start of a tongued note going on
  /// as the note of its own attack.
  final GoesOn? goesOn;

  /// Whether it is the release of a note let go (a track's `"note_end":
  /// "release"`), not a note.
  final bool release;

  const Placement({
    required this.clip,
    required this.at,
    required this.skip,
    required this.count,
    required this.gain,
    required this.level,
    this.glides = const [],
    required this.fadeOut,
    this.goesOn,
    this.release = false,
  });

  factory Placement._fromJson(Map<String, Object?> json) {
    final skip = json['skip']! as Map<String, Object?>;
    final rising = skip['rising_from'] as Map<String, Object?>?;
    final on = json['goes_on'] as Map<String, Object?>?;
    return Placement(
      clip: json['clip']! as int,
      at: json['at']! as int,
      skip: rising == null
          ? SkipAt(skip['at']! as int)
          : SkipRisingFrom(
              from: rising['from']! as int,
              within: rising['within']! as int,
            ),
      count: json['count']! as int,
      gain: (json['gain']! as num).toDouble(),
      level: (json['level']! as num).toDouble(),
      glides: [
        for (final glide in json['glides']! as List<Object?>)
          Glide._fromJson(glide! as Map<String, Object?>),
      ],
      fadeOut: json['fade_out']! as int,
      goesOn: on == null
          ? null
          : GoesOn(
              clip: on['clip']! as int,
              from: on['from']! as int,
              over: on['over']! as int,
            ),
      release: json['release']! as bool,
    );
  }
}

/// Where a placement's clip goes on as another: from the clip's sample
/// [from], the two crossfade by raised cosines over [over] samples, and
/// the placement reads the two so joined, as long as the other is.
final class GoesOn {
  /// The clip it goes on as: an index into [TrackPlan.clips].
  final int clip;

  /// The sample of both clips the crossfade starts on.
  final int from;

  /// How many samples it takes, within the first clip.
  final int over;

  const GoesOn({required this.clip, required this.from, required this.over});
}

/// Where a placement starts reading its clip.
sealed class Skip {
  const Skip();

  /// The sample to start at in [clip], its rendered samples.
  int resolve(Float32List clip) => _resolveIn(
    clip.length,
    (from, to) => Float32List.sublistView(clip, from, to),
  );

  /// The sample to start at in a clip of [length] samples, [read] giving
  /// its samples from one to another.
  int _resolveIn(int length, _Read read);
}

typedef _Read = Float32List Function(int from, int to);

/// At sample [at].
final class SkipAt extends Skip {
  final int at;

  const SkipAt(this.at);

  @override
  int _resolveIn(int length, _Read read) => at;
}

/// At the first sample from [from] on, up to [within] later, where the
/// clip rises through 0, else at [from]: the entry of a slurred note.
final class SkipRisingFrom extends Skip {
  final int from;
  final int within;

  const SkipRisingFrom({required this.from, required this.within});

  @override
  int _resolveIn(int length, _Read read) {
    final end = within > _maxInt - from ? _maxInt : from + within;
    final last = math.min(end, math.max(length - 1, 0));
    final first = math.max(from, 1);
    if (first > last) return from;
    final clip = read(first - 1, last + 1);
    for (var i = first; i <= last; i++) {
      if (clip[i - first] < 0 && clip[i - first + 1] >= 0) return i;
    }
    return from;
  }
}

/// A change of level within a placement: from its own sample [at] on (
/// negative: before it starts), by a raised cosine to [to] over [over]
/// samples.
final class Glide {
  final int at;
  final int over;
  final double to;

  const Glide({required this.at, required this.over, required this.to});

  factory Glide._fromJson(Map<String, Object?> json) => Glide(
    at: json['at']! as int,
    over: json['over']! as int,
    to: (json['to']! as num).toDouble(),
  );
}

/// The track's sum fading out linearly from [from] over [over] samples,
/// silent after.
final class TrackFade {
  final int from;
  final int over;

  const TrackFade({required this.from, required this.over});
}

const _maxInt = 0x7fffffffffffffff;

/// Adds the placements of [plan] that sound in its samples from [from]
/// on, as many as [out] holds, into [out], [clips] their rendered
/// samples by [Placement.clip], then fades [out] by the track's fade: the
/// mix formula of chiff's `Plan`, bit for bit. [out] holds this track
/// alone; mix each track apart, then add them. A stretch mixed alone is
/// the same as in the whole.
void mixSpan(
  TrackPlan plan,
  List<Float32List> clips,
  int from,
  Float32List out,
) {
  final to = from + out.length;
  final placements = plan.placements;
  for (
    var k = _firstEndingAfter(plan._ends, from);
    k < placements.length;
    k++
  ) {
    final p = placements[k];
    if (p.at >= to) break;
    final (clip, on) = (clips[p.clip], p.goesOn);
    final length = on == null ? clip.length : clips[on.clip].length;
    Float32List read(int a, int b) => on == null
        ? Float32List.sublistView(clip, a, b)
        : _goingOn(clip, clips[on.clip], on, a, b);
    final skip = p.skip._resolveIn(length, read);
    final n = math.min(p.count, math.max(length - skip, 0));
    final first = math.max(from - p.at, 0);
    final last = math.min(n, to - p.at);
    if (first >= last) continue;
    final c = read(skip + first, skip + last);
    for (var j = first; j < last; j++) {
      final left = n - 1 - j;
      final fading = left < p.fadeOut ? _rise(left / p.fadeOut) : 1.0;
      final i = p.at + j - from;
      out[i] = out[i] + c[j - first] * p.gain * _level(p, j) * fading;
    }
  }
  final fade = plan.fade;
  if (fade == null) return;
  for (var i = math.max(fade.from, from); i < to; i++) {
    final left = fade.from + fade.over - i;
    final k = i - from;
    out[k] = out[k] * (left <= 0 ? 0.0 : left / fade.over);
  }
}

/// Samples [from] to [to] of [start] going on as [then] by [on].
Float32List _goingOn(
  Float32List start,
  Float32List then,
  GoesOn on,
  int from,
  int to,
) {
  final out = Float32List(to - from);
  for (var i = from; i < to; i++) {
    final w = i < on.from
        ? 0.0
        : i < on.from + on.over
        ? _rise((i - on.from) / on.over)
        : 1.0;
    out[i - from] = then[i] * w + (w < 1 ? start[i] * (1 - w) : 0.0);
  }
  return out;
}

List<int> _runningEnds(List<Placement> placements) {
  final ends = <int>[];
  var end = 0;
  for (final p in placements) {
    end = math.max(end, p.count > _maxInt - p.at ? _maxInt : p.at + p.count);
    ends.add(end);
  }
  return ends;
}

/// The first index of [ends], ascending, past [from].
int _firstEndingAfter(List<int> ends, int from) {
  var (low, high) = (0, ends.length);
  while (low < high) {
    final middle = (low + high) >> 1;
    if (ends[middle] <= from) {
      low = middle + 1;
    } else {
      high = middle;
    }
  }
  return low;
}

double _rise(double x) => 0.5 - 0.5 * math.cos(math.pi * x);

double _level(Placement p, int j) {
  var level = p.level;
  for (final g in p.glides) {
    if (j < g.at) break;
    level = j >= g.at + g.over
        ? g.to
        : level + (g.to - level) * _rise((j - g.at) / g.over);
  }
  return level;
}

import 'dart:async';
import 'dart:ffi';
import 'dart:isolate';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

import 'bindings.dart';
import 'types.dart';

// What the classes of this package do through chiff's C interface; web.dart
// has the same declarations for the web.

typedef SessionHandle = Pointer<NativeSession>;
typedef RubatoHandle = Pointer<NativeRubato>;
typedef AudioHandle = Pointer<NativeAudio>;
typedef TimelineHandle = Pointer<NativeTimeline>;
typedef MixerHandle = Pointer<NativeMixer>;

/// Loads chiff where it has to be: on the web, before anything else of this
/// package is used, which throws a [StateError] until this has completed.
/// Natively it does nothing.
///
/// [module] is the URL of the `chiff.js` that `js/build.sh organ` builds from
/// the commit this package is of, its `chiff_bg.wasm` beside it; a relative
/// one is resolved against the document's base, and it is `chiff/chiff.js` if
/// left out. Loading takes place once: called again, it completes with the
/// first call, whatever [module] says.
///
/// Throws a [ChiffLoadException] if the module cannot be loaded; it may then
/// be called again. So it may after [ChiffError.panic], which breaks the
/// module: until then all else throws a [StateError], and what was made
/// before stays of no use but to be disposed.
Future<void> loadChiff({Uri? module}) async {}

Rendered renderSound(String request, int sampleRate, {required bool organ}) =>
    using((arena) {
      final json = request.toNativeUtf8(allocator: arena);
      final out = arena<ChiffSamples>();
      final data = organ ? chiff_organ_data() : nullptr;
      final code = chiff_render(json, sampleRate, data, out);
      _check(code);
      return _rendered(out);
    });

/// What [out] holds, in a list of its own, and [out] freed.
Rendered _rendered(Pointer<ChiffSamples> out) {
  final samples = out.ref;
  if (samples.samples == nullptr) return Rendered(Float32List(0), 0);
  try {
    return Rendered(
      Float32List.fromList(samples.samples.asTypedList(samples.len)),
      samples.held,
      samples.lead_in,
    );
  } finally {
    chiff_free(out);
  }
}

SessionHandle newSession(String session, {required bool organ}) => using((
  arena,
) {
  final out = arena<Pointer<NativeSession>>();
  final data = organ ? chiff_organ_data() : nullptr;
  _check(chiff_session_new(session.toNativeUtf8(allocator: arena), data, out));
  return out.value;
});

void freeSession(SessionHandle session) => chiff_session_free(session);

Rendered renderTrack(SessionHandle session, String track) => using((arena) {
  final out = arena<ChiffSamples>();
  final place = arena<ChiffErrorPlace>();
  final json = track.toNativeUtf8(allocator: arena);
  _checkPlaced(chiff_render_track(session, json, out, place), place);
  return _rendered(out);
});

RubatoHandle newRubato(String track, String style) => using((arena) {
  final out = arena<Pointer<NativeRubato>>();
  final place = arena<ChiffErrorPlace>();
  final code = chiff_rubato_new(
    track.toNativeUtf8(allocator: arena),
    style.toNativeUtf8(allocator: arena),
    out,
    place,
  );
  _checkPlaced(code, place);
  return out.value;
});

int rubatoAt(RubatoHandle rubato, int time) => chiff_rubato_at(rubato, time);

void freeRubato(RubatoHandle rubato) => chiff_rubato_free(rubato);

String leftHandJson(String track, String hand) =>
    _written(chiff_arrange_left_hand, track, hand);

String rightHandJson(String track, String hand) =>
    _written(chiff_arrange_right_hand, track, hand);

String fingerstyleJson(String track, String fingerstyle) =>
    _written(chiff_arrange_fingerstyle, track, fingerstyle);

String ornamentsJson(String track) => using((arena) {
  final out = arena<Pointer<Utf8>>();
  final place = arena<ChiffErrorPlace>();
  final code = chiff_arrange_ornaments(
    track.toNativeUtf8(allocator: arena),
    out,
    place,
  );
  _checkPlaced(code, place);
  return _taken(out);
});

String voicingsJson(String chords) => using((arena) {
  final out = arena<Pointer<Utf8>>();
  _check(chiff_arrange_voicings(chords.toNativeUtf8(allocator: arena), out));
  return _taken(out);
});

String chordsJson(String tune) => using((arena) {
  final out = arena<Pointer<Utf8>>();
  _check(chiff_arrange_chords(tune.toNativeUtf8(allocator: arena), out));
  return _taken(out);
});

String keyJson(String tune) => using((arena) {
  final out = arena<Pointer<Utf8>>();
  _check(chiff_arrange_key(tune.toNativeUtf8(allocator: arena), out));
  return _taken(out);
});

String strumsJson(String tune, String strumming) => using((arena) {
  final out = arena<Pointer<Utf8>>();
  _check(
    chiff_arrange_strums(
      tune.toNativeUtf8(allocator: arena),
      strumming.toNativeUtf8(allocator: arena),
      out,
    ),
  );
  return _taken(out);
});

String gripJson(String grip) => using((arena) {
  final out = arena<Pointer<Utf8>>();
  _check(chiff_arrange_grip(grip.toNativeUtf8(allocator: arena), out));
  return _taken(out);
});

int downbeatOf(String tune) => using((arena) {
  final out = arena<Int64>();
  _check(chiff_arrange_downbeat(tune.toNativeUtf8(allocator: arena), out));
  return out.value;
});

/// What [write], a `chiff_arrange_` function, writes for [track] as [hand] says.
String _written(
  int Function(
    Pointer<Utf8>,
    Pointer<Utf8>,
    Pointer<Pointer<Utf8>>,
    Pointer<ChiffErrorPlace>,
  )
  write,
  String track,
  String hand,
) => using((arena) {
  final out = arena<Pointer<Utf8>>();
  final place = arena<ChiffErrorPlace>();
  final code = write(
    track.toNativeUtf8(allocator: arena),
    hand.toNativeUtf8(allocator: arena),
    out,
    place,
  );
  _checkPlaced(code, place);
  return _taken(out);
});

/// What a `chiff_arrange_` function put into [out], freed, or what another put
/// there, freed by [free].
String _taken(
  Pointer<Pointer<Utf8>> out, [
  void Function(Pointer<Utf8>) free = chiff_arrange_free,
]) {
  try {
    return out.value.toDartString();
  } finally {
    free(out.value);
  }
}

String midiJson(Uint8List bytes, String choices) => using((arena) {
  final out = arena<Pointer<Utf8>>();
  _check(
    chiff_midi_read(
      bytes.address,
      bytes.length,
      choices.toNativeUtf8(allocator: arena),
      out,
    ),
  );
  return _taken(out, chiff_midi_free);
});

AudioHandle newAudio(Float32List samples, int sampleRate) => using((arena) {
  final out = arena<Pointer<NativeAudio>>();
  _check(chiff_audio_new(samples.address, samples.length, sampleRate, out));
  return out.value;
});

void freeAudio(AudioHandle audio) => chiff_audio_free(audio);

TimelineHandle newTimeline(int sampleRate, {required bool unlimited}) =>
    _made((out) => chiff_timeline_new(sampleRate, unlimited, out));

TimelineHandle newTimelineSharing(TimelineHandle other) =>
    _made((out) => chiff_timeline_sharing(other, out));

TimelineHandle _made(int Function(Pointer<TimelineHandle> out) make) =>
    using((arena) {
      final out = arena<TimelineHandle>();
      _check(make(out));
      return out.value;
    });

void setStereo(TimelineHandle timeline, double levelDb, int delay) =>
    _check(chiff_timeline_stereo(timeline, levelDb, delay));

void setRoomIn(TimelineHandle timeline, String? kind, double amount) =>
    using((arena) {
      final name = kind?.toNativeUtf8(allocator: arena) ?? nullptr;
      _check(chiff_timeline_room(timeline, name, amount));
    });

void addTrackTo(
  TimelineHandle timeline,
  SessionHandle session,
  String track,
  RubatoHandle? rubato,
  int at,
  double gainDb,
  double pan,
) => using((arena) {
  final place = arena<ChiffErrorPlace>();
  final code = chiff_timeline_add_track(
    timeline,
    session,
    track.toNativeUtf8(allocator: arena),
    rubato ?? nullptr,
    at,
    gainDb,
    pan,
    place,
  );
  _checkPlaced(code, place);
});

void addAudioTo(
  TimelineHandle timeline,
  AudioHandle audio,
  int at,
  double gainDb,
  double pan,
) => _check(chiff_timeline_add_audio(timeline, audio, at, gainDb, pan));

/// Renders the sound needed soonest from sample [from] on; false once none
/// is left.
bool renderNext(TimelineHandle timeline, int from) => using((arena) {
  final rendered = arena<Bool>();
  _check(chiff_timeline_render_next(timeline, from, rendered));
  return rendered.value;
});

int readyFrom(TimelineHandle timeline, int from) =>
    chiff_timeline_ready(timeline, from);

double estimateOf(TimelineHandle timeline) => chiff_timeline_estimate(timeline);

int samplesOf(TimelineHandle timeline) => chiff_timeline_samples(timeline);

int heldOf(TimelineHandle timeline) => chiff_timeline_held(timeline);

int leadInOf(TimelineHandle timeline) => chiff_timeline_lead_in(timeline);

int sampleAtIn(TimelineHandle timeline, int at) =>
    chiff_timeline_sample_at(timeline, at);

/// In another isolate.
Future<Loudness?> measureOf(TimelineHandle timeline) =>
    _measureInIsolate(timeline.address);

/// In another isolate.
Future<double> peakOf(TimelineHandle timeline) =>
    _peakInIsolate(timeline.address);

void freeTimeline(TimelineHandle timeline) => chiff_timeline_free(timeline);

MixerHandle newMixer(TimelineHandle timeline) => using((arena) {
  final out = arena<Pointer<NativeMixer>>();
  _check(chiff_mixer_new(timeline, out));
  return out.value;
});

int fillFrom(MixerHandle mixer, Float32List out) =>
    chiff_mixer_fill(mixer, out.address, out.length);

void seekIn(MixerHandle mixer, int sample) => chiff_mixer_seek(mixer, sample);

int positionOf(MixerHandle mixer) => chiff_mixer_position(mixer);

int mixerSamplesOf(MixerHandle mixer) => chiff_mixer_samples(mixer);

int sampleRateOf(MixerHandle mixer) => chiff_mixer_sample_rate(mixer);

int channelsOf(MixerHandle mixer) => chiff_mixer_channels(mixer);

void freeMixer(MixerHandle mixer) => chiff_mixer_free(mixer);

/// The rendering of a timeline under way, in isolates.
final class Rendering {
  /// The sample to render from, and whether to stop, read by the workers.
  final Pointer<Int64> _shared = malloc<Int64>(2);
  final _told = ReceivePort();
  Completer<void> _next = Completer();
  late final Future<void> done;

  Rendering(int from) {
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

  Future<void> run(TimelineHandle timeline, int workers) => Future.wait([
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

void _renderAll(int timeline, int shared, SendPort told) {
  final place = Pointer<Int64>.fromAddress(shared);
  bool next(int from) {
    final rendered = renderNext(Pointer.fromAddress(timeline), from);
    if (rendered) told.send(null);
    return rendered;
  }

  while (place[1] == 0 && (next(place[0]) || next(0))) {}
}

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

Future<double> _peakInIsolate(int timeline) =>
    Isolate.run(() => _peak(timeline));

double _peak(int timeline) => using((arena) {
  final peak = arena<Float>();
  _check(chiff_timeline_peak(Pointer.fromAddress(timeline), peak));
  return peak.value;
});

void _check(int code) {
  if (code != 0) throw ChiffException(code, _lastError());
}

/// Throws a [ChiffException] with its [place] if [code] is an error.
void _checkPlaced(int code, Pointer<ChiffErrorPlace> place) {
  if (code == 0) return;
  final bytes = sizeOf<Size>();
  throw ChiffException(
    code,
    _lastError(),
    track: knownIndex(place.ref.track, bytes),
    event: knownIndex(place.ref.event, bytes),
  );
}

/// [index], a C `size_t` of [bytes] bytes as Dart reads it, or null for
/// `SIZE_MAX`, an index not known.
int? knownIndex(int index, int bytes) =>
    index == (bytes >= 8 ? -1 : (1 << (bytes * 8)) - 1) ? null : index;

/// This thread's last error message of chiff.
String _lastError() {
  final length = chiff_last_error(nullptr, 0);
  final buf = calloc<Uint8>(length + 1);
  try {
    chiff_last_error(buf.cast(), length + 1);
    return buf.cast<Utf8>().toDartString(length: length);
  } finally {
    calloc.free(buf);
  }
}

import 'dart:async';
import 'dart:js_interop';
import 'dart:js_interop_unsafe';
import 'dart:typed_data';

import 'types.dart';

// What the classes of this package do through crates/chiff-wasm; native.dart
// has the same declarations for elsewhere.

typedef SessionHandle = _Handle<_JsSession>;
typedef RubatoHandle = _Handle<_JsRubato>;
typedef AudioHandle = _Handle<_JsObject>;
typedef TimelineHandle = _Handle<_JsTimeline>;
typedef MixerHandle = _Handle<_JsMixer>;

/// As in native.dart, which describes it.
Future<void> loadChiff({Uri? module}) {
  if (_loaded case final loaded? when !loaded.broken) return Future.value();
  return _loading ??= _load(
    module ?? Uri(path: 'chiff/chiff.js'),
  ).whenComplete(() => _loading = null);
}

_Module? _loaded;
Future<void>? _loading;
int _loads = 0;

Future<void> _load(Uri module) async {
  final document = globalContext['document'] as _Document?;
  final base = document == null ? Uri.base : Uri.parse(document.baseURI);
  var url = base.resolveUri(module);
  // Importing a URL again gives the module it gave before, broken or not.
  final again = _loads++;
  if (again > 0) {
    url = url.replace(
      queryParameters: {...url.queryParametersAll, 'chiff': '$again'},
    );
  }
  try {
    final exports = await importModule(url.toString().toJS).toDart;
    final loaded = _Module(exports as _Exports);
    await loaded.exports.init().toDart;
    loaded.organ = loaded.exports.hasOrgan();
    _loaded = loaded;
  } on Object catch (error) {
    throw ChiffLoadException(url, '$error');
  }
}

/// The module loaded; throws a [StateError] without one.
_Module get _chiff => switch (_loaded) {
  null => throw StateError('chiff not loaded: await loadChiff() first'),
  final loaded => loaded..checkWhole(),
};

/// An instance of the WebAssembly module.
final class _Module {
  final _Exports exports;

  /// Whether it holds the organ's stops.
  late final bool organ;

  /// Whether it panicked: WebAssembly stops there, so that what it was at is
  /// left half done.
  bool broken = false;

  _Module(this.exports);

  void checkWhole() {
    if (broken) throw StateError('chiff broke: await loadChiff() again');
  }

  /// What [call] gives, its error as natively.
  T run<T>(T Function() call) {
    checkWhole();
    try {
      return call();
    } on Object catch (error, trace) {
      final refused = _refused(error);
      broken = refused == null;
      Error.throwWithStackTrace(
        refused ?? ChiffException(ChiffError.panic.code, 'chiff broke: $error'),
        trace,
      );
    }
  }

  /// A new object of the class [name].
  _Handle<T> make<T extends _JsObject>(
    String name,
    JSAny? first,
    JSAny? second,
  ) => _Handle(
    this,
    run(
      () => (exports[name] as JSFunction).callAsConstructor<T>(first, second),
    ),
  );

  void checkOrgan({required bool wanted}) {
    if (wanted && !organ) {
      throw ChiffException(
        ChiffError.missingData.code,
        "the module loaded was built without the organ's stops: build it by "
        'js/build.sh organ',
      );
    }
  }
}

/// [error], thrown by the module, as an exception if chiff refused something,
/// else null.
ChiffException? _refused(Object error) {
  final _JsError thrown;
  try {
    // Dart's own errors, such as a full stack's, are none of JavaScript's.
    thrown = (error as JSObject) as _JsError;
  } on TypeError {
    return null;
  }
  if (thrown.name?.dartify() != 'ChiffError') return null;
  return ChiffException(
    codeNamed(thrown.code),
    thrown.message,
    track: thrown.track,
    event: thrown.event,
  );
}

/// The code the module calls [name]: chiff.h's in lower case, without
/// `CHIFF_ERROR_`. [ChiffError.other]'s for one this package does not know.
int codeNamed(String name) => (_named[name] ?? ChiffError.other).code;

final _named = {
  for (final error in ChiffError.values)
    error.name.replaceAllMapped(
      RegExp('[A-Z]'),
      (letter) => '_${letter[0]!.toLowerCase()}',
    ): error,
};

/// An object of the module's.
final class _Handle<T extends _JsObject> {
  final _Module _module;
  final T _object;

  _Handle(this._module, this._object);

  /// The object, to be given to another of its module.
  T get given {
    _module.checkWhole();
    return _object;
  }

  R call<R>(R Function(T object) use) => _module.run(() => use(_object));

  /// The memory of a broken module goes with it.
  void free() {
    if (!_module.broken) call((object) => object.free());
  }
}

Rendered renderSound(String request, int sampleRate, {required bool organ}) {
  final chiff = _chiff..checkOrgan(wanted: organ);
  final sound = chiff.run(
    () => chiff.exports.render(request, sampleRate, organ),
  );
  return _rendered(sound);
}

Rendered _rendered(_JsRendered sound) =>
    Rendered(sound.samples.toDart, sound.held, sound.leadIn);

SessionHandle newSession(String session, {required bool organ}) {
  final chiff = _chiff..checkOrgan(wanted: organ);
  return chiff.make('Session', session.toJS, organ.toJS);
}

void freeSession(SessionHandle session) => session.free();

Rendered renderTrack(SessionHandle session, String track) =>
    _rendered(session.call((session) => session.render(track)));

RubatoHandle newRubato(String track, String style) =>
    _chiff.make('Rubato', track.toJS, style.toJS);

int rubatoAt(RubatoHandle rubato, int time) =>
    rubato.call((rubato) => rubato.at(time));

void freeRubato(RubatoHandle rubato) => rubato.free();

String leftHandJson(String track, String hand) {
  final chiff = _chiff;
  return _stringify(
    chiff.run(() => chiff.exports.arrangeLeftHand(track, hand)),
  );
}

String rightHandJson(String track, String hand) {
  final chiff = _chiff;
  return _stringify(
    chiff.run(() => chiff.exports.arrangeRightHand(track, hand)),
  );
}

String fingerstyleJson(String track, String fingerstyle) {
  final chiff = _chiff;
  return _stringify(
    chiff.run(() => chiff.exports.arrangeFingerstyle(track, fingerstyle)),
  );
}

String ornamentsJson(String track) {
  final chiff = _chiff;
  return _stringify(chiff.run(() => chiff.exports.findOrnaments(track)));
}

String voicingsJson(String chords) {
  final chiff = _chiff;
  return _stringify(chiff.run(() => chiff.exports.findVoicings(chords)));
}

String chordsJson(String tune) {
  final chiff = _chiff;
  return _stringify(chiff.run(() => chiff.exports.findChords(tune)));
}

String keyJson(String tune) {
  final chiff = _chiff;
  return _stringify(chiff.run(() => chiff.exports.findKey(tune)));
}

String strumsJson(String tune, String strumming) {
  final chiff = _chiff;
  return _stringify(
    chiff.run(() => chiff.exports.arrangeStrums(tune, strumming)),
  );
}

String gripJson(String grip) {
  final chiff = _chiff;
  return _stringify(chiff.run(() => chiff.exports.findGrip(grip)));
}

int downbeatOf(String tune) {
  final chiff = _chiff;
  return chiff.run(() => chiff.exports.findDownbeat(tune));
}

String midiJson(Uint8List bytes, String choices) {
  final chiff = _chiff;
  return _stringify(
    chiff.run(() => chiff.exports.readMidi(bytes.toJS, choices)),
  );
}

AudioHandle newAudio(Float32List samples, int sampleRate) =>
    _chiff.make('Audio', samples.toJS, sampleRate.toJS);

void freeAudio(AudioHandle audio) => audio.free();

TimelineHandle newTimeline(int sampleRate, {required bool unlimited}) =>
    _chiff.make('Timeline', sampleRate.toJS, unlimited.toJS);

TimelineHandle newTimelineSharing(TimelineHandle other) {
  final chiff = other._module;
  return _Handle(
    chiff,
    other.call((other) => chiff.exports.timeline.sharing(other)),
  );
}

void setStereo(TimelineHandle timeline, double levelDb, int delay) =>
    timeline.call((timeline) => timeline.stereo(levelDb, delay));

void setRoomIn(TimelineHandle timeline, String? kind, double amount) =>
    timeline.call((timeline) => timeline.room(kind, amount));

void addTrackTo(
  TimelineHandle timeline,
  SessionHandle session,
  String track,
  RubatoHandle? rubato,
  int at,
  double gainDb,
  double pan,
) {
  final under = session.given;
  final played = rubato?.given;
  timeline.call(
    (timeline) => played == null
        ? timeline.addTrack(under, track, at, gainDb, pan)
        : timeline.addTrackInRubato(under, track, played, at, gainDb, pan),
  );
}

void addAudioTo(
  TimelineHandle timeline,
  AudioHandle audio,
  int at,
  double gainDb,
  double pan,
) {
  final given = audio.given;
  timeline.call((timeline) => timeline.addAudio(given, at, gainDb, pan));
}

bool renderNext(TimelineHandle timeline, int from) =>
    timeline.call((timeline) => timeline.renderNext(from));

int readyFrom(TimelineHandle timeline, int from) =>
    timeline.call((timeline) => timeline.ready(from));

double estimateOf(TimelineHandle timeline) =>
    timeline.call((timeline) => timeline.estimate());

int samplesOf(TimelineHandle timeline) =>
    timeline.call((timeline) => timeline.samples);

int heldOf(TimelineHandle timeline) =>
    timeline.call((timeline) => timeline.held);

int leadInOf(TimelineHandle timeline) =>
    timeline.call((timeline) => timeline.leadIn);

int sampleAtIn(TimelineHandle timeline, int at) =>
    timeline.call((timeline) => timeline.sampleAt(at));

/// On this thread.
Future<Loudness?> measureOf(TimelineHandle timeline) async {
  final measured = timeline.call((timeline) => timeline.measure());
  return measured == null
      ? null
      : (loudest: measured.loudest, peak: measured.peak);
}

/// On this thread.
Future<double> peakOf(TimelineHandle timeline) async =>
    timeline.call((timeline) => timeline.peak());

void freeTimeline(TimelineHandle timeline) => timeline.free();

MixerHandle newMixer(TimelineHandle timeline) =>
    _Handle(timeline._module, timeline.call((timeline) => timeline.mixer()));

int fillFrom(MixerHandle mixer, Float32List out) {
  final samples = out.toJS;
  final count = mixer.call((mixer) => mixer.fill(samples));
  // Compiled to JavaScript they are one and the same; to WebAssembly,
  // [samples] may be a copy.
  final filled = samples.toDart;
  if (!identical(filled, out)) out.setAll(0, filled);
  return count;
}

void seekIn(MixerHandle mixer, int sample) =>
    mixer.call((mixer) => mixer.seek(sample));

int positionOf(MixerHandle mixer) => mixer.call((mixer) => mixer.position);

int mixerSamplesOf(MixerHandle mixer) => mixer.call((mixer) => mixer.samples);

int sampleRateOf(MixerHandle mixer) => mixer.call((mixer) => mixer.sampleRate);

int channelsOf(MixerHandle mixer) => mixer.call((mixer) => mixer.channels);

void freeMixer(MixerHandle mixer) => mixer.free();

/// The rendering of a timeline under way: a sound at a time on this thread,
/// which goes back to its event loop before each.
final class Rendering {
  /// The sample to render from.
  int from;

  bool _stopped = false;

  /// Its messages come after what waits already, without a timer's delay.
  final _channel = _MessageChannel();
  Completer<void> _turn = Completer();
  Completer<void> _next = Completer();
  late final Future<void> done;

  Rendering(this.from) {
    _channel.port1.onmessage = ((JSAny? _) => _turn.complete()).toJS;
  }

  void stop() => _stopped = true;

  /// Completes with the next sound, or when it ends.
  Future<void> get next => _next.future;

  void _tell() {
    final next = _next;
    _next = Completer();
    next.complete();
  }

  /// Completes in a later turn of the event loop.
  Future<void> _nextTurn() {
    _turn = Completer();
    _channel.port2.postMessage(null);
    return _turn.future;
  }

  /// [workers] are of no use on one thread.
  Future<void> run(TimelineHandle timeline, int workers) async {
    bool next(int from) {
      final rendered = renderNext(timeline, from);
      if (rendered) _tell();
      return rendered;
    }

    do {
      await _nextTurn();
    } while (!_stopped && (next(from) || next(0)));
  }

  void free() {
    _channel.port1.close();
    _tell();
  }
}

extension type _Exports._(JSObject _) implements JSObject {
  @JS('default')
  external JSPromise<JSAny?> init();
  external bool hasOrgan();
  external _JsRendered render(String request, int sampleRate, bool organ);
  external JSObject arrangeLeftHand(String track, String leftHand);
  external JSObject arrangeRightHand(String track, String rightHand);
  external JSObject arrangeFingerstyle(String track, String fingerstyle);
  external JSObject findOrnaments(String track);
  external JSObject findVoicings(String chords);
  external JSObject findChords(String tune);
  external JSObject? findKey(String tune);
  external JSObject arrangeStrums(String tune, String strumming);
  external JSObject findGrip(String grip);
  external int findDownbeat(String tune);
  external JSObject readMidi(JSUint8Array bytes, String choices);
  @JS('Timeline')
  external _JsTimelineClass get timeline;
}

extension type _JsObject._(JSObject _) implements JSObject {
  external void free();
}

extension type _JsSession._(JSObject _) implements _JsObject {
  external _JsRendered render(String track);
}

extension type _JsRubato._(JSObject _) implements _JsObject {
  external int at(int time);
}

extension type _JsTimelineClass._(JSObject _) implements JSObject {
  external _JsTimeline sharing(_JsTimeline other);
}

extension type _JsTimeline._(JSObject _) implements _JsObject {
  external void addTrack(
    _JsObject session,
    String track,
    int at,
    double gainDb,
    double pan,
  );
  external void addTrackInRubato(
    _JsObject session,
    String track,
    _JsRubato rubato,
    int at,
    double gainDb,
    double pan,
  );
  external void addAudio(_JsObject audio, int at, double gainDb, double pan);
  external void stereo(double levelDb, int delay);
  external void room(String? kind, double amount);
  external bool renderNext(int from);
  external int ready(int from);
  external double estimate();
  external int get samples;
  external int get held;
  external int get leadIn;
  external int sampleAt(int at);
  external _JsMeasured? measure();
  external double peak();
  external _JsMixer mixer();
}

extension type _JsMixer._(JSObject _) implements _JsObject {
  external int fill(JSFloat32Array out);
  external void seek(int sample);
  external int get position;
  external int get samples;
  external int get sampleRate;
  external int get channels;
}

extension type _JsRendered._(JSObject _) implements JSObject {
  external JSFloat32Array get samples;
  external int get held;
  external int get leadIn;
}

extension type _JsMeasured._(JSObject _) implements JSObject {
  external double get loudest;
  external double get peak;
}

extension type _JsError._(JSObject _) implements JSObject {
  external JSAny? get name;
  external String get code;
  external String get message;
  external int? get track;
  external int? get event;
}

@JS('MessageChannel')
extension type _MessageChannel._(JSObject _) implements JSObject {
  external _MessageChannel();
  external _MessagePort get port1;
  external _MessagePort get port2;
}

extension type _MessagePort._(JSObject _) implements JSObject {
  external set onmessage(JSFunction? listener);
  external void postMessage(JSAny? message);
  external void close();
}

extension type _Document._(JSObject _) implements JSObject {
  external String get baseURI;
}

@JS('JSON.stringify')
external String _stringify(JSObject? json);

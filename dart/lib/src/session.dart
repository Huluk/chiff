import 'dart:convert';

import 'native.dart' if (dart.library.js_interop) 'web.dart';
import 'types.dart';

/// What the tracks of a piece share: the sample rate, A4, the tuning and the
/// organ's data, as chiff's `Session`.
///
/// [session] and the tracks are JSON in the shape of chiff's C interface
/// (`doc/dev/json.md`, "Sessions and tracks"). [organ] passes the
/// organ's measured data (see the function `render`). Free it by [dispose]; tracks added
/// under it stay.
final class ChiffSession {
  SessionHandle? _handle;

  /// Throws a [ChiffException] if chiff refuses [session].
  ChiffSession(Map<String, Object?> session, {bool organ = false})
    : _handle = newSession(jsonEncode(session), organ: organ);

  /// Renders [track] alone, all of it at once, in this isolate: what a
  /// timeline with nothing but it gives. The time 0 of the track is at
  /// [Rendered.leadIn]. Throws a [ChiffException], with the event where known,
  /// if chiff refuses the track, and a [StateError] once disposed.
  Rendered render(Map<String, Object?> track) =>
      renderTrack(handleOfSession(this), jsonEncode(track));

  /// Frees the session; tracks added under it stay. Once only.
  void dispose() {
    if (_handle case final handle?) freeSession(handle);
    _handle = null;
  }
}

/// The handle of [session], for the timeline; throws a [StateError] once
/// disposed.
SessionHandle handleOfSession(ChiffSession session) =>
    session._handle ?? (throw StateError('session disposed'));

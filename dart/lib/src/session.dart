import 'dart:convert';
import 'dart:ffi';

import 'package:ffi/ffi.dart';

import 'bindings.dart';
import 'render.dart';

/// What tracks are planned under: the sample rate, A4, the tuning and the
/// organ's data, as chiff's `Session`.
///
/// [session] and the tracks are JSON in the shape of chiff's C interface
/// (`doc/c-interface.md`, "Sessions and tracks"). [organ] passes the
/// organ's measured data (see [render]). Free it by [dispose]; tracks added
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

  /// Frees the session; tracks added under it stay. Once only.
  void dispose() {
    chiff_session_free(_handle);
    _handle = nullptr;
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

/// [index], a C `size_t` of [bytes] bytes as Dart reads it, or null for
/// `SIZE_MAX`, an index not known.
int? knownIndex(int index, int bytes) =>
    index == (bytes >= 8 ? -1 : (1 << (bytes * 8)) - 1) ? null : index;

import 'native.dart' if (dart.library.js_interop) 'web.dart';
import 'types.dart';

/// Renders the sound [request] describes at [sampleRate] Hz.
///
/// [request] is a sound as JSON, in the shape of chiff's C interface
/// (`doc/c-interface.md`, "The request"). [organ] passes the organ's
/// measured data, which an organ needs. Every build of this package
/// embeds that data (chiff-organ, shared under CC BY-SA 4.0), so every app
/// that ships the package must carry the credit (in the package's
/// `LICENSE`, which Flutter shows on its licence page), whether or not
/// [organ] is passed. On the web the module loaded needs that data too
/// (`js/build.sh organ`).
///
/// Returns the samples in a list of their own, and where the sound is let
/// go in them ([Rendered.held]). Throws an [ArgumentError]
/// for a [sampleRate] outside 32 bits or a NUL character in [request],
/// and a [ChiffException] if chiff refuses the request or cannot render
/// it.
Rendered render(String request, int sampleRate, {bool organ = false}) {
  RangeError.checkValueInInterval(sampleRate, 0, 0xFFFFFFFF, 'sampleRate');
  _checkNul(request, 'request');
  return renderSound(request, sampleRate, organ: organ);
}

void _checkNul(String text, String name) {
  if (text.contains('\u0000')) {
    throw ArgumentError('holds a NUL character', name);
  }
}

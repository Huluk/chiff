import 'package:chiff/chiff.dart';
import 'package:test/test.dart';

/// What serve.dart gives a test.
final class Served {
  final Uri _root;

  /// The fixtures of chiff-c: a piece, and samples of its mix.
  final String piece, mixed;

  Served._(this._root, this.piece, this.mixed);

  Uri operator [](String file) => _root.resolve(file);
}

/// Starts serve.dart for the tests of a file.
Future<Served> serve() async {
  final sent = await spawnHybridUri('serve.dart').stream.first as Map;
  return Served._(
    Uri.parse('http://127.0.0.1:${(sent['port'] as num).toInt()}/'),
    sent['piece'] as String,
    sent['mixed'] as String,
  );
}

/// Loads chiff before the tests of a file, on the web from `js/wasm`.
void loadBeforeTests() => setUpAll(() async {
  await loadChiff(module: (await serve())['chiff.js']);
});

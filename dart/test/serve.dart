import 'dart:io';

import 'package:stream_channel/stream_channel.dart';

const _files = {
  'chiff.js': '../js/wasm/chiff.js',
  'chiff_bg.wasm': '../js/wasm/chiff_bg.wasm',
  'broken.js': 'test/broken.js',
};
const _fixtures = '../crates/chiff-c/fixtures';

/// Runs beside the tests with files at hand, which a browser has not: serves
/// the web module, and sends its port and the fixtures of a piece.
Future<void> hybridMain(StreamChannel<Object?> channel) async {
  final server = await HttpServer.bind(InternetAddress.loopbackIPv4, 0);
  server.listen((request) async {
    final response = request.response
      ..headers.set('Access-Control-Allow-Origin', '*');
    final path = _files[request.uri.pathSegments.lastOrNull];
    if (path == null || !File(path).existsSync()) {
      response.statusCode = HttpStatus.notFound;
    } else {
      response.headers.contentType = path.endsWith('.js')
          ? ContentType('text', 'javascript')
          : ContentType('application', 'wasm');
      await response.addStream(File(path).openRead());
    }
    await response.close();
  });
  channel.sink.add({
    'port': server.port,
    'piece': File('$_fixtures/piece.json').readAsStringSync(),
    'mixed': File('$_fixtures/piece.txt').readAsStringSync(),
  });
  await channel.stream.drain<void>();
  await server.close(force: true);
}

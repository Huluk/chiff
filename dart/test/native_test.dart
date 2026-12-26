@TestOn('vm')
library;

import 'dart:isolate';

import 'package:chiff/chiff.dart';
import 'package:chiff/src/native.dart' show knownIndex;
import 'package:test/test.dart';

const _tone =
    '{"note": {"instrument": {"plain_tone": {}}, "hz": 440.0, '
    '"length": 300000}}';

void main() {
  test('renders without loading anything, in any isolate', () async {
    final samples = await Isolate.run(() => render(_tone, 24000).samples);
    expect(samples, render(_tone, 24000).samples);
    await loadChiff(module: Uri(path: 'missing.js'));
  });

  test('reads SIZE_MAX of 4 and 8 bytes as an index not known', () {
    expect([knownIndex(-1, 8), knownIndex(0xffffffff, 4)], [null, null]);
    expect([knownIndex(0xffffffff, 8), knownIndex(3, 4)], [0xffffffff, 3]);
  });
}

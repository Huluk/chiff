import 'dart:io';

import 'package:test/test.dart';

import '../tool/licenses.dart';

void main() {
  test("LICENSE holds the licences of the library's crates", () {
    expect(
      File('LICENSE').readAsStringSync(),
      licenses(Directory.current.parent.uri),
      reason: 'run dart tool/licenses.dart',
    );
  });

  test('a repeated crate reads without cargo\'s (*) mark', () {
    expect(treeEntries('memchr v2.7.4|Unlicense OR MIT (*)'), [
      ['memchr', 'v2.7.4', 'Unlicense OR MIT'],
    ]);
  });
}

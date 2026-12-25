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

  test("LICENSE carries the credits of chiff's fitted values", () {
    final sections = File('LICENSE').readAsStringSync().split('-' * 80);
    expect(
      sections.map((section) => section.trim()),
      contains(
        allOf(
          startsWith('chiff\nchiff-score\n\n# Credits\n'),
          contains('VocalSet'),
        ),
      ),
    );
  });

  test('a repeated crate reads without cargo\'s (*) mark', () {
    expect(treeEntries('memchr v2.7.4|Unlicense OR MIT (*)'), [
      ['memchr', 'v2.7.4', 'Unlicense OR MIT'],
    ]);
  });
}

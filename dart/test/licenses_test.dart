@TestOn('vm')
library;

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

  test("LICENSE carries the credits of the fitted values", () {
    final sections = File('LICENSE').readAsStringSync().split('-' * 80);
    for (final (crate, source) in [
      ('chiff', 'VocalSet'),
      ('chiff-arrange', 'OpenScore'),
    ]) {
      expect(
        sections.map((section) => section.trim()),
        contains(allOf(startsWith('$crate\n\n# Credits\n'), contains(source))),
      );
    }
  });

  test("LICENSE names the crates only the web's module holds", () {
    final headings = [
      for (final section in File('LICENSE').readAsStringSync().split('-' * 80))
        ...section.trim().split('\n\n').first.split('\n'),
    ];
    expect(headings, containsAll(['wasm-bindgen', 'js-sys', 'cfg-if']));
  });

  test('a repeated crate reads without cargo\'s (*) mark', () {
    expect(treeEntries('memchr v2.7.4|Unlicense OR MIT (*)'), [
      ['memchr', 'v2.7.4', 'Unlicense OR MIT'],
    ]);
  });
}

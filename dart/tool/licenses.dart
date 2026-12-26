import 'dart:convert';
import 'dart:io';

/// Writes `LICENSE`: the licences of every crate built into chiff-c's
/// library or chiff-wasm's module and the credits of the values fitted to recordings, in the
/// format Flutter reads into an app's licence page.
void main() {
  File('LICENSE').writeAsStringSync(licenses(Directory.current.parent.uri));
}

/// The licences of the crates of [workspace]'s chiff-c and chiff-wasm with
/// the organ, one section per text, each headed by the crates it covers.
///
/// A crate of the workspace brings its `LICENSE*` and `CREDITS` files; any other must allow MIT, whose text it brings
/// (`LICENSE-MIT`, or `LICENSE` where MIT is its only licence), with that of
/// Unicode-3.0 (`LICENSE-UNICODE`) where that applies too. The workspace's `CREDITS.md` goes with chiff.
String licenses(Uri workspace) {
  final root = workspace.toFilePath();
  final real = Directory(root).resolveSymbolicLinksSync();
  final tree = _tree(root, 'normal,no-proc-macro');
  final metadata =
      jsonDecode(_cargo(root, ['metadata', '--format-version', '1']))
          as Map<String, Object?>;
  final dirs = {
    for (final package in metadata['packages']! as List<Object?>)
      if (package case {
        'name': final String name,
        'version': final String version,
        'manifest_path': final String manifest,
      })
        '$name v$version': File(manifest).parent,
  };
  final names = <String, Set<String>>{};
  final built = <String>{};
  for (final [name, version, licence] in tree) {
    built.add(name);
    final dir = dirs['$name $version']!;
    for (final text in _texts(name, licence, dir, real)) {
      names.putIfAbsent(text, () => {}).add(name);
    }
  }
  names.putIfAbsent(_text(File('${root}CREDITS.md')), () => {}).add('chiff');
  final buildTime = {
    for (final [name, ...] in _tree(root, 'normal'))
      if (!built.contains(name)) name,
  }.toList()..sort();
  final sections = [
    for (final MapEntry(key: text, value: crates) in names.entries)
      '${(crates.toList()..sort()).join('\n')}\n\n$text',
    if (buildTime.isNotEmpty)
      'chiff-c\nchiff-wasm\n\nThese crates run only while chiff-c or '
          'chiff-wasm is compiled (procedural macros\nand their dependencies) '
          'and are not part of the library, so copies of it need\nnot carry '
          'their notices:\n'
          '${buildTime.join(', ')}.',
  ]..sort();
  return '${sections.join('\n${'-' * 80}\n')}\n';
}

/// The crates chiff-c and chiff-wasm with the organ are built from over
/// [edges], each as name, version and licence.
List<List<String>> _tree(String workspace, String edges) => treeEntries(
  _cargo(workspace, [
    'tree',
    '--package',
    'chiff-c',
    '--package',
    'chiff-wasm',
    '--features',
    'organ',
    '--edges',
    edges,
    '--target',
    'all',
    '--prefix',
    'none',
    '--format',
    '{p}|{l}',
  ]),
);

/// The name, version and licence of each crate in [tree], the output of
/// `cargo tree --prefix none --format '{p}|{l}'`.
List<List<String>> treeEntries(String tree) => [
  for (final line in tree.split('\n'))
    if (line.replaceFirst(' (*)', '').split('|') case [
      final package,
      final licence,
    ])
      [...package.split(' ').take(2), licence],
];

Iterable<String> _texts(
  String name,
  String licence,
  Directory dir,
  String root,
) {
  if (dir.resolveSymbolicLinksSync().startsWith(
    '$root${Platform.pathSeparator}',
  )) {
    final files =
        dir
            .listSync()
            .whereType<File>()
            .where(
              (f) => RegExp(
                r'^(LICENSE|CREDITS)',
              ).hasMatch(f.uri.pathSegments.last),
            )
            .toList()
          ..sort((a, b) => a.path.compareTo(b.path));
    return files.map(_text);
  }
  return [
    for (final required in licence.split(' AND '))
      _text(_file(name, required.replaceAll(RegExp('[()]'), ''), dir)),
  ];
}

/// The file in [dir] with the text of [licence], or of MIT where that is
/// among its alternatives.
File _file(String name, String licence, Directory dir) {
  if (licence == 'Unicode-3.0') return File('${dir.path}/LICENSE-UNICODE');
  final alternatives = licence.split(' OR ').map((l) => l.trim());
  if (!alternatives.contains('MIT')) {
    throw StateError('$name: $licence does not allow MIT');
  }
  final mit = File('${dir.path}/LICENSE-MIT');
  if (mit.existsSync()) return mit;
  if (licence == 'MIT') return File('${dir.path}/LICENSE');
  throw StateError('$name: no MIT licence text');
}

String _text(File file) =>
    file.readAsLinesSync().map((line) => line.trimRight()).join('\n').trim();

String _cargo(String workspace, List<String> arguments) {
  final result = Process.runSync('cargo', [
    ...arguments,
    '--locked',
    '--manifest-path',
    '${workspace}Cargo.toml',
  ], workingDirectory: workspace);
  if (result.exitCode != 0) {
    throw StateError('cargo ${arguments.first} failed:\n${result.stderr}');
  }
  return result.stdout as String;
}

import 'dart:io';

/// The workspace's crate files the library was built from, by cargo's
/// dep-info (generated files left out), and the manifests, build scripts,
/// lock, toolchain and cargo configuration files that steer the build.
///
/// Paths are compared with their symbolic links resolved. Throws a
/// [StateError] if the dep-info names no crate file.
Iterable<Uri> dependencies(Uri depInfo, Uri workspace) {
  final root = Directory.fromUri(workspace).resolveSymbolicLinksSync();
  final crates =
      '$root${Platform.pathSeparator}crates'
      '${Platform.pathSeparator}';
  final files = <String>{};
  final dirs = <String>{};
  for (final path in _paths(File.fromUri(depInfo).readAsStringSync())) {
    final file = File(path);
    if (!file.existsSync()) continue;
    final real = file.resolveSymbolicLinksSync();
    if (!real.startsWith(crates)) continue;
    final rest = real.substring(crates.length);
    final end = rest.indexOf(Platform.pathSeparator);
    if (end <= 0) continue;
    files.add(real);
    dirs.add('$crates${rest.substring(0, end)}${Platform.pathSeparator}');
  }
  if (files.isEmpty) {
    throw StateError('chiff: no crate file in ${depInfo.toFilePath()}');
  }
  return {
    for (final path in files) Uri.file(path),
    for (final name in ['Cargo.toml', 'Cargo.lock', 'rust-toolchain.toml'])
      Uri.file('$root${Platform.pathSeparator}$name'),
    for (final dir in dirs)
      for (final name in ['Cargo.toml', 'build.rs'])
        if (File('$dir$name').existsSync()) Uri.file('$dir$name'),
    ..._configs(Directory(root)),
  };
}

/// The paths a dep-info file lists after its targets.
Iterable<String> _paths(String depInfo) sync* {
  final text = depInfo.replaceAll('\r\n', '\n').replaceAll('\\\n', ' ');
  for (final line in text.split('\n')) {
    final tokens = line
        .split(RegExp(r'(?<!\\) '))
        .where((token) => token.isNotEmpty)
        .toList();
    final target = tokens.indexWhere((token) => token.endsWith(':'));
    if (target < 0) continue;
    for (final token in tokens.skip(target + 1)) {
      yield token.replaceAll(r'\ ', ' ');
    }
  }
}

/// The cargo configuration files cargo reads when run in [dir].
Iterable<Uri> _configs(Directory dir) sync* {
  for (var at = dir; ; at = at.parent) {
    for (final name in ['config.toml', 'config']) {
      final file = File(
        '${at.path}${Platform.pathSeparator}.cargo'
        '${Platform.pathSeparator}$name',
      );
      if (file.existsSync()) yield file.uri;
    }
    if (at.parent.path == at.path) return;
  }
}

/// The environment cargo runs in for [triple]: [parent]'s with [settings]
/// added, and with [rustflags] for the target after the caller's.
///
/// PATH loses Xcode's own folders, whose tools break the host build of
/// build scripts, and gains cargo's bin folder where it exists, missing
/// from the PATH of apps started from the Dock. SDKROOT is dropped for
/// iOS, whose SDK would also be used for the host.
Map<String, String> cargoEnvironment(
  Map<String, String> parent,
  String triple, {
  Map<String, String> settings = const {},
  List<String> rustflags = const [],
}) {
  final environment = Map.of(parent);
  final key = parent.keys.firstWhere(
    (key) => key.toUpperCase() == 'PATH',
    orElse: () => 'PATH',
  );
  environment[key] = _path(parent[key] ?? '', parent);
  if (triple.contains('-apple-ios')) environment.remove('SDKROOT');
  environment.addAll(settings);
  if (rustflags.isEmpty) return environment;
  final encoded = parent['CARGO_ENCODED_RUSTFLAGS'];
  final plain = parent['RUSTFLAGS'];
  if (encoded != null || plain != null) {
    final given = encoded != null
        ? encoded.split('\x1f').where((flag) => flag.isNotEmpty)
        : plain!.split(RegExp(r'\s+')).where((flag) => flag.isNotEmpty);
    environment['CARGO_ENCODED_RUSTFLAGS'] = [
      ...given,
      ...rustflags,
    ].join('\x1f');
  } else {
    final variable =
        'CARGO_TARGET_${triple.replaceAll('-', '_').toUpperCase()}_RUSTFLAGS';
    environment[variable] = [?parent[variable], ...rustflags].join(' ');
  }
  return environment;
}

String _path(String path, Map<String, String> parent) {
  final separator = Platform.isWindows ? ';' : ':';
  final entries = [
    for (final entry in path.split(separator))
      if (entry.isNotEmpty &&
          !(Platform.isMacOS && entry.contains('Contents/Developer/')))
        entry,
  ];
  final home = parent['HOME'] ?? parent['USERPROFILE'];
  final cargoHome =
      parent['CARGO_HOME'] ?? (home == null ? null : '$home/.cargo');
  if (cargoHome != null) {
    final bin = Directory('$cargoHome/bin');
    if (bin.existsSync() && !entries.contains(bin.path)) entries.add(bin.path);
  }
  return entries.join(separator);
}

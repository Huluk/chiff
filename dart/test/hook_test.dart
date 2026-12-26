@TestOn('vm')
library;

import 'dart:io';

import 'package:test/test.dart';

import '../hook/cargo.dart';

void main() {
  late Directory temp;
  setUp(() => temp = Directory.systemTemp.createTempSync('chiff_hook_'));
  tearDown(() => temp.deleteSync(recursive: true));

  File touch(String path) =>
      File('${temp.path}/real/$path')..createSync(recursive: true);

  test('declares the crate files of a dep-info file over a symlink', () {
    final sources = [
      touch('crates/a/src/lib.rs'),
      touch('crates/b c/src/lib.rs'),
    ];
    final steering = [
      touch('crates/a/Cargo.toml'),
      touch('crates/a/build.rs'),
      touch('crates/b c/Cargo.toml'),
      touch('.cargo/config.toml'),
    ];
    final generated = touch('target/out/generated.rs');
    final real = Directory('${temp.path}/real').resolveSymbolicLinksSync();
    String escaped(File file) =>
        file.resolveSymbolicLinksSync().replaceAll(' ', r'\ ');
    final depInfo = File('${temp.path}/lib.d')
      ..writeAsStringSync(
        '${'$real/target/x: y'.replaceAll(' ', r'\ ')}/lib.a: '
        '${escaped(sources[0])} \\\r\n'
        '${escaped(sources[1])} ${escaped(generated)}\r\n\r\n',
      );
    Link('${temp.path}/link').createSync(real);

    final declared = dependencies(
      depInfo.uri,
      Directory('${temp.path}/link').uri,
    ).map((uri) => File.fromUri(uri).absolute.path).toSet();

    expect(
      declared,
      containsAll([
        for (final file in [...sources, ...steering])
          file.resolveSymbolicLinksSync(),
      ]),
    );
    expect(declared, isNot(contains(generated.resolveSymbolicLinksSync())));
  });

  test('refuses a dep-info file without crate files', () {
    final generated = touch('target/out/generated.rs');
    final depInfo = File('${temp.path}/lib.d')
      ..writeAsStringSync('lib.a: ${generated.path}\n');
    expect(
      () => dependencies(depInfo.uri, Directory('${temp.path}/real').uri),
      throwsStateError,
    );
  });

  test('runs cargo with its bin folder, the given flags and no iOS SDK', () {
    final bin = Directory('${temp.path}/.cargo/bin')
      ..createSync(recursive: true);
    final parent = {'PATH': '/usr/bin', 'HOME': temp.path, 'SDKROOT': '/sdk'};
    final ios = cargoEnvironment(parent, 'aarch64-apple-ios');
    expect(ios['PATH'], '/usr/bin:${bin.path}');
    expect(ios, isNot(contains('SDKROOT')));
    expect(cargoEnvironment(parent, 'aarch64-apple-darwin')['SDKROOT'], '/sdk');

    const flags = ['-C', 'link-arg=-z'];
    expect(
      cargoEnvironment(parent, 'aarch64-linux-android', rustflags: flags),
      containsPair(
        'CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS',
        '-C link-arg=-z',
      ),
    );
    expect(
      cargoEnvironment(
        {...parent, 'RUSTFLAGS': ' -C  debuginfo=1'},
        'aarch64-linux-android',
        rustflags: flags,
      ),
      containsPair(
        'CARGO_ENCODED_RUSTFLAGS',
        ['-C', 'debuginfo=1', ...flags].join('\x1f'),
      ),
    );
  });
}

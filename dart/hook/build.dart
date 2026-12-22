import 'dart:io';

import 'package:code_assets/code_assets.dart';
import 'package:hooks/hooks.dart';

import 'cargo.dart';

/// Builds chiff-c from the workspace around this package with cargo, for
/// the target the hook is asked for, and bundles it as a dynamic library.
void main(List<String> args) async {
  await build(args, (input, output) async {
    if (!input.config.buildCodeAssets) return;
    final code = input.config.code;
    final triple = _triple(code);
    final workspace = input.packageRoot.resolve('../');
    final targetDir = input.outputDirectoryShared.resolve('target/');
    final environment = cargoEnvironment(
      Platform.environment,
      triple,
      settings: {
        'CARGO_PROFILE_RELEASE_LTO': 'true',
        'CARGO_PROFILE_RELEASE_CODEGEN_UNITS': '1',
        'CARGO_PROFILE_RELEASE_PANIC': 'unwind',
        'CARGO_PROFILE_RELEASE_STRIP': 'symbols',
        ..._deploymentTarget(code),
        if (code.targetOS == OS.android) ..._android(code, triple),
      },
      rustflags: [
        if (code.targetOS == OS.android &&
            triple != 'armv7-linux-androideabi') ...[
          '-C',
          'link-arg=-Wl,-z,max-page-size=16384',
        ],
      ],
    );
    final dir = workspace.toFilePath();
    await _ensureTarget(triple, dir, environment);
    await _run(
      'cargo',
      [
        'build',
        '--release',
        '--locked',
        '--package',
        'chiff-c',
        '--features',
        'organ',
        '--target',
        triple,
        '--manifest-path',
        workspace.resolve('Cargo.toml').toFilePath(),
        '--target-dir',
        targetDir.toFilePath(),
      ],
      dir,
      environment,
    );
    final release = targetDir.resolve('$triple/release/');
    output.assets.code.add(
      CodeAsset(
        package: input.packageName,
        name: 'src/bindings.dart',
        linkMode: DynamicLoadingBundled(),
        file: release.resolve(code.targetOS.dylibFileName('chiff_c')),
      ),
    );
    output.dependencies.addAll(
      dependencies(
        release.resolve(
          code.targetOS == OS.windows ? 'chiff_c.d' : 'libchiff_c.d',
        ),
        workspace,
      ),
    );
  });
}

String _triple(CodeConfig code) =>
    switch ((code.targetOS, code.targetArchitecture)) {
      (OS.macOS, Architecture.arm64) => 'aarch64-apple-darwin',
      (OS.macOS, Architecture.x64) => 'x86_64-apple-darwin',
      (OS.iOS, Architecture.arm64)
          when code.iOS.targetSdk == IOSSdk.iPhoneSimulator =>
        'aarch64-apple-ios-sim',
      (OS.iOS, Architecture.arm64) => 'aarch64-apple-ios',
      (OS.iOS, Architecture.x64) => 'x86_64-apple-ios',
      (OS.android, Architecture.arm64) => 'aarch64-linux-android',
      (OS.android, Architecture.arm) => 'armv7-linux-androideabi',
      (OS.android, Architecture.x64) => 'x86_64-linux-android',
      (OS.linux, Architecture.arm64) => 'aarch64-unknown-linux-gnu',
      (OS.linux, Architecture.x64) => 'x86_64-unknown-linux-gnu',
      (OS.windows, Architecture.arm64) => 'aarch64-pc-windows-msvc',
      (OS.windows, Architecture.x64) => 'x86_64-pc-windows-msvc',
      (final os, final arch) => throw UnsupportedError(
        'chiff: no Rust target for $os on $arch',
      ),
    };

Map<String, String> _deploymentTarget(CodeConfig code) =>
    switch (code.targetOS) {
      OS.macOS => {
        'MACOSX_DEPLOYMENT_TARGET': _version(code.macOS.deploymentVersion),
      },
      OS.iOS => {
        'IPHONEOS_DEPLOYMENT_TARGET': _version(code.iOS.deploymentVersion),
      },
      _ => const {},
    };

String _version(AppleVersion version) => '${version.major}.${version.minor}';

/// Links with the NDK's clang for the app's lowest API level.
Map<String, String> _android(CodeConfig code, String triple) {
  final compiler = code.cCompiler;
  if (compiler == null) {
    throw StateError('chiff: no C compiler given for $triple');
  }
  final clangTriple = triple == 'armv7-linux-androideabi'
      ? 'armv7a-linux-androideabi'
      : triple;
  final bin = compiler.compiler.resolve('.');
  final clang = bin
      .resolve('$clangTriple${code.android.targetNdkApi}-clang')
      .toFilePath();
  final variable = triple.replaceAll('-', '_');
  return {
    'CC_$variable': clang,
    'AR_$variable': compiler.archiver.toFilePath(),
    'CARGO_TARGET_${variable.toUpperCase()}_LINKER': clang,
  };
}

/// Adds the target's standard library to the workspace's toolchain if
/// rustup lacks it.
Future<void> _ensureTarget(
  String triple,
  String workspace,
  Map<String, String> environment,
) async {
  final installed = await _run(
    'rustup',
    ['target', 'list', '--installed'],
    workspace,
    environment,
  );
  if (installed.split('\n').contains(triple)) return;
  await _run('rustup', ['target', 'add', triple], workspace, environment);
}

/// The first file named [executable] in the PATH of [environment], else
/// [executable] itself. Dart looks a bare name up in its own PATH, not
/// the one given to the child.
String _resolve(String executable, Map<String, String> environment) {
  final key = environment.keys.firstWhere(
    (key) => key.toUpperCase() == 'PATH',
    orElse: () => 'PATH',
  );
  final separator = Platform.isWindows ? ';' : ':';
  final name = Platform.isWindows ? '$executable.exe' : executable;
  for (final dir in (environment[key] ?? '').split(separator)) {
    if (dir.isEmpty) continue;
    final path = '$dir${Platform.pathSeparator}$name';
    if (File(path).existsSync()) return path;
  }
  return executable;
}

Future<String> _run(
  String executable,
  List<String> arguments,
  String workingDirectory,
  Map<String, String> environment,
) async {
  final ProcessResult result;
  try {
    result = await Process.run(
      _resolve(executable, environment),
      arguments,
      workingDirectory: workingDirectory,
      environment: environment,
      includeParentEnvironment: false,
    );
  } on ProcessException catch (e) {
    throw StateError(
      'chiff: $executable not found (${e.message}); chiff builds from '
      'source and needs rustup on the PATH\n'
      'HOME=${environment['HOME']} CARGO_HOME=${environment['CARGO_HOME']}\n'
      'PATH=${environment['PATH']}',
    );
  }
  if (result.exitCode != 0) {
    throw StateError(
      'chiff: $executable ${arguments.join(' ')} failed '
      '(${result.exitCode}):\n${result.stderr}',
    );
  }
  return result.stdout as String;
}

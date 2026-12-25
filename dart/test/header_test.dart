import 'dart:io';

import 'package:chiff/chiff.dart';
import 'package:test/test.dart';

final _header = File(
  '../crates/chiff-c/include/chiff.h',
).readAsStringSync().replaceAll(RegExp(r'/\*.*?\*/', dotAll: true), '');
final _bindings = File('lib/src/bindings.dart').readAsStringSync();

String _headerName(ChiffError error) =>
    'CHIFF_ERROR_${error.name.replaceAllMapped(RegExp('[A-Z]'), (m) => '_${m[0]}').toUpperCase()}';

const _types = {
  'int': 'Int',
  'bool': 'Bool',
  'bool *': 'Pointer<Bool>',
  'uint32_t': 'Uint32',
  'uint64_t': 'Uint64',
  'int64_t': 'Int64',
  'double': 'Double',
  'double *': 'Pointer<Double>',
  'size_t': 'Size',
  'void': 'Void',
  'char *': 'Pointer<Utf8>',
  'char * *': 'Pointer<Pointer<Utf8>>',
  'float *': 'Pointer<Float>',
  'ChiffData *': 'Pointer<ChiffData>',
  'ChiffSamples *': 'Pointer<ChiffSamples>',
  'ChiffSession *': 'Pointer<NativeSession>',
  'ChiffSession * *': 'Pointer<Pointer<NativeSession>>',
  'ChiffPlans *': 'Pointer<NativePlans>',
  'ChiffPlans * *': 'Pointer<Pointer<NativePlans>>',
  'ChiffErrorPlace *': 'Pointer<ChiffErrorPlace>',
  'ChiffAudio *': 'Pointer<NativeAudio>',
  'ChiffAudio * *': 'Pointer<Pointer<NativeAudio>>',
  'ChiffTimeline *': 'Pointer<NativeTimeline>',
  'ChiffTimeline * *': 'Pointer<Pointer<NativeTimeline>>',
  'ChiffRubato *': 'Pointer<NativeRubato>',
  'ChiffRubato * *': 'Pointer<Pointer<NativeRubato>>',
  'ChiffMixer *': 'Pointer<NativeMixer>',
  'ChiffMixer * *': 'Pointer<Pointer<NativeMixer>>',
};

/// The FFI type of the C [type], declarator names left out.
String _ffi(String type) {
  final plain = type
      .replaceAll(RegExp(r'\bconst\b'), '')
      .replaceAll(RegExp(r'\s*\*\s*'), ' *')
      .trim();
  return _types[plain] ?? (throw StateError('no FFI type for C $type'));
}

String _c(String declaration) =>
    _ffi(RegExp(r'^(.*?)\w+$').firstMatch(declaration.trim())![1]!);

String _signature(String returned, String parameters) {
  final Iterable<String> types = parameters.trim() == 'void'
      ? const []
      : parameters.split(',').map(_c);
  return '${_ffi(returned)} Function(${types.join(', ')})';
}

String _dart(String text) => text
    .replaceAll(RegExp(r'\s+'), ' ')
    .replaceAll(', )', ')')
    .replaceAll('( ', '(');

void main() {
  test("the error codes are the header's, both ways", () {
    final matches = RegExp(
      r'^#define\s+(CHIFF_\w+)\s+(\d+)\b',
      multiLine: true,
    ).allMatches(_header).toList();
    final defines = {for (final m in matches) m[1]!: int.parse(m[2]!)};
    expect(defines, hasLength(matches.length), reason: 'a name twice');
    expect(defines.remove('CHIFF_OK'), 0);
    expect(defines, {
      for (final error in ChiffError.values) _headerName(error): error.code,
    });
  });

  test("the bound functions are the header's, both ways", () {
    final header = {
      for (final m in RegExp(
        r'^(\w[\w ]*[\s*])(chiff_\w+)\(([^)]*)\);',
        multiLine: true,
      ).allMatches(_header))
        m[2]!: _signature(m[1]!, m[3]!),
    };
    final bound = {
      for (final m in RegExp(
        r'@Native<\s*([\s\S]+?)\s*>\((?:isLeaf: true)?\)\s*external\s+\S+\s+(chiff_\w+)\(',
      ).allMatches(_bindings))
        m[2]!: _dart(m[1]!),
    };
    expect(bound, header);
  });

  test("the structs are laid out as the header's, both ways", () {
    final header = {
      for (final m in RegExp(
        r'typedef struct (\w+) \{([^}]*)\}',
      ).allMatches(_header))
        m[1]!: [
          for (final field in m[2]!.split(';'))
            if (field.trim().isNotEmpty)
              '${_c(field)} ${RegExp(r'\w+$').firstMatch(field.trim())![0]}',
        ],
    };
    final bound = {
      for (final m in RegExp(
        r'class (\w+) extends Struct \{([^}]*)\}',
      ).allMatches(_bindings))
        m[1]!: [
          for (final f in RegExp(
            r'(?:@(\w+)\(\)\s*)?external\s+(\S+)\s+(\w+);',
          ).allMatches(m[2]!))
            '${f[1] ?? f[2]} ${f[3]}',
        ],
    };
    expect(header.keys, containsAll(['ChiffSamples', 'ChiffErrorPlace']));
    expect(bound, header);
  });
}

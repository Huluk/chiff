import 'dart:ffi';

import 'package:ffi/ffi.dart';

/// Measured data for the renderer (`ChiffData` in chiff.h).
final class ChiffData extends Opaque {}

/// Samples owned by chiff until passed to [chiff_free].
final class ChiffSamples extends Struct {
  external Pointer<Float> samples;

  @Size()
  external int len;
}

@Native<
  Int Function(Pointer<Utf8>, Uint32, Pointer<ChiffData>, Pointer<ChiffSamples>)
>()
external int chiff_render(
  Pointer<Utf8> json,
  int sampleRate,
  Pointer<ChiffData> data,
  Pointer<ChiffSamples> out,
);

@Native<Size Function(Pointer<Utf8>, Size)>()
external int chiff_last_error(Pointer<Utf8> buf, int cap);

@Native<Pointer<ChiffData> Function()>()
external Pointer<ChiffData> chiff_organ_data();

@Native<Uint32 Function(Pointer<Utf8>)>()
external int chiff_revision(Pointer<Utf8> kind);

@Native<Void Function(Pointer<ChiffSamples>)>()
external void chiff_free(Pointer<ChiffSamples> samples);

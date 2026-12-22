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

/// A planning session (`ChiffSession` in chiff.h).
final class NativeSession extends Opaque {}

/// The plans of one planning call (`ChiffPlans` in chiff.h).
final class NativePlans extends Opaque {}

/// Where a planning error lies; the largest size where not known.
final class ChiffErrorPlace extends Struct {
  @Size()
  external int track;

  @Size()
  external int event;
}

@Native<
  Int Function(
    Pointer<Utf8>,
    Pointer<ChiffData>,
    Pointer<Pointer<NativeSession>>,
  )
>()
external int chiff_session_new(
  Pointer<Utf8> json,
  Pointer<ChiffData> data,
  Pointer<Pointer<NativeSession>> out,
);

@Native<Void Function(Pointer<NativeSession>)>()
external void chiff_session_free(Pointer<NativeSession> session);

@Native<
  Int Function(
    Pointer<NativeSession>,
    Pointer<Utf8>,
    Pointer<Pointer<NativePlans>>,
    Pointer<ChiffErrorPlace>,
  )
>()
external int chiff_plan(
  Pointer<NativeSession> session,
  Pointer<Utf8> json,
  Pointer<Pointer<NativePlans>> out,
  Pointer<ChiffErrorPlace> place,
);

@Native<
  Int Function(
    Pointer<NativeSession>,
    Pointer<Utf8>,
    Pointer<Pointer<NativePlans>>,
    Pointer<ChiffErrorPlace>,
  )
>()
external int chiff_plan_all(
  Pointer<NativeSession> session,
  Pointer<Utf8> json,
  Pointer<Pointer<NativePlans>> out,
  Pointer<ChiffErrorPlace> place,
);

@Native<Pointer<Utf8> Function(Pointer<NativePlans>)>()
external Pointer<Utf8> chiff_plans_json(Pointer<NativePlans> plans);

@Native<Int Function(Pointer<NativePlans>, Size, Size, Pointer<Float>, Size)>()
external int chiff_render_clip(
  Pointer<NativePlans> plans,
  int track,
  int clip,
  Pointer<Float> buf,
  int len,
);

@Native<Void Function(Pointer<NativePlans>)>()
external void chiff_plans_free(Pointer<NativePlans> plans);

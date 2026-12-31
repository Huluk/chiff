import 'dart:ffi';

import 'package:ffi/ffi.dart';

/// Measured data for the renderer (`ChiffData` in chiff.h).
final class ChiffData extends Opaque {}

/// Samples owned by chiff until passed to [chiff_free].
final class ChiffSamples extends Struct {
  external Pointer<Float> samples;

  @Size()
  external int len;

  @Size()
  external int held;

  @Size()
  external int lead_in;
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

@Native<Void Function(Pointer<ChiffSamples>)>()
external void chiff_free(Pointer<ChiffSamples> samples);

/// A session (`ChiffSession` in chiff.h).
final class NativeSession extends Opaque {}

/// Where an error in a track lies; the largest size where not known.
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
    Pointer<ChiffSamples>,
    Pointer<ChiffErrorPlace>,
  )
>()
external int chiff_render_track(
  Pointer<NativeSession> session,
  Pointer<Utf8> json,
  Pointer<ChiffSamples> out,
  Pointer<ChiffErrorPlace> place,
);

/// Samples shared by all they sound in (`ChiffAudio` in chiff.h).
final class NativeAudio extends Opaque {}

/// A piece (`ChiffTimeline` in chiff.h).
final class NativeTimeline extends Opaque {}

/// A play head on a piece (`ChiffMixer` in chiff.h).
final class NativeMixer extends Opaque {}

/// Where time is stretched (`ChiffRubato` in chiff.h).
final class NativeRubato extends Opaque {}

@Native<
  Int Function(
    Pointer<Utf8>,
    Pointer<Utf8>,
    Pointer<Pointer<NativeRubato>>,
    Pointer<ChiffErrorPlace>,
  )
>()
external int chiff_rubato_new(
  Pointer<Utf8> json,
  Pointer<Utf8> style,
  Pointer<Pointer<NativeRubato>> out,
  Pointer<ChiffErrorPlace> place,
);

@Native<Int64 Function(Pointer<NativeRubato>, Int64)>()
external int chiff_rubato_at(Pointer<NativeRubato> rubato, int time);

@Native<Void Function(Pointer<NativeRubato>)>()
external void chiff_rubato_free(Pointer<NativeRubato> rubato);

@Native<
  Int Function(Pointer<Float>, Size, Uint32, Pointer<Pointer<NativeAudio>>)
>(isLeaf: true)
external int chiff_audio_new(
  Pointer<Float> samples,
  int len,
  int sampleRate,
  Pointer<Pointer<NativeAudio>> out,
);

@Native<Void Function(Pointer<NativeAudio>)>()
external void chiff_audio_free(Pointer<NativeAudio> audio);

@Native<Int Function(Uint32, Bool, Pointer<Pointer<NativeTimeline>>)>()
external int chiff_timeline_new(
  int sampleRate,
  bool unlimited,
  Pointer<Pointer<NativeTimeline>> out,
);

@Native<
  Int Function(
    Pointer<NativeTimeline>,
    Pointer<NativeAudio>,
    Int64,
    Double,
    Double,
  )
>()
external int chiff_timeline_add_audio(
  Pointer<NativeTimeline> timeline,
  Pointer<NativeAudio> audio,
  int at,
  double gainDb,
  double pan,
);

@Native<Int Function(Pointer<NativeTimeline>, Double, Int64)>()
external int chiff_timeline_stereo(
  Pointer<NativeTimeline> timeline,
  double levelDb,
  int delay,
);

@Native<Int Function(Pointer<NativeTimeline>, Pointer<Utf8>, Double)>()
external int chiff_timeline_room(
  Pointer<NativeTimeline> timeline,
  Pointer<Utf8> kind,
  double amount,
);

@Native<
  Int Function(
    Pointer<NativeTimeline>,
    Pointer<NativeSession>,
    Pointer<Utf8>,
    Pointer<NativeRubato>,
    Int64,
    Double,
    Double,
    Pointer<ChiffErrorPlace>,
  )
>()
external int chiff_timeline_add_track(
  Pointer<NativeTimeline> timeline,
  Pointer<NativeSession> session,
  Pointer<Utf8> json,
  Pointer<NativeRubato> rubato,
  int at,
  double gainDb,
  double pan,
  Pointer<ChiffErrorPlace> place,
);

@Native<
  Int Function(Pointer<NativeTimeline>, Pointer<Pointer<NativeTimeline>>)
>()
external int chiff_timeline_sharing(
  Pointer<NativeTimeline> other,
  Pointer<Pointer<NativeTimeline>> out,
);

@Native<Int Function(Pointer<NativeTimeline>, Uint64, Pointer<Bool>)>()
external int chiff_timeline_render_next(
  Pointer<NativeTimeline> timeline,
  int from,
  Pointer<Bool> rendered,
);

@Native<Uint64 Function(Pointer<NativeTimeline>, Uint64)>()
external int chiff_timeline_ready(Pointer<NativeTimeline> timeline, int from);

@Native<Double Function(Pointer<NativeTimeline>)>()
external double chiff_timeline_estimate(Pointer<NativeTimeline> timeline);

@Native<
  Bool Function(Pointer<NativeTimeline>, Pointer<Double>, Pointer<Double>)
>()
external bool chiff_timeline_measure(
  Pointer<NativeTimeline> timeline,
  Pointer<Double> loudest,
  Pointer<Double> peak,
);

@Native<Uint64 Function(Pointer<NativeTimeline>)>()
external int chiff_timeline_samples(Pointer<NativeTimeline> timeline);

@Native<Uint64 Function(Pointer<NativeTimeline>)>()
external int chiff_timeline_held(Pointer<NativeTimeline> timeline);

@Native<Uint64 Function(Pointer<NativeTimeline>)>()
external int chiff_timeline_lead_in(Pointer<NativeTimeline> timeline);

@Native<Uint64 Function(Pointer<NativeTimeline>, Int64)>()
external int chiff_timeline_sample_at(Pointer<NativeTimeline> timeline, int at);

@Native<Int Function(Pointer<NativeTimeline>, Pointer<Float>)>()
external int chiff_timeline_peak(
  Pointer<NativeTimeline> timeline,
  Pointer<Float> peak,
);

@Native<Void Function(Pointer<NativeTimeline>)>()
external void chiff_timeline_free(Pointer<NativeTimeline> timeline);

@Native<Int Function(Pointer<NativeTimeline>, Pointer<Pointer<NativeMixer>>)>()
external int chiff_mixer_new(
  Pointer<NativeTimeline> timeline,
  Pointer<Pointer<NativeMixer>> out,
);

@Native<Size Function(Pointer<NativeMixer>, Pointer<Float>, Size)>(isLeaf: true)
external int chiff_mixer_fill(
  Pointer<NativeMixer> mixer,
  Pointer<Float> buf,
  int len,
);

@Native<Void Function(Pointer<NativeMixer>, Uint64)>()
external void chiff_mixer_seek(Pointer<NativeMixer> mixer, int sample);

@Native<Uint64 Function(Pointer<NativeMixer>)>()
external int chiff_mixer_position(Pointer<NativeMixer> mixer);

@Native<Uint64 Function(Pointer<NativeMixer>)>()
external int chiff_mixer_samples(Pointer<NativeMixer> mixer);

@Native<Uint32 Function(Pointer<NativeMixer>)>()
external int chiff_mixer_channels(Pointer<NativeMixer> mixer);

@Native<Uint32 Function(Pointer<NativeMixer>)>()
external int chiff_mixer_sample_rate(Pointer<NativeMixer> mixer);

@Native<Void Function(Pointer<NativeMixer>)>()
external void chiff_mixer_free(Pointer<NativeMixer> mixer);

@Native<
  Int Function(
    Pointer<Utf8>,
    Pointer<Utf8>,
    Pointer<Pointer<Utf8>>,
    Pointer<ChiffErrorPlace>,
  )
>()
external int chiff_arrange_left_hand(
  Pointer<Utf8> json,
  Pointer<Utf8> leftHand,
  Pointer<Pointer<Utf8>> out,
  Pointer<ChiffErrorPlace> place,
);

@Native<
  Int Function(
    Pointer<Utf8>,
    Pointer<Utf8>,
    Pointer<Pointer<Utf8>>,
    Pointer<ChiffErrorPlace>,
  )
>()
external int chiff_arrange_right_hand(
  Pointer<Utf8> json,
  Pointer<Utf8> rightHand,
  Pointer<Pointer<Utf8>> out,
  Pointer<ChiffErrorPlace> place,
);

@Native<
  Int Function(
    Pointer<Utf8>,
    Pointer<Utf8>,
    Pointer<Pointer<Utf8>>,
    Pointer<ChiffErrorPlace>,
  )
>()
external int chiff_arrange_fingerstyle(
  Pointer<Utf8> json,
  Pointer<Utf8> fingerstyle,
  Pointer<Pointer<Utf8>> out,
  Pointer<ChiffErrorPlace> place,
);

@Native<
  Int Function(Pointer<Utf8>, Pointer<Pointer<Utf8>>, Pointer<ChiffErrorPlace>)
>()
external int chiff_arrange_ornaments(
  Pointer<Utf8> json,
  Pointer<Pointer<Utf8>> out,
  Pointer<ChiffErrorPlace> place,
);

@Native<Int Function(Pointer<Utf8>, Pointer<Pointer<Utf8>>)>()
external int chiff_arrange_chords(
  Pointer<Utf8> tune,
  Pointer<Pointer<Utf8>> out,
);

@Native<Int Function(Pointer<Utf8>, Pointer<Pointer<Utf8>>)>()
external int chiff_arrange_voicings(
  Pointer<Utf8> chords,
  Pointer<Pointer<Utf8>> out,
);

@Native<Int Function(Pointer<Utf8>, Pointer<Pointer<Utf8>>)>()
external int chiff_arrange_key(Pointer<Utf8> tune, Pointer<Pointer<Utf8>> out);

@Native<Int Function(Pointer<Utf8>, Pointer<Int64>)>()
external int chiff_arrange_downbeat(Pointer<Utf8> tune, Pointer<Int64> out);

@Native<Int Function(Pointer<Utf8>, Pointer<Utf8>, Pointer<Pointer<Utf8>>)>()
external int chiff_arrange_strums(
  Pointer<Utf8> tune,
  Pointer<Utf8> strumming,
  Pointer<Pointer<Utf8>> out,
);

@Native<Int Function(Pointer<Utf8>, Pointer<Pointer<Utf8>>)>()
external int chiff_arrange_grip(Pointer<Utf8> grip, Pointer<Pointer<Utf8>> out);

@Native<Void Function(Pointer<Utf8>)>()
external void chiff_arrange_free(Pointer<Utf8> notes);

@Native<
  Int Function(Pointer<Uint8>, Size, Pointer<Utf8>, Pointer<Pointer<Utf8>>)
>(isLeaf: true)
external int chiff_midi_read(
  Pointer<Uint8> bytes,
  int len,
  Pointer<Utf8> choices,
  Pointer<Pointer<Utf8>> out,
);

@Native<Void Function(Pointer<Utf8>)>()
external void chiff_midi_free(Pointer<Utf8> file);

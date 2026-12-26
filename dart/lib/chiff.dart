/// chiff, the synthesiser, through its C interface, built from source by
/// this package's build hook.
library;

export 'src/plan.dart'
    show
        ChiffSession,
        Glide,
        GoesOn,
        Placement,
        PlanClip,
        Plans,
        Skip,
        SkipAt,
        SkipRisingFrom,
        TrackFade,
        TrackPlan,
        mixSpan;
export 'src/render.dart' show ChiffError, ChiffException, Rendered, render;
export 'src/rubato.dart' show ChiffRubato;
export 'src/score.dart' show scoreLeftHand, scoreRightHand;
export 'src/timeline.dart' show ChiffAudio, ChiffMixer, ChiffTimeline, Loudness;

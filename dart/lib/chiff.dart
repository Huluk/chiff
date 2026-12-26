/// chiff, the synthesiser, through its C interface, built from source by
/// this package's build hook.
library;

export 'src/render.dart' show ChiffError, ChiffException, Rendered, render;
export 'src/rubato.dart' show ChiffRubato;
export 'src/score.dart' show scoreLeftHand, scoreRightHand;
export 'src/session.dart' show ChiffSession;
export 'src/timeline.dart' show ChiffAudio, ChiffMixer, ChiffTimeline, Loudness;

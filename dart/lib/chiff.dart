/// chiff, the synthesiser: natively through its C interface, built from
/// source by this package's build hook; on the web through its WebAssembly
/// module, which [loadChiff] loads first.
library;

export 'src/arrange.dart'
    show
        arrangeFingerstyle,
        arrangeLeftHand,
        arrangeRightHand,
        arrangeStrums,
        findChords,
        findDownbeat,
        findGrip,
        findKey,
        findOrnaments,
        findVoicings;
export 'src/native.dart'
    if (dart.library.js_interop) 'src/web.dart'
    show loadChiff;
export 'src/midi.dart' show ChiffMidi, ChiffMidiPart, readMidi;
export 'src/render.dart' show render;
export 'src/rubato.dart' show ChiffRubato;
export 'src/session.dart' show ChiffSession;
export 'src/timeline.dart'
    show
        ChiffAudio,
        ChiffMixer,
        ChiffRoom,
        ChiffRoomKind,
        ChiffStereo,
        ChiffTimeline;
export 'src/types.dart'
    show ChiffError, ChiffException, ChiffLoadException, Loudness, Rendered;

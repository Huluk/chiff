import 'dart:convert';

import 'native.dart' if (dart.library.js_interop) 'web.dart';
import 'timeline.dart';
import 'types.dart';

/// Where a player stretches time and makes up for it, as chiff's `Rubato`:
/// made from the track with the melody and given to every track that shares
/// its beat ([ChiffTimeline.addTrack]). Free it by [dispose]; tracks added in
/// it stay.
final class ChiffRubato {
  RubatoHandle? _handle;

  /// From the notes of [track], JSON as [ChiffTimeline.addTrack] takes it.
  /// [strength] goes from 0, none, to 1, much. With a [slowEnding] the end of
  /// the track is that of the piece; leave it out for what is repeated.
  /// [melodyLead] is how much earlier than the notes struck with it a note of
  /// the melody starts, up to 30 ms; by default it goes with the strength. A
  /// track of no melody leaves every time as it is. Throws a [ChiffException]
  /// if chiff cannot read the track.
  ChiffRubato(
    Map<String, Object?> track, {
    double strength = 0.5,
    bool slowEnding = true,
    Duration? melodyLead,
  }) : _handle = newRubato(
         jsonEncode(track),
         jsonEncode({
           'strength': strength,
           'slow_ending': slowEnding,
           'melody_lead': melodyLead?.inMicroseconds,
         }),
       );

  RubatoHandle get _live => _handle ?? (throw StateError('rubato disposed'));

  /// When what is written at [time] is played: for a cursor, for lyrics, for
  /// audio added next to the tracks.
  Duration at(Duration time) =>
      Duration(microseconds: rubatoAt(_live, time.inMicroseconds));

  /// Frees the rubato.
  void dispose() {
    if (_handle case final handle?) freeRubato(handle);
    _handle = null;
  }
}

/// The handle of [rubato], for the timeline; throws a [StateError] once
/// disposed.
RubatoHandle handleOfRubato(ChiffRubato rubato) => rubato._live;

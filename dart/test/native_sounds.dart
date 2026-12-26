import 'dart:convert';
import 'dart:typed_data';

import 'package:stream_channel/stream_channel.dart';

import 'sounds.dart';

/// Sends the sounds as chiff renders them natively, in base 64.
void hybridMain(StreamChannel<Object?> channel) {
  channel.sink
    ..add({
      for (final MapEntry(key: name, value: samples) in sounds().entries)
        name: base64Encode(Uint8List.sublistView(samples)),
    })
    ..close();
}

import 'package:chiff/chiff.dart';

/// Renders a flute: on the web with the module at `chiff/chiff.js`.
Future<void> main() async {
  await loadChiff();
  final sound = render(
    '{"note": {"instrument": {"flute": {}}, "hz": 440.0, "length": 500000}}',
    48000,
  );
  print('${sound.samples.length} samples');
}

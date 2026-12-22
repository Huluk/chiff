import 'dart:isolate';

import 'package:chiff/chiff.dart';
import 'package:test/test.dart';

const _tone =
    '{"note": {"instrument": {"plain_tone": {}}, "hz": 440.0, '
    '"length": 300000}}';
const _organ =
    '{"note": {"instrument": {"organ": {}}, "hz": 261.63, '
    '"length": 30000}}';

void main() {
  test('renders a note into samples of its own', () {
    final samples = render(_tone, 24000);
    expect(samples, hasLength(7200));
    expect(samples.any((sample) => sample != 0), isTrue);
    expect(render(_tone, 24000), samples);
  });

  test('renders in another isolate', () async {
    final samples = await Isolate.run(() => render(_tone, 24000));
    expect(samples, render(_tone, 24000));
  });

  test('renders the organ with its data only', () {
    expect(render(_organ, 24000, organ: true), isNotEmpty);
    expect(
      () => render(_organ, 24000),
      throwsA(
        isA<ChiffException>().having(
          (e) => e.error,
          'error',
          ChiffError.missingData,
        ),
      ),
    );
  });

  test('throws the code and message of a refused request', () {
    final refused = _tone.replaceFirst('440.0', '-1.0');
    expect(
      () => render(refused, 24000),
      throwsA(
        isA<ChiffException>()
            .having((e) => e.error, 'error', ChiffError.invalidPitch)
            .having((e) => e.message, 'message', isNotEmpty),
      ),
    );
    expect(
      () => render('{', 24000),
      throwsA(isA<ChiffException>().having((e) => e.code, 'code', 4)),
    );
    expect(
      () => render(_tone.replaceFirst('300000', '0'), 24000),
      throwsA(
        isA<ChiffException>().having(
          (e) => e.message,
          'message',
          contains('µs'),
        ),
      ),
    );
    const unknown = ChiffException(99, 'newer');
    expect(unknown.error, isNull);
    expect('$unknown', 'ChiffException(99: newer)');
    const placed = ChiffException(22, 'bad', track: 1, event: 0);
    expect('$placed', 'ChiffException(22: bad, track 1, event 0)');
  });

  test('renders a note shorter than a sample into none', () {
    expect(render(_tone.replaceFirst('300000', '1'), 24000), isEmpty);
  });

  test('refuses a sample rate beyond 32 bits and NUL characters', () {
    expect(() => render(_tone, (1 << 32) + 24000), throwsArgumentError);
    expect(() => render(_tone, -1), throwsArgumentError);
    expect(() => render('$_tone\u0000}', 24000), throwsArgumentError);
    expect(() => revision('flute\u0000'), throwsArgumentError);
  });

  test('gives the revision of an instrument, 0 for no instrument', () {
    expect(revision('flute'), greaterThan(0));
    expect(revision('organ'), greaterThan(0));
    expect(revision('trombone'), 0);
  });
}

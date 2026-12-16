import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/feature/sign/argument/sign_screen_argument.dart';

void main() {
  test(
    'should yield an identical object when serializing to and from Map<>',
    () {
      const expected = SignScreenArgument(uri: 'https://example.org');
      final serialized = expected.toJson();
      final result = SignScreenArgument.fromJson(serialized);

      expect(result, expected);
    },
  );
}

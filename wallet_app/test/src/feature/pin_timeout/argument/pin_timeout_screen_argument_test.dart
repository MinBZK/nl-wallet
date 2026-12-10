import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/feature/pin_timeout/argument/pin_timeout_screen_argument.dart';

void main() {
  test(
    'should yield an identical object when serializing to and from Map<>',
    () {
      final DateTime dateWithSeconds = DateTime(2023, 12, 1, 23, 59, 59);
      final expected = PinTimeoutScreenArgument(expiryTime: dateWithSeconds);
      final serialized = expected.toMap();
      final result = PinTimeoutScreenArgument.fromMap(serialized);

      expect(result, expected);
    },
  );
}

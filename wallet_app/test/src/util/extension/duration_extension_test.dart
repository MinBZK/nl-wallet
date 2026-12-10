import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/util/extension/duration_extension.dart';

void main() {
  test('should return 3 for a 90 days duration', () async {
    expect(const Duration(days: 90).inMonths, 3);
  });

  test('should return 1 for a 45 days duration', () async {
    expect(const Duration(days: 45).inMonths, 1);
  });

  test('should return 0 for a 0 days duration', () async {
    expect(Duration.zero.inMonths, 0);
  });
}

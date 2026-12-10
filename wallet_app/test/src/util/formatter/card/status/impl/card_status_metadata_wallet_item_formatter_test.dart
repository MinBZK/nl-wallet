import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/domain/model/card/status/card_status.dart';
import 'package:wallet/src/util/formatter/card/status/impl/card_status_metadata_wallet_item_formatter.dart';

void main() {
  final mockDateTime = DateTime.now();

  late CardStatusMetadataWalletItemFormatter formatter;

  setUp(() {
    formatter = CardStatusMetadataWalletItemFormatter();
  });

  test('should return true for validSoon status', () {
    expect(formatter.show(CardStatusValidSoon(validFrom: mockDateTime)), true);
  });

  test('should return false for valid status', () {
    expect(formatter.show(CardStatusValid(validUntil: mockDateTime)), false);
  });

  test('should return true for expiresSoon status', () {
    expect(formatter.show(CardStatusExpiresSoon(validUntil: mockDateTime)), true);
  });

  test('should return true for expired status', () {
    expect(formatter.show(CardStatusExpired(validUntil: mockDateTime)), true);
  });

  test('should return true for revoked status', () {
    expect(formatter.show(const CardStatusRevoked()), true);
  });

  test('should return true for corrupted status', () {
    expect(formatter.show(const CardStatusCorrupted()), true);
  });

  test('should return true for undetermined status', () {
    expect(formatter.show(const CardStatusUndetermined()), true);
  });
}

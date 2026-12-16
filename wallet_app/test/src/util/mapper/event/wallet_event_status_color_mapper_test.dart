import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/util/mapper/event/wallet_event_status_color_mapper.dart';

import '../../../mocks/wallet_mock_data.dart';

void main() {
  late WalletEventStatusColorMapper mapper;

  setUp(() {
    mapper = WalletEventStatusColorMapper();
  });

  test('ltc22 ltc23 should not use error color for DeletionEvent', () {
    expect(mapper.useErrorColor(WalletMockData.deletionEvent), isFalse);
  });

  test('ltc22 ltc23 should not use error color for a successful DisclosureEvent', () {
    expect(mapper.useErrorColor(WalletMockData.disclosureEvent), isFalse);
  });

  test('ltc22 ltc23 should use error color for a cancelled DisclosureEvent', () {
    expect(mapper.useErrorColor(WalletMockData.cancelledDisclosureEvent), isTrue);
  });

  test('ltc22 ltc23 should use error color for a failed DisclosureEvent', () {
    expect(mapper.useErrorColor(WalletMockData.failedDisclosureEvent), isTrue);
  });

  test('ltc22 ltc23 should not use error color for a successful IssuanceEvent', () {
    expect(mapper.useErrorColor(WalletMockData.issuanceEvent), isFalse);
  });

  test('ltc22 ltc23 should not use error color for a renewed IssuanceEvent', () {
    expect(mapper.useErrorColor(WalletMockData.issuanceEventCardRenewed), isFalse);
  });

  test('ltc22 ltc23 should use error color for an expired IssuanceEvent', () {
    expect(mapper.useErrorColor(WalletMockData.issuanceEventCardStatusExpired), isTrue);
  });

  test('ltc22 ltc23 should use error color for a revoked IssuanceEvent', () {
    expect(mapper.useErrorColor(WalletMockData.issuanceEventCardStatusRevoked), isTrue);
  });

  test('ltc22 ltc23 should use error color for a corrupted IssuanceEvent', () {
    expect(mapper.useErrorColor(WalletMockData.issuanceEventCardStatusCorrupted), isTrue);
  });

  test('ltc22 ltc23 should not use error color for SignEvent', () {
    expect(mapper.useErrorColor(WalletMockData.signEvent), isFalse);
  });
}

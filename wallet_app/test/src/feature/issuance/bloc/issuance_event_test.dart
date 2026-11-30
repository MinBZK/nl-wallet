import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/feature/issuance/bloc/issuance_bloc.dart';

import '../../../mocks/wallet_mock_data.dart';

void main() {
  test('ltc5 IssuanceInitiated equals works', () {
    final actual = const IssuanceSessionStarted('test');
    final equal = const IssuanceSessionStarted('test');
    final diff = const IssuanceSessionStarted('other');
    expect(actual, equals(equal));
    expect(actual, isNot(diff));
  });

  test('ltc5 IssuancePinToRetrieveCardsConfirmed equals works', () {
    final actual = IssuancePinToRetrieveCardsConfirmed(cards: [WalletMockData.card, WalletMockData.altCard]);
    final equal = IssuancePinToRetrieveCardsConfirmed(cards: [WalletMockData.card, WalletMockData.altCard]);
    final diff = IssuancePinToRetrieveCardsConfirmed(cards: [WalletMockData.card]);
    expect(actual, equals(equal));
    expect(actual, isNot(diff));
  });

  test('ltc5 IssuanceConfirmPinFailed equals works', () {
    final actual = const IssuanceConfirmPinFailed(error: GenericError('test', sourceError: 'test'));
    final equal = const IssuanceConfirmPinFailed(error: GenericError('test', sourceError: 'test'));
    final diff = const IssuanceConfirmPinFailed(error: GenericError('alternative', sourceError: 'alternative'));
    expect(actual, equals(equal));
    expect(actual, isNot(diff));
  });
}

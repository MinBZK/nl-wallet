import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/feature/issuance/argument/issuance_type.dart';
import 'package:wallet/src/feature/issuance/bloc/issuance_bloc.dart';

import '../../../mocks/wallet_mock_data.dart';

void main() {
  test('ltc5 should compare IssuanceInitiated with equals', () {
    final actual = const IssuanceSessionStarted('test');
    final equal = const IssuanceSessionStarted('test');
    final diff = const IssuanceSessionStarted('other');
    final diffType = const IssuanceSessionStarted('test', type: IssuanceType.credentialOffer);

    expect(actual, equals(equal));
    expect(actual, isNot(diff));
    expect(actual, isNot(diffType));
  });

  test('ltc5 should have equality for IssuancePinToRetrieveCardsConfirmed', () {
    final actual = IssuancePinToRetrieveCardsConfirmed(cards: [WalletMockData.card, WalletMockData.altCard]);
    final equal = IssuancePinToRetrieveCardsConfirmed(cards: [WalletMockData.card, WalletMockData.altCard]);
    final diff = IssuancePinToRetrieveCardsConfirmed(cards: [WalletMockData.card]);

    expect(actual, equals(equal));
    expect(actual, isNot(diff));
  });

  test('ltc5 should compare IssuanceConfirmPinFailed with equals', () {
    final actual = const IssuanceConfirmPinFailed(error: GenericError('test', sourceError: 'test'));
    final equal = const IssuanceConfirmPinFailed(error: GenericError('test', sourceError: 'test'));
    final diff = const IssuanceConfirmPinFailed(error: GenericError('alternative', sourceError: 'alternative'));

    expect(actual, equals(equal));
    expect(actual, isNot(diff));
  });
}

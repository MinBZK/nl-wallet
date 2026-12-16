import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/domain/model/event/wallet_event.dart';
import 'package:wallet/src/feature/history/detail/argument/history_detail_screen_argument.dart';

import '../../../../mocks/wallet_mock_data.dart';

void main() {
  test(
    'should yield an identical object when serializing to and from Map<>',
    () {
      final expected = HistoryDetailScreenArgument(
        walletEvent: WalletEvent.issuance(
          dateTime: DateTime(2024),
          card: WalletMockData.card,
          status: EventStatus.success,
          eventType: IssuanceEventType.cardIssued,
        ),
      );
      final serialized = expected.toMap();
      final result = HistoryDetailScreenArgument.fromMap(serialized);

      expect(result, expected);
    },
  );

  test(
    'should behave as expected for hashCode',
    () {
      final a = HistoryDetailScreenArgument(walletEvent: WalletMockData.disclosureEvent);
      final b = HistoryDetailScreenArgument(walletEvent: WalletMockData.signEvent);

      expect(a.hashCode, a.hashCode);
      expect(a.hashCode, isNot(b.hashCode));
    },
  );
}

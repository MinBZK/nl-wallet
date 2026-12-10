import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';
import 'package:wallet/src/feature/disclosure/widget/card_attribute_row.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../mocks/wallet_mock_data.dart';

void main() {
  testWidgets('ltc15 should render the card title', (WidgetTester tester) async {
    await tester.pumpWidgetWithAppWrapper(
      CardAttributeRow(
        entry: {WalletMockData.card: WalletMockData.card.attributes}.entries.first,
      ),
    );

    expect(find.textContaining(WalletMockData.card.title.testValue), findsOneWidget);
  });

  testWidgets('ltc15 should render the card attribute labels', (WidgetTester tester) async {
    await tester.pumpWidgetWithAppWrapper(
      CardAttributeRow(
        entry: {WalletMockData.card: WalletMockData.card.attributes}.entries.first,
      ),
    );

    for (final attribute in WalletMockData.card.attributes) {
      expect(find.text(attribute.label.testValue), findsOneWidget);
    }
  });
}

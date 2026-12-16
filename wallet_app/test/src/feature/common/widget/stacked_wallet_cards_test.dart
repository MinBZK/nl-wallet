import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';
import 'package:wallet/src/feature/common/widget/stacked_wallet_cards.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../mocks/wallet_mock_data.dart';
import '../../../test_util/golden_utils.dart';

void main() {
  const kGoldenSize = Size(300, 270);

  group('goldens', () {
    testGoldens(
      'stacked wallet cards light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          StackedWalletCards(
            cards: [
              WalletMockData.card,
              WalletMockData.altCard,
            ],
          ),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('stacked_wallet_cards/default.light');
      },
    );

    testGoldens(
      'stacked wallet cards 3x light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          StackedWalletCards(
            cards: [
              WalletMockData.card,
              WalletMockData.altCard,
            ],
          ),
          textScaleSize: 3,
          surfaceSize: const Size(300, 590),
        );
        await screenMatchesGolden('stacked_wallet_cards/default.light.3x');
      },
    );
  });

  group('widgets', () {
    testWidgets('should show the card titles', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        StackedWalletCards(
          cards: [
            WalletMockData.card,
            WalletMockData.card,
          ],
        ),
      );

      // Validate that the widget exists
      final widgetFinder = find.text(WalletMockData.card.title.testValue);

      expect(widgetFinder, findsNWidgets(2));
    });
  });
}

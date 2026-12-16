import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/feature/common/widget/select_card_row.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../mocks/wallet_mock_data.dart';
import '../../../test_util/golden_utils.dart';

void main() {
  const kGoldenSize = Size(350, 80);

  group('goldens', () {
    testGoldens(
      'select card row light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          SelectCardRow(
            card: WalletMockData.card,
            onPressed: () {},
          ),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('select_card_row/default.light');
      },
    );
    testGoldens(
      'select card row dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          SelectCardRow(
            card: WalletMockData.altCard,
            onPressed: () {},
          ),
          surfaceSize: kGoldenSize,
          brightness: Brightness.dark,
        );
        await screenMatchesGolden('select_card_row/default.dark');
      },
    );
  });

  group('widgets', () {
    testWidgets('should show the widgets', (tester) async {
      final testCard = WalletMockData.simpleRenderingCard;
      await tester.pumpWidgetWithAppWrapper(
        SelectCardRow(
          card: testCard,
          onPressed: () {},
        ),
      );

      // Validate that the widget exists
      final titleFinder = find.text(testCard.metadata.first.name);

      expect(titleFinder, findsOneWidget);
      // Look for subtitle
      if (testCard.metadata.first.rawSummary != null) {
        final subtitleFinder = find.text(testCard.metadata.first.rawSummary ?? '');
        expect(subtitleFinder, findsOneWidget);
      }
    });

    testWidgets('should fire onCardSelectionToggled with the correct id when tapped', (tester) async {
      bool isPressed = false;
      await tester.pumpWidgetWithAppWrapper(
        SelectCardRow(
          card: WalletMockData.card,
          onPressed: () => isPressed = true,
        ),
      );

      // Validate that the widget exists
      final itemFinder = find.byType(SelectCardRow);
      await tester.tap(itemFinder);

      expect(isPressed, isTrue);
    });
  });
}

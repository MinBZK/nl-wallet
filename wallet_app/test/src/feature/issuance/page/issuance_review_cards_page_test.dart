import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/domain/model/card/metadata/card_display_metadata.dart';
import 'package:wallet/src/feature/issuance/page/issuance_review_cards_page.dart';
import 'package:wallet/src/util/extension/localized_text_extension.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../mocks/wallet_mock_data.dart';
import '../../../test_util/test_utils.dart';

void main() {
  group('widgets', () {
    testWidgets('should name each check details button after its card when the cards share a title', (tester) async {
      final semanticsHandle = tester.ensureSemantics();

      final card = WalletMockData.card;
      final sameTitleCard = card.copyWith(
        attestationId: 'id2',
        metadata: [
          CardDisplayMetadata(
            language: WalletMockData.testLocale,
            name: card.metadata.single.name,
            rawSummary: 'Other subtitle',
          ),
        ],
      );
      await tester.pumpWidgetWithAppWrapper(
        IssuanceReviewCardsPage(
          offeredCards: [card, sameTitleCard],
          renewedCards: const [],
          onAccept: (_) {},
          onDecline: () {},
        ),
      );

      final l10n = await TestUtils.englishLocalizations;
      for (final it in [card, sameTitleCard]) {
        final label = l10n.issuanceReviewCardsPageShowDetailsCtaSemanticsLabel(
          '${it.title.testValue}, ${it.summary.testValue}',
        );
        expect(
          tester.getSemantics(find.bySemanticsLabel(label)),
          isSemantics(label: label, isButton: true, hasTapAction: true),
        );
      }

      semanticsHandle.dispose();
    });

    testWidgets('should name the check details button after the card title when the card has no summary', (
      tester,
    ) async {
      final semanticsHandle = tester.ensureSemantics();

      final card = WalletMockData.card.copyWith(
        metadata: [
          CardDisplayMetadata(
            language: WalletMockData.testLocale,
            name: WalletMockData.card.metadata.single.name,
          ),
        ],
      );
      await tester.pumpWidgetWithAppWrapper(
        IssuanceReviewCardsPage(
          offeredCards: [card],
          renewedCards: const [],
          onAccept: (_) {},
          onDecline: () {},
        ),
      );

      final l10n = await TestUtils.englishLocalizations;
      final label = l10n.issuanceReviewCardsPageShowDetailsCtaSemanticsLabel(card.title.testValue);

      expect(
        tester.getSemantics(find.bySemanticsLabel(label)),
        isSemantics(label: label, isButton: true, hasTapAction: true),
      );

      semanticsHandle.dispose();
    });
  });
}

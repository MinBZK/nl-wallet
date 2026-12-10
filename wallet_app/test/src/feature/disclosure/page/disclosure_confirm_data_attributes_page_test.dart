import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';
import 'package:wallet/src/domain/model/disclosure/disclose_card_request.dart';
import 'package:wallet/src/domain/model/organization.dart';
import 'package:wallet/src/feature/disclosure/page/disclosure_confirm_data_attributes_page.dart';
import 'package:wallet/src/util/extension/string_extension.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../mocks/wallet_mock_data.dart';
import '../../../test_util/test_utils.dart';

void main() {
  testWidgets('ltc15 should show the card titles', (tester) async {
    await tester.pumpWidgetWithAppWrapper(
      DisclosureConfirmDataAttributesPage(
        onAcceptPressed: () {},
        onDeclinePressed: () {},
        onAlternativeCardSelected: (update) {},
        relyingParty: WalletMockData.organization,
        cardRequests: [
          DiscloseCardRequest.fromCard(WalletMockData.card),
          DiscloseCardRequest.fromCard(WalletMockData.altCard),
        ],
        requestPurpose: 'data purpose'.untranslated,
      ),
    );

    // Check if the card title is shown
    final cardFinder = find.textContaining(WalletMockData.card.title.testValue);

    expect(cardFinder, findsOneWidget);
    // Check if the altCard title is shown
    final altCardFinder = find.textContaining(WalletMockData.altCard.title.testValue);
    expect(altCardFinder, findsOneWidget);
  });

  testWidgets('ltc15 should show the organization title', (tester) async {
    await tester.pumpWidgetWithAppWrapper(
      DisclosureConfirmDataAttributesPage(
        onAcceptPressed: () {},
        onDeclinePressed: () {},
        onAlternativeCardSelected: (update) {},
        relyingParty: WalletMockData.organization,
        cardRequests: [DiscloseCardRequest.fromCard(WalletMockData.card)],
        requestPurpose: 'data purpose'.untranslated,
      ),
    );

    // Organization name should be shown 2 times on this screen:
    // - title
    // - organization detail row
    final orgNameFinder = find.textContaining(WalletMockData.organization.displayName);

    expect(orgNameFinder, findsNWidgets(2));
  });

  testWidgets('ltc15 should show the data purpose', (tester) async {
    await tester.pumpWidgetWithAppWrapper(
      DisclosureConfirmDataAttributesPage(
        onAcceptPressed: () {},
        onDeclinePressed: () {},
        onAlternativeCardSelected: (update) {},
        relyingParty: WalletMockData.organization,
        cardRequests: [DiscloseCardRequest.fromCard(WalletMockData.card)],
        requestPurpose: 'data purpose'.untranslated,
      ),
    );

    // Check if the purpose is shown
    final titleFinder = find.text('data purpose');

    expect(titleFinder, findsOneWidget);
  });

  testWidgets('should hide the purpose section when the purpose is empty', (tester) async {
    await tester.pumpWidgetWithAppWrapper(
      DisclosureConfirmDataAttributesPage(
        onAcceptPressed: () {},
        onDeclinePressed: () {},
        onAlternativeCardSelected: (update) {},
        relyingParty: WalletMockData.organization,
        cardRequests: [DiscloseCardRequest.fromCard(WalletMockData.card)],
        requestPurpose: const {},
      ),
    );

    final l10n = await TestUtils.englishLocalizations;

    expect(find.text(l10n.disclosureConfirmDataAttributesSubtitlePurpose), findsNothing);
  });

  testWidgets('ltc15 should call the callback when the decline button is pressed', (tester) async {
    bool isCalled = false;
    await tester.pumpWidgetWithAppWrapper(
      DisclosureConfirmDataAttributesPage(
        onAcceptPressed: () {},
        onDeclinePressed: () => isCalled = true,
        onAlternativeCardSelected: (update) {},
        relyingParty: WalletMockData.organization,
        cardRequests: [DiscloseCardRequest.fromCard(WalletMockData.card)],
        requestPurpose: 'data purpose'.untranslated,
      ),
    );

    // Check if the deny listener is triggered correctly
    final l10n = await TestUtils.englishLocalizations;
    final declineButtonFinder = find.text(l10n.disclosureConfirmDataAttributesPageDenyCta, skipOffstage: false);
    // Scroll the button into the viewport so it can be tapped
    await tester.scrollUntilVisible(declineButtonFinder, 50);
    await tester.pumpAndSettle();
    await tester.tap(declineButtonFinder);

    expect(isCalled, isTrue);
  });

  testWidgets('ltc15 should call the callback when the accept button is pressed', (tester) async {
    bool isCalled = false;
    await tester.pumpWidgetWithAppWrapper(
      DisclosureConfirmDataAttributesPage(
        onAcceptPressed: () => isCalled = true,
        onDeclinePressed: () {},
        onAlternativeCardSelected: (update) {},
        relyingParty: WalletMockData.organization,
        cardRequests: [DiscloseCardRequest.fromCard(WalletMockData.card)],
        requestPurpose: 'data purpose'.untranslated,
      ),
    );

    // Check if accept listener is triggered correctly
    final l10n = await TestUtils.englishLocalizations;
    final acceptButtonFinder = find.text(l10n.disclosureConfirmDataAttributesPageApproveCta, skipOffstage: false);
    // Scroll the button into the viewport so it can be tapped
    await tester.scrollUntilVisible(acceptButtonFinder, 50);
    await tester.pumpAndSettle();
    await tester.tap(acceptButtonFinder);

    expect(isCalled, isTrue);
  });

  testWidgets('should hide the privacy policy section and its divider without a privacy policy url', (tester) async {
    final l10n = await TestUtils.englishLocalizations;
    // Tall enough to build every sliver, so all dividers can be counted.
    const surfaceSize = Size(375, 3000);

    Future<int> pumpAndCountDividers(Organization relyingParty) async {
      await tester.pumpWidgetWithAppWrapper(
        DisclosureConfirmDataAttributesPage(
          onAcceptPressed: () {},
          onDeclinePressed: () {},
          onAlternativeCardSelected: (update) {},
          relyingParty: relyingParty,
          cardRequests: [DiscloseCardRequest.fromCard(WalletMockData.card)],
          requestPurpose: 'data purpose'.untranslated,
        ),
        surfaceSize: surfaceSize,
      );
      return find.byType(Divider).evaluate().length;
    }

    final withUrl = await pumpAndCountDividers(WalletMockData.organization);

    expect(find.text(l10n.privacySectionTitle), findsOneWidget);

    final withoutUrl = await pumpAndCountDividers(WalletMockData.organization.copyWith(privacyPolicyUri: null));
    expect(find.text(l10n.privacySectionTitle), findsNothing);
    expect(withoutUrl, withUrl - 1);
  });
}

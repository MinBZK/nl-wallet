import 'dart:ui';

import 'package:collection/collection.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/domain/model/card/format/attestation_format.dart';
import 'package:wallet/src/domain/model/card/wallet_card.dart';
import 'package:wallet/src/domain/model/event/wallet_event.dart';
import 'package:wallet/src/feature/common/screen/request_details_screen.dart';
import 'package:wallet/src/util/extension/localized_text_extension.dart';
import 'package:wallet/src/util/extension/string_extension.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../mocks/wallet_mock_data.dart';
import '../../../test_util/golden_utils.dart';
import '../../../test_util/test_utils.dart';

void main() {
  group('widgets', () {
    testWidgets("should show the event's attributes labels", (tester) async {
      final event = WalletMockData.disclosureEvent;
      await tester.pumpWidgetWithAppWrapper(
        RequestDetailsScreen.forDisclosureEvent(
          'Title',
          event,
        ),
      );

      final allAttributes = event.cards.map((card) => card.attributes).flattened;
      final allLabels = allAttributes.map((attribute) => attribute.label.testValue);
      for (final label in allLabels) {
        expect(find.text(label), findsOneWidget);
      }
    });

    testWidgets("should show the event's purpose", (tester) async {
      final event = WalletMockData.disclosureEvent;
      await tester.pumpWidgetWithAppWrapper(
        RequestDetailsScreen.forDisclosureEvent(
          'Title',
          event,
        ),
      );

      expect(find.text(event.purpose.testValue), findsOneWidget);
    });

    testWidgets("should hide the purpose section when the event's purpose is empty", (tester) async {
      final event = WalletEvent.disclosure(
        dateTime: DateTime(2024, 3, 1),
        status: EventStatus.success,
        relyingParty: WalletMockData.organization,
        purpose: const {},
        cards: [WalletMockData.card],
        type: DisclosureType.regular,
      ) as DisclosureEvent;
      await tester.pumpWidgetWithAppWrapper(
        RequestDetailsScreen.forDisclosureEvent(
          'Title',
          event,
        ),
      );

      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.historyDetailScreenPurposeTitle), findsNothing);
    });

    testWidgets('should render read-only cards without the View CTA for a stopped (cancelled) event', (tester) async {
      final event = WalletMockData.cancelledDisclosureEvent;
      await tester.pumpWidgetWithAppWrapper(
        RequestDetailsScreen.forDisclosureEvent(
          'Title',
          event,
        ),
      );

      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(event.cards.first.attributes.first.label.testValue), findsOneWidget);
      expect(find.text(l10n.sharedAttributesCardCta), findsNothing);
    });

    testWidgets('should keep the interactive View CTA for a failed (error) event', (tester) async {
      final event = WalletMockData.failedDisclosureEvent;
      await tester.pumpWidgetWithAppWrapper(
        RequestDetailsScreen.forDisclosureEvent(
          'Title',
          event,
        ),
      );

      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.sharedAttributesCardCta), findsWidgets);
    });
  });

  group('goldens', () {
    testGoldens('RequestDetails - light', (tester) async {
      final l10n = await TestUtils.englishLocalizations;
      await tester.pumpWidgetWithAppWrapper(
        RequestDetailsScreen.forDisclosureEvent(
          l10n.requestDetailScreenTitle,
          WalletMockData.disclosureEvent,
        ),
      );

      await screenMatchesGolden('request_details/default.light');
    });

    testGoldens('RequestDetails, event without attributes - light', (tester) async {
      final l10n = await TestUtils.englishLocalizations;
      await tester.pumpWidgetWithAppWrapper(
        RequestDetailsScreen.forDisclosureEvent(
          l10n.requestDetailScreenTitle,
          WalletEvent.disclosure(
            dateTime: DateTime(2024, 3, 1),
            status: EventStatus.error,
            relyingParty: WalletMockData.organization,
            purpose: 'Sample where no attributes are available'.untranslated,
            cards: [
              WalletCard(
                attestationId: 'id',
                attestationType: 'com.example.attestationType',
                format: AttestationFormat.sdJwt,
                issuer: WalletMockData.organization,
                status: WalletMockData.status,
                metadata: WalletMockData.card.metadata,
                attributes: [],
              ),
            ],
            type: DisclosureType.regular,
          ) as DisclosureEvent,
        ),
      );

      await screenMatchesGolden('request_details/no_attributes.light');
    });

    testGoldens('RequestDetails, stopped (cancelled) event - light', (tester) async {
      final l10n = await TestUtils.englishLocalizations;
      await tester.pumpWidgetWithAppWrapper(
        RequestDetailsScreen.forDisclosureEvent(
          l10n.requestDetailScreenTitle,
          WalletMockData.cancelledDisclosureEvent,
        ),
      );

      await screenMatchesGolden('request_details/cancelled.light');
    });

    testGoldens('RequestDetails, stopped (cancelled) event - dark', (tester) async {
      final l10n = await TestUtils.englishLocalizations;
      await tester.pumpWidgetWithAppWrapper(
        RequestDetailsScreen.forDisclosureEvent(
          l10n.requestDetailScreenTitle,
          WalletMockData.cancelledDisclosureEvent,
        ),
        brightness: Brightness.dark,
      );

      await screenMatchesGolden('request_details/cancelled.dark');
    });

    testGoldens('RequestDetails - , dark - landscape', (tester) async {
      final l10n = await TestUtils.englishLocalizations;
      await tester.pumpWidgetWithAppWrapper(
        RequestDetailsScreen.forDisclosureEvent(
          l10n.requestDetailScreenTitle,
          WalletMockData.disclosureEvent,
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );

      await screenMatchesGolden('request_details/default.dark.landscape');
    });
  });
}

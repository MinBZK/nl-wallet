import 'package:bloc_test/bloc_test.dart';
import 'package:clock/clock.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';
import 'package:wallet/src/domain/model/card/format/attestation_format.dart';
import 'package:wallet/src/domain/model/card/status/card_status.dart';
import 'package:wallet/src/domain/model/card/wallet_card.dart';
import 'package:wallet/src/domain/model/wallet_card_detail.dart';
import 'package:wallet/src/feature/card/detail/argument/card_detail_screen_argument.dart';
import 'package:wallet/src/feature/card/detail/bloc/card_detail_bloc.dart';
import 'package:wallet/src/feature/card/detail/card_detail_screen.dart';
import 'package:wallet/src/feature/common/widget/card/wallet_card_item.dart';
import 'package:wallet/src/feature/common/widget/centered_loading_indicator.dart';
import 'package:wallet/src/util/extension/string_extension.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../mocks/wallet_mock_data.dart';
import '../../../test_util/golden_utils.dart';
import '../../../test_util/test_utils.dart';

class MockCardSummaryBloc extends MockBloc<CardDetailEvent, CardDetailState> implements CardDetailBloc {}

void main() {
  CardDetailLoadSuccess cardDetailLoadSuccessMock({CardStatus? status, bool isPidCard = false}) {
    return CardDetailLoadSuccess(
      WalletCardDetail(
        card: WalletMockData.cardWithStatus(status ?? WalletMockData.status),
        mostRecentIssuance: WalletMockData.issuanceEvent,
        mostRecentSuccessfulDisclosure: WalletMockData.disclosureEvent,
      ),
      isPidCard: isPidCard,
    );
  }

  group('goldens', () {
    testGoldens('ltc25 CardDetailLoadSuccess light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          cardDetailLoadSuccessMock(),
        ),
      );
      await screenMatchesGolden('success.light');
    });

    testGoldens('ltc25 CardDetailLoadSuccess dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          cardDetailLoadSuccessMock(),
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('success.dark');
    });

    testGoldens('ltc25 CardDetailLoadSuccess - renewable card - light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          CardDetailLoadSuccess(
            WalletCardDetail(
              card: WalletMockData.card,
              mostRecentIssuance: WalletMockData.issuanceEvent,
              mostRecentSuccessfulDisclosure: WalletMockData.disclosureEvent,
            ),
            isPidCard: true,
          ),
        ),
      );
      await screenMatchesGolden('success.renewable.light');
    });

    testGoldens('ltc25 CardDetailLoadSuccess - renewable card - dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          cardDetailLoadSuccessMock(isPidCard: true),
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('success.renewable.dark');
    });

    testGoldens('ltc25 CardDetailLoadSuccess - renewable card - 2x light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          cardDetailLoadSuccessMock(isPidCard: true),
        ),
        textScaleSize: 2,
      );
      await screenMatchesGolden('success.renewable.light.2x');
    });

    testGoldens('ltc25 CardDetailLoadSuccess - renewable card light - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          cardDetailLoadSuccessMock(isPidCard: true),
        ),
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('success.renewable.light.landscape');
    });

    testGoldens('ltc25 CardDetailLoadInProgress light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          const CardDetailLoadInProgress(),
        ),
      );
      await screenMatchesGolden('loading.light');
    });

    testGoldens('ltc25 CardDetailLoadFailure light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          CardDetailLoadFailure(WalletMockData.card.attestationId!),
        ),
      );
      await screenMatchesGolden('error.light');
    });

    testGoldens('ltc25 CardDetailLoadSuccess status - validSoon light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          cardDetailLoadSuccessMock(status: CardStatusValidSoon(validFrom: WalletMockData.validFrom)),
        ),
      );
      await screenMatchesGolden('status.valid.soon.light');
    });

    testGoldens('ltc25 CardDetailLoadSuccess status - valid light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          cardDetailLoadSuccessMock(status: const CardStatusValid(validUntil: null)),
        ),
      );
      await screenMatchesGolden('status.valid.light');
    });

    testGoldens('ltc25 CardDetailLoadSuccess status - valid - dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        brightness: Brightness.dark,
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          cardDetailLoadSuccessMock(status: const CardStatusValid(validUntil: null)),
        ),
      );
      await screenMatchesGolden('status.valid.dark');
    });

    testGoldens('ltc25 CardDetailLoadSuccess status - valid - PID light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          cardDetailLoadSuccessMock(
            status: const CardStatusValid(validUntil: null),
            isPidCard: true,
          ),
        ),
      );
      await screenMatchesGolden('status.valid.pid.light');
    });

    testGoldens('ltc25 CardDetailLoadSuccess status - valid until light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          cardDetailLoadSuccessMock(status: CardStatusValid(validUntil: WalletMockData.validUntil)),
        ),
      );
      await screenMatchesGolden('status.valid.until.light');
    });

    testGoldens('ltc25 CardDetailLoadSuccess status - valid until - PID light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          cardDetailLoadSuccessMock(
            status: CardStatusValid(validUntil: WalletMockData.validUntil),
            isPidCard: true,
          ),
        ),
      );
      await screenMatchesGolden('status.valid.until.pid.light');
    });

    testGoldens('ltc25 CardDetailLoadSuccess status - expiresSoon light', (tester) async {
      await withClock(Clock.fixed(DateTime(2025, 1, 1)), () async {
        await tester.pumpWidgetWithAppWrapper(
          CardDetailScreen(
            cardTitle: WalletMockData.card.title.testValue,
          ).withState<CardDetailBloc, CardDetailState>(
            MockCardSummaryBloc(),
            cardDetailLoadSuccessMock(status: CardStatusExpiresSoon(validUntil: WalletMockData.validUntil)),
          ),
        );
        await screenMatchesGolden('status.expires.soon.light');
      });
    });

    testGoldens('ltc25 CardDetailLoadSuccess status - expiresSoon - PID light', (tester) async {
      await withClock(Clock.fixed(DateTime(2025, 1, 1)), () async {
        await tester.pumpWidgetWithAppWrapper(
          CardDetailScreen(
            cardTitle: WalletMockData.card.title.testValue,
          ).withState<CardDetailBloc, CardDetailState>(
            MockCardSummaryBloc(),
            cardDetailLoadSuccessMock(
              status: CardStatusExpiresSoon(validUntil: WalletMockData.validUntil),
              isPidCard: true,
            ),
          ),
        );
        await screenMatchesGolden('status.expires.soon.pid.light');
      });
    });

    testGoldens('ltc25 CardDetailLoadSuccess status - expired light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          cardDetailLoadSuccessMock(status: CardStatusExpired(validUntil: WalletMockData.validUntil)),
        ),
      );
      await screenMatchesGolden('status.expired.light');
    });

    testGoldens('ltc25 CardDetailLoadSuccess status - expired - 2x light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        textScaleSize: 2,
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          cardDetailLoadSuccessMock(status: CardStatusExpired(validUntil: WalletMockData.validUntil)),
        ),
      );
      await screenMatchesGolden('status.expired.light.2x');
    });

    testGoldens('ltc25 CardDetailLoadSuccess status - expired - dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        brightness: Brightness.dark,
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          cardDetailLoadSuccessMock(status: CardStatusExpired(validUntil: WalletMockData.validUntil)),
        ),
      );
      await screenMatchesGolden('status.expired.dark');
    });

    testGoldens('ltc25 CardDetailLoadSuccess status - expired - PID light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          cardDetailLoadSuccessMock(
            status: CardStatusExpired(validUntil: WalletMockData.validUntil),
            isPidCard: true,
          ),
        ),
      );
      await screenMatchesGolden('status.expired.pid.light');
    });

    testGoldens('ltc25 CardDetailLoadSuccess status - revoked light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          cardDetailLoadSuccessMock(status: const CardStatusRevoked()),
        ),
      );
      await screenMatchesGolden('status.revoked.light');
    });

    testGoldens('ltc25 CardDetailLoadSuccess status - revoked - PID light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          cardDetailLoadSuccessMock(
            status: const CardStatusRevoked(),
            isPidCard: true,
          ),
        ),
      );
      await screenMatchesGolden('status.revoked.pid.light');
    });

    testGoldens('ltc25 CardDetailLoadSuccess status - corrupted light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          cardDetailLoadSuccessMock(status: const CardStatusCorrupted()),
        ),
      );
      await screenMatchesGolden('status.corrupted.light');
    });

    testGoldens('ltc25 CardDetailLoadSuccess status - corrupted - PID light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          cardDetailLoadSuccessMock(
            status: const CardStatusCorrupted(),
            isPidCard: true,
          ),
        ),
      );
      await screenMatchesGolden('status.corrupted.pid.light');
    });

    testGoldens('ltc25 CardDetailLoadSuccess status - undetermined light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          cardDetailLoadSuccessMock(status: const CardStatusUndetermined()),
        ),
      );
      await screenMatchesGolden('status.undetermined.light');
    });

    testGoldens('ltc25 CardDetailLoadSuccess status - undetermined - dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        brightness: Brightness.dark,
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          cardDetailLoadSuccessMock(status: const CardStatusUndetermined()),
        ),
      );
      await screenMatchesGolden('status.undetermined.dark');
    });

    testGoldens('ltc25 CardDetailLoadSuccess status - undetermined - PID light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          cardDetailLoadSuccessMock(
            status: const CardStatusUndetermined(),
            isPidCard: true,
          ),
        ),
      );
      await screenMatchesGolden('status.undetermined.pid.light');
    });
  });

  group('widgets', () {
    testWidgets('ltc25 should show the card', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          cardDetailLoadSuccessMock(),
        ),
      );

      // Validate that the widget exists
      final cardTitleFinder = find.text(WalletMockData.card.title.testValue);

      expect(cardTitleFinder, findsNWidgets(2)); // Screen title + title on card
    });

    testWidgets('ltc25 should render loading with title and loading indicator', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          const CardDetailLoadInProgress(),
        ),
      );

      final cardTitleFinder = find.text(WalletMockData.card.title.testValue);

      expect(cardTitleFinder, findsAtLeast(1));

      // Validate that the loader is shown
      final loadingIndicatorFinder = find.byType(CenteredLoadingIndicator);
      expect(loadingIndicatorFinder, findsOneWidget);
    });

    testWidgets('ltc25 should render loading with card with title and card', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          CardDetailLoadInProgress(card: WalletMockData.card),
        ),
      );

      // Find the card title
      final cardTitleFinder = find.text(WalletMockData.card.title.testValue);

      expect(cardTitleFinder, findsAtLeast(1));

      // Find the preview card
      final cardFinder = find.byType(WalletCardItem);
      expect(cardFinder, findsOneWidget);

      // Validate that the loader is shown
      final loadingIndicatorFinder = find.byType(CenteredLoadingIndicator);
      expect(loadingIndicatorFinder, findsOneWidget);
    });

    testWidgets('ltc25 should render the error with retry cta', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        CardDetailScreen(
          cardTitle: WalletMockData.card.title.testValue,
        ).withState<CardDetailBloc, CardDetailState>(
          MockCardSummaryBloc(),
          CardDetailLoadFailure(WalletMockData.card.attestationId!),
        ),
      );

      final l10n = await TestUtils.englishLocalizations;
      final retryFinder = find.text(l10n.generalRetry);

      expect(retryFinder, findsOneWidget);
    });
  });

  group('unit', () {
    test('should extract CardDetailScreenArgument from RouteSettings', () async {
      final inputCard = WalletCard(
        attestationId: 'id',
        attestationType: 'com.example.docType',
        format: AttestationFormat.sdJwt,
        issuer: WalletMockData.organization,
        status: WalletMockData.status,
        attributes: const [],
      );
      final CardDetailScreenArgument inputArgument = CardDetailScreenArgument(
        card: inputCard,
        cardId: inputCard.attestationId!,
        cardTitle: ''.untranslated,
      );
      final resultArgument = CardDetailScreen.getArgument(RouteSettings(arguments: inputArgument.toJson()));

      expect(resultArgument, inputArgument);
    });
  });
}

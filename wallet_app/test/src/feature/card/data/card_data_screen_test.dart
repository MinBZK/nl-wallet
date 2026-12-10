import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';
import 'package:wallet/src/domain/model/card/status/card_status.dart';
import 'package:wallet/src/feature/card/data/bloc/card_data_bloc.dart';
import 'package:wallet/src/feature/card/data/card_data_screen.dart';
import 'package:wallet/src/util/formatter/attribute_value_formatter.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../mocks/wallet_mock_data.dart';
import '../../../test_util/golden_utils.dart';
import '../../../test_util/test_utils.dart';

class MockCardDataBloc extends MockBloc<CardDataEvent, CardDataState> implements CardDataBloc {}

void main() {
  group('goldens', () {
    testGoldens('ltc25 CardDataLoadSuccess light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const CardDataScreen(cardTitle: 'Title').withState<CardDataBloc, CardDataState>(
          MockCardDataBloc(),
          CardDataLoadSuccess(WalletMockData.card),
        ),
      );
      await screenMatchesGolden('success.light');
    });

    testGoldens('ltc25 CardDataLoadSuccess dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const CardDataScreen(cardTitle: 'Title').withState<CardDataBloc, CardDataState>(
          MockCardDataBloc(),
          CardDataLoadSuccess(WalletMockData.card),
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('success.dark');
    });

    testGoldens('ltc25 CardDataLoadSuccess status - validSoon dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const CardDataScreen(cardTitle: 'Title').withState<CardDataBloc, CardDataState>(
          MockCardDataBloc(),
          CardDataLoadSuccess(
            WalletMockData.cardWithStatus(CardStatusValidSoon(validFrom: WalletMockData.validFrom)),
          ),
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('status.valid.soon.dark');
    });

    testGoldens('ltc25 CardDataLoadSuccess status - valid dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const CardDataScreen(cardTitle: 'Title').withState<CardDataBloc, CardDataState>(
          MockCardDataBloc(),
          CardDataLoadSuccess(
            WalletMockData.cardWithStatus(const CardStatusValid(validUntil: null)),
          ),
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('status.valid.dark');
    });

    testGoldens('ltc25 CardDataLoadSuccess status - expiresSoon dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const CardDataScreen(cardTitle: 'Title').withState<CardDataBloc, CardDataState>(
          MockCardDataBloc(),
          CardDataLoadSuccess(
            WalletMockData.cardWithStatus(CardStatusExpiresSoon(validUntil: WalletMockData.validUntil)),
          ),
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('status.expires.soon.dark');
    });

    testGoldens('ltc25 CardDataLoadSuccess status - expired dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const CardDataScreen(cardTitle: 'Title').withState<CardDataBloc, CardDataState>(
          MockCardDataBloc(),
          CardDataLoadSuccess(
            WalletMockData.cardWithStatus(CardStatusExpired(validUntil: WalletMockData.validUntil)),
          ),
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('status.expired.dark');
    });

    testGoldens('ltc25 CardDataLoadSuccess status - revoked dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const CardDataScreen(cardTitle: 'Title').withState<CardDataBloc, CardDataState>(
          MockCardDataBloc(),
          CardDataLoadSuccess(WalletMockData.cardWithStatus(const CardStatusRevoked())),
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('status.revoked.dark');
    });

    testGoldens('ltc25 CardDataLoadSuccess status - corrupted dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const CardDataScreen(cardTitle: 'Title').withState<CardDataBloc, CardDataState>(
          MockCardDataBloc(),
          CardDataLoadSuccess(WalletMockData.cardWithStatus(const CardStatusCorrupted())),
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('status.corrupted.dark');
    });

    testGoldens('ltc25 CardDataLoadSuccess status - undetermined dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const CardDataScreen(cardTitle: 'Title').withState<CardDataBloc, CardDataState>(
          MockCardDataBloc(),
          CardDataLoadSuccess(WalletMockData.cardWithStatus(const CardStatusUndetermined())),
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('status.undetermined.dark');
    });

    testGoldens('ltc25 CardDataInitial state light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const CardDataScreen(cardTitle: 'Card Title').withState<CardDataBloc, CardDataState>(
          MockCardDataBloc(),
          CardDataInitial(),
        ),
      );
      await screenMatchesGolden('initial.light');
    });

    testGoldens('ltc25 CardDataLoadInProgress state light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const CardDataScreen(cardTitle: 'Card Title').withState<CardDataBloc, CardDataState>(
          MockCardDataBloc(),
          const CardDataLoadInProgress(),
        ),
      );
      await screenMatchesGolden('loading.light');
    });

    testGoldens('ltc25 CardDataLoadFailure state light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const CardDataScreen(cardTitle: 'Card Title').withState<CardDataBloc, CardDataState>(
          MockCardDataBloc(),
          const CardDataLoadFailure(),
        ),
      );
      await screenMatchesGolden('error.light');
    });
  });

  group('widgets', () {
    testWidgets('ltc25 should show the card title', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const CardDataScreen(cardTitle: 'Card Title').withState<CardDataBloc, CardDataState>(
          MockCardDataBloc(),
          CardDataLoadSuccess(WalletMockData.card),
        ),
      );

      final l10n = await TestUtils.englishLocalizations;

      // Validate that the widget exists
      final titleFinder = find.text(l10n.cardDataScreenTitle(WalletMockData.card.title.testValue));
      final labelFinder = find.text(WalletMockData.textDataAttribute.label.l10nValueForLocale(const Locale('en')));
      final valueFinder = find.text(
        AttributeValueFormatter.formatWithLocale(const Locale('en'), WalletMockData.textDataAttribute.value),
      );

      expect(titleFinder, findsAtLeastNWidgets(1));
      expect(labelFinder, findsOneWidget);
      expect(valueFinder, findsOneWidget);
    });

    testWidgets('ltc25 should render an error when the card cant be loaded', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const CardDataScreen(cardTitle: 'Card Title').withState<CardDataBloc, CardDataState>(
          MockCardDataBloc(),
          const CardDataLoadFailure(),
        ),
      );

      final l10n = await TestUtils.englishLocalizations;

      final errorFinder = find.text(l10n.errorScreenGenericDescription);
      final ctaFinder = find.text(l10n.generalRetry);

      expect(errorFinder, findsAtLeastNWidgets(1));
      expect(ctaFinder, findsOneWidget);
    });

    testWidgets('should expose the revoked status as one labelled announcement, not by icon and colour only', (
      tester,
    ) async {
      await tester.pumpWidgetWithAppWrapper(
        const CardDataScreen(cardTitle: 'Card Title').withState<CardDataBloc, CardDataState>(
          MockCardDataBloc(),
          CardDataLoadSuccess(WalletMockData.cardWithStatus(const CardStatusRevoked())),
        ),
      );

      final l10n = await TestUtils.englishLocalizations;

      final statusSemantics = tester.getSemantics(find.text(l10n.cardStatusMetadataCardDataScreenRevoked));

      expect(
        statusSemantics,
        matchesSemantics(
          label: '${l10n.cardStatusMetadataWalletItemRevoked}\n${l10n.cardStatusMetadataCardDataScreenRevoked}',
        ),
      );
    });
  });
}

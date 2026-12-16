import 'package:bloc_test/bloc_test.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/feature/history/detail/bloc/history_detail_bloc.dart';
import 'package:wallet/src/feature/history/detail/history_detail_screen.dart';
import 'package:wallet/src/feature/history/detail/widget/page/history_detail_deletion_page.dart';
import 'package:wallet/src/feature/history/detail/widget/page/history_detail_disclosure_page.dart';
import 'package:wallet/src/feature/history/detail/widget/page/history_detail_issue_page.dart';
import 'package:wallet/src/feature/history/detail/widget/page/history_detail_sign_page.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../mocks/wallet_mock_data.dart';
import '../../../test_util/golden_utils.dart';
import '../../../test_util/test_utils.dart';

class MockHistoryDetailBloc extends MockBloc<HistoryDetailEvent, HistoryDetailState> implements HistoryDetailBloc {}

const _kVeryTallScreen = Size(400, 3000);

void main() {
  group('goldens', () {
    testGoldens('ltc22 HistoryDetailLoadSuccess light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          HistoryDetailLoadSuccess(WalletMockData.disclosureEvent),
        ),
      );
      await screenMatchesGolden('success.light');
    });

    testGoldens('ltc22 HistoryDetailLoadSuccess issuance - card issued light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          HistoryDetailLoadSuccess(WalletMockData.issuanceEvent),
        ),
      );
      await screenMatchesGolden('success.card.issued.light');
    });

    testGoldens('ltc22 HistoryDetailLoadSuccess issuance - card renewed light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          HistoryDetailLoadSuccess(WalletMockData.issuanceEventCardRenewed),
        ),
      );
      await screenMatchesGolden('success.card.renewed.light');
    });

    testGoldens('ltc22 HistoryDetailLoadSuccess issuance - card status expired light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          HistoryDetailLoadSuccess(WalletMockData.issuanceEventCardStatusExpired),
        ),
      );
      await screenMatchesGolden('success.card.status.expired.light');
    });

    testGoldens('ltc22 HistoryDetailLoadSuccess card renewed - light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          HistoryDetailLoadSuccess(WalletMockData.issuanceEventCardRenewed),
        ),
      );
      await screenMatchesGolden('success.renewed.light');
    });

    testGoldens('ltc22 HistoryDetailLoadSuccess issuance - card status revoked light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          HistoryDetailLoadSuccess(WalletMockData.issuanceEventCardStatusRevoked),
        ),
      );
      await screenMatchesGolden('success.card.status.revoked.light');
    });

    testGoldens('ltc22 HistoryDetailLoadSuccess issuance - card status corrupted light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          HistoryDetailLoadSuccess(WalletMockData.issuanceEventCardStatusCorrupted),
        ),
      );
      await screenMatchesGolden('success.card.status.corrupted.light');
    });

    testGoldens('ltc22 HistoryDetailLoadSuccess deletion - light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          HistoryDetailLoadSuccess(WalletMockData.deletionEvent),
        ),
      );
      await screenMatchesGolden('success.card.deleted.light');
    });

    testGoldens('ltc22 HistoryDetailLoadSuccess deletion - dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          HistoryDetailLoadSuccess(WalletMockData.deletionEvent),
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('success.card.deleted.dark');
    });

    testGoldens('ltc22 HistoryDetailLoadSuccess dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          HistoryDetailLoadSuccess(WalletMockData.disclosureEvent),
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('success.dark');
    });

    testGoldens('ltc22 HistoryDetailLoadSuccess dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          HistoryDetailLoadSuccess(WalletMockData.disclosureEvent),
        ),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );
      await screenMatchesGolden('success.dark.landscape');
    });

    testGoldens('ltc22 HistoryDetailLoadInProgress light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          const HistoryDetailLoadInProgress(),
        ),
      );
      await screenMatchesGolden('loading.light');
    });

    testGoldens('ltc22 Error state light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          const HistoryDetailLoadFailure(GenericError('test', sourceError: 'test')),
        ),
      );
      await screenMatchesGolden('loading.error.light');
    });

    testGoldens('ltc22 Disclose cancelled light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          HistoryDetailLoadSuccess(WalletMockData.cancelledDisclosureEvent),
        ),
      );
      await screenMatchesGolden('cancelled.light');
    });

    testGoldens('ltc22 Disclose cancelled - dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          HistoryDetailLoadSuccess(WalletMockData.cancelledDisclosureEvent),
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('cancelled.dark');
    });

    testGoldens('ltc22 Disclose error - some attributes possibly shared light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          HistoryDetailLoadSuccess(WalletMockData.failedDisclosureEvent),
        ),
      );
      await screenMatchesGolden('disclose.error.light');
    });

    testGoldens('ltc22 Disclose error - no attributes shared light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          HistoryDetailLoadSuccess(
            WalletMockData.failedDisclosureEventNothingShared,
          ),
        ),
      );
      await screenMatchesGolden('disclose.error.nothing_shared.light');
    });

    testGoldens('ltc22 Disclose error - some attributes possibly shared dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          HistoryDetailLoadSuccess(WalletMockData.failedDisclosureEvent),
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('disclose.error.dark');
    });

    testGoldens('ltc22 Login error light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          HistoryDetailLoadSuccess(WalletMockData.failedLoginEvent),
        ),
      );
      await screenMatchesGolden('login.error.light');
    });

    testGoldens('ltc22 Login error - nothing shared light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          HistoryDetailLoadSuccess(WalletMockData.failedLoginEventNothingShared),
        ),
      );
      await screenMatchesGolden('login.error.nothing_shared.light');
    });
  });

  group('widgets', () {
    testWidgets('ltc22 should render a Disclose event with DisclosePage', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          HistoryDetailLoadSuccess(WalletMockData.disclosureEvent),
        ),
        surfaceSize: _kVeryTallScreen,
      );
      final l10n = await TestUtils.englishLocalizations;

      //sharedAttributesCardTitle
      expect(find.byType(HistoryDetailDisclosurePage), findsOneWidget);
      expect(find.textContaining(WalletMockData.organization.displayName), findsAtLeast(1));
      expect(find.text(WalletMockData.disclosureEvent.purpose.testValue), findsOneWidget);
      final count = WalletMockData.disclosureEvent.cards.first.attributes.length.toString();
      expect(find.text('$count from ${WalletMockData.card.title.testValue}'), findsOneWidget);
      expect(find.text(WalletMockData.disclosureEvent.cards.first.attributes.first.label.testValue), findsOneWidget);
      expect(find.text('1 March 2024, 00:00'), findsOneWidget);
      expect(find.text(l10n.privacySectionTitle), findsOneWidget);
      expect(find.text(l10n.privacySectionCta), findsOneWidget);
      expect(find.text(l10n.generalBottomBackCta), findsOneWidget);
    });

    testWidgets('ltc22 should render an Issuance event with IssuePage', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          HistoryDetailLoadSuccess(WalletMockData.issuanceEvent),
        ),
      );
      final l10n = await TestUtils.englishLocalizations;

      expect(find.byType(HistoryDetailIssuePage), findsOneWidget);
      expect(find.textContaining(WalletMockData.organization.displayName), findsOneWidget);
      final count = WalletMockData.issuanceEvent.sharedAttributes.length;
      expect(find.text('$count from ${WalletMockData.card.title.testValue}'), findsOneWidget);
      expect(find.text('1 December 2023, 00:00'), findsOneWidget);
      expect(find.textContaining(l10n.disclosureStopSheetReportIssueCta), findsOneWidget);
      expect(find.text(l10n.generalBottomBackCta), findsOneWidget);
    });

    testWidgets('ltc22 should render a Deletion event with DeletionPage', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          HistoryDetailLoadSuccess(WalletMockData.deletionEvent),
        ),
      );
      final l10n = await TestUtils.englishLocalizations;

      expect(find.byType(HistoryDetailDeletionPage), findsOneWidget);
      expect(find.textContaining(WalletMockData.organization.displayName), findsOneWidget);
      final count = WalletMockData.deletionEvent.sharedAttributes.length;
      expect(find.text('$count from ${WalletMockData.card.title.testValue}'), findsOneWidget);
      expect(find.text('1 May 2024, 00:00'), findsOneWidget);
      // The View CTA must NOT appear on the deletion detail screen.
      expect(find.text(l10n.sharedAttributesCardCta), findsNothing);
      expect(find.textContaining(l10n.disclosureStopSheetReportIssueCta), findsOneWidget);
      expect(find.text(l10n.generalBottomBackCta), findsOneWidget);
    });

    testWidgets('ltc22 should render a Login event with LoginPage', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          HistoryDetailLoadSuccess(WalletMockData.loginEvent),
        ),
        surfaceSize: _kVeryTallScreen,
      );

      final l10n = await TestUtils.englishLocalizations;

      //sharedAttributesCardTitle
      expect(find.byType(HistoryDetailDisclosurePage), findsOneWidget);
      expect(find.textContaining(WalletMockData.organization.displayName), findsAtLeast(1));
      expect(find.text(WalletMockData.loginEvent.purpose.testValue), findsOneWidget);
      final count = WalletMockData.loginEvent.cards.first.attributes.length.toString();
      expect(find.text('$count from ${WalletMockData.card.title.testValue}'), findsOneWidget);
      expect(find.text(WalletMockData.loginEvent.cards.first.attributes.first.label.testValue), findsOneWidget);
      expect(find.text('1 February 2024, 00:00'), findsOneWidget);
      expect(find.text(l10n.privacySectionTitle), findsOneWidget);
      expect(find.text(l10n.privacySectionCta), findsOneWidget);
      expect(find.textContaining(l10n.disclosureStopSheetReportIssueCta), findsOneWidget);
      expect(find.text(l10n.generalBottomBackCta), findsOneWidget);
    });

    testWidgets('ltc22 should render a Sign event with SignPage', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          HistoryDetailLoadSuccess(WalletMockData.signEvent),
        ),
      );

      expect(find.byType(HistoryDetailSignPage), findsOneWidget);
    });

    testWidgets('ltc22 should render the error screen for HistoryDetailLoadFailure', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryDetailScreen().withState<HistoryDetailBloc, HistoryDetailState>(
          MockHistoryDetailBloc(),
          const HistoryDetailLoadFailure(GenericError('test', sourceError: 'test')),
        ),
      );

      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.errorScreenGenericHeadline), findsAtLeast(1));
      expect(find.text(l10n.errorScreenGenericDescriptionCloseVariant), findsOneWidget);
      expect(find.text(l10n.generalClose), findsOneWidget); // CTA to close is visible
    });
  });
}

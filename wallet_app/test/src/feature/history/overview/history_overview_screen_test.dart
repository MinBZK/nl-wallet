import 'dart:collection';

import 'package:bloc_test/bloc_test.dart';
import 'package:collection/collection.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:mocktail/mocktail.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';
import 'package:wallet/src/domain/model/event/wallet_event.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/feature/history/overview/bloc/history_overview_bloc.dart';
import 'package:wallet/src/feature/history/overview/history_overview_screen.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../mocks/wallet_mock_data.dart';
import '../../../test_util/golden_utils.dart';
import '../../../test_util/test_utils.dart';

class MockHistoryOverviewBloc extends MockBloc<HistoryOverviewEvent, HistoryOverviewState>
    implements HistoryOverviewBloc {}

/// Convenience helper – wraps a flat event list in the rolling-window state shape.
HistoryOverviewLoadSuccess successState(
  List<WalletEvent> events, {
  bool hasNextPage = false,
  bool isLoadingMore = false,
}) => HistoryOverviewLoadSuccess(
  pages: SplayTreeMap<int, List<WalletEvent>>()..[0] = events,
  lastLoadedPage: 0,
  hasNextPage: hasNextPage,
  isLoadingMore: isLoadingMore,
);

void main() {
  final historyOverviewLoadSuccessMock = successState(
    [
      WalletMockData.disclosureEvent,
      WalletMockData.disclosureEvent,
      WalletMockData.signEvent,
      WalletMockData.issuanceEvent,
      WalletMockData.issuanceEventCardRenewed,
    ].sortedBy((card) => card.dateTime).reversed.toList() /* sorting is normally handled by repo layer */,
  );

  group('goldens', () {
    testGoldens('ltc22 ltc23 HistoryOverviewLoadSuccess light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryOverviewScreen().withState<HistoryOverviewBloc, HistoryOverviewState>(
          MockHistoryOverviewBloc(),
          historyOverviewLoadSuccessMock,
        ),
      );
      await screenMatchesGolden('success.light');
    });

    testGoldens('ltc22 ltc23 HistoryOverviewLoadSuccess dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryOverviewScreen().withState<HistoryOverviewBloc, HistoryOverviewState>(
          MockHistoryOverviewBloc(),
          historyOverviewLoadSuccessMock,
        ),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('success.dark');
    });

    testGoldens('ltc22 ltc23 HistoryOverviewLoadInProgress light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryOverviewScreen().withState<HistoryOverviewBloc, HistoryOverviewState>(
          MockHistoryOverviewBloc(),
          const HistoryOverviewLoadInProgress(),
        ),
      );
      await screenMatchesGolden('loading.light');
    });

    testGoldens('ltc22 ltc23 HistoryOverviewLoadFailure light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryOverviewScreen().withState<HistoryOverviewBloc, HistoryOverviewState>(
          MockHistoryOverviewBloc(),
          const HistoryOverviewLoadFailure(error: GenericError('', sourceError: 'test')),
        ),
      );
      await screenMatchesGolden('error.light');
    });

    testGoldens('HistoryOverviewLoadSuccess loading more light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryOverviewScreen().withState<HistoryOverviewBloc, HistoryOverviewState>(
          MockHistoryOverviewBloc(),
          successState(
            [
              WalletMockData.disclosureEvent,
              WalletMockData.disclosureEvent,
              WalletMockData.disclosureEvent,
              WalletMockData.disclosureEvent,
              WalletMockData.signEvent,
            ],
            hasNextPage: true,
            isLoadingMore: true,
          ),
        ),
      );
      await screenMatchesGolden('success.loading_more.light');
    });
  });

  group('widgets', () {
    testWidgets('ltc30 should render the card title in OperationAttribute', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryOverviewScreen().withState<HistoryOverviewBloc, HistoryOverviewState>(
          MockHistoryOverviewBloc(),
          successState([
            WalletMockData.issuanceEvent,
          ]),
        ),
      );

      expect(find.text(WalletMockData.issuanceEvent.card.title.testValue), findsOneWidget);
    });

    testWidgets('ltc22 ltc23 should render the organization title in SignAttribute', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryOverviewScreen().withState<HistoryOverviewBloc, HistoryOverviewState>(
          MockHistoryOverviewBloc(),
          successState([
            WalletMockData.signEvent,
          ]),
        ),
      );

      // Sign attribute renders the title of the organization
      expect(find.text(WalletMockData.organization.displayName), findsOneWidget);
    });

    testWidgets('ltc22 ltc23 should render the organization title in InteractionAttribute', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryOverviewScreen().withState<HistoryOverviewBloc, HistoryOverviewState>(
          MockHistoryOverviewBloc(),
          successState([
            WalletMockData.disclosureEvent,
          ]),
        ),
      );

      // Interaction attribute renders the title of the organization
      expect(find.text(WalletMockData.organization.displayName), findsOneWidget);
    });

    testWidgets('ltc22 ltc23 should show the error description and retry cta for HistoryOverviewLoadFailure', (
      tester,
    ) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryOverviewScreen().withState<HistoryOverviewBloc, HistoryOverviewState>(
          MockHistoryOverviewBloc(),
          const HistoryOverviewLoadFailure(error: GenericError('', sourceError: 'test')),
        ),
      );

      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.errorScreenGenericDescription), findsOneWidget);
      expect(find.text(l10n.generalRetry), findsOneWidget);
    });

    testWidgets('ltc22 ltc23 should display type, verifier name and timestamp for Disclosure events', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryOverviewScreen().withState<HistoryOverviewBloc, HistoryOverviewState>(
          MockHistoryOverviewBloc(),
          successState([
            WalletMockData.disclosureEvent,
            WalletMockData.loginEvent,
          ]),
        ),
      );
      final l10n = await TestUtils.englishLocalizations;

      expect(find.text('February 1'), findsOneWidget);
      expect(find.text('March 1'), findsOneWidget);
      expect(find.text(l10n.cardHistoryDisclosureSuccess), findsOneWidget);
      expect(find.text(l10n.cardHistoryLoginSuccess), findsOneWidget);
      expect(find.text(WalletMockData.organization.displayName), findsExactly(2));
    });

    testWidgets('ltc22 ltc23 should show a user aborted indication for a Rejected sharing event', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryOverviewScreen().withState<HistoryOverviewBloc, HistoryOverviewState>(
          MockHistoryOverviewBloc(),
          successState([
            WalletMockData.cancelledDisclosureEvent,
          ]),
        ),
      );
      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.cardHistoryDisclosureCancelled), findsOneWidget);
    });

    testWidgets('ltc22 ltc23 should show a transaction failure indication for a Failed sharing event', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryOverviewScreen().withState<HistoryOverviewBloc, HistoryOverviewState>(
          MockHistoryOverviewBloc(),
          successState([
            WalletMockData.failedDisclosureEvent,
          ]),
        ),
      );
      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.cardHistoryDisclosureError), findsOneWidget);
    });

    testWidgets('ltc22 ltc23 should display type, timestamp, issued cards, and illustration for an Issuance event', (
      tester,
    ) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryOverviewScreen().withState<HistoryOverviewBloc, HistoryOverviewState>(
          MockHistoryOverviewBloc(),
          successState([
            WalletMockData.issuanceEvent,
          ]),
        ),
      );
      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.cardHistoryIssuanceSuccess), findsOneWidget);
      expect(find.textContaining('December 1'), findsOneWidget);
      expect(find.text(WalletMockData.issuanceEvent.card.title.testValue), findsAtLeast(1));
      expect(find.byType(Image), findsOneWidget);
    });

    testWidgets('ltc22 ltc23 should display events in anti-chronological order and categorize events by month', (
      tester,
    ) async {
      await tester.pumpWidgetWithAppWrapper(
        const HistoryOverviewScreen().withState<HistoryOverviewBloc, HistoryOverviewState>(
          MockHistoryOverviewBloc(),
          successState([
            WalletMockData.disclosureEvent,
            WalletMockData.loginEvent,
            WalletMockData.issuanceEvent,
          ]),
        ),
      );

      final firstEvent = find.textContaining('December 1');
      final secondEvent = find.textContaining('February 1');
      final thirdEvent = find.textContaining('March 1');

      expect(tester.getTopLeft(firstEvent).dy, greaterThan(tester.getTopLeft(secondEvent).dy));
      expect(tester.getTopLeft(secondEvent).dy, greaterThan(tester.getTopLeft(thirdEvent).dy));
      expect(find.text('December 2023'), findsOneWidget);
      expect(find.text('February 2024'), findsOneWidget);
      expect(find.text('March 2024'), findsOneWidget);
    });

    testWidgets(
      'should trigger HistoryOverviewLoadNextPageTriggered when scrolling to the bottom and a next page is available',
      (
        tester,
      ) async {
        final bloc = MockHistoryOverviewBloc();
        final events = List.generate(20, (index) => WalletMockData.disclosureEvent);

        await tester.pumpWidgetWithAppWrapper(
          const HistoryOverviewScreen().withState<HistoryOverviewBloc, HistoryOverviewState>(
            bloc,
            successState(events, hasNextPage: true),
          ),
        );

        // Scroll to the bottom to trigger the load more
        await tester.drag(find.byType(CustomScrollView), const Offset(0, -2000));
        await tester.pump();

        verify(() => bloc.add(const HistoryOverviewLoadNextPageTriggered())).called(1);
      },
    );

    testWidgets(
      'should not trigger HistoryOverviewLoadNextPageTriggered when scrolling to the bottom and there is no next page',
      (
        tester,
      ) async {
        final bloc = MockHistoryOverviewBloc();
        final events = List.generate(20, (index) => WalletMockData.disclosureEvent);

        await tester.pumpWidgetWithAppWrapper(
          const HistoryOverviewScreen().withState<HistoryOverviewBloc, HistoryOverviewState>(
            bloc,
            successState(events, hasNextPage: false),
          ),
        );

        // Scroll to the bottom; no more pages are available so no event should be dispatched
        await tester.drag(find.byType(CustomScrollView), const Offset(0, -2000));
        await tester.pump();

        verifyNever(() => bloc.add(const HistoryOverviewLoadNextPageTriggered()));
      },
    );
  });
}

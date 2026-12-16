import 'dart:ui';

import 'package:clock/clock.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/l10n/generated/app_localizations.dart';
import 'package:wallet/src/domain/model/event/wallet_event.dart';
import 'package:wallet/src/domain/model/organization.dart';
import 'package:wallet/src/feature/common/widget/activity_summary.dart';
import 'package:wallet/src/util/extension/string_extension.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../mocks/wallet_mock_data.dart';
import '../../../test_util/golden_utils.dart';
import '../../../test_util/test_utils.dart';

final kGoldenSize = const Size(300, 94);

void main() {
  late AppLocalizations l10n;

  DisclosureEvent disclosureAt(DateTime time, {Organization? relyingParty}) => WalletEvent.disclosure(
    dateTime: time,
    status: EventStatus.success,
    relyingParty: relyingParty ?? WalletMockData.organization,
    purpose: 'disclosure'.untranslated,
    cards: [WalletMockData.card],
    type: DisclosureType.regular,
  ) as DisclosureEvent;

  DeletionEvent deletionAt(DateTime time) => WalletEvent.deletion(
    dateTime: time,
    status: EventStatus.success,
    card: WalletMockData.card,
  ) as DeletionEvent;

  setUp(() async {
    l10n = await TestUtils.englishLocalizations;
  });

  group('mode', () {
    test('should default the mode to last month when no activities are provided', () {
      const summary = ActivitySummary(events: []);
      expect(summary.mode, ActivityDisplayMode.lastMonth);
    });

    test('should use mode today when all provided activities occurred today', () {
      final summary = ActivitySummary(
        events: [
          WalletEvent.issuance(
            dateTime: clock.now(),
            status: EventStatus.success,
            card: WalletMockData.card,
            eventType: IssuanceEventType.cardIssued,
          ),
          WalletEvent.issuance(
            dateTime: clock.now(),
            status: EventStatus.success,
            card: WalletMockData.card,
            eventType: IssuanceEventType.cardIssued,
          ),
        ],
      );
      expect(summary.mode, ActivityDisplayMode.today);
    });

    test('should use mode lastWeek when the provided activities include activities from the last week', () {
      final summary = ActivitySummary(
        events: [
          WalletEvent.issuance(
            dateTime: clock.now(),
            status: EventStatus.success,
            card: WalletMockData.card,
            eventType: IssuanceEventType.cardIssued,
          ),
          WalletEvent.issuance(
            dateTime: clock.now().add(const Duration(days: 3)),
            status: EventStatus.success,
            card: WalletMockData.card,
            eventType: IssuanceEventType.cardIssued,
          ),
          WalletEvent.issuance(
            dateTime: clock.now().add(const Duration(days: 20)),
            status: EventStatus.success,
            card: WalletMockData.card,
            eventType: IssuanceEventType.cardIssued,
          ),
        ],
      );
      expect(summary.mode, ActivityDisplayMode.lastWeek);
    });

    test(
      'should use mode lastMonth when the provided activities only include activities from more than a week ago',
      () {
        final summary = ActivitySummary(
          events: [
            WalletEvent.issuance(
              dateTime: clock.now().add(const Duration(days: 8)),
              status: EventStatus.success,
              card: WalletMockData.card,
              eventType: IssuanceEventType.cardIssued,
            ),
            WalletEvent.issuance(
              dateTime: clock.now().add(const Duration(days: 20)),
              status: EventStatus.success,
              card: WalletMockData.card,
              eventType: IssuanceEventType.cardIssued,
            ),
          ],
        );
        expect(summary.mode, ActivityDisplayMode.lastWeek);
      },
    );

    test('should use mode today when the only activity is a deletion that happened today', () {
      final summary = ActivitySummary(events: [deletionAt(clock.now())]);
      expect(summary.mode, ActivityDisplayMode.today);
    });
  });

  group('widgets', () {
    testWidgets('should show no activities in the empty state', (tester) async {
      await tester.pumpWidgetWithAppWrapper(const ActivitySummary(events: []));

      final emptyFinder = find.text(l10n.activitySummaryEmpty);

      expect(emptyFinder, findsOneWidget);
    });

    testWidgets('should show the card added subtitle', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        ActivitySummary(
          events: [
            WalletEvent.issuance(
              dateTime: clock.now(),
              status: EventStatus.success,
              card: WalletMockData.card,
              eventType: IssuanceEventType.cardIssued,
            ),
          ],
        ),
      );

      final cardsAddedFinder = find.textContaining(
        l10n.activitySummaryCardsAdded(1, 1),
      );

      expect(cardsAddedFinder, findsOneWidget);
    });

    testWidgets('should show the multiple cards added subtitle', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        ActivitySummary(
          events: [
            WalletEvent.issuance(
              dateTime: clock.now(),
              status: EventStatus.success,
              card: WalletMockData.card,
              eventType: IssuanceEventType.cardIssued,
            ),
            WalletEvent.issuance(
              dateTime: clock.now(),
              status: EventStatus.success,
              card: WalletMockData.card,
              eventType: IssuanceEventType.cardIssued,
            ),
            WalletEvent.issuance(
              dateTime: clock.now(),
              status: EventStatus.success,
              card: WalletMockData.card,
              eventType: IssuanceEventType.cardIssued,
            ),
          ],
        ),
      );

      final cardsAddedFinder = find.textContaining(
        l10n.activitySummaryCardsAdded(3, 3),
      );

      expect(cardsAddedFinder, findsOneWidget);
    });

    testWidgets('should show the single card deleted subtitle', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        ActivitySummary(
          events: [deletionAt(clock.now())],
        ),
      );

      final cardsDeletedFinder = find.textContaining(
        l10n.activitySummaryCardsDeleted(1, 1),
      );

      expect(cardsDeletedFinder, findsOneWidget);
    });

    testWidgets('should show the multiple cards deleted subtitle', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        ActivitySummary(
          events: [
            deletionAt(clock.now()),
            deletionAt(clock.now()),
            deletionAt(clock.now()),
          ],
        ),
      );

      final cardsDeletedFinder = find.textContaining(
        l10n.activitySummaryCardsDeleted(3, 3),
      );

      expect(cardsDeletedFinder, findsOneWidget);
    });

    testWidgets('should show both the cards added and deleted subtitles', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        ActivitySummary(
          events: [
            WalletEvent.issuance(
              dateTime: clock.now(),
              status: EventStatus.success,
              card: WalletMockData.card,
              eventType: IssuanceEventType.cardIssued,
            ),
            deletionAt(clock.now()),
          ],
        ),
      );

      expect(find.textContaining(l10n.activitySummaryCardsAdded(1, 1)), findsOneWidget);
      expect(find.textContaining(l10n.activitySummaryCardsDeleted(1, 1)), findsOneWidget);
    });

    testWidgets('should show the relevant organization name', (tester) async {
      final disclosureEvent = disclosureAt(clock.now());
      await tester.pumpWidgetWithAppWrapper(
        ActivitySummary(
          events: [disclosureEvent],
        ),
      );

      final organizationFinder = find.textContaining(
        l10n.activitySummarySharedWith(disclosureEvent.relyingParty.displayName),
      );

      expect(organizationFinder, findsOneWidget);
    });

    testWidgets('should only show the relevant organization name once (no duplicates)', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        ActivitySummary(
          events: [
            disclosureAt(clock.now()),
            disclosureAt(clock.now()),
            disclosureAt(clock.now()),
          ],
        ),
      );

      final organizationFinder = find.textContaining(
        l10n.activitySummarySharedWith(WalletMockData.disclosureEvent.relyingParty.displayName),
      );

      expect(organizationFinder, findsOneWidget);
    });

    testWidgets('should show all 3 relevant organization names', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        ActivitySummary(
          events: [
            disclosureAt(
              clock.now(),
              relyingParty: WalletMockData.organization.copyWith(
                displayName: 'Org-X',
              ),
            ),
            disclosureAt(
              clock.now(),
              relyingParty: WalletMockData.organization.copyWith(
                displayName: 'Org-Y',
              ),
            ),
            disclosureAt(
              clock.now(),
              relyingParty: WalletMockData.organization.copyWith(
                displayName: 'Org-Z',
              ),
            ),
          ],
        ),
      );

      final orgXFinder = find.textContaining('Org-X');
      final orgYFinder = find.textContaining('Org-Y');
      final orgZFinder = find.textContaining('Org-Z');

      expect(orgXFinder, findsOneWidget);
      expect(orgYFinder, findsOneWidget);
      expect(orgZFinder, findsOneWidget);
    });

    testWidgets('should only write out the first two organizations when there are >3 relevant organizations', (
      tester,
    ) async {
      await tester.pumpWidgetWithAppWrapper(
        ActivitySummary(
          events: [
            disclosureAt(
              clock.now(),
              relyingParty: WalletMockData.organization.copyWith(
                displayName: 'Org-X',
              ),
            ),
            disclosureAt(
              clock.now(),
              relyingParty: WalletMockData.organization.copyWith(
                displayName: 'Org-Y',
              ),
            ),
            disclosureAt(
              clock.now(),
              relyingParty: WalletMockData.organization.copyWith(
                displayName: 'not-shown-a',
              ),
            ),
            disclosureAt(
              clock.now(),
              relyingParty: WalletMockData.organization.copyWith(
                displayName: 'not-shown-b',
              ),
            ),
          ],
        ),
      );

      final orgXFinder = find.textContaining('Org-X');
      final orgYFinder = find.textContaining('Org-Y');
      final notShownA = find.textContaining('not-shown-a');
      final notShownB = find.textContaining('not-shown-b');

      expect(orgXFinder, findsOneWidget);
      expect(orgYFinder, findsOneWidget);
      expect(notShownA, findsNothing);
      expect(notShownB, findsNothing);

      /// Validate that not shown widgets are shown as group.
      final otherOrgsFinder = find.textContaining(l10n.activitySummarySharedWithOthers(2));
      expect(otherOrgsFinder, findsOneWidget);
    });
  });

  group('goldens', () {
    testGoldens('empty state light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const ActivitySummary(events: []),
        surfaceSize: kGoldenSize,
      );
      await screenMatchesGolden('activity_summary/empty.light');
    });

    testGoldens('single card added light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        ActivitySummary(
          events: [
            WalletEvent.issuance(
              dateTime: clock.now(),
              status: EventStatus.success,
              card: WalletMockData.card,
              eventType: IssuanceEventType.cardIssued,
            ),
          ],
        ),
        surfaceSize: kGoldenSize,
      );
      await screenMatchesGolden('activity_summary/single_card_added.light');
    });

    testGoldens('multiple cards added light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        ActivitySummary(
          events: [
            WalletEvent.issuance(
              dateTime: clock.now(),
              status: EventStatus.success,
              card: WalletMockData.card,
              eventType: IssuanceEventType.cardIssued,
            ),
            WalletEvent.issuance(
              dateTime: clock.now(),
              status: EventStatus.success,
              card: WalletMockData.card,
              eventType: IssuanceEventType.cardIssued,
            ),
          ],
        ),
        surfaceSize: kGoldenSize,
      );
      await screenMatchesGolden('activity_summary/multiple_cards_added.light');
    });

    testGoldens('single organization shared with light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        ActivitySummary(
          events: [
            disclosureAt(clock.now()),
          ],
        ),
        surfaceSize: Size(kGoldenSize.width, kGoldenSize.height + 22),
      );
      await screenMatchesGolden('activity_summary/single_org_shared_with.light');
    });

    testGoldens('multiple organizations shared with light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        ActivitySummary(
          events: [
            disclosureAt(
              clock.now(),
              relyingParty: WalletMockData.organization.copyWith(displayName: 'Org-X'),
            ),
            disclosureAt(
              clock.now(),
              relyingParty: WalletMockData.organization.copyWith(displayName: 'Org-Y'),
            ),
            disclosureAt(
              clock.now(),
              relyingParty: WalletMockData.organization.copyWith(displayName: 'Org-Z'),
            ),
          ],
        ),
        surfaceSize: Size(kGoldenSize.width, kGoldenSize.height + 22),
      );
      await screenMatchesGolden('activity_summary/multiple_orgs_shared_with.light');
    });

    testGoldens('more than three organizations shared with light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        ActivitySummary(
          events: [
            disclosureAt(
              clock.now(),
              relyingParty: WalletMockData.organization.copyWith(displayName: 'Org-A'),
            ),
            disclosureAt(
              clock.now(),
              relyingParty: WalletMockData.organization.copyWith(displayName: 'Org-B'),
            ),
            disclosureAt(
              clock.now(),
              relyingParty: WalletMockData.organization.copyWith(displayName: 'Org-C'),
            ),
            disclosureAt(
              clock.now(),
              relyingParty: WalletMockData.organization.copyWith(displayName: 'Org-D'),
            ),
          ],
        ),
        surfaceSize: Size(kGoldenSize.width, kGoldenSize.height + 22),
      );
      await screenMatchesGolden('activity_summary/more_than_three_orgs_shared_with.light');
    });

    testGoldens('all interactions - new cards, renewed cards, deleted cards, shared with, logged in at light', (
      tester,
    ) async {
      await tester.pumpWidgetWithAppWrapper(
        ActivitySummary(
          events: [
            disclosureAt(clock.now()),
            WalletEvent.disclosure(
              dateTime: clock.now(),
              status: EventStatus.success,
              relyingParty: WalletMockData.organization,
              purpose: 'disclosure'.untranslated,
              cards: [WalletMockData.card],
              type: DisclosureType.login,
            ),
            WalletEvent.issuance(
              dateTime: clock.now(),
              status: EventStatus.success,
              card: WalletMockData.card,
              eventType: IssuanceEventType.cardIssued,
            ),
            WalletEvent.issuance(
              dateTime: clock.now(),
              status: EventStatus.success,
              card: WalletMockData.card,
              eventType: IssuanceEventType.cardRenewed,
            ),
            deletionAt(clock.now()),
          ],
        ),
        surfaceSize: Size(kGoldenSize.width, kGoldenSize.height + 88),
      );
      await screenMatchesGolden('activity_summary/all_interactions.light');
    });

    testGoldens('single card deleted light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        ActivitySummary(
          events: [deletionAt(clock.now())],
        ),
        surfaceSize: kGoldenSize,
      );
      await screenMatchesGolden('activity_summary/single_card_deleted.light');
    });
  });
}

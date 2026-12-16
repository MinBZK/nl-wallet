import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';
import 'package:wallet/src/domain/model/event/wallet_event.dart';
import 'package:wallet/src/feature/common/widget/card/wallet_card_item.dart';
import 'package:wallet/src/feature/common/widget/history/wallet_event_row.dart';
import 'package:wallet/src/util/extension/string_extension.dart';
import 'package:wallet/src/wallet_assets.dart';

import '../../../../../wallet_app_test_widget.dart';
import '../../../../mocks/wallet_mock_data.dart';
import '../../../../test_util/golden_utils.dart';

void main() {
  const kGoldenSize = Size(350, 90);

  group('goldens', () {
    testGoldens(
      'wallet_event card issued light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          WalletEventRow(
            event: WalletMockData.issuanceEvent,
            onPressed: () {},
          ),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('wallet_event_row/operation.issued.light');
      },
    );

    testGoldens(
      'wallet_event card issued dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          WalletEventRow(
            event: WalletMockData.issuanceEvent,
            onPressed: () {},
          ),
          brightness: Brightness.dark,
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('wallet_event_row/operation.issued.dark');
      },
    );

    testGoldens(
      'wallet_event card renewed light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          WalletEventRow(
            event: WalletMockData.issuanceEventCardRenewed,
            onPressed: () {},
          ),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('wallet_event_row/operation.renewed.light');
      },
    );

    testGoldens(
      'wallet_event card status expired light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          WalletEventRow(
            event: WalletMockData.issuanceEventCardStatusExpired,
            onPressed: () {},
          ),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('wallet_event_row/operation.expired.light');
      },
    );

    testGoldens(
      'wallet_event card status revoked light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          WalletEventRow(
            event: WalletMockData.issuanceEventCardStatusRevoked,
            onPressed: () {},
          ),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('wallet_event_row/operation.revoked.light');
      },
    );

    testGoldens(
      'wallet_event card status corrupted light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          WalletEventRow(
            event: WalletMockData.issuanceEventCardStatusCorrupted,
            onPressed: () {},
          ),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('wallet_event_row/operation.corrupted.light');
      },
    );

    testGoldens(
      'wallet_event card deleted light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          WalletEventRow(
            event: WalletMockData.deletionEvent,
            onPressed: () {},
          ),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('wallet_event_row/operation.deleted.light');
      },
    );

    testGoldens(
      'wallet_event card deleted dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          WalletEventRow(
            event: WalletMockData.deletionEvent,
            onPressed: () {},
          ),
          brightness: Brightness.dark,
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('wallet_event_row/operation.deleted.dark');
      },
    );

    testGoldens(
      'wallet_event interaction success light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          WalletEventRow(
            event: WalletMockData.disclosureEvent,
            onPressed: () {},
          ),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('wallet_event_row/interaction.success.light');
      },
    );

    testGoldens(
      'wallet_event interaction success dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          WalletEventRow(
            event: WalletMockData.disclosureEvent,
            onPressed: () {},
          ),
          brightness: Brightness.dark,
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('wallet_event_row/interaction.success.dark');
      },
    );

    testGoldens(
      'wallet_event interaction failed light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          WalletEventRow(
            event: WalletMockData.failedDisclosureEvent,
            onPressed: () {},
          ),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('wallet_event_row/interaction.failed.light');
      },
    );

    testGoldens(
      'wallet_event login success light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          WalletEventRow(
            event: WalletMockData.loginEvent,
            onPressed: () {},
          ),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('wallet_event_row/login.success.light');
      },
    );

    testGoldens(
      'wallet_event login success dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          WalletEventRow(
            event: WalletMockData.loginEvent,
            onPressed: () {},
          ),
          brightness: Brightness.dark,
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('wallet_event_row/login.success.dark');
      },
    );

    testGoldens(
      'wallet_event login failed light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          WalletEventRow(
            event: WalletMockData.failedLoginEvent,
            onPressed: () {},
          ),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('wallet_event_row/login.failed.light');
      },
    );

    testGoldens(
      'wallet_event interaction failed - no data shared light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          WalletEventRow(
            event: WalletMockData.failedDisclosureEventNothingShared,
            onPressed: () {},
          ),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('wallet_event_row/interaction.failed.no_data_shared.light');
      },
    );

    testGoldens(
      'wallet_event login failed - no data shared light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          WalletEventRow(
            event: WalletMockData.failedLoginEventNothingShared,
            onPressed: () {},
          ),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('wallet_event_row/login.failed.no_data_shared.light');
      },
    );

    testGoldens(
      'wallet_event interaction rejected light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          WalletEventRow(
            event: WalletEvent.disclosure(
              dateTime: DateTime(2024),
              status: EventStatus.cancelled,
              relyingParty: WalletMockData.organization,
              purpose: 'disclosure'.untranslated,
              cards: [WalletMockData.card],
              type: DisclosureType.regular,
            ),
            onPressed: () {},
          ),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('wallet_event_row/interaction.rejected.light');
      },
    );

    testGoldens(
      'wallet_event signing success light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          WalletEventRow(
            event: WalletMockData.signEvent,
            onPressed: () {},
          ),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('wallet_event_row/signing.success.light');
      },
    );

    testGoldens(
      'wallet_event signing success dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          WalletEventRow(
            event: WalletMockData.signEvent,
            onPressed: () {},
          ),
          brightness: Brightness.dark,
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('wallet_event_row/signing.success.dark');
      },
    );

    testGoldens(
      'wallet_event signing rejected light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          WalletEventRow(
            event: WalletEvent.sign(
              dateTime: DateTime(2024),
              status: EventStatus.cancelled,
              relyingParty: WalletMockData.organization,
              document: WalletMockData.document,
            ),
            onPressed: () {},
          ),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('wallet_event_row/signing.rejected.light');
      },
    );
  });

  group('widgets', () {
    testWidgets('should use the deleted card title for a deletion event', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        WalletEventRow(
          event: WalletMockData.deletionEvent,
          onPressed: () {},
        ),
      );

      // The row title for a deletion event is the title of the deleted card.
      expect(find.text(WalletMockData.deletionEvent.card.title.testValue), findsOneWidget);
    });

    for (final MapEntry(key: outcome, value: event) in {
      'succeeded': WalletMockData.disclosureEvent,
      'possibly failed': WalletMockData.failedDisclosureEvent,
      'failed': WalletMockData.failedDisclosureEventNothingShared,
      'was stopped': WalletMockData.cancelledDisclosureEvent,
    }.entries) {
      testWidgets('should show the share icon when sharing $outcome', (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          WalletEventRow(
            event: event,
            onPressed: () {},
          ),
        );

        expect(
          find.byWidgetPredicate(
            (widget) => widget is ImageIcon && widget.image == const AssetImage(WalletAssets.icon_disclose),
          ),
          findsOneWidget,
        );
      });
    }

    for (final event in [WalletMockData.loginEvent, WalletMockData.failedLoginEvent]) {
      testWidgets('should show the key icon when the login status is ${event.status.name}', (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          WalletEventRow(
            event: event,
            onPressed: () {},
          ),
        );

        expect(find.byIcon(Icons.key_outlined), findsOneWidget);
      });
    }

    testWidgets('should show the handshake icon when the event is a sign event', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        WalletEventRow(
          event: WalletMockData.signEvent,
          onPressed: () {},
        ),
      );

      expect(find.byIcon(Icons.handshake_outlined), findsOneWidget);
    });

    testWidgets('should show the card thumbnail when the event is a card event', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        WalletEventRow(
          event: WalletMockData.issuanceEvent,
          onPressed: () {},
        ),
      );

      expect(find.byType(WalletCardItem), findsOneWidget);
    });

    testWidgets('should trigger the onPressed', (tester) async {
      bool tapped = false;
      await tester.pumpWidgetWithAppWrapper(
        WalletEventRow(
          event: WalletMockData.issuanceEvent,
          onPressed: () => tapped = true,
        ),
      );

      // Validate that the widget exists
      final titleFinder = find.text(WalletMockData.issuanceEvent.card.title.testValue);

      expect(titleFinder, findsOneWidget);

      // Tap any title, as the whole row should be clickable
      await tester.tap(titleFinder.last);
      expect(tapped, true, reason: 'onPressed was not called');
    });
  });
}

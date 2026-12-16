import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/feature/common/builder/request_detail_common_builders.dart';
import 'package:wallet/src/feature/common/widget/card/shared_attributes_card.dart';
import 'package:wallet/src/feature/common/widget/divider_side.dart';
import 'package:wallet/src/feature/history/detail/widget/wallet_event_status_header.dart';
import 'package:wallet/src/util/extension/localized_text_extension.dart';

import '../../../../../wallet_app_test_widget.dart';
import '../../../../mocks/wallet_mock_data.dart';
import '../../../../test_util/test_utils.dart';

void main() {
  testWidgets('should build the status header', (WidgetTester tester) async {
    await tester.pumpWidgetWithAppWrapper(
      _WidgetTestWrapper(
        widgetBuilder: (context) => RequestDetailCommonBuilders.buildStatusHeader(
          context,
          event: WalletMockData.issuanceEventCardStatusExpired,
          side: DividerSide.bottom,
        ),
      ),
    );

    final l10n = await TestUtils.englishLocalizations;

    expect(find.byType(WalletEventStatusHeader), findsOneWidget);
    expect(find.text(l10n.historyDetailScreenIssuanceCardExpiredTitle), findsOneWidget);
  });

  testWidgets('should build the purpose', (WidgetTester tester) async {
    await tester.pumpWidgetWithAppWrapper(
      _WidgetTestWrapper(
        widgetBuilder: (context) => RequestDetailCommonBuilders.buildPurpose(
          context,
          purpose: WalletMockData.disclosureEvent.purpose,
          side: DividerSide.bottom,
        ),
      ),
    );

    final l10n = await TestUtils.englishLocalizations;

    expect(find.text(l10n.historyDetailScreenPurposeTitle), findsOneWidget);
    expect(find.text(WalletMockData.disclosureEvent.purpose.testValue), findsOneWidget);
  });

  testWidgets('should hide the purpose when the purpose is empty', (WidgetTester tester) async {
    await tester.pumpWidgetWithAppWrapper(
      _WidgetTestWrapper(
        widgetBuilder: (context) => RequestDetailCommonBuilders.buildPurpose(
          context,
          purpose: const {},
          side: DividerSide.bottom,
        ),
      ),
    );

    final l10n = await TestUtils.englishLocalizations;

    expect(find.text(l10n.historyDetailScreenPurposeTitle), findsNothing);
  });

  testWidgets('should hide the purpose when the purpose text is blank', (WidgetTester tester) async {
    await tester.pumpWidgetWithAppWrapper(
      _WidgetTestWrapper(
        widgetBuilder: (context) => RequestDetailCommonBuilders.buildPurpose(
          context,
          purpose: {const Locale('en'): '  '},
          side: DividerSide.bottom,
        ),
      ),
    );

    final l10n = await TestUtils.englishLocalizations;

    expect(find.text(l10n.historyDetailScreenPurposeTitle), findsNothing);
  });

  testWidgets('should build the shared attributes', (WidgetTester tester) async {
    await tester.pumpWidgetWithAppWrapper(
      _WidgetTestWrapper(
        widgetBuilder: (context) => RequestDetailCommonBuilders.buildSharedAttributes(
          context,
          cards: WalletMockData.disclosureEvent.cards,
          side: DividerSide.bottom,
        ),
      ),
    );

    final l10n = await TestUtils.englishLocalizations;

    expect(find.byType(SharedAttributesCard), findsNWidgets(WalletMockData.disclosureEvent.cards.length));
    expect(find.text(l10n.historyDetailScreenSharedAttributesTitle), findsOneWidget);
    final totalNrOfAttributes = WalletMockData.disclosureEvent.sharedAttributes.length;
    expect(find.textContaining(totalNrOfAttributes.toString()), findsOneWidget);
  });

  testWidgets('should build the requested attributes', (WidgetTester tester) async {
    await tester.pumpWidgetWithAppWrapper(
      _WidgetTestWrapper(
        widgetBuilder: (context) => RequestDetailCommonBuilders.buildRequestedAttributes(
          context,
          cards: WalletMockData.disclosureEvent.cards,
          side: DividerSide.bottom,
        ),
      ),
    );

    final l10n = await TestUtils.englishLocalizations;

    expect(find.byType(SharedAttributesCard), findsNWidgets(WalletMockData.disclosureEvent.cards.length));
    expect(find.text(l10n.requestDetailsScreenAttributesTitle), findsOneWidget);
    final totalNrOfAttributes = WalletMockData.disclosureEvent.sharedAttributes.length;
    expect(find.textContaining(totalNrOfAttributes.toString()), findsOneWidget);
  });

  testWidgets('should build the policy', (WidgetTester tester) async {
    await tester.pumpWidgetWithAppWrapper(
      _WidgetTestWrapper(
        widgetBuilder: (context) => RequestDetailCommonBuilders.buildPolicy(
          context,
          organization: WalletMockData.disclosureEvent.relyingParty,
          side: DividerSide.bottom,
        ),
      ),
    );

    final l10n = await TestUtils.englishLocalizations;

    expect(find.text(l10n.privacySectionTitle), findsOneWidget);
    expect(find.text(l10n.privacySectionCta), findsOneWidget);
  });

  testWidgets('should hide the policy section without a privacy policy url', (WidgetTester tester) async {
    await tester.pumpWidgetWithAppWrapper(
      _WidgetTestWrapper(
        widgetBuilder: (context) => RequestDetailCommonBuilders.buildPolicy(
          context,
          organization: WalletMockData.disclosureEvent.relyingParty.copyWith(privacyPolicyUri: null),
          side: DividerSide.bottom,
        ),
      ),
    );

    final l10n = await TestUtils.englishLocalizations;

    expect(find.text(l10n.privacySectionTitle), findsNothing);
    expect(find.byType(Divider), findsNothing);
  });

  testWidgets('should build the about organization section', (WidgetTester tester) async {
    await tester.pumpWidgetWithAppWrapper(
      _WidgetTestWrapper(
        widgetBuilder: (context) => RequestDetailCommonBuilders.buildAboutOrganization(
          context,
          organization: WalletMockData.disclosureEvent.relyingParty,
          side: DividerSide.bottom,
        ),
      ),
    );

    final orgDisplayName = WalletMockData.disclosureEvent.relyingParty.displayName;

    expect(find.textContaining(orgDisplayName), findsOneWidget);
  });

  testWidgets('should build the show details section', (WidgetTester tester) async {
    await tester.pumpWidgetWithAppWrapper(
      _WidgetTestWrapper(
        widgetBuilder: (context) => RequestDetailCommonBuilders.buildShowDetails(
          context,
          event: WalletMockData.disclosureEvent,
          side: DividerSide.bottom,
        ),
      ),
    );

    final l10n = await TestUtils.englishLocalizations;

    expect(find.text(l10n.historyDetailScreenShowDetailsCta), findsOneWidget);
  });

  testWidgets('should build the report issue section', (WidgetTester tester) async {
    await tester.pumpWidgetWithAppWrapper(
      _WidgetTestWrapper(
        widgetBuilder: (c) => RequestDetailCommonBuilders.buildReportIssue(c, side: DividerSide.bottom),
      ),
    );

    final l10n = await TestUtils.englishLocalizations;

    expect(find.text(l10n.historyDetailScreenReportIssueCta), findsOneWidget);
  });
}

class _WidgetTestWrapper extends StatelessWidget {
  final WidgetBuilder widgetBuilder;

  const _WidgetTestWrapper({required this.widgetBuilder});

  @override
  Widget build(BuildContext context) => widgetBuilder(context);
}

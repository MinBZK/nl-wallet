import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/feature/report_issue/report_issue_screen.dart';
import 'package:wallet/src/feature/report_issue/reporting_option.dart';

import '../../../wallet_app_test_widget.dart';
import '../../test_util/golden_utils.dart';
import '../../test_util/test_utils.dart';

void main() {
  group('goldens', () {
    testGoldens('ReportIssueScreen light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const ReportIssueScreen(options: ReportingOption.values),
      );
      await screenMatchesGolden('default.light');
    });

    testGoldens('ReportIssueScreen dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const ReportIssueScreen(options: ReportingOption.values),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('default.dark');
    });
  });

  group('widgets', () {
    testWidgets('should show the title and back button', (tester) async {
      await tester.pumpWidgetWithAppWrapper(const ReportIssueScreen(options: ReportingOption.values));

      final l10n = await TestUtils.englishLocalizations;
      final titleFinder = find.text(l10n.reportIssueScreenTitle);
      final backButtonFinder = find.text(l10n.generalBottomBackCta);

      expect(titleFinder, findsOneWidget);
      expect(backButtonFinder, findsOneWidget);
    });
  });
}

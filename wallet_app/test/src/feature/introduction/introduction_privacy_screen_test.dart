import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/feature/introduction/introduction_privacy_screen.dart';

import '../../../wallet_app_test_widget.dart';
import '../../test_util/golden_utils.dart';
import '../../test_util/test_utils.dart';

void main() {
  group('goldens', () {
    testGoldens('IntroductionPrivacyScreen light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IntroductionPrivacyScreen(),
      );
      await tester.pumpAndSettle();

      await screenMatchesGolden('privacy/default.light');
    });

    testGoldens('IntroductionPrivacyScreen dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const IntroductionPrivacyScreen(),
        brightness: Brightness.dark,
      );
      await tester.pumpAndSettle();

      await screenMatchesGolden('privacy/default.dark');
    });
  });

  group('widgets', () {
    testWidgets('should show the privacy title and bullet points', (WidgetTester tester) async {
      await tester.pumpWidgetWithAppWrapper(const IntroductionPrivacyScreen());

      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.introductionPrivacyScreenHeadline), findsAtLeast(1));
      l10n.introductionPrivacyScreenBulletPoints.split('\n').forEach((bulletPoint) {
        expect(find.text(bulletPoint), findsOneWidget);
      });
    });
  });
}

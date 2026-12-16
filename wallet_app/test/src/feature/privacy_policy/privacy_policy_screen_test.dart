import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/feature/privacy_policy/privacy_policy_screen.dart';

import '../../../wallet_app_test_widget.dart';
import '../../test_util/golden_utils.dart';
import '../../test_util/test_utils.dart';

void main() {
  /// This is required to read from the rootBundle (containing policy.md) multiple times
  tearDown(rootBundle.clear);

  group('goldens', () {
    testGoldens('ltc29 Full Text Test light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const PrivacyPolicyScreen(),
        surfaceSize: const Size(1500, 3500),
      );
      await tester.pumpAndSettle();

      await screenMatchesGolden('full.light');
    });

    testGoldens('ltc29 Test light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const PrivacyPolicyScreen(),
      );
      await tester.pumpAndSettle();

      await screenMatchesGolden('default.light');
    });

    testGoldens('ltc29 Test dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const PrivacyPolicyScreen(),
        brightness: Brightness.dark,
      );
      await tester.pumpAndSettle();

      await screenMatchesGolden('default.dark');
    });
  });

  group('widgets', () {
    testWidgets('ltc29 should show that the policy was last updated 04/12/2024', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const PrivacyPolicyScreen(),
      );
      await tester.pumpAndSettle();

      final dateFinder = find.textContaining('4 december 2024');

      expect(dateFinder, findsOneWidget);
    });

    testWidgets('should expose the section titles as headings', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const PrivacyPolicyScreen(),
        surfaceSize: const Size(1500, 3500),
      );
      await tester.pumpAndSettle();

      TestUtils.expectHeading(tester, '1. Wie is verantwoordelijk voor de verwerking van uw persoonsgegevens?');

      expect(tester.getSemantics(find.text('Persoonsgegevens').first), isSemantics(isHeader: true));
    });
  });
}

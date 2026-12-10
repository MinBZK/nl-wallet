import 'dart:ui';

import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/feature/root/root_detected_screen.dart';

import '../../../wallet_app_test_widget.dart';
import '../../test_util/golden_utils.dart';
import '../../test_util/test_utils.dart';

void main() {
  group('goldens', () {
    testGoldens('WalletPersonalizeNoDigidScreen light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RootDetectedScreen(),
      );
      await screenMatchesGolden('default.light');
    });

    testGoldens('WalletPersonalizeNoDigidScreen dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const RootDetectedScreen(),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('default.dark');
    });
  });

  group('widgets', () {
    testWidgets('should show the description in paragraphs', (tester) async {
      await tester.pumpWidgetWithAppWrapper(const RootDetectedScreen());
      final l10n = await TestUtils.englishLocalizations;
      l10n.rootDetectedScreenDescription.split('\n\n').forEach(
        (paragraph) {
          expect(find.text(paragraph), findsOneWidget);
        },
      );
    });
  });
}

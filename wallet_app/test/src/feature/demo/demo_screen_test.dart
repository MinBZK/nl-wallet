import 'dart:ui';

import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/feature/demo/demo_screen.dart';
import 'package:wallet/src/navigation/wallet_routes.dart';

import '../../../wallet_app_test_widget.dart';
import '../../test_util/golden_utils.dart';
import '../../test_util/test_utils.dart';

void main() {
  group('goldens', () {
    testGoldens('ltc12 light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DemoScreen(),
      );

      await screenMatchesGolden('default.light');
    });

    testGoldens('ltc12 2x light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DemoScreen(),
        textScaleSize: 2,
      );

      await screenMatchesGolden('default.light.2x');
    });

    testGoldens('ltc12 dark - landscape', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DemoScreen(),
        brightness: Brightness.dark,
        surfaceSize: iphoneXSizeLandscape,
      );

      await screenMatchesGolden('default.dark.landscape');
    });
  });

  group('widget', () {
    testWidgets('ltc12 should navigate to introduction when continue is pressed', (WidgetTester tester) async {
      await tester.pumpWidgetWithAppWrapper(const DemoScreen());

      final l10n = await TestUtils.englishLocalizations;
      await tester.tap(find.text(l10n.demoScreenContinueCta));
      await tester.pumpAndSettle();

      // Test app should render placeholder with route name after successful navigation
      expect(find.text(WalletRoutes.introductionRoute), findsOneWidget);
    });
  });
}

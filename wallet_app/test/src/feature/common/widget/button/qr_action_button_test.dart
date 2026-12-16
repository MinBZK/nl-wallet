import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/feature/common/widget/button/qr_action_button.dart';

import '../../../../../wallet_app_test_widget.dart';
import '../../../../test_util/golden_utils.dart';
import '../../../../test_util/test_utils.dart';

void main() {
  group('goldens', () {
    testGoldens(
      'QrActionButton light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          QrActionButton(onPressed: () {}),
          surfaceSize: const Size(240, 252),
        );
        await screenMatchesGolden('qr_action_button/default.light');
      },
    );

    testGoldens(
      'focused light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          QrActionButton(onPressed: () {}),
          surfaceSize: const Size(240, 252),
        );
        await tester.sendKeyEvent(LogicalKeyboardKey.tab); // Trigger focused state
        await tester.pumpAndSettle();

        await screenMatchesGolden('qr_action_button/default.light.focused');
      },
    );

    testGoldens(
      'QrActionButton 2x light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          QrActionButton(onPressed: () {}),
          surfaceSize: const Size(240, 400),
          textScaleSize: 2,
        );
        await screenMatchesGolden('qr_action_button/default.light.2x');
      },
    );

    testGoldens(
      'QrActionButton 4x light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          QrActionButton(onPressed: () {}),
          surfaceSize: const Size(240, 872),
          textScaleSize: 4,
        );
        await screenMatchesGolden('qr_action_button/default.light.4x');
      },
    );

    testGoldens(
      'QrActionButton dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          QrActionButton(onPressed: () {}),
          surfaceSize: const Size(240, 252),
          brightness: Brightness.dark,
        );
        await screenMatchesGolden('qr_action_button/default.dark');
      },
    );

    testGoldens(
      'focused dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          QrActionButton(onPressed: () {}),
          surfaceSize: const Size(240, 252),
          brightness: Brightness.dark,
        );
        await tester.sendKeyEvent(LogicalKeyboardKey.tab); // Trigger focused state
        await tester.pumpAndSettle();

        await screenMatchesGolden('qr_action_button/default.dark.focused');
      },
    );
  });

  group('widgets', () {
    testWidgets('should show the widget', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        QrActionButton(onPressed: () {}),
      );

      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.qrActionButtonTitle), findsOneWidget);
      expect(find.text(l10n.qrActionButtonSubtitle), findsOneWidget);
    });

    testWidgets('should trigger the onPressed when tapped', (tester) async {
      bool pressed = false;
      await tester.pumpWidgetWithAppWrapper(
        QrActionButton(onPressed: () => pressed = true),
      );

      final l10n = await TestUtils.englishLocalizations;
      await tester.tap(find.text(l10n.qrActionButtonTitle));

      expect(pressed, isTrue);
    });
  });
}

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/feature/qr/scan/widget/flashlight_button.dart';

import '../../../../../wallet_app_test_widget.dart';
import '../../../../test_util/golden_utils.dart';
import '../../../../test_util/test_utils.dart';

const flashlightButtonSize = Size(250, 48);

void main() {
  group('goldens', () {
    testGoldens(
      'ltc7 ltc16 ltc19 on light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          FlashlightButton(
            onPressed: () {},
            isOn: true,
          ),
          surfaceSize: flashlightButtonSize,
        );
        await screenMatchesGolden('flashlight_button/on.light');
      },
    );

    testGoldens(
      'ltc7 ltc16 ltc19 off light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          FlashlightButton(
            onPressed: () {},
            isOn: false,
          ),
          surfaceSize: flashlightButtonSize,
        );
        await screenMatchesGolden('flashlight_button/off.light');
      },
    );

    testGoldens(
      'ltc7 ltc16 ltc19 focused light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          FlashlightButton(
            onPressed: () {},
            isOn: true,
          ),
          surfaceSize: flashlightButtonSize,
        );
        await tester.sendKeyEvent(LogicalKeyboardKey.tab); // Trigger focused state
        await tester.pumpAndSettle();

        await screenMatchesGolden('flashlight_button/default.light.focused');
      },
    );

    testGoldens(
      'ltc7 ltc16 ltc19 2x light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          FlashlightButton(
            onPressed: () {},
            isOn: true,
          ),
          surfaceSize: const Size(300, 128),
          textScaleSize: 2,
        );
        await screenMatchesGolden('flashlight_button/default.light.2x');
      },
    );

    testGoldens(
      'visible background light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          ColoredBox(
            color: Colors.red,
            child: FlashlightButton(
              onPressed: () {},
              isOn: true,
            ),
          ),
          surfaceSize: flashlightButtonSize,
        );
        await screenMatchesGolden('flashlight_button/visible_bg.light');
      },
    );

    testGoldens(
      'ltc7 ltc16 ltc19 dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          FlashlightButton(
            onPressed: () {},
            isOn: true,
          ),
          brightness: Brightness.dark,
          surfaceSize: flashlightButtonSize,
        );
        await screenMatchesGolden('flashlight_button/default.dark');
      },
    );

    testGoldens(
      'ltc7 ltc16 ltc19 focused dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          FlashlightButton(
            onPressed: () {},
            isOn: true,
          ),
          brightness: Brightness.dark,
          surfaceSize: flashlightButtonSize,
        );
        await tester.sendKeyEvent(LogicalKeyboardKey.tab); // Trigger focused state
        await tester.pumpAndSettle();

        await screenMatchesGolden('flashlight_button/default.dark.focused');
      },
    );
  });

  group('widgets', () {
    testWidgets('ltc7 ltc16 ltc19 should handle the button onPressed', (tester) async {
      bool isPressed = false;
      await tester.pumpWidgetWithAppWrapper(
        FlashlightButton(
          onPressed: () => isPressed = true,
          isOn: true,
        ),
      );
      final l10n = await TestUtils.englishLocalizations;
      final widgetFinder = find.text(l10n.qrScreenDisableTorchCta);

      expect(isPressed, isFalse, reason: 'button callback should not yet be triggered');
      // Tap the button
      await tester.tap(widgetFinder);
      expect(isPressed, isTrue, reason: 'button callback should be triggered');
    });
  });
}

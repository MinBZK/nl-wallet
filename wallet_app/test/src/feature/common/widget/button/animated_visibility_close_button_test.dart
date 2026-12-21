import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/feature/common/widget/button/animated_visibility_close_button.dart';
import 'package:wallet/src/feature/common/widget/button/icon/close_icon_button.dart';

import '../../../../../wallet_app_test_widget.dart';

void main() {
  testWidgets('should be pressable when visible', (tester) async {
    var pressed = false;
    await tester.pumpWidgetWithAppWrapper(
      AnimatedVisibilityCloseButton(visible: true, onPressed: () => pressed = true),
    );

    await tester.tap(find.byType(CloseIconButton));

    expect(pressed, isTrue);
  });

  testWidgets('should not be pressable when invisible', (tester) async {
    var pressed = false;
    await tester.pumpWidgetWithAppWrapper(
      AnimatedVisibilityCloseButton(visible: false, onPressed: () => pressed = true),
    );

    await tester.tap(find.byType(CloseIconButton), warnIfMissed: false);

    expect(pressed, isFalse);
  });
}

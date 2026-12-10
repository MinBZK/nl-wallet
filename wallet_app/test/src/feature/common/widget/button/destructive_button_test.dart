import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/feature/common/widget/button/destructive_button.dart';

import '../../../../../wallet_app_test_widget.dart';

void main() {
  group('widgets', () {
    testWidgets('should show the button text', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DestructiveButton(
          text: Text('Button'),
        ),
      );

      final textFinder = find.text('Button');

      expect(textFinder, findsOneWidget);
    });

    testWidgets('should show the default icon', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DestructiveButton(
          text: Text('Button'),
        ),
      );

      final iconFinder = find.byIcon(Icons.arrow_forward_outlined);

      expect(iconFinder, findsOneWidget);
    });

    testWidgets('should hide the default icon when icon is set to null', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DestructiveButton(
          text: Text('Button'),
          icon: null,
        ),
      );

      final iconFinder = find.byIcon(Icons.arrow_forward_outlined);

      expect(iconFinder, findsNothing);
    });

    testWidgets('should show the custom icon', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const DestructiveButton(
          text: Text('Button'),
          icon: FlutterLogo(),
        ),
      );

      final iconFinder = find.byType(FlutterLogo);

      expect(iconFinder, findsOneWidget);
    });

    testWidgets('should trigger the onPressed callback when clicked', (tester) async {
      bool isPressed = false;
      await tester.pumpWidgetWithAppWrapper(
        DestructiveButton(
          text: const Text('Button'),
          onPressed: () => isPressed = true,
        ),
      );

      final textFinder = find.text('Button');
      await tester.tap(textFinder);

      expect(isPressed, isTrue, reason: 'button callback not triggered');
    });
  });
}

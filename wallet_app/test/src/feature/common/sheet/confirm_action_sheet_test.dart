import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/feature/common/sheet/confirm_action_sheet.dart';
import 'package:wallet/src/feature/common/widget/text/body_text.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../test_util/golden_utils.dart';

void main() {
  const kGoldenSize = Size(350, 221);

  group('goldens', () {
    testGoldens(
      'confirm action sheet light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const ConfirmActionSheet(
            title: 'Title',
            description: 'Description',
            confirmButton: ConfirmSheetButtonStyle(cta: 'Confirm CTA'),
            cancelButton: ConfirmSheetButtonStyle(cta: 'Cancel CTA'),
          ),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('confirm_action_sheet/default.light');
      },
    );
    testGoldens(
      'confirm action sheet dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const ConfirmActionSheet(
            title: 'Title',
            description: 'Description',
            confirmButton: ConfirmSheetButtonStyle(cta: 'Confirm CTA'),
            cancelButton: ConfirmSheetButtonStyle(cta: 'Cancel CTA'),
          ),
          surfaceSize: kGoldenSize,
          brightness: Brightness.dark,
        );
        await screenMatchesGolden('confirm_action_sheet/default.dark');
      },
    );

    testGoldens(
      'confirm action sheet with extra content and icons and custom color light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          ConfirmActionSheet(
            title: 'Title',
            description: 'Description',
            confirmButton: const ConfirmSheetButtonStyle(cta: 'Yes', icon: Icons.check, color: Colors.green),
            cancelButton: const ConfirmSheetButtonStyle(cta: 'No', icon: Icons.close),
            extraContent: Container(
              color: Colors.black12,
              padding: const EdgeInsets.all(16),
              child: const BodyText(
                'All content within this gray box is extra content. The `extraContent` widget is responsible for its own margins.',
              ),
            ),
          ),
          surfaceSize: const Size(350, 342),
        );
        await screenMatchesGolden('confirm_action_sheet/custom.light');
      },
    );

    testGoldens(
      'confirm action sheet with custom cancel color dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const ConfirmActionSheet(
            title: 'Title',
            description: 'Description',
            confirmButton: ConfirmSheetButtonStyle(cta: 'Yes'),
            cancelButton: ConfirmSheetButtonStyle(cta: 'No', color: Colors.white),
          ),
          brightness: Brightness.dark,
          surfaceSize: const Size(350, 217),
        );
        await screenMatchesGolden('confirm_action_sheet/custom.dark');
      },
    );
  });

  group('widgets', () {
    testWidgets('should show the widgets', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const ConfirmActionSheet(
          title: 'T',
          description: 'D',
          confirmButton: ConfirmSheetButtonStyle(cta: 'ConfirmCTA'),
          cancelButton: ConfirmSheetButtonStyle(cta: 'CancelCTA'),
          extraContent: Text('EC'),
        ),
      );

      // Validate that the widget exists
      final titleFinder = find.text('T');
      final descriptionFinder = find.text('D');
      final cancelCtaFinder = find.text('CancelCTA');
      final confirmCtaFinder = find.text('ConfirmCTA');
      final extraContentFinder = find.text('EC');

      expect(titleFinder, findsOneWidget);
      expect(descriptionFinder, findsOneWidget);
      expect(cancelCtaFinder, findsOneWidget);
      expect(confirmCtaFinder, findsOneWidget);
      expect(extraContentFinder, findsOneWidget);
    });

    testWidgets('should trigger the onPressed callbacks', (tester) async {
      bool confirmPressed = false;
      bool cancelPressed = false;
      await tester.pumpWidgetWithAppWrapper(
        ConfirmActionSheet(
          title: 'T',
          description: 'D',
          confirmButton: const ConfirmSheetButtonStyle(cta: 'ConfirmCTA'),
          cancelButton: const ConfirmSheetButtonStyle(cta: 'CancelCTA'),
          onConfirmPressed: () => confirmPressed = true,
          onCancelPressed: () => cancelPressed = true,
        ),
      );

      // Validate that the widget exists
      final cancelCtaFinder = find.text('CancelCTA');
      final confirmCtaFinder = find.text('ConfirmCTA');
      await tester.tap(cancelCtaFinder);
      await tester.tap(confirmCtaFinder);

      expect(cancelPressed, isTrue);
      expect(confirmPressed, isTrue);
    });

    testWidgets('should show resolves to true when confirm is pressed', (tester) async {
      bool? confirmed;
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) => Scaffold(
            body: ElevatedButton(
              onPressed: () async {
                confirmed = await ConfirmActionSheet.show(
                  context,
                  title: 'T',
                  description: 'D',
                  confirmButton: const ConfirmSheetButtonStyle(cta: 'ConfirmCTA'),
                  cancelButton: const ConfirmSheetButtonStyle(cta: 'CancelCTA'),
                );
              },
              child: const Text('Show Sheet'),
            ),
          ),
        ),
      );

      await tester.tap(find.text('Show Sheet'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('ConfirmCTA'));
      await tester.pumpAndSettle();

      expect(confirmed, isTrue);
      expect(find.text('T'), findsNothing);
    });

    testWidgets('should show resolves to false when cancel is pressed', (tester) async {
      bool? confirmed;
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) => Scaffold(
            body: ElevatedButton(
              onPressed: () async {
                confirmed = await ConfirmActionSheet.show(
                  context,
                  title: 'T',
                  description: 'D',
                  confirmButton: const ConfirmSheetButtonStyle(cta: 'ConfirmCTA'),
                  cancelButton: const ConfirmSheetButtonStyle(cta: 'CancelCTA'),
                );
              },
              child: const Text('Show Sheet'),
            ),
          ),
        ),
      );

      await tester.tap(find.text('Show Sheet'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('CancelCTA'));
      await tester.pumpAndSettle();

      expect(confirmed, isFalse);
      expect(find.text('T'), findsNothing);
    });
  });
}

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/feature/common/sheet/qr_action_sheet.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../test_util/golden_utils.dart';
import '../../../test_util/test_utils.dart';

const kGoldenSize = Size(390, 341);

void main() {
  group('goldens', () {
    testGoldens(
      'QrActionSheet light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const QrActionSheet(),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('qr_action_sheet/default.light');
      },
    );

    testGoldens(
      'QrActionSheet dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const QrActionSheet(),
          surfaceSize: kGoldenSize,
          brightness: Brightness.dark,
        );
        await screenMatchesGolden('qr_action_sheet/default.dark');
      },
    );

    testGoldens(
      'QrActionSheet 2x light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const QrActionSheet(),
          surfaceSize: const Size(390, 695),
          textScaleSize: 2,
        );
        await screenMatchesGolden('qr_action_sheet/default.light.2x');
      },
    );
  });

  group('widgets', () {
    testWidgets('should show the title and description', (tester) async {
      await tester.pumpWidgetWithAppWrapper(const QrActionSheet());

      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.qrActionSheetTitle), findsOneWidget);
      expect(find.text(l10n.qrActionSheetDescription), findsOneWidget);
    });

    testWidgets('should show the scan option label and description', (tester) async {
      await tester.pumpWidgetWithAppWrapper(const QrActionSheet());

      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.qrActionSheetScanQrTitle), findsOneWidget);
      expect(find.text(l10n.qrActionSheetScanQrDescription), findsOneWidget);
    });

    testWidgets('should show the show QR option label and description', (tester) async {
      await tester.pumpWidgetWithAppWrapper(const QrActionSheet());

      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.qrActionSheetShowQrTitle), findsOneWidget);
      expect(find.text(l10n.qrActionSheetShowQrDescription), findsOneWidget);
    });

    testWidgets('should show the close button', (tester) async {
      await tester.pumpWidgetWithAppWrapper(const QrActionSheet());

      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.generalSheetCloseCta), findsOneWidget);
    });
  });
}

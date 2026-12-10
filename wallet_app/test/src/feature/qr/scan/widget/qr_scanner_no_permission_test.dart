import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/feature/qr/scan/widget/qr_scanner_no_permission.dart';

import '../../../../../wallet_app_test_widget.dart';
import '../../../../test_util/test_utils.dart';

void main() {
  testWidgets('ltc7 ltc16 ltc19 should show a button to retry getting the required permission', (
    WidgetTester tester,
  ) async {
    await tester.pumpWidgetWithAppWrapper(const QrScannerNoPermission(isPermanentlyDenied: false));

    final l10n = await TestUtils.englishLocalizations;

    expect(find.text(l10n.qrScanTabGrantPermissionCta), findsOneWidget);
  });

  testWidgets('ltc7 ltc16 ltc19 should show the page heading', (WidgetTester tester) async {
    await tester.pumpWidgetWithAppWrapper(const QrScannerNoPermission(isPermanentlyDenied: false));

    final l10n = await TestUtils.englishLocalizations;

    expect(find.text(l10n.qrScreenPermissionTitle), findsOneWidget);
    TestUtils.expectHeading(tester, l10n.qrScreenPermissionTitle);
  });

  testWidgets('ltc7 ltc16 ltc19 should close the page with the back button', (WidgetTester tester) async {
    final navigatorKey = GlobalKey<NavigatorState>();
    await tester.pumpWidgetWithAppWrapper(const SizedBox.shrink(), navigatorKey: navigatorKey);
    navigatorKey.currentState!.push(
      MaterialPageRoute<void>(
        builder: (_) => const Scaffold(body: QrScannerNoPermission(isPermanentlyDenied: false)),
      ),
    );
    await tester.pumpAndSettle();

    expect(find.byType(QrScannerNoPermission), findsOneWidget);

    final l10n = await TestUtils.englishLocalizations;
    await tester.tap(find.text(l10n.generalBottomBackCta));
    await tester.pumpAndSettle();

    expect(find.byType(QrScannerNoPermission), findsNothing);
  });
}

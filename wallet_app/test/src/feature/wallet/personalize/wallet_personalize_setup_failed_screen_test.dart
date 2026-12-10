import 'dart:ui';

import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/feature/wallet/personalize/wallet_personalize_setup_failed_screen.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../test_util/golden_utils.dart';
import '../../../test_util/test_utils.dart';

void main() {
  group('goldens', () {
    testGoldens('ltc1 WalletPersonalizeSetupFailedScreen light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeSetupFailedScreen(),
      );
      await screenMatchesGolden('wallet_personalize_setup_failed/default.light');
    });

    testGoldens('ltc1 WalletPersonalizeSetupFailedScreen dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const WalletPersonalizeSetupFailedScreen(),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('wallet_personalize_setup_failed/default.dark');
    });
  });

  group('widgets', () {
    testWidgets('ltc1 should show the description', (tester) async {
      await tester.pumpWidgetWithAppWrapper(const WalletPersonalizeSetupFailedScreen());
      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.walletPersonalizeSetupFailedScreenDescription), findsOneWidget);
    });

    testWidgets('ltc1 should show the cta', (tester) async {
      await tester.pumpWidgetWithAppWrapper(const WalletPersonalizeSetupFailedScreen());
      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.walletPersonalizeSetupFailedScreenCta), findsOneWidget);
    });
  });
}

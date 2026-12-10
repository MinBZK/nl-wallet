import 'dart:ui';

import 'package:fimber/fimber.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/feature/wallet/personalize/wallet_personalize_data_incorrect_screen.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../test_util/golden_utils.dart';
import '../../../test_util/test_utils.dart';

void main() {
  group('goldens', () {
    testGoldens('ltc1 WalletPersonalizeDataIncorrectScreen light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        WalletPersonalizeDataIncorrectScreen(onDataRejected: () => Fimber.d('Data rejected')),
      );
      await screenMatchesGolden('wallet_personalize_data_incorrect/default.light');
    });

    testGoldens('ltc1 WalletPersonalizeDataIncorrectScreen dark', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        WalletPersonalizeDataIncorrectScreen(onDataRejected: () => Fimber.d('Data rejected')),
        brightness: Brightness.dark,
      );
      await screenMatchesGolden('wallet_personalize_data_incorrect/default.dark');
    });
  });

  group('widgets', () {
    testWidgets('ltc1 should show the description', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        WalletPersonalizeDataIncorrectScreen(onDataRejected: () => Fimber.d('Data rejected')),
      );
      final l10n = await TestUtils.englishLocalizations;

      expect(find.text(l10n.walletPersonalizeDataIncorrectScreenDescription), findsOneWidget);
    });
  });
}

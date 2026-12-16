import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/feature/common/dialog/idle_warning_dialog.dart';

import '../../../test_util/dialog_utils.dart';
import '../../../test_util/golden_utils.dart';
import '../../../test_util/test_utils.dart';

void main() {
  testWidgets('should expose the title of IdleWarningDialog as heading', (tester) async {
    await DialogUtils.pumpDialog(tester, IdleWarningDialog.show);

    final l10n = await TestUtils.englishLocalizations;
    TestUtils.expectHeading(tester, l10n.idleWarningDialogTitle);
  });

  group('goldens', () {
    testGoldens(
      'Timeout Dialog light',
      (tester) async {
        await DialogUtils.pumpDialog(tester, IdleWarningDialog.show);
        await screenMatchesGolden('idle_warning_dialog.light');
      },
    );
  });
}

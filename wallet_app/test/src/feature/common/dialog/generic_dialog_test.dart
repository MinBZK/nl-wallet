import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/feature/common/dialog/generic_dialog.dart';

import '../../../test_util/dialog_utils.dart';
import '../../../test_util/golden_utils.dart';
import '../../../test_util/test_utils.dart';

void main() {
  testWidgets('should expose the title of GenericDialog as heading', (tester) async {
    await DialogUtils.pumpDialog(tester, GenericDialog.showFinishSetup);

    final l10n = await TestUtils.englishLocalizations;
    TestUtils.expectHeading(tester, l10n.finishSetupDialogTitle);
  });

  group('GenericDialog Goldens', () {
    testGoldens('Active Disclosure Session Dialog light', (tester) async {
      await DialogUtils.pumpDialog(tester, GenericDialog.showActiveDisclosureSession);
      await screenMatchesGolden('generic/dialog_active_disclosure_session.light');
    });

    testGoldens('Active Issuance Session Dialog light', (tester) async {
      await DialogUtils.pumpDialog(tester, GenericDialog.showActiveIssuanceSession);
      await screenMatchesGolden('generic/dialog_active_issuance_session.light');
    });

    testGoldens('Finish Setup Dialog light', (tester) async {
      await DialogUtils.pumpDialog(tester, GenericDialog.showFinishSetup);
      await screenMatchesGolden('generic/dialog_finish_setup.light');
    });

    testGoldens('Finish Transfer Dialog (source) light', (tester) async {
      await DialogUtils.pumpDialog(tester, GenericDialog.showFinishTransferSource);
      await screenMatchesGolden('generic/dialog_finish_transfer_source.light');
    });

    testGoldens('Finish Transfer Dialog (destination light', (tester) async {
      await DialogUtils.pumpDialog(tester, GenericDialog.showFinishTransferDestination);
      await screenMatchesGolden('generic/dialog_finish_transfer_destination.light');
    });

    testGoldens('Finish Pin Dialog light', (tester) async {
      await DialogUtils.pumpDialog(tester, GenericDialog.showFinishPin);
      await screenMatchesGolden('generic/dialog_finish_pin.light');
    });

    testGoldens('Generic Show Dialog light', (tester) async {
      await DialogUtils.pumpDialog(
        tester,
        (context) => GenericDialog.show(
          context,
          title: 'Custom Title',
          description: 'Custom Description',
        ),
      );
      await screenMatchesGolden('generic/dialog_custom.light');
    });
  });
}

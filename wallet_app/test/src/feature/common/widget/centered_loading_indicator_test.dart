import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/feature/common/widget/centered_loading_indicator.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../test_util/golden_utils.dart';

void main() {
  const kGoldenSize = Size(200, 200);

  group('goldens', () {
    testGoldens(
      'centered loading indicator light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const CenteredLoadingIndicator(),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('centered_loading_indicator/default.light');
      },
    );
    testGoldens(
      'centered loading indicator dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const CenteredLoadingIndicator(),
          brightness: Brightness.dark,
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('centered_loading_indicator/default.dark');
      },
    );
  });
}

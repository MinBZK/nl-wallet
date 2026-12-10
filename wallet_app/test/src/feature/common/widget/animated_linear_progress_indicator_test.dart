import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/feature/common/widget/animated_linear_progress_indicator.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../test_util/golden_utils.dart';

void main() {
  const kGoldenSize = Size(200, 4);

  group('goldens', () {
    testGoldens(
      'animated linear progress @ 0.25 light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const AnimatedLinearProgressIndicator(progress: 0.25),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('animated_linear_progress_indicator/default.light');
      },
    );
    testGoldens(
      'animated linear progress @ 0.75 dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const AnimatedLinearProgressIndicator(progress: 0.75),
          brightness: Brightness.dark,
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('animated_linear_progress_indicator/default.dark');
      },
    );
  });
}

import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/feature/common/widget/spacer/sliver_divider.dart';

import '../../../../wallet_app_test_widget.dart';
import '../../../test_util/golden_utils.dart';

void main() {
  const kGoldenSize = Size(350, 10);

  group('goldens', () {
    testGoldens(
      'sliver divider light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const CustomScrollView(
            slivers: [SliverDivider(height: 10)],
          ),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('sliver_divider/default.light');
      },
    );
    testGoldens(
      'sliver divider dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const CustomScrollView(
            slivers: [SliverDivider(height: 10)],
          ),
          surfaceSize: kGoldenSize,
          brightness: Brightness.dark,
        );
        await screenMatchesGolden('sliver_divider/default.dark');
      },
    );
    testGoldens(
      'sliver divider indented light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const CustomScrollView(
            slivers: [
              SliverDivider(
                height: 10,
                indent: 24,
                endIndent: 24,
              ),
            ],
          ),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('sliver_divider/indented.light');
      },
    );
  });
}

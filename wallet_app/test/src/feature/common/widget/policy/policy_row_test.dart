import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/feature/common/widget/policy/policy_row.dart';

import '../../../../../wallet_app_test_widget.dart';
import '../../../../test_util/golden_utils.dart';

void main() {
  const kGoldenSize = Size(150, 38);

  group('goldens', () {
    testGoldens(
      'policy row light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const PolicyRow(title: 'Title', icon: Icons.security_outlined),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('policy_row/default.light');
      },
    );
    testGoldens(
      'policy row dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          const PolicyRow(title: 'Title', icon: Icons.security_outlined),
          brightness: Brightness.dark,
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('policy_row/default.dark');
      },
    );
  });

  group('widgets', () {
    testWidgets('should show the widget', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        const PolicyRow(title: 'Title', icon: Icons.security_outlined),
      );

      // Validate that the widget exists
      final widgetFinder = find.text('Title');

      expect(widgetFinder, findsOneWidget);
    });
  });
}

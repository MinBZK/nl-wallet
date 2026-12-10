import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/feature/common/widget/history/history_section_header.dart';

import '../../../../../wallet_app_test_widget.dart';
import '../../../../test_util/golden_utils.dart';

void main() {
  const kGoldenSize = Size(150, 38);

  group('goldens', () {
    testGoldens(
      'header light',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          Builder(
            builder: (context) {
              return HistorySectionHeader(dateTime: DateTime(2023, 1, 1));
            },
          ),
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('history_section_header/default.light');
      },
    );
    testGoldens(
      'header dark',
      (tester) async {
        await tester.pumpWidgetWithAppWrapper(
          Builder(
            builder: (context) {
              return HistorySectionHeader(dateTime: DateTime(2023, 5, 9));
            },
          ),
          brightness: Brightness.dark,
          surfaceSize: kGoldenSize,
        );
        await screenMatchesGolden('history_section_header/default.dark');
      },
    );
  });

  group('widgets', () {
    testWidgets('should render the date as "January 2023"', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        Builder(
          builder: (context) {
            return HistorySectionHeader(dateTime: DateTime(2023, 1, 1));
          },
        ),
      );

      // Validate that the widget exists
      final widgetFinder = find.text('January 2023');

      expect(widgetFinder, findsOneWidget);
    });
  });
}

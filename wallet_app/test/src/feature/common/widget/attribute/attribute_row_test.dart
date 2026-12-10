import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';
import 'package:wallet/src/feature/common/widget/attribute/attribute_row.dart';

import '../../../../../wallet_app_test_widget.dart';
import '../../../../test_util/golden_utils.dart';
import '../../../../test_util/test_utils.dart';

/// Note that this test indirectly also verifies:
/// [DataAttributeRow], [RequestedAttributeRow] and [UiAttributeRow]
void main() {
  const kGoldenSize = Size(160, 42);

  group(
    'goldens',
    () {
      testGoldens(
        'missing text attribute light',
        (tester) async {
          await tester.pumpWidgetWithAppWrapper(
            AttributeRow(
              attribute: MissingAttribute.untranslated(
                label: 'Text',
                key: 'mock_other',
              ),
            ),
            surfaceSize: kGoldenSize,
          );
          await screenMatchesGolden('attribute_row/requested.text.light');
        },
      );

      testGoldens(
        'data text attribute light',
        (tester) async {
          await tester.pumpWidgetWithAppWrapper(
            AttributeRow(
              attribute: DataAttribute.untranslated(
                label: 'Label',
                value: const StringValue('Value'),
                key: 'mock_other',
              ),
            ),
            surfaceSize: kGoldenSize,
          );
          await screenMatchesGolden('attribute_row/data.text.light');
        },
      );

      testGoldens(
        'null data text attribute dark',
        (tester) async {
          await tester.pumpWidgetWithAppWrapper(
            AttributeRow(
              attribute: DataAttribute.untranslated(
                label: 'Label',
                value: NullValue(),
                key: 'mock_other',
              ),
            ),
            surfaceSize: kGoldenSize,
            brightness: Brightness.dark,
          );
          await screenMatchesGolden('attribute_row/data.null_value.dark');
        },
      );
    },
  );

  group('widgets', () {
    testWidgets('should show Label and value', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        AttributeRow(
          attribute: DataAttribute.untranslated(
            key: 'K',
            label: 'L',
            value: const StringValue('V'),
          ),
        ),
      );

      // Validate that the button exists
      final labelFinder = find.text('L');
      final valueFinder = find.text('V');

      expect(labelFinder, findsOneWidget);
      expect(valueFinder, findsOneWidget);
    });

    testWidgets('should render null values with the cardValueNull translation', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        AttributeRow(
          attribute: DataAttribute.untranslated(
            key: 'K',
            label: 'Null',
            value: NullValue(),
          ),
        ),
      );

      final l10n = await TestUtils.englishLocalizations;

      // Validate that the widgets exist
      final labelFinder = find.text('Null');
      final valueFinder = find.text(l10n.cardValueNull);

      expect(labelFinder, findsOneWidget);
      expect(valueFinder, findsOneWidget);
    });
  });
}

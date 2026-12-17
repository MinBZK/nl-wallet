import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:wallet/src/domain/model/app_image_data.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';
import 'package:wallet/src/feature/common/widget/attribute/data_attribute_row.dart';

import '../../../../../wallet_app_test_widget.dart';
import '../../../../test_util/golden_utils.dart';
import '../../../../test_util/test_utils.dart';

void main() {
  group('goldens', () {
    const kGoldenSize = Size(220, 42);

    testGoldens('String light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        DataAttributeRow(
          attribute: DataAttribute.untranslated(
            label: 'StringLabel',
            value: const StringValue('TestString'),
            key: 'mock_string',
          ),
        ),
        surfaceSize: kGoldenSize,
      );
      await screenMatchesGolden('data_attribute_row/string_value.light');
    });

    testGoldens('String (empty) light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        DataAttributeRow(
          attribute: DataAttribute.untranslated(
            label: 'Empty String',
            value: const StringValue(''),
            key: 'mock_string',
          ),
        ),
        surfaceSize: kGoldenSize,
      );
      await screenMatchesGolden('data_attribute_row/string_empty_value.light');
    });

    testGoldens('Boolean true light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        DataAttributeRow(
          attribute: DataAttribute.untranslated(
            label: 'BoolTrue',
            value: const BooleanValue(true),
            key: 'mock_bool_true',
          ),
        ),
        surfaceSize: kGoldenSize,
      );
      await screenMatchesGolden('data_attribute_row/boolean_value_true.light');
    });

    testGoldens('Boolean false light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        DataAttributeRow(
          attribute: DataAttribute.untranslated(
            label: 'BoolFalse',
            value: const BooleanValue(false),
            key: 'mock_bool_false',
          ),
        ),
        surfaceSize: kGoldenSize,
      );
      await screenMatchesGolden('data_attribute_row/boolean_value_false.light');
    });

    testGoldens('Number light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        DataAttributeRow(
          attribute: DataAttribute.untranslated(
            label: 'Number',
            value: const NumberValue(123),
            key: 'mock_number',
          ),
        ),
        surfaceSize: kGoldenSize,
      );
      await screenMatchesGolden('data_attribute_row/number_value.light');
    });

    testGoldens('Date light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        DataAttributeRow(
          attribute: DataAttribute.untranslated(
            label: 'Date',
            value: DateValue(DateTime(2023, 5, 7)),
            key: 'mock_date',
          ),
        ),
        surfaceSize: kGoldenSize,
      );
      await screenMatchesGolden('data_attribute_row/date_value.light');
    });

    testGoldens('Image light', (tester) async {
      // Portrait aspect ratio, so that the width derived from the bounded height is visible.
      const portraitSvg = '''
        <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 300 400" width="300" height="400">
          <rect width="300" height="400" fill="#E4EBFB"/>
          <circle cx="150" cy="150" r="70" fill="#0E47CB"/>
          <path d="M30 400c0-70 54-120 120-120s120 50 120 120z" fill="#0E47CB"/>
        </svg>
      ''';
      await tester.pumpWidgetWithAppWrapper(
        DataAttributeRow(
          attribute: DataAttribute.untranslated(
            label: 'Portrait',
            value: const ImageValue(SvgImage(portraitSvg)),
            key: 'mock_image',
          ),
        ),
        surfaceSize: const Size(220, 212),
      );

      await screenMatchesGolden('data_attribute_row/image_value.light');
    });

    testGoldens('Image (ultra wide) light', (tester) async {
      const ultraWideSvg = '''
        <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 100" width="1200" height="100">
          <rect width="1200" height="100" fill="#E4EBFB"/>
          <circle cx="600" cy="50" r="40" fill="#0E47CB"/>
        </svg>
      ''';
      await tester.pumpWidgetWithAppWrapper(
        DataAttributeRow(
          attribute: DataAttribute.untranslated(
            label: 'Ultra wide',
            value: const ImageValue(SvgImage(ultraWideSvg)),
            key: 'mock_image',
          ),
        ),
        surfaceSize: const Size(220, 60),
      );

      await screenMatchesGolden('data_attribute_row/image_value_ultra_wide.light');
    });

    testGoldens('Map light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        DataAttributeRow(
          attribute: DataAttribute.untranslated(
            label: 'Driving privilege',
            value: MapValue({
              'vehicle_category_code': const StringValue('B'),
              'issue_date': DateValue(DateTime(2017, 2, 23)),
            }),
            key: 'mock_map',
          ),
        ),
        surfaceSize: const Size(220, 72),
      );
      await screenMatchesGolden('data_attribute_row/map_value.light');
    });

    testGoldens('Map (200% text) light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        DataAttributeRow(
          attribute: DataAttribute.untranslated(
            label: 'Driving privilege',
            value: MapValue({
              'vehicle_category_code': const StringValue('B'),
              'issue_date': DateValue(DateTime(2017, 2, 23)),
            }),
            key: 'mock_map',
          ),
        ),
        surfaceSize: const Size(220, 260),
        textScaleSize: 2,
      );
      await screenMatchesGolden('data_attribute_row/map_value.light.2x');
    });

    testGoldens('Array of maps with a grouping key (mVRC owners) light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        DataAttributeRow(
          attribute: DataAttribute.untranslated(
            label: 'Owners',
            value: const ArrayValue([
              MapValue({
                'family_name': StringValue('Jansen'),
                'given_name': StringValue('Frouke'),
                'full_address': MapValue({
                  'address': StringValue('Hoofdstraat 12'),
                  'city': StringValue('Zoetermeer'),
                  'postal_code': StringValue('2711 AB'),
                  'country': StringValue('NL'),
                }),
              }),
            ]),
            key: 'mock_owners',
          ),
        ),
        surfaceSize: const Size(260, 160),
      );
      await screenMatchesGolden('data_attribute_row/array_of_maps_with_grouping_key.light');
    });

    testGoldens('Array of maps (driving_privileges) light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        DataAttributeRow(
          attribute: DataAttribute.untranslated(
            label: 'Driving privileges',
            value: ArrayValue([
              MapValue({
                'vehicle_category_code': const StringValue('AM'),
                'issue_date': DateValue(DateTime(2018, 8, 9)),
                'expiry_date': DateValue(DateTime(2024, 10, 20)),
              }),
              MapValue({
                'vehicle_category_code': const StringValue('B'),
                'issue_date': DateValue(DateTime(2017, 2, 23)),
                'expiry_date': DateValue(DateTime(2024, 10, 20)),
              }),
            ]),
            key: 'mock_driving_privileges',
          ),
        ),
        surfaceSize: const Size(260, 180),
      );
      await screenMatchesGolden('data_attribute_row/array_of_maps.light');
    });

    testGoldens('Null light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        DataAttributeRow(
          attribute: DataAttribute.untranslated(
            label: 'Null',
            value: NullValue(),
            key: 'mock_null',
          ),
        ),
        surfaceSize: kGoldenSize,
      );
      await screenMatchesGolden('data_attribute_row/null_value.light');
    });

    testGoldens('Empty Array light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        DataAttributeRow(
          attribute: DataAttribute.untranslated(
            label: 'Empty Array',
            value: const ArrayValue([]),
            key: 'mock_array_empty',
          ),
        ),
        surfaceSize: kGoldenSize,
      );
      await screenMatchesGolden('data_attribute_row/array_empty.light');
    });

    testGoldens('Array (multi value) light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        DataAttributeRow(
          attribute: DataAttribute.untranslated(
            label: 'Array',
            value: ArrayValue([
              const StringValue('A'),
              const StringValue('B'),
              const NumberValue(123),
              const BooleanValue(true),
              DateValue(DateTime(2025, 4, 7)),
            ]),
            key: 'array_multi_value',
          ),
        ),
        surfaceSize: const Size(220, 140),
      );
      await screenMatchesGolden('data_attribute_row/array_multi_value.light');
    });

    testGoldens('Array (single value) light', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        DataAttributeRow(
          attribute: DataAttribute.untranslated(
            label: 'Array',
            value: const ArrayValue([StringValue('Single')]),
            key: 'mock_array',
          ),
        ),
        surfaceSize: const Size(220, 44),
      );
      await screenMatchesGolden('data_attribute_row/array_single_value.light');
    });
  });

  group('widgets', () {
    testWidgets('should show the sex as text when the claim holds an ISO/IEC 5218 code', (tester) async {
      final l10n = await TestUtils.englishLocalizations;
      await tester.pumpWidgetWithAppWrapper(
        DataAttributeRow(
          attribute: DataAttribute.untranslated(label: 'Sex', value: const NumberValue(2), key: 'sex'),
        ),
      );

      expect(find.text(l10n.cardValueSexFemale), findsOneWidget);
      expect(find.text('2'), findsNothing);
    });

    testWidgets('should show the number as is when the claim is not a sex claim', (tester) async {
      await tester.pumpWidgetWithAppWrapper(
        DataAttributeRow(
          attribute: DataAttribute.untranslated(label: 'Grade', value: const NumberValue(2), key: 'grade'),
        ),
      );

      expect(find.text('2'), findsOneWidget);
    });
  });
}

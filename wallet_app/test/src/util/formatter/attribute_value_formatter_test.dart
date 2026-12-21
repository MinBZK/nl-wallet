import 'package:flutter_test/flutter_test.dart';
import 'package:intl/date_symbol_data_local.dart';
import 'package:wallet/l10n/generated/app_localizations.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';
import 'package:wallet/src/util/formatter/attribute_value_formatter.dart';

import '../../test_util/test_utils.dart';

const _kLocale = Locale('nl');

/// The owner of the mVRC issued by the demo issuer.
const _kVehicleOwner = MapValue({
  'family_name': StringValue('Jansen'),
  'given_name': StringValue('Frouke'),
  'full_address': MapValue({
    'address': StringValue('Hoofdstraat 12'),
    'city': StringValue('Zoetermeer'),
    'postal_code': StringValue('2711 AB'),
    'country': StringValue('NL'),
  }),
});

void main() {
  setUp(() async {
    /// Needed for [DateFormat] to work
    await initializeDateFormatting();
  });

  group('array', () {
    final array = ArrayValue([const StringValue('A'), DateValue(DateTime(2024, 10, 5))]);

    test('should be spread over bulleted lines by default', () {
      expect(AttributeValueFormatter.formatWithLocale(_kLocale, array), '  • A\n  • 5-10-2024');
    });

    test('should be joined with a comma when inline', () {
      expect(AttributeValueFormatter.formatWithLocale(_kLocale, array, inline: true), 'A, 5-10-2024');
    });
  });

  group('map', () {
    final map = MapValue({
      'vehicle_category_code': const StringValue('B'),
      'issue_date': DateValue(DateTime(2017, 2, 23)),
    });

    test('should put every entry on its own line by default', () {
      expect(
        AttributeValueFormatter.formatWithLocale(_kLocale, map),
        'Voertuigcategorie: B\nAfgiftedatum: 23-2-2017',
      );
    });

    test('should be joined with a comma when inline', () {
      expect(
        AttributeValueFormatter.formatWithLocale(_kLocale, map, inline: true),
        'Voertuigcategorie: B, Afgiftedatum: 23-2-2017',
      );
    });

    test('should render an unknown key as provided by the core', () {
      const unknown = MapValue({'some_unmapped_key': StringValue('B')});
      expect(AttributeValueFormatter.formatWithLocale(_kLocale, unknown), 'some_unmapped_key: B');
    });

    test('should translate the keys of an mVRC vehicle owner, nested address included', () {
      expect(
        AttributeValueFormatter.formatWithLocale(_kLocale, _kVehicleOwner, inline: true),
        'Achternaam: Jansen, '
        'Voornaam: Frouke, '
        'Adres: Hoofdstraat 12, '
        'Plaats: Zoetermeer, '
        'Postcode: 2711 AB, '
        'Land: NL',
      );
    });

    test('should render a key that only groups its entries without a label', () {
      expect(AttributeValueFormatter.formatMapKey(_kLocale, 'full_address'), isNull);
      expect(
        AttributeValueFormatter.formatWithLocale(_kLocale, _kVehicleOwner),
        'Achternaam: Jansen\n'
        'Voornaam: Frouke\n'
        'Adres: Hoofdstraat 12\n'
        'Plaats: Zoetermeer\n'
        'Postcode: 2711 AB\n'
        'Land: NL',
      );
    });
  });

  group('nesting', () {
    test('should propagate inline into nested values', () {
      const nested = ArrayValue([
        MapValue({'code': StringValue('AM')}),
        MapValue({'code': StringValue('B')}),
      ]);
      expect(AttributeValueFormatter.formatWithLocale(_kLocale, nested, inline: true), 'code: AM, code: B');
    });

    test('should format an empty nested collection rather than skip it', () {
      const nested = ArrayValue([ArrayValue([])]);
      final l10n = AttributeValueFormatter.formatWithLocale(_kLocale, const ArrayValue([]));

      expect(AttributeValueFormatter.formatWithLocale(_kLocale, nested, inline: true), l10n);
    });
  });

  group('formatAttribute', () {
    late AppLocalizations l10n;

    setUp(() async => l10n = await TestUtils.dutchLocalizations);

    DataAttribute attribute(String key, AttributeValue value) =>
        DataAttribute.untranslated(key: key, label: '', value: value);

    test('should translate the ISO/IEC 5218 code when the claim is the PID sd-jwt sex claim', () {
      final sex = attribute('sex', const NumberValue(2));
      expect(AttributeValueFormatter.formatAttribute(_kLocale, sex), l10n.cardValueSexFemale);
    });

    test('should translate the ISO/IEC 5218 code when the claim is an mdoc sex element', () {
      final sex = attribute('eu.europa.ec.eudi.pid.1__sex', const NumberValue(1));
      expect(AttributeValueFormatter.formatAttribute(_kLocale, sex), l10n.cardValueSexMale);
    });

    test('should translate not known and not applicable when the code is 0 or 9', () {
      final notKnown = attribute('sex', const NumberValue(0));
      final notApplicable = attribute('sex', const NumberValue(9));

      expect(AttributeValueFormatter.formatAttribute(_kLocale, notKnown), l10n.cardValueSexNotKnown);
      expect(AttributeValueFormatter.formatAttribute(_kLocale, notApplicable), l10n.cardValueSexNotApplicable);
    });

    test('should translate the PID Rulebook additions when the code is 3 to 6', () {
      final other = attribute('sex', const NumberValue(3));
      final inter = attribute('sex', const NumberValue(4));
      final diverse = attribute('sex', const NumberValue(5));
      final open = attribute('sex', const NumberValue(6));

      expect(AttributeValueFormatter.formatAttribute(_kLocale, other), l10n.cardValueSexOther);
      expect(AttributeValueFormatter.formatAttribute(_kLocale, inter), l10n.cardValueSexInter);
      expect(AttributeValueFormatter.formatAttribute(_kLocale, diverse), l10n.cardValueSexDiverse);
      expect(AttributeValueFormatter.formatAttribute(_kLocale, open), l10n.cardValueSexOpen);
    });

    test('should show the number when the code is neither ISO/IEC 5218 nor a PID Rulebook addition', () {
      expect(AttributeValueFormatter.formatAttribute(_kLocale, attribute('sex', const NumberValue(7))), '7');
    });

    test('should show the value as is when the sex claim is not a number', () {
      expect(AttributeValueFormatter.formatAttribute(_kLocale, attribute('sex', const StringValue('V'))), 'V');
    });

    test('should show the number when the claim is not a sex claim', () {
      expect(AttributeValueFormatter.formatAttribute(_kLocale, attribute('sexton', const NumberValue(2))), '2');
      expect(AttributeValueFormatter.formatAttribute(_kLocale, attribute('grade', const NumberValue(2))), '2');
    });
  });
}

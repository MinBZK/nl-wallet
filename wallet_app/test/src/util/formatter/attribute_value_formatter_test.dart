import 'package:flutter_test/flutter_test.dart';
import 'package:intl/date_symbol_data_local.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';
import 'package:wallet/src/util/formatter/attribute_value_formatter.dart';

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
}

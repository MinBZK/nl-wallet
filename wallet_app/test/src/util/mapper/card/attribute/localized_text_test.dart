import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';

const _kGermanLocale = Locale('de');
const _kDutchLocale = Locale('nl');
const _kEnglishLocale = Locale('en');
const _kNonExistingLocale = Locale('noneExisting');

LocalizedText _kSampleCardAttributeLabels = {
  _kGermanLocale: 'Sprache',
  _kEnglishLocale: 'Language',
  _kDutchLocale: 'Taal',
};

void main() {
  test('should return matching labels for languageCodes', () {
    expect(_kSampleCardAttributeLabels.l10nValueForLocale(_kGermanLocale), 'Sprache');
    expect(_kSampleCardAttributeLabels.l10nValueForLocale(_kDutchLocale), 'Taal');
    expect(_kSampleCardAttributeLabels.l10nValueForLocale(_kEnglishLocale), 'Language');
  });

  test(
    'should default to the english translation when resolving a language code that does not exist, if available',
    () {
      expect(_kSampleCardAttributeLabels.l10nValueForLocale(_kNonExistingLocale), 'Language');
    },
  );

  test('should default to the first available translation when neither the language code nor an english translation can be found', () {
    expect({_kGermanLocale: 'Sprache', _kDutchLocale: 'Taal'}.l10nValueForLocale(_kNonExistingLocale), 'Sprache');
  });

  test('should default to an empty string when no translations are available', () {
    expect(<Locale, String>{}.l10nValueForLocale(_kNonExistingLocale), '');
  });

  test('should return an empty string for an empty labels list', () {
    expect(<Locale, String>{}.l10nValueForLocale(_kNonExistingLocale), '');
  });
}

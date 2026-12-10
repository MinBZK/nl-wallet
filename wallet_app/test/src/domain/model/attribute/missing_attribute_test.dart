import 'package:test/test.dart';
import 'package:wallet/src/domain/model/attribute/attribute.dart';

void main() {
  test('should compare missing attributes with equals as expected', () {
    final attribute = MissingAttribute(key: 'key', label: {const Locale('nl'): 'label'});
    final sameAttribute = MissingAttribute(key: 'key', label: {const Locale('nl'): 'label'});

    expect(attribute, sameAttribute);
  });

  test('should compare missing attributes with equals as expected', () {
    final attribute = MissingAttribute.untranslated(key: 'key', label: 'label');
    final sameAttribute = MissingAttribute.untranslated(key: 'key', label: 'label');

    expect(attribute, sameAttribute);
  });

  test('should compare missing attributes with !equals as expected', () {
    final attribute = MissingAttribute.untranslated(key: 'key', label: 'label');
    final otherLabel = MissingAttribute.untranslated(key: 'key', label: 'other');
    final otherKey = MissingAttribute.untranslated(key: 'key2', label: 'label');

    expect(attribute == otherLabel, isFalse);
    expect(attribute == otherKey, isFalse);
  });
}

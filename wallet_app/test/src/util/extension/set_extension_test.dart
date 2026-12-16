import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/util/extension/set_extension.dart';

void main() {
  late Set<String> set;

  setUp(() {
    set = {'hello', 'world'};
  });

  test('should add a non-existing value to the set', () async {
    set.toggle('!');
    expect(set, {'hello', 'world', '!'});
  });

  test('should remove an existing value from the set', () async {
    set.toggle('hello');
    expect(set, {'world'});
  });
}

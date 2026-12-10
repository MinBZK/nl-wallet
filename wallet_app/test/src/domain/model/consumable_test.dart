import 'package:test/test.dart';
import 'package:wallet/src/domain/model/consumable.dart';

void main() {
  test('should make an unconsumed value available', () {
    const value = 'test';
    final wrapped = Consumable(value);

    expect(value, wrapped.value);
  });

  test('should return null for a consumed value after consuming', () {
    const value = 'test';
    final wrapped = Consumable(value);
    wrapped.value; // consume the value

    expect(wrapped.value, null);
  });

  test('should not consume a value when peeking', () {
    const value = 'test';
    final wrapped = Consumable(value);

    expect(value, wrapped.peek());
    expect(value, wrapped.value);
  });
}

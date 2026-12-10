import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/domain/model/pin/check_pin_result.dart';

void main() {
  group('CheckPinResultIncorrect', () {
    test('should support value equality', () {
      expect(
        CheckPinResultIncorrect(attemptsLeftInRound: 3, isFinalRound: false),
        equals(CheckPinResultIncorrect(attemptsLeftInRound: 3, isFinalRound: false)),
      );
    });

    test('should not be equal for different values', () {
      expect(
        CheckPinResultIncorrect(attemptsLeftInRound: 3, isFinalRound: false),
        isNot(equals(CheckPinResultIncorrect(attemptsLeftInRound: 2, isFinalRound: false))),
      );
      expect(
        CheckPinResultIncorrect(attemptsLeftInRound: 3, isFinalRound: false),
        isNot(equals(CheckPinResultIncorrect(attemptsLeftInRound: 3, isFinalRound: true))),
      );
    });
  });

  group('CheckPinResultTimeout', () {
    test('should support value equality', () {
      expect(
        CheckPinResultTimeout(timeoutMillis: 1000),
        equals(CheckPinResultTimeout(timeoutMillis: 1000)),
      );
    });

    test('should not be equal for different values', () {
      expect(
        CheckPinResultTimeout(timeoutMillis: 1000),
        isNot(equals(CheckPinResultTimeout(timeoutMillis: 2000))),
      );
    });
  });

  group('CheckPinResultBlocked', () {
    test('should support value equality', () {
      expect(
        CheckPinResultBlocked(),
        equals(CheckPinResultBlocked()),
      );
    });
  });

  test('should not be equal for different subclasses', () {
    expect(
      CheckPinResultBlocked(),
      isNot(equals(CheckPinResultTimeout(timeoutMillis: 1000))),
    );
    expect(
      CheckPinResultIncorrect(attemptsLeftInRound: 1),
      isNot(equals(CheckPinResultBlocked())),
    );
  });
}

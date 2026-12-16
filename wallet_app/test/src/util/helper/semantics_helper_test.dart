import 'package:test/test.dart';
import 'package:wallet/src/util/helper/semantics_helper.dart';

void main() {
  group('valid number strings', () {
    test('should split a number starting with 0 correctly', () {
      const String input = '01234';
      const String expectedOutput = '0 1 2 3 4';

      expect(SemanticsHelper.splitNumberString(input), expectedOutput);
    });
    test('should split a number starting with 1 correctly', () {
      const String input = '1234';
      const String expectedOutput = '1 2 3 4';

      expect(SemanticsHelper.splitNumberString(input), expectedOutput);
    });
    test('should split a single digit number correctly', () {
      const String input = '1';
      const String expectedOutput = '1';

      expect(SemanticsHelper.splitNumberString(input), expectedOutput);
    });
    test('should split a two digit number correctly', () {
      const String input = '34';
      const String expectedOutput = '3 4';

      expect(SemanticsHelper.splitNumberString(input), expectedOutput);
    });
    test('should split an 8 digit number correctly', () {
      const String input = '12345678';
      const String expectedOutput = '1 2 3 4 5 6 7 8';

      expect(SemanticsHelper.splitNumberString(input), expectedOutput);
    });
    test('should split a 9 digit number correctly', () {
      const String input = '123456789';
      const String expectedOutput = '1 2 3 4 5 6 7 8 9';

      expect(SemanticsHelper.splitNumberString(input), expectedOutput);
    });
  });

  group('invalid number strings', () {
    test('should not process a number starting with space', () {
      const String input = ' 12345678';
      expect(SemanticsHelper.splitNumberString(input), input);
    });
    test('should not process a number ending with space', () {
      const String input = '12345678 ';
      expect(SemanticsHelper.splitNumberString(input), input);
    });
    test('should not process negative numbers', () {
      const String input = '-234';
      expect(SemanticsHelper.splitNumberString(input), input);
    });
    test('should not process a number starting with text', () {
      const String input = 'March 9';
      expect(SemanticsHelper.splitNumberString(input), input);
    });
    test('should not process a number containing text', () {
      const String input = '9th of March 2026';
      expect(SemanticsHelper.splitNumberString(input), input);
    });
    test('should not process a number ending with text', () {
      const String input = '9th of March';
      expect(SemanticsHelper.splitNumberString(input), input);
    });
  });
}

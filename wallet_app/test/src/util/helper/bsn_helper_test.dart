import 'package:test/test.dart';
import 'package:wallet/src/util/helper/bsn_helper.dart';

void main() {
  group('valid BSNs', () {
    test('should accept 111222333 as a valid bsn', () {
      const input = '111222333';
      expect(BsnHelper.isValidBsnFormat(input), isTrue);
    });
    test('should accept 123456782 as a valid bsn', () {
      const input = '123456782';
      expect(BsnHelper.isValidBsnFormat(input), isTrue);
    });
    test('should accept 83456788 as a valid bsn (8 digits)', () {
      const input = '83456788';
      expect(BsnHelper.isValidBsnFormat(input), isTrue);
    });
  });

  group('invalid BSNs', () {
    test('should reject 111222334 as an invalid bsn', () {
      const input = '111222334';
      expect(BsnHelper.isValidBsnFormat(input), isFalse);
    });
    test('should reject 0111222333 as an invalid bsn', () {
      const input = '0111222333';
      expect(BsnHelper.isValidBsnFormat(input), isFalse);
    });
    test('should reject 1112223330 as an invalid bsn', () {
      const input = '1112223330';
      expect(BsnHelper.isValidBsnFormat(input), isFalse);
    });
    test('should reject 3456788 as an invalid bsn (7 digits)', () {
      const input = '3456788';
      expect(BsnHelper.isValidBsnFormat(input), isFalse);
    });
  });
}

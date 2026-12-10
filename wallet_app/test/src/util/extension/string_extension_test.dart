import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/util/extension/string_extension.dart';

void main() {
  group('capitalize', () {
    test('should capitalize the first character of a lowercase string', () async {
      expect('hello world'.capitalize, 'Hello world');
    });

    test('should return a capitalized string unmodified', () async {
      expect('Hello world'.capitalize, 'Hello world');
    });

    test('should return an empty string for an empty string', () async {
      expect(''.capitalize, '');
    });
  });

  group('removeLastChar', () {
    test('should remove the last character of a non-empty string', () async {
      expect('Hello world'.removeLastChar, 'Hello worl');
    });

    test('should return an empty string for an empty string', () async {
      expect(''.removeLastChar, '');
    });
  });

  group('addSpaceSuffix', () {
    test('should add a space suffix to a non-empty string', () async {
      expect('Hello world'.addSpaceSuffix, 'Hello world ');
    });

    test('should return an empty string for an empty string', () async {
      expect(''.addSpaceSuffix, '');
    });
  });
}

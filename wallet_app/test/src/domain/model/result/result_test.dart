import 'package:flutter_test/flutter_test.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/model/result/result.dart';

void main() {
  test('should expose the value through the .value method', () async {
    final result = const Result.success(true);
    expect(result.value, isTrue);
  });

  test('should print the contained value in toString', () async {
    final result = const Result.success('[test message]');
    expect(result.toString(), contains('[test message]'));
  });

  test('should print the contained error in toString', () async {
    final error = GenericError('[rawMessage]', sourceError: Exception('[exception]'));
    final result = Result.error(error);

    expect(result.toString(), contains('[rawMessage]'));
    expect(result.toString(), contains('[exception]'));
  });

  test('should expose the error through the .error method', () async {
    final error = GenericError('rawMessage', sourceError: Exception('exception'));
    final result = Result.error(error);

    expect(result.error, error);
  });

  test('should return null when fetching an error from a success result', () async {
    final result = const Result.success('success');
    expect(result.error, isNull);
  });

  test('should behave as expected for hasError', () async {
    final error = GenericError('rawMessage', sourceError: Exception('exception'));
    final errorResult = Result.error(error);
    final successResult = const Result.success(true);

    expect(errorResult.hasError, isTrue);
    expect(successResult.hasError, isFalse);
  });
}

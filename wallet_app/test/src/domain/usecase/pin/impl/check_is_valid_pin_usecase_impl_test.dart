import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/model/pin/pin_validation_error.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/usecase/pin/check_is_valid_pin_usecase.dart';
import 'package:wallet/src/domain/usecase/pin/impl/check_is_valid_pin_usecase_impl.dart';
import 'package:wallet/src/wallet_core/error/core_error.dart';

import '../../../../mocks/wallet_mocks.mocks.dart';

void main() {
  late MockPinRepository pinRepository;

  late CheckIsValidPinUseCase useCase;

  setUp(() {
    pinRepository = MockPinRepository();
    // Set up default
    useCase = CheckIsValidPinUseCaseImpl(pinRepository);
  });

  test('should not throw when valid pin is provided', () async {
    try {
      const validPin = '133700';
      when(pinRepository.validatePin(validPin)).thenAnswer((_) async {});
      await useCase.invoke(validPin);
    } catch (error) {
      expect(error, null);
    }
  });

  test('should throw a PinValidationError.other when a pin with less than 6 digits is provided', () async {
    const shorPin = '123';
    when(pinRepository.validatePin(shorPin)).thenAnswer((_) => throw PinValidationError.other);
    final result = await useCase.invoke(shorPin);

    expect(result.hasError, isTrue);
    expect(
      result.error,
      isA<ValidatePinError>().having(
        (error) => error.error,
        'validation error is other',
        PinValidationError.other,
      ),
    );
  });

  test('should throw a PinValidationError.sequentialDigits error when 123456 is provided as a pin', () async {
    const sequentialPin = '123456';
    when(pinRepository.validatePin(sequentialPin)).thenAnswer((_) => throw PinValidationError.sequentialDigits);
    final result = await useCase.invoke(sequentialPin);

    expect(result.hasError, isTrue);
    expect(
      result.error,
      isA<ValidatePinError>().having(
        (error) => error.error,
        'validation error is sequentialDigits',
        PinValidationError.sequentialDigits,
      ),
    );
  });

  test('should throw a PinValidationError.tooFewUniqueDigits error when 555555 is provided as a pin', () async {
    const nonUniquePin = '555555';
    when(pinRepository.validatePin(nonUniquePin)).thenAnswer((_) => throw PinValidationError.tooFewUniqueDigits);
    final result = await useCase.invoke(nonUniquePin);

    expect(result.hasError, isTrue);
    expect(
      result.error,
      isA<ValidatePinError>().having(
        (error) => error.error,
        'validation error is tooFewUniqueDigits',
        PinValidationError.tooFewUniqueDigits,
      ),
    );
  });

  test('should return an application error if a CoreError is internally thrown', () async {
    final sourceError = const CoreGenericError('test');
    const sequentialPin = '123456';
    when(pinRepository.validatePin(sequentialPin)).thenAnswer((_) => throw sourceError);
    final result = await useCase.invoke(sequentialPin);

    expect(result.hasError, isTrue);
    expect(
      result.error,
      isA<GenericError>().having(
        (error) => error.sourceError,
        'sourceError matches',
        sourceError,
      ),
    );
  });

  test('should return a PinValidationError.other error on unhandled errors', () async {
    const sequentialPin = '123456';
    when(pinRepository.validatePin(sequentialPin)).thenAnswer((_) => throw Exception('some unexpected error'));
    final result = await useCase.invoke(sequentialPin);

    expect(result.hasError, isTrue);
    expect(
      result.error,
      isA<ValidatePinError>().having(
        (error) => error.error,
        'validation error is other',
        PinValidationError.other,
      ),
    );
  });
}

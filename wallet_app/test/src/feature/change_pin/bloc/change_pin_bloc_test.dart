import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/model/pin/pin_validation_error.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/model/result/result.dart';
import 'package:wallet/src/feature/change_pin/bloc/change_pin_bloc.dart';

import '../../../mocks/wallet_mocks.dart';

void main() {
  late MockCheckIsValidPinUseCase checkIsValidPinUseCase;
  late MockChangePinUseCase changePinUseCase;

  setUp(() {
    checkIsValidPinUseCase = MockCheckIsValidPinUseCase();
    changePinUseCase = MockChangePinUseCase();
  });

  blocTest(
    'should have the initial state',
    build: () => ChangePinBloc(Mocks.create(), Mocks.create()),
    verify: (bloc) => expect(bloc.state, isA<ChangePinInitial>()),
  );

  blocTest(
    'should emit ChangePinSelectNewPinInProgress when providing current pin',
    build: () => ChangePinBloc(checkIsValidPinUseCase, changePinUseCase),
    act: (bloc) => bloc.add(const ChangePinCurrentPinValidated('000111')),
    expect: () => [const ChangePinSelectNewPinInProgress(0)],
  );

  blocTest(
    'should emit ChangePinSelectNewPinFailed when providing invalid new pin',
    setUp: () => when(checkIsValidPinUseCase.invoke(any)).thenAnswer(
      (_) async => const Result.error(
        ValidatePinError(PinValidationError.sequentialDigits, sourceError: 'test'),
      ),
    ),
    build: () => ChangePinBloc(checkIsValidPinUseCase, changePinUseCase),
    act: (bloc) {
      bloc.add(const ChangePinCurrentPinValidated('123456'));
      bloc.provideInvalidPin();
    },
    expect: () => [
      const ChangePinSelectNewPinInProgress(0),
      const ChangePinSelectNewPinInProgress(1),
      const ChangePinSelectNewPinInProgress(2),
      const ChangePinSelectNewPinInProgress(3),
      const ChangePinSelectNewPinInProgress(4),
      const ChangePinSelectNewPinInProgress(5),
      const ChangePinSelectNewPinFailed(reason: PinValidationError.sequentialDigits),
    ],
  );

  blocTest(
    'should emit ChangePinSelectNewPinFailed when providing valid new pin',
    setUp: () => when(checkIsValidPinUseCase.invoke(any)).thenAnswer((_) async => const Result.success(null)),
    build: () => ChangePinBloc(checkIsValidPinUseCase, changePinUseCase),
    act: (bloc) {
      bloc.add(const ChangePinCurrentPinValidated('000111'));
      bloc.provideValidPin();
    },
    expect: () => [
      const ChangePinSelectNewPinInProgress(0),
      const ChangePinSelectNewPinInProgress(1),
      const ChangePinSelectNewPinInProgress(2),
      const ChangePinSelectNewPinInProgress(3),
      const ChangePinSelectNewPinInProgress(4),
      const ChangePinSelectNewPinInProgress(5),
      const ChangePinConfirmNewPinInProgress(0),
    ],
  );

  blocTest(
    'should result in ChangePinConfirmNewPinFailed when confirming new pin with a different pin',
    setUp: () => when(checkIsValidPinUseCase.invoke(any)).thenAnswer((_) async => const Result.success(null)),
    build: () => ChangePinBloc(checkIsValidPinUseCase, changePinUseCase),
    act: (bloc) {
      bloc.add(const ChangePinCurrentPinValidated('000111'));
      bloc.provideValidPin();
      bloc.provideInvalidPin();
    },
    expect: () => [
      const ChangePinConfirmNewPinInProgress(0),
      const ChangePinConfirmNewPinInProgress(1),
      const ChangePinConfirmNewPinInProgress(2),
      const ChangePinConfirmNewPinInProgress(3),
      const ChangePinConfirmNewPinInProgress(4),
      const ChangePinConfirmNewPinInProgress(5),
      const ChangePinConfirmNewPinFailed(retryAllowed: true),
    ],
    skip: 6 /* skip setting up new pin */,
  );

  blocTest(
    'should only allow retrying the confirm new pin step once',
    setUp: () => when(checkIsValidPinUseCase.invoke(any)).thenAnswer((_) async => const Result.success(null)),
    build: () => ChangePinBloc(checkIsValidPinUseCase, changePinUseCase),
    act: (bloc) {
      bloc.add(const ChangePinCurrentPinValidated('000111'));
      bloc.provideValidPin();
      bloc.provideInvalidPin();
      bloc.provideInvalidPin();
    },
    expect: () => [
      const ChangePinConfirmNewPinFailed(retryAllowed: true),
      const ChangePinConfirmNewPinInProgress(1),
      const ChangePinConfirmNewPinInProgress(2),
      const ChangePinConfirmNewPinInProgress(3),
      const ChangePinConfirmNewPinInProgress(4),
      const ChangePinConfirmNewPinInProgress(5),
      const ChangePinConfirmNewPinFailed(retryAllowed: false),
    ],
    skip: 12 /* skip setting up new pin and first confirmation round */,
  );

  blocTest(
    'should lead to updating and completed state when successful pin change',
    setUp: () => when(checkIsValidPinUseCase.invoke(any)).thenAnswer((_) async => const Result.success(null)),
    build: () => ChangePinBloc(checkIsValidPinUseCase, changePinUseCase),
    act: (bloc) {
      bloc.add(const ChangePinCurrentPinValidated('000111'));
      bloc.provideValidPin();
      bloc.provideValidPin();
    },
    expect: () => [
      ChangePinUpdating(),
      ChangePinCompleted(),
    ],
    skip: 12 /* skip setting up new pin and confirming pin */,
  );

  blocTest(
    'should lead to ChangePinError(NetworkError) followed by a reset to ChangePinInitial when unsuccessful pin change (network error)',
    setUp: () {
      when(checkIsValidPinUseCase.invoke(any)).thenAnswer((_) async => const Result.success(null));
      when(
        changePinUseCase.invoke(any, any),
      ).thenAnswer((_) async => const Result.error(NetworkError(hasInternet: true, sourceError: 'test')));
    },
    build: () => ChangePinBloc(checkIsValidPinUseCase, changePinUseCase),
    act: (bloc) {
      bloc.add(const ChangePinCurrentPinValidated('000111'));
      bloc.provideValidPin();
      bloc.provideValidPin();
    },
    expect: () => [
      ChangePinUpdating(),
      const ChangePinError(error: NetworkError(hasInternet: true, sourceError: 'test')),
      const ChangePinInitial(didGoBack: true),
    ],
    skip: 12 /* skip setting up new pin and confirming pin */,
  );

  blocTest(
    'should lead to ChangePinGenericError followed by a reset to ChangePinInitial when unsuccessful pin change (generic error)',
    setUp: () {
      when(checkIsValidPinUseCase.invoke(any)).thenAnswer((_) async => const Result.success(null));
      when(
        changePinUseCase.invoke(any, any),
      ).thenAnswer((_) async => const Result.error(GenericError('', sourceError: 'test')));
    },
    build: () => ChangePinBloc(checkIsValidPinUseCase, changePinUseCase),
    act: (bloc) {
      bloc.add(const ChangePinCurrentPinValidated('000111'));
      bloc.provideValidPin();
      bloc.provideValidPin();
    },
    expect: () => [
      ChangePinUpdating(),
      isA<ChangePinError>(),
      const ChangePinInitial(didGoBack: true),
    ],
    skip: 12 /* skip setting up new pin and confirming pin */,
  );

  blocTest(
    'should return to ChangePinInitial when pressing back from new pin setup',
    setUp: () => when(checkIsValidPinUseCase.invoke(any)).thenAnswer((_) async => const Result.success(null)),
    build: () => ChangePinBloc(checkIsValidPinUseCase, changePinUseCase),
    act: (bloc) {
      bloc.add(const ChangePinCurrentPinValidated('000111'));
      bloc.add(const PinDigitPressed(0));
      bloc.add(ChangePinBackPressed());
    },
    expect: () => [
      const ChangePinSelectNewPinInProgress(0),
      const ChangePinSelectNewPinInProgress(1),
      const ChangePinInitial(didGoBack: true),
    ],
  );

  blocTest(
    'should return to ChangePinSelectNewPinInProgress when pressing back from new pin confirmation',
    setUp: () => when(checkIsValidPinUseCase.invoke(any)).thenAnswer((_) async => const Result.success(null)),
    build: () => ChangePinBloc(checkIsValidPinUseCase, changePinUseCase),
    act: (bloc) {
      bloc.add(const ChangePinCurrentPinValidated('000111'));
      bloc.provideValidPin();
      bloc.add(const PinDigitPressed(0));
      bloc.add(ChangePinBackPressed());
    },
    expect: () => [
      const ChangePinConfirmNewPinInProgress(0),
      const ChangePinConfirmNewPinInProgress(1),
      const ChangePinSelectNewPinInProgress(0, didGoBack: true),
    ],
    skip: 6 /* skip setting up the new pin */,
  );

  blocTest(
    'should remove the last entered digit on backspace while entering new pin',
    setUp: () => when(checkIsValidPinUseCase.invoke(any)).thenAnswer((_) async => const Result.success(null)),
    build: () => ChangePinBloc(checkIsValidPinUseCase, changePinUseCase),
    act: (bloc) {
      bloc.add(const ChangePinCurrentPinValidated('000111'));
      bloc.add(const PinDigitPressed(0));
      bloc.add(const PinDigitPressed(1));
      bloc.add(const PinDigitPressed(2));
      bloc.add(PinBackspacePressed());
      bloc.add(PinBackspacePressed());
    },
    expect: () => [
      const ChangePinSelectNewPinInProgress(0),
      const ChangePinSelectNewPinInProgress(1),
      const ChangePinSelectNewPinInProgress(2),
      const ChangePinSelectNewPinInProgress(3),
      const ChangePinSelectNewPinInProgress(2, afterBackspacePressed: true),
      const ChangePinSelectNewPinInProgress(1, afterBackspacePressed: true),
    ],
  );

  blocTest(
    'should remove the last entered digit on backspace while entering new pin',
    setUp: () => when(checkIsValidPinUseCase.invoke(any)).thenAnswer((_) async => const Result.success(null)),
    build: () => ChangePinBloc(checkIsValidPinUseCase, changePinUseCase),
    act: (bloc) {
      bloc.add(const ChangePinCurrentPinValidated('000111'));
      bloc.provideValidPin();
      bloc.add(const PinDigitPressed(0));
      bloc.add(const PinDigitPressed(1));
      bloc.add(const PinDigitPressed(2));
      bloc.add(PinBackspacePressed());
      bloc.add(PinBackspacePressed());
    },
    expect: () => [
      const ChangePinConfirmNewPinInProgress(0),
      const ChangePinConfirmNewPinInProgress(1),
      const ChangePinConfirmNewPinInProgress(2),
      const ChangePinConfirmNewPinInProgress(3),
      const ChangePinConfirmNewPinInProgress(2, afterBackspacePressed: true),
      const ChangePinConfirmNewPinInProgress(1, afterBackspacePressed: true),
    ],
    skip: 6 /* skip setting up the new pin */,
  );

  blocTest(
    'should remove all entered digits when holding backspace while entering new pin',
    setUp: () => when(checkIsValidPinUseCase.invoke(any)).thenAnswer((_) async => const Result.success(null)),
    build: () => ChangePinBloc(checkIsValidPinUseCase, changePinUseCase),
    act: (bloc) {
      bloc.add(const ChangePinCurrentPinValidated('000111'));
      bloc.add(const PinDigitPressed(0));
      bloc.add(const PinDigitPressed(1));
      bloc.add(const PinDigitPressed(2));
      bloc.add(const PinDigitPressed(3));
      bloc.add(PinClearPressed());
    },
    expect: () => [
      const ChangePinSelectNewPinInProgress(0),
      const ChangePinSelectNewPinInProgress(1),
      const ChangePinSelectNewPinInProgress(2),
      const ChangePinSelectNewPinInProgress(3),
      const ChangePinSelectNewPinInProgress(4),
      const ChangePinSelectNewPinInProgress(0, afterBackspacePressed: true),
    ],
  );

  blocTest(
    'should remove all entered digits when holding backspace while confirming new pin',
    setUp: () => when(checkIsValidPinUseCase.invoke(any)).thenAnswer((_) async => const Result.success(null)),
    build: () => ChangePinBloc(checkIsValidPinUseCase, changePinUseCase),
    act: (bloc) {
      bloc.add(const ChangePinCurrentPinValidated('000111'));
      bloc.provideValidPin();
      bloc.add(const PinDigitPressed(0));
      bloc.add(const PinDigitPressed(1));
      bloc.add(const PinDigitPressed(2));
      bloc.add(const PinDigitPressed(3));
      bloc.add(PinClearPressed());
    },
    expect: () => [
      const ChangePinConfirmNewPinInProgress(0),
      const ChangePinConfirmNewPinInProgress(1),
      const ChangePinConfirmNewPinInProgress(2),
      const ChangePinConfirmNewPinInProgress(3),
      const ChangePinConfirmNewPinInProgress(4),
      const ChangePinConfirmNewPinInProgress(0, afterBackspacePressed: true),
    ],
    skip: 6 /* skip setting up the new pin */,
  );
}

extension _ChangePinBlocTestExtensions on ChangePinBloc {
  void provideValidPin() {
    add(const PinDigitPressed(0));
    add(const PinDigitPressed(1));
    add(const PinDigitPressed(0));
    add(const PinDigitPressed(2));
    add(const PinDigitPressed(0));
    add(const PinDigitPressed(3));
  }

  void provideInvalidPin() {
    add(const PinDigitPressed(0));
    add(const PinDigitPressed(0));
    add(const PinDigitPressed(0));
    add(const PinDigitPressed(0));
    add(const PinDigitPressed(0));
    add(const PinDigitPressed(0));
  }
}

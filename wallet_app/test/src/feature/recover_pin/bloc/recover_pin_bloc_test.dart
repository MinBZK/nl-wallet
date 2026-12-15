import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/model/pin/pin_validation_error.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/model/result/result.dart';
import 'package:wallet/src/feature/recover_pin/bloc/recover_pin_bloc.dart';
import 'package:wallet/src/wallet_core/error/core_error.dart';

import '../../../mocks/wallet_mocks.dart';

void main() {
  late MockCreatePinRecoveryRedirectUriUseCase createPinRecoveryRedirectUriUseCase;
  late MockCheckIsValidPinUseCase checkIsValidPinUseCase;
  late MockContinuePinRecoveryUseCase continuePinRecoveryUseCase;
  late MockCancelPinRecoveryUseCase cancelPinRecoveryUseCase;
  late MockCompletePinRecoveryUseCase completePinRecoveryUseCase;
  late MockMoveToReadyStateUseCase moveToReadyStateUseCase;

  setUp(() {
    createPinRecoveryRedirectUriUseCase = MockCreatePinRecoveryRedirectUriUseCase();
    checkIsValidPinUseCase = MockCheckIsValidPinUseCase();
    continuePinRecoveryUseCase = MockContinuePinRecoveryUseCase();
    cancelPinRecoveryUseCase = MockCancelPinRecoveryUseCase();
    completePinRecoveryUseCase = MockCompletePinRecoveryUseCase();
    moveToReadyStateUseCase = MockMoveToReadyStateUseCase();
  });

  test('should have RecoverPinInitial as initial state when continueFromDigiD is false', () {
    final bloc = RecoverPinBloc(
      createPinRecoveryRedirectUriUseCase,
      checkIsValidPinUseCase,
      continuePinRecoveryUseCase,
      cancelPinRecoveryUseCase,
      moveToReadyStateUseCase,
      completePinRecoveryUseCase,
      continueFromDigiD: false,
    );

    expect(bloc.state, const RecoverPinInitial());
  });

  test('should have RecoverPinAwaitingDigidAuthentication as initial state when continueFromDigiD is true', () {
    final bloc = RecoverPinBloc(
      createPinRecoveryRedirectUriUseCase,
      checkIsValidPinUseCase,
      continuePinRecoveryUseCase,
      cancelPinRecoveryUseCase,
      moveToReadyStateUseCase,
      completePinRecoveryUseCase,
      continueFromDigiD: true,
    );

    expect(bloc.state, const RecoverPinAwaitingDigidAuthentication(null));
  });

  blocTest<RecoverPinBloc, RecoverPinState>(
    'should complete the happy path: login with DigiD, continue recovery, DigiD verified, choose PIN, confirm PIN, succeed',
    build: () {
      when(
        createPinRecoveryRedirectUriUseCase.invoke(),
      ).thenAnswer((_) async => const Result.success('mock_auth_url'));
      when(continuePinRecoveryUseCase.invoke(any)).thenAnswer((_) async => const Result<void>.success(null));
      when(checkIsValidPinUseCase.invoke(any)).thenAnswer((_) async => const Result<void>.success(null));
      when(completePinRecoveryUseCase.invoke(any)).thenAnswer((_) async => const Result<void>.success(null));
      when(cancelPinRecoveryUseCase.invoke()).thenAnswer((_) async => const Result<void>.success(null));
      return RecoverPinBloc(
        createPinRecoveryRedirectUriUseCase,
        checkIsValidPinUseCase,
        continuePinRecoveryUseCase,
        cancelPinRecoveryUseCase,
        moveToReadyStateUseCase,
        completePinRecoveryUseCase,
        continueFromDigiD: false,
      );
    },
    act: (bloc) async {
      bloc.add(const RecoverPinLoginWithDigidClicked());
      await pumpEventQueue();
      bloc.add(const RecoverPinContinuePinRecovery('mock_auth_url'));
      await pumpEventQueue();
      bloc.add(const RecoverPinContinueToPinPressed());
      await pumpEventQueue();
      // Enter 6 digits for selecting a new PIN
      for (final d in [1, 2, 3, 4, 5, 5]) {
        bloc.add(RecoverPinDigitPressed(d));
      }
      await pumpEventQueue();
      // Enter 6 digits for confirming the selected PIN
      for (final d in [1, 2, 3, 4, 5, 5]) {
        bloc.add(RecoverPinDigitPressed(d));
      }
    },
    expect: () => [
      const RecoverPinLoadingDigidUrl(),
      const RecoverPinAwaitingDigidAuthentication('mock_auth_url'),
      const RecoverPinVerifyingDigidAuthentication(),
      const RecoverPinDigidVerified(authUrl: 'mock_auth_url'),
      const RecoverPinChooseNewPin(authUrl: 'mock_auth_url'),
      const RecoverPinChooseNewPin(authUrl: 'mock_auth_url', pin: '1'),
      const RecoverPinChooseNewPin(authUrl: 'mock_auth_url', pin: '12'),
      const RecoverPinChooseNewPin(authUrl: 'mock_auth_url', pin: '123'),
      const RecoverPinChooseNewPin(authUrl: 'mock_auth_url', pin: '1234'),
      const RecoverPinChooseNewPin(authUrl: 'mock_auth_url', pin: '12345'),
      const RecoverPinConfirmNewPin(authUrl: 'mock_auth_url', selectedPin: '123455', isRetrying: false),
      const RecoverPinConfirmNewPin(authUrl: 'mock_auth_url', selectedPin: '123455', isRetrying: false, pin: '1'),
      const RecoverPinConfirmNewPin(authUrl: 'mock_auth_url', selectedPin: '123455', isRetrying: false, pin: '12'),
      const RecoverPinConfirmNewPin(authUrl: 'mock_auth_url', selectedPin: '123455', isRetrying: false, pin: '123'),
      const RecoverPinConfirmNewPin(authUrl: 'mock_auth_url', selectedPin: '123455', isRetrying: false, pin: '1234'),
      const RecoverPinConfirmNewPin(authUrl: 'mock_auth_url', selectedPin: '123455', isRetrying: false, pin: '12345'),
      const RecoverPinUpdatingPin(),
      const RecoverPinSuccess(),
    ],
  );

  blocTest<RecoverPinBloc, RecoverPinState>(
    'should handle back navigation from RecoverPinConfirmNewPin to RecoverPinChooseNewPin with didGoBack',
    build: () => RecoverPinBloc(
      createPinRecoveryRedirectUriUseCase,
      checkIsValidPinUseCase,
      continuePinRecoveryUseCase,
      cancelPinRecoveryUseCase,
      moveToReadyStateUseCase,
      completePinRecoveryUseCase,
      continueFromDigiD: false,
    ),
    seed: () => const RecoverPinConfirmNewPin(
      authUrl: 'auth',
      selectedPin: '123456',
      isRetrying: false,
    ),
    act: (bloc) => bloc.add(const RecoverPinBackPressed()),
    expect: () => [const RecoverPinChooseNewPin(authUrl: 'auth', didGoBack: true)],
  );

  blocTest<RecoverPinBloc, RecoverPinState>(
    'should navigate back from RecoverPinChooseNewPin to RecoverPinDigidVerified while keeping the session',
    build: () => RecoverPinBloc(
      createPinRecoveryRedirectUriUseCase,
      checkIsValidPinUseCase,
      continuePinRecoveryUseCase,
      cancelPinRecoveryUseCase,
      moveToReadyStateUseCase,
      completePinRecoveryUseCase,
      continueFromDigiD: false,
    ),
    seed: () => const RecoverPinChooseNewPin(authUrl: 'auth', pin: '12'),
    act: (bloc) => bloc.add(const RecoverPinBackPressed()),
    expect: () => [const RecoverPinDigidVerified(authUrl: 'auth', didGoBack: true)],
    verify: (_) => verifyNever(cancelPinRecoveryUseCase.invoke()),
  );

  blocTest<RecoverPinBloc, RecoverPinState>(
    'should continue to an empty RecoverPinChooseNewPin after navigating back to RecoverPinDigidVerified',
    build: () => RecoverPinBloc(
      createPinRecoveryRedirectUriUseCase,
      checkIsValidPinUseCase,
      continuePinRecoveryUseCase,
      cancelPinRecoveryUseCase,
      moveToReadyStateUseCase,
      completePinRecoveryUseCase,
      continueFromDigiD: false,
    ),
    seed: () => const RecoverPinChooseNewPin(authUrl: 'auth', pin: '12'),
    act: (bloc) => bloc
      ..add(const RecoverPinBackPressed())
      ..add(const RecoverPinContinueToPinPressed()),
    expect: () => [
      const RecoverPinDigidVerified(authUrl: 'auth', didGoBack: true),
      const RecoverPinChooseNewPin(authUrl: 'auth'),
    ],
  );

  blocTest<RecoverPinBloc, RecoverPinState>(
    'should ignore RecoverPinContinueToPinPressed when RecoverPinDigidVerified is not shown',
    build: () => RecoverPinBloc(
      createPinRecoveryRedirectUriUseCase,
      checkIsValidPinUseCase,
      continuePinRecoveryUseCase,
      cancelPinRecoveryUseCase,
      moveToReadyStateUseCase,
      completePinRecoveryUseCase,
      continueFromDigiD: false,
    ),
    seed: () => const RecoverPinUpdatingPin(),
    act: (bloc) => bloc.add(const RecoverPinContinueToPinPressed()),
    expect: () => [],
  );

  blocTest<RecoverPinBloc, RecoverPinState>(
    'should cancel the session and emit RecoverPinStopped when stopping from RecoverPinDigidVerified',
    build: () => RecoverPinBloc(
      createPinRecoveryRedirectUriUseCase,
      checkIsValidPinUseCase,
      continuePinRecoveryUseCase,
      cancelPinRecoveryUseCase,
      moveToReadyStateUseCase,
      completePinRecoveryUseCase,
      continueFromDigiD: false,
    ),
    seed: () => const RecoverPinDigidVerified(authUrl: 'auth'),
    act: (bloc) => bloc.add(const RecoverPinStopPressed()),
    expect: () => [const RecoverPinStopped()],
    verify: (_) => verify(cancelPinRecoveryUseCase.invoke()).called(1),
  );

  blocTest<RecoverPinBloc, RecoverPinState>(
    'should handle network error when getting DigiD URL',
    build: () {
      when(
        createPinRecoveryRedirectUriUseCase.invoke(),
      ).thenAnswer((_) async => const Result<String>.error(NetworkError(hasInternet: false, sourceError: 'test')));
      when(cancelPinRecoveryUseCase.invoke()).thenAnswer((_) async => const Result<void>.success(null));
      return RecoverPinBloc(
        createPinRecoveryRedirectUriUseCase,
        checkIsValidPinUseCase,
        continuePinRecoveryUseCase,
        cancelPinRecoveryUseCase,
        moveToReadyStateUseCase,
        completePinRecoveryUseCase,
        continueFromDigiD: false,
      );
    },
    act: (bloc) => bloc.add(const RecoverPinLoginWithDigidClicked()),
    expect: () => [
      const RecoverPinLoadingDigidUrl(),
      isA<RecoverPinError>().having((it) => it.error, 'Network Error', isA<NetworkError>()),
    ],
  );

  blocTest<RecoverPinBloc, RecoverPinState>(
    'should handle generic error when getting DigiD URL',
    build: () {
      when(
        createPinRecoveryRedirectUriUseCase.invoke(),
      ).thenAnswer((_) async => const Result<String>.error(GenericError('err', sourceError: 'ex')));
      when(cancelPinRecoveryUseCase.invoke()).thenAnswer((_) async => const Result<void>.success(null));
      return RecoverPinBloc(
        createPinRecoveryRedirectUriUseCase,
        checkIsValidPinUseCase,
        continuePinRecoveryUseCase,
        cancelPinRecoveryUseCase,
        moveToReadyStateUseCase,
        completePinRecoveryUseCase,
        continueFromDigiD: false,
      );
    },
    act: (bloc) => bloc.add(const RecoverPinLoginWithDigidClicked()),
    expect: () => [
      const RecoverPinLoadingDigidUrl(),
      isA<RecoverPinError>(),
    ],
  );

  blocTest<RecoverPinBloc, RecoverPinState>(
    'should emit RecoverPinDigidLoginCancelled when DigiD reports user cancellation through RedirectUriError',
    build: () => RecoverPinBloc(
      createPinRecoveryRedirectUriUseCase,
      checkIsValidPinUseCase,
      continuePinRecoveryUseCase,
      cancelPinRecoveryUseCase,
      moveToReadyStateUseCase,
      completePinRecoveryUseCase,
      continueFromDigiD: false,
    ),
    act: (bloc) => bloc.add(
      const RecoverPinLoginWithDigidFailed(
        error: RedirectUriError(redirectError: RedirectError.loginRequired, sourceError: 'mock'),
      ),
    ),
    expect: () => [isA<RecoverPinDigidLoginCancelled>()],
  );

  blocTest<RecoverPinBloc, RecoverPinState>(
    'should emit RecoverPinDigidLoginCancelled when cancelledByUser = true',
    build: () => RecoverPinBloc(
      createPinRecoveryRedirectUriUseCase,
      checkIsValidPinUseCase,
      continuePinRecoveryUseCase,
      cancelPinRecoveryUseCase,
      moveToReadyStateUseCase,
      completePinRecoveryUseCase,
      continueFromDigiD: false,
    ),
    act: (bloc) => bloc.add(
      const RecoverPinLoginWithDigidFailed(
        cancelledByUser: true,
        error: GenericError('cancelled', sourceError: 'test'),
      ),
    ),
    expect: () => [isA<RecoverPinDigidLoginCancelled>()],
  );

  blocTest<RecoverPinBloc, RecoverPinState>(
    'should emit RecoverPinStopped on stop',
    build: () {
      when(cancelPinRecoveryUseCase.invoke()).thenAnswer((_) async => const Result<void>.success(null));
      return RecoverPinBloc(
        createPinRecoveryRedirectUriUseCase,
        checkIsValidPinUseCase,
        continuePinRecoveryUseCase,
        cancelPinRecoveryUseCase,
        moveToReadyStateUseCase,
        completePinRecoveryUseCase,
        continueFromDigiD: false,
      );
    },
    act: (bloc) => bloc.add(const RecoverPinStopPressed()),
    expect: () => [const RecoverPinStopped()],
  );

  blocTest<RecoverPinBloc, RecoverPinState>(
    'should trigger the RecoverPinLoginWithDigidClicked flow on RecoverPinRetryPressed',
    build: () {
      when(
        createPinRecoveryRedirectUriUseCase.invoke(),
      ).thenAnswer((_) async => const Result.success('mock_auth_url'));
      when(cancelPinRecoveryUseCase.invoke()).thenAnswer((_) async => const Result<void>.success(null));
      return RecoverPinBloc(
        createPinRecoveryRedirectUriUseCase,
        checkIsValidPinUseCase,
        continuePinRecoveryUseCase,
        cancelPinRecoveryUseCase,
        moveToReadyStateUseCase,
        completePinRecoveryUseCase,
        continueFromDigiD: false,
      );
    },
    act: (bloc) => bloc.add(const RecoverPinRetryPressed()),
    expect: () => [
      const RecoverPinLoadingDigidUrl(),
      const RecoverPinAwaitingDigidAuthentication('mock_auth_url'),
    ],
  );

  blocTest<RecoverPinBloc, RecoverPinState>(
    'should emit RecoverPinSelectPinFailed then reset to ChooseNewPin on pin validation failure when selecting a new PIN',
    build: () {
      when(checkIsValidPinUseCase.invoke(any)).thenAnswer(
        (_) async => const Result<void>.error(
          ValidatePinError(PinValidationError.sequentialDigits, sourceError: 'x'),
        ),
      );
      return RecoverPinBloc(
        createPinRecoveryRedirectUriUseCase,
        checkIsValidPinUseCase,
        continuePinRecoveryUseCase,
        cancelPinRecoveryUseCase,
        moveToReadyStateUseCase,
        completePinRecoveryUseCase,
        continueFromDigiD: false,
      );
    },
    seed: () => const RecoverPinChooseNewPin(authUrl: 'auth'),
    act: (bloc) async {
      for (final d in [1, 2, 3, 4, 5, 6]) {
        bloc.add(RecoverPinDigitPressed(d));
      }
    },
    expect: () => [
      const RecoverPinChooseNewPin(authUrl: 'auth', pin: '1'),
      const RecoverPinChooseNewPin(authUrl: 'auth', pin: '12'),
      const RecoverPinChooseNewPin(authUrl: 'auth', pin: '123'),
      const RecoverPinChooseNewPin(authUrl: 'auth', pin: '1234'),
      const RecoverPinChooseNewPin(authUrl: 'auth', pin: '12345'),
      isA<RecoverPinSelectPinFailed>(),
      const RecoverPinChooseNewPin(authUrl: 'auth'),
    ],
  );

  blocTest<RecoverPinBloc, RecoverPinState>(
    'should emit failure with canRetry true and reset the pin with isRetrying true on confirm PIN mismatch (first attempt)',
    build: () => RecoverPinBloc(
      createPinRecoveryRedirectUriUseCase,
      checkIsValidPinUseCase,
      continuePinRecoveryUseCase,
      cancelPinRecoveryUseCase,
      moveToReadyStateUseCase,
      completePinRecoveryUseCase,
      continueFromDigiD: false,
    ),
    seed: () => const RecoverPinConfirmNewPin(authUrl: 'auth', selectedPin: '123455', isRetrying: false),
    act: (bloc) async {
      for (final d in [0, 0, 0, 0, 0, 0]) {
        bloc.add(RecoverPinDigitPressed(d));
      }
    },
    expect: () => [
      const RecoverPinConfirmNewPin(authUrl: 'auth', selectedPin: '123455', isRetrying: false, pin: '0'),
      const RecoverPinConfirmNewPin(authUrl: 'auth', selectedPin: '123455', isRetrying: false, pin: '00'),
      const RecoverPinConfirmNewPin(authUrl: 'auth', selectedPin: '123455', isRetrying: false, pin: '000'),
      const RecoverPinConfirmNewPin(authUrl: 'auth', selectedPin: '123455', isRetrying: false, pin: '0000'),
      const RecoverPinConfirmNewPin(authUrl: 'auth', selectedPin: '123455', isRetrying: false, pin: '00000'),
      isA<RecoverPinConfirmPinFailed>().having((e) => e.canRetry, 'canRetry should be true', true),
      const RecoverPinConfirmNewPin(authUrl: 'auth', selectedPin: '123455', isRetrying: true, pin: ''),
    ],
  );

  blocTest<RecoverPinBloc, RecoverPinState>(
    'should emit failure with canRetry false then navigate back to ChooseNewPin on confirm PIN mismatch (second attempt)',
    build: () => RecoverPinBloc(
      createPinRecoveryRedirectUriUseCase,
      checkIsValidPinUseCase,
      continuePinRecoveryUseCase,
      cancelPinRecoveryUseCase,
      moveToReadyStateUseCase,
      completePinRecoveryUseCase,
      continueFromDigiD: false,
    ),
    seed: () => const RecoverPinConfirmNewPin(authUrl: 'auth', selectedPin: '123456', isRetrying: true),
    act: (bloc) async {
      for (final d in [1, 1, 1, 1, 1, 1]) {
        bloc.add(RecoverPinDigitPressed(d));
      }
    },
    expect: () => [
      const RecoverPinConfirmNewPin(authUrl: 'auth', selectedPin: '123456', isRetrying: true, pin: '1'),
      const RecoverPinConfirmNewPin(authUrl: 'auth', selectedPin: '123456', isRetrying: true, pin: '11'),
      const RecoverPinConfirmNewPin(authUrl: 'auth', selectedPin: '123456', isRetrying: true, pin: '111'),
      const RecoverPinConfirmNewPin(authUrl: 'auth', selectedPin: '123456', isRetrying: true, pin: '1111'),
      const RecoverPinConfirmNewPin(authUrl: 'auth', selectedPin: '123456', isRetrying: true, pin: '11111'),
      isA<RecoverPinConfirmPinFailed>().having((e) => e.canRetry, 'canRetry should be false', false),
      const RecoverPinChooseNewPin(authUrl: 'auth'),
    ],
  );

  blocTest<RecoverPinBloc, RecoverPinState>(
    'should update the pin correctly on backspace in ChooseNewPin and ConfirmNewPin',
    build: () => RecoverPinBloc(
      createPinRecoveryRedirectUriUseCase,
      checkIsValidPinUseCase,
      continuePinRecoveryUseCase,
      cancelPinRecoveryUseCase,
      moveToReadyStateUseCase,
      completePinRecoveryUseCase,
      continueFromDigiD: false,
    ),
    seed: () => const RecoverPinChooseNewPin(authUrl: 'auth', pin: '123'),
    act: (bloc) => bloc.add(RecoverPinBackspacePressed()),
    expect: () => [const RecoverPinChooseNewPin(authUrl: 'auth', pin: '12')],
  );

  blocTest<RecoverPinBloc, RecoverPinState>(
    'should update the pin correctly on backspace in ConfirmNewPin',
    build: () => RecoverPinBloc(
      createPinRecoveryRedirectUriUseCase,
      checkIsValidPinUseCase,
      continuePinRecoveryUseCase,
      cancelPinRecoveryUseCase,
      moveToReadyStateUseCase,
      completePinRecoveryUseCase,
      continueFromDigiD: false,
    ),
    seed: () => const RecoverPinConfirmNewPin(authUrl: 'auth', selectedPin: '123456', pin: '789', isRetrying: false),
    act: (bloc) => bloc.add(RecoverPinBackspacePressed()),
    expect: () => [
      const RecoverPinConfirmNewPin(authUrl: 'auth', selectedPin: '123456', pin: '78', isRetrying: false),
    ],
  );

  blocTest<RecoverPinBloc, RecoverPinState>(
    'should clear resets pin in ChooseNewPin and ConfirmNewPin',
    build: () => RecoverPinBloc(
      createPinRecoveryRedirectUriUseCase,
      checkIsValidPinUseCase,
      continuePinRecoveryUseCase,
      cancelPinRecoveryUseCase,
      moveToReadyStateUseCase,
      completePinRecoveryUseCase,
      continueFromDigiD: false,
    ),
    seed: () => const RecoverPinChooseNewPin(authUrl: 'auth', pin: '123'),
    act: (bloc) => bloc.add(RecoverPinClearPressed()),
    expect: () => [const RecoverPinChooseNewPin(authUrl: 'auth', pin: '')],
  );

  blocTest<RecoverPinBloc, RecoverPinState>(
    'should clear resets pin in ConfirmNewPin',
    build: () => RecoverPinBloc(
      createPinRecoveryRedirectUriUseCase,
      checkIsValidPinUseCase,
      continuePinRecoveryUseCase,
      cancelPinRecoveryUseCase,
      moveToReadyStateUseCase,
      completePinRecoveryUseCase,
      continueFromDigiD: false,
    ),
    seed: () => const RecoverPinConfirmNewPin(authUrl: 'auth', selectedPin: '123456', pin: '123', isRetrying: false),
    act: (bloc) => bloc.add(RecoverPinClearPressed()),
    expect: () => [
      const RecoverPinConfirmNewPin(authUrl: 'auth', selectedPin: '123456', pin: '', isRetrying: false),
    ],
  );

  blocTest<RecoverPinBloc, RecoverPinState>(
    'should emit RecoverPinDigidMismatch when a WrongIdentityError is received',
    build: () {
      when(
        continuePinRecoveryUseCase.invoke(any),
      ).thenAnswer((_) async => const Result.error(WrongIdentityError(sourceError: 'test')));
      when(cancelPinRecoveryUseCase.invoke()).thenAnswer((_) async => const Result<void>.success(null));
      return RecoverPinBloc(
        createPinRecoveryRedirectUriUseCase,
        checkIsValidPinUseCase,
        continuePinRecoveryUseCase,
        cancelPinRecoveryUseCase,
        moveToReadyStateUseCase,
        completePinRecoveryUseCase,
        continueFromDigiD: false,
      );
    },
    act: (bloc) => bloc.add(const RecoverPinContinuePinRecovery('mock_auth_url')),
    expect: () => [
      const RecoverPinVerifyingDigidAuthentication(),
      isA<RecoverPinDigidMismatch>(),
    ],
  );

  blocTest<RecoverPinBloc, RecoverPinState>(
    'should emit RecoverPinDigidLoginCancelled when an AuthorizationDeniedError is received',
    build: () {
      when(
        continuePinRecoveryUseCase.invoke(any),
      ).thenAnswer((_) async => const Result.error(AuthorizationDeniedError(sourceError: 'test')));
      when(cancelPinRecoveryUseCase.invoke()).thenAnswer((_) async => const Result<void>.success(null));
      return RecoverPinBloc(
        createPinRecoveryRedirectUriUseCase,
        checkIsValidPinUseCase,
        continuePinRecoveryUseCase,
        cancelPinRecoveryUseCase,
        moveToReadyStateUseCase,
        completePinRecoveryUseCase,
        continueFromDigiD: false,
      );
    },
    act: (bloc) => bloc.add(const RecoverPinContinuePinRecovery('mock_auth_url')),
    expect: () => [
      const RecoverPinVerifyingDigidAuthentication(),
      isA<RecoverPinDigidLoginCancelled>(),
    ],
  );
}

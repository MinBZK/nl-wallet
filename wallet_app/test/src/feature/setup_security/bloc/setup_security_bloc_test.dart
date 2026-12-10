import 'package:bloc_test/bloc_test.dart';
import 'package:mockito/mockito.dart';
import 'package:test/test.dart';
import 'package:wallet/src/domain/model/pin/pin_validation_error.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/model/result/result.dart';
import 'package:wallet/src/domain/usecase/biometrics/biometric_authentication_result.dart';
import 'package:wallet/src/domain/usecase/biometrics/get_available_biometrics_usecase.dart';
import 'package:wallet/src/feature/setup_security/bloc/setup_security_bloc.dart';
import 'package:wallet/src/wallet_constants.dart';

import '../../../mocks/wallet_mocks.dart';

void main() {
  late MockCheckIsValidPinUseCase checkIsValidPinUseCase;
  late MockCreateWalletUseCase createWalletUseCase;
  late MockGetAvailableBiometricsUseCase getAvailableBiometricsUseCase;
  late MockSetBiometricsUseCase setBiometricsUseCase;
  late MockRequestBiometricsUseCase requestBiometricsUseCase;

  setUp(() {
    checkIsValidPinUseCase = MockCheckIsValidPinUseCase();
    createWalletUseCase = MockCreateWalletUseCase();
    getAvailableBiometricsUseCase = MockGetAvailableBiometricsUseCase();
    setBiometricsUseCase = MockSetBiometricsUseCase();
    requestBiometricsUseCase = MockRequestBiometricsUseCase();
  });

  SetupSecurityBloc buildBloc() => SetupSecurityBloc(
    checkIsValidPinUseCase,
    createWalletUseCase,
    getAvailableBiometricsUseCase,
    setBiometricsUseCase,
    requestBiometricsUseCase,
  );

  blocTest(
    'ltc51 should have the initial state',
    build: buildBloc,
    verify: (bloc) {
      expect(bloc.state, const SetupSecuritySelectPinInProgress(0));
    },
  );

  blocTest(
    'ltc51 should transition states when choosing a valid pin',
    build: buildBloc,
    act: (bloc) => bloc.enterPin('999899'),
    expect: () => [
      const SetupSecuritySelectPinInProgress(1),
      const SetupSecuritySelectPinInProgress(2),
      const SetupSecuritySelectPinInProgress(3),
      const SetupSecuritySelectPinInProgress(4),
      const SetupSecuritySelectPinInProgress(5),
      const SetupSecurityPinConfirmationInProgress(0),
    ],
  );

  blocTest(
    'ltc51 should transition states when choosing an invalid pin',
    setUp: () {
      when(checkIsValidPinUseCase.invoke(any)).thenAnswer(
        (_) async => const Result.error(ValidatePinError(PinValidationError.tooFewUniqueDigits, sourceError: 'test')),
      );
    },
    build: buildBloc,
    act: (bloc) => bloc.enterPin('000000'),
    expect: () => [
      const SetupSecuritySelectPinInProgress(1),
      const SetupSecuritySelectPinInProgress(2),
      const SetupSecuritySelectPinInProgress(3),
      const SetupSecuritySelectPinInProgress(4),
      const SetupSecuritySelectPinInProgress(5),
      const SetupSecuritySelectPinFailed(reason: PinValidationError.tooFewUniqueDigits),
    ],
  );

  blocTest(
    'ltc51 should transition states when confirming a valid pin and the device does not support biometrics',
    setUp: () async {
      when(getAvailableBiometricsUseCase.invoke()).thenAnswer((_) async => Biometrics.none);
    },
    build: buildBloc,
    act: (bloc) {
      // Choose initial pin
      bloc.enterPin('000100');
      // Confirm pin
      bloc.enterPin('000100');
    },
    expect: () => [
      const SetupSecurityPinConfirmationInProgress(0),
      const SetupSecurityPinConfirmationInProgress(1),
      const SetupSecurityPinConfirmationInProgress(2),
      const SetupSecurityPinConfirmationInProgress(3),
      const SetupSecurityPinConfirmationInProgress(4),
      const SetupSecurityPinConfirmationInProgress(5),
      const SetupSecurityCreatingWallet(),
      const SetupSecurityCompleted(),
    ],
    skip: 5 /* skip initial pin state changes */,
  );

  blocTest(
    'ltc51 should transition states when incorrectly confirming a valid pin',
    build: buildBloc,
    act: (bloc) {
      // Choose initial pin
      bloc.enterPin('000100');
      // Confirm pin (incorrectly)
      bloc.enterPin('990109');
    },
    expect: () => [
      const SetupSecurityPinConfirmationInProgress(0),
      const SetupSecurityPinConfirmationInProgress(1),
      const SetupSecurityPinConfirmationInProgress(2),
      const SetupSecurityPinConfirmationInProgress(3),
      const SetupSecurityPinConfirmationInProgress(4),
      const SetupSecurityPinConfirmationInProgress(5),
      const SetupSecurityPinConfirmationFailed(retryAllowed: true),
    ],
    skip: 5 /* skip initial pin state changes */,
  );

  blocTest(
    'ltc51 should transition states when wallet creation fails with a network error',
    setUp: () {
      when(
        createWalletUseCase.invoke(any),
      ).thenAnswer((_) async => const Result.error(NetworkError(hasInternet: true, sourceError: 'test')));
    },
    build: buildBloc,
    act: (bloc) {
      // Choose initial pin
      bloc.enterPin('000100');
      // Confirm pin
      bloc.enterPin('000100');
    },
    expect: () => [
      const SetupSecurityCreatingWallet(),
      isA<SetupSecurityError>().having((e) => (e.error as NetworkError).hasInternet, 'hasInternet', true),
      isA<SetupSecuritySelectPinInProgress>(),
    ],
    skip: 11 /* skip pin setup */,
  );

  blocTest(
    'ltc51 should transition states when wallet creation fails with a generic error',
    setUp: () {
      when(
        createWalletUseCase.invoke(any),
      ).thenAnswer((_) async => const Result.error(GenericError('generic', sourceError: 'test')));
    },
    build: buildBloc,
    act: (bloc) {
      // Choose initial pin
      bloc.enterPin('000100');
      // Confirm pin
      bloc.enterPin('000100');
    },
    expect: () => [
      const SetupSecurityCreatingWallet(),
      isA<SetupSecurityError>(),
      isA<SetupSecuritySelectPinInProgress>(),
    ],
    skip: 11 /* skip pin setup */,
  );

  blocTest(
    'ltc51 should transition states when wallet creation fails due to missing key hardware',
    setUp: () {
      when(
        createWalletUseCase.invoke(any),
      ).thenAnswer((_) async => const Result.error(HardwareUnsupportedError(sourceError: 'test')));
    },
    build: buildBloc,
    act: (bloc) {
      // Choose initial pin
      bloc.enterPin('000100');
      // Confirm pin
      bloc.enterPin('000100');
    },
    expect: () => [
      const SetupSecurityCreatingWallet(),
      isA<SetupSecurityError>().having((it) => it.error, 'HardwareUnsupported', isA<HardwareUnsupportedError>()),
      isA<SetupSecuritySelectPinInProgress>(),
    ],
    skip: 11 /* skip pin setup */,
  );

  blocTest(
    'ltc51 should transition states when confirming a valid pin and the device supports biometrics',
    setUp: () async {
      when(getAvailableBiometricsUseCase.invoke()).thenAnswer((_) async => Biometrics.some);
    },
    build: buildBloc,
    act: (bloc) {
      // Choose initial pin
      bloc.enterPin('000100');
      // Confirm pin
      bloc.enterPin('000100');
    },
    expect: () => [
      const SetupSecurityCreatingWallet(),
      const SetupSecurityConfigureBiometrics(biometrics: Biometrics.some),
    ],
    skip: 11 /* skip pin & pin confirmation state changes */,
  );

  blocTest(
    'ltc51 should invoke the set biometrics usecase when enabling biometrics',
    setUp: () async {
      when(getAvailableBiometricsUseCase.invoke()).thenAnswer((_) async => Biometrics.some);
      when(
        requestBiometricsUseCase.invoke(),
      ).thenAnswer((_) async => const Result.success(BiometricAuthenticationResult.success));
      when(
        setBiometricsUseCase.invoke(
          enable: anyNamed('enable'),
        ),
      ).thenAnswer((_) async => const Result.success(null));
    },
    build: buildBloc,
    act: (bloc) async {
      // Choose initial pin
      bloc.enterPin('000100');
      // Confirm pin
      bloc.enterPin('000100');
      // Enable biometrics
      await pumpEventQueue();
      bloc.add(EnableBiometricsPressed());
    },
    expect: () => [
      const SetupSecurityCreatingWallet(),
      const SetupSecurityConfigureBiometrics(biometrics: Biometrics.some),
      const SetupSecurityCompleted(enabledBiometrics: Biometrics.some),
    ],
    verify: (bloc) => verify(setBiometricsUseCase.invoke(enable: true)).called(1),
    skip: 11 /* skip pin & pin confirmation state changes */,
  );

  for (final (result, expectedState) in [
    (
      BiometricAuthenticationResult.setupRequired,
      const SetupSecurityBiometricsSetupRequired(biometrics: Biometrics.face),
    ),
    (
      BiometricAuthenticationResult.lockedOut,
      const SetupSecurityBiometricsLockedOut(biometrics: Biometrics.face),
    ),
  ]) {
    blocTest(
      'ltc51 should not enable biometrics when biometric authentication results in ${result.name}',
      setUp: () async {
        when(getAvailableBiometricsUseCase.invoke()).thenAnswer((_) async => Biometrics.face);
        when(requestBiometricsUseCase.invoke()).thenAnswer((_) async => Result.success(result));
      },
      build: buildBloc,
      act: (bloc) async {
        bloc.enterPin('000100');
        bloc.enterPin('000100');
        await pumpEventQueue();
        bloc.add(EnableBiometricsPressed());
      },
      expect: () => [
        const SetupSecurityCreatingWallet(),
        const SetupSecurityConfigureBiometrics(biometrics: Biometrics.face),
        expectedState,
        const SetupSecurityConfigureBiometrics(biometrics: Biometrics.face),
      ],
      verify: (bloc) => verifyZeroInteractions(setBiometricsUseCase),
      skip: 11 /* skip pin & pin confirmation state changes */,
    );
  }

  blocTest(
    'ltc51 should not invoke the set biometrics usecase when skipping biometric setup',
    setUp: () async {
      when(getAvailableBiometricsUseCase.invoke()).thenAnswer((_) async => Biometrics.some);
    },
    build: buildBloc,
    act: (bloc) async {
      // Choose initial pin
      bloc.enterPin('000100');
      // Confirm pin
      bloc.enterPin('000100');
      // Skip biometric setup
      await pumpEventQueue();
      bloc.add(SkipBiometricsPressed());
    },
    expect: () => [
      const SetupSecurityCreatingWallet(),
      const SetupSecurityConfigureBiometrics(biometrics: Biometrics.some),
      const SetupSecurityCompleted(),
    ],
    verify: (bloc) => verifyZeroInteractions(setBiometricsUseCase),
    skip: 11 /* skip pin & pin confirmation state changes */,
  );
}

extension _SetupSecurityBlocExtensions on SetupSecurityBloc {
  void enterPin(String pin) {
    assert(pin.length == kPinDigits, 'Invalid pin');
    pin.split('').map(int.parse).forEach((digit) {
      add(PinDigitPressed(digit));
    });
  }
}

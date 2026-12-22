import 'package:bloc_test/bloc_test.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/model/result/application_error.dart';
import 'package:wallet/src/domain/model/result/result.dart';
import 'package:wallet/src/domain/usecase/biometrics/biometric_authentication_result.dart';
import 'package:wallet/src/domain/usecase/biometrics/get_enrolled_biometrics_usecase.dart';
import 'package:wallet/src/domain/usecase/biometrics/get_supported_biometrics_usecase.dart';
import 'package:wallet/src/domain/usecase/biometrics/is_biometric_login_enabled_usecase.dart';
import 'package:wallet/src/domain/usecase/biometrics/request_biometrics_usecase.dart';
import 'package:wallet/src/domain/usecase/biometrics/set_biometrics_usecase.dart';
import 'package:wallet/src/feature/biometric_settings/bloc/biometric_settings_bloc.dart';

import '../../../mocks/wallet_mocks.mocks.dart';

void main() {
  late GetSupportedBiometricsUseCase getSupportedBiometricsUseCase;
  late GetEnrolledBiometricsUseCase getEnrolledBiometricsUseCase;
  late SetBiometricsUseCase setBiometricsUseCase;
  late IsBiometricLoginEnabledUseCase isBiometricLoginEnabledUseCase;
  late RequestBiometricsUseCase requestBiometricsUsecase;

  setUp(() {
    getSupportedBiometricsUseCase = MockGetSupportedBiometricsUseCase();
    getEnrolledBiometricsUseCase = MockGetEnrolledBiometricsUseCase();
    setBiometricsUseCase = MockSetBiometricsUseCase();
    isBiometricLoginEnabledUseCase = MockIsBiometricLoginEnabledUseCase();
    requestBiometricsUsecase = MockRequestBiometricsUseCase();
  });

  blocTest(
    'should have the initial state',
    build: () => BiometricSettingsBloc(
      getSupportedBiometricsUseCase,
      getEnrolledBiometricsUseCase,
      setBiometricsUseCase,
      isBiometricLoginEnabledUseCase,
      requestBiometricsUsecase,
    ),
    verify: (bloc) => expect(bloc.state, BiometricSettingsInitial()),
  );

  blocTest(
    'should emit the BiometricSettingsLoaded state',
    build: () => BiometricSettingsBloc(
      getSupportedBiometricsUseCase,
      getEnrolledBiometricsUseCase,
      setBiometricsUseCase,
      isBiometricLoginEnabledUseCase,
      requestBiometricsUsecase,
    ),
    act: (bloc) => bloc.add(const BiometricLoadTriggered()),
    expect: () => [const BiometricSettingsLoaded(biometricLoginEnabled: false)],
  );

  blocTest(
    'should emit BiometricSettingsError when supported biometrics cant be fetched',
    setUp: () {
      when(getSupportedBiometricsUseCase.invoke()).thenAnswer(
        (_) async => throw GenericError(
          'rawMessage',
          sourceError: Exception(),
        ),
      );
    },
    build: () => BiometricSettingsBloc(
      getSupportedBiometricsUseCase,
      getEnrolledBiometricsUseCase,
      setBiometricsUseCase,
      isBiometricLoginEnabledUseCase,
      requestBiometricsUsecase,
    ),
    act: (bloc) => bloc.add(const BiometricLoadTriggered()),
    expect: () => [const BiometricSettingsError()],
  );

  blocTest(
    'should emit the BiometricSettingsConfirmPin state when the user enables biometrics',
    setUp: () {
      when(isBiometricLoginEnabledUseCase.invoke()).thenAnswer((_) async => false);
      when(requestBiometricsUsecase.invoke()).thenAnswer(
        (_) async => const Result.success(BiometricAuthenticationResult.success),
      );
    },
    build: () => BiometricSettingsBloc(
      getSupportedBiometricsUseCase,
      getEnrolledBiometricsUseCase,
      setBiometricsUseCase,
      isBiometricLoginEnabledUseCase,
      requestBiometricsUsecase,
    ),
    act: (bloc) async {
      bloc.add(const BiometricLoadTriggered());
      await pumpEventQueue();
      bloc.add(const BiometricUnlockToggled());
      await pumpEventQueue();
    },
    expect: () => [
      const BiometricSettingsLoaded(biometricLoginEnabled: false),
      const BiometricSettingsLoaded(biometricLoginEnabled: true /* we update the ui immediately */),
      const BiometricSettingsConfirmPin(),
    ],
  );

  blocTest(
    'should keep biometrics enabled after successful confirmation with pin',
    setUp: () {
      bool biometricsEnabled = false;
      when(isBiometricLoginEnabledUseCase.invoke()).thenAnswer((_) async => biometricsEnabled);
      when(setBiometricsUseCase.invoke(enable: true)).thenAnswer((_) async {
        biometricsEnabled = true;
        return const Result.success(null);
      });
      when(requestBiometricsUsecase.invoke()).thenAnswer(
        (_) async => const Result.success(BiometricAuthenticationResult.success),
      );
    },
    build: () => BiometricSettingsBloc(
      getSupportedBiometricsUseCase,
      getEnrolledBiometricsUseCase,
      setBiometricsUseCase,
      isBiometricLoginEnabledUseCase,
      requestBiometricsUsecase,
    ),
    act: (bloc) async {
      bloc.add(const BiometricLoadTriggered());
      await pumpEventQueue();
      bloc.add(const BiometricUnlockToggled());
      await pumpEventQueue();
      bloc.add(const BiometricUnlockEnabledWithPin());
      await pumpEventQueue();
      bloc.add(const BiometricLoadTriggered()); // Reload and make sure update came through
    },
    expect: () => [
      const BiometricSettingsLoaded(biometricLoginEnabled: false),
      const BiometricSettingsLoaded(biometricLoginEnabled: true /* we update the ui immediately */),
      const BiometricSettingsConfirmPin(),
      const BiometricSettingsEnabled(),
      const BiometricSettingsLoaded(biometricLoginEnabled: true /* successful confirm so enabled stays true */),
    ],
    verify: (bloc) {
      // Verify biometrics are being enabled
      verify(setBiometricsUseCase.invoke(enable: true)).called(1);
    },
  );

  blocTest(
    'should fall back to disabled biometrics after unsuccessful confirmation with pin',
    setUp: () {
      when(isBiometricLoginEnabledUseCase.invoke()).thenAnswer((_) async => false);
      when(requestBiometricsUsecase.invoke()).thenAnswer(
        (_) async => const Result.success(BiometricAuthenticationResult.success),
      );
    },
    build: () => BiometricSettingsBloc(
      getSupportedBiometricsUseCase,
      getEnrolledBiometricsUseCase,
      setBiometricsUseCase,
      isBiometricLoginEnabledUseCase,
      requestBiometricsUsecase,
    ),
    act: (bloc) async {
      bloc.add(const BiometricLoadTriggered()); // Initial load
      await pumpEventQueue();
      bloc.add(const BiometricUnlockToggled()); // Enable toggle
      await pumpEventQueue();
      bloc.add(const BiometricLoadTriggered()); // Reload after (here unsuccessful) pin confirmation
    },
    expect: () => [
      const BiometricSettingsLoaded(biometricLoginEnabled: false),
      const BiometricSettingsLoaded(biometricLoginEnabled: true /* we update the ui immediately */),
      const BiometricSettingsConfirmPin(),
      const BiometricSettingsLoaded(
        biometricLoginEnabled: false /* unsuccessful confirm so enabled goes back to false */,
      ),
    ],
  );

  blocTest(
    'should disable biometrics without entering pin',
    setUp: () {
      when(isBiometricLoginEnabledUseCase.invoke()).thenAnswer((_) async => true);
      when(requestBiometricsUsecase.invoke()).thenAnswer(
        (_) async => const Result.success(BiometricAuthenticationResult.success),
      );
    },
    build: () => BiometricSettingsBloc(
      getSupportedBiometricsUseCase,
      getEnrolledBiometricsUseCase,
      setBiometricsUseCase,
      isBiometricLoginEnabledUseCase,
      requestBiometricsUsecase,
    ),
    act: (bloc) async {
      bloc.add(const BiometricLoadTriggered());
      await pumpEventQueue();
      bloc.add(const BiometricUnlockToggled());
      await pumpEventQueue();
    },
    expect: () => [
      const BiometricSettingsLoaded(biometricLoginEnabled: true),
      const BiometricSettingsLoaded(biometricLoginEnabled: false),
    ],
    verify: (bloc) {
      verify(setBiometricsUseCase.invoke(enable: false)).called(1);
    },
  );

  blocTest(
    'should emit the locked out state',
    setUp: () {
      when(isBiometricLoginEnabledUseCase.invoke()).thenAnswer((_) async => false);
      when(requestBiometricsUsecase.invoke()).thenAnswer(
        (_) async => const Result.success(BiometricAuthenticationResult.lockedOut),
      );
    },
    build: () => BiometricSettingsBloc(
      getSupportedBiometricsUseCase,
      getEnrolledBiometricsUseCase,
      setBiometricsUseCase,
      isBiometricLoginEnabledUseCase,
      requestBiometricsUsecase,
    ),
    act: (bloc) async {
      bloc.add(const BiometricLoadTriggered());
      await pumpEventQueue();
      bloc.add(const BiometricUnlockToggled());
      await pumpEventQueue();
    },
    expect: () => [
      const BiometricSettingsLoaded(biometricLoginEnabled: false),
      const BiometricSettingsLoaded(biometricLoginEnabled: true /* eager enable */),
      const BiometricSettingsLockedOut(),
      const BiometricSettingsLoaded(biometricLoginEnabled: false /* fall back to truth */),
    ],
  );

  blocTest(
    'should emit the setupRequired state when locked out',
    setUp: () {
      when(isBiometricLoginEnabledUseCase.invoke()).thenAnswer((_) async => false);
      when(requestBiometricsUsecase.invoke()).thenAnswer(
        (_) async => const Result.success(BiometricAuthenticationResult.setupRequired),
      );
    },
    build: () => BiometricSettingsBloc(
      getSupportedBiometricsUseCase,
      getEnrolledBiometricsUseCase,
      setBiometricsUseCase,
      isBiometricLoginEnabledUseCase,
      requestBiometricsUsecase,
    ),
    act: (bloc) async {
      bloc.add(const BiometricLoadTriggered());
      await pumpEventQueue();
      bloc.add(const BiometricUnlockToggled());
      await pumpEventQueue();
    },
    expect: () => [
      const BiometricSettingsLoaded(biometricLoginEnabled: false),
      const BiometricSettingsLoaded(biometricLoginEnabled: true /* eager enable */),
      const BiometricSettingsSetupRequired(),
      const BiometricSettingsLoaded(biometricLoginEnabled: false /* fall back to truth */),
    ],
  );

  blocTest(
    'should emit enable failed when biometrics are no longer available after confirmation with pin',
    setUp: () {
      when(getEnrolledBiometricsUseCase.invoke()).thenAnswer((_) async => Biometrics.none);
    },
    build: () => BiometricSettingsBloc(
      getSupportedBiometricsUseCase,
      getEnrolledBiometricsUseCase,
      setBiometricsUseCase,
      isBiometricLoginEnabledUseCase,
      requestBiometricsUsecase,
    ),
    act: (bloc) => bloc.add(const BiometricUnlockEnabledWithPin()),
    expect: () => [
      isA<BiometricSettingsEnableFailed>().having((it) => it.error, 'error', isA<GenericError>()),
      const BiometricSettingsLoaded(biometricLoginEnabled: false),
    ],
    verify: (bloc) {
      verifyNever(setBiometricsUseCase.invoke(enable: true));
    },
  );

  blocTest(
    'should emit enable failed when enabling biometrics fails after confirmation with pin',
    setUp: () {
      when(getEnrolledBiometricsUseCase.invoke()).thenAnswer((_) async => Biometrics.fingerprint);
      when(setBiometricsUseCase.invoke(enable: true)).thenAnswer(
        (_) async => const Result.error(GenericError('failed', sourceError: 'test')),
      );
    },
    build: () => BiometricSettingsBloc(
      getSupportedBiometricsUseCase,
      getEnrolledBiometricsUseCase,
      setBiometricsUseCase,
      isBiometricLoginEnabledUseCase,
      requestBiometricsUsecase,
    ),
    act: (bloc) => bloc.add(const BiometricUnlockEnabledWithPin()),
    expect: () => [
      const BiometricSettingsEnableFailed(error: GenericError('failed', sourceError: 'test')),
      const BiometricSettingsLoaded(biometricLoginEnabled: false),
    ],
  );
}

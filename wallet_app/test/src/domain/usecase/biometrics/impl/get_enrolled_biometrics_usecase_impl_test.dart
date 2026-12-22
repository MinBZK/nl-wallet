import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:local_auth/local_auth.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/usecase/biometrics/get_enrolled_biometrics_usecase.dart';
import 'package:wallet/src/domain/usecase/biometrics/impl/get_enrolled_biometrics_usecase_impl.dart';

import '../../../../mocks/wallet_mocks.mocks.dart';

void main() {
  test('should return face on Android when strong & face type biometrics is enrolled', () async {
    final mockLocalAuthentication = MockLocalAuthentication();
    when(
      mockLocalAuthentication.getAvailableBiometrics(),
    ).thenAnswer((_) async => [BiometricType.strong, BiometricType.face]);
    final usecase = GetEnrolledBiometricsUseCaseImpl(
      mockLocalAuthentication,
      TargetPlatform.android,
    );
    final result = await usecase.invoke();

    expect(result, Biometrics.face);
  });

  test('should return finger on Android when strong & finger type biometrics is enrolled', () async {
    final mockLocalAuthentication = MockLocalAuthentication();
    when(
      mockLocalAuthentication.getAvailableBiometrics(),
    ).thenAnswer((_) async => [BiometricType.strong, BiometricType.fingerprint]);
    final usecase = GetEnrolledBiometricsUseCaseImpl(
      mockLocalAuthentication,
      TargetPlatform.android,
    );
    final result = await usecase.invoke();

    expect(result, Biometrics.fingerprint);
  });

  test('should return some on Android when all biometric types are enrolled', () async {
    final mockLocalAuthentication = MockLocalAuthentication();
    when(mockLocalAuthentication.getAvailableBiometrics()).thenAnswer((_) async => BiometricType.values);
    final usecase = GetEnrolledBiometricsUseCaseImpl(
      mockLocalAuthentication,
      TargetPlatform.android,
    );
    final result = await usecase.invoke();

    expect(result, Biometrics.some);
  });

  test('should return none on Android when strong type biometrics are not enrolled', () async {
    final mockLocalAuthentication = MockLocalAuthentication();
    when(mockLocalAuthentication.getAvailableBiometrics()).thenAnswer(
      (_) async => [
        BiometricType.face,
        BiometricType.fingerprint,
        BiometricType.iris,
        BiometricType.weak,
      ],
    );
    final usecase = GetEnrolledBiometricsUseCaseImpl(
      mockLocalAuthentication,
      TargetPlatform.android,
    );

    final result = await usecase.invoke();

    expect(result, Biometrics.none);
  });

  test('should return none on Android when no biometrics are enrolled', () async {
    final mockLocalAuthentication = MockLocalAuthentication();
    when(mockLocalAuthentication.getAvailableBiometrics()).thenAnswer((_) async => []);
    final usecase = GetEnrolledBiometricsUseCaseImpl(
      mockLocalAuthentication,
      TargetPlatform.android,
    );

    final result = await usecase.invoke();

    expect(result, Biometrics.none);
  });

  test('should return some on Android when only strong biometrics are enrolled', () async {
    final mockLocalAuthentication = MockLocalAuthentication();
    when(mockLocalAuthentication.getAvailableBiometrics()).thenAnswer((_) async => [BiometricType.strong]);
    final usecase = GetEnrolledBiometricsUseCaseImpl(
      mockLocalAuthentication,
      TargetPlatform.android,
    );

    final result = await usecase.invoke();

    expect(result, Biometrics.some);
  });

  test('should return face on iOS when face type biometrics is enrolled', () async {
    final mockLocalAuthentication = MockLocalAuthentication();
    when(mockLocalAuthentication.getAvailableBiometrics()).thenAnswer((_) async => [BiometricType.face]);
    final usecase = GetEnrolledBiometricsUseCaseImpl(
      mockLocalAuthentication,
      TargetPlatform.iOS,
    );
    final result = await usecase.invoke();

    expect(result, Biometrics.face);
  });

  test('should return finger on iOS when fingerprint type biometrics is enrolled', () async {
    final mockLocalAuthentication = MockLocalAuthentication();
    when(mockLocalAuthentication.getAvailableBiometrics()).thenAnswer((_) async => [BiometricType.fingerprint]);
    final usecase = GetEnrolledBiometricsUseCaseImpl(
      mockLocalAuthentication,
      TargetPlatform.iOS,
    );
    final result = await usecase.invoke();

    expect(result, Biometrics.fingerprint);
  });

  test('should return some on iOS when all biometric types are enrolled', () async {
    final mockLocalAuthentication = MockLocalAuthentication();
    when(mockLocalAuthentication.getAvailableBiometrics()).thenAnswer((_) async => BiometricType.values);
    final usecase = GetEnrolledBiometricsUseCaseImpl(
      mockLocalAuthentication,
      TargetPlatform.iOS,
    );
    final result = await usecase.invoke();

    expect(result, Biometrics.some);
  });

  test('should return some on iOS when only face and finger biometric types are enrolled', () async {
    final mockLocalAuthentication = MockLocalAuthentication();
    when(
      mockLocalAuthentication.getAvailableBiometrics(),
    ).thenAnswer((_) async => [BiometricType.face, BiometricType.fingerprint]);
    final usecase = GetEnrolledBiometricsUseCaseImpl(
      mockLocalAuthentication,
      TargetPlatform.iOS,
    );
    final result = await usecase.invoke();

    expect(result, Biometrics.some);
  });

  test('should return none on iOS when no biometrics are enrolled', () async {
    final mockLocalAuthentication = MockLocalAuthentication();
    when(mockLocalAuthentication.getAvailableBiometrics()).thenAnswer((_) async => []);
    final usecase = GetEnrolledBiometricsUseCaseImpl(
      mockLocalAuthentication,
      TargetPlatform.iOS,
    );

    final result = await usecase.invoke();

    expect(result, Biometrics.none);
  });
}

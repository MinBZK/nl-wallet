import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:local_auth/local_auth.dart';
import 'package:mockito/mockito.dart';
import 'package:wallet/src/domain/usecase/biometrics/get_supported_biometrics_usecase.dart';
import 'package:wallet/src/domain/usecase/biometrics/impl/get_supported_biometrics_usecase_impl.dart';

import '../../../../mocks/wallet_mocks.mocks.dart';

void main() {
  late MockLocalAuthentication mockLocalAuthentication;

  setUp(() {
    mockLocalAuthentication = MockLocalAuthentication();
    when(mockLocalAuthentication.canCheckBiometrics).thenAnswer((_) async => true);
  });

  Future<Biometrics> invoke(TargetPlatform platform, List<BiometricType> enrolled) {
    when(mockLocalAuthentication.getAvailableBiometrics()).thenAnswer((_) async => enrolled);
    return GetSupportedBiometricsUseCaseImpl(mockLocalAuthentication, platform).invoke();
  }

  test('should return none when biometrics can not be checked', () async {
    when(mockLocalAuthentication.canCheckBiometrics).thenAnswer((_) async => false);

    expect(await invoke(TargetPlatform.android, [BiometricType.strong]), Biometrics.none);
  });

  test('should return none on Android when only weak biometrics are enrolled', () async {
    expect(await invoke(TargetPlatform.android, [BiometricType.weak]), Biometrics.none);
  });

  test('should return some on Android when strong biometrics are enrolled', () async {
    expect(await invoke(TargetPlatform.android, [BiometricType.weak, BiometricType.strong]), Biometrics.some);
  });

  test('should return some on Android when biometrics are supported but not enrolled', () async {
    expect(await invoke(TargetPlatform.android, []), Biometrics.some);
  });

  test('should return face on iOS when face biometrics are enrolled', () async {
    expect(await invoke(TargetPlatform.iOS, [BiometricType.face]), Biometrics.face);
  });

  test('should return fingerprint on iOS when fingerprint biometrics are enrolled', () async {
    expect(await invoke(TargetPlatform.iOS, [BiometricType.fingerprint]), Biometrics.fingerprint);
  });

  test('should return some on iOS when face and fingerprint biometrics are enrolled', () async {
    expect(await invoke(TargetPlatform.iOS, [BiometricType.face, BiometricType.fingerprint]), Biometrics.some);
  });

  test('should return some on iOS when biometrics are supported but not enrolled', () async {
    expect(await invoke(TargetPlatform.iOS, []), Biometrics.some);
  });

  test('should return none when resolving biometrics throws', () async {
    when(mockLocalAuthentication.getAvailableBiometrics()).thenThrow(Exception('failure'));

    final result = await GetSupportedBiometricsUseCaseImpl(mockLocalAuthentication, TargetPlatform.android).invoke();

    expect(result, Biometrics.none);
  });
}

import 'package:fimber/fimber.dart';
import 'package:flutter/foundation.dart';
import 'package:local_auth/local_auth.dart';

import '../../../../util/extension/biometric_type_extension.dart';
import '../get_enrolled_biometrics_usecase.dart';

/// Docs: [GetEnrolledBiometricsUseCase]
class GetEnrolledBiometricsUseCaseImpl extends GetEnrolledBiometricsUseCase {
  final LocalAuthentication _localAuthentication;
  final TargetPlatform _platform;

  GetEnrolledBiometricsUseCaseImpl(this._localAuthentication, this._platform);

  @override
  Future<Biometrics> invoke() async {
    try {
      final List<BiometricType> enrolledBiometricTypes = await _localAuthentication.getAvailableBiometrics();
      Fimber.d('Enrolled biometrics: $enrolledBiometricTypes');
      return enrolledBiometricTypes.toBiometrics(targetPlatform: _platform);
    } catch (ex) {
      Fimber.e('Could not resolve enrolled biometric types, falling back to Biometrics.none', ex: ex);
      return Biometrics.none;
    }
  }
}

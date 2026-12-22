import 'package:fimber/fimber.dart';
import 'package:flutter/foundation.dart';
import 'package:local_auth/local_auth.dart';

import '../../../../util/extension/biometric_type_extension.dart';
import '../get_supported_biometrics_usecase.dart';

/// Docs: [GetSupportedBiometricsUseCase]
class GetSupportedBiometricsUseCaseImpl extends GetSupportedBiometricsUseCase {
  final LocalAuthentication _localAuthentication;
  final TargetPlatform _platform;

  GetSupportedBiometricsUseCaseImpl(this._localAuthentication, this._platform);

  @override
  Future<Biometrics> invoke() async {
    try {
      final canCheckBiometrics = await _localAuthentication.canCheckBiometrics;
      if (!canCheckBiometrics) return Biometrics.none;

      // Try to resolve more specific info, though this list can be empty when biometrics are not yet enrolled.
      final List<BiometricType> enrolledBiometrics = await _localAuthentication.getAvailableBiometrics();
      // Default to generic 'some' when [canCheckBiometrics] is true but no biometrics are enrolled yet.
      if (enrolledBiometrics.isEmpty) return Biometrics.some;
      return enrolledBiometrics.toBiometrics(targetPlatform: _platform);
    } catch (ex) {
      Fimber.e('Could not resolve supported biometric types, falling back to Biometrics.none', ex: ex);
      return Biometrics.none;
    }
  }
}

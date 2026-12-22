import '../wallet_usecase.dart';
import 'biometrics.dart';

export 'biometrics.dart';

/// Check if the device supports (secure) biometrics and if they are enrolled by the user.
/// If so, it reports which variant (face/finger) is enrolled, falling back to 'some' if these
/// details are unavailable.
/// If you only want to check if the device supports biometrics and don't care whether they
/// are enrolled, see [GetSupportedBiometricsUseCase].
abstract class GetEnrolledBiometricsUseCase extends WalletUseCase {
  Future<Biometrics> invoke();
}

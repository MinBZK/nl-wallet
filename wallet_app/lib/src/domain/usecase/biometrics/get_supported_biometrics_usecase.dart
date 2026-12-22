import '../wallet_usecase.dart';
import 'get_enrolled_biometrics_usecase.dart';

export 'biometrics.dart';

/// Get the biometrics that are supported by the device, this does not mean they are enrolled.
/// For enrolled biometrics rely on [GetEnrolledBiometricsUseCase].
/// On Android, a device with only weak biometrics enrolled reports [Biometrics.none], as the app only accepts strong biometrics.
abstract class GetSupportedBiometricsUseCase extends WalletUseCase {
  Future<Biometrics> invoke();
}

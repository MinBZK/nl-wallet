import '../../model/result/result.dart';
import '../wallet_usecase.dart';

/// Whether the user opted in to test the wallet transfer flow from the demo settings.
abstract class IsDemoTransferEnabledUseCase extends WalletUseCase {
  Future<Result<bool>> invoke();
}

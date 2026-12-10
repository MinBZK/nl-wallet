import '../../model/result/result.dart';
import '../wallet_usecase.dart';

/// Opts in to (or out of) testing the wallet transfer flow in the demo version of the app.
abstract class SetDemoTransferEnabledUseCase extends WalletUseCase {
  Future<Result<void>> invoke({required bool enabled});
}

import '../../model/organization.dart';
import '../../model/result/result.dart';
import '../wallet_usecase.dart';

abstract class ContinueIssuanceUseCase extends WalletUseCase {
  /// Continues the issuance after the user authenticated with the issuer, returns the issuer.
  Future<Result<Organization>> invoke(String uri);
}

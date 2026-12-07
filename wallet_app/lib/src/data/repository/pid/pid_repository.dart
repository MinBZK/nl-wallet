import '../../../domain/model/attribute/attribute.dart';

abstract class PidRepository {
  Future<String> getPidIssuanceUrl();

  Future<String> getPidRenewalUrl();

  /// Continue the pid issuance after the user authenticated with DigiD. The pid is then requested with
  /// [issuePidForReview].
  Future<void> continuePidIssuance(String uri);

  /// Requests the pid, returns its attributes for review.
  /// The pid is not added to the wallet until [commitIssuedPid] is called.
  Future<List<DataAttribute>> issuePidForReview(String pin);

  /// Adds the pid returned by [issuePidForReview] to the wallet.
  Future<TransferState> commitIssuedPid(String pin);
}

/// Indicator on whether the user has the option to transfer a previous wallet to this device
enum TransferState { available, unavailable }

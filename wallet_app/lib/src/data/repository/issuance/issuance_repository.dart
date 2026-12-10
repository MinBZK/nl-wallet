import '../../../domain/model/card/wallet_card.dart';
import '../../../domain/model/issuance/start_issuance_result.dart';
import '../../../domain/model/organization.dart';

export '../../../domain/model/disclosure/start_disclosure_result.dart';

abstract class IssuanceRepository {
  Future<StartIssuanceResult> startIssuance(String disclosureUri, {required bool isQrCode});

  Future<StartIssuanceResult> startIssuanceFromOffer(String disclosureUri, {required bool isQrCode});

  /// Discloses the selected attributes, returns the cards that were issued based on them for review. An empty list
  /// means the issuer has no cards to offer. The cards are not added to the wallet until [commitIssuedCards] is called.
  Future<List<WalletCard>> discloseForIssuance(String pin, List<int> selectedIndices);

  /// Continues the issuance after the user authenticated with the issuer, returns the issuer.
  Future<Organization> continueIssuance(String uri);

  /// Requests the cards from the issuer, returns them for review.
  /// The cards are not added to the wallet until [commitIssuedCards] is called.
  Future<List<WalletCard>> issueCardsForReview(String pin);

  /// Adds the cards returned by [issueCardsForReview] to the wallet.
  Future<void> commitIssuedCards();
}

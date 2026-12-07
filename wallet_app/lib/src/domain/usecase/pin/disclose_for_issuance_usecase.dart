import '../../model/card/wallet_card.dart';
import '../issuance/commit_issued_cards_usecase.dart';
import 'check_pin_usecase.dart';

export 'check_pin_usecase.dart';

/// Accept a 'disclosure based issuance' request, returns the cards that were issued based on this request for review.
/// An empty list means the issuer has no cards to offer. The cards are added to the wallet with
/// [CommitIssuedCardsUseCase].
abstract class DiscloseForIssuanceUseCase extends CheckPinUseCase {
  @override
  Future<Result<List<WalletCard>>> invoke(String pin);
}

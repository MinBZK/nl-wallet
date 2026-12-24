import '../../../domain/model/card/wallet_card.dart';

abstract class WalletCardRepository {
  Stream<List<WalletCard>> observeWalletCards({bool filterDuplicatePids = true});

  Future<List<WalletCard>> readAll({bool filterDuplicatePids = true});

  Future<WalletCard> read(String attestationId);

  Future<void> delete(String pin, String attestationId);
}

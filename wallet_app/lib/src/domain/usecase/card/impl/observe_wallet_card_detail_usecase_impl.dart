import 'package:collection/collection.dart';
import 'package:rxdart/rxdart.dart';

import '../../../../data/repository/card/wallet_card_repository.dart';
import '../../../../data/repository/configuration/configuration_repository.dart';
import '../../../../data/repository/event/wallet_event_repository.dart';
import '../../../../data/repository/wallet/wallet_repository.dart';
import '../../../model/card/wallet_card.dart';
import '../../../model/event/wallet_event.dart';
import '../../../model/result/application_error.dart';
import '../../../model/wallet_card_detail.dart';
import '../../wallet_usecase.dart';
import '../observe_wallet_card_detail_usecase.dart';

class ObserveWalletCardDetailUseCaseImpl extends ObserveWalletCardDetailUseCase {
  final WalletCardRepository _walletCardRepository;
  final WalletEventRepository _walletEventRepository;
  final WalletRepository _walletRepository;
  final ConfigurationRepository _configurationRepository;

  ObserveWalletCardDetailUseCaseImpl(
    this._walletCardRepository,
    this._walletEventRepository,
    this._walletRepository,
    this._configurationRepository,
  );

  @override
  Stream<WalletCardDetail> invoke(String cardId) {
    // Card updates also arrive while the wallet is locked (e.g. from the background revocation check), but core
    // rejects history reads then with a state error, which ends up on the invariant error screen. Re-subscribing
    // on unlock replays the latest cards, so the details are refreshed right away.
    return _walletRepository.isLockedStream
        .distinct()
        .switchMap((locked) => locked ? const Stream<WalletCardDetail>.empty() : _observeWalletCardDetail(cardId))
        .handleAppError('Error while observing card details');
  }

  Stream<WalletCardDetail> _observeWalletCardDetail(String cardId) {
    return _walletCardRepository
        .observeWalletCards()
        .map((cards) => cards.firstWhereOrNull((card) => card.attestationId == cardId))
        .whereNotNull()
        .asyncMap(_getWalletCardDetail);
  }

  Future<WalletCardDetail> _getWalletCardDetail(WalletCard card) async {
    if (!card.isPersisted) {
      throw GenericError(
        'Unknown card. cardId: ${card.attestationId}',
        sourceError: UnsupportedError('Details can only be fetched for persisted cards'),
      );
    }
    final attestationIds = await _resolveAttestationIds(card);
    final disclosureEvents = await Future.wait(
      attestationIds.map((id) => _walletEventRepository.readMostRecentDisclosureEvent(id, EventStatus.success)),
    );
    final issuanceEvents = await Future.wait(
      attestationIds.map((id) => _walletEventRepository.readMostRecentIssuanceEvent(id, EventStatus.success)),
    );
    return WalletCardDetail(
      card: card,
      mostRecentSuccessfulDisclosure: maxBy(disclosureEvents.nonNulls, (event) => event.dateTime),
      mostRecentIssuance: maxBy(issuanceEvents.nonNulls, (event) => event.dateTime),
    );
  }

  /// Resolves the ids of all attestations represented by [card]. The PID can be stored in multiple formats, of which
  /// only one is shown to the user. Since events are linked to the format that was actually used, check them all.
  Future<List<String>> _resolveAttestationIds(WalletCard card) async {
    final config = await _configurationRepository.observeAppConfiguration.first;
    final pidAttestationTypes = config.pidAttestationTypes;
    if (!pidAttestationTypes.contains(card.attestationType)) return [card.attestationId!];

    final allCards = await _walletCardRepository.readAll(filterDuplicatePids: false);
    final pidCards = allCards.where((it) => pidAttestationTypes.contains(it.attestationType));
    return pidCards.map((it) => it.attestationId).nonNulls.toList();
  }
}

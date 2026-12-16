import 'package:fimber/fimber.dart';
import 'package:wallet_core/core.dart' as core;

import '../../../../domain/model/attribute/attribute.dart';
import '../../../../domain/model/card/wallet_card.dart';
import '../../../../domain/model/disclosure/disclose_card_request.dart';
import '../../../../domain/model/disclosure/disclosure_session_type.dart';
import '../../../../domain/model/issuance/start_issuance_result.dart';
import '../../../../domain/model/organization.dart';
import '../../../../util/mapper/mapper.dart';
import '../../../../wallet_core/typed/typed_wallet_core.dart';
import '../../../store/active_locale_provider.dart';
import '../issuance_repository.dart';

class CoreIssuanceRepository implements IssuanceRepository {
  final TypedWalletCore _walletCore;

  final Mapper<core.AttestationPresentation, WalletCard> _attestationMapper;
  final Mapper<core.MissingAttribute, MissingAttribute> _missingAttributeMapper;
  final Mapper<core.Organization, Organization> _relyingPartyMapper;
  final Mapper<List<core.LocalizedString>, LocalizedText> _localizedStringMapper;
  final Mapper<core.DisclosureSessionType, DisclosureSessionType> _disclosureSessionTypeMapper;
  final ActiveLocaleProvider _activeLocaleProvider;

  CoreIssuanceRepository(
    this._walletCore,
    this._attestationMapper,
    this._relyingPartyMapper,
    this._missingAttributeMapper,
    this._localizedStringMapper,
    this._disclosureSessionTypeMapper,
    this._activeLocaleProvider,
  );

  String get _uiLanguage => _activeLocaleProvider.activeLocale.languageCode;

  @override
  Future<StartIssuanceResult> startIssuance(String issuanceUri, {bool isQrCode = false}) async {
    // The first step of disclosure based issuance is identical to normal disclosure
    Fimber.d('Starting disclosure based issuance with uri: $issuanceUri. isQrCode: $isQrCode');
    final result = await _walletCore.startDisclosure(issuanceUri, isQrCode: isQrCode);
    switch (result) {
      case core.StartDisclosureResult_Request():
        final List<DiscloseCardRequest> requests = result.disclosureOptions
            .map((it) => DiscloseCardRequest(candidates: _attestationMapper.mapList(it.field0)))
            .toList();
        final relyingParty = _relyingPartyMapper.map(result.relyingParty);
        return StartIssuanceReadyToDisclose(
          relyingParty: relyingParty,
          requestPurpose: _localizedStringMapper.map(result.requestPurpose),
          sessionType: _disclosureSessionTypeMapper.map(result.sessionType),
          cardRequests: requests,
        );
      case core.StartDisclosureResult_RequestAttributesMissing():
        final relyingParty = _relyingPartyMapper.map(result.relyingParty);
        final missingAttributes = _missingAttributeMapper.mapList(result.missingAttributes);
        return StartIssuanceMissingAttributes(
          relyingParty: relyingParty,
          sessionType: _disclosureSessionTypeMapper.map(result.sessionType),
          missingAttributes: missingAttributes,
        );
    }
  }

  @override
  Future<StartIssuanceResult> startIssuanceFromOffer(String issuanceUri, {bool isQrCode = false}) async {
    final result = await _walletCore.startIssuanceFromOffer(issuanceUri, _uiLanguage);
    switch (result) {
      case core.IssuanceStartResult_AuthorizationUrl(field0: final authUrl):
        return StartIssuanceAuthorizationRequired(authUrl);
      case core.IssuanceStartResult_Authorized(:final issuer):
        return StartIssuanceAuthorized(issuer: _relyingPartyMapper.map(issuer));
      case core.IssuanceStartResult_TransactionCode():
        // TODO(PVW-6650): Imlement showing the Transaction Code entry screen.
        throw UnimplementedError();
    }
  }

  @override
  Future<List<WalletCard>> discloseForIssuance(String pin, List<int> selectedIndices) async {
    final result = await _walletCore.continueDisclosureBasedIssuance(pin, selectedIndices, _uiLanguage);
    switch (result) {
      case core.DisclosureBasedIssuanceInstructionResult_Ok(field0: final result):
        switch (result) {
          case core.DisclosureBasedIssuanceResult_NoIssuableAttestations():
            return [];
          case core.DisclosureBasedIssuanceResult_IssuedForReview(field0: final cards):
            return _attestationMapper.mapList(cards);
        }
      case core.DisclosureBasedIssuanceInstructionResult_InstructionError():
        throw result.error;
    }
  }

  @override
  Future<Organization> continueIssuance(String uri) async {
    final issuer = await _walletCore.continueIssuanceWithRedirectUri(uri);
    return _relyingPartyMapper.map(issuer);
  }

  @override
  Future<List<WalletCard>> issueCardsForReview(String pin) async {
    final result = await _walletCore.issueCredentialsForReview(pin);
    switch (result) {
      case core.IssueCredentialsResult_Ok(field0: final cards):
        return _attestationMapper.mapList(cards);
      case core.IssueCredentialsResult_InstructionError():
        throw result.error;
    }
  }

  @override
  Future<void> commitIssuedCards() => _walletCore.commitIssuedCredentials();
}

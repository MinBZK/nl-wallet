part of 'issuance_bloc.dart';

abstract class IssuanceEvent extends Equatable {
  const IssuanceEvent();

  @override
  List<Object?> get props => [];
}

class IssuanceOrganizationApproved extends IssuanceEvent {
  const IssuanceOrganizationApproved();
}

/// The user agrees to receive cards from the issuer.
class IssuanceIssuerApproved extends IssuanceEvent {
  const IssuanceIssuerApproved();
}

class IssuanceSessionStarted extends IssuanceEvent {
  final String issuanceUri;
  final bool isQrCode;
  final IssuanceType type;

  const IssuanceSessionStarted(
    this.issuanceUri, {
    this.isQrCode = false,
    this.type = IssuanceType.disclosureBasedIssuance,
  });

  @override
  List<Object?> get props => [issuanceUri, isQrCode];
}

class IssuanceSessionContinued extends IssuanceEvent {
  final String authorizationUri;

  const IssuanceSessionContinued(this.authorizationUri);

  @override
  List<Object?> get props => [authorizationUri];
}

class IssuanceBackPressed extends IssuanceEvent {
  const IssuanceBackPressed();
}

class IssuanceShareRequestedAttributesDeclined extends IssuanceEvent {
  const IssuanceShareRequestedAttributesDeclined();
}

/// The PIN was validated and the attributes were disclosed, [cards] holds the cards that were issued for review. An
/// empty list means the issuer has no cards to offer.
class IssuancePinForDisclosureConfirmed extends IssuanceEvent {
  final List<WalletCard> cards;

  const IssuancePinForDisclosureConfirmed({required this.cards});

  @override
  List<Object?> get props => [cards];
}

/// The PIN was validated and the cards were retrieved from the issuer.
class IssuancePinToRetrieveCardsConfirmed extends IssuanceEvent {
  final List<WalletCard> cards;

  const IssuancePinToRetrieveCardsConfirmed({required this.cards});

  @override
  List<Object?> get props => [cards];
}

/// The user accepted the cards that were retrieved from the issuer.
class IssuanceRetrievedCardsApproved extends IssuanceEvent {
  const IssuanceRetrievedCardsApproved();
}

class IssuanceStopRequested extends IssuanceEvent {
  const IssuanceStopRequested();
}

class IssuanceConfirmPinFailed extends IssuanceEvent {
  final ApplicationError error;

  const IssuanceConfirmPinFailed({required this.error});

  @override
  List<Object?> get props => [error];
}

class IssuanceAlternativeCardSelected extends IssuanceEvent {
  final DiscloseCardRequest updatedCardRequest;

  const IssuanceAlternativeCardSelected(this.updatedCardRequest);

  @override
  List<Object?> get props => [updatedCardRequest];
}

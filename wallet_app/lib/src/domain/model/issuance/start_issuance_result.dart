import 'package:freezed_annotation/freezed_annotation.dart';

import '../attribute/attribute.dart';
import '../disclosure/disclose_card_request.dart';
import '../disclosure/disclosure_session_type.dart';
import '../organization.dart';

part 'start_issuance_result.freezed.dart';

@freezed
sealed class StartIssuanceResult with _$StartIssuanceResult {
  const StartIssuanceResult._();

  const factory StartIssuanceResult.authorizationRequired(
    String authUrl,
  ) = StartIssuanceAuthorizationRequired;

  /// The offer is pre-authorized, the cards are retrieved from [issuer] after the user confirms with their PIN.
  const factory StartIssuanceResult.authorized({
    required Organization issuer,
  }) = StartIssuanceAuthorized;

  const factory StartIssuanceResult.readyToDisclose({
    required Organization relyingParty,
    required LocalizedText requestPurpose,
    required DisclosureSessionType sessionType,
    required List<DiscloseCardRequest> cardRequests,
  }) = StartIssuanceReadyToDisclose;

  const factory StartIssuanceResult.missingAttributes({
    required Organization relyingParty,
    required DisclosureSessionType sessionType,
    required List<MissingAttribute> missingAttributes,
  }) = StartIssuanceMissingAttributes;

  Organization? get relyingParty => map(
    authorizationRequired: (_) => null,
    authorized: (value) => value.issuer,
    readyToDisclose: (value) => value.relyingParty,
    missingAttributes: (value) => value.relyingParty,
  );

  DisclosureSessionType? get sessionType => map(
    authorizationRequired: (_) => null,
    authorized: (_) => null,
    readyToDisclose: (value) => value.sessionType,
    missingAttributes: (value) => value.sessionType,
  );
}

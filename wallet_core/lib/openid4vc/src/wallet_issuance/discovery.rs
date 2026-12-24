use std::collections::HashMap;
use std::num::NonZeroU8;
use std::sync::Arc;

use attestation_types::credential_kind::CredentialKindRef;
use crypto::trust_anchor::TrustAnchors;
use crypto::x509::crl::CertificateCrlVerifier;
use crypto::x509::crl::CrlFetcher;
use crypto::x509::crl::HttpCrlFetcher;
use error_category::Category;
use error_category::ErrorCategory;
use futures::TryFutureExt;
use http::StatusCode;
use http::header::ACCEPT_LANGUAGE;
use http_utils::reqwest::HttpClient;
use itertools::Either;
use itertools::Itertools;
use jwt::DEFAULT_VALIDATION;
use jwt::UnverifiedJwt;
use jwt::headers::HeaderWithX5c;
use language_tags::LanguageTag;
use oauth::issuer_identifier::IssuerIdentifier;
use oauth::metadata::oauth_metadata::GrantType;
use oauth::metadata::well_known::WellKnownMetadata;
use oauth::token::AuthorizationCode;
use token_status_list::verification::client::StatusListClient;
use token_status_list::verification::reqwest::HttpStatusListClient;
use token_status_list::verification::verifier::RevocationVerifier;
use tracing::error;
use tracing::warn;
use url::Url;
use utils::generator::TimeGenerator;
use utils::vec_at_least::IntoNonEmptyIterator;
use utils::vec_at_least::NonEmptyIterator;
use utils::vec_at_least::VecNonEmpty;
use utils::vec_at_least::VecNonEmptyUnique;
use utils::vec_at_least::select_ok;
use utils::vec_nonempty;
use wscd::wia::WiaClient;

use super::AuthorizationSession;
use super::CredentialSelection;
use super::IssuanceDiscovery;
use super::IssuanceDiscoveryParameters;
use super::IssuanceFlow;
use super::PreAuthorizedIssuanceFlow;
use super::TransactionCodeHints;
use super::TransactionCodeInputMode;
use super::WalletIssuanceError;
use super::authorization::HttpAuthorizationSession;
use super::authorization_endpoints::AuthorizationEndpoints;
use super::encryption::CredentialMessageEncryptionParameters;
use super::issuance_session::HttpIssuanceSession;
use super::issuance_session::HttpVcMessageClient;
use super::issuer_registration::IssuerRegistration;
use super::transaction_code::HttpTransactionCodeSession;
use crate::client_auth::check_client_attestation_metadata;
use crate::credential_offer::CredentialOffer;
use crate::credential_offer::CredentialOfferContainer;
use crate::credential_offer::Grants;
use crate::credential_offer::PreAuthTransactionCode;
use crate::credential_offer::PreAuthTransactionCodeInputMode;
use crate::metadata::issuer_metadata::CredentialConfiguration;
use crate::metadata::issuer_metadata::CredentialConfigurationId;
use crate::metadata::issuer_metadata::IssuerEndpoints;
use crate::metadata::issuer_metadata::IssuerInfo;
use crate::metadata::issuer_metadata::IssuerMetadata;
use crate::metadata::issuer_metadata::ProofType;
use crate::metadata::issuer_metadata::SignedIssuerMetadataPayload;
use crate::metadata::oauth_metadata::IssuerAuthorizationServerMetadata;
use crate::registration_certificate::RegistrationCertificateError;
use crate::registration_certificate::validate_registration_certificate_and_issuance;

const BATCH_SIZE_MAX: NonZeroU8 = NonZeroU8::MAX;

impl<A, T, I> IssuanceFlow<A, T, I> {
    fn new_authorization_code(authorization_session: A) -> Self {
        Self::AuthorizationCode { authorization_session }
    }

    fn new_pre_authorized_transaction_code(transaction_code_session: T) -> Self {
        Self::PreAuthorizedCode {
            flow: PreAuthorizedIssuanceFlow::new_transaction_code(transaction_code_session),
        }
    }

    fn new_pre_authorized_issuance(issuance_session: I) -> Self {
        Self::PreAuthorizedCode {
            flow: PreAuthorizedIssuanceFlow::new_issuance(issuance_session),
        }
    }
}

impl<T, I> PreAuthorizedIssuanceFlow<T, I> {
    fn new_transaction_code(transaction_code_session: T) -> Self {
        Self::TransactionCode {
            transaction_code_session,
        }
    }

    fn new_issuance(issuance_session: I) -> Self {
        Self::Issuance { issuance_session }
    }
}

impl From<PreAuthTransactionCodeInputMode> for TransactionCodeInputMode {
    fn from(value: PreAuthTransactionCodeInputMode) -> Self {
        match value {
            PreAuthTransactionCodeInputMode::Numeric => Self::Numeric,
            PreAuthTransactionCodeInputMode::Text => Self::Text,
            // Rather than returning an error when encountering an unknown input mode, revert to giving the UI the hint
            // that the input is textual. This input mode is the broadest possible, so would be a superset of any
            // potential future input mode.
            PreAuthTransactionCodeInputMode::Other(_) => Self::Text,
        }
    }
}

impl From<PreAuthTransactionCode> for TransactionCodeHints {
    fn from(value: PreAuthTransactionCode) -> Self {
        Self {
            input_mode: value.input_mode.unwrap_or_default().into(),
            length: value.length,
            description: value.description,
        }
    }
}

pub struct HttpIssuanceDiscovery<F = HttpCrlFetcher, C = HttpStatusListClient> {
    http_client: HttpClient,
    crl_verifier: CertificateCrlVerifier<F>,
    wrprc_revocation_verifier: RevocationVerifier<C>,
}

impl<F, C> HttpIssuanceDiscovery<F, C>
where
    C: StatusListClient,
{
    pub fn new(http_client: HttpClient, crl_verifier: CertificateCrlVerifier<F>, status_list_client: C) -> Self {
        Self {
            http_client,
            crl_verifier,
            wrprc_revocation_verifier: RevocationVerifier::new_with_defaults(
                Arc::new(status_list_client),
                TimeGenerator,
            ),
        }
    }
}

impl<F, C> IssuanceDiscovery for HttpIssuanceDiscovery<F, C>
where
    F: CrlFetcher,
    C: StatusListClient,
{
    type Authorization = HttpAuthorizationSession;
    type TransactionCode = HttpTransactionCodeSession;
    type Issuance = HttpIssuanceSession;

    async fn start<'a, W>(
        &self,
        common_parameters: IssuanceDiscoveryParameters<'a, W>,
        ui_language: LanguageTag,
        client_id: String,
        redirect_uri: Url,
    ) -> Result<IssuanceFlow<Self::Authorization, Self::TransactionCode, Self::Issuance>, WalletIssuanceError>
    where
        W: WiaClient,
    {
        let IssuanceDiscoveryParameters {
            offer_uri,
            selection,
            wia_client,
            wrpac_trust_anchors,
            wrprc_trust_anchors,
        } = common_parameters;

        let (
            credential_configurations,
            credential_issuer,
            issuer_endpoints,
            issuer_registration,
            batch_size,
            encryption_parameters,
            flow,
        ) = self
            .resolve_credential_offer_flow(
                offer_uri,
                Some(ui_language),
                selection,
                wrpac_trust_anchors,
                wrprc_trust_anchors,
            )
            .await?;

        let issuance_flow = match flow {
            CredentialOfferFlow::AuthorizationCode {
                issuer_state,
                auth_endpoints,
                authorization_server,
            } => {
                let authorization_session = HttpAuthorizationSession::create(
                    self.http_client.clone(),
                    credential_configurations,
                    credential_issuer,
                    issuer_endpoints,
                    issuer_registration,
                    batch_size,
                    encryption_parameters,
                    auth_endpoints,
                    client_id,
                    redirect_uri,
                    issuer_state,
                    wia_client,
                    authorization_server,
                )
                .await?;

                IssuanceFlow::new_authorization_code(authorization_session)
            }
            CredentialOfferFlow::PreAuthorizedCodeTransactionCode {
                pre_authorized_code,
                transaction_code_hints,
                parameters:
                    PreAuthorizedFlowParameters {
                        authorization_server,
                        token_endpoint,
                        challenge_endpoint,
                    },
            } => {
                let transaction_code_session = HttpTransactionCodeSession::new(
                    HttpVcMessageClient::new(self.http_client.clone()),
                    pre_authorized_code,
                    transaction_code_hints,
                    credential_configurations,
                    credential_issuer,
                    issuer_endpoints,
                    issuer_registration,
                    batch_size,
                    encryption_parameters,
                    token_endpoint,
                    challenge_endpoint,
                    authorization_server,
                );

                IssuanceFlow::new_pre_authorized_transaction_code(transaction_code_session)
            }
            CredentialOfferFlow::PreAuthorizedCode {
                pre_authorized_code,
                parameters:
                    PreAuthorizedFlowParameters {
                        authorization_server,
                        token_endpoint,
                        challenge_endpoint,
                    },
            } => {
                let issuance_session = self
                    .create_issuance_session(
                        pre_authorized_code,
                        credential_configurations,
                        credential_issuer,
                        issuer_endpoints,
                        issuer_registration,
                        batch_size,
                        encryption_parameters,
                        token_endpoint,
                        challenge_endpoint,
                        wia_client,
                        &authorization_server,
                    )
                    .await?;

                IssuanceFlow::new_pre_authorized_issuance(issuance_session)
            }
        };

        Ok(issuance_flow)
    }

    async fn start_authorization_code_flow<'a, W>(
        &self,
        common_parameters: IssuanceDiscoveryParameters<'a, W>,
        client_id: String,
        redirect_uri: Url,
    ) -> Result<Self::Authorization, WalletIssuanceError>
    where
        W: WiaClient,
    {
        let IssuanceDiscoveryParameters {
            offer_uri,
            selection,
            wia_client,
            wrpac_trust_anchors,
            wrprc_trust_anchors,
        } = common_parameters;

        let (
            credential_configurations,
            credential_issuer,
            issuer_endpoints,
            issuer_registration,
            batch_size,
            encryption_parameters,
            flow,
        ) = self
            .resolve_credential_offer_flow(
                offer_uri,
                // As the only purpose of the `ui_language` parameter is to allow the issuer to translate the
                // `description` field associated with the `tx_code` and this transaction code only occurs within the
                // Pre-Authorized Code flow, there is no point to including it here.
                None,
                selection,
                wrpac_trust_anchors,
                wrprc_trust_anchors,
            )
            .await?;

        let CredentialOfferFlow::AuthorizationCode {
            issuer_state,
            auth_endpoints,
            authorization_server,
        } = flow
        else {
            return Err(WalletIssuanceError::CredentialOfferNoAuthorizationCode);
        };

        HttpAuthorizationSession::create(
            self.http_client.clone(),
            credential_configurations,
            credential_issuer,
            issuer_endpoints,
            issuer_registration,
            batch_size,
            encryption_parameters,
            auth_endpoints,
            client_id,
            redirect_uri,
            issuer_state,
            wia_client,
            authorization_server,
        )
        .await
    }

    async fn start_pre_authorized_code_flow<'a, W>(
        &self,
        common_parameters: IssuanceDiscoveryParameters<'a, W>,
        ui_language: LanguageTag,
    ) -> Result<PreAuthorizedIssuanceFlow<Self::TransactionCode, Self::Issuance>, WalletIssuanceError>
    where
        W: WiaClient,
    {
        let IssuanceDiscoveryParameters {
            offer_uri,
            selection,
            wia_client,
            wrpac_trust_anchors,
            wrprc_trust_anchors,
        } = common_parameters;

        let (
            credential_configurations,
            credential_issuer,
            issuer_endpoints,
            issuer_registration,
            batch_size,
            encryption_parameters,
            flow,
        ) = self
            .resolve_credential_offer_flow(
                offer_uri,
                Some(ui_language),
                selection,
                wrpac_trust_anchors,
                wrprc_trust_anchors,
            )
            .await?;

        let issuance_flow = match flow {
            CredentialOfferFlow::AuthorizationCode { .. } => {
                return Err(WalletIssuanceError::CredentialOfferNoPreAuthorizedCode);
            }
            CredentialOfferFlow::PreAuthorizedCodeTransactionCode {
                pre_authorized_code,
                transaction_code_hints,
                parameters:
                    PreAuthorizedFlowParameters {
                        authorization_server,
                        token_endpoint,
                        challenge_endpoint,
                    },
            } => {
                let transaction_code_session = HttpTransactionCodeSession::new(
                    HttpVcMessageClient::new(self.http_client.clone()),
                    pre_authorized_code,
                    transaction_code_hints,
                    credential_configurations,
                    credential_issuer,
                    issuer_endpoints,
                    issuer_registration,
                    batch_size,
                    encryption_parameters,
                    token_endpoint,
                    challenge_endpoint,
                    authorization_server,
                );

                PreAuthorizedIssuanceFlow::new_transaction_code(transaction_code_session)
            }
            CredentialOfferFlow::PreAuthorizedCode {
                pre_authorized_code,
                parameters:
                    PreAuthorizedFlowParameters {
                        authorization_server,
                        token_endpoint,
                        challenge_endpoint,
                    },
            } => {
                let issuance_session = self
                    .create_issuance_session(
                        pre_authorized_code,
                        credential_configurations,
                        credential_issuer,
                        issuer_endpoints,
                        issuer_registration,
                        batch_size,
                        encryption_parameters,
                        token_endpoint,
                        challenge_endpoint,
                        wia_client,
                        &authorization_server,
                    )
                    .await?;

                PreAuthorizedIssuanceFlow::new_issuance(issuance_session)
            }
        };

        Ok(issuance_flow)
    }

    fn restore_authorization_session(
        &self,
        data: <Self::Authorization as AuthorizationSession>::Persisted,
    ) -> Self::Authorization {
        HttpAuthorizationSession::restore(self.http_client.clone(), data)
    }
}

#[derive(Debug)]
struct NormalizedCredentialOffer {
    credential_issuer: IssuerIdentifier,
    credential_configuration_ids: VecNonEmptyUnique<CredentialConfigurationId>,
    authorization_server: Option<IssuerIdentifier>,
    grant: CredentialOfferGrant,
}

/// The grant type chosen from the Credential Offer, which is either an Authorization Code grant or a Pre-Authorized
/// Code grant.
#[derive(Debug, Clone)]
enum CredentialOfferGrant {
    AuthorizationCode {
        issuer_state: Option<String>,
    },
    PreAuthorizedCode {
        pre_authorized_code: AuthorizationCode,
        transaction_code_hints: Option<TransactionCodeHints>,
    },
}

impl CredentialOfferGrant {
    /// The grant type that the Authorization Server needs to support for this grant to be used.
    fn grant_type(&self) -> GrantType {
        match self {
            Self::AuthorizationCode { .. } => GrantType::AuthorizationCode,
            Self::PreAuthorizedCode { .. } => GrantType::PreAuthorizedCode,
        }
    }
}

#[derive(Debug)]
struct PreAuthorizedFlowParameters {
    authorization_server: IssuerIdentifier,
    token_endpoint: Url,
    challenge_endpoint: Option<Url>,
}

impl From<IssuerAuthorizationServerMetadata> for PreAuthorizedFlowParameters {
    fn from(value: IssuerAuthorizationServerMetadata) -> Self {
        Self {
            authorization_server: value.oauth_metadata.issuer,
            token_endpoint: value.oauth_metadata.token_endpoint,
            challenge_endpoint: value.client_attestation_metadata_extension.challenge_endpoint,
        }
    }
}

/// The flow as identified from the Credential Offer, which is one of:
///
/// - An Authorization Code flow, which may include `issuer_state` from the Credential Offer.
/// - A Pre-Authorized Code flow that requires a Transaction Code, which the user should input.
/// - A Pre-Authorized Code flow without a Transaction Code.
#[expect(clippy::enum_variant_names)]
#[derive(Debug)]
enum CredentialOfferFlow {
    AuthorizationCode {
        issuer_state: Option<String>,
        authorization_server: IssuerIdentifier,
        auth_endpoints: AuthorizationEndpoints,
    },
    PreAuthorizedCodeTransactionCode {
        pre_authorized_code: AuthorizationCode,
        transaction_code_hints: TransactionCodeHints,
        parameters: PreAuthorizedFlowParameters,
    },
    PreAuthorizedCode {
        pre_authorized_code: AuthorizationCode,
        parameters: PreAuthorizedFlowParameters,
    },
}

impl NormalizedCredentialOffer {
    fn from_credential_offer(credential_offer: CredentialOffer) -> Result<Self, WalletIssuanceError> {
        let (grant, authorization_server) = match credential_offer.grants {
            // According to the OpenID4VCI 1.0 specification:
            // (source: https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#section-4.1.1-2.3)
            // "When multiple grants are present, it is at the Wallet's discretion which one to use."
            //
            // Since there is no point in making the user go through an OAuth authorization flow when they have already
            // been pre-authorized, we always choose the pre-authorized code from the `CredentialOffer` if it is
            // available.
            Some(Grants {
                pre_authorized_code: Some(pre_authorized_code),
                ..
            }) => {
                let grant = CredentialOfferGrant::PreAuthorizedCode {
                    pre_authorized_code: pre_authorized_code.pre_authorized_code,
                    transaction_code_hints: pre_authorized_code.tx_code.map(TransactionCodeHints::from),
                };

                (grant, pre_authorized_code.authorization_server)
            }
            Some(Grants {
                authorization_code: Some(authorization_code),
                pre_authorized_code: None,
                ..
            }) => {
                let grant = CredentialOfferGrant::AuthorizationCode {
                    issuer_state: authorization_code.issuer_state,
                };

                (grant, authorization_code.authorization_server)
            }
            Some(Grants {
                authorization_code: _,
                pre_authorized_code: _,
                unknown,
            }) if !unknown.is_empty() => {
                return Err(WalletIssuanceError::CredentialOfferUnknownGrants(
                    unknown.into_keys().collect(),
                ));
            }
            // According to the OpenID4VCI 1.0 specification:
            // (source: https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#section-4.1.1-2.3)
            //
            // "If grants is not present or is empty, the Wallet MUST determine the Grant Types the Credential
            // Issuer's Authorization Server supports using the respective metadata. "
            //
            // Since a Pre-Authorized Code grant type without an actual code does not make any sense, only the
            // Authorization Code grant type can be used here. Like any other grant, it is checked against the
            // metadata of the Authorization Server in `CredentialOfferFlow::try_from_offer_grant()`.
            Some(Grants { .. }) | None => (CredentialOfferGrant::AuthorizationCode { issuer_state: None }, None),
        };

        let normalized = NormalizedCredentialOffer {
            credential_issuer: credential_offer.credential_issuer,
            credential_configuration_ids: credential_offer.credential_configuration_ids,
            authorization_server,
            grant,
        };

        Ok(normalized)
    }
}

impl CredentialOfferFlow {
    /// Determine which flow to use based on the preferred Grant present in the Credential Offer, combined with the
    /// OAuth metadata, while extracting the relevant portions of that metadata. This fails if the Authorization Server
    /// does not support the grant type of that Grant.
    fn try_from_offer_grant(
        offer_grant: CredentialOfferGrant,
        oauth_metadata: IssuerAuthorizationServerMetadata,
    ) -> Result<Self, WalletIssuanceError> {
        let grant_type = offer_grant.grant_type();
        if !oauth_metadata.oauth_metadata.supports_grant_type(grant_type) {
            return Err(WalletIssuanceError::GrantTypeNotSupported(grant_type));
        }

        let flow = match offer_grant {
            CredentialOfferGrant::AuthorizationCode { issuer_state } => {
                let authorization_server = oauth_metadata.oauth_metadata.issuer.clone();

                let auth_endpoints = oauth_metadata
                    .try_into()
                    .map_err(WalletIssuanceError::AuthorizationEndpoints)?;

                Self::AuthorizationCode {
                    issuer_state,
                    auth_endpoints,
                    authorization_server,
                }
            }
            CredentialOfferGrant::PreAuthorizedCode {
                pre_authorized_code,
                transaction_code_hints: Some(transaction_code_hints),
            } => Self::PreAuthorizedCodeTransactionCode {
                pre_authorized_code,
                transaction_code_hints,
                parameters: oauth_metadata.into(),
            },
            CredentialOfferGrant::PreAuthorizedCode {
                pre_authorized_code,
                transaction_code_hints: None,
            } => Self::PreAuthorizedCode {
                pre_authorized_code,
                parameters: oauth_metadata.into(),
            },
        };

        Ok(flow)
    }
}

impl<F, C> HttpIssuanceDiscovery<F, C>
where
    F: CrlFetcher,
    C: StatusListClient,
{
    /// Parse a [`CredentialOffer`] from the URI or fetch it from a remote server, then convert it to a
    /// [`NormalizedCredentialOffer`]. This takes the current UI language as a parameter, so that this may be forwarded
    /// to the HTTP server that hosts the Credential Offer, if this offer is by reference.
    async fn process_credential_offer(
        &self,
        offer_uri: &Url,
        ui_language: Option<LanguageTag>,
    ) -> Result<NormalizedCredentialOffer, WalletIssuanceError> {
        let query = offer_uri
            .query()
            .ok_or(WalletIssuanceError::MissingCredentialOfferQuery)?;

        let offer_container = serde_qs::from_str::<CredentialOfferContainer>(query)
            .map_err(WalletIssuanceError::CredentialOfferDeserialization)?;

        // Check the type of Credential Offer, if it is by value, pass it through as-is. If it is by reference fetch the
        // full Credential Offer using a HTTP GET request.
        let credential_offer = match offer_container {
            CredentialOfferContainer::CredentialOffer(credential_offer) => *credential_offer,
            CredentialOfferContainer::CredentialOfferUri(credential_offer_uri) => self
                .http_client
                .get_json_with(credential_offer_uri.into_url(), |request| {
                    if let Some(language) = ui_language {
                        // Include the `Accept-Language` header with the user's current UI language in the request,
                        // so that the server may adapt the `description` field of a potentially included
                        // transaction code to a language the user understands.
                        request.header(ACCEPT_LANGUAGE, language.into_string())
                    } else {
                        request
                    }
                })
                .await
                .map_err(|error| {
                    // If the server responded with a 404 status code, assume that the Pre-Authorized Code has expired
                    // and return a specific error. This error in turn allows the UI to show a specific error screen to
                    // the user, instead of a generic one.
                    if error.status().is_some_and(|status| status == StatusCode::NOT_FOUND) {
                        WalletIssuanceError::PreAuthorizedCodeInvalid
                    } else {
                        WalletIssuanceError::CredentialOfferHttp(error)
                    }
                })?,
        };

        let normalized = NormalizedCredentialOffer::from_credential_offer(credential_offer)?;

        Ok(normalized)
    }

    /// Fetch the Issuer Metadata, select an Authorization Server and determine the flow to use with it.
    async fn fetch_metadata(
        &self,
        credential_offer: &NormalizedCredentialOffer,
        wrpac_trust_anchors: &TrustAnchors,
        wrprc_trust_anchors: &TrustAnchors,
    ) -> Result<(IssuerMetadata, CredentialOfferFlow, IssuerRegistration), WalletIssuanceError> {
        let issuer_metadata_jwt: UnverifiedJwt<SignedIssuerMetadataPayload, HeaderWithX5c> = self
            .http_client
            .get_jwt(IssuerMetadata::well_known_url(&credential_offer.credential_issuer))
            .await
            .map_err(WalletIssuanceError::CredentialIssuerMetadataHttp)?
            .parse()
            .map_err(WalletIssuanceError::JwtParse)?;

        let verified_issuer_metadata = issuer_metadata_jwt
            .into_verified_against_trust_anchors_with_crl(
                wrpac_trust_anchors,
                &self.crl_verifier,
                &TimeGenerator,
                None,
                DEFAULT_VALIDATION.to_owned(),
            )
            .await
            .map_err(WalletIssuanceError::CredentialIssuerMetadataVerify)?;

        if let Some(trust_anchor) =
            wrpac_trust_anchors.find_in_chain(verified_issuer_metadata.header().x5c.iter().skip(1))
        {
            let subject = trust_anchor.x509_certificate().subject();
            error!(
                "x5c of Credential Issuer Metadata request contains trust anchor {subject}; this violates HAIP 1.0, \
                 ignoring it"
            );
        }

        let access_certificate = verified_issuer_metadata.header().x5c.first().clone();
        let issuer_metadata_payload = verified_issuer_metadata.into_payload();
        if *issuer_metadata_payload.sub != credential_offer.credential_issuer {
            return Err(WalletIssuanceError::CredentialIssuerMetadataIdentifierMismatch {
                expected: Box::new(credential_offer.credential_issuer.clone()),
                received: Box::new(issuer_metadata_payload.sub.into_owned()),
            });
        }

        let issuer_metadata = issuer_metadata_payload.metadata.into_owned();
        if issuer_metadata.credential_issuer != credential_offer.credential_issuer {
            return Err(WalletIssuanceError::CredentialIssuerMetadataIdentifierMismatch {
                expected: Box::new(credential_offer.credential_issuer.clone()),
                received: Box::new(issuer_metadata.credential_issuer),
            });
        }

        let registration_certificate = issuer_metadata
            .issuer_info
            .iter()
            .flatten()
            .filter_map(|info| match info {
                IssuerInfo::RegistrationCertificate { data } => Some(data),
                IssuerInfo::Other => None,
            })
            .at_most_one()
            .map_err(|_| RegistrationCertificateError::Multiple)
            .and_then(|certificate| certificate.ok_or(RegistrationCertificateError::Missing))
            .map_err(WalletIssuanceError::IssuerRegistrationCertificate)?;

        let (offered_configurations, missing_ids): (Vec<_>, Vec<_>) = credential_offer
            .credential_configuration_ids
            .iter()
            .partition_map(|id| match issuer_metadata.credential_configurations_supported.get(id) {
                Some(config) => Either::Left((id, config)),
                None => Either::Right(id.clone()),
            });
        if !missing_ids.is_empty() {
            return Err(WalletIssuanceError::MissingCredentialConfigId(missing_ids));
        }
        let credential_kinds = offered_configurations
            .into_iter()
            .map(|(id, config)| {
                config
                    .format
                    .credential_kind_ref()
                    .ok_or_else(|| WalletIssuanceError::UnsupportedOfferedCredentialConfiguration(id.clone()))
            })
            .collect::<Result<Vec<_>, _>>()?;

        // Authorize every offered configuration before selection; reject the entire offer if any is unauthorized.
        let validated = validate_registration_certificate_and_issuance(
            registration_certificate,
            credential_kinds,
            &access_certificate,
            wrprc_trust_anchors,
            &self.wrprc_revocation_verifier,
            &TimeGenerator,
        )
        .await
        .map_err(WalletIssuanceError::IssuerRegistrationCertificate)?;

        let issuer_registration =
            IssuerRegistration::new(registration_certificate.clone(), access_certificate, &validated);

        let metadata_auth_servers = issuer_metadata.authorization_servers();
        let candidates = match credential_offer.authorization_server.as_ref() {
            Some(authorization_server) => {
                // If the Credential Offer contains an Authorization Server, it must match one of the entries in the
                // Issuer Metadata.
                if !metadata_auth_servers.as_ref().contains(&authorization_server) {
                    return Err(WalletIssuanceError::AuthorizationServerMismatch(
                        Box::new(authorization_server.clone()),
                        Box::new(metadata_auth_servers.nonempty_iter().copied().cloned().collect()),
                    ));
                }

                vec_nonempty![authorization_server]
            }
            // Otherwise, any of the Authorization Servers in the Issuer Metadata can be used.
            None => metadata_auth_servers,
        };

        let flow = self
            .resolve_authorization_server(candidates, &credential_offer.grant)
            .await?;

        Ok((issuer_metadata, flow, issuer_registration))
    }

    /// Try all candidate Authorization Servers concurrently and return the flow of the first one that can be used for
    /// the Grant from the Credential Offer, see [`Self::try_authorization_server()`].
    ///
    /// If none of them can be used, the error of one of them is returned, in order of priority:
    /// 1. An error that is not expected, which indicates that the issuer needs to be fixed.
    /// 2. A failure to fetch the OAuth metadata, as trying again may reach that Authorization Server.
    /// 3. Any other error.
    ///
    /// Errors with the same priority are returned in the order of the candidates, which keeps the returned error
    /// independent of the order in which the Authorization Servers respond.
    async fn resolve_authorization_server(
        &self,
        candidates: VecNonEmpty<&IssuerIdentifier>,
        offer_grant: &CredentialOfferGrant,
    ) -> Result<CredentialOfferFlow, WalletIssuanceError> {
        // The attempts are collected before passing them to `select_ok()`, as the future it returns captures the type
        // of the iterator, which here contains references. When checking whether the future of an `async fn` that
        // awaits this is `Send`, the compiler then fails with "implementation of `Send` is not general enough", see
        // https://github.com/rust-lang/rust/issues/64552.
        let attempts: VecNonEmpty<_> = candidates
            .into_nonempty_iter()
            .map(|authorization_server| {
                self.try_authorization_server(authorization_server, offer_grant.clone())
                    .inspect_err(move |error| warn!("cannot use Authorization Server {authorization_server}: {error}"))
            })
            .collect();

        select_ok(attempts).await.map_err(|errors| {
            errors.into_nonempty_iter().min_by_key(|error| match error {
                error if error.category() != Category::Expected => 0,
                WalletIssuanceError::OauthDiscovery(_) => 1,
                _ => 2,
            })
        })
    }

    /// Fetch the OAuth metadata of an Authorization Server, check that it can be used for the Grant from the Credential
    /// Offer and determine the flow to use with it.
    async fn try_authorization_server(
        &self,
        authorization_server: &IssuerIdentifier,
        offer_grant: CredentialOfferGrant,
    ) -> Result<CredentialOfferFlow, WalletIssuanceError> {
        let oauth_metadata =
            IssuerAuthorizationServerMetadata::fetch_well_known_json(&self.http_client, authorization_server)
                .await
                .map_err(WalletIssuanceError::OauthDiscovery)?;

        check_client_attestation_metadata(
            &oauth_metadata.oauth_metadata,
            &oauth_metadata.client_attestation_metadata_extension,
        )
        .map_err(WalletIssuanceError::ClientAttestationMetadata)?;

        CredentialOfferFlow::try_from_offer_grant(offer_grant, oauth_metadata)
    }

    /// Parse or fetch the [`CredentialOffer`], fetch both the issuer and OAuth metadata and determine the flow type.
    async fn resolve_credential_offer_flow(
        &self,
        offer_uri: &Url,
        ui_language: Option<LanguageTag>,
        selection: CredentialSelection<'_>,
        wrpac_trust_anchors: &TrustAnchors,
        wrprc_trust_anchors: &TrustAnchors,
    ) -> Result<
        (
            HashMap<CredentialConfigurationId, CredentialConfiguration>,
            IssuerIdentifier,
            IssuerEndpoints,
            IssuerRegistration,
            NonZeroU8,
            Option<CredentialMessageEncryptionParameters>,
            CredentialOfferFlow,
        ),
        WalletIssuanceError,
    > {
        let credential_offer = self.process_credential_offer(offer_uri, ui_language).await?;

        let (issuer_metadata, flow, issuer_registration) = self
            .fetch_metadata(&credential_offer, wrpac_trust_anchors, wrprc_trust_anchors)
            .await?;

        // Limit credential copy count to a sane maximum, even if the issuer indicates it can provide more copies.
        let batch_size = std::cmp::min(issuer_metadata.batch_size(), BATCH_SIZE_MAX.into())
            .try_into()
            .expect("IssuerMetadata batch size is capped to BATCH_SIZE_MAX, which is u8");

        // Select parameters for both Credential Request and Credential Response encryption, based on the contents of
        // the Issuer Metadata. This consists of choosing a public key amongst those offered for the Credential Request
        // and selecting a set of algorithms for either message.
        //
        // Note that there are three cases in which request encryption is not used:
        //
        // 1. When the `credential_request_encryption` field is not present in the Issuer Metadata.
        // 2. When all of the JWKs contained in the `credential_request_encryption` field are unsupported or lack a
        //    `kid` value and the Issuer indicates that request encryption is optional by setting the
        //    `encryption_required` field to `false`.
        // 3. The `credential_request_encryption` field does not contain a `enc_values_supported` value that the Wallet
        //    supports and request encryption is optional.
        //
        // In all other cases, the Wallet will choose to apply request encryption, even if the Issuer Metadata indicates
        // that this is optional.
        //
        // Similarly, the Wallet will request Credential Response encryption from the Issuer in the Credential Request,
        // unless the `credential_response_encryption` field is not present in the Issuer Metadata, or if it supports
        // none of the advertised algorithms.
        let encryption_parameters = issuer_metadata
            .select_encryption_parameters()
            .map_err(WalletIssuanceError::CredentialEncryptionMetadata)?;

        let IssuerMetadata {
            credential_issuer,
            endpoints: issuer_endpoints,
            mut credential_configurations_supported,
            ..
        } = issuer_metadata;

        // Collect the indices of all Credential Configuration IDs that appear in the Credential Offer, but not in the
        // Issuer Metadata. If any are missing we can use these indices to collect the owned values for returning the
        // error.
        let (credential_configs, missing_ids): (Vec<_>, Vec<_>) = credential_offer
            .credential_configuration_ids
            .into_iter()
            .enumerate()
            .partition_map(|(_index, id)| match credential_configurations_supported.remove(&id) {
                Some(config) => Either::Left((id, config)),
                None => Either::Right(id),
            });

        if !missing_ids.is_empty() {
            return Err(WalletIssuanceError::MissingCredentialConfigId(missing_ids));
        }

        // According to HAIP, if the issuer requires key binding for any of its credential configurations, it MUST also
        // offer a nonce endpoint. As the wallet, we interpret this a bit more loosely and reject issuance whenever any
        // of the credential configurations offered require key binding, as the metadata may contain other
        // configurations that do not concern this particular issuance session.
        // See: https://openid.net/specs/openid4vc-high-assurance-interoperability-profile-1_0.html#section-4.1-5
        if issuer_endpoints.nonce_endpoint.is_none()
            && credential_configs
                .iter()
                .any(|(_id, config)| config.cryptographic_binding.is_some())
        {
            return Err(WalletIssuanceError::NoNonceEndpoint);
        }

        // Check that, if the Credential Configuration requires cryptographic key binding, it supports the "attestation"
        // proof type. If the Issuer does not require key binding for a particular configuration, the Wallet will send
        // a proof anyway, which we assume the Issuer either verifies if it supports it or ignores if it does not.
        let unsupported_proof_config_ids = credential_configs
            .iter()
            .filter(|(_id, config)| {
                config
                    .cryptographic_binding
                    .as_ref()
                    .map(|binding| !binding.proof_types_supported.contains_key(&ProofType::Attestation))
                    .unwrap_or(false)
            })
            .map(|(id, _config)| id.clone())
            .collect_vec();

        if let Ok(unsupported_proof_config_ids) = VecNonEmpty::try_from(unsupported_proof_config_ids) {
            return Err(WalletIssuanceError::AttestationProofTypeUnsupported(
                unsupported_proof_config_ids,
            ));
        }

        // Now that we have all the Credential Configurations that were part of the Credential Offer extracted from the
        // Issuer Metadata, select only those whose `CredentialKind` was requested.
        let selected_credential_configs = match selection {
            CredentialSelection::All => credential_configs,
            CredentialSelection::ByCredentialKind(credential_kinds) => {
                let (selected_credential_configs, other_credential_configs): (Vec<_>, Vec<_>) =
                    credential_configs.into_iter().partition(|(_id, config)| {
                        config
                            .format
                            .credential_kind_ref()
                            .is_some_and(|credential_kind| credential_kinds.contains(&credential_kind))
                    });

                // It is an error if none of the requested `CredentialKind`s match the configurations on offer.
                if selected_credential_configs.is_empty() {
                    return Err(WalletIssuanceError::CredentialKindsNotOffered {
                        requested: credential_kinds
                            .iter()
                            .copied()
                            .map(CredentialKindRef::into_owned)
                            .collect(),
                        offered: other_credential_configs
                            .iter()
                            .filter_map(|(_id, config)| config.format.credential_kind_ref())
                            .map(CredentialKindRef::into_owned)
                            .collect(),
                    });
                }

                selected_credential_configs
            }
        };

        Ok((
            selected_credential_configs.into_iter().collect(),
            credential_issuer,
            issuer_endpoints,
            issuer_registration,
            batch_size,
            encryption_parameters,
            flow,
        ))
    }

    #[expect(clippy::too_many_arguments, reason = "internal helper method")]
    async fn create_issuance_session(
        &self,
        pre_authorized_code: AuthorizationCode,
        credential_configurations: HashMap<CredentialConfigurationId, CredentialConfiguration>,
        credential_issuer: IssuerIdentifier,
        issuer_endpoints: IssuerEndpoints,
        issuer_registration: IssuerRegistration,
        batch_size: NonZeroU8,
        encryption_parameters: Option<CredentialMessageEncryptionParameters>,
        token_endpoint: Url,
        challenge_endpoint: Option<Url>,
        wia_client: &impl WiaClient,
        authorization_server: &IssuerIdentifier,
    ) -> Result<HttpIssuanceSession, WalletIssuanceError> {
        let message_client = HttpVcMessageClient::new(self.http_client.clone());

        HttpIssuanceSession::create_pre_authorized_code(
            message_client,
            pre_authorized_code,
            None,
            credential_configurations,
            credential_issuer,
            issuer_endpoints,
            issuer_registration,
            batch_size,
            encryption_parameters,
            token_endpoint,
            challenge_endpoint,
            wia_client,
            authorization_server,
        )
        .await
    }
}

#[cfg(test)]
mod test {
    use std::assert_matches;
    use std::borrow::Cow;
    use std::collections::HashMap;
    use std::collections::HashSet;
    use std::num::NonZeroU8;
    use std::sync::LazyLock;
    use std::time::Duration;

    use attestation_data::registration_certificate::RegistrationCertificateAuthorizationError;
    use attestation_data::registration_certificate::RegistrationCertificateEnvelope;
    use attestation_data::registration_certificate::RegistrationCertificateStatusValidationError;
    use attestation_data::registration_certificate::RegistrationCertificateValidationError;
    use attestation_data::registration_certificate::mock::MockRegistrationCertificate;
    use attestation_data::registration_certificate::mock::MockRegistrationCertificateAuthority;
    use attestation_data::registration_certificate::mock::issuer_registration_certificate_payload;
    use attestation_types::credential_format::Format;
    use attestation_types::credential_kind::CredentialKind;
    use attestation_types::credential_kind::CredentialKindRef;
    use attestation_types::pid_constants::PID_ATTESTATION_TYPE;
    use chrono::DateTime;
    use crypto::server_keys::generate::Ca;
    use crypto::trust_anchor::TrustAnchors;
    use crypto::x509::BorrowingCertificate;
    use crypto::x509::crl::CertificateCrlVerificationError;
    use crypto::x509::crl::mock::MockCertificateCrlVerifier;
    use crypto::x509::crl::mock::MockCrlFetcher;
    use futures::future::try_join_all;
    use http::StatusCode;
    use http::header;
    use http::header::ACCEPT_LANGUAGE;
    use http_utils::httpmock::httpmock_reqwest_client_builder;
    use http_utils::reqwest::HttpClient;
    use httpmock::Method::GET;
    use httpmock::Method::POST;
    use httpmock::MockServer;
    use httpmock::Then;
    use itertools::Itertools;
    use jwt::SignedJwt;
    use jwt::UnverifiedJwt;
    use jwt::error::JwtVerifyError;
    use jwt::error::JwtX5cVerifyError;
    use language_tags::LanguageTag;
    use oauth::issuer_identifier::IssuerIdentifier;
    use oauth::metadata::oauth_metadata::GrantType;
    use rstest::rstest;
    use sd_jwt_vc_metadata::TypeMetadata;
    use sd_jwt_vc_metadata::TypeMetadataDocuments;
    use serde_json::json;
    use token_status_list::status_list::StatusType;
    use token_status_list::verification::client::mock::MockStatusListClient;
    use url::Url;
    use utils::date_time_seconds::DateTimeSeconds;
    use utils::vec_at_least::VecNonEmpty;
    use utils::vec_nonempty;
    use wscd::payload::wia::WIA_CLIENT_AUTH_METHOD;
    use wscd::wia::mock::MockWiaClient;

    use super::super::AuthorizationSession;
    use super::super::IssuanceFlow;
    use super::super::IssuanceSession;
    use super::super::PreAuthorizedIssuanceFlow;
    use super::super::TransactionCodeHints;
    use super::super::TransactionCodeInputMode;
    use super::super::TransactionCodeSession;
    use super::super::WalletIssuanceError;
    use super::super::authorization::HttpAuthorizationSession;
    use super::super::discovery::BATCH_SIZE_MAX;
    use super::super::issuance_session::HttpIssuanceSession;
    use super::super::transaction_code::HttpTransactionCodeSession;
    use super::CredentialSelection;
    use super::HttpIssuanceDiscovery;
    use super::IssuanceDiscovery;
    use super::IssuanceDiscoveryParameters;
    use crate::authorization_details::AuthorizationDetails;
    use crate::client_auth::ClientAttestationMetadataError;
    use crate::credential_offer::CredentialOffer;
    use crate::credential_offer::CredentialOfferContainer;
    use crate::credential_offer::GrantAuthorizationCode;
    use crate::credential_offer::GrantPreAuthorizedCode;
    use crate::credential_offer::Grants;
    use crate::credential_offer::PreAuthTransactionCode;
    use crate::credential_offer::PreAuthTransactionCodeInputMode;
    use crate::metadata::issuer_metadata::CredentialConfigurationId;
    use crate::metadata::issuer_metadata::CredentialFormat;
    use crate::metadata::issuer_metadata::IssuerInfo;
    use crate::metadata::issuer_metadata::IssuerMetadata;
    use crate::metadata::issuer_metadata::JoinCredentialConfigurationId;
    use crate::metadata::issuer_metadata::SignedIssuerMetadataPayload;
    use crate::mock::MOCK_WALLET_CLIENT_ID;
    use crate::registration_certificate::RegistrationCertificateError;
    use crate::token::VciTokenResponse;

    static CONFIG_ID_MDOC: LazyLock<CredentialConfigurationId> = LazyLock::new(|| "pid_mdoc".to_string().into());
    static CONFIG_ID_SD_JWT: LazyLock<CredentialConfigurationId> = LazyLock::new(|| "pid_sd_jwt".to_string().into());
    const CREDENTIAL_ID: &str = "credential_id";
    static DEFAULT_UI_LANGUAGE: LazyLock<LanguageTag> = LazyLock::new(|| "tlh".parse().unwrap());

    const DEFAULT_GRANT_TYPES_SUPPORTED: &[&str] = &[
        "authorization_code",
        "urn:ietf:params:oauth:grant-type:pre-authorized_code",
    ];
    static REDIRECT_URI: LazyLock<Url> = LazyLock::new(|| "https://wallet.example.com/callback".parse().unwrap());
    const AUTHORIZATION_ENDPOINT: &str = "https://auth.example.com/authorize";

    #[rstest]
    #[case::missing(None, TransactionCodeInputMode::Numeric)]
    #[case::numeric(Some(PreAuthTransactionCodeInputMode::Numeric), TransactionCodeInputMode::Numeric)]
    #[case::text(Some(PreAuthTransactionCodeInputMode::Text), TransactionCodeInputMode::Text)]
    #[case::other(
        Some(PreAuthTransactionCodeInputMode::Other("unknown".to_string())),
        TransactionCodeInputMode::Text
    )]
    fn transaction_code_hints_from_pre_auth_transaction_code(
        #[case] input_mode: Option<PreAuthTransactionCodeInputMode>,
        #[case] expected_input_mode: TransactionCodeInputMode,
    ) {
        let length = NonZeroU8::new(6).unwrap();
        let description = "description".to_string();

        let hints = TransactionCodeHints::from(PreAuthTransactionCode {
            input_mode,
            length: Some(length),
            description: Some(description.clone()),
        });

        assert_eq!(hints.input_mode, expected_input_mode);
        assert_eq!(hints.length, Some(length));
        assert_eq!(hints.description, Some(description));
    }

    fn mock_discovery() -> HttpIssuanceDiscovery<MockCrlFetcher, MockStatusListClient> {
        HttpIssuanceDiscovery::new(
            HttpClient::try_new(httpmock_reqwest_client_builder()).unwrap(),
            MockCertificateCrlVerifier::default(),
            MockStatusListClient::default(),
        )
    }

    /// Creates a method that converts issuer metadata into a valid signed metadata
    fn default_signed_metadata<'a>() -> impl FnOnce(IssuerIdentifier, IssuerMetadata) -> SignedIssuerMetadataPayload<'a>
    {
        custom_signed_metadata(None, None, false)
    }

    /// Creates a method that converts issuer metadata into signed metadata with customization
    fn custom_signed_metadata<'a>(
        custom_jwt_identifier: Option<IssuerIdentifier>,
        custom_metadata_identifier: Option<IssuerIdentifier>,
        expired: bool,
    ) -> impl FnOnce(IssuerIdentifier, IssuerMetadata) -> SignedIssuerMetadataPayload<'a> {
        move |issuer_identifier, mut issuer_metadata| -> SignedIssuerMetadataPayload {
            let iat = DateTimeSeconds::new(DateTime::from_timestamp_secs(12345678).unwrap());
            if let Some(custom) = custom_metadata_identifier {
                issuer_metadata.credential_issuer = custom;
            };
            SignedIssuerMetadataPayload {
                metadata: Cow::Owned(issuer_metadata),

                iss: None,
                sub: Cow::Owned(custom_jwt_identifier.unwrap_or(issuer_identifier)),
                iat,
                exp: if expired { Some(iat) } else { None },
            }
        }
    }

    fn mock_issuer_registration_certificate(
        access_certificate: &BorrowingCertificate,
        scenario: RegistrationCertificateScenario,
    ) -> MockRegistrationCertificate {
        let authorized_formats: &[Format] = match scenario {
            RegistrationCertificateScenario::EmptyProvidesAttestations => &[],
            RegistrationCertificateScenario::MdocOnly => &[Format::MsoMdoc],
            RegistrationCertificateScenario::SdJwtOnly => &[Format::SdJwt],
            _ => &[Format::MsoMdoc, Format::SdJwt],
        };
        let mut payload = issuer_registration_certificate_payload(
            access_certificate,
            authorized_formats
                .iter()
                .map(|format| CredentialKind::new(*format, PID_ATTESTATION_TYPE.to_string())),
        );
        match scenario {
            RegistrationCertificateScenario::WrongSubject => payload.0["sub"] = json!("another-issuer"),
            RegistrationCertificateScenario::Expired => {
                payload.0["iat"] = json!(12345678);
                payload.0["exp"] = json!(12345679);
            }
            RegistrationCertificateScenario::InvalidPayload => payload.0["country"] = json!("N"),
            RegistrationCertificateScenario::MissingProvidesAttestations => {
                payload.0.as_object_mut().unwrap().remove("provides_attestations");
            }
            _ => {}
        }
        let authority = MockRegistrationCertificateAuthority::new_with_status(
            if matches!(scenario, RegistrationCertificateScenario::Revoked) {
                StatusType::Invalid
            } else {
                StatusType::Valid
            },
        );
        let certificate = if matches!(scenario, RegistrationCertificateScenario::Cwt) {
            authority.sign_cwt(&payload)
        } else {
            authority.sign_jwt(&payload)
        };
        MockRegistrationCertificate {
            certificate,
            trust_anchors: authority.trust_anchors,
            status_list_client: if matches!(scenario, RegistrationCertificateScenario::UntrustedStatusList) {
                MockRegistrationCertificateAuthority::new().status_list_client
            } else {
                authority.status_list_client
            },
        }
    }

    /// Construct the OAuth metadata of an Authorization Server, of which the token and PAR endpoints are on the mock
    /// server under `endpoint_path`.
    fn oauth_metadata_json(
        server: &MockServer,
        issuer_identifier: &IssuerIdentifier,
        authorization_endpoint: &str,
        endpoint_path: &str,
        grant_types_supported: Option<&[&str]>,
        has_client_attestation_support: bool,
    ) -> serde_json::Value {
        let mut oauth_metadata_json = json!({
            "issuer": issuer_identifier.to_string(),
            "authorization_endpoint": authorization_endpoint,
            "token_endpoint": server.url(format!("{endpoint_path}/token")),
            "response_types_supported": ["code"],
            "subject_types_supported": [],
            "id_token_signing_alg_values_supported": [],
            "pushed_authorization_request_endpoint": server.url(format!("{endpoint_path}/par")),
        });
        if let Some(grant_types_supported) = grant_types_supported {
            oauth_metadata_json["grant_types_supported"] = json!(grant_types_supported);
        }
        if has_client_attestation_support {
            oauth_metadata_json["token_endpoint_auth_methods_supported"] = json!([WIA_CLIENT_AUTH_METHOD]);
            oauth_metadata_json["client_attestation_signing_alg_values_supported"] = json!(["ES256"]);
            oauth_metadata_json["client_attestation_pop_signing_alg_values_supported"] = json!(["ES256"]);
        }

        oauth_metadata_json
    }

    async fn httpmock_issuer_add_metadata<'a>(
        server: &MockServer,
        options: IssuerMetadataOptions<'_>,
        to_signed_metadata: impl FnOnce(IssuerIdentifier, IssuerMetadata) -> SignedIssuerMetadataPayload<'a>,
    ) -> (
        IssuerIdentifier,
        TrustAnchors,
        MockCertificateCrlVerifier,
        MockRegistrationCertificate,
    ) {
        let ca = Ca::generate_wrpac_mock_ca().unwrap();
        let wrpac_keypair = if options.with_crl {
            ca.generate_wrpac_issuer_mock_with_crl().unwrap()
        } else {
            ca.generate_wrpac_issuer_mock().unwrap()
        };
        let crl_verifier = MockCertificateCrlVerifier::new_for_ca(&ca);

        let issuer_identifier = server.base_url().parse::<IssuerIdentifier>().unwrap();

        // Construct issuer metadata JSON.
        let mut issuer_metadata_json = json!({
            "credential_issuer": issuer_identifier.to_string(),
            "credential_endpoint": server.url("/issuance/credential"),
            "batch_credential_issuance": {
                "batch_size": 1000,
            },
            "credential_configurations_supported": {
                CONFIG_ID_MDOC.as_ref(): {
                    "format": "mso_mdoc",
                    "doctype": PID_ATTESTATION_TYPE,
                    "scope": "pid_mdoc_scope",
                    // Note that this is deliberately still present, as the wallet should ignore it for an mdoc.
                    "type_metadata_uri": issuer_identifier
                                            .as_issuer_url()
                                            .join_issuer_url("/issuance/type_metadata")
                                            .join_config_id(&CONFIG_ID_MDOC),
                    "credential_metadata": {
                        "display": [{ "name": "PID", "locale": "en" }],
                        "claims": [{
                            "path": [PID_ATTESTATION_TYPE, "family_name"],
                            "display": [{ "name": "Family name", "locale": "en" }],
                        }],
                    },
                },
                CONFIG_ID_SD_JWT.as_ref(): {
                    "format": "dc+sd-jwt",
                    "vct": PID_ATTESTATION_TYPE,
                    "scope": "pid_sd_jwt_scope",
                    "type_metadata_uri": issuer_identifier
                                            .as_issuer_url()
                                            .join_issuer_url("/issuance/type_metadata")
                                            .join_config_id(&CONFIG_ID_SD_JWT),
                }
            },
        });
        if matches!(
            options.key_binding,
            KeyBinding::AttestationProofType | KeyBinding::JwtProofType
        ) {
            let config = &mut issuer_metadata_json["credential_configurations_supported"][CONFIG_ID_MDOC.as_ref()];
            config["cryptographic_binding_methods_supported"] = json!(["cose_key"]);

            if matches!(options.key_binding, KeyBinding::AttestationProofType) {
                config["proof_types_supported"] = json!({
                    "attestation": { "proof_signing_alg_values_supported": ["ES256"] }
                });
            }

            if matches!(options.key_binding, KeyBinding::JwtProofType) {
                config["proof_types_supported"] = json!({
                    "jwt": { "proof_signing_alg_values_supported": ["ES256"] }
                });
            }
        }
        if options.has_nonce_endpoint {
            issuer_metadata_json["nonce_endpoint"] = json!(server.url("/issuance/nonce"));
        }

        let registration_certificate =
            mock_issuer_registration_certificate(wrpac_keypair.certificate(), options.registration_certificate);
        let mut issuer_metadata: IssuerMetadata = serde_json::from_value(issuer_metadata_json).unwrap();
        issuer_metadata.authorization_servers = options.authorization_servers.cloned();
        let issuer_info = IssuerInfo::RegistrationCertificate {
            data: RegistrationCertificateEnvelope::from_slice(registration_certificate.certificate.as_slice()).unwrap(),
        };
        issuer_metadata.issuer_info = options
            .has_other_issuer_info
            .then_some(IssuerInfo::Other)
            .into_iter()
            .chain(std::iter::repeat_n(issuer_info, options.registration_certificate_count))
            .collect_vec()
            .try_into()
            .ok();
        let signed_issuer_metadata_payload = to_signed_metadata(issuer_identifier.clone(), issuer_metadata);
        let signed_issuer_metadata = SignedJwt::sign_with_certificate(&signed_issuer_metadata_payload, &wrpac_keypair)
            .await
            .unwrap();

        let oauth_metadata_json = oauth_metadata_json(
            server,
            &issuer_identifier,
            AUTHORIZATION_ENDPOINT,
            "/issuance",
            options.grant_types_supported,
            options.has_client_attestation_support,
        );

        server
            .mock_async(|when, then| {
                when.method(GET).path("/.well-known/openid-credential-issuer");

                then.status(200)
                    .header(header::CONTENT_TYPE.as_str(), "application/jwt")
                    .body(UnverifiedJwt::from(signed_issuer_metadata).serialization());
            })
            .await;

        server
            .mock_async(|when, then| {
                when.method(GET).path("/.well-known/oauth-authorization-server");

                then.status(200)
                    .header(header::CONTENT_TYPE.as_str(), mime::APPLICATION_JSON.as_ref())
                    .json_body(oauth_metadata_json);
            })
            .await;

        (
            issuer_identifier,
            ca.to_trust_anchors(),
            crl_verifier,
            registration_certificate,
        )
    }

    #[derive(Debug, Clone, Copy, Default)]
    enum RegistrationCertificateScenario {
        #[default]
        Jwt,
        Cwt,
        WrongSubject,
        Expired,
        InvalidPayload,
        Revoked,
        UntrustedStatusList,
        MissingProvidesAttestations,
        EmptyProvidesAttestations,
        MdocOnly,
        SdJwtOnly,
    }

    #[derive(Debug, Clone, Copy, Default)]
    enum KeyBinding {
        NotRequired,
        #[default]
        AttestationProofType,
        JwtProofType,
    }

    #[derive(Debug, Clone, Copy)]
    struct IssuerMetadataOptions<'a> {
        has_nonce_endpoint: bool,
        key_binding: KeyBinding,
        authorization_servers: Option<&'a VecNonEmpty<IssuerIdentifier>>,
        grant_types_supported: Option<&'a [&'a str]>,
        has_client_attestation_support: bool,
        with_crl: bool,
        registration_certificate_count: usize,
        has_other_issuer_info: bool,
        registration_certificate: RegistrationCertificateScenario,
    }

    impl Default for IssuerMetadataOptions<'static> {
        fn default() -> Self {
            Self {
                has_nonce_endpoint: true,
                key_binding: KeyBinding::default(),
                authorization_servers: None,
                grant_types_supported: Some(DEFAULT_GRANT_TYPES_SUPPORTED),
                has_client_attestation_support: true,
                with_crl: true,
                registration_certificate_count: 1,
                has_other_issuer_info: false,
                registration_certificate: RegistrationCertificateScenario::default(),
            }
        }
    }

    /// Start an httpmock server that serves the well-known metadata endpoints and a token endpoint. Returns the server,
    /// issuer identifier, and trust anchor.
    async fn start_httpmock_issuer(
        metadata_options: IssuerMetadataOptions<'_>,
    ) -> (
        MockServer,
        IssuerIdentifier,
        TrustAnchors,
        TrustAnchors,
        MockCertificateCrlVerifier,
        MockRegistrationCertificate,
    ) {
        let server = MockServer::start_async().await;

        // Create CA and issuer certificate.
        let issuer_ca = Ca::generate_issuer_mock_ca().unwrap();

        // Create type metadata for the PID.
        let (_, _, type_metadata_documents) = TypeMetadataDocuments::from_single_example(
            TypeMetadata::example_with_claim_name(PID_ATTESTATION_TYPE, "family_name"),
        );

        let token_response = VciTokenResponse::new_vci(
            "mock_access_token".to_string().into(),
            Some(AuthorizationDetails::from_credential_ids_and_identifiers(
                vec_nonempty![(LazyLock::force(&CONFIG_ID_MDOC), CREDENTIAL_ID.to_string().into())],
            )),
        );

        let (issuer_identifier, wrpac_trust_anchors, crl_verifier, registration_certificate) =
            httpmock_issuer_add_metadata(&server, metadata_options, default_signed_metadata()).await;

        server
            .mock_async(|when, then| {
                when.method(GET)
                    .path(format!("/issuance/type_metadata/{}", CONFIG_ID_MDOC.as_ref()));
                then.status(200)
                    .header(header::CONTENT_TYPE.as_str(), mime::APPLICATION_JSON.as_ref())
                    .json_body(json!(type_metadata_documents));
            })
            .await;

        server
            .mock_async(|when, then| {
                when.method(POST).path("/issuance/par");
                then.status(201)
                    .header(header::CONTENT_TYPE.as_str(), mime::APPLICATION_JSON.as_ref())
                    .json_body(json!({
                        "request_uri": "urn:ietf:params:oauth:request_uri:mock-test-uri",
                        "expires_in": 60,
                    }));
            })
            .await;

        server
            .mock_async(|when, then| {
                when.method(POST).path("/issuance/token");

                then.status(200)
                    .header(header::CONTENT_TYPE.as_str(), mime::APPLICATION_JSON.as_ref())
                    .header("DPoP-Nonce", "mock_dpop_nonce")
                    .json_body(serde_json::to_value(token_response).unwrap());
            })
            .await;

        (
            server,
            issuer_identifier,
            issuer_ca.to_trust_anchors(),
            wrpac_trust_anchors,
            crl_verifier,
            registration_certificate,
        )
    }

    #[derive(Debug)]
    enum IssuanceDiscoveryScenario {
        AuthorizationCode,
        PreAuthorizedCode,
        PreAuthorizedCodeTransactionCode,
        NoGrants { has_grant_types_supported: bool },
        EmptyGrants { has_grant_types_supported: bool },
    }

    /// Indicates whether the Credential Offer is passed by value or by reference. In the latter case this includes the
    /// current UI language.
    #[derive(Debug)]
    enum CredentialOfferType {
        ByValue,
        ByReference(LanguageTag),
    }

    #[rstest]
    #[case::authorization_code(IssuanceDiscoveryScenario::AuthorizationCode)]
    #[case::pre_authorized_code(IssuanceDiscoveryScenario::PreAuthorizedCode)]
    #[case::pre_authorized_code_with_transaction_code(IssuanceDiscoveryScenario::PreAuthorizedCodeTransactionCode)]
    #[case::no_grants(IssuanceDiscoveryScenario::NoGrants { has_grant_types_supported: true })]
    #[case::no_grants_no_grant_types(IssuanceDiscoveryScenario::NoGrants { has_grant_types_supported: false })]
    #[case::empty_grants(IssuanceDiscoveryScenario::EmptyGrants { has_grant_types_supported: true })]
    #[case::empty_grants_no_grant_types(IssuanceDiscoveryScenario::EmptyGrants { has_grant_types_supported: false })]
    #[tokio::test]
    async fn http_issuance_discovery_start(
        #[case] scenario: IssuanceDiscoveryScenario,
        #[values(
            /// by_value
            CredentialOfferType::ByValue,
            /// by_reference
            CredentialOfferType::ByReference("nl".parse().unwrap()),
        )]
        credential_offer_type: CredentialOfferType,
    ) {
        // Start a mock issuance server, which may or may not have a "grant_types_supported" field.
        let has_grant_types_supported = match &scenario {
            IssuanceDiscoveryScenario::AuthorizationCode
            | IssuanceDiscoveryScenario::PreAuthorizedCode
            | IssuanceDiscoveryScenario::PreAuthorizedCodeTransactionCode => true,
            IssuanceDiscoveryScenario::NoGrants {
                has_grant_types_supported,
            }
            | IssuanceDiscoveryScenario::EmptyGrants {
                has_grant_types_supported,
            } => *has_grant_types_supported,
        };

        let (
            server,
            issuer_identifier,
            _issuer_trust_anchors,
            wrpac_trust_anchors,
            crl_verifier,
            registration_certificate,
        ) = start_httpmock_issuer(IssuerMetadataOptions {
            grant_types_supported: has_grant_types_supported.then_some(DEFAULT_GRANT_TYPES_SUPPORTED),
            ..IssuerMetadataOptions::default()
        })
        .await;

        // Construct a Credential Offer based on the scenario.
        let grants = match scenario {
            IssuanceDiscoveryScenario::AuthorizationCode => Some(Grants::new_authorization(None)),
            IssuanceDiscoveryScenario::PreAuthorizedCode => Some(Grants::new_pre_authorized(
                "fake_pre_auth_code".to_string().into(),
                None,
            )),
            IssuanceDiscoveryScenario::PreAuthorizedCodeTransactionCode => Some(Grants::new_pre_authorized(
                "fake_pre_auth_code".to_string().into(),
                // An "empty" `PreAuthTransactionCode` is enough to indicate to the Wallet that a `tx_code` is required
                // in the Token Request it will send to the Issuer.
                Some(PreAuthTransactionCode::default()),
            )),
            IssuanceDiscoveryScenario::NoGrants { .. } => None,
            IssuanceDiscoveryScenario::EmptyGrants { .. } => Some(Grants::default()),
        };
        let credential_offer = CredentialOffer {
            credential_issuer: issuer_identifier,
            credential_configuration_ids: vec_nonempty![CONFIG_ID_MDOC.clone()].into(),
            grants,
        };

        // If the Credential Offer is by reference, have the mock issuance server serve it. Construct the Credential
        // Offer URL based on this.
        let (offer_url, offer_mocks) = if let CredentialOfferType::ByReference(ui_language) = &credential_offer_type {
            let respond_with_credential_offer = |then: Then| {
                then.status(200)
                    .header(header::CONTENT_TYPE.to_string(), mime::APPLICATION_JSON.to_string())
                    .json_body(serde_json::to_value(&credential_offer).unwrap());
            };

            let mock_with_accept_language = server
                .mock_async(|when, then| {
                    // Make this mock only respond when the expected `Accept-Language` header is sent.
                    when.method(GET)
                        .header(ACCEPT_LANGUAGE.to_string(), ui_language.clone().into_string())
                        .path("/credential_offer");

                    respond_with_credential_offer(then);
                })
                .await;

            let mock_without_accept_language = server
                .mock_async(|when, then| {
                    when.method(GET)
                        .header_missing(ACCEPT_LANGUAGE.to_string())
                        .path("/credential_offer");

                    respond_with_credential_offer(then);
                })
                .await;

            (
                CredentialOfferContainer::new_uri(server.url("/credential_offer").parse().unwrap())
                    .to_credential_offer_url(),
                Some((mock_with_accept_language, mock_without_accept_language)),
            )
        } else {
            (
                CredentialOfferContainer::new_offer(credential_offer).to_credential_offer_url(),
                None,
            )
        };

        // Start issuance based on this Credential Offer URL.
        let discovery = HttpIssuanceDiscovery::new(
            HttpClient::try_new(httpmock_reqwest_client_builder()).unwrap(),
            crl_verifier,
            registration_certificate.status_list_client.clone(),
        );
        let ui_language = match credential_offer_type {
            CredentialOfferType::ByValue => DEFAULT_UI_LANGUAGE.clone(),
            CredentialOfferType::ByReference(language) => language,
        };
        let flow = discovery
            .start(
                IssuanceDiscoveryParameters::new(
                    &offer_url,
                    CredentialSelection::All,
                    &MockWiaClient::new(),
                    &wrpac_trust_anchors,
                    &registration_certificate.trust_anchors,
                ),
                ui_language.clone(),
                MOCK_WALLET_CLIENT_ID.to_string(),
                REDIRECT_URI.clone(),
            )
            .await
            .expect("starting issuance should succeed");

        let issuance_sessions = match (scenario, flow) {
            (
                IssuanceDiscoveryScenario::AuthorizationCode,
                IssuanceFlow::AuthorizationCode {
                    authorization_session: auth_session,
                },
            )
            | (
                IssuanceDiscoveryScenario::NoGrants { .. },
                IssuanceFlow::AuthorizationCode {
                    authorization_session: auth_session,
                },
            )
            | (
                IssuanceDiscoveryScenario::EmptyGrants { .. },
                IssuanceFlow::AuthorizationCode {
                    authorization_session: auth_session,
                },
            ) => {
                // Start issuance again, this time directly expecting the Authorization Code flow.
                let second_auth_session = discovery
                    .start_authorization_code_flow(
                        IssuanceDiscoveryParameters::new(
                            &offer_url,
                            CredentialSelection::All,
                            &MockWiaClient::new(),
                            &wrpac_trust_anchors,
                            &registration_certificate.trust_anchors,
                        ),
                        MOCK_WALLET_CLIENT_ID.to_string(),
                        REDIRECT_URI.clone(),
                    )
                    .await
                    .expect("starting authorization code issuance should succeed");

                // Staring issuance while expecting a Pre-Authorized Code flow results in an error.
                let error = discovery
                    .start_pre_authorized_code_flow(
                        IssuanceDiscoveryParameters::new(
                            &offer_url,
                            CredentialSelection::All,
                            &MockWiaClient::new(),
                            &wrpac_trust_anchors,
                            &registration_certificate.trust_anchors,
                        ),
                        ui_language,
                    )
                    .await
                    .expect_err("starting pre-authorized code issuance should fail");

                assert_matches!(error, WalletIssuanceError::CredentialOfferNoPreAuthorizedCode);

                // Resume one flow from persisted wallet state before exchanging the authorization code.
                let second_auth_session = HttpAuthorizationSession::restore(
                    HttpClient::try_new(httpmock_reqwest_client_builder()).unwrap(),
                    serde_json::from_value(serde_json::to_value(second_auth_session.persist()).unwrap()).unwrap(),
                );

                // Continue issuance for both authorization sessions, turning them into issuance sessions.
                try_join_all(
                    [auth_session, second_auth_session]
                        .into_iter()
                        .map(async |auth_session| {
                            // Verify the auth URL points to the expected authorization endpoint and carries PAR params.
                            assert!(auth_session.auth_url().as_str().starts_with(AUTHORIZATION_ENDPOINT));
                            let auth_params: HashMap<String, String> = auth_session
                                .auth_url()
                                .query_pairs()
                                .map(|(k, v)| (k.to_string(), v.to_string()))
                                .collect();
                            assert!(auth_params.contains_key("request_uri"));
                            assert!(!auth_params.contains_key("state"));

                            // State is carried inside the PAR-stored request, not the auth URL; read it from the
                            // session.
                            let state = auth_session.state().to_owned();

                            // Simulate the authorization server redirecting back with a code and state.
                            let mut received_redirect_uri = REDIRECT_URI.clone();
                            received_redirect_uri.set_query(Some(&format!("code=fake_auth_code&state={state}")));

                            // Complete the flow — exchanges the code for a token.
                            auth_session
                                .start_issuance(&received_redirect_uri, &MockWiaClient::new())
                                .await
                        }),
                )
                .await
                .unwrap()
            }
            (
                IssuanceDiscoveryScenario::PreAuthorizedCode,
                IssuanceFlow::PreAuthorizedCode {
                    flow: flow @ PreAuthorizedIssuanceFlow::Issuance { .. },
                },
            )
            | (
                IssuanceDiscoveryScenario::PreAuthorizedCodeTransactionCode,
                IssuanceFlow::PreAuthorizedCode {
                    flow: flow @ PreAuthorizedIssuanceFlow::TransactionCode { .. },
                },
            ) => {
                // Start issuance again, this time directly expecting the Pre-Authorized Code flow.
                let second_flow = discovery
                    .start_pre_authorized_code_flow(
                        IssuanceDiscoveryParameters::new(
                            &offer_url,
                            CredentialSelection::All,
                            &MockWiaClient::new(),
                            &wrpac_trust_anchors,
                            &registration_certificate.trust_anchors,
                        ),
                        ui_language,
                    )
                    .await
                    .expect("starting pre-authorized code issuance should succeed");

                // Staring issuance while expecting an Authorization Code flow results in an error.
                let error = discovery
                    .start_authorization_code_flow(
                        IssuanceDiscoveryParameters::new(
                            &offer_url,
                            CredentialSelection::All,
                            &MockWiaClient::new(),
                            &wrpac_trust_anchors,
                            &registration_certificate.trust_anchors,
                        ),
                        MOCK_WALLET_CLIENT_ID.to_string(),
                        REDIRECT_URI.clone(),
                    )
                    .await
                    .expect_err("starting authorization code issuance should fail");

                assert_matches!(error, WalletIssuanceError::CredentialOfferNoAuthorizationCode);

                // In case of the pre-authorized flow without a Transaction Code, we now have two issuance sessions. In
                // the case a Transaction Code is expected, submit that for each session, so that the end result is also
                // two issuance sessions.
                match (flow, second_flow) {
                    (
                        PreAuthorizedIssuanceFlow::Issuance { issuance_session },
                        PreAuthorizedIssuanceFlow::Issuance {
                            issuance_session: second_issuance_session,
                        },
                    ) => {
                        vec![issuance_session, second_issuance_session]
                    }
                    (
                        PreAuthorizedIssuanceFlow::TransactionCode {
                            transaction_code_session,
                        },
                        PreAuthorizedIssuanceFlow::TransactionCode {
                            transaction_code_session: second_transaction_code_session,
                        },
                    ) => try_join_all(
                        [transaction_code_session, second_transaction_code_session]
                            .into_iter()
                            .map(async |transaction_code_session| {
                                transaction_code_session
                                    .submit_transaction_code("123456".to_string(), &MockWiaClient::new())
                                    .await
                            }),
                    )
                    .await
                    .expect("submitting transaction code should succeed"),
                    _ => panic!("unexpected pre-authorized issuance flow type received"),
                }
            }
            _ => {
                panic!("unexpected issuance flow type received");
            }
        };

        // If the Credential Offer is by reference, check that both the `start()` and `start_pre_authorized_code_flow()`
        // fetched it while including the correct `Accept-Language` header, while the `start_authorization_code_flow`
        // omitted it.
        if let Some((mock_with_accept_language, mock_without_accept_language)) = &offer_mocks {
            mock_with_accept_language.assert_calls_async(2).await;
            mock_without_accept_language.assert_calls_async(1).await;
        }

        for issuance_session in issuance_sessions {
            let context = issuance_session.issuer_registration();
            assert_eq!(context.organization().display_name, "Mock issuer");
            assert_eq!(
                context.organization().description[0].translations[1].value,
                "Add digital documents to your wallet to share your details with other organizations."
            );
            assert_eq!(
                context.registration_certificate().to_vec().unwrap(),
                registration_certificate.certificate
            );
            let subject = context.access_certificate().to_distinguished_name().unwrap();
            assert_eq!(
                Some(&context.organization().identifier),
                subject.organization_identifier.as_ref()
            );

            // Check that the batch size from the Issuer Metadata was capped.
            assert_eq!(issuance_session.batch_size(), BATCH_SIZE_MAX);
        }
    }

    #[rstest]
    #[case::missing(0, false)]
    #[case::other_only(0, true)]
    #[case::multiple(2, false)]
    #[case::single(1, false)]
    #[case::single_with_other(1, true)]
    #[tokio::test]
    async fn start_registration_certificate_selection(
        #[case] registration_certificate_count: usize,
        #[case] has_other_issuer_info: bool,
    ) {
        let (
            _server,
            issuer_identifier,
            _issuer_trust_anchors,
            wrpac_trust_anchors,
            crl_verifier,
            registration_certificate,
        ) = start_httpmock_issuer(IssuerMetadataOptions {
            registration_certificate_count,
            has_other_issuer_info,
            ..IssuerMetadataOptions::default()
        })
        .await;
        let offer_url = CredentialOfferContainer::new_offer(CredentialOffer::new_pre_authorized(
            issuer_identifier,
            vec_nonempty![CONFIG_ID_MDOC.clone()].into(),
            "fake_pre_auth_code".to_string().into(),
            None,
        ))
        .to_credential_offer_url();
        let discovery = HttpIssuanceDiscovery::new(
            HttpClient::try_new(httpmock_reqwest_client_builder()).unwrap(),
            crl_verifier,
            registration_certificate.status_list_client,
        );
        let result = discovery
            .start(
                IssuanceDiscoveryParameters::new(
                    &offer_url,
                    CredentialSelection::All,
                    &MockWiaClient::new(),
                    &wrpac_trust_anchors,
                    &registration_certificate.trust_anchors,
                ),
                DEFAULT_UI_LANGUAGE.clone(),
                MOCK_WALLET_CLIENT_ID.to_string(),
                REDIRECT_URI.clone(),
            )
            .await;

        match registration_certificate_count {
            0 => assert_matches!(
                result,
                Err(WalletIssuanceError::IssuerRegistrationCertificate(
                    RegistrationCertificateError::Missing
                ))
            ),
            1 => assert_matches!(result, Ok(IssuanceFlow::PreAuthorizedCode { .. })),
            _ => assert_matches!(
                result,
                Err(WalletIssuanceError::IssuerRegistrationCertificate(
                    RegistrationCertificateError::Multiple
                ))
            ),
        }
    }

    #[rstest]
    #[case::only_offered_configurations(false)]
    #[case::before_credential_selection(true)]
    #[tokio::test]
    async fn start_authorizes_offer_before_selection(#[case] offer_sd_jwt: bool) {
        // Metadata advertises both formats, but the WRPRC only authorizes the mdoc.
        let (_server, issuer_identifier, _, wrpac_trust_anchors, crl_verifier, registration_certificate) =
            start_httpmock_issuer(IssuerMetadataOptions {
                registration_certificate: RegistrationCertificateScenario::MdocOnly,
                ..IssuerMetadataOptions::default()
            })
            .await;
        let mut config_ids = vec_nonempty![CONFIG_ID_MDOC.clone()];
        if offer_sd_jwt {
            config_ids.push(CONFIG_ID_SD_JWT.clone());
        }
        let offer_url = CredentialOfferContainer::new_offer(CredentialOffer::new_pre_authorized(
            issuer_identifier,
            config_ids.into(),
            "fake_pre_auth_code".to_string().into(),
            None,
        ))
        .to_credential_offer_url();
        let credential_kinds = HashSet::from([CredentialKindRef::new(Format::MsoMdoc, PID_ATTESTATION_TYPE)]);
        let selection = CredentialSelection::ByCredentialKind(&credential_kinds);
        let discovery = HttpIssuanceDiscovery::new(
            HttpClient::try_new(httpmock_reqwest_client_builder()).unwrap(),
            crl_verifier,
            registration_certificate.status_list_client,
        );

        let result = discovery
            .start(
                IssuanceDiscoveryParameters::new(
                    &offer_url,
                    selection,
                    &MockWiaClient::new(),
                    &wrpac_trust_anchors,
                    &registration_certificate.trust_anchors,
                ),
                DEFAULT_UI_LANGUAGE.clone(),
                MOCK_WALLET_CLIENT_ID.to_string(),
                REDIRECT_URI.clone(),
            )
            .await;

        if offer_sd_jwt {
            assert_matches!(
                result,
                Err(WalletIssuanceError::IssuerRegistrationCertificate(
                    RegistrationCertificateError::Authorization(
                        RegistrationCertificateAuthorizationError::UnauthorizedCredentialKind(kind)
                    )
                )) if kind == CredentialKind::new(Format::SdJwt, PID_ATTESTATION_TYPE.to_string())
            );
        } else {
            assert_matches!(result, Ok(IssuanceFlow::PreAuthorizedCode { .. }));
        }
    }

    #[tokio::test]
    async fn start_issuer_authorization_unsupported_format() {
        let (_, result) = start_check_metadata(
            |issuer, mut metadata| {
                metadata
                    .credential_configurations_supported
                    .get_mut(&*CONFIG_ID_MDOC)
                    .unwrap()
                    .format = CredentialFormat::Other {
                    format: "unknown".to_string(),
                };
                default_signed_metadata()(issuer, metadata)
            },
            true,
            true,
        )
        .await;

        assert_matches!(
            result,
            Err(WalletIssuanceError::UnsupportedOfferedCredentialConfiguration(id)) if id == *CONFIG_ID_MDOC
        );
    }

    #[tokio::test]
    async fn start_missing_query() {
        let discovery = mock_discovery();
        let offer_url = Url::parse("openid-credential-offer://").unwrap();

        let result = discovery
            .start(
                IssuanceDiscoveryParameters::new(
                    &offer_url,
                    CredentialSelection::All,
                    &MockWiaClient::new(),
                    &TrustAnchors::empty(),
                    &TrustAnchors::empty(),
                ),
                DEFAULT_UI_LANGUAGE.clone(),
                MOCK_WALLET_CLIENT_ID.to_string(),
                REDIRECT_URI.clone(),
            )
            .await;

        assert_matches!(result, Err(WalletIssuanceError::MissingCredentialOfferQuery));
    }

    #[tokio::test]
    async fn start_deserialization_error() {
        let discovery = mock_discovery();
        let offer_url = Url::parse("openid-credential-offer://?credential_offer=invalid_json").unwrap();

        let result = discovery
            .start(
                IssuanceDiscoveryParameters::new(
                    &offer_url,
                    CredentialSelection::All,
                    &MockWiaClient::new(),
                    &TrustAnchors::empty(),
                    &TrustAnchors::empty(),
                ),
                DEFAULT_UI_LANGUAGE.clone(),
                MOCK_WALLET_CLIENT_ID.to_string(),
                REDIRECT_URI.clone(),
            )
            .await;

        assert_matches!(result, Err(WalletIssuanceError::CredentialOfferDeserialization(_)));
    }

    #[rstest]
    #[tokio::test]
    async fn start_credential_offer_http_error(
        #[values(
            /// 500,
            StatusCode::INTERNAL_SERVER_ERROR,
            /// 404,
            StatusCode::NOT_FOUND,
            /// 200_empty_body,
            StatusCode::OK,
        )]
        status_code: StatusCode,
    ) {
        let server = MockServer::start_async().await;

        server
            .mock_async(|when, then| {
                when.method(GET).path("/credential_offer");

                then.status(status_code);
            })
            .await;

        // Construct a by-reference Credential Offer that contains a URL which does not serve a Credential Offer.
        let offer_url = CredentialOfferContainer::new_uri(server.url("/credential_offer").parse().unwrap())
            .to_credential_offer_url();

        let discovery = mock_discovery();

        let error = discovery
            .start(
                IssuanceDiscoveryParameters::new(
                    &offer_url,
                    CredentialSelection::All,
                    &MockWiaClient::new(),
                    &TrustAnchors::empty(),
                    &TrustAnchors::empty(),
                ),
                DEFAULT_UI_LANGUAGE.clone(),
                MOCK_WALLET_CLIENT_ID.to_string(),
                REDIRECT_URI.clone(),
            )
            .await
            .expect_err("starting issuance should fail");

        if status_code == StatusCode::NOT_FOUND {
            assert_matches!(error, WalletIssuanceError::PreAuthorizedCodeInvalid);
        } else {
            assert_matches!(error, WalletIssuanceError::CredentialOfferHttp(_));
        }
    }

    #[tokio::test]
    async fn start_credential_offer_unknown_grants_error() {
        let server = MockServer::start_async().await;
        let credential_issuer = server.base_url().parse::<IssuerIdentifier>().unwrap();

        // Construct a Credential Offer URL with only unknown grant types.
        let credential_offer = json!({
            "credential_issuer": credential_issuer.as_ref(),
            "credential_configuration_ids": [CONFIG_ID_MDOC.as_ref()],
            "grants": {
                "foo": {
                    "key": "value"
                },
                "bar": {
                    "something": 123
                }
            }
        });
        let mut offer_url = Url::parse("openid-credential-offer://").unwrap();
        offer_url
            .query_pairs_mut()
            .append_pair("credential_offer", &serde_json::to_string(&credential_offer).unwrap());

        let discovery = mock_discovery();

        let result = discovery
            .start(
                IssuanceDiscoveryParameters::new(
                    &offer_url,
                    CredentialSelection::All,
                    &MockWiaClient::new(),
                    &TrustAnchors::empty(),
                    &TrustAnchors::empty(),
                ),
                DEFAULT_UI_LANGUAGE.clone(),
                MOCK_WALLET_CLIENT_ID.to_string(),
                REDIRECT_URI.clone(),
            )
            .await;

        assert_matches!(
            result,
            Err(WalletIssuanceError::CredentialOfferUnknownGrants(grant_types))
                if grant_types.iter().sorted().eq(["bar", "foo"])
        );
    }

    #[rstest]
    #[case::no_grants(None, false, Some(vec!["implicit"]), GrantType::AuthorizationCode)]
    #[case::authorization_code(
        Some(GrantType::AuthorizationCode),
        false,
        Some(vec!["urn:ietf:params:oauth:grant-type:pre-authorized_code"]),
        GrantType::AuthorizationCode
    )]
    #[case::authorization_code_named_server(
        Some(GrantType::AuthorizationCode),
        true,
        Some(vec!["urn:ietf:params:oauth:grant-type:pre-authorized_code"]),
        GrantType::AuthorizationCode
    )]
    #[case::pre_authorized_code(
        Some(GrantType::PreAuthorizedCode),
        false,
        Some(vec!["authorization_code"]),
        GrantType::PreAuthorizedCode
    )]
    #[case::pre_authorized_code_named_server(
        Some(GrantType::PreAuthorizedCode),
        true,
        Some(vec!["authorization_code"]),
        GrantType::PreAuthorizedCode
    )]
    #[case::pre_authorized_code_no_grant_types(
        Some(GrantType::PreAuthorizedCode),
        false,
        None,
        GrantType::PreAuthorizedCode
    )]
    #[tokio::test]
    async fn start_grant_type_not_supported_error(
        #[case] offer_grant_type: Option<GrantType>,
        #[case] offer_names_authorization_server: bool,
        #[case] grant_types_supported: Option<Vec<&str>>,
        #[case] expected_grant_type: GrantType,
    ) {
        let server = MockServer::start_async().await;

        // Have the OAuth Authorization Server metadata announce the supported grant types of this case, if any.
        let (credential_issuer, wrpac_trust_anchors, crl_verifier, registration_certificate) =
            httpmock_issuer_add_metadata(
                &server,
                IssuerMetadataOptions {
                    grant_types_supported: grant_types_supported.as_deref(),
                    ..IssuerMetadataOptions::default()
                },
                default_signed_metadata(),
            )
            .await;

        // Construct a Credential Offer that contains the grant of this case, if any, which may name the Credential
        // Issuer as its Authorization Server.
        let authorization_server = offer_names_authorization_server.then(|| credential_issuer.clone());
        let grants = offer_grant_type.map(|grant_type| match grant_type {
            GrantType::AuthorizationCode => Grants {
                authorization_code: Some(GrantAuthorizationCode {
                    issuer_state: None,
                    authorization_server,
                }),
                ..Grants::default()
            },
            GrantType::PreAuthorizedCode => Grants {
                pre_authorized_code: Some(GrantPreAuthorizedCode {
                    pre_authorized_code: "code".to_string().into(),
                    tx_code: None,
                    authorization_server,
                }),
                ..Grants::default()
            },
        });
        let credential_offer = CredentialOffer {
            credential_issuer,
            credential_configuration_ids: vec_nonempty![CONFIG_ID_MDOC.clone()].into(),
            grants,
        };
        let offer_url = CredentialOfferContainer::new_offer(credential_offer).to_credential_offer_url();

        let discovery = HttpIssuanceDiscovery::new(
            HttpClient::try_new(httpmock_reqwest_client_builder()).unwrap(),
            crl_verifier,
            registration_certificate.status_list_client.clone(),
        );

        let result = discovery
            .start(
                IssuanceDiscoveryParameters::new(
                    &offer_url,
                    CredentialSelection::All,
                    &MockWiaClient::new(),
                    &wrpac_trust_anchors,
                    &registration_certificate.trust_anchors,
                ),
                DEFAULT_UI_LANGUAGE.clone(),
                MOCK_WALLET_CLIENT_ID.to_string(),
                REDIRECT_URI.clone(),
            )
            .await;

        assert_matches!(
            result,
            Err(WalletIssuanceError::GrantTypeNotSupported(grant_type)) if grant_type == expected_grant_type
        );
    }

    async fn start_check_metadata<'a>(
        to_signed_metadata: impl FnOnce(IssuerIdentifier, IssuerMetadata) -> SignedIssuerMetadataPayload<'a>,
        use_trust_anchors: bool,
        with_crl: bool,
    ) -> (
        IssuerIdentifier,
        Result<
            IssuanceFlow<HttpAuthorizationSession, HttpTransactionCodeSession, HttpIssuanceSession>,
            WalletIssuanceError,
        >,
    ) {
        let server = MockServer::start_async().await;

        // Setup simple metadata server
        let (credential_issuer, wrpac_trust_anchors, mock_crl_verifier, registration_certificate) =
            httpmock_issuer_add_metadata(
                &server,
                IssuerMetadataOptions {
                    with_crl,
                    ..IssuerMetadataOptions::default()
                },
                to_signed_metadata,
            )
            .await;

        // Construct a Credential Offer
        let credential_offer = CredentialOffer {
            credential_issuer: credential_issuer.clone(),
            credential_configuration_ids: vec_nonempty![CONFIG_ID_MDOC.clone()].into(),
            grants: None,
        };
        let offer_url = CredentialOfferContainer::new_offer(credential_offer).to_credential_offer_url();

        // Start discovery
        let http_client = HttpClient::try_new(httpmock_reqwest_client_builder()).unwrap();
        let trust_anchors = if use_trust_anchors {
            wrpac_trust_anchors
        } else {
            TrustAnchors::empty()
        };
        let result = HttpIssuanceDiscovery::new(
            http_client,
            mock_crl_verifier,
            registration_certificate.status_list_client,
        )
        .start(
            IssuanceDiscoveryParameters::new(
                &offer_url,
                CredentialSelection::All,
                &MockWiaClient::new(),
                &trust_anchors,
                &registration_certificate.trust_anchors,
            ),
            DEFAULT_UI_LANGUAGE.clone(),
            MOCK_WALLET_CLIENT_ID.to_string(),
            REDIRECT_URI.clone(),
        )
        .await;
        (credential_issuer, result)
    }

    #[tokio::test]
    async fn start_cwt_registration_certificate() {
        let (
            _server,
            issuer_identifier,
            _issuer_trust_anchors,
            wrpac_trust_anchors,
            crl_verifier,
            registration_certificate,
        ) = start_httpmock_issuer(IssuerMetadataOptions {
            registration_certificate: RegistrationCertificateScenario::Cwt,
            ..IssuerMetadataOptions::default()
        })
        .await;
        let offer_url = CredentialOfferContainer::new_offer(CredentialOffer::new_pre_authorized(
            issuer_identifier,
            vec_nonempty![CONFIG_ID_MDOC.clone()].into(),
            "fake_pre_auth_code".to_string().into(),
            None,
        ))
        .to_credential_offer_url();
        let discovery = HttpIssuanceDiscovery::new(
            HttpClient::try_new(httpmock_reqwest_client_builder()).unwrap(),
            crl_verifier,
            registration_certificate.status_list_client,
        );
        let result = discovery
            .start(
                IssuanceDiscoveryParameters::new(
                    &offer_url,
                    CredentialSelection::All,
                    &MockWiaClient::new(),
                    &wrpac_trust_anchors,
                    &registration_certificate.trust_anchors,
                ),
                DEFAULT_UI_LANGUAGE.clone(),
                MOCK_WALLET_CLIENT_ID.to_string(),
                REDIRECT_URI.clone(),
            )
            .await;

        let IssuanceFlow::PreAuthorizedCode {
            flow: PreAuthorizedIssuanceFlow::Issuance { issuance_session },
        } = result.unwrap()
        else {
            panic!("expected pre-authorized flow without transaction code");
        };
        let context = issuance_session.issuer_registration();
        assert_eq!(context.organization().display_name, "Mock issuer");
        assert_eq!(
            context.registration_certificate().to_vec().unwrap(),
            registration_certificate.certificate
        );
    }

    #[rstest]
    #[case::wrong_subject(RegistrationCertificateScenario::WrongSubject)]
    #[case::expired(RegistrationCertificateScenario::Expired)]
    #[case::invalid_payload(RegistrationCertificateScenario::InvalidPayload)]
    #[case::revoked(RegistrationCertificateScenario::Revoked)]
    #[case::untrusted_status_list(RegistrationCertificateScenario::UntrustedStatusList)]
    #[case::missing_issuance_scope(RegistrationCertificateScenario::MissingProvidesAttestations)]
    #[case::empty_issuance_scope(RegistrationCertificateScenario::EmptyProvidesAttestations)]
    #[case::unauthorized_issuance(RegistrationCertificateScenario::SdJwtOnly)]
    #[tokio::test]
    async fn start_invalid_registration_certificate(#[case] scenario: RegistrationCertificateScenario) {
        let server = MockServer::start_async().await;
        // No downstream request should be made when issuer authentication fails.
        let downstream = server
            .mock_async(|when, then| {
                when.path_excludes("/.well-known/openid-credential-issuer");
                then.status(500);
            })
            .await;
        let (credential_issuer, wrpac_trust_anchors, crl_verifier, registration_certificate) =
            httpmock_issuer_add_metadata(
                &server,
                IssuerMetadataOptions {
                    registration_certificate: scenario,
                    ..IssuerMetadataOptions::default()
                },
                default_signed_metadata(),
            )
            .await;
        let offer_url = CredentialOfferContainer::new_offer(CredentialOffer::new_pre_authorized(
            credential_issuer,
            vec_nonempty![CONFIG_ID_MDOC.clone()].into(),
            "fake_pre_auth_code".to_string().into(),
            None,
        ))
        .to_credential_offer_url();
        let discovery = HttpIssuanceDiscovery::new(
            HttpClient::try_new(httpmock_reqwest_client_builder()).unwrap(),
            crl_verifier,
            registration_certificate.status_list_client,
        );
        let error = discovery
            .start(
                IssuanceDiscoveryParameters::new(
                    &offer_url,
                    CredentialSelection::All,
                    &MockWiaClient::new(),
                    &wrpac_trust_anchors,
                    &registration_certificate.trust_anchors,
                ),
                DEFAULT_UI_LANGUAGE.clone(),
                MOCK_WALLET_CLIENT_ID.to_string(),
                REDIRECT_URI.clone(),
            )
            .await
            .unwrap_err();
        match scenario {
            RegistrationCertificateScenario::WrongSubject => {
                assert_matches!(
                    error,
                    WalletIssuanceError::IssuerRegistrationCertificate(RegistrationCertificateError::Binding(
                        RegistrationCertificateValidationError::SubjectIdentifierMismatch {
                            field: "organizationIdentifier"
                        }
                    ))
                );
            }
            RegistrationCertificateScenario::Expired | RegistrationCertificateScenario::InvalidPayload => {
                assert_matches!(
                    error,
                    WalletIssuanceError::IssuerRegistrationCertificate(RegistrationCertificateError::Envelope(_))
                );
            }
            RegistrationCertificateScenario::Revoked => {
                assert_matches!(
                    error,
                    WalletIssuanceError::IssuerRegistrationCertificate(RegistrationCertificateError::Status(
                        RegistrationCertificateStatusValidationError::NotValid
                    ))
                );
            }
            RegistrationCertificateScenario::UntrustedStatusList => {
                assert_matches!(
                    error,
                    WalletIssuanceError::IssuerRegistrationCertificate(RegistrationCertificateError::Status(
                        RegistrationCertificateStatusValidationError::InvalidStatusListReference
                    ))
                );
            }
            RegistrationCertificateScenario::MissingProvidesAttestations => {
                assert_matches!(
                    error,
                    WalletIssuanceError::IssuerRegistrationCertificate(RegistrationCertificateError::Authorization(
                        RegistrationCertificateAuthorizationError::MissingProvidesAttestations
                    ))
                );
            }
            RegistrationCertificateScenario::EmptyProvidesAttestations | RegistrationCertificateScenario::SdJwtOnly => {
                assert_matches!(
                    error,
                    WalletIssuanceError::IssuerRegistrationCertificate(RegistrationCertificateError::Authorization(
                        RegistrationCertificateAuthorizationError::UnauthorizedCredentialKind(kind)
                    )) if kind == CredentialKind::new(Format::MsoMdoc, PID_ATTESTATION_TYPE.to_string())
                );
            }
            _ => panic!("expected an invalid registration certificate scenario"),
        }
        downstream.assert_calls_async(0).await;
    }

    #[tokio::test]
    async fn start_untrusted_registration_certificate() {
        let server = MockServer::start_async().await;
        let downstream = server
            .mock_async(|when, then| {
                when.path_excludes("/.well-known/openid-credential-issuer");
                then.status(500);
            })
            .await;
        let (credential_issuer, wrpac_trust_anchors, crl_verifier, registration_certificate) =
            httpmock_issuer_add_metadata(&server, IssuerMetadataOptions::default(), default_signed_metadata()).await;
        let offer_url = CredentialOfferContainer::new_offer(CredentialOffer::new_pre_authorized(
            credential_issuer,
            vec_nonempty![CONFIG_ID_MDOC.clone()].into(),
            "fake_pre_auth_code".to_string().into(),
            None,
        ))
        .to_credential_offer_url();
        let discovery = HttpIssuanceDiscovery::new(
            HttpClient::try_new(httpmock_reqwest_client_builder()).unwrap(),
            crl_verifier,
            registration_certificate.status_list_client,
        );
        let error = discovery
            .start(
                IssuanceDiscoveryParameters::new(
                    &offer_url,
                    CredentialSelection::All,
                    &MockWiaClient::new(),
                    &wrpac_trust_anchors,
                    &TrustAnchors::empty(),
                ),
                DEFAULT_UI_LANGUAGE.clone(),
                MOCK_WALLET_CLIENT_ID.to_string(),
                REDIRECT_URI.clone(),
            )
            .await
            .unwrap_err();

        assert_matches!(
            error,
            WalletIssuanceError::IssuerRegistrationCertificate(RegistrationCertificateError::Envelope(_))
        );
        downstream.assert_calls_async(0).await;
    }

    #[tokio::test]
    async fn start_untrusted_metadata() {
        let (_, result) = start_check_metadata(default_signed_metadata(), false, true).await;

        assert_matches!(
            result,
            Err(WalletIssuanceError::CredentialIssuerMetadataVerify(
                JwtX5cVerifyError::CertificateValidation(_)
            ))
        );
    }

    #[tokio::test]
    async fn start_metadata_with_crl_fails_without_distribution_point() {
        let (_, result) = start_check_metadata(default_signed_metadata(), true, false).await;

        assert_matches!(
            result,
            Err(WalletIssuanceError::CredentialIssuerMetadataVerify(
                JwtX5cVerifyError::CertificateCrlValidation(CertificateCrlVerificationError::NoCrlDistributionPoint)
            ))
        );
    }

    #[tokio::test]
    async fn start_expired_metadata() {
        let (_, result) = start_check_metadata(custom_signed_metadata(None, None, true), true, true).await;

        assert_matches!(
            result,
            Err(WalletIssuanceError::CredentialIssuerMetadataVerify(
                JwtX5cVerifyError::JwtVerify(JwtVerifyError::Validation(_))
            ))
        );
    }

    #[tokio::test]
    async fn start_metadata_issuer_mismatch() {
        let different_identifier = IssuerIdentifier::try_new("https://example.com/totally_different".into()).unwrap();
        let (offered_identifier, result) = start_check_metadata(
            custom_signed_metadata(Some(different_identifier.clone()), None, false),
            true,
            true,
        )
        .await;

        assert_matches!(
            result,
            Err(WalletIssuanceError::CredentialIssuerMetadataIdentifierMismatch{
                expected, received
            }) if *expected == offered_identifier && *received == different_identifier
        );
    }

    #[tokio::test]
    async fn start_metadata_jwt_issuer_mismatch() {
        let different_identifier = IssuerIdentifier::try_new("https://example.com/totally_different".into()).unwrap();
        let (offered_identifier, result) = start_check_metadata(
            custom_signed_metadata(None, Some(different_identifier.clone()), false),
            true,
            true,
        )
        .await;

        assert_matches!(
            result,
            Err(WalletIssuanceError::CredentialIssuerMetadataIdentifierMismatch{
                expected, received
            }) if *expected == offered_identifier && *received == different_identifier
        );
    }

    #[tokio::test]
    async fn start_authorization_server_mismatch_error() {
        let (
            _server,
            issuer_identifier,
            _issuer_trust_anchors,
            wrpac_trust_anchors,
            crl_verifier,
            registration_certificate,
        ) = start_httpmock_issuer(IssuerMetadataOptions::default()).await;

        // Construct a Pre-Authorized Code Credential Offer with an unknown Authorization Server.
        let credential_offer = CredentialOffer {
            credential_issuer: issuer_identifier.clone(),
            credential_configuration_ids: vec_nonempty![CONFIG_ID_MDOC.clone()].into(),
            grants: Some(Grants {
                pre_authorized_code: Some(GrantPreAuthorizedCode {
                    pre_authorized_code: "code".to_string().into(),
                    tx_code: None,
                    authorization_server: Some("https://auth.example.com".parse().unwrap()),
                }),
                ..Grants::default()
            }),
        };
        let offer_url = CredentialOfferContainer::new_offer(credential_offer).to_credential_offer_url();

        let discovery = HttpIssuanceDiscovery::new(
            HttpClient::try_new(httpmock_reqwest_client_builder()).unwrap(),
            crl_verifier,
            registration_certificate.status_list_client.clone(),
        );

        let result = discovery
            .start(
                IssuanceDiscoveryParameters::new(
                    &offer_url,
                    CredentialSelection::All,
                    &MockWiaClient::new(),
                    &wrpac_trust_anchors,
                    &registration_certificate.trust_anchors,
                ),
                DEFAULT_UI_LANGUAGE.clone(),
                MOCK_WALLET_CLIENT_ID.to_string(),
                REDIRECT_URI.clone(),
            )
            .await;

        assert_matches!(
            result,
            Err(WalletIssuanceError::AuthorizationServerMismatch(auth_server, metadata_auth_servers))
                if auth_server.as_ref().as_ref() == "https://auth.example.com" &&
                    metadata_auth_servers.iter().eq([&issuer_identifier])
        );
    }

    /// The OAuth metadata that a mock Authorization Server serves, which determines whether it can be used for a
    /// Credential Offer with an Authorization Code grant.
    #[derive(Debug, Clone, Copy)]
    enum AuthorizationServerScenario {
        Usable,
        /// The OAuth metadata cannot be fetched.
        Unavailable,
        /// Only the Pre-Authorized Code grant type is supported.
        PreAuthorizedCodeOnly,
        /// Attestation-Based Client Authentication is not supported.
        NoClientAttestation,
        /// There is no PAR endpoint, which results in an error that is not expected.
        NoParEndpoint,
    }

    /// Add an Authorization Server with `name` as its path to the mock server, which serves the OAuth metadata of the
    /// scenario after the delay. Its authorization endpoint is `/{name}/authorize` and its PAR endpoint `/{name}/par`.
    async fn httpmock_add_authorization_server(
        server: &MockServer,
        name: &str,
        scenario: AuthorizationServerScenario,
        delay: Duration,
    ) -> IssuerIdentifier {
        let authorization_server = server.url(format!("/{name}")).parse::<IssuerIdentifier>().unwrap();

        let grant_types_supported: &[&str] = match scenario {
            AuthorizationServerScenario::PreAuthorizedCodeOnly => {
                &["urn:ietf:params:oauth:grant-type:pre-authorized_code"]
            }
            _ => DEFAULT_GRANT_TYPES_SUPPORTED,
        };
        let mut oauth_metadata_json = oauth_metadata_json(
            server,
            &authorization_server,
            &server.url(format!("/{name}/authorize")),
            &format!("/{name}"),
            Some(grant_types_supported),
            !matches!(scenario, AuthorizationServerScenario::NoClientAttestation),
        );
        if matches!(scenario, AuthorizationServerScenario::NoParEndpoint) {
            oauth_metadata_json
                .as_object_mut()
                .unwrap()
                .remove("pushed_authorization_request_endpoint");
        }

        server
            .mock_async(|when, then| {
                when.method(GET)
                    .path(format!("/.well-known/oauth-authorization-server/{name}"));

                let then = then.delay(delay);
                match scenario {
                    AuthorizationServerScenario::Unavailable => {
                        then.status(503);
                    }
                    _ => {
                        then.status(200)
                            .header(header::CONTENT_TYPE.as_str(), mime::APPLICATION_JSON.as_ref())
                            .json_body(oauth_metadata_json);
                    }
                }
            })
            .await;

        server
            .mock_async(|when, then| {
                when.method(POST).path(format!("/{name}/par"));

                then.status(201)
                    .header(header::CONTENT_TYPE.as_str(), mime::APPLICATION_JSON.as_ref())
                    .json_body(json!({
                        "request_uri": "urn:ietf:params:oauth:request_uri:mock-test-uri",
                        "expires_in": 60,
                    }));
            })
            .await;

        authorization_server
    }

    /// Start a mock issuer with an Authorization Server for each of the scenarios, which serves its OAuth metadata
    /// after the delay in milliseconds. These are named `as0`, `as1` and so on, and listed in that order in the Issuer
    /// Metadata. Then start issuance with a Credential Offer without grants, or, if `offer_authorization_server` is
    /// given, with an Authorization Code grant that names the Authorization Server at that index.
    async fn start_with_authorization_servers(
        authorization_servers: &[(AuthorizationServerScenario, u64)],
        offer_authorization_server: Option<usize>,
    ) -> Result<HttpAuthorizationSession, WalletIssuanceError> {
        let server = MockServer::start_async().await;

        let mut authorization_server_identifiers = Vec::new();
        for (index, (scenario, delay)) in authorization_servers.iter().enumerate() {
            let identifier = httpmock_add_authorization_server(
                &server,
                &format!("as{index}"),
                *scenario,
                Duration::from_millis(*delay),
            )
            .await;
            authorization_server_identifiers.push(identifier);
        }
        let authorization_server_identifiers = VecNonEmpty::try_from(authorization_server_identifiers).unwrap();

        let (credential_issuer, wrpac_trust_anchors, crl_verifier, registration_certificate) =
            httpmock_issuer_add_metadata(
                &server,
                IssuerMetadataOptions {
                    authorization_servers: Some(&authorization_server_identifiers),
                    ..IssuerMetadataOptions::default()
                },
                default_signed_metadata(),
            )
            .await;

        let grants = offer_authorization_server.map(|index| Grants {
            authorization_code: Some(GrantAuthorizationCode {
                issuer_state: None,
                authorization_server: Some(authorization_server_identifiers.as_ref()[index].clone()),
            }),
            ..Grants::default()
        });
        let credential_offer = CredentialOffer {
            credential_issuer,
            credential_configuration_ids: vec_nonempty![CONFIG_ID_MDOC.clone()].into(),
            grants,
        };
        let offer_url = CredentialOfferContainer::new_offer(credential_offer).to_credential_offer_url();

        HttpIssuanceDiscovery::new(
            HttpClient::try_new(httpmock_reqwest_client_builder()).unwrap(),
            crl_verifier,
            registration_certificate.status_list_client.clone(),
        )
        .start_authorization_code_flow(
            IssuanceDiscoveryParameters::new(
                &offer_url,
                CredentialSelection::All,
                &MockWiaClient::new(),
                &wrpac_trust_anchors,
                &registration_certificate.trust_anchors,
            ),
            MOCK_WALLET_CLIENT_ID.to_string(),
            REDIRECT_URI.clone(),
        )
        .await
    }

    #[rstest]
    #[case::first_usable(
        &[(AuthorizationServerScenario::Usable, 0), (AuthorizationServerScenario::PreAuthorizedCodeOnly, 0)],
        0
    )]
    #[case::last_usable(
        &[
            (AuthorizationServerScenario::NoParEndpoint, 0),
            (AuthorizationServerScenario::Unavailable, 0),
            (AuthorizationServerScenario::NoClientAttestation, 0),
            (AuthorizationServerScenario::Usable, 0),
        ],
        3
    )]
    #[case::fastest_usable(
        &[(AuthorizationServerScenario::Usable, 5000), (AuthorizationServerScenario::Usable, 0)],
        1
    )]
    #[case::pre_authorized_code_only_responds_first(
        &[(AuthorizationServerScenario::Usable, 100), (AuthorizationServerScenario::PreAuthorizedCodeOnly, 0)],
        0
    )]
    #[tokio::test]
    async fn start_selects_usable_authorization_server(
        #[case] authorization_servers: &[(AuthorizationServerScenario, u64)],
        #[case] expected_index: usize,
    ) {
        // Start issuance with a Credential Offer without grants and the Authorization Servers of this case, of which
        // at least one can be used.
        let authorization_session = start_with_authorization_servers(authorization_servers, None)
            .await
            .expect("starting issuance should succeed");

        // The authorization endpoint of the expected Authorization Server should be used.
        assert_eq!(
            authorization_session.auth_url().path(),
            format!("/as{expected_index}/authorize")
        );
    }

    #[rstest]
    #[case::critical_first(
        &[
            (AuthorizationServerScenario::Unavailable, 0),
            (AuthorizationServerScenario::PreAuthorizedCodeOnly, 0),
            (AuthorizationServerScenario::NoParEndpoint, 0),
        ],
        |error: &WalletIssuanceError| matches!(error, WalletIssuanceError::AuthorizationEndpoints(_))
    )]
    #[case::discovery_before_other(
        &[(AuthorizationServerScenario::PreAuthorizedCodeOnly, 0), (AuthorizationServerScenario::Unavailable, 0)],
        |error: &WalletIssuanceError| matches!(error, WalletIssuanceError::OauthDiscovery(_))
    )]
    #[case::candidate_order(
        &[
            (AuthorizationServerScenario::PreAuthorizedCodeOnly, 0),
            (AuthorizationServerScenario::NoClientAttestation, 0),
        ],
        |error: &WalletIssuanceError| matches!(
            error,
            WalletIssuanceError::GrantTypeNotSupported(GrantType::AuthorizationCode)
        )
    )]
    #[case::candidate_order_reversed(
        &[
            (AuthorizationServerScenario::NoClientAttestation, 0),
            (AuthorizationServerScenario::PreAuthorizedCodeOnly, 0),
        ],
        |error: &WalletIssuanceError| matches!(error, WalletIssuanceError::ClientAttestationMetadata(_))
    )]
    #[case::candidate_order_first_slowest(
        &[
            (AuthorizationServerScenario::NoClientAttestation, 100),
            (AuthorizationServerScenario::PreAuthorizedCodeOnly, 0),
        ],
        |error: &WalletIssuanceError| matches!(error, WalletIssuanceError::ClientAttestationMetadata(_))
    )]
    #[tokio::test]
    async fn start_no_usable_authorization_server_error(
        #[case] authorization_servers: &[(AuthorizationServerScenario, u64)],
        #[case] is_expected_error: fn(&WalletIssuanceError) -> bool,
    ) {
        // Start issuance with a Credential Offer without grants and the Authorization Servers of this case, none of
        // which can be used.
        let error = start_with_authorization_servers(authorization_servers, None)
            .await
            .expect_err("starting issuance should fail");

        assert!(is_expected_error(&error), "unexpected error: {error}");
    }

    #[tokio::test]
    async fn start_named_authorization_server() {
        // Start issuance with a Credential Offer that names the second of two usable Authorization Servers, while the
        // first one responds sooner.
        let authorization_session = start_with_authorization_servers(
            &[
                (AuthorizationServerScenario::Usable, 0),
                (AuthorizationServerScenario::Usable, 100),
            ],
            Some(1),
        )
        .await
        .expect("starting issuance should succeed");

        // The authorization endpoint of the named Authorization Server should be used.
        assert_eq!(authorization_session.auth_url().path(), "/as1/authorize");
    }

    #[tokio::test]
    async fn start_named_authorization_server_not_usable_error() {
        // Start issuance with a Credential Offer that names the second Authorization Server, which does not support
        // the Authorization Code grant, while the first one does.
        let error = start_with_authorization_servers(
            &[
                (AuthorizationServerScenario::Usable, 0),
                (AuthorizationServerScenario::PreAuthorizedCodeOnly, 0),
            ],
            Some(1),
        )
        .await
        .expect_err("starting issuance should fail");

        assert_matches!(
            error,
            WalletIssuanceError::GrantTypeNotSupported(GrantType::AuthorizationCode)
        );
    }

    #[tokio::test]
    async fn start_missing_credential_config_id_error() {
        let (
            _server,
            issuer_identifier,
            _issuer_trust_anchors,
            wrpac_trust_anchors,
            crl_verifier,
            registration_certificate,
        ) = start_httpmock_issuer(IssuerMetadataOptions::default()).await;

        // Construct a Pre-Authorized Code Credential Offer with Credential Configurations ID that are not in the Issuer
        // Metadata.
        let credential_offer = CredentialOffer {
            credential_issuer: issuer_identifier,
            credential_configuration_ids: vec_nonempty![
                "other_id".to_string().into(),
                CONFIG_ID_MDOC.clone(),
                "another_id".to_string().into()
            ]
            .into(),
            grants: Some(Grants::new_pre_authorized(
                "fake_pre_auth_code".to_string().into(),
                None,
            )),
        };
        let offer_url = CredentialOfferContainer::new_offer(credential_offer).to_credential_offer_url();

        let discovery = HttpIssuanceDiscovery::new(
            HttpClient::try_new(httpmock_reqwest_client_builder()).unwrap(),
            crl_verifier,
            registration_certificate.status_list_client.clone(),
        );

        let result = discovery
            .start(
                IssuanceDiscoveryParameters::new(
                    &offer_url,
                    CredentialSelection::All,
                    &MockWiaClient::new(),
                    &wrpac_trust_anchors,
                    &registration_certificate.trust_anchors,
                ),
                DEFAULT_UI_LANGUAGE.clone(),
                MOCK_WALLET_CLIENT_ID.to_string(),
                REDIRECT_URI.clone(),
            )
            .await;

        assert_matches!(
            result,
            Err(WalletIssuanceError::MissingCredentialConfigId(config_ids))
                if config_ids.iter().map(CredentialConfigurationId::as_ref).sorted().eq(["another_id", "other_id"])
        );
    }

    #[tokio::test]
    async fn start_no_nonce_endpoint_error() {
        // Starting issuance when the issuer metadata indicates that key binding is mandatory, yet offers no nonce
        // endpoint should fail.
        let (
            _server,
            issuer_identifier,
            _issuer_trust_anchors,
            wrpac_trust_anchors,
            crl_verifier,
            registration_certificate,
        ) = start_httpmock_issuer(IssuerMetadataOptions {
            has_nonce_endpoint: false,
            ..IssuerMetadataOptions::default()
        })
        .await;

        let offer_url = CredentialOfferContainer::new_offer(CredentialOffer::new_pre_authorized(
            issuer_identifier,
            vec_nonempty![CONFIG_ID_MDOC.clone()].into(),
            "fake_pre_auth_code".to_string().into(),
            None,
        ))
        .to_credential_offer_url();

        let discovery = HttpIssuanceDiscovery::new(
            HttpClient::try_new(httpmock_reqwest_client_builder()).unwrap(),
            crl_verifier,
            registration_certificate.status_list_client.clone(),
        );

        let error = discovery
            .start(
                IssuanceDiscoveryParameters::new(
                    &offer_url,
                    CredentialSelection::All,
                    &MockWiaClient::new(),
                    &wrpac_trust_anchors,
                    &registration_certificate.trust_anchors,
                ),
                DEFAULT_UI_LANGUAGE.clone(),
                MOCK_WALLET_CLIENT_ID.to_string(),
                REDIRECT_URI.clone(),
            )
            .await
            .expect_err("starting issuance should fail");

        assert_matches!(error, WalletIssuanceError::NoNonceEndpoint);

        // When key binding is not mandatory however, the nonce endpoint can be absent.
        let (
            _server,
            issuer_identifier,
            _issuer_trust_anchors,
            wrpac_trust_anchors,
            crl_verifier,
            registration_certificate,
        ) = start_httpmock_issuer(IssuerMetadataOptions {
            has_nonce_endpoint: false,
            key_binding: KeyBinding::NotRequired,
            ..IssuerMetadataOptions::default()
        })
        .await;

        let offer_url = CredentialOfferContainer::new_offer(CredentialOffer::new_pre_authorized(
            issuer_identifier,
            vec_nonempty![CONFIG_ID_MDOC.clone()].into(),
            "fake_pre_auth_code".to_string().into(),
            None,
        ))
        .to_credential_offer_url();

        let discovery = HttpIssuanceDiscovery::new(
            HttpClient::try_new(httpmock_reqwest_client_builder()).unwrap(),
            crl_verifier,
            registration_certificate.status_list_client.clone(),
        );
        let _flow = discovery
            .start(
                IssuanceDiscoveryParameters::new(
                    &offer_url,
                    CredentialSelection::All,
                    &MockWiaClient::new(),
                    &wrpac_trust_anchors,
                    &registration_certificate.trust_anchors,
                ),
                DEFAULT_UI_LANGUAGE.clone(),
                MOCK_WALLET_CLIENT_ID.to_string(),
                REDIRECT_URI.clone(),
            )
            .await
            .expect("starting issuance should succeed");
    }

    #[tokio::test]
    async fn start_attestation_proof_type_unsupported_error() {
        // Starting issuance when the issuer metadata indicates that key binding is mandatory, but only supports the
        // "jwt" proof type should fail.
        let (
            _server,
            issuer_identifier,
            _issuer_trust_anchors,
            wrpac_trust_anchors,
            crl_verifier,
            registration_certificate,
        ) = start_httpmock_issuer(IssuerMetadataOptions {
            key_binding: KeyBinding::JwtProofType,
            ..IssuerMetadataOptions::default()
        })
        .await;

        let offer_url = CredentialOfferContainer::new_offer(CredentialOffer::new_pre_authorized(
            issuer_identifier,
            vec_nonempty![CONFIG_ID_MDOC.clone()].into(),
            "fake_pre_auth_code".to_string().into(),
            None,
        ))
        .to_credential_offer_url();

        let discovery = HttpIssuanceDiscovery::new(
            HttpClient::try_new(httpmock_reqwest_client_builder()).unwrap(),
            crl_verifier,
            registration_certificate.status_list_client.clone(),
        );

        let error = discovery
            .start(
                IssuanceDiscoveryParameters::new(
                    &offer_url,
                    CredentialSelection::All,
                    &MockWiaClient::new(),
                    &wrpac_trust_anchors,
                    &registration_certificate.trust_anchors,
                ),
                DEFAULT_UI_LANGUAGE.clone(),
                MOCK_WALLET_CLIENT_ID.to_string(),
                REDIRECT_URI.clone(),
            )
            .await
            .expect_err("starting issuance should fail");

        assert_matches!(
            error,
            WalletIssuanceError::AttestationProofTypeUnsupported(id) if id == vec_nonempty![CONFIG_ID_MDOC.clone()]
        );

        // When key binding is not mandatory however, starting issuance should succeed.
        let (
            _server,
            issuer_identifier,
            _issuer_trust_anchors,
            wrpac_trust_anchors,
            crl_verifier,
            registration_certificate,
        ) = start_httpmock_issuer(IssuerMetadataOptions {
            key_binding: KeyBinding::NotRequired,
            ..IssuerMetadataOptions::default()
        })
        .await;

        let offer_url = CredentialOfferContainer::new_offer(CredentialOffer::new_pre_authorized(
            issuer_identifier,
            vec_nonempty![CONFIG_ID_MDOC.clone()].into(),
            "fake_pre_auth_code".to_string().into(),
            None,
        ))
        .to_credential_offer_url();

        let discovery = HttpIssuanceDiscovery::new(
            HttpClient::try_new(httpmock_reqwest_client_builder()).unwrap(),
            crl_verifier,
            registration_certificate.status_list_client.clone(),
        );
        let _flow = discovery
            .start(
                IssuanceDiscoveryParameters::new(
                    &offer_url,
                    CredentialSelection::All,
                    &MockWiaClient::new(),
                    &wrpac_trust_anchors,
                    &registration_certificate.trust_anchors,
                ),
                DEFAULT_UI_LANGUAGE.clone(),
                MOCK_WALLET_CLIENT_ID.to_string(),
                REDIRECT_URI.clone(),
            )
            .await
            .expect("starting issuance should succeed");
    }

    #[tokio::test]
    async fn start_credential_kind_not_offered_error() {
        // Starting issuance when the caller requests credential kinds that are not offered should fail.
        let (
            _server,
            issuer_identifier,
            _issuer_trust_anchors,
            wrpac_trust_anchors,
            crl_verifier,
            registration_certificate,
        ) = start_httpmock_issuer(IssuerMetadataOptions::default()).await;

        let offer_url = CredentialOfferContainer::new_offer(CredentialOffer::new_pre_authorized(
            issuer_identifier,
            vec_nonempty![CONFIG_ID_SD_JWT.clone(), CONFIG_ID_MDOC.clone()].into(),
            "fake_pre_auth_code".to_string().into(),
            None,
        ))
        .to_credential_offer_url();

        let discovery = HttpIssuanceDiscovery::new(
            HttpClient::try_new(httpmock_reqwest_client_builder()).unwrap(),
            crl_verifier,
            registration_certificate.status_list_client.clone(),
        );

        let requested_kinds = HashSet::from([
            CredentialKind::new(Format::MsoMdoc, "unknown_doc_type".to_string()),
            CredentialKind::new(Format::SdJwt, "unknown_vct".to_string()),
        ]);
        let error = discovery
            .start(
                IssuanceDiscoveryParameters::new(
                    &offer_url,
                    CredentialSelection::ByCredentialKind(
                        &requested_kinds.iter().map(CredentialKind::as_ref).collect(),
                    ),
                    &MockWiaClient::new(),
                    &wrpac_trust_anchors,
                    &registration_certificate.trust_anchors,
                ),
                DEFAULT_UI_LANGUAGE.clone(),
                MOCK_WALLET_CLIENT_ID.to_string(),
                REDIRECT_URI.clone(),
            )
            .await
            .expect_err("starting issuance should fail");

        let offered_kinds = vec![
            CredentialKind::new(Format::SdJwt, PID_ATTESTATION_TYPE.to_string()),
            CredentialKind::new(Format::MsoMdoc, PID_ATTESTATION_TYPE.to_string()),
        ];
        assert_matches!(
            error,
            WalletIssuanceError::CredentialKindsNotOffered { requested, offered }
                if requested == requested_kinds && offered == offered_kinds
        );

        // Requesting at least one credential kind that is offered should succeed.
        let requested_kinds = HashSet::from([CredentialKindRef::new(Format::MsoMdoc, PID_ATTESTATION_TYPE)]);
        let _flow = discovery
            .start(
                IssuanceDiscoveryParameters::new(
                    &offer_url,
                    CredentialSelection::ByCredentialKind(&requested_kinds),
                    &MockWiaClient::new(),
                    &wrpac_trust_anchors,
                    &registration_certificate.trust_anchors,
                ),
                DEFAULT_UI_LANGUAGE.clone(),
                MOCK_WALLET_CLIENT_ID.to_string(),
                REDIRECT_URI.clone(),
            )
            .await
            .expect("starting issuance should succeed");
    }

    #[tokio::test]
    async fn start_no_attestation_based_client_auth_support_error() {
        // Starting issuance when the Authorization Server metadata does not advertise support for
        // Attestation-Based Client Authentication should fail.
        let (_server, issuer_identifier, _trust_anchor, wrpac_trust_anchors, crl_verifier, registration_certificate) =
            start_httpmock_issuer(IssuerMetadataOptions {
                has_client_attestation_support: false,
                ..IssuerMetadataOptions::default()
            })
            .await;

        let offer_url = CredentialOfferContainer::new_offer(CredentialOffer::new_pre_authorized(
            issuer_identifier,
            vec_nonempty![CONFIG_ID_MDOC.clone()].into(),
            "fake_pre_auth_code".to_string().into(),
            None,
        ))
        .to_credential_offer_url();

        let discovery = HttpIssuanceDiscovery::new(
            HttpClient::try_new(httpmock_reqwest_client_builder()).unwrap(),
            crl_verifier,
            registration_certificate.status_list_client.clone(),
        );

        let error = discovery
            .start(
                IssuanceDiscoveryParameters::new(
                    &offer_url,
                    CredentialSelection::All,
                    &MockWiaClient::new(),
                    &wrpac_trust_anchors,
                    &registration_certificate.trust_anchors,
                ),
                DEFAULT_UI_LANGUAGE.clone(),
                MOCK_WALLET_CLIENT_ID.to_string(),
                REDIRECT_URI.clone(),
            )
            .await
            .expect_err("starting issuance should fail");

        assert_matches!(
            error,
            WalletIssuanceError::ClientAttestationMetadata(
                ClientAttestationMetadataError::NoAttestationBasedClientAuthSupport
            )
        );
    }
}

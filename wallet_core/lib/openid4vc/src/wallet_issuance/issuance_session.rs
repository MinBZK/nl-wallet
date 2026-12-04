use std::collections::HashMap;
use std::collections::HashSet;
use std::convert::identity;
use std::num::NonZeroU8;
use std::num::NonZeroUsize;

use attestation_data::attributes::AttributesTraversalBehaviour;
use attestation_data::credential_payload::CredentialContents;
use attestation_data::credential_payload::CredentialPayload;
use attestation_data::metadata::AttestationClaims;
use attestation_types::claim_path::ClaimPath;
use attestation_types::credential_format::Format;
use chrono::DateTime;
use chrono::Utc;
use crypto::keys::PublicKey;
use crypto::trust_anchor::TrustAnchors;
use derive_more::Debug;
use futures::TryFutureExt;
use futures::try_join;
use http::HeaderMap;
use http::HeaderValue;
use http::header;
use http_utils::reqwest::APPLICATION_JWT;
use http_utils::reqwest::HttpClient;
use itertools::Either;
use itertools::Itertools;
use jwe::algorithm::CompressionAlgorithm;
use jwe::algorithm::EncryptionAlgorithm;
use jwe::decryption::JweDecrypter;
use jwe::decryption::JweEcdhSecretKey;
use jwe::encryption::JweEncrypter;
use jwe::error::JweJsonDecryptionError;
use jwt::nonce::Nonce;
use mdoc::MIN_ATTR_RANDOM_LENGTH;
use mdoc::holder::Mdoc;
use mdoc::utils::serialization::TaggedBytes;
use mime::Mime;
use nonempty_collections::NEEither;
use nonempty_collections::NEMap;
use nonempty_collections::NESet;
use oauth::dpop::DPOP_HEADER_NAME;
use oauth::dpop::Dpop;
use oauth::dpop::DpopNonce;
use oauth::errors::RemoteErrorCode;
use oauth::errors::RemoteErrorResponse;
use oauth::issuer_identifier::IssuerIdentifier;
use oauth::issuer_identifier::IssuerUrl;
use oauth::scope::Scope;
use oauth::token::AccessToken;
use p256::ecdsa::SigningKey;
use reqwest::header::AUTHORIZATION;
use sd_jwt::error::DecoderError;
use sd_jwt::sd_jwt::DecodedSdJwt;
use sd_jwt::sd_jwt::VerifiedSdJwt;
use sd_jwt_vc_metadata::ClaimSelectiveDisclosureMetadata;
use sd_jwt_vc_metadata::NormalizedTypeMetadata;
use sd_jwt_vc_metadata::SortedTypeMetadataDocuments;
use sd_jwt_vc_metadata::TypeMetadataDocuments;
use sd_jwt_vc_metadata::VerifiedTypeMetadataDocuments;
use ssri::Integrity;
use url::Url;
use utils::generator::Generator;
use utils::generator::TimeGenerator;
use utils::vec_at_least;
use utils::vec_at_least::IntoNonEmptyIterator;
use utils::vec_at_least::NonEmptyIterator;
use utils::vec_at_least::VecNonEmpty;
use wscd::issuance::IssuanceKeyResult;
use wscd::issuance::IssuanceWscd;
use wscd::payload::key_attestation::KeyAttestationVerificationResult;
use wscd::payload::wia::WIA_HEADER_NAME;
use wscd::payload::wia::WIA_POP_HEADER_NAME;
use wscd::payload::wia::WiaDisclosure;
use wscd::wia::WiaClient;

use super::AcceptIssuanceTrustAnchors;
use super::Attempt;
use super::IssuanceSession;
use super::OfferedCredentialMetadata;
use super::OfferedCredentialPreview;
use super::SUPPORTED_MDOC_ISSUER_ALGORITHMS;
use super::WalletIssuanceError;
use super::authorization::AttestedRequest;
use super::authorization::AuthorizationChallenge;
use super::authorization::AuthorizationServerResponse;
use super::credential::CredentialWithMetadata;
use super::credential::IssuedCredentialCopies;
use super::credential::IssuedCredentialMetadata;
use super::credential::MdocCopy;
use super::credential::SdJwtCopy;
use super::dpop::DpopState;
use super::dpop::nonce_from_headers;
use super::dpop::request_with_dpop_retry;
use super::dpop::resource_nonce_challenge;
use super::encryption::CredentialRequestEncryptionParameters;
use super::issuer_registration::IssuerRegistration;
use crate::authorization_details::CredentialId;
use crate::authorization_details::IssuerAuthorizationDetails;
use crate::client_auth::ClientAttestationChallengeMechanism;
use crate::client_auth::fetch_client_auth_challenge;
use crate::credential::CredentialRequest;
use crate::credential::CredentialRequestIdentifier;
use crate::credential::CredentialResponse;
use crate::credential::CredentialResponseBody;
use crate::credential::CredentialResponseEncryption;
use crate::credential::Credentials;
use crate::credential::MdocCredential;
use crate::credential::SdJwtCredential;
use crate::errors::CredentialErrorCode;
use crate::errors::CredentialPreviewErrorCode;
use crate::errors::VciTokenErrorCode;
use crate::metadata::issuer_metadata::CredentialConfiguration;
use crate::metadata::issuer_metadata::CredentialConfigurationId;
use crate::metadata::issuer_metadata::CredentialFormat;
use crate::metadata::issuer_metadata::CredentialMetadata;
use crate::metadata::issuer_metadata::IssuerEndpoints;
use crate::nonce::response::NonceResponse;
use crate::preview::CredentialPreviewResponse;
use crate::token::CredentialPreview;
use crate::token::TokenRequestGrantType;
use crate::token::VciTokenRequest;
use crate::token::VciTokenResponse;
use crate::wallet_issuance::encryption::CredentialMessageEncryptionParameters;
use crate::wallet_issuance::encryption::CredentialResponseEncryptionParameters;

#[derive(Debug)]
pub struct HttpIssuanceSession<H = HttpVcMessageClient> {
    message_client: H,
    session_state: IssuanceState,
}

/// Part of the method signature of `VcMessageClient::request_credential()`, which allows either an unencrypted or
/// encrypted Credential Request to be sent to the Issuer. Note that the ownership is different for both variants, as
/// the canonical implementation of `request_credential()` only requires ownership of the encrypted variant.
#[derive(Debug, Clone)]
pub enum CredentialRequestBody<'a> {
    Plain(&'a CredentialRequest),
    Encrypted(String),
}

/// Contract for sending OpenID4VCI protocol messages.
#[cfg_attr(test, mockall::automock)]
pub trait VcMessageClient {
    /// Send one token request. On success, return the token response and any new DPoP nonce.
    /// On a DPoP or attestation challenge, return the supplied challenges so the caller can rebuild both proofs.
    async fn request_token(
        &self,
        url: Url,
        token_request: &VciTokenRequest,
        dpop_header: &Dpop,
        wia: &WiaDisclosure,
    ) -> Result<AuthorizationServerResponse<(VciTokenResponse, Option<DpopNonce>)>, WalletIssuanceError>;

    async fn request_challenge(&self, url: Url) -> Result<Nonce, WalletIssuanceError>;

    async fn request_credential_preview(
        &self,
        url: Url,
        access_token: &AccessToken,
    ) -> Result<CredentialPreviewResponse, WalletIssuanceError>;

    async fn request_type_metadata(&self, url: Url) -> Result<TypeMetadataDocuments, WalletIssuanceError>;

    async fn request_nonce(&self, url: Url) -> Result<(NonceResponse, Option<DpopNonce>), WalletIssuanceError>;

    /// Send one credential request. A DPoP challenge carries the nonce for the next access-token-bound proof.
    async fn request_credential<'a>(
        &self,
        url: Url,
        credential_request: CredentialRequestBody<'a>,
        dpop_header: &Dpop,
        access_token: &AccessToken,
    ) -> Result<Attempt<CredentialResponseBody, DpopNonce>, WalletIssuanceError>;
}

#[derive(Debug)]
pub struct HttpVcMessageClient {
    http_client: HttpClient,
}

impl HttpVcMessageClient {
    pub fn new(http_client: HttpClient) -> Self {
        Self { http_client }
    }

    fn dpop_auth_header(access_token: &AccessToken) -> String {
        format!("DPoP {}", access_token.as_ref())
    }

    fn has_jwt_content_type(headers: &HeaderMap) -> bool {
        headers
            .get(header::CONTENT_TYPE)
            .and_then(|content_type| content_type.to_str().ok())
            .and_then(|content_type| content_type.parse::<Mime>().ok())
            .is_some_and(|content_type| content_type.essence_str() == APPLICATION_JWT)
    }
}

impl VcMessageClient for HttpVcMessageClient {
    async fn request_token(
        &self,
        url: Url,
        token_request: &VciTokenRequest,
        dpop_header: &Dpop,
        wia: &WiaDisclosure,
    ) -> Result<AuthorizationServerResponse<(VciTokenResponse, Option<DpopNonce>)>, WalletIssuanceError> {
        self.http_client
            .post(url, |builder| {
                builder
                    .header(DPOP_HEADER_NAME, dpop_header.to_string())
                    .header(WIA_HEADER_NAME, wia.wia().to_string())
                    .header(WIA_POP_HEADER_NAME, wia.wia_pop().to_string())
                    .form(token_request)
            })
            .map_err(WalletIssuanceError::TokenRequestHttp)
            .and_then(|response| async {
                // If the HTTP response code is 4xx or 5xx, parse the JSON as an error
                let status = response.status();

                if status.is_client_error() || status.is_server_error() {
                    AuthorizationChallenge::from_http_error(
                        response,
                        VciTokenErrorCode::UseDpopNonce,
                        VciTokenErrorCode::UseAttestationChallenge,
                        WalletIssuanceError::TokenRequestHttp,
                        |error| WalletIssuanceError::VciTokenRequest(Box::new(error)),
                    )
                    .await
                    .map(Attempt::Challenge)
                } else {
                    let dpop_nonce = nonce_from_headers(response.headers())?;
                    let deserialized = response
                        .json::<VciTokenResponse>()
                        .await
                        .map_err(WalletIssuanceError::TokenRequestHttp)?;

                    Ok(Attempt::Success((deserialized, dpop_nonce)))
                }
            })
            .await
    }

    async fn request_challenge(&self, challenge_endpoint: Url) -> Result<Nonce, WalletIssuanceError> {
        fetch_client_auth_challenge(&self.http_client, challenge_endpoint)
            .await
            .map_err(WalletIssuanceError::ClientAttestationChallenge)
    }

    async fn request_credential_preview(
        &self,
        url: Url,
        access_token: &AccessToken,
    ) -> Result<CredentialPreviewResponse, WalletIssuanceError> {
        self.http_client
            .post(url, |builder| builder.bearer_auth(access_token.as_ref()))
            .map_err(WalletIssuanceError::CredentialPreviewHttp)
            .and_then(|response| async {
                // If the HTTP response code is 4xx or 5xx, parse the JSON as an error
                let status = response.status();

                if status.is_client_error() || status.is_server_error() {
                    let error = response
                        .json::<RemoteErrorResponse<CredentialPreviewErrorCode>>()
                        .await
                        .map_err(WalletIssuanceError::CredentialPreviewHttp)?;

                    Err(WalletIssuanceError::CredentialPreview(Box::new(error)))
                } else {
                    let response = response
                        .json()
                        .await
                        .map_err(WalletIssuanceError::CredentialPreviewHttp)?;

                    Ok(response)
                }
            })
            .await
    }

    async fn request_type_metadata(&self, url: Url) -> Result<TypeMetadataDocuments, WalletIssuanceError> {
        self.http_client
            .get_json(url)
            .await
            .map_err(WalletIssuanceError::TypeMetadataHttp)
    }

    async fn request_nonce(&self, url: Url) -> Result<(NonceResponse, Option<DpopNonce>), WalletIssuanceError> {
        let response = self
            .http_client
            .post(url, identity)
            .await
            .map_err(WalletIssuanceError::NonceHttp)?
            .error_for_status()
            .map_err(WalletIssuanceError::NonceHttp)?;

        let dpop_nonce = nonce_from_headers(response.headers())?;
        let nonce_response = response.json().await.map_err(WalletIssuanceError::NonceHttp)?;

        Ok((nonce_response, dpop_nonce))
    }

    async fn request_credential<'a>(
        &self,
        url: Url,
        credential_request: CredentialRequestBody<'a>,
        dpop_header: &Dpop,
        access_token: &AccessToken,
    ) -> Result<Attempt<CredentialResponseBody, DpopNonce>, WalletIssuanceError> {
        self.http_client
            .post(url, |builder| {
                let builder = builder
                    .header(DPOP_HEADER_NAME, dpop_header.to_string())
                    .header(AUTHORIZATION, Self::dpop_auth_header(access_token));

                match credential_request {
                    CredentialRequestBody::Plain(request) => builder.json(request),
                    CredentialRequestBody::Encrypted(jwe) => builder
                        .header(header::CONTENT_TYPE, HeaderValue::from_static(APPLICATION_JWT))
                        .body(jwe),
                }
            })
            .map_err(WalletIssuanceError::CredentialRequestHttp)
            .and_then(async |response| {
                // If the HTTP response code is 4xx or 5xx, parse the JSON as an error
                let status = response.status();

                if status.is_client_error() || status.is_server_error() {
                    if let Some(nonce) = resource_nonce_challenge(&response)? {
                        return Ok(Attempt::Challenge(nonce));
                    }
                    let error = response
                        .json::<RemoteErrorResponse<CredentialErrorCode>>()
                        .await
                        .map_err(WalletIssuanceError::CredentialRequestHttp)?;

                    return Err(WalletIssuanceError::CredentialRequest(Box::new(error)));
                }

                let body = if Self::has_jwt_content_type(response.headers()) {
                    let jwe = response
                        .text()
                        .await
                        .map_err(WalletIssuanceError::CredentialRequestHttp)?;

                    CredentialResponseBody::Encrypted(jwe)
                } else {
                    let response = response
                        .json()
                        .await
                        .map_err(WalletIssuanceError::CredentialRequestHttp)?;

                    CredentialResponseBody::Plain(response)
                };

                Ok(Attempt::Success(body))
            })
            .await
    }
}

/// The parts of a [`CredentialConfiguration`] with a supported format that are relevant to an issuance session.
#[derive(Debug)]
enum SupportedConfiguration {
    MsoMdoc {
        credential_metadata: Option<CredentialMetadata>,
    },
    SdJwt {
        vct: String,
        credential_metadata: Option<CredentialMetadata>,
        type_metadata_uri: Option<IssuerUrl>,
    },
}

impl SupportedConfiguration {
    /// Returns `None` if the format of the [`CredentialConfiguration`] is not supported.
    fn try_new(config: CredentialConfiguration) -> Option<Self> {
        let CredentialConfiguration {
            format,
            credential_metadata,
            ..
        } = config;

        match format {
            CredentialFormat::MsoMdoc { .. } => Some(Self::MsoMdoc { credential_metadata }),
            CredentialFormat::SdJwt {
                vct, type_metadata_uri, ..
            } => Some(Self::SdJwt {
                vct,
                credential_metadata,
                type_metadata_uri,
            }),
            CredentialFormat::Other { .. } => None,
        }
    }

    fn format(&self) -> Format {
        match self {
            Self::MsoMdoc { .. } => Format::MsoMdoc,
            Self::SdJwt { .. } => Format::SdJwt,
        }
    }
}

/// Internal helper type that represents the Credential Configurations from the Credential Offer that the issuer granted
/// to the holder in the Token Response. The [`CredentialConfiguration`]s are sourced from the Issuer Metadata.
#[derive(Debug)]
enum GrantedConfigurations {
    /// The result of a Token Response that did not contain `authorization_details`. Credentials may only be identified
    /// by their Credential Configuration Identifier when the holder calls the Credential Endpoint to fetch the
    /// credentials.
    WithoutIdentifiers(HashMap<CredentialConfigurationId, CredentialConfiguration>),

    /// The result of a Token Response that did contain `authorization_details`, where each Credential Configuration
    /// has at least one Credential Identifier of an offered credential. The holder then uses these Credential
    /// Identifiers when fetching the credentials using the Credential Endpoint.
    ///
    /// The Credential Identifiers are unique across Credential Configurations, as this is required in order to identify
    /// credentials at the Credential Endpoint.
    WithIdentifiers(HashMap<CredentialConfigurationId, (CredentialConfiguration, HashSet<CredentialId>)>),
}

/// The [`GrantedConfigurations`] that have a supported format, see [`GrantedConfigurations::into_supported`]. There is
/// always at least one Credential Configuration or at least one Credential Identifier per Credential Configuration.
#[derive(Debug)]
enum SupportedConfigurations {
    /// See [`GrantedConfigurations::WithoutIdentifiers`].
    WithoutIdentifiers(NEMap<CredentialConfigurationId, SupportedConfiguration>),

    /// See [`GrantedConfigurations::WithIdentifiers`].
    WithIdentifiers(NEMap<CredentialConfigurationId, (SupportedConfiguration, NESet<CredentialId>)>),
}

impl GrantedConfigurations {
    /// Create [`GrantedConfigurations`] by combining the Credential Configurations that were present in the Credential
    /// Offer with the `scope` and `authorization_details` fields as received in the Token Response, discarding any
    /// Credential Configurations that the issuer no longer offers.
    fn new_from_token_response(
        credential_configurations: HashMap<CredentialConfigurationId, CredentialConfiguration>,
        scope: Option<&HashSet<Scope>>,
        authorization_details: Option<IssuerAuthorizationDetails>,
    ) -> Result<Self, WalletIssuanceError> {
        match (scope, authorization_details) {
            // If the Token Response contained `authorization_details`, use that and ignore any `scope` values. Returns
            // an error if any Credential Configuration ID was not present in the Credential Offer.
            (_, Some(authorization_details)) => {
                Self::new_from_authorization_details(credential_configurations, authorization_details)
            }

            // If the Token Response contained `scope` values, select only those Credential Configurations that have
            // this scope. Returns an error if no scope values were provided or if any of the scope values do not refer
            // to Credential Configurations present in the Credential Offer.
            (Some(scope), None) => Self::new_from_scope(credential_configurations, scope),

            // If neither the `authorization_details` nor the `scope` field was present in the Token Response, it means
            // that the issuer offers all of the Credential Configurations from the Credential Offer.
            (None, None) => Ok(Self::WithoutIdentifiers(credential_configurations)),
        }
    }

    /// Filter the Credential Configurations that were present in the Credential Offer based on the
    /// `authorization_details` field from the Token Response.
    fn new_from_authorization_details(
        mut credential_configurations: HashMap<CredentialConfigurationId, CredentialConfiguration>,
        authorization_details: IssuerAuthorizationDetails,
    ) -> Result<Self, WalletIssuanceError> {
        // Pair each Credential Configuration Identifier with a known Credential Configuration fetched from the Issuer
        // Metadata based on the Credential Offer. Return an error if any of the identifiers were not part of the offer.
        let (offered_configs, unknown_config_ids): (HashMap<_, _>, Vec<_>) = authorization_details
            .into_credential_ids_by_config_ids()
            .into_iter()
            .partition_map(
                |(config_id, credential_ids)| match credential_configurations.remove(&config_id) {
                    Some(config) => Either::Left((config_id, (config, credential_ids))),
                    None => Either::Right(config_id),
                },
            );

        if !unknown_config_ids.is_empty() {
            return Err(WalletIssuanceError::AuthorizationDetailsUnknownCredentialConfigIds(
                unknown_config_ids,
            ));
        }

        // Finally, check that all of the Credential Identifiers are unique amongst the Credential Configurations, as
        // this is required for identifying credentials at the Credential Endpoint.
        let duplicate_credential_ids = offered_configs
            .values()
            .flat_map(|(_config, credential_ids)| credential_ids)
            .duplicates()
            .collect::<HashSet<_>>();

        if !duplicate_credential_ids.is_empty() {
            let duplicates = duplicate_credential_ids
                .into_iter()
                .map(|credential_id| {
                    let config_ids = offered_configs
                        .iter()
                        .filter_map(|(config_id, (_config, credential_ids))| {
                            credential_ids.contains(credential_id).then_some(config_id)
                        })
                        .cloned()
                        .collect();

                    (credential_id.clone(), config_ids)
                })
                .collect();

            return Err(WalletIssuanceError::AuthorizationDetailsDuplicateCredentialIds(
                duplicates,
            ));
        }

        Ok(Self::WithIdentifiers(offered_configs))
    }

    /// Filter the Credential Configurations that were present in the Credential Offer based on the `scope` field from
    /// the Token Response.
    fn new_from_scope(
        credential_configurations: HashMap<CredentialConfigurationId, CredentialConfiguration>,
        scope: &HashSet<Scope>,
    ) -> Result<Self, WalletIssuanceError> {
        if scope.is_empty() {
            return Err(WalletIssuanceError::TokenResponseEmptyScope);
        }

        let config_scopes = credential_configurations
            .values()
            .flat_map(|config| config.scope.as_ref())
            .collect::<HashSet<_>>();

        let unknown_scope = scope
            .iter()
            .filter(|scope| !config_scopes.contains(scope))
            .cloned()
            .collect_vec();

        if !unknown_scope.is_empty() {
            return Err(WalletIssuanceError::TokenResponseUnknownScope(unknown_scope));
        }

        let offered_configs = credential_configurations
            .into_iter()
            .filter(|(_config_id, config)| {
                config
                    .scope
                    .as_ref()
                    .is_some_and(|config_scope| scope.contains(config_scope))
            })
            .collect();

        Ok(Self::WithoutIdentifiers(offered_configs))
    }

    /// Discard the Credential Configurations with an unsupported format. Returns `None` if no Credential Configurations
    /// remain.
    fn into_supported(self) -> Option<SupportedConfigurations> {
        match self {
            Self::WithoutIdentifiers(configs) => NEMap::try_from_map(
                configs
                    .into_iter()
                    .filter_map(|(config_id, config)| Some((config_id, SupportedConfiguration::try_new(config)?)))
                    .collect::<HashMap<_, _>>(),
            )
            .map(SupportedConfigurations::WithoutIdentifiers),
            Self::WithIdentifiers(configs) => NEMap::try_from_map(
                configs
                    .into_iter()
                    .filter_map(|(config_id, (config, credential_ids))| {
                        // A Credential Configuration without any Credential Identifiers does not offer any credentials,
                        // so it can be discarded as well. Note that this does not occur in practice, as the
                        // `authorization_details` contain at least one Credential Identifier per configuration.
                        let credential_ids = NESet::try_from_set(credential_ids)?;

                        Some((config_id, (SupportedConfiguration::try_new(config)?, credential_ids)))
                    })
                    .collect::<HashMap<_, _>>(),
            )
            .map(SupportedConfigurations::WithIdentifiers),
        }
    }
}

impl SupportedConfigurations {
    fn credential_config_iter(&self) -> impl Iterator<Item = (&CredentialConfigurationId, &SupportedConfiguration)> {
        match self {
            Self::WithoutIdentifiers(credential_configs) => Either::Left(credential_configs.iter()),
            Self::WithIdentifiers(credential_configs) => Either::Right(
                credential_configs
                    .iter()
                    .map(|(config_id, (config, _ids))| (config_id, config)),
            ),
        }
    }

    /// Create an [`OfferedCredential`] for every offered Credential Configuration or, if applicable, every offered
    /// Credential Identifier.
    fn into_offered_credential_set(self) -> NESet<OfferedCredential> {
        match self {
            Self::WithoutIdentifiers(configs) => configs
                .into_nonempty_iter()
                .map(|(config_id, config)| OfferedCredential::new_by_config_id(config_id, config.format()))
                .collect(),
            Self::WithIdentifiers(configs) => configs
                .into_nonempty_iter()
                .flat_map(|(config_id, (config, credential_ids))| {
                    let format = config.format();

                    credential_ids.into_nonempty_iter().map(move |credential_id| {
                        OfferedCredential::new_by_credential_id(credential_id, config_id.clone(), format)
                    })
                })
                .collect(),
        }
    }

    /// Create an [`OfferedCredentials`] without previews, containing an entry for every offered Credential
    /// Configuration or, if applicable, every offered Credential Identifier.
    fn into_offered_credentials_without_previews(self) -> OfferedCredentials {
        OfferedCredentials::WithoutPreviews(self.into_offered_credential_set())
    }

    /// Create an [`OfferedCredentials`] with previews, checking that the `CredentialPreview`s exactly match the
    /// credentials that were offered by the issuer. This returns an error when any previews are missing or when excess
    /// previews are received.
    fn into_offered_credentials_with_previews(
        self,
        credential_previews: VecNonEmpty<CredentialPreview>,
    ) -> Result<OfferedCredentials, WalletIssuanceError> {
        // If the issuer did not send `authorization_details`, the offered credentials do not contain credential
        // identifiers, so match every preview against its `config_id` and `format` only. Otherwise, match every preview
        // exactly against its `config_id`, `credential_id` and `format`.
        let has_credential_ids = matches!(self, Self::WithIdentifiers(_));

        // Convert to a regular set so that matched offered credentials can be removed from it.
        let mut remaining = HashSet::from(self.into_offered_credential_set());

        let (offered_credentials, excess_identifiers): (Vec<_>, Vec<_>) =
            credential_previews.into_iter().partition_map(|preview| {
                let candidate = OfferedCredential {
                    credential_id: has_credential_ids.then(|| preview.credential_id.clone()),
                    config_id: preview.config_id,
                    format: preview.format,
                };

                // If the preview matches an offered credential, remove it from the set. Otherwise, consider this
                // Credential Preview an excess preview.
                match remaining.take(&candidate) {
                    Some(offered_credential) => Either::Left((offered_credential, preview.credential_payload)),
                    None => Either::Right((candidate.config_id, preview.credential_id, candidate.format)),
                }
            });

        // If there are any offered credentials remaining, the preview did not contain everything that was offered.
        if !remaining.is_empty() {
            let missing = remaining
                .into_iter()
                .map(|offered_credential| {
                    (
                        offered_credential.config_id,
                        offered_credential.credential_id,
                        offered_credential.format,
                    )
                })
                .collect();

            return Err(WalletIssuanceError::PreviewMissingCredentials(missing));
        }

        // If any of the previews could not be resolved against what was offered, report this as an error. As there is
        // at least one preview, having no offered credentials implies that every preview was in excess.
        match (
            VecNonEmpty::try_from(offered_credentials),
            excess_identifiers.is_empty(),
        ) {
            (Ok(offered_credentials), true) => Ok(OfferedCredentials::WithPreviews(offered_credentials)),
            _ => Err(WalletIssuanceError::PreviewExcessCredentials(excess_identifiers)),
        }
    }
}

#[derive(Debug)]
struct IssuanceState {
    access_token: AccessToken,
    issuer_endpoints: IssuerEndpoints,
    batch_size: NonZeroU8,
    credential_message_encryption: Option<CredentialMessageEncryption>,
    // Keep metadata separate from offered credentials to prevent duplication. Metadata is per credential
    // configuration, not per credential. `HttpIssuanceSession::create` enforces that every credential configuration
    // has metadata.
    metadata: HashMap<CredentialConfigurationId, OfferedCredentialMetadata>,
    offered_credentials: OfferedCredentials,
    issuer_registration: IssuerRegistration,
    #[debug(skip)]
    dpop_signing_key: SigningKey,
}

#[derive(Debug)]
struct CredentialMessageEncryption {
    request_encrypter: CredentialRequestEncrypter,
    response_parameters: Option<CredentialResponseEncryptionParameters>,
}

impl From<CredentialMessageEncryptionParameters> for CredentialMessageEncryption {
    fn from(value: CredentialMessageEncryptionParameters) -> Self {
        Self {
            request_encrypter: value.request_parameters.into(),
            response_parameters: value.response_parameters,
        }
    }
}

#[derive(Debug)]
struct CredentialRequestEncrypter {
    encrypter: JweEncrypter,
    encryption_algorithm: EncryptionAlgorithm,
    compression: Option<CompressionAlgorithm>,
}

impl From<CredentialRequestEncryptionParameters> for CredentialRequestEncrypter {
    fn from(value: CredentialRequestEncryptionParameters) -> Self {
        Self {
            encrypter: JweEncrypter::from(value.public_key),
            encryption_algorithm: value.encryption_algorithm,
            compression: value.compression,
        }
    }
}

/// An ephemeral decrypter that is created for each individual Credential Response.
#[derive(Debug)]
struct CredentialResponseDecrypter {
    decrypter: JweDecrypter,
    encryption_algorithm: EncryptionAlgorithm,
}

impl CredentialResponseDecrypter {
    fn new(secret_key: &JweEcdhSecretKey, encryption_algorithm: EncryptionAlgorithm) -> Self {
        Self {
            decrypter: JweDecrypter::from_ecdh_secret_key(secret_key),
            encryption_algorithm,
        }
    }

    fn decrypt(&self, jwe: &str) -> Result<CredentialResponse, JweJsonDecryptionError> {
        CredentialResponse::decrypt(jwe, &self.decrypter, self.encryption_algorithm)
    }
}

#[derive(Debug)]
enum OfferedCredentials {
    /// The issuer provided a preview for each offered credential. Maintains the order as received from the Credential
    /// Preview endpoint.
    WithPreviews(VecNonEmpty<(OfferedCredential, CredentialContents)>),

    /// The issuer does not have a Credential Preview endpoint. The offered credentials have no meaningful order.
    WithoutPreviews(NESet<OfferedCredential>),
}

impl OfferedCredentials {
    fn len(&self) -> NonZeroUsize {
        match self {
            OfferedCredentials::WithPreviews(creds) => creds.len(),
            OfferedCredentials::WithoutPreviews(creds) => creds.len(),
        }
    }

    /// Iterate over the offered credentials and optional previews.
    fn nonempty_iter(&self) -> impl NonEmptyIterator<Item = (&OfferedCredential, Option<&CredentialContents>)> {
        match self {
            OfferedCredentials::WithPreviews(creds) => NEEither::Left(
                creds
                    .nonempty_iter()
                    .map(|(offered_credential, preview)| (offered_credential, Some(preview))),
            ),
            OfferedCredentials::WithoutPreviews(creds) => NEEither::Right(
                creds
                    .nonempty_iter()
                    .map(|offered_credential| (offered_credential, None)),
            ),
        }
    }
}

/// A single credential offered by the issuer.
#[derive(Debug, PartialEq, Eq, Hash)]
struct OfferedCredential {
    /// Present when the Token Response contained `authorization_details`.
    credential_id: Option<CredentialId>,

    /// Used to look up the metadata of this credential.
    config_id: CredentialConfigurationId,

    /// As specified by the Credential Configuration.
    format: Format,
}

impl OfferedCredential {
    /// The Token Response did not contain `authorization_details`, so the credential is requested by its Credential
    /// Configuration Identifier.
    fn new_by_config_id(config_id: CredentialConfigurationId, format: Format) -> Self {
        Self {
            credential_id: None,
            config_id,
            format,
        }
    }

    /// The Token Response contained `authorization_details`, so the credential is requested by its Credential
    /// Identifier.
    fn new_by_credential_id(credential_id: CredentialId, config_id: CredentialConfigurationId, format: Format) -> Self {
        Self {
            credential_id: Some(credential_id),
            config_id,
            format,
        }
    }

    fn to_request_identifier(&self) -> CredentialRequestIdentifier {
        match &self.credential_id {
            Some(credential_id) => CredentialRequestIdentifier::CredentialIdentifier(credential_id.clone()),
            None => CredentialRequestIdentifier::CredentialConfigurationId(self.config_id.clone()),
        }
    }
}

/// Detects if an issuance error that occurred during a token request is a PreAuthorizedCodeExpired error.
///
/// In the pre-authorized-code flow, an `invalid_grant` response at the token endpoint can only mean the code is no
/// longer valid: the session is missing (cleaned up), expired or already used. No PKCE / client_id / scope /
/// redirect_uri check that also yields `invalid_grant` applies to this grant type, so the translation is unambiguous
/// and lets the wallet render a dedicated "QR code no longer valid" screen (without the issuer having to return a
/// non-standard, non-spec-compliant error code).
///
/// The authorization-code flow is deliberately left untranslated: there `invalid_grant` is *also* returned for
/// PKCE verification, client_id mismatch, scope and redirect_uri failures, so it is not a reliable "code no longer
/// valid" signal. And the genuine "no longer valid" case — the session expiring or being consumed between the
/// authorization callback and the subsequent token request — is practically unreachable in the current implementation.
/// So the generic error handling is used.
fn map_pre_authorized_token_error(error: WalletIssuanceError, token_request: &VciTokenRequest) -> WalletIssuanceError {
    let is_pre_authorized = matches!(
        token_request.oauth_request.grant_type,
        TokenRequestGrantType::PreAuthorizedCode { .. }
    );

    match &error {
        WalletIssuanceError::VciTokenRequest(response)
            if is_pre_authorized && response.error == RemoteErrorCode::Known(VciTokenErrorCode::InvalidGrant) =>
        {
            WalletIssuanceError::PreAuthorizedCodeExpired
        }
        _ => error,
    }
}

impl<H: VcMessageClient> HttpIssuanceSession<H> {
    #[expect(clippy::too_many_arguments, reason = "constructor method")]
    pub(crate) async fn create(
        message_client: H,
        credential_configurations: HashMap<CredentialConfigurationId, CredentialConfiguration>,
        credential_issuer: IssuerIdentifier,
        issuer_endpoints: IssuerEndpoints,
        issuer_registration: IssuerRegistration,
        batch_size: NonZeroU8,
        encryption_parameters: Option<CredentialMessageEncryptionParameters>,
        token_endpoint: Url,
        client_auth_challenge: ClientAttestationChallengeMechanism,
        token_request: VciTokenRequest,
        wia_client: &impl WiaClient,
        auth_server_identifier: &IssuerIdentifier,
        mut dpop: DpopState,
    ) -> Result<Self, WalletIssuanceError> {
        // The credential endpoint uses the same DPoP key with its own nonce (RFC 9449 §9).
        let (token_response, _) = AttestedRequest {
            endpoint: &token_endpoint,
            audience: auth_server_identifier,
            challenge: client_auth_challenge,
        }
        .send_with_challenge_retry(
            &mut dpop,
            wia_client,
            |url| message_client.request_challenge(url),
            async |proof, wia| {
                message_client
                    .request_token(token_endpoint.clone(), &token_request, &proof, &wia)
                    .await
            },
        )
        .await
        .map_err(|error| map_pre_authorized_token_error(error, &token_request))?;

        let offered_configurations = GrantedConfigurations::new_from_token_response(
            credential_configurations,
            token_response.oauth_response.scope.as_ref(),
            token_response.authorization_details,
        )?
        .into_supported()
        .ok_or(WalletIssuanceError::NoSupportedCredentialConfigurations)?;

        let (metadata, offered_credentials) = match issuer_endpoints.credential_preview_endpoint.as_ref() {
            Some(preview_endpoint) => {
                let (metadata, credential_previews) = try_join!(
                    Self::fetch_metadata(
                        offered_configurations.credential_config_iter(),
                        &credential_issuer,
                        &message_client
                    ),
                    Self::request_previews(
                        preview_endpoint.as_url().clone(),
                        &token_response.oauth_response.access_token,
                        &message_client
                    )
                )?;

                (
                    metadata,
                    offered_configurations.into_offered_credentials_with_previews(credential_previews)?,
                )
            }
            None => {
                let metadata = Self::fetch_metadata(
                    offered_configurations.credential_config_iter(),
                    &credential_issuer,
                    &message_client,
                )
                .await?;

                (
                    metadata,
                    offered_configurations.into_offered_credentials_without_previews(),
                )
            }
        };

        let credential_message_encryption = encryption_parameters.map(CredentialMessageEncryption::from);

        let session_state = IssuanceState {
            access_token: token_response.oauth_response.access_token,
            issuer_endpoints,
            batch_size,
            credential_message_encryption,
            offered_credentials,
            metadata,
            issuer_registration,
            dpop_signing_key: dpop.signing_key,
        };

        let issuance_client = Self {
            message_client,
            session_state,
        };

        Ok(issuance_client)
    }

    async fn request_previews(
        preview_endpoint: Url,
        access_token: &AccessToken,
        message_client: &H,
    ) -> Result<VecNonEmpty<CredentialPreview>, WalletIssuanceError> {
        let CredentialPreviewResponse { credential_previews } = message_client
            .request_credential_preview(preview_endpoint, access_token)
            .await?;

        Ok(credential_previews)
    }

    // Determine how each offered configuration's metadata is obtained. An SD-JWT that carries a `type_metadata_uri`
    // is described by the remotely fetched SD-JWT VC Type Metadata. Every other configuration is described by the
    // Credential Metadata in the Credential Issuer metadata: an SD-JWT without a `type_metadata_uri` and mdocs. Missing
    // metadata is an error.
    async fn fetch_metadata(
        credential_configurations: impl IntoIterator<Item = (&CredentialConfigurationId, &SupportedConfiguration)>,
        credential_issuer: &IssuerIdentifier,
        message_client: &H,
    ) -> Result<HashMap<CredentialConfigurationId, OfferedCredentialMetadata>, WalletIssuanceError> {
        let mut type_metadata_configs = Vec::new();
        let mut credential_metadata_by_config_id = HashMap::new();
        let mut missing_metadata_config_ids = Vec::new();

        for (config_id, config) in credential_configurations {
            match config {
                SupportedConfiguration::SdJwt {
                    vct,
                    type_metadata_uri: Some(uri),
                    ..
                } => {
                    type_metadata_configs.push((uri, (vct.as_str(), config_id)));
                }
                SupportedConfiguration::MsoMdoc { credential_metadata }
                | SupportedConfiguration::SdJwt {
                    credential_metadata, ..
                } => match credential_metadata {
                    Some(metadata) => {
                        credential_metadata_by_config_id.insert(
                            config_id.clone(),
                            OfferedCredentialMetadata::CredentialMetadata(metadata.clone()),
                        );
                    }
                    None => missing_metadata_config_ids.push(config_id.clone()),
                },
            }
        }

        if !missing_metadata_config_ids.is_empty() {
            return Err(WalletIssuanceError::MetadataMissing(missing_metadata_config_ids));
        }

        // Group credential configurations by their type metadata URI so that each URI is fetched only once.
        let configs_per_uri = type_metadata_configs.into_iter().into_group_map();

        // Check that all URIs have the same scheme and host as the Issuer Identifier, as is required by our profile.
        let mismatched_uris = configs_per_uri
            .keys()
            .filter(|uri| !uri.has_same_scheme_and_host(credential_issuer.as_issuer_url()))
            .copied()
            .cloned()
            .collect_vec();

        if !mismatched_uris.is_empty() {
            return Err(WalletIssuanceError::TypeMetadataHostMismatch(
                Box::new(credential_issuer.clone()),
                Box::new(mismatched_uris),
            ));
        }

        // Make sure there is only one distinct attestation type per URI, while retaining the config IDs.
        let (uris_and_vcts_with_configs, multi_vct_uris): (Vec<_>, Vec<_>) =
            configs_per_uri.into_iter().partition_map(|(uri, vct_and_config_ids)| {
                let (vcts, config_ids): (Vec<_>, Vec<_>) = vct_and_config_ids.into_iter().unzip();

                match vcts.into_iter().unique().exactly_one() {
                    Ok(vct) => Either::Left((uri, vct, config_ids)),
                    Err(vcts_iter) => {
                        let vcts = vcts_iter.map(str::to_string).collect_vec();

                        Either::Right((uri.clone(), vcts))
                    }
                }
            });

        if !multi_vct_uris.is_empty() {
            return Err(WalletIssuanceError::TypeMetadataUriMultipleVcts(Box::new(
                multi_vct_uris,
            )));
        }

        // Fetch type metadata documents from URIs, then normalize the chain of documents.
        let metadata_per_config_id = futures::future::try_join_all(uris_and_vcts_with_configs.into_iter().map(
            async |(uri, vct, config_ids)| -> Result<_, WalletIssuanceError> {
                let documents = message_client.request_type_metadata(uri.as_url().clone()).await?;

                let (normalized, raw) = documents
                    .clone()
                    .into_normalized(vct)
                    .map_err(WalletIssuanceError::TypeMetadataVerification)?;
                let metadata = OfferedCredentialMetadata::TypeMetadata { normalized, raw };

                // Duplicate the resulting metadata per Credential Configuration ID.
                let config_id_count = config_ids.len();
                let config_ids_and_metadata = config_ids
                    .into_iter()
                    .cloned()
                    .zip(std::iter::repeat_n(metadata, config_id_count))
                    .collect_vec();

                Ok(config_ids_and_metadata)
            },
        ))
        .await?
        .into_iter()
        .flatten()
        .chain(credential_metadata_by_config_id)
        .collect();

        Ok(metadata_per_config_id)
    }

    #[expect(clippy::too_many_arguments, reason = "internal method")]
    async fn fetch_credential<'a, G>(
        &self,
        offered_credential: &OfferedCredential,
        credential_preview: Option<&CredentialContents>,
        key_result: IssuanceKeyResult,
        dpop_nonce: Option<DpopNonce>,
        trust_anchors: AcceptIssuanceTrustAnchors<'a>,
        time: &G,
    ) -> Result<CredentialWithMetadata, WalletIssuanceError>
    where
        G: Generator<DateTime<Utc>>,
    {
        let IssuanceKeyResult {
            identifiers: key_identifiers,
            attestation: key_attestation,
        } = key_result;

        // Make sure that the received Key Attestation JWT is valid, contains a set of public keys that are distinct
        // from one another and that the attack potential resistance is sufficient.
        let KeyAttestationVerificationResult { attested_keys, .. } = key_attestation
            .verify(trust_anchors.wptl_trust_anchors, time)
            .map_err(WalletIssuanceError::InvalidKeyAttestation)?;

        // Collect pairs of key identifiers and public keys from the WSCD response. Note that the WSCD may have returned
        // fewer proofs than we requested, which means the issuer will provide us with fewer credential copies.
        let key_ids_and_public_keys = key_identifiers.into_nonempty_iter().zip(attested_keys).collect();

        // Send the proofs of possession to the issuer in a Credential Request to actually fetch the credential copies.
        let url = self
            .session_state
            .issuer_endpoints
            .credential_endpoint
            .clone()
            .into_url();

        // If the Issuer offers or mandates Credential Response encryption, generate a secret key per individual
        // response and include a JWK of its public key in the Credential Request.
        let (response_decrypter, credential_response_encryption) = self
            .session_state
            .credential_message_encryption
            .as_ref()
            .and_then(|encryption| encryption.response_parameters.as_ref())
            .map(|parameters| {
                let secret_key = JweEcdhSecretKey::new_random(None, parameters.key_algorithm);
                let decrypter = CredentialResponseDecrypter::new(&secret_key, parameters.encryption_algorithm);
                let encryption =
                    CredentialResponseEncryption::new(secret_key.to_jwe_public_key(), parameters.encryption_algorithm);

                (decrypter, encryption)
            })
            .unzip();

        // Encrypt the Credential Request if the Issuer Metadata allows or mandates it.
        let credential_request = CredentialRequest::new(
            offered_credential.to_request_identifier(),
            key_attestation,
            credential_response_encryption,
        );
        let credential_request_body = match &self.session_state.credential_message_encryption {
            Some(encryption) => {
                let jwe = credential_request
                    .encrypt(
                        &encryption.request_encrypter.encrypter,
                        encryption.request_encrypter.encryption_algorithm,
                        // Even though our Issuer implementation does not accept Deflate compression in the encrypted
                        // Credential Request, use it if a third party implementation announces support for it in its
                        // Issuer Metadata.
                        encryption.request_encrypter.compression,
                    )
                    .map_err(WalletIssuanceError::CredentialRequestEncryption)?;

                CredentialRequestBody::Encrypted(jwe)
            }
            None => CredentialRequestBody::Plain(&credential_request),
        };

        let (credential_response_body, _) = request_with_dpop_retry(
            &self.session_state.dpop_signing_key,
            &url,
            Some(&self.session_state.access_token),
            dpop_nonce,
            async |proof| {
                self.message_client
                    .request_credential(
                        url.clone(),
                        credential_request_body.clone(),
                        &proof,
                        &self.session_state.access_token,
                    )
                    .await
            },
        )
        .await?;

        let credential_response = match (credential_response_body, response_decrypter) {
            (CredentialResponseBody::Plain(response), None) => response,
            (CredentialResponseBody::Encrypted(jwe), Some(decrypter)) => {
                // Decrypt the JWE of the Credential Response, returning an error if the encryption algorithm used is
                // not exactly the one we specified in the `credential_response_encryption` of the Credential Request.
                decrypter
                    .decrypt(&jwe)
                    .map_err(WalletIssuanceError::CredentialResponseDecryption)?
            }
            (CredentialResponseBody::Plain(_), Some(_)) => {
                // According to OpenID4VCI, the Issuer MUST encrypt the Credential Response if the
                // `credential_response_encryption` field was included in the Credential Request.
                return Err(WalletIssuanceError::CredentialResponseNotEncrypted);
            }
            (CredentialResponseBody::Encrypted(_), None) => {
                return Err(WalletIssuanceError::UnexpectedEncryptedCredentialResponse);
            }
        };

        // Extract the credentials from the request and verify each of the copies.
        let credentials = credential_response
            .into_immediate_credentials()
            .ok_or(WalletIssuanceError::DeferredIssuanceUnsupported)?;

        let offered_metadata = self
            .session_state
            .metadata
            .get(&offered_credential.config_id)
            .expect("`IssuanceState::metadata` has an entry for every offered configuration");

        let (credential_copies, credential_payloads, extended_attestation_types, issued_metadata) =
            match (offered_credential.format, offered_metadata) {
                (Format::SdJwt, metadata @ OfferedCredentialMetadata::TypeMetadata { normalized, raw }) => {
                    let (sd_jwts, credential_payloads) = credentials.into_issued_sd_jwts(
                        key_ids_and_public_keys,
                        metadata,
                        trust_anchors.issuer_trust_anchors,
                    )?;

                    // Only the first copy's integrity digest is verified here; [`verify_payloads_consistency`] ensures
                    // digests are identical for all copies.
                    let verified_metadata = verify_metadata_integrity(
                        credential_payloads
                            .first()
                            .vct_integrity
                            .clone()
                            .ok_or(WalletIssuanceError::MetadataIntegrityMissing)?,
                        raw.clone(),
                    )?;

                    // Credential Metadata is not covered by an integrity digest, nor does it describe a chain of
                    // extended attestation types.
                    (
                        IssuedCredentialCopies::SdJwt(sd_jwts),
                        credential_payloads,
                        normalized.extended_vcts().map(String::from).collect(),
                        IssuedCredentialMetadata::TypeMetadata {
                            verified: verified_metadata,
                            normalized: normalized.clone(),
                        },
                    )
                }
                (Format::SdJwt, metadata @ OfferedCredentialMetadata::CredentialMetadata(credential_metadata)) => {
                    let (sd_jwts, credential_payloads) = credentials.into_issued_sd_jwts(
                        key_ids_and_public_keys,
                        metadata,
                        trust_anchors.issuer_trust_anchors,
                    )?;

                    (
                        IssuedCredentialCopies::SdJwt(sd_jwts),
                        credential_payloads,
                        Vec::new(),
                        IssuedCredentialMetadata::CredentialMetadata(credential_metadata.clone()),
                    )
                }
                (Format::MsoMdoc, OfferedCredentialMetadata::CredentialMetadata(credential_metadata)) => {
                    let (mdocs, credential_payloads) =
                        credentials.into_issued_mdocs(key_ids_and_public_keys, trust_anchors.issuer_trust_anchors)?;

                    (
                        IssuedCredentialCopies::Mdoc(mdocs),
                        credential_payloads,
                        Vec::new(),
                        IssuedCredentialMetadata::CredentialMetadata(credential_metadata.clone()),
                    )
                }
                (Format::MsoMdoc, OfferedCredentialMetadata::TypeMetadata { .. }) => {
                    // The combination of an offered mdoc credential and SD-JWT VC Type Metadata being present in
                    // `IssuanceState` should never occur for the following reasons:
                    //
                    // 1. SD-JWT VC Type Metadata is only fetched for Credential Configurations with the SD-JWT format.
                    // 2. The format of each offered credential is that of its Credential Configuration. When previews
                    //    are received, the format of each preview is matched against the Credential Configuration with
                    //    the same Credential Configuration Identifier. On a mismatch an error is returned.
                    //
                    // This means that the metadata stored for a particular offered credential's Credential
                    // Configuration Identifier should always be appropriate for its format.
                    //
                    // The error variant returned is categorized as `impossible`. Note that this does not include any
                    // details, as these could reveal personal data.
                    return Err(WalletIssuanceError::MdocPreviewWithSdJwtVcTypeMetadata);
                }
            };

        let first_credential_payload = verify_copies_consistency(&credential_copies, credential_payloads)?;

        // All copies are equal at this point, so it suffices to check the first one against the metadata and preview.
        validate_attributes(&first_credential_payload, offered_metadata)?;
        if let Some(preview) = credential_preview {
            verify_preview(&first_credential_payload, preview)?;
        }

        let credential_with_metadata = CredentialWithMetadata::new(
            credential_copies,
            first_credential_payload.contents,
            extended_attestation_types,
            issued_metadata,
            self.session_state.issuer_registration.clone(),
        );

        Ok(credential_with_metadata)
    }
}

impl<H: VcMessageClient> IssuanceSession for HttpIssuanceSession<H> {
    async fn accept_issuance<'a, W, G>(
        &mut self,
        max_copy_count: NonZeroU8,
        trust_anchors: AcceptIssuanceTrustAnchors<'a>,
        wscd: &W,
        time: &G,
    ) -> Result<VecNonEmpty<CredentialWithMetadata>, WalletIssuanceError>
    where
        W: IssuanceWscd,
        G: Generator<DateTime<Utc>>,
    {
        // Request as many copies as the Issuer Metadata will allow, capped by `max_copy_count`.
        let copy_count = std::cmp::min(self.session_state.batch_size, max_copy_count);

        // Determine the proof nonce and DPoP nonce for each credential. If the nonce endpoint is defined in the
        // metadata, call it for each credential in parallel in order to retrieve a proof nonce to be used in the Proof
        // of Possession of the holder key.
        let credential_count = self.session_state.offered_credentials.len();
        let (proof_nonces, dpop_nonces): (VecNonEmpty<_>, VecNonEmpty<_>) = vec_at_least::try_join_all(
            vec_at_least::repeat_n((), credential_count).map(async |_| -> Result<_, WalletIssuanceError> {
                let (proof_nonce, dpop_nonce) = match self.session_state.issuer_endpoints.nonce_endpoint.as_ref() {
                    None => (None, None),
                    Some(nonce_endpoint) => {
                        let (NonceResponse { c_nonce }, dpop_nonce) = self
                            .message_client
                            .request_nonce(nonce_endpoint.clone().into_url())
                            .await?;

                        (Some(c_nonce), dpop_nonce)
                    }
                };

                Ok((proof_nonce, dpop_nonce))
            }),
        )
        .await?
        .into_nonempty_iter()
        .unzip();

        // Have the WSCD generate sets of as many private keys and proofs as the number of credential copies for each
        // individual credential.
        let key_counts_and_nonces: VecNonEmpty<_> = proof_nonces
            .into_nonempty_iter()
            .map(|proof_nonce| (copy_count, proof_nonce))
            .collect();
        let key_results = wscd
            .perform_issuance(key_counts_and_nonces)
            .await
            .map_err(|e| WalletIssuanceError::PrivateKeyGeneration(e.into()))?;

        if key_results.len() != credential_count {
            return Err(WalletIssuanceError::PrivateKeyCredentialCount {
                expected: credential_count,
                received: key_results.len(),
            });
        }

        // Fetch a set of credential copies for each credential in parallel, using the key identifiers / proofs and a
        // possible DPoP nonce.
        let credentials = vec_at_least::try_join_all(
            self.session_state
                .offered_credentials
                .nonempty_iter()
                .zip(key_results)
                .zip(dpop_nonces)
                .map(|(((offered_credential, preview), key_result), dpop_nonce)| {
                    self.fetch_credential(offered_credential, preview, key_result, dpop_nonce, trust_anchors, time)
                }),
        )
        .await?;

        Ok(credentials)
    }

    fn credential_previews(&self) -> Option<impl NonEmptyIterator<Item = OfferedCredentialPreview<'_>>> {
        match &self.session_state.offered_credentials {
            OfferedCredentials::WithPreviews(creds) => {
                Some(creds.nonempty_iter().map(|(offered_credential, credential_payload)| {
                    let metadata = self
                        .session_state
                        .metadata
                        .get(&offered_credential.config_id)
                        .expect("`IssuanceState::metadata` has an entry for every offered configuration");

                    OfferedCredentialPreview {
                        format: offered_credential.format,
                        credential_payload,
                        metadata,
                    }
                }))
            }
            OfferedCredentials::WithoutPreviews(_) => None,
        }
    }

    fn issuer_registration(&self) -> &IssuerRegistration {
        &self.session_state.issuer_registration
    }
}

impl Credentials {
    /// Create a set of mdoc credentials out of the credential response, along with the payload of each copy. This also
    /// verifies the credentials.
    fn into_issued_mdocs(
        self,
        key_identifiers_and_public_keys: VecNonEmpty<(String, PublicKey)>,
        issuer_trust_anchors: &TrustAnchors,
    ) -> Result<(VecNonEmpty<MdocCopy>, VecNonEmpty<CredentialPayload>), WalletIssuanceError> {
        let Self::MsoMdoc(mdoc_credentials) = self else {
            return Err(WalletIssuanceError::UnexpectedCredentialResponseType {
                expected: Format::MsoMdoc,
                actual: self.format(),
            });
        };

        let mdocs_and_payloads = mdoc_credentials
            .into_nonempty_iter()
            .zip(key_identifiers_and_public_keys)
            .map(|(mdoc_credential, (key_identifier, public_key))| {
                let MdocCredential {
                    credential: issuer_signed,
                } = mdoc_credential;

                // Calculate the minimum of all the lengths of the random bytes included in the attributes of
                // `IssuerSigned`. If this value is too low, we should not accept the attributes.
                let min_random_len = issuer_signed.name_spaces.as_ref().and_then(|namespaces| {
                    namespaces
                        .as_ref()
                        .values()
                        .flat_map(|attributes| attributes.as_ref().iter().map(|TaggedBytes(item)| item.random.len()))
                        .min()
                });

                if let Some(min) = min_random_len
                    && min < MIN_ATTR_RANDOM_LENGTH
                {
                    return Err(WalletIssuanceError::AttributeRandomLength(min, MIN_ATTR_RANDOM_LENGTH));
                }

                // Construct the new mdoc; this also verifies it against the trust anchors.
                let mdoc = Mdoc::new(
                    issuer_signed,
                    &TimeGenerator,
                    issuer_trust_anchors,
                    SUPPORTED_MDOC_ISSUER_ALGORITHMS,
                )
                .map_err(WalletIssuanceError::MdocVerification)?;

                let issued_credential_payload = CredentialPayload::from_mdoc(mdoc.clone())?;

                Self::validate_confirmation_key(&public_key, &issued_credential_payload)?;

                Ok((MdocCopy { key_identifier, mdoc }, issued_credential_payload))
            })
            .collect::<Result<VecNonEmpty<_>, _>>()?
            .into_nonempty_iter()
            .unzip();

        Ok(mdocs_and_payloads)
    }

    /// Create a set of SD-JWT credentials out of the credential response, along with the payload of each copy. This
    /// also verifies the credentials.
    fn into_issued_sd_jwts(
        self,
        key_identifiers_and_public_keys: VecNonEmpty<(String, PublicKey)>,
        metadata: &OfferedCredentialMetadata,
        issuer_trust_anchors: &TrustAnchors,
    ) -> Result<(VecNonEmpty<SdJwtCopy>, VecNonEmpty<CredentialPayload>), WalletIssuanceError> {
        let Self::SdJwt(sd_jwt_credentials) = self else {
            return Err(WalletIssuanceError::UnexpectedCredentialResponseType {
                expected: Format::SdJwt,
                actual: self.format(),
            });
        };

        let sd_jwts_and_payloads = sd_jwt_credentials
            .into_nonempty_iter()
            .zip(key_identifiers_and_public_keys)
            .map(|(sd_jwt_credential, (key_identifier, public_key))| {
                let SdJwtCredential {
                    credential: unverified_sd_jwt,
                } = sd_jwt_credential;

                let sd_jwt = unverified_sd_jwt
                    .into_verified_against_trust_anchors(issuer_trust_anchors, &TimeGenerator)
                    .and_then(DecodedSdJwt::try_from)
                    .map_err(WalletIssuanceError::SdJwtVerification)?;

                let issued_credential_payload = CredentialPayload::from_sd_jwt(sd_jwt.clone())
                    .map_err(WalletIssuanceError::SdJwtCredentialPayloadError)?;

                if let OfferedCredentialMetadata::TypeMetadata { normalized, .. } = metadata {
                    let issued_claims = issued_credential_payload
                        .contents
                        .attributes
                        .claim_paths(AttributesTraversalBehaviour::OnlyLeaves);

                    // Verify whether each claims selective disclosability matches the metadata.
                    Self::verify_selective_disclosability_against_metadata(sd_jwt.sd_jwt(), issued_claims, normalized)?;
                }

                Self::validate_confirmation_key(&public_key, &issued_credential_payload)?;

                Ok((SdJwtCopy { key_identifier, sd_jwt }, issued_credential_payload))
            })
            .collect::<Result<VecNonEmpty<_>, WalletIssuanceError>>()?
            .into_nonempty_iter()
            .unzip();

        Ok(sd_jwts_and_payloads)
    }

    fn validate_confirmation_key(
        holder_pubkey: &PublicKey,
        credential_payload: &CredentialPayload,
    ) -> Result<(), WalletIssuanceError> {
        if credential_payload.confirmation_key.try_to_public_key()? != *holder_pubkey {
            return Err(WalletIssuanceError::PublicKeyMismatch);
        }

        Ok(())
    }

    fn verify_selective_disclosability_against_metadata(
        sd_jwt: &VerifiedSdJwt,
        issued_claims: Vec<VecNonEmpty<ClaimPath>>,
        metadata: &NormalizedTypeMetadata,
    ) -> Result<(), WalletIssuanceError> {
        // Note that this reads the selective disclosability of each claim, which is specific to SD-JWT VC Type
        // Metadata and therefore not available through the `AttestationMetadata` trait.
        let sd_metadata = metadata
            .claims()
            .iter()
            .map(|claim| (claim.path.as_ref().to_vec(), claim.sd))
            .collect();

        // Iterate over the issued_claims, validating each element in the path against the metadata.
        // This implementation will ignore any (optional) claims that do exist in the metadata but are not issued.
        // Validating whether all required claims are issued is done by `validate_attributes`.
        // This will also prevent traversing and decoding the same disclosures several times for nested disclosures.
        for issued_claim in issued_claims {
            Self::verify_claim_selective_disclosability_against_metadata(
                sd_jwt,
                issued_claim.as_slice(),
                &sd_metadata,
            )?;
        }

        Ok(())
    }

    fn verify_claim_selective_disclosability_against_metadata(
        sd_jwt: &VerifiedSdJwt,
        claim_to_verify: &[ClaimPath],
        sd_metadata: &HashMap<Vec<ClaimPath>, ClaimSelectiveDisclosureMetadata>,
    ) -> Result<(), WalletIssuanceError> {
        sd_jwt
            .verify_selective_disclosability(claim_to_verify, sd_metadata)
            .map_err(DecoderError::ClaimStructure)?;

        Ok(())
    }
}

/// Validate the SD-JWT VC Type Metadata document chain against the metadata integrity digest of a credential and return
/// the resulting [`VerifiedTypeMetadataDocuments`].
fn verify_metadata_integrity(
    metadata_integrity: Integrity,
    metadata_documents: SortedTypeMetadataDocuments,
) -> Result<VerifiedTypeMetadataDocuments, WalletIssuanceError> {
    // Check that the integrity hash received in the credential matches that of encoded JSON of the first metadata
    // document.
    let verified_metadata = metadata_documents
        .into_verified(metadata_integrity)
        .map_err(WalletIssuanceError::MetadataIntegrityVerification)?;

    Ok(verified_metadata)
}

/// Verify that all copies of the credential are consistent and return the first payload.
///
/// The copies are required to have identical payloads, issuer certificate chains and selective disclosability. The
/// following payload fields are not required to be identical:
/// - `iat`: may differ, e.g. when the issuer signs each copy separately or randomizes it for unlinkability.
/// - `cnf`: each copy is bound to a distinct holder key.
/// - `status`: each copy may have its own status list entry, so it can be revoked separately.
///
/// Under EUDI Wallet ARF requirement `ISSU_11a`, all copies in a batch must have the same technical validity period.
/// The wallet therefore checks that `exp` and `nbf` match across copies and stores one validity window per attestation.
fn verify_copies_consistency(
    credential_copies: &IssuedCredentialCopies,
    credential_payloads: VecNonEmpty<CredentialPayload>,
) -> Result<CredentialPayload, WalletIssuanceError> {
    let first_credential_payload = verify_payloads_consistency(credential_payloads)?;
    verify_issuer_certificate_chains_consistency(credential_copies)?;
    verify_selective_disclosability_consistency(credential_copies)?;

    Ok(first_credential_payload)
}

/// Verify that the payloads of all copies are equal, apart from the fields listed in [`verify_copies_consistency`],
/// and return the first.
fn verify_payloads_consistency(
    credential_payloads: VecNonEmpty<CredentialPayload>,
) -> Result<CredentialPayload, WalletIssuanceError> {
    let (first, rest) = credential_payloads.split_first();
    let CredentialPayload {
        contents: first_contents,
        vct_integrity: first_vct_integrity,
        issued_at: _,
        confirmation_key: _,
        status: _,
    } = first;

    if rest
        .iter()
        .any(|payload| payload.contents != *first_contents || payload.vct_integrity != *first_vct_integrity)
    {
        return Err(WalletIssuanceError::CredentialCopiesInconsistent);
    }

    Ok(credential_payloads.into_first())
}

/// Verifies that all copies of the credential have the same issuer certificate chain. The whole chain is compared, as
/// during disclosure the wallet matches the authority key identifiers requested by a verifier against the whole chain
/// of a single copy, so the outcome should not depend on the copy used.
fn verify_issuer_certificate_chains_consistency(
    credential_copies: &IssuedCredentialCopies,
) -> Result<(), WalletIssuanceError> {
    if !credential_copies.issuer_certificate_chains().into_iter().all_equal() {
        return Err(WalletIssuanceError::CredentialCopiesInconsistent);
    }

    Ok(())
}

/// Verifies that all SD-JWT copies of the credential have the same non-selectively disclosable claims. As
/// [`verify_payloads_consistency`] ensures the claims themselves are equal, each claim should be selectively
/// disclosable in the same way in every copy. This matters for claims of which the metadata allows either, as otherwise
/// the wallet's check on non-selectively disclosable claims during disclosure would depend on the copy used.
fn verify_selective_disclosability_consistency(
    credential_copies: &IssuedCredentialCopies,
) -> Result<(), WalletIssuanceError> {
    match credential_copies {
        // An mdoc has no notion of selective disclosability, as each attribute can be disclosed separately.
        IssuedCredentialCopies::Mdoc(_) => Ok(()),
        IssuedCredentialCopies::SdJwt(copies) => {
            let is_consistent = copies
                .iter()
                .map(|copy| copy.sd_jwt.sd_jwt().claim_disclosability())
                .process_results(|mut copies| copies.all_equal())
                .map_err(WalletIssuanceError::NonSelectivelyDisclosableClaims)?;

            if !is_consistent {
                return Err(WalletIssuanceError::CredentialCopiesInconsistent);
            }

            Ok(())
        }
    }
}

/// Verifies that the attributes of the issued credential are those described by the metadata of the credential
/// configuration, i.e. that all mandatory claims are present and that no undescribed attributes occur.
fn validate_attributes(
    payload: &CredentialPayload,
    metadata: &impl AttestationClaims,
) -> Result<(), WalletIssuanceError> {
    payload
        .contents
        .attributes
        .validate(metadata)
        .map_err(WalletIssuanceError::AttributesVerification)
}

/// Verifies that the issued credential matches the preview the issuer announced, i.e. that it contains exactly the
/// attributes and validity information the issuer said it would have.
fn verify_preview(
    credential_payload: &CredentialPayload,
    contents: &CredentialContents,
) -> Result<(), WalletIssuanceError> {
    if credential_payload.contents != *contents {
        return Err(WalletIssuanceError::IssuedCredentialMismatch {
            actual: Box::new(credential_payload.contents.clone()),
            expected: Box::new(contents.clone()),
        });
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::assert_matches;
    use std::borrow::Cow;
    use std::num::NonZeroU8;
    use std::sync::Arc;
    use std::time::Duration;
    use std::vec;

    use attestation_data::attributes::Attribute;
    use attestation_data::attributes::Attributes;
    use attestation_data::credential_payload::CredentialContents;
    use attestation_types::credential_format::Format;
    use attestation_types::credential_kind::CredentialKind;
    use attestation_types::pid_constants::ADDRESS_ATTESTATION_TYPE;
    use attestation_types::pid_constants::PID_ATTESTATION_TYPE;
    use attestation_types::status_claim::StatusListClaim;
    use base64::prelude::*;
    use chrono::Utc;
    use cose::TypedCose;
    use crypto::server_keys::KeyPair;
    use crypto::server_keys::generate::Ca;
    use derive_more::Constructor;
    use derive_more::Debug;
    use futures::FutureExt;
    use http::header::CONTENT_TYPE;
    use http_utils::httpmock::httpmock_reqwest_client_builder;
    use httpmock::MockServer;
    use jwe::algorithm::EcdhAlgorithm;
    use jwe::algorithm::EncryptionAlgorithm;
    use jwe::decryption::AllowedDecompression;
    use jwe::decryption::JweDecrypter;
    use jwe::decryption::JweEcdhSecretKey;
    use jwe::encryption::JwePublicKey;
    use jwe::error::JweDecryptionError;
    use jwt::jwk::jwk_to_public_key;
    use jwt::nonce::Nonce;
    use mdoc::IdentifierListInfo;
    use mdoc::IssuerSigned;
    use mdoc::MdocStatus;
    use mdoc::utils::serialization::TaggedBytes;
    use mime::APPLICATION_JSON;
    use mockall::predicate::eq;
    use oauth::errors::ErrorResponse;
    use oauth::errors::RemoteErrorCode;
    use oauth::issuer_identifier::IssuerIdentifier;
    use oauth::metadata::well_known::WellKnownMetadata;
    use oauth::token::TokenType;
    use p256::elliptic_curve::Generate;
    use reqwest::Method;
    use rstest::rstest;
    use sd_jwt::builder::SignedSdJwt;
    use sd_jwt::claims::ClaimName;
    use sd_jwt::error::ClaimError;
    use sd_jwt::sd_jwt::SdJwtVcClaims;
    use sd_jwt::test::conceal_and_sign;
    use sd_jwt_vc_metadata::TypeMetadata;
    use sd_jwt_vc_metadata::TypeMetadataDocuments;
    use sd_jwt_vc_metadata::UncheckedTypeMetadata;
    use serde_bytes::ByteBuf;
    use serde_json::json;
    use ssri::Integrity;
    use utils::generator::mock::MockTimeGenerator;
    use utils::vec_at_least::IntoNonEmptyIterator;
    use utils::vec_nonempty;
    use wscd::mock_remote::IssuanceMockRemoteWscd;
    use wscd::mock_remote::MOCK_CERTIFICATION_URL;
    use wscd::payload::key_attestation::KeyAttestation;
    use wscd::payload::key_attestation::KeyAttestationVerificationError;
    use wscd::payload::status_claim::TimeBoundedStatusClaim;
    use wscd::wia::mock::MockWiaClient;

    use super::*;
    use crate::authorization_details::AuthorizationDetails;
    use crate::credential::CredentialRequestProofs;
    use crate::credential::CredentialResponse;
    use crate::jwe::JweEncryptionAlgorithm;
    use crate::metadata::issuer_metadata::CredentialFormat;
    use crate::metadata::issuer_metadata::IssuerMetadata;
    use crate::metadata::oauth_metadata::IssuerAuthorizationServerMetadata;
    use crate::preview::CredentialPreviewResponse;
    use crate::token::CredentialPreview;
    use crate::token::VciTokenRequest;
    use crate::token::VciTokenResponse;
    use crate::wallet_issuance::TypeMetadataChainError;
    use crate::wallet_issuance::WalletIssuanceError;
    use crate::wallet_issuance::mock::RecordingWiaClient;

    impl<H> HttpIssuanceSession<H> {
        pub fn batch_size(&self) -> NonZeroU8 {
            self.session_state.batch_size
        }
    }

    fn invalid_grant_error() -> WalletIssuanceError {
        WalletIssuanceError::VciTokenRequest(Box::new(ErrorResponse {
            error: RemoteErrorCode::Known(VciTokenErrorCode::InvalidGrant),
            error_description: None,
            error_uri: None,
        }))
    }

    #[test]
    fn map_pre_authorized_token_error_translates_only_pre_authorized_invalid_grant() {
        use oauth::token::AuthorizationCode;
        let pre_authorized = VciTokenRequest::new_pre_authorized(AuthorizationCode::from("the-code".to_string()));
        let authorization_code = VciTokenRequest::new_authorization_code(
            AuthorizationCode::from("the-code".to_string()),
            "https://example.com/redirect".parse().unwrap(),
            "code-verifier".to_string(),
        );

        // Pre-authorized flow + invalid_grant is unambiguously "code no longer valid".
        assert_matches!(
            map_pre_authorized_token_error(invalid_grant_error(), &pre_authorized),
            WalletIssuanceError::PreAuthorizedCodeExpired
        );

        // Authorization-code flow: invalid_grant is shared with PKCE / client_id failures, so it must
        // not be translated.
        assert_matches!(
            map_pre_authorized_token_error(invalid_grant_error(), &authorization_code),
            WalletIssuanceError::VciTokenRequest(_)
        );

        // Any other error code in the pre-authorized flow is left untouched.
        let other = WalletIssuanceError::VciTokenRequest(Box::new(ErrorResponse {
            error: RemoteErrorCode::Known(VciTokenErrorCode::InvalidRequest),
            error_description: None,
            error_uri: None,
        }));
        assert_matches!(
            map_pre_authorized_token_error(other, &pre_authorized),
            WalletIssuanceError::VciTokenRequest(_)
        );
    }

    #[rstest]
    #[case(ClientAttestationChallengeMechanism::None, None, false)]
    #[case(
        ClientAttestationChallengeMechanism::Header(Nonce::from("header-challenge".to_string())),
        Some(Nonce::from("header-challenge".to_string())),
        false
    )]
    #[case(
        ClientAttestationChallengeMechanism::ChallengeEndpoint("https://example.com/challenge".parse().unwrap()),
        Some(Nonce::from("endpoint-challenge".to_string())),
        true
    )]
    fn test_create_client_auth_challenge_mechanism(
        #[case] mechanism: ClientAttestationChallengeMechanism,
        #[case] expected_challenge: Option<Nonce>,
        #[case] expect_challenge_request: bool,
    ) {
        let issuer_identifier: IssuerIdentifier = "https://example.com".parse().unwrap();
        let config_id = CredentialConfigurationId::from("config_id".to_string());
        let issuer_metadata = IssuerMetadata::new_mock(
            issuer_identifier,
            vec![(
                config_id,
                CredentialKind::new(Format::SdJwt, PID_ATTESTATION_TYPE.to_string()),
            )],
        );
        let oauth_metadata = IssuerAuthorizationServerMetadata::new_mock(issuer_metadata.issuer_identifier().clone());
        let batch_size = issuer_metadata.batch_size().try_into().unwrap();

        let mut mock_msg_client = MockVcMessageClient::new();
        // Fail the token request (the step right after the challenge is resolved and the WIA is issued) with an
        // unambiguous, recognizable error, so `create()` short-circuits there. This keeps the fixture minimal: only
        // `request_token` (and `request_challenge`) need to be mocked, without also having to mock the type
        // metadata/preview fetching, trust anchors, etc. that follow.
        mock_msg_client
            .expect_request_token()
            .once()
            .return_once(move |_url, _token_request, _dpop_header, _wia_disclosure| Err(invalid_grant_error()));
        if expect_challenge_request {
            mock_msg_client
                .expect_request_challenge()
                .once()
                .return_once(move |_url| Ok("endpoint-challenge".to_string().into()));
        }

        let wia_client = RecordingWiaClient::default();

        let error = HttpIssuanceSession::create(
            mock_msg_client,
            issuer_metadata.credential_configurations_supported,
            issuer_metadata.credential_issuer,
            issuer_metadata.endpoints,
            IssuerRegistration::new_mock(),
            batch_size,
            None,
            oauth_metadata.oauth_metadata.token_endpoint,
            mechanism,
            VciTokenRequest::new_mock(),
            &wia_client,
            &oauth_metadata.oauth_metadata.issuer,
            DpopState::generate(),
        )
        .now_or_never()
        .unwrap()
        .expect_err("should fail at the (mocked) token request, after the challenge has been resolved");

        // The failure should occur at the (mocked) token request, confirming that the challenge resolution itself
        // succeeded and did not short-circuit `create()` earlier.
        assert_matches!(error, WalletIssuanceError::PreAuthorizedCodeExpired);
        assert_eq!(*wia_client.received_challenge.borrow(), Some(expected_challenge));
    }

    #[derive(Debug, Clone)]
    enum TokenResponseFields {
        // Contains a list of credential config ids, each with a list of credential ids.
        AuthorizationDetails(Vec<(&'static str, Vec<&'static str>)>),
        // Contains a list of credential config ids.
        Scope(Vec<&'static str>),
        // Contains a combination of the two above variants.
        Both(Vec<(&'static str, Vec<&'static str>)>, Vec<&'static str>),
        Neither,
    }

    fn test_start_issuance(
        issuer_metadata: IssuerMetadata,
        preview_payloads: Vec<(CredentialId, CredentialConfigurationId, Format, CredentialContents)>,
        type_metadata: TypeMetadata,
        token_response_fields: &TokenResponseFields,
        expect_preview_request: bool,
    ) -> Result<HttpIssuanceSession<MockVcMessageClient>, WalletIssuanceError> {
        let authorization_details = match &token_response_fields {
            TokenResponseFields::AuthorizationDetails(identifiers) | TokenResponseFields::Both(identifiers, _) => {
                let (config_ids, credential_ids): (Vec<_>, Vec<_>) = identifiers
                    .iter()
                    .flat_map(|(config_id, credential_ids)| {
                        credential_ids.iter().map(|credential_id| {
                            (
                                CredentialConfigurationId::from(config_id.to_string()),
                                credential_id.to_string().into(),
                            )
                        })
                    })
                    .unzip();
                let credential_ids_and_identifiers =
                    VecNonEmpty::try_from(config_ids.iter().zip(credential_ids).collect_vec()).unwrap();

                Some(AuthorizationDetails::from_credential_ids_and_identifiers(
                    credential_ids_and_identifiers,
                ))
            }
            TokenResponseFields::Scope(_) | TokenResponseFields::Neither => None,
        };

        let scope = match &token_response_fields {
            TokenResponseFields::Scope(scope) | TokenResponseFields::Both(_, scope) => {
                Some(scope.iter().map(|value| value.to_string().parse().unwrap()).collect())
            }
            TokenResponseFields::AuthorizationDetails(_) | TokenResponseFields::Neither => None,
        };

        let mut mock_msg_client = MockVcMessageClient::new();
        mock_msg_client.expect_request_token().return_once(
            move |_url, _token_request, _dpop_header, _wia_disclosure| {
                let token_response = VciTokenResponse {
                    oauth_response: oauth::token::TokenResponse {
                        access_token: "access_token".to_string().into(),
                        token_type: TokenType::DPoP,
                        expires_in: None,
                        refresh_token: None,
                        scope,
                    },
                    authorization_details,
                };

                Ok(AuthorizationServerResponse::Success((token_response, None)))
            },
        );
        mock_msg_client
            .expect_request_challenge()
            .return_once(move |_url| Ok("challenge".to_string().into()));
        mock_msg_client.expect_request_type_metadata().returning(move |_url| {
            let (_, _, metadata_documents) = TypeMetadataDocuments::from_single_example(type_metadata.clone());

            Ok(metadata_documents)
        });

        mock_msg_client
            .expect_request_credential_preview()
            .times(usize::from(expect_preview_request))
            .return_once(move |_url, _access_token| {
                let previews = preview_payloads
                    .into_iter()
                    .map(
                        |(credential_id, config_id, format, preview_payload)| CredentialPreview {
                            credential_id,
                            config_id,
                            format,
                            credential_payload: preview_payload,
                        },
                    )
                    .collect_vec()
                    .try_into()
                    .unwrap();

                Ok(CredentialPreviewResponse {
                    credential_previews: previews,
                })
            });

        let oauth_metadata = IssuerAuthorizationServerMetadata::new_mock(issuer_metadata.issuer_identifier().clone());

        let batch_size = issuer_metadata.batch_size().try_into().unwrap();
        HttpIssuanceSession::create(
            mock_msg_client,
            issuer_metadata.credential_configurations_supported,
            issuer_metadata.credential_issuer,
            issuer_metadata.endpoints,
            IssuerRegistration::new_mock(),
            batch_size,
            None,
            oauth_metadata.oauth_metadata.token_endpoint,
            ClientAttestationChallengeMechanism::ChallengeEndpoint(
                oauth_metadata
                    .client_attestation_metadata_extension
                    .challenge_endpoint
                    .unwrap(),
            ),
            VciTokenRequest::new_mock(),
            &MockWiaClient::new(),
            &oauth_metadata.oauth_metadata.issuer,
            DpopState::generate(),
        )
        .now_or_never()
        .unwrap()
    }

    #[rstest]
    #[case::authorization_details(
        TokenResponseFields::AuthorizationDetails(vec![("config_id", vec!["credential_id"])]),
        false
    )]
    #[case::authorization_details_extra_configs(
        TokenResponseFields::AuthorizationDetails(vec![("config_id", vec!["credential_id"])]),
        true
    )]
    #[case::scope(TokenResponseFields::Scope(vec!["config_id_scope"]), false)]
    #[case::scope_extra_configs(TokenResponseFields::Scope(vec!["config_id_scope"]), true)]
    #[case::authorization_details_and_scope(
        TokenResponseFields::Both(vec![("config_id", vec!["credential_id"])], vec!["config_id_scope"]),
        false
    )]
    #[case::authorization_details_and_invalid_scope(
        TokenResponseFields::Both(vec![("config_id", vec!["credential_id"])], vec!["invalid_scope"]),
        false
    )]
    #[case::authorization_details_and_scope_extra_configs(
        TokenResponseFields::Both(vec![("config_id", vec!["credential_id"])], vec!["config_id_scope"]),
        true
    )]
    #[case::no_authorization_details_or_scope(TokenResponseFields::Neither, false)]
    // Note that the credential configurations cannot be limited if the Token Response contains neither
    // `authorization_details` nor `scope`.
    fn test_start_issuance_ok(
        #[case] token_response_fields: TokenResponseFields,
        #[case] has_extra_credential_configs: bool,
    ) {
        let config_id = CredentialConfigurationId::from("config_id".to_string());
        let mut credential_configs = vec![(
            config_id.clone(),
            CredentialKind::new(Format::SdJwt, PID_ATTESTATION_TYPE.to_string()),
        )];

        if has_extra_credential_configs {
            credential_configs.push((
                CredentialConfigurationId::from("other_config_id".to_string()),
                CredentialKind::new(Format::SdJwt, "other_vct".to_string()),
            ))
        }

        let session = test_start_issuance(
            IssuerMetadata::new_mock("https://example.com".parse().unwrap(), credential_configs),
            vec![(
                "credential_id".to_string().into(),
                config_id,
                Format::SdJwt,
                CredentialContents::nl_pid_example(&MockTimeGenerator::default()),
            )],
            TypeMetadata::pid_example(),
            &token_response_fields,
            true,
        )
        .expect("starting issuance session should succeed");

        let Ok(preview) = session.credential_previews().unwrap().into_iter().exactly_one() else {
            panic!("issuance session should contain exactly one preview")
        };

        assert_matches!(
                &preview.credential_payload.attributes.as_ref()["family_name"],
                Attribute::Text(v) if v == "De Bruijn");

        let OfferedCredentialMetadata::TypeMetadata { normalized, .. } = preview.metadata else {
            panic!("session should contain type metadata for the credential configuration");
        };

        assert_eq!(
            *normalized,
            TypeMetadataDocuments::from_single_example(TypeMetadata::pid_example())
                .2
                .into_normalized(&preview.credential_payload.attestation_type)
                .unwrap()
                .0
        );
    }

    #[rstest]
    #[case::authorization_details(
        TokenResponseFields::AuthorizationDetails(vec![("config_id", vec!["credential_id_1", "credential_id_2"])]),
        vec![
            OfferedCredential::new_by_credential_id(
                "credential_id_1".to_string().into(),
                "config_id".to_string().into(),
                Format::SdJwt,
            ),
            OfferedCredential::new_by_credential_id(
                "credential_id_2".to_string().into(),
                "config_id".to_string().into(),
                Format::SdJwt,
            ),
        ]
    )]
    #[case::scope(
        TokenResponseFields::Scope(vec!["config_id_scope"]),
        vec![OfferedCredential::new_by_config_id("config_id".to_string().into(), Format::SdJwt)]
    )]
    #[case::no_authorization_details_or_scope(
        TokenResponseFields::Neither,
        vec![OfferedCredential::new_by_config_id("config_id".to_string().into(), Format::SdJwt)]
    )]
    fn test_start_issuance_without_preview_endpoint(
        #[case] token_response_fields: TokenResponseFields,
        #[case] expected_offered_credentials: Vec<OfferedCredential>,
    ) {
        let config_id = CredentialConfigurationId::from("config_id".to_string());
        let mut issuer_metadata = IssuerMetadata::new_mock(
            "https://example.com".parse().unwrap(),
            vec![(
                config_id.clone(),
                CredentialKind::new(Format::SdJwt, PID_ATTESTATION_TYPE.to_string()),
            )],
        );
        issuer_metadata.endpoints.credential_preview_endpoint = None;

        let session = test_start_issuance(
            issuer_metadata,
            vec![],
            TypeMetadata::pid_example(),
            &token_response_fields,
            false,
        )
        .expect("starting issuance session should succeed");

        assert!(session.credential_previews().is_none());

        // Without previews, the offered credentials are determined by the Credential Configurations and the Token
        // Response only.
        let OfferedCredentials::WithoutPreviews(offered_credentials) = &session.session_state.offered_credentials
        else {
            panic!("issuance session should not contain previews");
        };
        assert_eq!(
            offered_credentials.iter().collect::<HashSet<_>>(),
            expected_offered_credentials.iter().collect::<HashSet<_>>()
        );

        // The metadata of the Credential Configuration should still be fetched.
        assert_matches!(
            session.session_state.metadata.get(&config_id),
            Some(OfferedCredentialMetadata::TypeMetadata { .. })
        );
    }

    #[test]
    fn test_start_issuance_authorization_details_duplicate_credential_ids() {
        let error = test_start_issuance(
            IssuerMetadata::new_mock(
                "https://example.com".parse().unwrap(),
                vec![
                    (
                        CredentialConfigurationId::from("mdoc_config_id".to_string()),
                        CredentialKind::new(Format::MsoMdoc, PID_ATTESTATION_TYPE.to_string()),
                    ),
                    (
                        CredentialConfigurationId::from("sd_jwt_config_id".to_string()),
                        CredentialKind::new(Format::SdJwt, PID_ATTESTATION_TYPE.to_string()),
                    ),
                ],
            ),
            vec![
                (
                    "credential_id".to_string().into(),
                    CredentialConfigurationId::from("mdoc_config_id".to_string()),
                    Format::MsoMdoc,
                    CredentialContents::nl_pid_example(&MockTimeGenerator::default()),
                ),
                (
                    "credential_id".to_string().into(),
                    CredentialConfigurationId::from("sd_jwt_config_id".to_string()),
                    Format::SdJwt,
                    CredentialContents::nl_pid_example(&MockTimeGenerator::default()),
                ),
            ],
            TypeMetadata::pid_example(),
            &TokenResponseFields::AuthorizationDetails(vec![
                ("mdoc_config_id", vec!["credential_id"]),
                ("sd_jwt_config_id", vec!["credential_id"]),
            ]),
            false,
        )
        .expect_err("starting issuance session should fail");

        let expected_duplicates = HashMap::from([(
            "credential_id".to_string().into(),
            HashSet::from([
                CredentialConfigurationId::from("mdoc_config_id".to_string()),
                CredentialConfigurationId::from("sd_jwt_config_id".to_string()),
            ]),
        )]);
        assert_matches!(
            error,
            WalletIssuanceError::AuthorizationDetailsDuplicateCredentialIds(duplicates)
                if duplicates == expected_duplicates
        );
    }

    #[test]
    fn test_start_issuance_authorization_details_unknown_credential_config_ids() {
        let error = test_start_issuance(
            IssuerMetadata::new_mock(
                "https://example.com".parse().unwrap(),
                vec![(
                    CredentialConfigurationId::from("config_id".to_string()),
                    CredentialKind::new(Format::SdJwt, PID_ATTESTATION_TYPE.to_string()),
                )],
            ),
            vec![(
                "credential_id".to_string().into(),
                CredentialConfigurationId::from("config_id".to_string()),
                Format::SdJwt,
                CredentialContents::nl_pid_example(&MockTimeGenerator::default()),
            )],
            TypeMetadata::pid_example(),
            &TokenResponseFields::AuthorizationDetails(vec![("unknown_config_id", vec!["credential_id"])]),
            false,
        )
        .expect_err("starting issuance session should fail");

        assert_matches!(
            error,
            WalletIssuanceError::AuthorizationDetailsUnknownCredentialConfigIds(config_ids)
                if config_ids == vec![CredentialConfigurationId::from("unknown_config_id".to_string())]
        );
    }

    #[test]
    fn test_start_issuance_token_response_empty_scope() {
        let error = test_start_issuance(
            IssuerMetadata::new_mock(
                "https://example.com".parse().unwrap(),
                vec![(
                    CredentialConfigurationId::from("config_id".to_string()),
                    CredentialKind::new(Format::SdJwt, PID_ATTESTATION_TYPE.to_string()),
                )],
            ),
            vec![(
                "credential_id".to_string().into(),
                CredentialConfigurationId::from("config_id".to_string()),
                Format::SdJwt,
                CredentialContents::nl_pid_example(&MockTimeGenerator::default()),
            )],
            TypeMetadata::pid_example(),
            &TokenResponseFields::Scope(vec![]),
            false,
        )
        .expect_err("starting issuance session should fail");

        assert_matches!(error, WalletIssuanceError::TokenResponseEmptyScope);
    }

    #[test]
    fn test_start_issuance_token_response_unknown_scope() {
        let error = test_start_issuance(
            IssuerMetadata::new_mock(
                "https://example.com".parse().unwrap(),
                vec![(
                    CredentialConfigurationId::from("config_id".to_string()),
                    CredentialKind::new(Format::SdJwt, PID_ATTESTATION_TYPE.to_string()),
                )],
            ),
            vec![(
                "credential_id".to_string().into(),
                CredentialConfigurationId::from("config_id".to_string()),
                Format::SdJwt,
                CredentialContents::nl_pid_example(&MockTimeGenerator::default()),
            )],
            TypeMetadata::pid_example(),
            &TokenResponseFields::Scope(vec!["unknown_config_id_scope"]),
            false,
        )
        .expect_err("starting issuance session should fail");

        assert_matches!(
            error,
            WalletIssuanceError::TokenResponseUnknownScope(scopes)
                if scopes == vec!["unknown_config_id_scope".parse().unwrap()]
        );
    }

    #[test]
    fn test_start_issuance_type_metadata_verification_error() {
        let config_id = CredentialConfigurationId::from("config_id".to_string());
        let error = test_start_issuance(
            IssuerMetadata::new_mock(
                "https://example.com".parse().unwrap(),
                vec![(
                    config_id.clone(),
                    CredentialKind::new(Format::SdJwt, PID_ATTESTATION_TYPE.to_string()),
                )],
            ),
            vec![(
                "credential_id".to_string().into(),
                config_id,
                Format::SdJwt,
                CredentialContents::example_empty(PID_ATTESTATION_TYPE, &MockTimeGenerator::default()),
            )],
            TypeMetadata::empty_example_with_attestation_type("other_attestation_type"),
            &TokenResponseFields::Neither,
            false,
        )
        .expect_err("starting issuance session should not succeed");

        assert_matches!(error, WalletIssuanceError::TypeMetadataVerification(_));
    }

    #[test]
    fn test_start_issuance_metadata_missing() {
        // Create issuer metadata for an SD-JWT configuration that has neither a type metadata URI nor Credential
        // Metadata to fall back on.
        let config_id = CredentialConfigurationId::from("config_id".to_string());
        let mut issuer_metadata = IssuerMetadata::new_mock(
            "https://example.com".parse().unwrap(),
            vec![(
                config_id.clone(),
                CredentialKind::new(Format::SdJwt, PID_ATTESTATION_TYPE.to_string()),
            )],
        );
        issuer_metadata
            .credential_configurations_supported
            .values_mut()
            .for_each(|config| {
                set_type_metadata_uri(config, None);
                config.credential_metadata = None;
            });

        let error = test_start_issuance(
            issuer_metadata,
            vec![(
                "credential_id".to_string().into(),
                config_id.clone(),
                Format::SdJwt,
                CredentialContents::nl_pid_example(&MockTimeGenerator::default()),
            )],
            TypeMetadata::pid_example(),
            &TokenResponseFields::Neither,
            false,
        )
        .expect_err("starting issuance session should not succeed");

        assert_matches!(
            error,
            WalletIssuanceError::MetadataMissing(missing_config_ids) if missing_config_ids == vec![config_id]
        );
    }

    /// Create mock issuer metadata where the configurations with the specified IDs have an unsupported format.
    fn issuer_metadata_with_unsupported_formats(
        config_ids: Vec<CredentialConfigurationId>,
        unsupported_config_ids: &[CredentialConfigurationId],
    ) -> IssuerMetadata {
        let mut issuer_metadata = IssuerMetadata::new_mock(
            "https://example.com".parse().unwrap(),
            config_ids
                .into_iter()
                .map(|config_id| {
                    (
                        config_id,
                        CredentialKind::new(Format::SdJwt, PID_ATTESTATION_TYPE.to_string()),
                    )
                })
                .collect(),
        );

        for config_id in unsupported_config_ids {
            issuer_metadata
                .credential_configurations_supported
                .get_mut(config_id)
                .unwrap()
                .format = CredentialFormat::Other {
                format: "jwt_vc_json".to_string(),
            };
        }

        issuer_metadata
    }

    #[rstest]
    #[case::authorization_details(TokenResponseFields::AuthorizationDetails(vec![
        ("config_id", vec!["credential_id"]),
        ("unsupported_config_id", vec!["unsupported_credential_id"]),
    ]))]
    #[case::scope(TokenResponseFields::Scope(vec!["config_id_scope", "unsupported_config_id_scope"]))]
    #[case::no_authorization_details_or_scope(TokenResponseFields::Neither)]
    fn test_start_issuance_unsupported_format_discarded(#[case] token_response_fields: TokenResponseFields) {
        let config_id = CredentialConfigurationId::from("config_id".to_string());
        let unsupported_config_id = CredentialConfigurationId::from("unsupported_config_id".to_string());
        let issuer_metadata = issuer_metadata_with_unsupported_formats(
            vec![config_id.clone(), unsupported_config_id.clone()],
            &[unsupported_config_id],
        );

        // The issuer only provides a preview for the configuration with a supported format.
        let session = test_start_issuance(
            issuer_metadata,
            vec![(
                "credential_id".to_string().into(),
                config_id.clone(),
                Format::SdJwt,
                CredentialContents::nl_pid_example(&MockTimeGenerator::default()),
            )],
            TypeMetadata::pid_example(),
            &token_response_fields,
            true,
        )
        .expect("starting issuance session should succeed");

        let Ok((offered_credential, _preview)) = session
            .session_state
            .offered_credentials
            .nonempty_iter()
            .into_iter()
            .exactly_one()
        else {
            panic!("issuance session should contain exactly one offered credential")
        };
        assert_eq!(offered_credential.config_id, config_id);
    }

    #[rstest]
    #[case::authorization_details(
        TokenResponseFields::AuthorizationDetails(vec![("unsupported_config_id", vec!["unsupported_credential_id"])])
    )]
    #[case::scope(TokenResponseFields::Scope(vec!["unsupported_config_id_scope"]))]
    #[case::no_authorization_details_or_scope(TokenResponseFields::Neither)]
    fn test_start_issuance_error_no_supported_format(#[case] token_response_fields: TokenResponseFields) {
        let unsupported_config_id = CredentialConfigurationId::from("unsupported_config_id".to_string());
        let issuer_metadata = issuer_metadata_with_unsupported_formats(
            vec![unsupported_config_id.clone()],
            std::slice::from_ref(&unsupported_config_id),
        );

        let error = test_start_issuance(
            issuer_metadata,
            vec![(
                "unsupported_credential_id".to_string().into(),
                unsupported_config_id,
                Format::SdJwt,
                CredentialContents::nl_pid_example(&MockTimeGenerator::default()),
            )],
            TypeMetadata::pid_example(),
            &token_response_fields,
            false,
        )
        .expect_err("starting issuance session should not succeed");

        assert_matches!(error, WalletIssuanceError::NoSupportedCredentialConfigurations);
    }

    #[test]
    fn test_start_issuance_sd_jwt_credential_metadata_fallback() {
        // Create issuer metadata for an SD-JWT configuration that has no type metadata URI, but does have
        // Credential Metadata to fall back on.
        let config_id = CredentialConfigurationId::from("config_id".to_string());
        let mut issuer_metadata = IssuerMetadata::new_mock(
            "https://example.com".parse().unwrap(),
            vec![(
                config_id.clone(),
                CredentialKind::new(Format::SdJwt, PID_ATTESTATION_TYPE.to_string()),
            )],
        );
        issuer_metadata
            .credential_configurations_supported
            .values_mut()
            .for_each(|config| {
                set_type_metadata_uri(config, None);
                config.credential_metadata = Some(CredentialMetadata::new_example(&["family_name"]));
            });

        let session = test_start_issuance(
            issuer_metadata,
            vec![(
                "credential_id".to_string().into(),
                config_id,
                Format::SdJwt,
                CredentialContents::nl_pid_example(&MockTimeGenerator::default()),
            )],
            TypeMetadata::pid_example(),
            &TokenResponseFields::Neither,
            true,
        )
        .expect("starting issuance session should succeed");

        let Ok(preview) = session.credential_previews().unwrap().into_iter().exactly_one() else {
            panic!("issuance session should contain exactly one preview")
        };

        // The SD-JWT configuration has no type metadata URI, so it should fall back to its Credential Metadata.
        assert_matches!(preview.metadata, OfferedCredentialMetadata::CredentialMetadata(_));
    }

    #[test]
    fn test_start_issuance_sd_jwt_type_metadata_preferred_over_credential_metadata() {
        // Create issuer metadata for an SD-JWT configuration that has both a type metadata URI and Credential Metadata.
        let config_id = CredentialConfigurationId::from("config_id".to_string());
        let mut issuer_metadata = IssuerMetadata::new_mock(
            "https://example.com".parse().unwrap(),
            vec![(
                config_id.clone(),
                CredentialKind::new(Format::SdJwt, PID_ATTESTATION_TYPE.to_string()),
            )],
        );
        issuer_metadata
            .credential_configurations_supported
            .values_mut()
            .for_each(|config| {
                config.credential_metadata = Some(CredentialMetadata::new_example(&["family_name"]));
            });

        let session = test_start_issuance(
            issuer_metadata,
            vec![(
                "credential_id".to_string().into(),
                config_id,
                Format::SdJwt,
                CredentialContents::nl_pid_example(&MockTimeGenerator::default()),
            )],
            TypeMetadata::pid_example(),
            &TokenResponseFields::Neither,
            true,
        )
        .expect("starting issuance session should succeed");

        let Ok(credential_preview) = session
            .credential_previews()
            .expect("issuance session should contain previews")
            .into_iter()
            .exactly_one()
        else {
            panic!("issuance session should contain exactly one preview")
        };

        // The SD-JWT configuration has a type metadata URI, so its Type Metadata should be used.
        assert_matches!(
            credential_preview.metadata,
            OfferedCredentialMetadata::TypeMetadata { .. }
        );
    }

    #[test]
    fn test_start_issuance_type_metadata_host_mismatch() {
        // Create issuer metadata with incorrect type_metadata_uri.
        let config_id = CredentialConfigurationId::from("config_id".to_string());
        let issuer_metadata = IssuerMetadata::new_mock(
            "https://example.com".parse().unwrap(),
            vec![(
                config_id.clone(),
                CredentialKind::new(Format::SdJwt, PID_ATTESTATION_TYPE.to_string()),
            )],
        );
        let type_metadata_uri = IssuerUrl::try_new("https://metadata.example.com").unwrap();
        let mut config = issuer_metadata.credential_configurations_supported[&config_id].clone();
        set_type_metadata_uri(&mut config, Some(type_metadata_uri.clone()));
        let issuer_metadata = IssuerMetadata {
            credential_configurations_supported: [(config_id.clone(), config)].into(),
            ..issuer_metadata
        };

        let configured_issuer_identifier = issuer_metadata.credential_issuer.clone();
        let error = test_start_issuance(
            issuer_metadata,
            vec![(
                "credential_id".to_string().into(),
                config_id,
                Format::SdJwt,
                CredentialContents::nl_pid_example(&MockTimeGenerator::default()),
            )],
            TypeMetadata::pid_example(),
            &TokenResponseFields::Neither,
            false,
        )
        .expect_err("starting issuance session should not succeed");

        assert_matches!(
            error,
            WalletIssuanceError::TypeMetadataHostMismatch(issuer_identifier, uris)
                if *issuer_identifier == configured_issuer_identifier && *uris.as_ref() == vec![type_metadata_uri]
        );
    }

    #[test]
    fn test_fetch_metadata_shared_type_metadata_uri() {
        let issuer_identifier: IssuerIdentifier = "https://example.com".parse().unwrap();
        let pid_config_id = CredentialConfigurationId::from("pid_config_id".to_string());
        let other_config_id = CredentialConfigurationId::from("other_config_id".to_string());

        // Both configurations carry the same type metadata URI and have the same vct value.
        let issuer_metadata = IssuerMetadata::new_mock(
            issuer_identifier.clone(),
            vec![(
                pid_config_id.clone(),
                CredentialKind::new(Format::SdJwt, PID_ATTESTATION_TYPE.to_string()),
            )],
        );
        let config = SupportedConfiguration::try_new(
            issuer_metadata
                .credential_configurations_supported
                .get(&pid_config_id)
                .unwrap()
                .clone(),
        )
        .unwrap();

        // The metadata should be fetched only once.
        let mut mock_msg_client = MockVcMessageClient::new();
        mock_msg_client
            .expect_request_type_metadata()
            .times(1)
            .returning(|_url| {
                let (_, _, documents) = TypeMetadataDocuments::from_single_example(TypeMetadata::pid_example());
                Ok(documents)
            });

        let metadata = HttpIssuanceSession::fetch_metadata(
            vec![(&pid_config_id, &config), (&other_config_id, &config)],
            &issuer_identifier,
            &mock_msg_client,
        )
        .now_or_never()
        .unwrap()
        .expect("fetching metadata should succeed");

        assert_eq!(metadata.len(), 2);
        assert!(metadata.contains_key(&pid_config_id));
        assert!(metadata.contains_key(&other_config_id));

        // The normalized SD-JWT VC Type Metadata for both Credential Configurations should be exactly the same.
        match (metadata.get(&pid_config_id), metadata.get(&other_config_id)) {
            (
                Some(OfferedCredentialMetadata::TypeMetadata {
                    normalized: pid_normalized,
                    ..
                }),
                Some(OfferedCredentialMetadata::TypeMetadata {
                    normalized: other_normalized,
                    ..
                }),
            ) => {
                assert_eq!(pid_normalized, other_normalized);
            }
            _ => {
                panic!("metadata for both credential configurations should be SD-JWT VC Type Metadata");
            }
        }
    }

    #[test]
    fn test_start_issuance_type_metadata_multiple_vcts() {
        // Create issuer metadata with a type_metadata_uri that is used by two distinct credential configurations.
        let pid_config_id = CredentialConfigurationId::from("pid_config_id".to_string());
        let address_config_id = CredentialConfigurationId::from("address_config_id".to_string());

        let mut issuer_metadata = IssuerMetadata::new_mock(
            "https://example.com".parse().unwrap(),
            vec![(
                pid_config_id.clone(),
                CredentialKind::new(Format::SdJwt, PID_ATTESTATION_TYPE.to_string()),
            )],
        );
        let mut address_credential_config = issuer_metadata
            .credential_configurations_supported
            .get(&pid_config_id)
            .unwrap()
            .clone();
        let CredentialFormat::SdJwt {
            vct, type_metadata_uri, ..
        } = &mut address_credential_config.format
        else {
            unreachable!()
        };
        *vct = ADDRESS_ATTESTATION_TYPE.to_string();
        let expected_type_metadata_uri = type_metadata_uri.clone().unwrap();
        issuer_metadata
            .credential_configurations_supported
            .insert(address_config_id.clone(), address_credential_config);

        let error = test_start_issuance(
            issuer_metadata,
            vec![
                (
                    "pid_credential_id".to_string().into(),
                    pid_config_id,
                    Format::SdJwt,
                    CredentialContents::nl_pid_example(&MockTimeGenerator::default()),
                ),
                (
                    "address_credential_id".to_string().into(),
                    address_config_id,
                    Format::SdJwt,
                    CredentialContents::nl_pid_address_example(&MockTimeGenerator::default()),
                ),
            ],
            TypeMetadata::pid_example(),
            &TokenResponseFields::Neither,
            false,
        )
        .expect_err("starting issuance session should not succeed");

        assert_matches!(
            error,
            WalletIssuanceError::TypeMetadataUriMultipleVcts(multi_vct_uris)
                if multi_vct_uris.len() == 1 &&
                    multi_vct_uris.first().unwrap().0 == expected_type_metadata_uri &&
                    multi_vct_uris
                        .first()
                        .unwrap()
                        .1
                        .iter()
                        .map(String::as_str)
                        .sorted()
                        .eq([ADDRESS_ATTESTATION_TYPE, PID_ATTESTATION_TYPE])
        );
    }

    #[rstest]
    #[case::authorization_details(
        TokenResponseFields::AuthorizationDetails(vec![
            ("config_id_1", vec!["credential_id_1"]),
            ("config_id_2", vec!["credential_id_2"]),
            ("config_id_3", vec!["credential_id_3"])
        ])
    )]
    #[case::scope(TokenResponseFields::Scope(vec!["config_id_1_scope", "config_id_2_scope", "config_id_3_scope"]))]
    #[case::no_authorization_details_or_scope(TokenResponseFields::Neither)]
    fn test_start_issuance_error_preview_missing_credential(#[case] token_response_fields: TokenResponseFields) {
        let error = test_start_issuance(
            IssuerMetadata::new_mock(
                "https://example.com".parse().unwrap(),
                vec![
                    (
                        CredentialConfigurationId::from("config_id_1".to_string()),
                        CredentialKind::new(Format::SdJwt, PID_ATTESTATION_TYPE.to_string()),
                    ),
                    (
                        CredentialConfigurationId::from("config_id_2".to_string()),
                        CredentialKind::new(Format::SdJwt, PID_ATTESTATION_TYPE.to_string()),
                    ),
                    (
                        CredentialConfigurationId::from("config_id_3".to_string()),
                        CredentialKind::new(Format::MsoMdoc, PID_ATTESTATION_TYPE.to_string()),
                    ),
                ],
            ),
            vec![
                (
                    "credential_id_1".to_string().into(),
                    CredentialConfigurationId::from("config_id_1".to_string()),
                    Format::SdJwt,
                    CredentialContents::nl_pid_example(&MockTimeGenerator::default()),
                ),
                (
                    "credential_id_3".to_string().into(),
                    CredentialConfigurationId::from("config_id_3".to_string()),
                    Format::SdJwt,
                    CredentialContents::nl_pid_example(&MockTimeGenerator::default()),
                ),
            ],
            TypeMetadata::pid_example(),
            &token_response_fields,
            true,
        )
        .expect_err("starting issuance session should fail");

        let (expected_credential_id_2, expected_credential_id_3) = match token_response_fields {
            TokenResponseFields::AuthorizationDetails(_) | TokenResponseFields::Both(_, _) => (
                Some("credential_id_2".to_string().into()),
                Some("credential_id_3".to_string().into()),
            ),
            TokenResponseFields::Scope(_) | TokenResponseFields::Neither => (None, None),
        };
        let expected_missing = HashSet::from([
            (
                "config_id_2".to_string().into(),
                expected_credential_id_2,
                Format::SdJwt,
            ),
            (
                "config_id_3".to_string().into(),
                expected_credential_id_3,
                Format::MsoMdoc,
            ),
        ]);
        assert_matches!(
            error,
            WalletIssuanceError::PreviewMissingCredentials(missing) if missing == expected_missing
        );
    }

    #[rstest]
    #[case::authorization_details(
        TokenResponseFields::AuthorizationDetails(vec![("config_id_1", vec!["credential_id_1_1"])])
    )]
    #[case::scope(TokenResponseFields::Scope(vec!["config_id_1_scope"]))]
    #[case::no_authorization_details_or_scope(TokenResponseFields::Neither)]
    fn test_start_issuance_error_preview_excess_credentials(#[case] token_response_fields: TokenResponseFields) {
        let error = test_start_issuance(
            IssuerMetadata::new_mock(
                "https://example.com".parse().unwrap(),
                vec![(
                    CredentialConfigurationId::from("config_id_1".to_string()),
                    CredentialKind::new(Format::SdJwt, PID_ATTESTATION_TYPE.to_string()),
                )],
            ),
            vec![
                (
                    "credential_id_1_1".to_string().into(),
                    CredentialConfigurationId::from("config_id_1".to_string()),
                    Format::MsoMdoc,
                    CredentialContents::nl_pid_example(&MockTimeGenerator::default()),
                ),
                (
                    "credential_id_1_1".to_string().into(),
                    CredentialConfigurationId::from("config_id_1".to_string()),
                    Format::SdJwt,
                    CredentialContents::nl_pid_example(&MockTimeGenerator::default()),
                ),
                (
                    "credential_id_2_1".to_string().into(),
                    CredentialConfigurationId::from("config_id_2".to_string()),
                    Format::SdJwt,
                    CredentialContents::nl_pid_example(&MockTimeGenerator::default()),
                ),
                (
                    "credential_id_1_2".to_string().into(),
                    CredentialConfigurationId::from("config_id_1".to_string()),
                    Format::SdJwt,
                    CredentialContents::nl_pid_example(&MockTimeGenerator::default()),
                ),
            ],
            TypeMetadata::pid_example(),
            &token_response_fields,
            true,
        )
        .expect_err("starting issuance session should fail");

        let expected_excess = vec![
            (
                "config_id_1".to_string().into(),
                "credential_id_1_1".to_string().into(),
                Format::MsoMdoc,
            ),
            (
                "config_id_2".to_string().into(),
                "credential_id_2_1".to_string().into(),
                Format::SdJwt,
            ),
            (
                "config_id_1".to_string().into(),
                "credential_id_1_2".to_string().into(),
                Format::SdJwt,
            ),
        ];
        assert_matches!(error, WalletIssuanceError::PreviewExcessCredentials(excess) if excess == expected_excess);
    }

    /// Replace the `type_metadata_uri` of an SD-JWT credential configuration.
    fn set_type_metadata_uri(config: &mut CredentialConfiguration, uri: Option<IssuerUrl>) {
        let CredentialFormat::SdJwt { type_metadata_uri, .. } = &mut config.format else {
            panic!("credential configuration should be an SD-JWT")
        };

        *type_metadata_uri = uri;
    }

    #[rstest]
    #[tokio::test]
    async fn test_http_vc_message_client_request_credential(
        #[values(
            /// unencrypted_response
            false,
            /// encrypted_response
            true,
        )]
        response_is_encrypted: bool,
    ) {
        let server = MockServer::start_async().await;
        let mock = server
            .mock_async(|when, then| {
                when.method(httpmock::Method::POST)
                    .path("/credential")
                    .header(AUTHORIZATION.as_str(), "DPoP token")
                    .header(DPOP_HEADER_NAME, "foo.bar")
                    .body("encrypted request");

                if response_is_encrypted {
                    then.header(CONTENT_TYPE.as_str(), APPLICATION_JWT).body("jwe");
                } else {
                    then.header(CONTENT_TYPE.as_str(), APPLICATION_JSON.essence_str()).body(
                        json!({
                            "transaction_id": "8xLOxBtZp8",
                            "interval" : 3600
                        })
                        .to_string(),
                    );
                }
            })
            .await;

        let client = HttpVcMessageClient::new(HttpClient::try_new(httpmock_reqwest_client_builder()).unwrap());
        let response = client
            .request_credential(
                server.url("/credential").parse().unwrap(),
                CredentialRequestBody::Encrypted("encrypted request".to_string()),
                &"foo.bar".parse().unwrap(),
                &"token".to_string().into(),
            )
            .await
            .expect("sending Credential Request should succeed");

        mock.assert_calls_async(1).await;

        if response_is_encrypted {
            assert_matches!(response, Attempt::Success(CredentialResponseBody::Encrypted(jwe)) if jwe == "jwe")
        } else {
            assert_matches!(response, Attempt::Success(CredentialResponseBody::Plain(_)))
        }
    }

    /// Given the fact that Credential Request encryption is used, this type contains different options concerning both
    /// Credential Request encryption and Credential Response encryption.
    #[derive(Debug, Clone, Copy, Constructor)]
    struct CredentialMessageEncryptionOptions {
        request_compression: RequestEncryptionCompression,
        response_payload: ResponsePayload,
    }

    /// This describes two possible Credential Request encryption scenarios:
    ///
    /// - Avoiding use of a compression algorithm.
    /// - Using the Deflate compression algorithm.
    #[derive(Debug, Clone, Copy)]
    enum RequestEncryptionCompression {
        WithoutCompression,
        WithDeflateCompression,
    }

    /// This describes two possible scenarios for the Credential Response payload:
    ///
    /// - The payload is not encrypted.
    /// - The payload is encrypted using the provided key and encryption algorithms.
    #[derive(Debug, Clone, Copy)]
    enum ResponsePayload {
        Plain,
        Encrypted(EcdhAlgorithm, EncryptionAlgorithm),
    }

    /// Return a new session ready for `accept_issuance()`. If `has_previews` is `false`, the previews are only used to
    /// determine the offered credentials and then discarded, as if the issuer had no Credential Preview endpoint.
    fn new_session_state(
        credential_previews: Vec<CredentialPreview>,
        metadata: HashMap<CredentialConfigurationId, OfferedCredentialMetadata>,
        batch_size: NonZeroU8,
        credential_message_encrypter_and_options: Option<(JweEncrypter, CredentialMessageEncryptionOptions)>,
        has_nonce_endpoint: bool,
        has_previews: bool,
    ) -> IssuanceState {
        let issuer_identifier = "https://issuer.example.com".parse().unwrap();

        let mut issuer_endpoints = IssuerEndpoints::new_mock(&issuer_identifier);
        if !has_nonce_endpoint {
            issuer_endpoints.nonce_endpoint = None;
        }
        if !has_previews {
            issuer_endpoints.credential_preview_endpoint = None;
        }

        let credential_message_encryption = credential_message_encrypter_and_options.map(|(encrypter, parameters)| {
            let request_encrypter = CredentialRequestEncrypter {
                encrypter,
                encryption_algorithm: EncryptionAlgorithm::A128Gcm,
                compression: matches!(
                    parameters.request_compression,
                    RequestEncryptionCompression::WithDeflateCompression
                )
                .then_some(CompressionAlgorithm::Deflate),
            };

            let response_parameters = match parameters.response_payload {
                ResponsePayload::Plain => None,
                ResponsePayload::Encrypted(key_alg, encryption_alg) => {
                    Some(CredentialResponseEncryptionParameters::new(key_alg, encryption_alg))
                }
            };

            CredentialMessageEncryption {
                request_encrypter,
                response_parameters,
            }
        });

        let offered_credentials_and_previews = credential_previews.into_iter().map(|preview| {
            let offered_credential = OfferedCredential::new_by_credential_id(
                preview.credential_id.clone(),
                preview.config_id.clone(),
                preview.format,
            );

            (offered_credential, preview.credential_payload)
        });

        let offered_credentials = if has_previews {
            OfferedCredentials::WithPreviews(offered_credentials_and_previews.collect_vec().try_into().unwrap())
        } else {
            OfferedCredentials::WithoutPreviews(
                NESet::try_from_set(
                    offered_credentials_and_previews
                        .map(|(offered_credential, _preview)| offered_credential)
                        .collect(),
                )
                .unwrap(),
            )
        };

        IssuanceState {
            access_token: "access_token".to_string().into(),
            issuer_endpoints,
            batch_size,
            credential_message_encryption,
            offered_credentials,
            metadata,
            issuer_registration: IssuerRegistration::new_mock(),
            dpop_signing_key: SigningKey::generate(),
        }
    }

    fn mock_openid_message_client_nonce(dpop_nonce: Option<&'static str>, call_count: usize) -> MockVcMessageClient {
        let mut mock_msg_client = MockVcMessageClient::new();

        mock_msg_client
            .expect_request_nonce()
            .with(eq(Url::parse("https://issuer.example.com/issuance/nonce").unwrap()))
            .times(call_count)
            .returning(move |_| {
                Ok((
                    NonceResponse {
                        c_nonce: Nonce::from("c_nonce".to_string()),
                    },
                    dpop_nonce.map(|dpop_nonce| dpop_nonce.parse().unwrap()),
                ))
            });

        mock_msg_client
    }

    #[derive(Debug, Clone)]
    struct MockCredentialSigner {
        formats_by_credential_id: HashMap<CredentialId, Format>,
        pub issuer_trust_anchors: TrustAnchors,
        issuer_key: KeyPair,
        #[debug(skip)]
        issuer_ca: Arc<Ca>,
        credential_message_decrypter_and_options: Option<(JweDecrypter, CredentialMessageEncryptionOptions)>,
        metadata_integrity: Integrity,
        /// mdoc attributes, namespaced (namespace, element).
        mdoc_contents: CredentialContents,
        /// The same attributes as `mdoc_contents` (without mdoc namespace) and matching
        /// `NormalizedTypeMetadata`.
        sd_jwt_contents: CredentialContents,
        normalized_metadata: NormalizedTypeMetadata,
        pub random_metadata_integrity_index: Option<usize>,
        pub first_copy_expires_later: bool,
        /// If set, the SD-JWT copy at this index does not make `family_name` selectively disclosable.
        pub non_selectively_disclosable_copy_index: Option<usize>,

        /// If set, the copy at this index is signed with this key instead of `issuer_key`.
        other_issuer_key: Option<(usize, KeyPair)>,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum SdJwtMetadataUsage {
        CredentialMetadata,
        TypeMetadata,
    }

    impl MockCredentialSigner {
        /// A credential configuration holds a single format, so each format offered gets its own configuration.
        fn config_id_for_format(format: Format) -> CredentialConfigurationId {
            format.to_string().into()
        }

        pub fn new(
            formats_by_credential_id: HashMap<CredentialId, Format>,
            sd_jwt_uses_credential_metadata: SdJwtMetadataUsage,
            credential_message_encryption_options: Option<CredentialMessageEncryptionOptions>,
        ) -> (
            Self,
            Option<JweEncrypter>,
            Vec<CredentialPreview>,
            HashMap<CredentialConfigurationId, OfferedCredentialMetadata>,
        ) {
            let sd_jwt_preview_payload = CredentialContents::example_family_name(&MockTimeGenerator::default());
            let mdoc_preview_payload = CredentialContents::example_family_name_mdoc(&MockTimeGenerator::default());
            let type_metadata =
                TypeMetadata::example_with_claim_name(&sd_jwt_preview_payload.attestation_type, "family_name");

            Self::from_metadata_and_preview(
                formats_by_credential_id,
                type_metadata,
                mdoc_preview_payload,
                sd_jwt_preview_payload,
                sd_jwt_uses_credential_metadata,
                credential_message_encryption_options,
            )
        }

        fn from_metadata_and_preview(
            formats_by_credential_id: HashMap<CredentialId, Format>,
            type_metadata: TypeMetadata,
            mdoc_contents: CredentialContents,
            sd_jwt_contents: CredentialContents,
            sd_jwt_metadata_usage: SdJwtMetadataUsage,
            credential_message_encryption_options: Option<CredentialMessageEncryptionOptions>,
        ) -> (
            Self,
            Option<JweEncrypter>,
            Vec<CredentialPreview>,
            HashMap<CredentialConfigurationId, OfferedCredentialMetadata>,
        ) {
            let ca = Ca::generate_issuer_mock_ca().unwrap();
            let issuer_trust_anchors = TrustAnchors::try_from_trust_anchors([ca.to_borrowing_trust_anchor()]).unwrap();

            let issuer_key = ca.generate_pid_issuer_mock().unwrap();

            let (credential_request_encrypter, credential_message_decrypter_and_options) =
                credential_message_encryption_options
                    .map(|encryption_options| {
                        let secret_key =
                            JweEcdhSecretKey::new_random(Some("key".to_string()), EcdhAlgorithm::EcdhEsA128kw);
                        let encrypter = secret_key.to_jwe_public_key().into();
                        let decrypter = JweDecrypter::from_ecdh_secret_key(&secret_key);

                        (encrypter, (decrypter, encryption_options))
                    })
                    .unzip();

            let (attestation_type, metadata_integrity, metadata_documents) =
                TypeMetadataDocuments::from_single_example(type_metadata);
            let (normalized_metadata, raw_metadata) = metadata_documents.into_normalized(&attestation_type).unwrap();

            let previews = formats_by_credential_id
                .iter()
                .map(|(credential_id, format)| CredentialPreview {
                    credential_id: credential_id.clone(),
                    config_id: Self::config_id_for_format(*format),
                    format: *format,
                    credential_payload: match format {
                        Format::MsoMdoc => mdoc_contents.clone(),
                        Format::SdJwt => sd_jwt_contents.clone(),
                    },
                })
                .collect_vec();

            // Each format is described by the metadata that belongs to it.
            let metadata = formats_by_credential_id
                .values()
                .unique()
                .map(|format| {
                    let metadata = match (format, sd_jwt_metadata_usage) {
                        (Format::MsoMdoc, _) => OfferedCredentialMetadata::CredentialMetadata(
                            CredentialMetadata::new_mdoc_example(&attestation_type, &["family_name"]),
                        ),
                        (Format::SdJwt, SdJwtMetadataUsage::CredentialMetadata) => {
                            OfferedCredentialMetadata::CredentialMetadata(CredentialMetadata::new_example(&[
                                "family_name",
                            ]))
                        }
                        (Format::SdJwt, SdJwtMetadataUsage::TypeMetadata) => OfferedCredentialMetadata::TypeMetadata {
                            normalized: normalized_metadata.clone(),
                            raw: raw_metadata.clone(),
                        },
                    };

                    (Self::config_id_for_format(*format), metadata)
                })
                .collect();

            let signer = Self {
                formats_by_credential_id,
                issuer_trust_anchors,
                issuer_key,
                issuer_ca: Arc::new(ca),
                credential_message_decrypter_and_options,
                metadata_integrity,
                random_metadata_integrity_index: None,
                first_copy_expires_later: false,
                non_selectively_disclosable_copy_index: None,
                other_issuer_key: None,
                mdoc_contents,
                sd_jwt_contents,
                normalized_metadata,
            };

            (signer, credential_request_encrypter, previews, metadata)
        }

        /// Sign the copy at `index` with another key pair issued by the same CA, i.e. with a different leaf
        /// certificate than the other copies.
        pub fn sign_copy_with_other_issuer_key(&mut self, index: usize) {
            self.other_issuer_key = Some((index, self.issuer_ca.generate_pid_issuer_mock().unwrap()));
        }

        pub fn response_from_request<'a>(
            &self,
            request: &CredentialRequestBody<'a>,
            response_encryption_and_compression_algs: Option<(EncryptionAlgorithm, Option<CompressionAlgorithm>)>,
        ) -> CredentialResponseBody {
            let credential_request = match (request, &self.credential_message_decrypter_and_options) {
                (CredentialRequestBody::Plain(request), None) => {
                    // Credential Response encryption is never allowed when Credential Request encryption is not used
                    // and the Wallet should not request it.
                    assert!(request.credential_response_encryption.is_none());

                    Cow::Borrowed(*request)
                }
                (CredentialRequestBody::Encrypted(jwe), Some((decrypter, encryption_options))) => {
                    // Glean that the Credential Request JWE is either compressed or uncompressed from the presence or
                    // absence of its `zip` header, then compare that against the encryption configured compression.
                    let has_compression = serde_json::from_slice::<serde_json::Value>(
                        &BASE64_URL_SAFE_NO_PAD.decode(jwe.split_once('.').unwrap().0).unwrap(),
                    )
                    .unwrap()
                    .as_object()
                    .unwrap()
                    .contains_key("zip");

                    let allowed_decompression = match encryption_options.request_compression {
                        RequestEncryptionCompression::WithoutCompression => {
                            assert!(!has_compression);

                            AllowedDecompression::None
                        }
                        RequestEncryptionCompression::WithDeflateCompression => {
                            assert!(has_compression);

                            AllowedDecompression::Deflate
                        }
                    };

                    let request = CredentialRequest::decrypt(jwe, decrypter, allowed_decompression).unwrap();

                    match encryption_options.response_payload {
                        ResponsePayload::Encrypted(key_alg, encryption_alg) => {
                            // If the Issuance Session holds parameters from Credential Response encryption, expect it
                            // to produce a Credential Request that includes those parameters.
                            let credential_response_encryption = request
                                .credential_response_encryption
                                .as_ref()
                                .expect("credential request should contain \"credential_response_encryption\"");
                            assert_eq!(credential_response_encryption.jwk.alg(), Some(&key_alg.into()));
                            assert_eq!(
                                credential_response_encryption.enc,
                                JweEncryptionAlgorithm::Known(encryption_alg)
                            );
                            // The Wallet should never request use of a compression algorithm in order to prevent zip
                            // bombs.
                            assert!(credential_response_encryption.zip.is_none());
                        }
                        ResponsePayload::Plain => {
                            // If the Issuance Session does not hold Credential Response encryption parameters, the
                            // `credential_response_encryption` field should be empty.
                            assert!(request.credential_response_encryption.is_none());
                        }
                    }

                    Cow::Owned(request)
                }
                (CredentialRequestBody::Plain(_), Some(_)) => panic!("expected encrypted credential request"),
                (CredentialRequestBody::Encrypted(_), None) => panic!("expected unencrypted credential request"),
            };

            let credential_id = match &credential_request.identifier {
                CredentialRequestIdentifier::CredentialIdentifier(credential_id) => credential_id,
                CredentialRequestIdentifier::CredentialConfigurationId(config_id) => {
                    if config_id.as_ref() != "config_id" {
                        panic!("requested credential configuration identifier is not correct");
                    }

                    self.formats_by_credential_id
                        .keys()
                        .exactly_one()
                        .expect("credential configuration identifier is only allowed for a single credential")
                }
            };

            let holder_pubkeys = match credential_request.proofs.as_ref().unwrap() {
                CredentialRequestProofs::Attestation([key_attestation]) => {
                    let (_header, claims) = key_attestation.as_ref().dangerous_parse_unverified().unwrap();
                    claims
                        .attested_keys
                        .nonempty_iter()
                        .map(|jwk| jwk_to_public_key(jwk).unwrap())
                        .collect::<VecNonEmpty<_>>()
                }
                CredentialRequestProofs::Other(_) => {
                    panic!("proof should be of \"attestation\" type");
                }
            };

            // Instead of reading the Credential Response encryption algorithm and compression algorithm from the
            // Credential Request, let the individual tests override this value. This allows for test scenarios where
            // the fake Issuer responds with a Credential Response whose encryption (or lack thereof) does not match the
            // Wallet's expectation.
            let response_public_key_and_encryption_algs =
                response_encryption_and_compression_algs.map(|(encryption_alg, compression_alg)| {
                    let public_key = match credential_request.credential_response_encryption.as_ref() {
                        Some(CredentialResponseEncryption { jwk, .. }) => JwePublicKey::try_from_jwk(jwk).unwrap(),
                        // If the Wallet did not send a public key in the Credential Request in the form of a JWK, but
                        // the test requires encryption, just make up a secret key.
                        None => JweEcdhSecretKey::new_random(None, EcdhAlgorithm::EcdhEs).to_jwe_public_key(),
                    };

                    (public_key, encryption_alg, compression_alg)
                });

            self.response_from_holder_pubkeys(
                credential_id,
                holder_pubkeys.nonempty_iter(),
                response_public_key_and_encryption_algs,
            )
        }

        pub fn response_from_holder_pubkeys<'a>(
            &self,
            credential_id: &CredentialId,
            holder_pubkeys: impl IntoNonEmptyIterator<Item = &'a PublicKey>,
            response_public_key_and_encryption_algs: Option<(
                JwePublicKey,
                EncryptionAlgorithm,
                Option<CompressionAlgorithm>,
            )>,
        ) -> CredentialResponseBody {
            let format = *self
                .formats_by_credential_id
                .get(credential_id)
                .expect("requested credential identifier is not correct");

            // An mdoc lays its attributes out in a name space, while an SD-JWT carries them as its metadata
            // prescribes, so each format signs its own contents.
            let contents = match format {
                Format::MsoMdoc => &self.mdoc_contents,
                Format::SdJwt => &self.sd_jwt_contents,
            };

            // Type Metadata describes an SD-JWT, so only that format binds to an integrity digest.
            let credential_payloads = holder_pubkeys
                .into_nonempty_iter()
                .enumerate()
                .map(|(index, holder_pubkey)| {
                    let metadata_integrity = matches!(format, Format::SdJwt).then(|| {
                        if self.random_metadata_integrity_index == Some(index) {
                            Integrity::from(crypto::utils::random_bytes(32))
                        } else {
                            self.metadata_integrity.clone()
                        }
                    });

                    let mut contents = contents.clone();
                    if self.first_copy_expires_later && index == 0 {
                        contents.expires = contents
                            .expires
                            .map(|expires| (*expires.as_ref() + chrono::Duration::days(1)).into());
                    }

                    CredentialPayload::from_contents_unvalidated(
                        contents.clone(),
                        Utc::now(),
                        holder_pubkey,
                        metadata_integrity,
                        Some(StatusListClaim::new_mock()),
                    )
                    .unwrap()
                })
                .enumerate();

            let issuer_key_for_index = |index: usize| match &self.other_issuer_key {
                Some((other_index, other_issuer_key)) if *other_index == index => other_issuer_key,
                _ => &self.issuer_key,
            };

            let credentials = match format {
                Format::MsoMdoc => {
                    let mdoc_credentials = credential_payloads
                        .map(|(index, credential_payload)| {
                            let (issuer_signed, _) = credential_payload
                                .into_signed_mdoc(issuer_key_for_index(index))
                                .now_or_never()
                                .unwrap()
                                .unwrap();

                            MdocCredential {
                                credential: issuer_signed,
                            }
                        })
                        .collect();

                    Credentials::MsoMdoc(mdoc_credentials)
                }
                Format::SdJwt => {
                    let non_sd_metadata = family_name_type_metadata(
                        &self.sd_jwt_contents.attestation_type,
                        ClaimSelectiveDisclosureMetadata::Never,
                    );

                    let sd_jwt_credentials = credential_payloads
                        .map(|(index, credential_payload)| {
                            let type_metadata = if self.non_selectively_disclosable_copy_index == Some(index) {
                                &non_sd_metadata
                            } else {
                                &self.normalized_metadata
                            };

                            let unverified_sd_jwt = credential_payload
                                .into_signed_sd_jwt(Some(type_metadata), issuer_key_for_index(index))
                                .now_or_never()
                                .unwrap()
                                .unwrap()
                                .into();

                            SdJwtCredential {
                                credential: unverified_sd_jwt,
                            }
                        })
                        .collect();

                    Credentials::SdJwt(sd_jwt_credentials)
                }
            };

            let response = CredentialResponse::new_immediate(credentials);

            match response_public_key_and_encryption_algs {
                Some((public_key, encryption_alg, compression_alg)) => {
                    let jwe = JweEncrypter::from(public_key)
                        .encrypt_json(&response, encryption_alg, None, None, compression_alg)
                        .unwrap();

                    CredentialResponseBody::Encrypted(jwe)
                }
                None => CredentialResponseBody::Plain(response),
            }
        }
    }

    /// Check consistency and validity of the input of the credential endpoint.
    fn check_credential_endpoint_input(
        url: &Url,
        dpop_signing_key: &SigningKey,
        dpop_nonce: Option<&DpopNonce>,
        dpop_header: Dpop,
        access_token: &AccessToken,
    ) {
        assert_eq!(access_token.as_ref(), "access_token");

        let verified_nonce = dpop_header
            .verify_expecting_key(
                PublicKey::from(*dpop_signing_key.verifying_key()),
                url,
                &Method::POST,
                Some(&"access_token".to_string().into()),
            )
            .unwrap();
        assert_eq!(verified_nonce.into_inner().as_ref(), dpop_nonce);
    }

    fn create_mock_wscd() -> (IssuanceMockRemoteWscd, TrustAnchors) {
        let wptl_ca = Ca::generate_wptl_mock_ca().unwrap();
        let wscd = IssuanceMockRemoteWscd::new(&wptl_ca);
        let wptl_trust_anchors = wptl_ca.to_trust_anchors();

        (wscd, wptl_trust_anchors)
    }

    enum TestNonceEndpoint {
        Absent,
        Present,
        PresentWithDpopNonce,
    }

    enum AcceptIssuanceTestFormats {
        CredentialId(Vec<Format>),
        CredentialConfigurationId(Format),
    }

    #[rstest]
    #[case::credential_id_single_mdoc(AcceptIssuanceTestFormats::CredentialId(vec![Format::MsoMdoc]))]
    #[case::config_id_single_mdoc(AcceptIssuanceTestFormats::CredentialConfigurationId(Format::MsoMdoc))]
    #[case::multi_mdoc(
        AcceptIssuanceTestFormats::CredentialId(vec![Format::MsoMdoc, Format::MsoMdoc, Format::MsoMdoc])
    )]
    #[case::credential_id_single_sd_jwt(AcceptIssuanceTestFormats::CredentialId(vec![Format::SdJwt]))]
    #[case::config_id_single_sd_jwt(AcceptIssuanceTestFormats::CredentialConfigurationId(Format::SdJwt))]
    #[case::multi_sd_jwt(AcceptIssuanceTestFormats::CredentialId(vec![Format::SdJwt, Format::SdJwt, Format::SdJwt]))]
    #[case::mixed(
        AcceptIssuanceTestFormats::CredentialId(vec![Format::SdJwt, Format::MsoMdoc, Format::MsoMdoc, Format::SdJwt]),
    )]
    fn test_accept_issuance(
        #[case] formats: AcceptIssuanceTestFormats,
        #[values(NonZeroU8::MIN, 4.try_into().unwrap())] batch_size: NonZeroU8,
        #[values(NonZeroU8::MIN, 5.try_into().unwrap())] max_copy_count: NonZeroU8,
        #[values(
            /// no_encryption
            None,
            /// request_encryption_without_compression_no_response_encryption
            Some(CredentialMessageEncryptionOptions::new(
                RequestEncryptionCompression::WithoutCompression,
                ResponsePayload::Plain
            )),
            /// request_encryption_with_deflate_compression_no_response_encryption
            Some(CredentialMessageEncryptionOptions::new(
                RequestEncryptionCompression::WithDeflateCompression,
                ResponsePayload::Plain
            )),
            /// request_encryption_without_compression_with_response_encryption_ecdh_es_a256gcm
            Some(CredentialMessageEncryptionOptions::new(
                RequestEncryptionCompression::WithoutCompression,
                ResponsePayload::Encrypted(EcdhAlgorithm::EcdhEs, EncryptionAlgorithm::A256Gcm)
            )),
            /// request_encryption_without_compression_with_response_encryption_ecdh_es_a256kw_a256gcm
            Some(CredentialMessageEncryptionOptions::new(
                RequestEncryptionCompression::WithoutCompression,
                ResponsePayload::Encrypted(EcdhAlgorithm::EcdhEsA256kw, EncryptionAlgorithm::A256Gcm)
            )),
            /// request_encryption_without_compression_with_response_encryption_ecdh_es_a128cbc_hs256
            Some(CredentialMessageEncryptionOptions::new(
                RequestEncryptionCompression::WithoutCompression,
                ResponsePayload::Encrypted(EcdhAlgorithm::EcdhEs, EncryptionAlgorithm::A128CbcHs256)
            )),
        )]
        credential_message_encryption_options: Option<CredentialMessageEncryptionOptions>,
        #[values(
            TestNonceEndpoint::Absent,
            TestNonceEndpoint::Present,
            TestNonceEndpoint::PresentWithDpopNonce
        )]
        nonce_endpoint: TestNonceEndpoint,
        #[values(true, false)] has_previews: bool,
    ) {
        let formats_by_credential_id = match formats {
            AcceptIssuanceTestFormats::CredentialId(formats) => formats
                .into_iter()
                .enumerate()
                .map(|(index, format)| (format!("credential_id_{index}").into(), format))
                .collect(),
            AcceptIssuanceTestFormats::CredentialConfigurationId(format) => {
                HashMap::from([("credential_id".to_string().into(), format)])
            }
        };
        let credential_count = formats_by_credential_id.len();

        let (signer, encrypter, previews, metadata) = MockCredentialSigner::new(
            formats_by_credential_id,
            SdJwtMetadataUsage::TypeMetadata,
            credential_message_encryption_options,
        );
        let issuer_trust_anchors = signer.issuer_trust_anchors.clone();

        let (mut mock_msg_client, has_nonce_endpoint, expected_dpop_nonce) = match nonce_endpoint {
            TestNonceEndpoint::Absent => (MockVcMessageClient::new(), false, None),
            TestNonceEndpoint::Present => (mock_openid_message_client_nonce(None, credential_count), true, None),
            TestNonceEndpoint::PresentWithDpopNonce => (
                mock_openid_message_client_nonce(Some("new_dpop_nonce"), credential_count),
                true,
                Some("new_dpop_nonce".parse().unwrap()),
            ),
        };

        // Make sure MockCredentialSigner encrypts the Credential Response (or not) exactly as we expect.
        let response_encryption_and_compression_algs = match credential_message_encryption_options {
            Some(CredentialMessageEncryptionOptions {
                response_payload: ResponsePayload::Encrypted(_, encryption_alg),
                ..
            }) => Some((encryption_alg, None)),
            _ => None,
        };

        let session_state = new_session_state(
            previews,
            metadata,
            batch_size,
            encrypter.zip(credential_message_encryption_options),
            has_nonce_endpoint,
            has_previews,
        );
        let expected_issuer_registration = serde_json::to_value(&session_state.issuer_registration).unwrap();

        let dpop_signing_key = session_state.dpop_signing_key.clone();
        mock_msg_client
            .expect_request_credential()
            .times(credential_count)
            .returning(move |url, credential_request, dpop_header, access_token| {
                check_credential_endpoint_input(
                    &url,
                    &dpop_signing_key,
                    expected_dpop_nonce.as_ref(),
                    dpop_header.clone(),
                    access_token,
                );

                Ok(Attempt::Success(signer.response_from_request(
                    &credential_request,
                    response_encryption_and_compression_algs,
                )))
            });

        let (wscd, wptl_trust_anchors) = create_mock_wscd();

        let mut session = HttpIssuanceSession {
            message_client: mock_msg_client,
            session_state,
        };

        assert_eq!(session.credential_previews().is_some(), has_previews);

        let credentials = session
            .accept_issuance(
                max_copy_count,
                AcceptIssuanceTrustAnchors::new(&issuer_trust_anchors, &wptl_trust_anchors),
                &wscd,
                &MockTimeGenerator::default(),
            )
            .now_or_never()
            .unwrap()
            .expect("accepting issuance should succeed");

        assert_eq!(credentials.len().get(), credential_count);

        let expected_copy_count = std::cmp::min(batch_size, max_copy_count).into();
        for credential in &credentials {
            assert_eq!(
                serde_json::to_value(&credential.issuer_registration).unwrap(),
                expected_issuer_registration
            );
            let copy_count = match &credential.copies {
                IssuedCredentialCopies::Mdoc(mdoc_copies) => mdoc_copies.len(),
                IssuedCredentialCopies::SdJwt(sd_jwt_copies) => sd_jwt_copies.len(),
            };

            assert_eq!(copy_count, expected_copy_count);
        }
    }

    #[test]
    fn test_accept_issuance_with_identifier_list_status() {
        let (signer, _encrypter, previews, metadata) = MockCredentialSigner::new(
            HashMap::from([("credential_id".to_owned().into(), Format::MsoMdoc)]),
            SdJwtMetadataUsage::CredentialMetadata,
            None,
        );
        let issuer_trust_anchors = signer.issuer_trust_anchors.clone();

        let mut mock_msg_client = mock_openid_message_client_nonce(None, 1);

        mock_msg_client.expect_request_credential().times(1).return_once(
            move |_url, credential_request, _dpop_header, _access_token_header| {
                // Build a normal response first, to reuse its holder-key and attribute handling, then replace its
                // status with an identifier list and re-sign it.
                let CredentialResponseBody::Plain(response) = signer.response_from_request(&credential_request, None)
                else {
                    panic!("response should be unencrypted")
                };
                let Credentials::MsoMdoc(mdoc_credentials) = response.into_immediate_credentials().unwrap() else {
                    panic!("response should contain mdoc credentials");
                };
                let issuer_signed = mdoc_credentials.into_first().credential;

                let TaggedBytes(mut mso) = issuer_signed.issuer_auth.dangerous_parse_unverified().unwrap();
                mso.status = Some(MdocStatus::IdentifierList(IdentifierListInfo {
                    id: hex::decode("cccc").unwrap(),
                    uri: "https://example.com/identifierlists/1".parse().unwrap(),
                    certificate: None,
                }));
                let mso_tagged = TaggedBytes(mso);
                let issuer_auth = TypedCose::sign_with_certificate(&mso_tagged, &signer.issuer_key)
                    .now_or_never()
                    .unwrap()
                    .unwrap();

                let issuer_signed = IssuerSigned {
                    name_spaces: issuer_signed.name_spaces,
                    issuer_auth,
                };
                let credentials = Credentials::MsoMdoc(vec_nonempty![MdocCredential::new(issuer_signed)]);

                Ok(Attempt::Success(CredentialResponseBody::Plain(
                    CredentialResponse::new_immediate(credentials),
                )))
            },
        );

        let (wscd, wptl_trust_anchors) = create_mock_wscd();

        let credentials = HttpIssuanceSession {
            message_client: mock_msg_client,
            session_state: new_session_state(previews, metadata, NonZeroU8::MIN, None, true, true),
        }
        .accept_issuance(
            NonZeroU8::MIN,
            AcceptIssuanceTrustAnchors::new(&issuer_trust_anchors, &wptl_trust_anchors),
            &wscd,
            &MockTimeGenerator::default(),
        )
        .now_or_never()
        .unwrap()
        .expect("accepting issuance of an mdoc with an identifier list status should succeed");

        let credential = credentials.into_iter().exactly_one().unwrap();
        let IssuedCredentialCopies::Mdoc(mdoc_copies) = credential.copies else {
            panic!("issued credential should be an mdoc");
        };
        assert_eq!(mdoc_copies.len().get(), 1);
    }

    #[test]
    fn test_accept_issuance_sd_jwt_credential_metadata_fallback() {
        let (signer, _encrypter, previews, metadata) = MockCredentialSigner::new(
            HashMap::from([("credential_id".to_string().into(), Format::SdJwt)]),
            SdJwtMetadataUsage::CredentialMetadata,
            None,
        );
        let issuer_trust_anchors = signer.issuer_trust_anchors.clone();

        let mut mock_msg_client = mock_openid_message_client_nonce(None, 1);

        mock_msg_client.expect_request_credential().times(1).return_once(
            move |_url, credential_request, _dpop_header, _access_token_header| {
                Ok(Attempt::Success(
                    signer.response_from_request(&credential_request, None),
                ))
            },
        );

        let (wscd, wptl_trust_anchors) = create_mock_wscd();

        let credential_copies = HttpIssuanceSession {
            message_client: mock_msg_client,
            session_state: new_session_state(previews, metadata, NonZeroU8::MIN, None, true, true),
        }
        .accept_issuance(
            NonZeroU8::MAX,
            AcceptIssuanceTrustAnchors::new(&issuer_trust_anchors, &wptl_trust_anchors),
            &wscd,
            &MockTimeGenerator::default(),
        )
        .now_or_never()
        .unwrap()
        .expect("accepting issuance should succeed");

        let credential_with_metadata = credential_copies.into_iter().exactly_one().unwrap();

        assert_matches!(credential_with_metadata.copies, IssuedCredentialCopies::SdJwt(_));
        assert_matches!(
            credential_with_metadata.metadata,
            IssuedCredentialMetadata::CredentialMetadata(_)
        );
        // Credential Metadata does not describe a chain of extended attestation types.
        assert!(credential_with_metadata.extended_attestation_types.is_empty());
    }

    /// An implementation of [`IssuanceWscd`] that always returns a single set of key results, which contains
    /// `key_count` duplicate keys.
    struct DuplicateKeyMockRemoteWscd {
        attestation_key_pair: KeyPair,
        key_count: NonZeroU8,
    }

    impl DuplicateKeyMockRemoteWscd {
        fn new(wptl_ca: &Ca, key_count: NonZeroU8) -> Self {
            let attestation_key_pair = wptl_ca.generate_key_attestation_mock().unwrap();

            Self {
                attestation_key_pair,
                key_count,
            }
        }
    }

    impl IssuanceWscd for DuplicateKeyMockRemoteWscd {
        type Error = !;

        async fn perform_issuance(
            &self,
            key_counts_and_nonces: VecNonEmpty<(NonZeroU8, Option<Nonce>)>,
        ) -> Result<VecNonEmpty<IssuanceKeyResult>, Self::Error> {
            let (_key_count, nonce) = key_counts_and_nonces.into_first();

            let key = SigningKey::generate();
            let public_key = PublicKey::from(*key.verifying_key());

            let public_keys =
                utils::vec_at_least::repeat_n(public_key, self.key_count.into()).collect::<VecNonEmpty<_>>();
            let attestation = KeyAttestation::sign(
                &public_keys,
                MOCK_CERTIFICATION_URL.clone(),
                nonce,
                TimeBoundedStatusClaim::new_mock(),
                &self.attestation_key_pair,
                &MockTimeGenerator::default(),
            )
            .now_or_never()
            .unwrap()
            .unwrap();

            let results = vec_nonempty![IssuanceKeyResult::new(
                vec_nonempty!["the_one_key".to_string()],
                attestation
            )];

            Ok(results)
        }
    }

    #[test]
    fn test_accept_issuance_error_private_key_credential_count() {
        let (signer, _encrypter, previews, metadata) = MockCredentialSigner::new(
            HashMap::from([
                ("credential_id_1".to_string().into(), Format::SdJwt),
                ("credential_id_2".to_string().into(), Format::SdJwt),
            ]),
            SdJwtMetadataUsage::TypeMetadata,
            None,
        );
        let issuer_trust_anchors = signer.issuer_trust_anchors.clone();

        let mock_msg_client = mock_openid_message_client_nonce(None, 2);

        // Prepare a WSCD that returns a single key for a single credential, even though we request one key each for two
        // credentials.
        let wptl_ca = Ca::generate_wptl_mock_ca().unwrap();
        let single_wscd = DuplicateKeyMockRemoteWscd::new(&wptl_ca, NonZeroU8::MIN);
        let wptl_trust_anchors = wptl_ca.to_trust_anchors();

        let error = HttpIssuanceSession {
            message_client: mock_msg_client,
            session_state: new_session_state(previews, metadata, NonZeroU8::MIN, None, true, true),
        }
        .accept_issuance(
            NonZeroU8::MAX,
            AcceptIssuanceTrustAnchors::new(&issuer_trust_anchors, &wptl_trust_anchors),
            &single_wscd,
            &MockTimeGenerator::default(),
        )
        .now_or_never()
        .unwrap()
        .expect_err("accepting issuance should not succeed");

        assert_matches!(
            error,
            WalletIssuanceError::PrivateKeyCredentialCount { expected, received }
                if expected.get() == 2 && received.get() == 1
        );
    }

    #[test]
    fn test_accept_issuance_error_invalid_key_attestation() {
        let (signer, _encrypter, previews, metadata) = MockCredentialSigner::new(
            HashMap::from([("credential_id".to_string().into(), Format::SdJwt)]),
            SdJwtMetadataUsage::TypeMetadata,
            None,
        );
        let issuer_trust_anchors = signer.issuer_trust_anchors.clone();

        let mock_msg_client = mock_openid_message_client_nonce(None, 1);

        // Prepare a WSCD that returns two duplicate keys for a credential, which should result in the returned Key
        // Attestation not validating.
        let key_count = 2.try_into().unwrap();

        let wptl_ca = Ca::generate_wptl_mock_ca().unwrap();
        let duplicate_wscd = DuplicateKeyMockRemoteWscd::new(&wptl_ca, key_count);
        let wptl_trust_anchors = wptl_ca.to_trust_anchors();

        let error = HttpIssuanceSession {
            message_client: mock_msg_client,
            session_state: new_session_state(previews, metadata, key_count, None, true, true),
        }
        .accept_issuance(
            NonZeroU8::MAX,
            AcceptIssuanceTrustAnchors::new(&issuer_trust_anchors, &wptl_trust_anchors),
            &duplicate_wscd,
            &MockTimeGenerator::default(),
        )
        .now_or_never()
        .unwrap()
        .expect_err("accepting issuance should not succeed");

        assert_matches!(
            error,
            WalletIssuanceError::InvalidKeyAttestation(KeyAttestationVerificationError::AttestedKeysNotDistinct)
        );
    }

    #[test]
    fn test_accept_issuance_error_mdoc_described_by_type_metadata() {
        let (signer, _encrypter, previews, mut metadata) = MockCredentialSigner::new(
            HashMap::from([("credential_id".to_string().into(), Format::MsoMdoc)]),
            SdJwtMetadataUsage::TypeMetadata,
            None,
        );
        let issuer_trust_anchors = signer.issuer_trust_anchors.clone();

        // Replace the mdoc configuration's Credential Metadata with Type Metadata for the same attestation type.
        let config_id = MockCredentialSigner::config_id_for_format(Format::MsoMdoc);
        let (_, _, metadata_documents) = TypeMetadataDocuments::from_single_example(
            TypeMetadata::example_with_claim_name(PID_ATTESTATION_TYPE, "family_name"),
        );
        let (normalized, raw) = metadata_documents.into_normalized(PID_ATTESTATION_TYPE).unwrap();
        metadata.insert(config_id, OfferedCredentialMetadata::TypeMetadata { normalized, raw });

        let mut mock_msg_client = mock_openid_message_client_nonce(None, 1);

        // The credential response is only rejected once it has been received, so it is still requested.
        mock_msg_client.expect_request_credential().times(1).return_once(
            move |_url, credential_request, _dpop_header, _access_token| {
                Ok(Attempt::Success(
                    signer.response_from_request(&credential_request, None),
                ))
            },
        );

        let (wscd, wptl_trust_anchors) = create_mock_wscd();

        let error = HttpIssuanceSession {
            message_client: mock_msg_client,
            session_state: new_session_state(previews, metadata, NonZeroU8::MIN, None, true, true),
        }
        .accept_issuance(
            NonZeroU8::MAX,
            AcceptIssuanceTrustAnchors::new(&issuer_trust_anchors, &wptl_trust_anchors),
            &wscd,
            &MockTimeGenerator::default(),
        )
        .now_or_never()
        .unwrap()
        .expect_err("accepting issuance should not succeed");

        assert_matches!(error, WalletIssuanceError::MdocPreviewWithSdJwtVcTypeMetadata);
    }

    #[test]
    fn test_accept_issuance_error_metadata_integrity_failed() {
        let (mut signer, _encrypter, previews, metadata) = MockCredentialSigner::new(
            HashMap::from([("credential_id_1".to_string().into(), Format::SdJwt)]),
            SdJwtMetadataUsage::TypeMetadata,
            None,
        );
        let issuer_trust_anchors = signer.issuer_trust_anchors.clone();

        // Prepare the first SD-JWT copy to have an incorrect resource integrity in its payload.
        signer.random_metadata_integrity_index = Some(0);

        let mut mock_msg_client = mock_openid_message_client_nonce(None, 1);

        mock_msg_client.expect_request_credential().times(1).return_once(
            move |_url, credential_request, _dpop_header, _access_token_header| {
                let response = signer.response_from_request(&credential_request, None);

                Ok(Attempt::Success(response))
            },
        );

        let (wscd, wptl_trust_anchors) = create_mock_wscd();

        let error = HttpIssuanceSession {
            message_client: mock_msg_client,
            session_state: new_session_state(previews, metadata, 4.try_into().unwrap(), None, true, true),
        }
        .accept_issuance(
            NonZeroU8::MAX,
            AcceptIssuanceTrustAnchors::new(&issuer_trust_anchors, &wptl_trust_anchors),
            &wscd,
            &MockTimeGenerator::default(),
        )
        .now_or_never()
        .unwrap()
        .expect_err("accepting issuance should not succeed");

        assert_matches!(error, WalletIssuanceError::MetadataIntegrityVerification(..));
    }

    #[test]
    fn test_accept_issuance_error_metadata_integrity_inconsistent() {
        let (mut signer, _encrypter, previews, metadata) = MockCredentialSigner::new(
            HashMap::from([("credential_id_1".to_string().into(), Format::SdJwt)]),
            SdJwtMetadataUsage::TypeMetadata,
            None,
        );
        let issuer_trust_anchors = signer.issuer_trust_anchors.clone();

        // Prepare one of the returned SD-JWT copies to have a different resource integrity than the others.
        signer.random_metadata_integrity_index = Some(1);

        let mut mock_msg_client = mock_openid_message_client_nonce(None, 1);

        mock_msg_client.expect_request_credential().times(1).return_once(
            move |_url, credential_request, _dpop_header, _access_token_header| {
                let response = signer.response_from_request(&credential_request, None);

                Ok(Attempt::Success(response))
            },
        );

        let (wscd, wptl_trust_anchors) = create_mock_wscd();

        let error = HttpIssuanceSession {
            message_client: mock_msg_client,
            session_state: new_session_state(previews, metadata, 4.try_into().unwrap(), None, true, true),
        }
        .accept_issuance(
            NonZeroU8::MAX,
            AcceptIssuanceTrustAnchors::new(&issuer_trust_anchors, &wptl_trust_anchors),
            &wscd,
            &MockTimeGenerator::default(),
        )
        .now_or_never()
        .unwrap()
        .expect_err("accepting issuance should not succeed");

        assert_matches!(error, WalletIssuanceError::CredentialCopiesInconsistent);
    }

    #[rstest]
    fn test_accept_issuance_error_credential_copies_inconsistent(
        #[values(Format::MsoMdoc, Format::SdJwt)] format: Format,
    ) {
        let (mut signer, _encrypter, previews, metadata) = MockCredentialSigner::new(
            HashMap::from([("credential_id".to_string().into(), format)]),
            SdJwtMetadataUsage::TypeMetadata,
            None,
        );
        let issuer_trust_anchors = signer.issuer_trust_anchors.clone();

        // Have the first copy expire later than the others. Without previews, only the consistency check catches this.
        signer.first_copy_expires_later = true;

        let mut mock_msg_client = mock_openid_message_client_nonce(None, 1);

        mock_msg_client.expect_request_credential().times(1).return_once(
            move |_url, credential_request, _dpop_header, _access_token_header| {
                Ok(Attempt::Success(
                    signer.response_from_request(&credential_request, None),
                ))
            },
        );

        let (wscd, wptl_trust_anchors) = create_mock_wscd();

        let error = HttpIssuanceSession {
            message_client: mock_msg_client,
            session_state: new_session_state(previews, metadata, 4.try_into().unwrap(), None, true, false),
        }
        .accept_issuance(
            NonZeroU8::MAX,
            AcceptIssuanceTrustAnchors::new(&issuer_trust_anchors, &wptl_trust_anchors),
            &wscd,
            &MockTimeGenerator::default(),
        )
        .now_or_never()
        .unwrap()
        .expect_err("accepting issuance should not succeed");

        assert_matches!(error, WalletIssuanceError::CredentialCopiesInconsistent);
    }

    #[rstest]
    fn test_accept_issuance_error_issuer_certificate_chains_inconsistent(
        #[values(Format::MsoMdoc, Format::SdJwt)] format: Format,
        #[values(0, 1, 3)] other_issuer_key_index: usize,
    ) {
        let (mut signer, _encrypter, previews, metadata) = MockCredentialSigner::new(
            HashMap::from([("credential_id".to_string().into(), format)]),
            SdJwtMetadataUsage::TypeMetadata,
            None,
        );
        let issuer_trust_anchors = signer.issuer_trust_anchors.clone();

        // Sign one copy with a different leaf certificate. Every certificate is issued by the same trusted CA and the
        // payloads are identical, so only the issuer certificate chain consistency check catches this.
        signer.sign_copy_with_other_issuer_key(other_issuer_key_index);

        let mut mock_msg_client = mock_openid_message_client_nonce(None, 1);

        mock_msg_client.expect_request_credential().times(1).return_once(
            move |_url, credential_request, _dpop_header, _access_token_header| {
                Ok(Attempt::Success(
                    signer.response_from_request(&credential_request, None),
                ))
            },
        );

        let (wscd, wptl_trust_anchors) = create_mock_wscd();

        let error = HttpIssuanceSession {
            message_client: mock_msg_client,
            session_state: new_session_state(previews, metadata, 4.try_into().unwrap(), None, true, false),
        }
        .accept_issuance(
            NonZeroU8::MAX,
            AcceptIssuanceTrustAnchors::new(&issuer_trust_anchors, &wptl_trust_anchors),
            &wscd,
            &MockTimeGenerator::default(),
        )
        .now_or_never()
        .unwrap()
        .expect_err("accepting issuance should not succeed");

        assert_matches!(error, WalletIssuanceError::CredentialCopiesInconsistent);
    }

    #[rstest]
    fn test_accept_issuance_error_selective_disclosability_inconsistent(
        #[values(0, 1, 3)] non_selectively_disclosable_copy_index: usize,
    ) {
        // Credential Metadata does not prescribe selective disclosability, so per copy either is accepted.
        let (mut signer, _encrypter, previews, metadata) = MockCredentialSigner::new(
            HashMap::from([("credential_id".to_string().into(), Format::SdJwt)]),
            SdJwtMetadataUsage::CredentialMetadata,
            None,
        );
        let issuer_trust_anchors = signer.issuer_trust_anchors.clone();

        // Make a claim non-selectively disclosable in one copy only. The decoded payloads are identical, so only the
        // selective disclosability consistency check catches this.
        signer.non_selectively_disclosable_copy_index = Some(non_selectively_disclosable_copy_index);

        let mut mock_msg_client = mock_openid_message_client_nonce(None, 1);

        mock_msg_client.expect_request_credential().times(1).return_once(
            move |_url, credential_request, _dpop_header, _access_token_header| {
                Ok(Attempt::Success(
                    signer.response_from_request(&credential_request, None),
                ))
            },
        );

        let (wscd, wptl_trust_anchors) = create_mock_wscd();

        let error = HttpIssuanceSession {
            message_client: mock_msg_client,
            session_state: new_session_state(previews, metadata, 4.try_into().unwrap(), None, true, false),
        }
        .accept_issuance(
            NonZeroU8::MAX,
            AcceptIssuanceTrustAnchors::new(&issuer_trust_anchors, &wptl_trust_anchors),
            &wscd,
            &MockTimeGenerator::default(),
        )
        .now_or_never()
        .unwrap()
        .expect_err("accepting issuance should not succeed");

        assert_matches!(error, WalletIssuanceError::CredentialCopiesInconsistent);
    }

    #[rstest]
    fn test_accept_issuance_error_attributes_verification(#[values(Format::MsoMdoc, Format::SdJwt)] format: Format) {
        let mut mdoc_payload = CredentialContents::example_family_name_mdoc(&MockTimeGenerator::default());
        let mut sd_jwt_payload = CredentialContents::example_family_name(&MockTimeGenerator::default());

        // Issue (and announce) an attribute that the metadata does not describe, so that only the attributes check
        // can reject the credential.
        let attestation_type = mdoc_payload.attestation_type.clone();
        mdoc_payload.attributes = Attributes::example([
            (
                [attestation_type.as_str(), "family_name"],
                Attribute::Text(String::from("De Bruijn")),
            ),
            ([attestation_type.as_str(), "undescribed"], Attribute::Bool(true)),
        ]);
        sd_jwt_payload.attributes = Attributes::example([
            (["family_name"], Attribute::Text(String::from("De Bruijn"))),
            (["undescribed"], Attribute::Bool(true)),
        ]);

        let type_metadata = TypeMetadata::example_with_claim_name(&sd_jwt_payload.attestation_type, "family_name");

        let (signer, _encrypter, previews, metadata) = MockCredentialSigner::from_metadata_and_preview(
            HashMap::from([("credential_id".to_string().into(), format)]),
            type_metadata,
            mdoc_payload,
            sd_jwt_payload,
            SdJwtMetadataUsage::TypeMetadata,
            None,
        );
        let issuer_trust_anchors = signer.issuer_trust_anchors.clone();

        let mut mock_msg_client = mock_openid_message_client_nonce(None, 1);

        mock_msg_client.expect_request_credential().times(1).return_once(
            move |_url, credential_request, _dpop_header, _access_token_header| {
                Ok(Attempt::Success(
                    signer.response_from_request(&credential_request, None),
                ))
            },
        );

        let (wscd, wptl_trust_anchors) = create_mock_wscd();

        let error = HttpIssuanceSession {
            message_client: mock_msg_client,
            session_state: new_session_state(previews, metadata, 4.try_into().unwrap(), None, true, true),
        }
        .accept_issuance(
            NonZeroU8::MAX,
            AcceptIssuanceTrustAnchors::new(&issuer_trust_anchors, &wptl_trust_anchors),
            &wscd,
            &MockTimeGenerator::default(),
        )
        .now_or_never()
        .unwrap()
        .expect_err("accepting issuance should not succeed");

        assert_matches!(error, WalletIssuanceError::AttributesVerification(_));
    }

    /// Issue a copy of an example credential for each of the issuer keys, all verified against the trust anchors of
    /// `ca`.
    fn issued_credential_copies(format: Format, ca: &Ca, issuer_keys: &[&KeyPair]) -> IssuedCredentialCopies {
        let trust_anchors = TrustAnchors::try_from_trust_anchors([ca.to_borrowing_trust_anchor()]).unwrap();

        match format {
            Format::MsoMdoc => IssuedCredentialCopies::Mdoc(
                issuer_keys
                    .iter()
                    .map(|issuer_key| {
                        // An mdoc lays its attributes out in a name space, unlike the example SD-JWT payload.
                        let (issuer_signed, _) = CredentialPayload::from_contents_unvalidated(
                            CredentialContents::example_family_name_mdoc(&MockTimeGenerator::default()),
                            Utc::now(),
                            &PublicKey::from(*SigningKey::generate().verifying_key()),
                            None,
                            Some(StatusListClaim::new_mock()),
                        )
                        .unwrap()
                        .into_signed_mdoc(issuer_key)
                        .now_or_never()
                        .unwrap()
                        .unwrap();

                        MdocCopy {
                            key_identifier: String::from("key_identifier"),
                            mdoc: Mdoc::new(
                                issuer_signed,
                                &MockTimeGenerator::default(),
                                &trust_anchors,
                                SUPPORTED_MDOC_ISSUER_ALGORITHMS,
                            )
                            .unwrap(),
                        }
                    })
                    .collect_vec()
                    .try_into()
                    .unwrap(),
            ),
            Format::SdJwt => {
                let type_metadata = family_name_type_metadata(
                    &example_credential_payload().contents.attestation_type,
                    ClaimSelectiveDisclosureMetadata::Always,
                );

                IssuedCredentialCopies::SdJwt(
                    issuer_keys
                        .iter()
                        .map(|issuer_key| sd_jwt_copy(issuer_key, &trust_anchors, &type_metadata))
                        .collect_vec()
                        .try_into()
                        .unwrap(),
                )
            }
        }
    }

    /// Sign the example credential as an SD-JWT copy, concealing its claims according to `type_metadata`.
    fn sd_jwt_copy(
        issuer_key: &KeyPair,
        trust_anchors: &TrustAnchors,
        type_metadata: &NormalizedTypeMetadata,
    ) -> SdJwtCopy {
        let sd_jwt = example_credential_payload()
            .into_signed_sd_jwt(Some(type_metadata), issuer_key)
            .now_or_never()
            .unwrap()
            .unwrap();

        SdJwtCopy {
            key_identifier: String::from("key_identifier"),
            sd_jwt: sd_jwt
                .into_unverified()
                .into_verified_against_trust_anchors(trust_anchors, &MockTimeGenerator::default())
                .and_then(DecodedSdJwt::try_from)
                .unwrap(),
        }
    }

    /// Type Metadata describing only the `family_name` claim, with the specified selective disclosability.
    fn family_name_type_metadata(
        attestation_type: &str,
        sd: ClaimSelectiveDisclosureMetadata,
    ) -> NormalizedTypeMetadata {
        let mut type_metadata = UncheckedTypeMetadata::example_with_claim_name(attestation_type, "family_name");
        type_metadata.claims[0].sd = sd;

        let (attestation_type, _, metadata_documents) =
            TypeMetadataDocuments::from_single_example(TypeMetadata::try_new(type_metadata).unwrap());
        let (normalized_metadata, _) = metadata_documents.into_normalized(&attestation_type).unwrap();

        normalized_metadata
    }

    #[rstest]
    fn test_verify_copies_consistency(
        #[values(Format::MsoMdoc, Format::SdJwt)] format: Format,
        #[values(1, 3)] copy_count: usize,
    ) {
        let ca = Ca::generate_issuer_mock_ca().unwrap();
        let issuer_key = ca.generate_pid_issuer_mock().unwrap();

        let copies = issued_credential_copies(format, &ca, &vec![&issuer_key; copy_count]);
        let first = example_credential_payload();
        let payloads = vec![first.clone(); copy_count].try_into().unwrap();

        let consistent = verify_copies_consistency(&copies, payloads).expect("copies should be consistent");

        assert_eq!(consistent, first);
    }

    #[rstest]
    fn test_verify_issuer_certificate_chains_consistency(
        #[values(Format::MsoMdoc, Format::SdJwt)] format: Format,
        #[values(1, 3)] copy_count: usize,
    ) {
        let ca = Ca::generate_issuer_mock_ca().unwrap();
        let issuer_key = ca.generate_pid_issuer_mock().unwrap();

        let copies = issued_credential_copies(format, &ca, &vec![&issuer_key; copy_count]);

        verify_issuer_certificate_chains_consistency(&copies).expect("issuer certificate chains should be consistent");
    }

    #[rstest]
    fn test_verify_issuer_certificate_chains_consistency_error(
        #[values(Format::MsoMdoc, Format::SdJwt)] format: Format,
        #[values(1, 2)] other_index: usize,
    ) {
        let ca = Ca::generate_issuer_mock_ca().unwrap();
        let issuer_key = ca.generate_pid_issuer_mock().unwrap();
        let other_issuer_key = ca.generate_pid_issuer_mock().unwrap();

        let mut issuer_keys = vec![&issuer_key; 3];
        issuer_keys[other_index] = &other_issuer_key;

        let copies = issued_credential_copies(format, &ca, &issuer_keys);

        let error = verify_issuer_certificate_chains_consistency(&copies)
            .expect_err("issuer certificate chains should not be consistent");

        assert_matches!(error, WalletIssuanceError::CredentialCopiesInconsistent);
    }

    #[rstest]
    fn test_verify_selective_disclosability_consistency(
        #[values(Format::MsoMdoc, Format::SdJwt)] format: Format,
        #[values(1, 3)] copy_count: usize,
    ) {
        let ca = Ca::generate_issuer_mock_ca().unwrap();
        let issuer_key = ca.generate_pid_issuer_mock().unwrap();

        let copies = issued_credential_copies(format, &ca, &vec![&issuer_key; copy_count]);

        verify_selective_disclosability_consistency(&copies).expect("selective disclosability should be consistent");
    }

    #[rstest]
    fn test_verify_selective_disclosability_consistency_error(#[values(0, 1, 2)] other_index: usize) {
        let ca = Ca::generate_issuer_mock_ca().unwrap();
        let issuer_key = ca.generate_pid_issuer_mock().unwrap();
        let trust_anchors = TrustAnchors::try_from_trust_anchors([ca.to_borrowing_trust_anchor()]).unwrap();

        let attestation_type = example_credential_payload().contents.attestation_type;
        let sd_metadata = family_name_type_metadata(&attestation_type, ClaimSelectiveDisclosureMetadata::Always);
        let non_sd_metadata = family_name_type_metadata(&attestation_type, ClaimSelectiveDisclosureMetadata::Never);

        let copies = (0..3)
            .map(|index| {
                let type_metadata = if index == other_index {
                    &non_sd_metadata
                } else {
                    &sd_metadata
                };

                sd_jwt_copy(&issuer_key, &trust_anchors, type_metadata)
            })
            .collect_vec()
            .try_into()
            .unwrap();

        let error = verify_selective_disclosability_consistency(&IssuedCredentialCopies::SdJwt(copies))
            .expect_err("selective disclosability should not be consistent");

        assert_matches!(error, WalletIssuanceError::CredentialCopiesInconsistent);
    }

    #[rstest]
    #[case::object(json!({"city": "Utrecht", "street": "Dorpstraat"}), &["street"], &[])]
    #[case::array(json!(["first", "second"]), &["0"], &["1"])]
    #[case::equal_arrays(json!(["first", "second"]), &["0"], &["0"])]
    #[case::optional_field(json!([{"city": "Utrecht", "street": "Dorpstraat"}, {"city": "Delft"}]), &[], &[])]
    #[case::same_concealed_city(
        json!([{"city": "Utrecht"}, {"city": "Delft"}]),
        &["0", "city"],
        &["0", "city"],
    )]
    #[case::different_concealed_city(
        json!([{"city": "Utrecht"}, {"city": "Delft"}]),
        &["0", "city"],
        &["1", "city"],
    )]
    fn test_verify_nested_selective_disclosability_consistency(
        #[case] address: serde_json::Value,
        #[case] first_child: &[&str],
        #[case] second_child: &[&str],
    ) {
        let ca = Ca::generate_issuer_mock_ca().unwrap();
        let issuer_key = ca.generate_pid_issuer_mock().unwrap();
        let claims = SdJwtVcClaims::example_from_json(
            SigningKey::generate().verifying_key(),
            json!({"address": address}),
            &MockTimeGenerator::default(),
        );
        let copy = |child: &[&str]| {
            let parent = ClaimPath::select_by_keys(&["address"]);
            let mut concealed = Vec::new();
            if !child.is_empty() {
                let mut path = parent.clone();
                path.extend(child.iter().map(|element| element.parse().unwrap()));
                concealed.push(path);
            }
            concealed.push(parent);
            let signed = conceal_and_sign(&issuer_key, claims.clone(), concealed);
            SdJwtCopy {
                key_identifier: String::from("key_identifier"),
                sd_jwt: signed.into_verified().try_into().unwrap(),
            }
        };
        let first = copy(first_child);
        let second = copy(second_child);
        assert_eq!(first.sd_jwt.decoded_claims(), second.sd_jwt.decoded_claims());

        let result =
            verify_selective_disclosability_consistency(&IssuedCredentialCopies::SdJwt(vec_nonempty![first, second]));
        if first_child == second_child {
            result.unwrap();
        } else {
            assert_matches!(result, Err(WalletIssuanceError::CredentialCopiesInconsistent));
        }
    }

    fn example_credential_payload() -> CredentialPayload {
        CredentialPayload::from_contents_unvalidated(
            CredentialContents::example_family_name(&MockTimeGenerator::default()),
            Utc::now(),
            &PublicKey::from(*SigningKey::generate().verifying_key()),
            Some(Integrity::from(crypto::utils::random_bytes(32))),
            Some(StatusListClaim::new_mock()),
        )
        .unwrap()
    }

    #[test]
    fn test_verify_payloads_consistency() {
        let first = example_credential_payload();

        // Copies may differ in issuance time, holder key and status.
        let other = CredentialPayload {
            issued_at: (Utc::now() - chrono::Duration::hours(1)).into(),
            confirmation_key: example_credential_payload().confirmation_key,
            status: None,
            ..first.clone()
        };

        let consistent = verify_payloads_consistency(vec_nonempty![first.clone(), other.clone(), other])
            .expect("copies should be consistent");

        assert_eq!(consistent, first);
    }

    fn normalized_metadata_with_claim(attestation_type: &str, claim_name: &str) -> NormalizedTypeMetadata {
        let type_metadata = TypeMetadata::example_with_claim_name(attestation_type, claim_name);
        let (attestation_type, _, metadata_documents) = TypeMetadataDocuments::from_single_example(type_metadata);

        metadata_documents.into_normalized(&attestation_type).unwrap().0
    }

    #[test]
    fn test_validate_attributes() {
        let payload = example_credential_payload();
        let metadata = normalized_metadata_with_claim(&payload.contents.attestation_type, "family_name");

        validate_attributes(&payload, &metadata).expect("attributes should match metadata");
    }

    #[test]
    fn test_validate_attributes_error() {
        let payload = example_credential_payload();

        // The metadata does not describe the `family_name` attribute of the payload.
        let metadata = normalized_metadata_with_claim(&payload.contents.attestation_type, "other_name");

        let error = validate_attributes(&payload, &metadata).expect_err("attributes should not match metadata");

        assert_matches!(error, WalletIssuanceError::AttributesVerification(_));
    }

    #[test]
    fn test_verify_preview() {
        let payload = example_credential_payload();
        let preview = payload.contents.clone();

        verify_preview(&payload, &preview).expect("payload should match preview");
    }

    #[rstest]
    #[case::attributes(|preview: &mut CredentialContents| {
        preview.attributes = Attributes::example([(["family_name"], Attribute::Text(String::from("De Vries")))]);
    })]
    #[case::attestation_type(|preview: &mut CredentialContents| {
        preview.attestation_type = String::from("other.attestation_type");
    })]
    #[case::expires(|preview: &mut CredentialContents| {
        preview.expires = None;
    })]
    #[case::not_before(|preview: &mut CredentialContents| {
        preview.not_before = Some((Utc::now() + chrono::Duration::days(1)).into());
    })]
    fn test_verify_preview_error(#[case] modify: fn(&mut CredentialContents)) {
        let payload = example_credential_payload();
        let mut preview = payload.contents.clone();
        modify(&mut preview);

        let error = verify_preview(&payload, &preview).expect_err("payload should not match preview");

        assert_matches!(error, WalletIssuanceError::IssuedCredentialMismatch { .. });
    }

    #[test]
    fn test_verify_payloads_consistency_single_copy() {
        let first = example_credential_payload();

        let consistent = verify_payloads_consistency(vec_nonempty![first.clone()]).expect("copy should be consistent");

        assert_eq!(consistent, first);
    }

    #[rstest]
    #[case::attributes(|payload: &mut CredentialPayload| {
        payload.contents.attributes =
            Attributes::example([(["family_name"], Attribute::Text(String::from("De Vries")))]);
    })]
    #[case::attestation_type(|payload: &mut CredentialPayload| {
        payload.contents.attestation_type = String::from("other.attestation_type");
    })]
    #[case::expires(|payload: &mut CredentialPayload| {
        payload.contents.expires = None;
    })]
    #[case::not_before(|payload: &mut CredentialPayload| {
        payload.contents.not_before = None;
    })]
    #[case::vct_integrity(|payload: &mut CredentialPayload| {
        payload.vct_integrity = Some(Integrity::from(crypto::utils::random_bytes(32)));
    })]
    fn test_verify_payloads_consistency_error(
        #[case] modify: fn(&mut CredentialPayload),
        #[values(1, 2)] inconsistent_index: usize,
    ) {
        let first = example_credential_payload();
        let mut payloads = vec![first.clone(), first.clone(), first];
        modify(&mut payloads[inconsistent_index]);

        let error =
            verify_payloads_consistency(payloads.try_into().unwrap()).expect_err("copies should not be consistent");

        assert_matches!(error, WalletIssuanceError::CredentialCopiesInconsistent);
    }

    #[test]
    fn test_accept_issuance_incorrect_resource_integrity() {
        // Only an SD-JWT binds to a Type Metadata integrity digest, so only that format can mismatch it.
        let (mut signer, _encrypter, previews, metadata) = MockCredentialSigner::new(
            HashMap::from([("credential_id".to_string().into(), Format::SdJwt)]),
            SdJwtMetadataUsage::TypeMetadata,
            None,
        );
        let issuer_trust_anchors = signer.issuer_trust_anchors.clone();

        // Include a random resource integrity in the returned SD-JWT.
        signer.metadata_integrity = Integrity::from(crypto::utils::random_bytes(32));

        let mut mock_msg_client = mock_openid_message_client_nonce(None, 1);

        mock_msg_client.expect_request_credential().return_once(
            move |_url, credential_request, _dpop_header, _access_token_header| {
                Ok(Attempt::Success(
                    signer.response_from_request(&credential_request, None),
                ))
            },
        );

        let (wscd, wptl_trust_anchors) = create_mock_wscd();

        let error = HttpIssuanceSession {
            message_client: mock_msg_client,
            session_state: new_session_state(previews, metadata, NonZeroU8::MIN, None, true, true),
        }
        .accept_issuance(
            NonZeroU8::MAX,
            AcceptIssuanceTrustAnchors::new(&issuer_trust_anchors, &wptl_trust_anchors),
            &wscd,
            &MockTimeGenerator::default(),
        )
        .now_or_never()
        .unwrap()
        .expect_err("accepting issuance should not succeed");

        assert_matches!(
            error,
            WalletIssuanceError::MetadataIntegrityVerification(TypeMetadataChainError::ResourceIntegrity(_))
        );
    }

    #[rstest]
    fn test_accept_issuance_error_deferred_issuance_unsupported() {
        let (signer, _encrypter, previews, metadata) = MockCredentialSigner::new(
            HashMap::from([("credential_id".to_string().into(), Format::SdJwt)]),
            SdJwtMetadataUsage::TypeMetadata,
            None,
        );

        let mut mock_msg_client = mock_openid_message_client_nonce(None, 1);

        mock_msg_client.expect_request_credential().times(1).return_once(
            |_url, _credential_request, _dpop_header, _access_token| {
                let credential_response = CredentialResponse::Deferred {
                    transaction_id: "12345".to_string(),
                    interval: Duration::from_hours(24),
                };

                Ok(Attempt::Success(CredentialResponseBody::Plain(credential_response)))
            },
        );

        let (wscd, wptl_trust_anchors) = create_mock_wscd();

        let error = HttpIssuanceSession {
            message_client: mock_msg_client,
            session_state: new_session_state(previews, metadata, NonZeroU8::MIN, None, true, true),
        }
        .accept_issuance(
            NonZeroU8::MAX,
            AcceptIssuanceTrustAnchors::new(&signer.issuer_trust_anchors, &wptl_trust_anchors),
            &wscd,
            &MockTimeGenerator::default(),
        )
        .now_or_never()
        .unwrap()
        .expect_err("accepting issuance should not succeed");

        assert_matches!(error, WalletIssuanceError::DeferredIssuanceUnsupported);
    }

    /// Test errors resulting from Credential Response mismatch scenarios. Takes as parameters:
    ///
    /// - The Credential Response encryption algorithm within the [`HttpIssuanceSession`], which in a real-world
    ///   scenario is derived from the Issuer Metadata. If this is `None` the session expects to receive an unencrypted
    ///   Credential Response.
    /// - The Credential Response encryption and compression algorithm that the fake `Issuer` in the form of the
    ///   [`MockCredentialSigner`] will actually use. If this is `None` then the response will not be encrypted.
    fn accept_issuance_response_encryption_error(
        session_response_encryption_alg: Option<EncryptionAlgorithm>,
        issuer_response_encryption_and_compression_algs: Option<(EncryptionAlgorithm, Option<CompressionAlgorithm>)>,
    ) -> WalletIssuanceError {
        let response_payload = match session_response_encryption_alg {
            None => ResponsePayload::Plain,
            Some(encryption_alg) => ResponsePayload::Encrypted(EcdhAlgorithm::EcdhEs, encryption_alg),
        };
        let credential_message_encryption_options =
            CredentialMessageEncryptionOptions::new(RequestEncryptionCompression::WithoutCompression, response_payload);

        let (signer, encrypter, previews, metadata) = MockCredentialSigner::new(
            HashMap::from([("credential_id".to_string().into(), Format::SdJwt)]),
            SdJwtMetadataUsage::TypeMetadata,
            Some(credential_message_encryption_options),
        );
        let issuer_trust_anchors = signer.issuer_trust_anchors.clone();

        let mut mock_msg_client = mock_openid_message_client_nonce(None, 1);

        mock_msg_client.expect_request_credential().times(1).return_once(
            move |_url, credential_request, _dpop_header, _access_token_header| {
                Ok(Attempt::Success(signer.response_from_request(
                    &credential_request,
                    issuer_response_encryption_and_compression_algs,
                )))
            },
        );

        let (wscd, wptl_trust_anchors) = create_mock_wscd();

        HttpIssuanceSession {
            message_client: mock_msg_client,
            session_state: new_session_state(
                previews,
                metadata,
                NonZeroU8::MIN,
                Some((encrypter.unwrap(), credential_message_encryption_options)),
                true,
                true,
            ),
        }
        .accept_issuance(
            NonZeroU8::MAX,
            AcceptIssuanceTrustAnchors::new(&issuer_trust_anchors, &wptl_trust_anchors),
            &wscd,
            &MockTimeGenerator::default(),
        )
        .now_or_never()
        .unwrap()
        .expect_err("accepting issuance should not succeed")
    }

    #[test]
    fn test_accept_issuance_error_credential_response_decryption_unexpected_encryption_algorithm() {
        // If the Issuer encrypts the Credential Response with an encryption algorithm the Wallet did not request, this
        // should result in an error.
        let error = accept_issuance_response_encryption_error(
            Some(EncryptionAlgorithm::A256Gcm),
            Some((EncryptionAlgorithm::A128Gcm, None)),
        );

        assert_matches!(
            error,
            WalletIssuanceError::CredentialResponseDecryption(JweJsonDecryptionError::JweDecryption(
                JweDecryptionError::UnexpectedEncryptionAlgorithm { received, expected }
            )) if received == EncryptionAlgorithm::A128Gcm.to_string() && expected == vec![EncryptionAlgorithm::A256Gcm]
        );
    }

    #[test]
    fn test_accept_issuance_error_credential_response_decryption_deflate_compression() {
        // If the Issuer encrypts the Credential Response and uses Deflate compression, this should always result in an
        // error.
        let error = accept_issuance_response_encryption_error(
            Some(EncryptionAlgorithm::A128Gcm),
            Some((EncryptionAlgorithm::A128Gcm, Some(CompressionAlgorithm::Deflate))),
        );

        assert_matches!(
            error,
            WalletIssuanceError::CredentialResponseDecryption(JweJsonDecryptionError::JweDecryption(
                JweDecryptionError::Decryption(_)
            ))
        );
    }

    #[test]
    fn test_accept_issuance_error_credential_response_not_encrypted() {
        // If the Issuer fails to encrypt the Credential Response, even though the Wallet requested it in the Credential
        // Request, this should result in an error.
        let error = accept_issuance_response_encryption_error(Some(EncryptionAlgorithm::A256Gcm), None);

        assert_matches!(error, WalletIssuanceError::CredentialResponseNotEncrypted);
    }

    #[test]
    fn test_accept_issuance_error_unexpected_encrypted_credential_response() {
        // If the Issuer for some reason encrypts the Credential Response when the Wallet did not request so, this
        // should result in an error, as the Wallet will not know how to decrypt this response.
        let error = accept_issuance_response_encryption_error(None, Some((EncryptionAlgorithm::A128Gcm, None)));

        assert_matches!(error, WalletIssuanceError::UnexpectedEncryptedCredentialResponse);
    }

    fn mock_credential_response_credential(
        format: Format,
        sd_jwt_uses_credential_metadata: SdJwtMetadataUsage,
    ) -> (Credentials, OfferedCredentialMetadata, PublicKey, TrustAnchors) {
        let credential_id: CredentialId = "credential_id".to_string().into();
        let (signer, _encrypter, _previews, metadata) = MockCredentialSigner::new(
            HashMap::from([(credential_id.clone(), format)]),
            sd_jwt_uses_credential_metadata,
            None,
        );

        let holder_pubkey = PublicKey::from(*SigningKey::generate().verifying_key());

        let CredentialResponseBody::Plain(response) =
            signer.response_from_holder_pubkeys(&credential_id, vec_nonempty![&holder_pubkey], None)
        else {
            panic!("response should be unencrypted")
        };
        let credentials = response.into_immediate_credentials().unwrap();

        let metadata = metadata
            .into_iter()
            .exactly_one()
            .expect("a single format is described by a single credential configuration")
            .1;

        (credentials, metadata, holder_pubkey, signer.issuer_trust_anchors)
    }

    /// Convert issued credentials using the provided metadata.
    fn test_convert_credentials_into_issued_credential(
        credentials: Credentials,
        key_identifiers_and_public_keys: VecNonEmpty<(String, PublicKey)>,
        metadata: &OfferedCredentialMetadata,
        issuer_trust_anchors: &TrustAnchors,
    ) -> Result<(), WalletIssuanceError> {
        match (&credentials, metadata) {
            (Credentials::MsoMdoc(_), OfferedCredentialMetadata::CredentialMetadata(_)) => credentials
                .into_issued_mdocs(key_identifiers_and_public_keys, issuer_trust_anchors)
                .map(|_| ()),
            (Credentials::SdJwt(_), metadata) => credentials
                .into_issued_sd_jwts(key_identifiers_and_public_keys, metadata, issuer_trust_anchors)
                .map(|_| ()),
            _ => panic!("illegal credential format and metadata combination"),
        }
    }

    #[rstest]
    fn test_credential_response_into_credential(#[values(Format::MsoMdoc, Format::SdJwt)] format: Format) {
        let (credentials, metadata, holder_public_key, trust_anchor) =
            mock_credential_response_credential(format, SdJwtMetadataUsage::TypeMetadata);

        test_convert_credentials_into_issued_credential(
            credentials,
            vec_nonempty![("key_id".to_string(), holder_public_key)],
            &metadata,
            &trust_anchor,
        )
        .expect("should be able to convert CredentialResponse into Mdoc");
    }

    #[test]
    fn test_credential_response_into_credential_with_sd_jwt_credential_metadata_fallback() {
        let (credentials, metadata, holder_public_key, trust_anchor) =
            mock_credential_response_credential(Format::SdJwt, SdJwtMetadataUsage::CredentialMetadata);

        assert_matches!(metadata, OfferedCredentialMetadata::CredentialMetadata(_));

        test_convert_credentials_into_issued_credential(
            credentials,
            vec_nonempty![("key_id".to_string(), holder_public_key)],
            &metadata,
            &trust_anchor,
        )
        .expect("should be able to convert CredentialResponse into SD-JWT described by Credential Metadata");
    }

    #[test]
    fn test_credential_response_into_mdoc_attribute_random_length_error() {
        let (credentials, metadata, holder_public_key, trust_anchor) =
            mock_credential_response_credential(Format::MsoMdoc, SdJwtMetadataUsage::CredentialMetadata);

        // Converting a `CredentialResponse` into an `Mdoc` from a response
        // that contains insufficient random data should fail.
        let credentials = match credentials {
            Credentials::MsoMdoc(mdoc_credentials) => {
                let mdoc_credentials = mdoc_credentials
                    .into_nonempty_iter()
                    .map(
                        |MdocCredential {
                             credential: mut issuer_signed,
                         }| {
                            let name_spaces = issuer_signed.name_spaces.as_mut().unwrap();

                            name_spaces.modify_first_attributes(|attributes| {
                                let TaggedBytes(first_item) = attributes.first_mut().unwrap();

                                first_item.random = ByteBuf::from(b"12345");
                            });

                            MdocCredential::new(issuer_signed)
                        },
                    )
                    .collect();

                Credentials::MsoMdoc(mdoc_credentials)
            }
            Credentials::SdJwt(_) => panic!("unsupported credential request format"),
        };

        let error = test_convert_credentials_into_issued_credential(
            credentials,
            vec_nonempty![("key_id".to_string(), holder_public_key)],
            &metadata,
            &trust_anchor,
        )
        .expect_err("should not be able to convert CredentialResponse into Mdoc");

        assert_matches!(
            error,
            WalletIssuanceError::AttributeRandomLength(5, MIN_ATTR_RANDOM_LENGTH)
        );
    }

    #[test]
    fn test_credential_response_into_sd_jwt_sd_jwt_verification_error() {
        let (credentials, metadata, holder_public_key, _) =
            mock_credential_response_credential(Format::SdJwt, SdJwtMetadataUsage::TypeMetadata);

        // Converting a `CredentialResponse` into an SD-JWT credential that
        // is validated against incorrect trust anchors should fail.
        let error = test_convert_credentials_into_issued_credential(
            credentials,
            vec_nonempty![("key_id".to_string(), holder_public_key)],
            &metadata,
            &TrustAnchors::empty(),
        )
        .expect_err("should not be able to convert CredentialResponse into SD-JWT");

        assert_matches!(error, WalletIssuanceError::SdJwtVerification(_));
    }

    #[rstest]
    fn test_credential_response_into_mdoc_public_key_mismatch_error(
        #[values(Format::MsoMdoc, Format::SdJwt)] format: Format,
    ) {
        let (credentials, metadata, _, trust_anchor) =
            mock_credential_response_credential(format, SdJwtMetadataUsage::TypeMetadata);

        // Converting a `CredentialResponse` into an `Mdoc` using a different mdoc
        // public key than the one contained within the response should fail.
        let other_public_key = PublicKey::from(*SigningKey::generate().verifying_key());
        let error = test_convert_credentials_into_issued_credential(
            credentials,
            vec_nonempty![("key_id".to_string(), other_public_key)],
            &metadata,
            &trust_anchor,
        )
        .expect_err("should not be able to convert CredentialResponse into credential");

        assert_matches!(error, WalletIssuanceError::PublicKeyMismatch);
    }

    #[test]
    fn test_credential_response_into_mdoc_mdoc_verification_error() {
        let (credentials, metadata, holder_public_key, _) =
            mock_credential_response_credential(Format::MsoMdoc, SdJwtMetadataUsage::CredentialMetadata);

        // Converting a `CredentialResponse` into an `Mdoc` that is
        // validated against incorrect trust anchors should fail.
        let error = test_convert_credentials_into_issued_credential(
            credentials,
            vec_nonempty![("key_id".to_string(), holder_public_key)],
            &metadata,
            &TrustAnchors::empty(),
        )
        .expect_err("should not be able to convert CredentialResponse into Mdoc");

        assert_matches!(error, WalletIssuanceError::MdocVerification(_));
    }

    #[rstest]
    #[case::attributes(|preview: &mut CredentialContents, format: Format| {
        let attestation_type = preview.attestation_type.clone();
        preview.attributes = match format {
            Format::MsoMdoc => Attributes::example([
                ([attestation_type.as_str(), "new"], Attribute::Bool(true)),
                ([attestation_type.as_str(), "family_name"], Attribute::Text(String::from("De Bruijn"))),
            ]),
            Format::SdJwt => Attributes::example([
                (["new"], Attribute::Bool(true)),
                (["family_name"], Attribute::Text(String::from("De Bruijn"))),
            ]),
        };
    })]
    #[case::attestation_type(|preview: &mut CredentialContents, _format: Format| {
        preview.attestation_type = String::from("other.attestation_type");
    })]
    #[case::not_before(|preview: &mut CredentialContents, _format: Format| {
        preview.not_before = Some((Utc::now() + chrono::Duration::days(1)).into());
    })]
    fn test_accept_issuance_error_issued_credential_mismatch(
        #[case] modify_preview: fn(&mut CredentialContents, Format),
        #[values(Format::MsoMdoc, Format::SdJwt)] format: Format,
    ) {
        let (signer, _encrypter, mut previews, metadata) = MockCredentialSigner::new(
            HashMap::from([("credential_id".to_string().into(), format)]),
            SdJwtMetadataUsage::TypeMetadata,
            None,
        );
        let issuer_trust_anchors = signer.issuer_trust_anchors.clone();

        // The issuer announces a preview that differs from the credential it ends up issuing.
        modify_preview(&mut previews[0].credential_payload, format);

        let mut mock_msg_client = mock_openid_message_client_nonce(None, 1);

        mock_msg_client.expect_request_credential().times(1).return_once(
            move |_url, credential_request, _dpop_header, _access_token_header| {
                Ok(Attempt::Success(
                    signer.response_from_request(&credential_request, None),
                ))
            },
        );

        let (wscd, wptl_trust_anchors) = create_mock_wscd();

        let error = HttpIssuanceSession {
            message_client: mock_msg_client,
            session_state: new_session_state(previews, metadata, 4.try_into().unwrap(), None, true, true),
        }
        .accept_issuance(
            NonZeroU8::MAX,
            AcceptIssuanceTrustAnchors::new(&issuer_trust_anchors, &wptl_trust_anchors),
            &wscd,
            &MockTimeGenerator::default(),
        )
        .now_or_never()
        .unwrap()
        .expect_err("accepting issuance should not succeed");

        assert_matches!(error, WalletIssuanceError::IssuedCredentialMismatch { .. });
    }

    #[rstest]
    #[case(vec_nonempty![ClaimPath::SelectByKey("non_existing".to_string())], vec![], ExpectedResult::ObjectFieldNotFound("non_existing".parse().unwrap())
    )]
    #[case(vec_nonempty![ClaimPath::SelectByKey("root_value_always".to_string())], vec![vec_nonempty![ClaimPath::SelectByKey("root_value_always".to_string())]], ExpectedResult::Ok
    )]
    #[case(vec_nonempty![ClaimPath::SelectByKey("root_value_always".to_string())], vec![], ExpectedResult::SelectivelyDisclosability(ClaimSelectiveDisclosureMetadata::Always, false)
    )]
    #[case(vec_nonempty![ClaimPath::SelectByKey("root_value_allow".to_string())], vec![vec_nonempty![ClaimPath::SelectByKey("root_value_allow".to_string())]], ExpectedResult::Ok
    )]
    #[case(vec_nonempty![ClaimPath::SelectByKey("root_value_allow".to_string())], vec![], ExpectedResult::Ok)]
    #[case(vec_nonempty![ClaimPath::SelectByKey("root_value_never".to_string())], vec![vec_nonempty![ClaimPath::SelectByKey("root_value_never".to_string())]], ExpectedResult::SelectivelyDisclosability(ClaimSelectiveDisclosureMetadata::Never, true)
    )]
    #[case(vec_nonempty![ClaimPath::SelectByKey("root_value_never".to_string())], vec![], ExpectedResult::Ok)]
    #[case(vec_nonempty![ClaimPath::SelectByKey("root_array_always".to_string())], vec![vec_nonempty![ClaimPath::SelectByKey("root_array_always".to_string())]], ExpectedResult::Ok
    )]
    #[case(vec_nonempty![ClaimPath::SelectByKey("root_array_always".to_string())], vec![], ExpectedResult::SelectivelyDisclosability(ClaimSelectiveDisclosureMetadata::Always, false)
    )]
    #[case(vec_nonempty![ClaimPath::SelectByKey("root_array_allow".to_string())], vec![vec_nonempty![ClaimPath::SelectByKey("root_array_allow".to_string())]], ExpectedResult::Ok
    )]
    #[case(vec_nonempty![ClaimPath::SelectByKey("root_array_allow".to_string())], vec![], ExpectedResult::Ok)]
    #[case(vec_nonempty![ClaimPath::SelectByKey("root_array_never".to_string())], vec![vec_nonempty![ClaimPath::SelectByKey("root_array_never".to_string())]], ExpectedResult::SelectivelyDisclosability(ClaimSelectiveDisclosureMetadata::Never, true)
    )]
    #[case(vec_nonempty![ClaimPath::SelectByKey("root_array_never".to_string())], vec![], ExpectedResult::Ok)]
    fn test_verify_claim_selective_disclosability_against_metadata(
        #[case] claim_to_verify: VecNonEmpty<ClaimPath>,
        #[case] claims_to_conceal: Vec<VecNonEmpty<ClaimPath>>,
        #[case] expected: ExpectedResult,
    ) {
        let issuer_ca = Ca::generate_issuer_mock_ca().unwrap();
        let issuer_keypair = issuer_ca.generate_issuer_mock().unwrap();

        let claims_metadata: HashMap<Vec<ClaimPath>, ClaimSelectiveDisclosureMetadata> = HashMap::from_iter([
            (
                vec![ClaimPath::SelectByKey("root_value_always".to_string())],
                ClaimSelectiveDisclosureMetadata::Always,
            ),
            (
                vec![ClaimPath::SelectByKey("root_value_allow".to_string())],
                ClaimSelectiveDisclosureMetadata::Allowed,
            ),
            (
                vec![ClaimPath::SelectByKey("root_value_never".to_string())],
                ClaimSelectiveDisclosureMetadata::Never,
            ),
            (
                vec![ClaimPath::SelectByKey("root_array_always".to_string())],
                ClaimSelectiveDisclosureMetadata::Always,
            ),
            (
                vec![ClaimPath::SelectByKey("root_array_allow".to_string())],
                ClaimSelectiveDisclosureMetadata::Allowed,
            ),
            (
                vec![ClaimPath::SelectByKey("root_array_never".to_string())],
                ClaimSelectiveDisclosureMetadata::Never,
            ),
        ]);

        let signed_sd_jwt: SignedSdJwt = conceal_and_sign(
            &issuer_keypair,
            serde_json::from_value(json!({
                "vct": "com:example:1",
                "iss": "https://issuer.example.com/",
                "iat": 1683000000,
                "cnf": {
                    "jwk": {
                        "kty": "EC",
                        "crv": "P-256",
                        "x": "TCAER19Zvu3OHF4j4W4vfSVoHIP1ILilDls7vCeGemc",
                        "y": "ZxjiWWbZMQGHVWKVQ4hbSIirsVfuecCE6t4jT9F2HZQ"
                    }
                },
                "root_value_always": 1,
                "root_value_allow": 2,
                "root_value_never": 3,
                "root_array_always": [
                    4
                ],
                "root_array_allow": [
                    5
                ],
                "root_array_never": [
                    6
                ],
            }))
            .unwrap(),
            claims_to_conceal,
        );
        let sd_jwt: VerifiedSdJwt = signed_sd_jwt.into_verified();

        let result = Credentials::verify_claim_selective_disclosability_against_metadata(
            &sd_jwt,
            claim_to_verify.as_slice(),
            &claims_metadata,
        );

        match expected {
            ExpectedResult::Ok => result.unwrap(),
            ExpectedResult::ObjectFieldNotFound(expected_claim_name) => {
                let error = result.unwrap_err();
                assert_matches!(error, WalletIssuanceError::SdJwtVerification(DecoderError::ClaimStructure(
                    ClaimError::ObjectFieldNotFound(claim_name, _)
                )) if claim_name == expected_claim_name);
            }
            ExpectedResult::SelectivelyDisclosability(expected_sd, expected_disclosability) => {
                let error = result.unwrap_err();
                assert_matches!(error, WalletIssuanceError::SdJwtVerification(DecoderError::ClaimStructure(
                    ClaimError::SelectiveDisclosabilityMismatch(claim, sd, is_selective_disclosable)))
                                if claim == claim_to_verify.into_inner()
                                && expected_sd == sd
                                && expected_disclosability == is_selective_disclosable);
            }
        }
    }

    enum ExpectedResult {
        Ok,
        ObjectFieldNotFound(ClaimName),
        SelectivelyDisclosability(ClaimSelectiveDisclosureMetadata, bool),
    }
}

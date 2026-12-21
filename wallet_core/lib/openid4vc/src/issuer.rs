use std::borrow::Cow;
use std::collections::HashSet;
use std::num::NonZeroU8;
use std::num::NonZeroUsize;
use std::ops::Add;
use std::sync::Arc;
use std::time::Duration;

use attestation_data::attributes::AttributesError;
use attestation_data::credential_payload::CredentialContents;
use attestation_data::credential_payload::CredentialPayload;
use attestation_data::credential_payload::CredentialPayloadIntoSignedMdocError;
use attestation_data::credential_payload::CredentialPayloadIntoSignedSdJwtError;
use attestation_data::registration_certificate::RegistrationCertificateEnvelope;
use attestation_types::credential_format::Format;
use attestation_types::credential_kind::CredentialKind;
use attestation_types::status_claim::StatusClaim;
use chrono::DateTime;
use chrono::DurationRound;
use chrono::Utc;
use crypto::keys::EcdsaKey;
use crypto::keys::EcdsaKeySend;
use crypto::keys::PublicKey;
use crypto::server_keys::KeyPair;
use crypto::trust_anchor::TrustAnchors;
use crypto::utils::sha256;
use derive_more::Constructor;
use derive_more::Debug;
use futures::future::try_join_all;
use futures::join;
use http_utils::urls::BaseUrl;
use indexmap::IndexSet;
use itertools::Itertools;
use jwe::algorithm::EcdhAlgorithm;
use jwe::algorithm::EncryptionAlgorithm;
use jwe::decryption::AllowedDecompression;
use jwe::decryption::JweDecrypter;
use jwe::decryption::JweEcdhSecretKey;
use jwe::encryption::JweEncrypter;
use jwe::encryption::JwePublicKey;
use jwe::error::EcdhPublicJwkError;
use jwe::error::JweJsonDecryptionError;
use jwe::error::JweJsonEncryptionError;
use jwt::SignedJwt;
use jwt::error::JwkConversionError;
use jwt::error::JwtSignError;
use jwt::headers::HeaderWithX5c;
use jwt::nonce::Nonce;
use oauth::authorization::ResponseType;
use oauth::dpop::Dpop;
use oauth::dpop::DpopError;
use oauth::dpop::DpopNonce;
use oauth::issuer_identifier::IssuerIdentifier;
use oauth::jose::JwsAlgorithm;
use oauth::metadata::oauth_metadata::AuthorizationServerMetadata;
use oauth::metadata::oauth_metadata::ClientAttestationMetadataExtension;
use oauth::metadata::oauth_metadata::GrantType;
use oauth::metadata::oauth_metadata::ParMetadataExtension;
use oauth::scope::Scope;
use oauth::token::AccessToken;
use oauth::token::AuthorizationCode;
use p256::SecretKey;
use reqwest::Method;
use sd_jwt_vc_metadata::NormalizedTypeMetadata;
use sd_jwt_vc_metadata::TypeMetadataDocuments;
use serde::Deserialize;
use serde::Serialize;
use token_status_list::status_list_service::ObtainClaimError;
use token_status_list::status_list_service::StatusListService;
use tokio::task::AbortHandle;
use tracing::info;
use url::Url;
use utils::generator::Generator;
use utils::vec_at_least::IntoNonEmptyIterator;
use utils::vec_at_least::NonEmptyIterator;
use utils::vec_at_least::VecNonEmpty;
use utils::vec_at_least::VecNonEmptyUnique;
use uuid::Uuid;
use wscd::payload::key_attestation::KeyAttestationVerificationError;
use wscd::payload::key_attestation::KeyAttestationVerificationResult;
use wscd::payload::wia::WIA_CLIENT_AUTH_METHOD;
use wscd::payload::wia::WiaClaims;
use wscd::payload::wia::WiaDisclosure;
use wscd::payload::wia::WiaVerificationError;

use crate::authorization_details::AuthorizationDetails;
use crate::authorization_details::CredentialId;
use crate::cleanup::PeriodicCleanup;
use crate::cleanup::log_cleanup_error;
use crate::credential::CredentialRequest;
use crate::credential::CredentialRequestIdentifier;
use crate::credential::CredentialRequestProofs;
use crate::credential::CredentialResponse;
use crate::credential::CredentialResponseEncryption;
use crate::credential::Credentials;
use crate::credential::MdocCredential;
use crate::credential::SdJwtCredential;
use crate::credential_configurations::CredentialConfiguration;
use crate::credential_configurations::CredentialConfigurationTypeMetadata;
use crate::credential_configurations::CredentialConfigurations;
use crate::issuable_document::IssuableDocument;
use crate::jwe::JweEncryptionAlgorithm;
use crate::metadata::issuer_metadata::AtLeastTwoU64;
use crate::metadata::issuer_metadata::CredentialConfigurationId;
use crate::metadata::issuer_metadata::IssuerEndpoints;
use crate::metadata::issuer_metadata::IssuerMetadata;
use crate::metadata::issuer_metadata::SignedIssuerMetadataPayload;
use crate::metadata::oauth_metadata::IssuerAuthorizationServerMetadata;
use crate::nonce::store::NonceStatus;
use crate::nonce::store::NonceStore;
use crate::nonce::store::NonceStoreError;
use crate::server_state::Expirable;
use crate::server_state::HasProgress;
use crate::server_state::Progress;
use crate::server_state::SessionDataType;
use crate::server_state::SessionState;
use crate::server_state::SessionStore;
use crate::server_state::SessionStoreError;
use crate::server_state::SessionToken;
use crate::token::TokenRequestGrantType;
use crate::token::VciTokenRequest;
use crate::token::VciTokenResponse;
use crate::transaction_code::TransactionCodeParameters;

pub const CREDENTIAL_OFFER_ENDPOINT_PATH: &str = "credential_offer";
pub const CREDENTIAL_ENDPOINT_PATH: &str = "credential";

/// The maximum number of times the Wallet can send a Token Request with an incorrect `tx_code` before the entire
/// session is invalidated.
const TRANSACTION_CODE_MAX_ATTEMPTS: u8 = 3;

// Errors are structured as follows in this module: the handler for a token request on the one hand, and the handlers
// for the other endpoints on the other hand, have specific error types. (There is also a general error type included
// by both of them for errors that can occur in all endpoints.) The reason for this split in the errors is that per
// the OpenID4VCI and OAuth specs, these endpoints each have to return error codes that are specific to them, i.e., the
// token request endpoint can return error codes that the credential endpoint can't and vice versa, so we want to keep
// the errors separate in the type system here.

/// Errors that can occur during processing of any endpoint.
#[derive(Debug, thiserror::Error)]
pub enum IssuanceError {
    #[error("session not in expected state")]
    UnexpectedState,

    #[error("unknown session: {0}")]
    UnknownSession(AuthorizationCode),

    #[error("failed to retrieve session: {0}")]
    SessionStore(#[source] SessionStoreError),

    #[error("invalid DPoP header: {0}")]
    DpopInvalid(#[source] DpopError),
}

#[derive(Debug, thiserror::Error)]
pub enum IssuableDocumentError {
    #[error("credential type not offered in Credential Configurations: {0}")]
    CredentialTypeNotOffered(CredentialKind),

    #[error("attributes do not match metadata: {0}")]
    AttributesError(#[source] AttributesError),
}

/// Errors that can occur during processing of the token request.
#[derive(Debug, thiserror::Error)]
pub enum TokenRequestError {
    #[error("issuance error: {0}")]
    IssuanceError(#[source] IssuanceError),

    #[error("unexpected grant type for this session: expected {expected}, got {actual}")]
    UnexpectedGrantType { expected: String, actual: String },

    #[error("missing code_verifier")]
    MissingCodeVerifier,

    #[error("PKCE verification failed")]
    PkceVerificationFailed,

    #[error("unknown \"client_id\" in Token Request: {0}")]
    UnknownClient(String),

    #[error(
        "\"client_id\" in Token Request does not match the one provided in Authorization Request: expected \
         {expected}, got {actual}"
    )]
    ClientIdMismatch { expected: String, actual: String },

    #[error("this session did not warrant a \"tx_code\" in the Token Request")]
    UnexpectedTransactionCode,

    #[error("the Token Request should include a \"tx_code\" for this session")]
    MissingTransactionCode,

    #[error("the provided \"tx_code\" is incorrect, {}", if *.can_retry {
        "retrying with another code is allowed"
    } else {
        "attempt limit reached"
    })]
    TransactionCodeMismatch { can_retry: bool },

    #[error("error verifying WIA and WIA PoP: {0}")]
    Wia(#[source] WiaError),

    #[error("a Token Request containing authorization_details is not supported")]
    AuthorizationDetailsUnsupported,

    #[error(
        "scope received in Token Request does not match scope requested in Authorization Request: \
         expected {}, received: {}",
        .expected.iter().join(" "),
        .actual.iter().join(" ")
    )]
    ScopeMismatch {
        expected: HashSet<Scope>,
        actual: HashSet<Scope>,
    },

    #[error("use of scope values in Pre-Authorized Token Request is not supported, received: {}", .0.iter().join(" "))]
    PreAuthorizedScopeUnsupported(HashSet<Scope>),

    #[error("missing redirect_uri in Authorization Code flow")]
    MissingRedirectUri,

    #[error(
        "redirect_uri received in Token Request does not match the one in the Authorization Request: expected \
         {expected}, received: {actual}"
    )]
    RedirectUriMismatch { expected: Box<Url>, actual: Box<Url> },

    #[error("credential configuration not offered: {0}")]
    CredentialConfigNotOffered(CredentialConfigurationId),
}

impl TokenRequestError {
    fn can_retry(&self) -> bool {
        match self {
            Self::TransactionCodeMismatch { can_retry } => *can_retry,
            _ => false,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum WiaError {
    #[error("error verifying WIA: {0}")]
    Verification(#[source] WiaVerificationError),

    #[error("no challenge present in WIA PoP")]
    MissingChallenge,

    #[error("invalid or already used challenge in WIA PoP")]
    InvalidChallenge,

    #[error("could not check challenge against storage: {0}")]
    ChallengeStore(#[source] Box<dyn std::error::Error + Send + Sync + 'static>),
}

/// Errors that can occur during handling of the (batch) credential request.
#[derive(Debug, thiserror::Error)]
pub enum CredentialRequestError {
    #[error("{0}")]
    IssuanceError(#[source] IssuanceError),

    #[error("malformed access token")]
    MalformedToken,

    #[error("unauthorized: incorrect access token")]
    Unauthorized,

    #[error("a DPoP nonce is required")]
    MissingDpopNonce,

    #[error("could not check DPoP nonce against nonce storage: {0}")]
    DpopNonceStore(#[source] Box<dyn std::error::Error + Send + Sync + 'static>),

    #[error("could not decrypt credential request: {0}")]
    Decryption(#[source] JweJsonDecryptionError),

    #[error("missing credential request proof")]
    MissingCredentialRequestProof,

    #[error("unsupported proof type(s): {}", .0.iter().join(", "))]
    ProofTypeUnsupported(HashSet<String>),

    #[error("too many copies of a credential were requested: {0}")]
    TooManyCopiesRequested(NonZeroUsize),

    #[error("the \"credential_response_encryption\" object was not provided in the Credential Request")]
    ResponseEncryptionNotRequested,

    #[error("could not extract public key from \"credential_response_encryption\" JWK: {0}")]
    ResponseJwkPublicKey(#[source] EcdhPublicJwkError),

    #[error("unsupported encryption algorithm requested in \"credential_response_encryption\": {0}")]
    ResponseEncryptionAlgorithmUnsupported(String),

    #[error("unsupported compression algorithm requested in \"credential_response_encryption\": {0}")]
    ResponseEncryptionCompressionUnsupported(String),

    #[error("attestation proof is invalid: {0}")]
    InvalidAttestationProof(#[source] KeyAttestationVerificationError),

    #[error("nonce is not provided in credential request proof")]
    MissingProofNonce,

    #[error("could not check proof nonce against nonce storage: {0}")]
    ProofNonceStore(#[source] Box<dyn std::error::Error + Send + Sync + 'static>),

    #[error("invalid nonce used in credential request proof")]
    InvalidNonce,

    #[error("requested credential identifier is not known: {0}")]
    UnknownCredentialIdentifier(CredentialId),

    #[error(
        "use of the \"credential_configuration_id\" field in the Credential Request is not allowed, expected \
         \"credential_identifier\" instead"
    )]
    CredentialConfigurationIdNotAllowed,

    #[error("issuer does not have credential configuration identifier configured: {0}")]
    MissingCredentialConfiguration(CredentialConfigurationId),

    #[error("could not obtain status claim, batch ID already exists in database: {0}")]
    StatusClaimBatchIdExists(Uuid),

    #[error("could not obtain status claim: {0}")]
    ObtainStatusClaim(#[source] Box<dyn std::error::Error + Send + Sync + 'static>),

    #[error("incorrect number of status claims, expected {expected}, but received {received}")]
    IncorrectNumberOfStatusClaims {
        expected: NonZeroUsize,
        received: NonZeroUsize,
    },

    #[error("error converting holder VerifyingKey to JWK: {0}")]
    JwkConversion(#[source] JwkConversionError),

    #[error("error converting CredentialPayload to Mdoc: {0}")]
    MdocConversion(#[source] CredentialPayloadIntoSignedMdocError),

    #[error("error converting CredentialPayload to SD-JWT: {0}")]
    SdJwtConversion(#[source] CredentialPayloadIntoSignedSdJwtError),

    #[error("could not encrypt Credential Response: {0}")]
    ResponseEncryption(#[source] JweJsonEncryptionError),
}

/// Session keyed by a code that the wallet will exchange at `/token`. Covers both grant types:
/// `Grant::PreAuthorizedCode` (no PKCE) and `Grant::AuthorizationCode` (PKCE-verified at `/token`).
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AuthCodeIssued {
    pub grant: Grant,
    pub credential_ids_and_documents: VecNonEmpty<(CredentialConfigurationId, IssuableDocument)>,
}

/// Session state for a Pre-Authorized session that includes a Transaction Code.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransactionCodeState {
    pub parameters: TransactionCodeParameters,
    pub failed_attempt_count: u8,
}

impl TransactionCodeState {
    pub fn new(parameters: TransactionCodeParameters) -> Self {
        TransactionCodeState {
            parameters,
            failed_attempt_count: 0,
        }
    }
}

/// Values present in the (pushed) Authorization Request that initiated the Authorization Code Flow.
#[derive(Debug, Clone, PartialEq, Eq, Constructor, Serialize, Deserialize)]
pub struct AuthRequestValues {
    pub client_id: String,
    pub redirect_uri: Url,
    pub code_challenge: String,
    // Note that the "scope" value has already been used to select issuable credentials and is at this point only
    // present in the state in order to validate any "scope" that is received in the Token Request.
    pub scope: HashSet<Scope>,
}

#[derive(Debug, Clone, strum::Display, Serialize, Deserialize)]
pub enum Grant {
    PreAuthorizedCode(Option<TransactionCodeState>),
    AuthorizationCode(AuthRequestValues),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccessTokenIssued {
    pub access_token: AccessToken,
    pub prepared_credentials: VecNonEmpty<PreparedCredential>,
    pub dpop_public_key: PublicKey,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreparedCredential {
    pub id: Uuid,
    pub credential_configuration_id: CredentialConfigurationId,
    pub format: Format,
    pub credential_payload: CredentialContents,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Done {
    pub session_result: SessionResult,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub enum IssuanceData {
    AuthCodeIssued(Box<AuthCodeIssued>),
    AccessTokenIssued(Box<AccessTokenIssued>),
    Done(Done),
}

impl SessionDataType for IssuanceData {
    const TYPE: &'static str = "openid4vci_issuance";
}

impl HasProgress for IssuanceData {
    fn progress(&self) -> Progress {
        match self {
            Self::AuthCodeIssued(_) | Self::AccessTokenIssued(_) => Progress::Active,
            Self::Done(done) => Progress::Finished {
                has_succeeded: matches!(done.session_result, SessionResult::Done),
            },
        }
    }
}

impl Expirable for IssuanceData {
    fn is_expired(&self) -> bool {
        matches!(
            self,
            Self::Done(Done {
                session_result: SessionResult::Expired
            })
        )
    }

    fn expire(&mut self) {
        *self = Self::Done(Done {
            session_result: SessionResult::Expired,
        });
    }
}

pub trait IssuanceState {}
impl IssuanceState for AuthCodeIssued {}
impl IssuanceState for AccessTokenIssued {}
impl IssuanceState for Done {}

#[derive(Serialize, Deserialize, Debug, Clone)]
#[serde(rename_all = "UPPERCASE", tag = "status")]
pub enum SessionResult {
    // Note that this state is currently never reached, see the comment in `Issuer::process_credential_request()`.
    Done,
    Failed { error: String },
    Expired,
}

#[derive(Debug)]
pub struct Session<S: IssuanceState> {
    pub state: SessionState<S>,
}

pub struct Issuer<K, L, S, N> {
    issuer_data: IssuerData<K, L>,
    sessions: Arc<S>,
    nonce_store: Arc<N>,
    status_list_refresh_tasks: Vec<AbortHandle>,
}

/// Fields of the [`Issuer`] needed by the issuance functions.
pub struct IssuerData<K, L> {
    credential_configs: CredentialConfigurations<K, L>,

    credential_request_decrypter: JweDecrypter,
    batch_size: NonZeroU8,

    /// Whether the Authorization Code grant is supported, which is the case when this [`Issuer`] is wrapped by an
    /// [`AuthorizingIssuer`](crate::authorizing_issuer::AuthorizingIssuer) that handles the Authorization Phase. Only
    /// then are the endpoints of that phase (PAR and authorize) announced in the OAuth metadata.
    authorization_code_grant: bool,

    /// Whether the Pre-Authorized Code grant is supported, which is the case when this [`Issuer`] is wrapped by a
    /// [`PreAuthorizingIssuer`](crate::pre_authorizing_issuer::PreAuthorizingIssuer) that creates Pre-Authorized
    /// sessions.
    pre_authorized_code_grant: bool,

    /// Wallet IDs accepted by this server, MUST be used by the wallet as `iss` in its PoP JWTs.
    accepted_wallet_client_ids: HashSet<String>,

    /// URL prefix of the `/token`, `/credential` and `/batch_crededential` endpoints.
    server_url: BaseUrl,

    metadata: IssuerMetadata,
    metadata_keypair: KeyPair<K>,

    /// The trust anchors for the Wallet Provider Trusted List. Both the signing certificate for the Wallet Instance
    /// Attestation (WIA) and the signing certificate for Key Attestations must be verified using these anchors.
    wp_trusted_list_anchors: TrustAnchors,
}

impl<K, L> IssuerData<K, L> {
    fn get_checked_credential_config(
        &self,
        config_id: &CredentialConfigurationId,
        format: Format,
        attestation_type: &str,
    ) -> Option<&CredentialConfiguration<K, L>> {
        self.credential_configs
            .get_by_configuration_id(config_id)
            .and_then(|config| {
                // Do a sanity check to see if the credential configuration has changed since determining its id.
                (config.format.format() == format && config.format.attestation_type() == attestation_type)
                    .then_some(config)
            })
    }

    fn get_credential_config_for_prepared_credential(
        &self,
        credential: &PreparedCredential,
    ) -> Option<&CredentialConfiguration<K, L>> {
        self.get_checked_credential_config(
            &credential.credential_configuration_id,
            credential.format,
            &credential.credential_payload.attestation_type,
        )
    }

    fn accepted_wallet_client_ids_vec(&self) -> impl Iterator<Item = &String> {
        self.accepted_wallet_client_ids.iter()
    }

    fn verify_wia(
        &self,
        wia_disclosure: &WiaDisclosure,
        client_id: Option<&str>,
    ) -> Result<(WiaClaims, Option<Nonce>), WiaVerificationError> {
        // The RFC says we should use the Issuer Identifier of the Authorization for this (see
        // <https://datatracker.ietf.org/doc/html/draft-ietf-oauth-attestation-based-client-auth-07#section-5.2-5.2.1>)
        // In this implementation, that coincides with the Issuer Identifier of the OpenID4VCI issuer.
        let expected_aud = self.metadata.credential_issuer.as_ref();

        wia_disclosure.verify(
            &self.wp_trusted_list_anchors,
            expected_aud,
            self.accepted_wallet_client_ids_vec(),
            client_id,
        )
    }
}

impl PreparedCredential {
    /// Convert the tuple of a [`CredentialConfigurationId`] and [`IssuableDocument`] to the state needed to issue
    /// credentials by adding the required timestamps. This will return the passed
    /// [`CredentialConfigurationId`] as the `Err` variant if the corresponding [`CredentialConfiguration`] cannot
    /// be found.
    fn try_new<K, L>(
        config_id: CredentialConfigurationId,
        issuable_document: IssuableDocument,
        issuer_data: &IssuerData<K, L>,
    ) -> Result<Self, CredentialConfigurationId> {
        let Some(credential_config) = issuer_data.get_checked_credential_config(
            &config_id,
            issuable_document.credential_kind.format,
            &issuable_document.credential_kind.attestation_type,
        ) else {
            return Err(config_id);
        };

        // Note that we rely in the `IssuableDocument` being validated against the Credential Configuration's metadata
        // when the session was created. Since the issuer state may be persisted in a database, it could be that the
        // Credential Configuration has changed since then. However, we rely on the sanity check when retrieving the
        // Credential Configuration and the fact that the metadata should never actually change.
        //
        // If this does occur for some reason, it is still the Wallet's responisibility to check the metadata on
        // reception of the issued credentials.

        // Truncate the current time to only include the date part, so that all issued credentials on a single
        // day have the same `nbf` and `exp` field
        let now = utc_now_truncated_to_days();
        let valid_until = now.add(credential_config.valid_days);

        let format = issuable_document.credential_kind.format;
        let (id, credential_payload) = issuable_document.into_id_and_credential_contents(now, valid_until);

        let credential = Self {
            id,
            credential_configuration_id: config_id,
            format,
            credential_payload,
        };

        Ok(credential)
    }
}

impl<K, L, S, N> Drop for Issuer<K, L, S, N> {
    fn drop(&mut self) {
        // Stop the tasks at the next .await
        for task in &self.status_list_refresh_tasks {
            task.abort();
        }
    }
}

impl<K, L, S, N> Issuer<K, L, S, N> {
    pub(crate) fn credential_configs(&self) -> &CredentialConfigurations<K, L> {
        &self.issuer_data.credential_configs
    }

    pub fn status_lists(&self) -> impl Iterator<Item = &L> {
        self.issuer_data
            .credential_configs
            .configurations()
            .map(|config| &config.status_list)
    }

    pub fn accepted_wallet_client_ids(&self) -> &HashSet<String> {
        &self.issuer_data.accepted_wallet_client_ids
    }

    pub fn issuer_identifier(&self) -> &IssuerIdentifier {
        &self.issuer_data.metadata.credential_issuer
    }

    pub fn metadata(&self) -> &IssuerMetadata {
        &self.issuer_data.metadata
    }

    pub fn type_metadata(&self, id: &CredentialConfigurationId) -> Option<TypeMetadataDocuments> {
        self.issuer_data
            .credential_configs
            .get_by_configuration_id(id)
            .and_then(|config| config.format.type_metadata())
            .map(|metadata| metadata.documents().clone().into())
    }
}

impl<K, L, S, N> Issuer<K, L, S, N>
where
    K: EcdsaKeySend,
{
    pub async fn signed_metadata<G: Generator<DateTime<Utc>>>(
        &self,
        ttl: Duration,
        time_generator: &G,
    ) -> Result<SignedJwt<SignedIssuerMetadataPayload<'_>, HeaderWithX5c>, JwtSignError> {
        let iat = time_generator.generate();
        let exp = iat + ttl;
        let payload = SignedIssuerMetadataPayload {
            metadata: Cow::Borrowed(&self.issuer_data.metadata),

            iss: None,
            sub: Cow::Borrowed(self.issuer_identifier()),
            iat: iat.into(),
            exp: Some(exp.into()),
        };
        SignedJwt::sign_with_certificate(&payload, &self.issuer_data.metadata_keypair).await
    }
}

fn credential_request_decrypter_and_public_key(encryption_key: SecretKey) -> (JweDecrypter, JwePublicKey) {
    // According to OpenID4VCI, a `credential_request_encryption` JWK published in the Issuer Metadata should always
    // contain a `kid` value. Here, we generate the `kid` for the single public key this Issuer supports by
    // hex-encoding a hash of its public key. If its configured key changes while an issuance request in progress,
    // this should lead to an error that the `kid` is incorrect, instead of the JWE library attempting decryption and
    // then reporting that this failed.
    let kid = hex::encode(sha256(&encryption_key.public_key().to_sec1_bytes()));

    // Choose `ECDH-ES` as the JWE algorithm for Credential Request encryption, both to mirror OpenID4VP where this
    // value is mandated by HAIP and because key wrapping does not provided added benefit in this scenario.
    let secret_key = JweEcdhSecretKey::new(Some(kid), encryption_key, EcdhAlgorithm::EcdhEs);

    let public_key = secret_key.to_jwe_public_key();
    let decrypter = JweDecrypter::from_ecdh_secret_key(&secret_key);

    (decrypter, public_key)
}

impl<K, L, S, N> Issuer<K, L, S, N>
where
    S: SessionStore<IssuanceData> + Sync + 'static,
    N: NonceStore + Sync + 'static,
    L: StatusListService,
{
    #[expect(clippy::too_many_arguments, reason = "Constructor")]
    pub fn new(
        issuer_identifier: IssuerIdentifier,
        metadata_keypair: KeyPair<K>,
        registration_certificate: RegistrationCertificateEnvelope,
        credential_request_encryption_key: SecretKey,
        batch_size: NonZeroU8,
        accepted_wallet_client_ids: HashSet<String>,
        credential_configs: CredentialConfigurations<K, L>,
        wp_trusted_list_anchors: TrustAnchors,
        sessions: Arc<S>,
        nonce_store: N,
    ) -> Self {
        let server_url = issuer_identifier.as_issuer_url().join_issuer_url("/issuance");
        let credential_endpoint = server_url.join_issuer_url(&format!("/{CREDENTIAL_ENDPOINT_PATH}"));
        let nonce_endpoint = server_url.join_issuer_url("/nonce");
        let type_metadata_base_url = server_url.join_issuer_url("/type_metadata");

        let (credential_request_decrypter, credential_request_public_key) =
            credential_request_decrypter_and_public_key(credential_request_encryption_key);

        let metadata = IssuerMetadata::new(
            issuer_identifier,
            IssuerEndpoints::new(credential_endpoint, nonce_endpoint),
            credential_request_public_key,
            AtLeastTwoU64::try_new(batch_size.into()).ok(),
            registration_certificate,
            credential_configs.to_credential_configurations_supported(&type_metadata_base_url),
        );

        let issuer_data = IssuerData {
            credential_configs,
            credential_request_decrypter,
            batch_size,
            authorization_code_grant: false,
            pre_authorized_code_grant: false,
            accepted_wallet_client_ids,
            server_url: server_url.into_inner(),
            metadata,
            metadata_keypair,
            wp_trusted_list_anchors,
        };

        let nonce_store = Arc::new(nonce_store);

        let status_list_refresh_tasks = issuer_data
            .credential_configs
            .configurations()
            .map(|config| config.status_list.start_refresh_job())
            .collect();

        Self {
            issuer_data,
            sessions,
            nonce_store,
            status_list_refresh_tasks,
        }
    }
}

impl<K, L, S, N> PeriodicCleanup for Issuer<K, L, S, N>
where
    K: Send + Sync,
    L: Send + Sync,
    S: SessionStore<IssuanceData> + Send + Sync,
    N: NonceStore + Send + Sync,
{
    /// Removes expired sessions and nonces.
    ///
    /// Scheduled by the server via [`start_cleanup_task`](crate::cleanup::start_cleanup_task).
    async fn cleanup(&self) {
        let _ = join!(
            log_cleanup_error("session", self.sessions.cleanup()),
            log_cleanup_error("nonce", self.nonce_store.remove_expired_nonces()),
        );
    }
}

fn logged_issuance_result<T, E: std::error::Error>(result: Result<T, E>) -> Result<T, E> {
    result
        .inspect(|_| info!("Issuance success"))
        .inspect_err(|error| info!("Issuance error: {error}"))
}

impl<K, L, S, N> Issuer<K, L, S, N> {
    /// Process each [`IssuableDocument`] in a collection by finding the corresponding [`CredentialConfiguration`],
    /// validating it against that configuration's metadata and returning it along with the
    /// [`CredentialConfigurationId`]. This is called both for Pre-Authorized sessions (by
    /// `PreAuthorizingIssuer::new_session()`) and Authorization Code sessions (by
    /// `AuthorizingIssuer::complete_authorization()`).
    pub(crate) fn validate_issuable_documents(
        &self,
        issuable_documents: VecNonEmpty<IssuableDocument>,
    ) -> Result<VecNonEmpty<(CredentialConfigurationId, IssuableDocument)>, IssuableDocumentError> {
        issuable_documents
            .into_nonempty_iter()
            .map(|document| {
                let (credential_config_id, credential_config) = self
                    .issuer_data
                    .credential_configs
                    .get_by_credential_kind(&document.credential_kind)
                    .ok_or_else(|| IssuableDocumentError::CredentialTypeNotOffered(document.credential_kind.clone()))?;

                document
                    .validate_with_metadata(&credential_config.format)
                    .map_err(IssuableDocumentError::AttributesError)?;

                Ok((credential_config_id.clone(), document))
            })
            .collect()
    }
}

impl<K, L, S, N> Issuer<K, L, S, N>
where
    S: SessionStore<IssuanceData>,
{
    /// Persist a new session that is in the initial [`AuthCodeIssued`] state. This is called both for Pre-Authorized
    /// sessions (by `PreAuthorizingIssuer::new_session()`) and Authorization Code sessions (by
    /// `AuthorizingIssuer::complete_authorization()`).
    pub(crate) async fn write_auth_code_issued_session(
        &self,
        auth_code_issued: AuthCodeIssued,
    ) -> Result<SessionToken, SessionStoreError> {
        let token = SessionToken::new_random();
        let session = SessionState::new(token.clone(), IssuanceData::AuthCodeIssued(Box::new(auth_code_issued)));

        self.sessions.write(session, true).await?;

        Ok(token)
    }

    pub(crate) async fn get_session<T>(&self, code: AuthorizationCode) -> Result<Session<T>, IssuanceError>
    where
        T: IssuanceState,
        SessionState<IssuanceData>: TryInto<Session<T>, Error = IssuanceError>,
    {
        self.sessions
            .get(&code.clone().into())
            .await
            .map_err(IssuanceError::SessionStore)?
            .ok_or(IssuanceError::UnknownSession(code))?
            .try_into()
    }
}

impl<K, L, S, N> Issuer<K, L, S, N>
where
    N: NonceStore,
{
    pub async fn generate_nonce(&self) -> Result<Nonce, NonceStoreError<N::Error>> {
        let nonce = Nonce::new_random();

        self.nonce_store.store_nonce(proof_nonce_storage_key(&nonce)).await?;

        Ok(nonce)
    }

    pub async fn generate_dpop_nonce(&self) -> Result<DpopNonce, NonceStoreError<N::Error>> {
        let nonce = DpopNonce::new_random();
        self.nonce_store.store_nonce(dpop_nonce_storage_key(&nonce)).await?;

        Ok(nonce)
    }
}

/// Credential proof nonces (`c_nonce`) and WIA client attestation challenges share the `proof:` storage prefix.
/// DPoP nonces use the separate `dpop:` prefix.
fn proof_nonce_storage_key(nonce: &Nonce) -> Nonce {
    format!("proof:{nonce}").into()
}

fn dpop_nonce_storage_key(nonce: &DpopNonce) -> Nonce {
    format!("dpop:{nonce}").into()
}

impl<K, L, S, N> Issuer<K, L, S, N> {
    /// Announce support for the Authorization Code grant in the OAuth metadata, along with the endpoints of the
    /// Authorization Phase. This is called by
    /// [`AuthorizingIssuer::new`](crate::authorizing_issuer::AuthorizingIssuer::new), which handles that grant.
    pub(crate) fn enable_authorization_code_grant(&mut self) {
        self.issuer_data.authorization_code_grant = true;
    }

    /// Announce support for the Pre-Authorized Code grant in the OAuth metadata. This is called by
    /// [`PreAuthorizingIssuer::new`](crate::pre_authorizing_issuer::PreAuthorizingIssuer::new), which handles that
    /// grant.
    pub(crate) fn enable_pre_authorized_code_grant(&mut self) {
        self.issuer_data.pre_authorized_code_grant = true;
    }

    pub fn oauth_metadata(&self) -> IssuerAuthorizationServerMetadata {
        let issuer_url = self.issuer_data.metadata.credential_issuer.as_base_url();
        let authorization_code_grant = self.issuer_data.authorization_code_grant;

        let grant_types_supported = [
            (authorization_code_grant, GrantType::AuthorizationCode),
            (self.issuer_data.pre_authorized_code_grant, GrantType::PreAuthorizedCode),
        ]
        .into_iter()
        .filter_map(|(enabled, grant_type)| enabled.then_some(grant_type))
        .collect();

        IssuerAuthorizationServerMetadata {
            oauth_metadata: AuthorizationServerMetadata {
                authorization_endpoint: authorization_code_grant.then(|| issuer_url.join("/issuance/authorize")),
                response_types_supported: authorization_code_grant
                    .then(|| ResponseType::Code.to_string())
                    .into_iter()
                    .collect(),
                grant_types_supported,
                token_endpoint_auth_methods_supported: Some(IndexSet::from([WIA_CLIENT_AUTH_METHOD.to_string()])),
                ..AuthorizationServerMetadata::new(
                    self.issuer_data.metadata.credential_issuer.clone(),
                    issuer_url.join("issuance/token"),
                )
            },
            par_metadata_extension: ParMetadataExtension {
                pushed_authorization_request_endpoint: authorization_code_grant
                    .then(|| issuer_url.join("/issuance/par")),
                require_pushed_authorization_requests: authorization_code_grant,
            },
            client_attestation_metadata_extension: ClientAttestationMetadataExtension {
                challenge_endpoint: Some(issuer_url.join("/issuance/client_auth_challenge")),
                client_attestation_signing_alg_values_supported: Some(IndexSet::from([JwsAlgorithm::Known(
                    jwt::Algorithm::ES256,
                )])),
                client_attestation_pop_signing_alg_values_supported: Some(IndexSet::from([JwsAlgorithm::Known(
                    jwt::Algorithm::ES256,
                )])),
            },
        }
    }
}

impl<K, L, S, N> Issuer<K, L, S, N>
where
    K: EcdsaKey,
    S: SessionStore<IssuanceData>,
    N: NonceStore,
{
    /// Process a token request. The session must already exist, populated by a flow-specific provisioner: either via
    /// `PreAuthorizingIssuer::new_session()` for the pre-authorized-code flow, or via
    /// [`AuthorizingIssuer::complete_authorization`] for the authorization-code flow (wallet PKCE is then verified by
    /// the `openid4vc` layer at `/token`).
    pub async fn process_token_request(
        &self,
        token_request: VciTokenRequest,
        dpop: Dpop,
        wia_disclosure: WiaDisclosure,
    ) -> Result<VciTokenResponse, TokenRequestError> {
        let code = token_request.code().clone();

        let session = self
            .get_session::<AuthCodeIssued>(code)
            .await
            .map_err(TokenRequestError::IssuanceError)?;

        let result = session
            .process_token_request(
                &token_request,
                dpop,
                &wia_disclosure,
                &self.issuer_data.server_url,
                &self.issuer_data,
                self.nonce_store.as_ref(),
            )
            .await;

        let (response, next) = match result {
            Ok((response, next)) => (Ok(response), next.into()),
            Err(boxed) => {
                let (err, next) = *boxed;
                (Err(err), next.into())
            }
        };

        // Write the resulting session state back to storage. Note that this does not check if the session state has
        // changed since it was read from storage, so there is a possibility of a race condition between this instance
        // and any other, where the last write wins. As the Issuer is currently not production-grade, we deem this an
        // acceptable flaw.
        self.sessions
            .write(next, false)
            .await
            .map_err(|e| TokenRequestError::IssuanceError(IssuanceError::SessionStore(e)))?;

        response
    }
}

impl<K, L, S, N> Issuer<K, L, S, N>
where
    K: EcdsaKey,
    L: StatusListService,
    S: SessionStore<IssuanceData>,
    N: NonceStore,
{
    pub async fn process_credential_request<G>(
        &self,
        access_token: &AccessToken,
        dpop: Dpop,
        credential_request_jwe: &str,
        time: &G,
    ) -> Result<String, CredentialRequestError>
    where
        G: Generator<DateTime<Utc>>,
    {
        let code = access_token.code().ok_or(CredentialRequestError::MalformedToken)?;
        let session = self
            .get_session::<AccessTokenIssued>(code)
            .await
            .map_err(CredentialRequestError::IssuanceError)?;

        let response_result = session
            .process_credential_request(
                credential_request_jwe,
                access_token,
                dpop,
                &self.issuer_data,
                self.nonce_store.as_ref(),
                time,
            )
            .await;

        // Note that as of now, a successful Credential Request does not advance the session state machine, meaning that
        // a wallet could in theory request the same credential multiple times. In practice however, any subsequent
        // request will fail, as the issuer tries to create status claims with the same batch_id, which will fail on a
        // uniqueness constraint in the database.
        //
        // For a production-grade issuer, a proper check should be performed earlier, where a wallet can only request
        // each offered credential once in a single session. Then, once the last credential has been issued, the
        // session should move to the "Done" state. This would involve persisting which credentials have been issued in
        // a session within its state. However, since it is allowed and even desirable for a wallet to send multiple
        // Credential Requests in parallel and because the state is written as a JSON blob that is opaque to PostgreSQL,
        // this would require some sort of locking mechanism to guarantee atomicity of the state. For now, because of
        // the complexity this entails, this non-trival functionality is beyond what is needed from the issuer
        // implementation.
        //
        // Instead, we rely on detecting the uniqueness constraint violation of the status claims batch_id and return a
        // specific error based on that.

        logged_issuance_result(response_result)
    }
}

impl<K, L, S, N> Issuer<K, L, S, N>
where
    N: NonceStore,
{
    pub(super) async fn verify_wia(
        &self,
        wia_disclosure: &WiaDisclosure,
        client_id: Option<&str>,
    ) -> Result<(), WiaError> {
        verify_wia_and_consume_nonce(&self.issuer_data, self.nonce_store.as_ref(), wia_disclosure, client_id)
            .await
            .map(|_| ())
    }
}

/// Verify the WIA (and its PoP), then check that the challenge it carries is a nonce that this issuer
/// generated and that has not been used before, consuming it from `nonce_store` in the process.
async fn verify_wia_and_consume_nonce<K, L>(
    issuer_data: &IssuerData<K, L>,
    nonce_store: &impl NonceStore,
    wia_disclosure: &WiaDisclosure,
    client_id: Option<&str>,
) -> Result<WiaClaims, WiaError> {
    let (wia_claims, nonce) = issuer_data
        .verify_wia(wia_disclosure, client_id)
        .map_err(WiaError::Verification)?;

    let nonce = proof_nonce_storage_key(nonce.as_ref().ok_or(WiaError::MissingChallenge)?);
    let nonce_status = nonce_store
        .check_nonce_status_and_remove([&nonce])
        .await
        .map_err(|error| WiaError::ChallengeStore(error.into()))?;

    if !matches!(nonce_status, NonceStatus::AllValid) {
        return Err(WiaError::InvalidChallenge);
    }

    Ok(wia_claims)
}

impl TryFrom<SessionState<IssuanceData>> for Session<AuthCodeIssued> {
    type Error = IssuanceError;

    fn try_from(value: SessionState<IssuanceData>) -> Result<Self, Self::Error> {
        let IssuanceData::AuthCodeIssued(session_data) = value.data else {
            return Err(IssuanceError::UnexpectedState);
        };
        Ok(Session::<AuthCodeIssued> {
            state: SessionState {
                data: *session_data,
                token: value.token,
                last_active: value.last_active,
            },
        })
    }
}

fn utc_now_truncated_to_days() -> DateTime<Utc> {
    Utc::now()
        .duration_trunc(chrono::Duration::days(1))
        .expect("should never exceed Unix time bounds")
}

/// The session that should be persisted when an error occurs while processing a received Token Request. If the Token
/// Request can be retried, this should be `Session<AuthCodeIssued>`. If not, `Session<Done>` should be persisted.
#[derive(Debug)]
enum ProcessTokenRequestErrorSession {
    Retryable(Session<AuthCodeIssued>),
    NonRetryable(Session<Done>),
}

impl ProcessTokenRequestErrorSession {
    /// Construct a [`ProcessTokenRequestErrorSession`] based on whether the error that occurred within an
    /// [`AuthCodeIssued`] is retryable. Only a Transaction Code mismatch is retryable (that is unless the maximum
    /// number of attempts has been reached). A missing or unexpected code is considered an error on the Wallet's part
    /// and terminates the session.
    ///
    /// A retryable error will also cause the `last_active` timestamp on the session to be updated, which would normally
    /// occur automatically when the state transitions.
    fn new(mut session: Session<AuthCodeIssued>, error: &TokenRequestError) -> Self {
        if error.can_retry() {
            session.state.last_active = Utc::now();

            // Update the failed attempt count when the grant is Pre-Authorized, the received `tx_code` was incorrect
            // and the user can retry sending another `tx_code` in the Token Request.
            if let Grant::PreAuthorizedCode(Some(tx_code_state)) = &mut session.state.data.grant
                && matches!(error, TokenRequestError::TransactionCodeMismatch { .. })
            {
                tx_code_state.failed_attempt_count += 1;
            }

            ProcessTokenRequestErrorSession::Retryable(session)
        } else {
            ProcessTokenRequestErrorSession::NonRetryable(session.transition_fail(error))
        }
    }
}

impl From<ProcessTokenRequestErrorSession> for SessionState<IssuanceData> {
    fn from(value: ProcessTokenRequestErrorSession) -> Self {
        match value {
            ProcessTokenRequestErrorSession::Retryable(auth_code_issued) => SessionState {
                data: IssuanceData::AuthCodeIssued(Box::new(auth_code_issued.state.data)),
                token: auth_code_issued.state.token,
                last_active: auth_code_issued.state.last_active,
            },
            ProcessTokenRequestErrorSession::NonRetryable(done) => done.into(),
        }
    }
}

/// Outcome of [`Session<AuthCodeIssued>::process_token_request`]: either the Access Token response paired with the
/// `AccessTokenIssued` session, or the error paired with the session state that should be persisted instead in the form
/// of [`ProcessTokenRequestErrorSession`].
type ProcessTokenRequest =
    Result<(VciTokenResponse, Session<AccessTokenIssued>), Box<(TokenRequestError, ProcessTokenRequestErrorSession)>>;

impl Grant {
    /// Verify that the `grant_type` of the token request matches the grant captured for this session.
    fn verify_grant_type(&self, token_request: &VciTokenRequest) -> Result<(), TokenRequestError> {
        match (self, &token_request.oauth_request.grant_type) {
            (Grant::PreAuthorizedCode(_), TokenRequestGrantType::PreAuthorizedCode { .. }) => Ok(()),
            (Grant::AuthorizationCode(_), TokenRequestGrantType::AuthorizationCode { .. }) => Ok(()),
            _ => Err(TokenRequestError::UnexpectedGrantType {
                expected: self.to_string(),
                actual: token_request.oauth_request.grant_type.to_string(),
            }),
        }
    }

    /// Verify the wallet's PKCE `code_verifier` (RFC 7636). `PreAuthorizedCode` carries no PKCE and
    /// passes unconditionally; `AuthorizationCode` requires a `code_verifier` whose S256 challenge
    /// matches the one captured at `/authorize`.
    fn verify_pkce(&self, token_request: &VciTokenRequest) -> Result<(), TokenRequestError> {
        let Grant::AuthorizationCode(AuthRequestValues { code_challenge, .. }) = self else {
            // Pre-authorized-code grant: no PKCE to verify.
            return Ok(());
        };

        match token_request.oauth_request.code_verifier.as_ref() {
            None => Err(TokenRequestError::MissingCodeVerifier),
            Some(verifier) if verifier.to_challenge() == *code_challenge => Ok(()),
            Some(_) => Err(TokenRequestError::PkceVerificationFailed),
        }
    }

    /// Verify the following about the `client_id`:
    ///
    /// - In the Pre-Authorized flow, check that `client_id` is one of the allowed IDs.
    /// - In the Authorization Code flow, check that the `client_id` is exactly the same as the one provided in the
    ///   Authorization Request.
    fn verify_client_id(
        &self,
        client_id: String,
        accepted_wallet_client_ids: &HashSet<String>,
    ) -> Result<(), TokenRequestError> {
        match self {
            Grant::PreAuthorizedCode(_) => {
                if !accepted_wallet_client_ids.contains(&client_id) {
                    return Err(TokenRequestError::UnknownClient(client_id));
                }
            }
            Grant::AuthorizationCode(AuthRequestValues {
                client_id: auth_client_id,
                ..
            }) => {
                if client_id != *auth_client_id {
                    return Err(TokenRequestError::ClientIdMismatch {
                        expected: auth_client_id.clone(),
                        actual: client_id,
                    });
                }
            }
        }

        Ok(())
    }

    /// If the session is Pre-Authorized and includes a Transaction Code, verify the `tx_code` received in the Token
    /// Request against this.
    fn verify_tx_code(&self, tx_code: Option<&str>) -> Result<(), TokenRequestError> {
        match self {
            Grant::PreAuthorizedCode(None) | Grant::AuthorizationCode(_) => {
                // If we did not expect to receive a `tx_code` in the Token Request, return an error response. Note
                // that, as the grant type is checked before this method is called, the Authorization Code flow cannot
                // occur here, but is included for an exhaustive match statement.
                if tx_code.is_some() {
                    return Err(TokenRequestError::UnexpectedTransactionCode);
                }
            }
            Grant::PreAuthorizedCode(Some(tx_code_state)) => {
                let tx_code = tx_code.ok_or(TokenRequestError::MissingTransactionCode)?;

                // Note that this compares the exact received bytes in `tx_code` against the configured code and does
                // not perform any sort of Unicode normalization. It is the responsibility of the credential issuer to
                // choose a Transaction Code whose encoding is unambiguous.
                if tx_code_state.parameters.code.as_ref() != tx_code {
                    // Indicate to the Wallet that it can retry sending the transaction code only if the maximum number
                    // of attempts has not yet been reached.
                    let can_retry = tx_code_state.failed_attempt_count < TRANSACTION_CODE_MAX_ATTEMPTS - 1;

                    return Err(TokenRequestError::TransactionCodeMismatch { can_retry });
                }
            }
        };

        Ok(())
    }

    /// Verify the `scope` of the [`VciTokenRequest`], if it is present.
    fn verify_scope(&self, token_request: &VciTokenRequest) -> Result<(), TokenRequestError> {
        match self {
            Grant::AuthorizationCode(AuthRequestValues {
                scope: request_scope, ..
            }) => {
                // The client has the option of further restricting the requested scope as included in the Authorization
                // Request in the Token Request. We choose not to have the issuer support this restriction, so instead
                // we check that the scope in the Token Request is exactly the same as what was included in the
                // Authorization Request.
                if let Some(scope) = token_request.oauth_request.scope.as_ref()
                    && scope != request_scope
                {
                    return Err(TokenRequestError::ScopeMismatch {
                        expected: request_scope.clone(),
                        actual: scope.clone(),
                    });
                }
            }

            Grant::PreAuthorizedCode(_) => {
                // If the Token Request was Pre-Authorized, we choose not to support scope values at all.
                // TODO (PVW-6161): Support scope values for the Pre-Authorized Code flow.
                if let Some(scope) = token_request.oauth_request.scope.as_ref() {
                    return Err(TokenRequestError::PreAuthorizedScopeUnsupported(scope.clone()));
                }
            }
        }

        Ok(())
    }

    /// Verify the `redirect_uri` of the [`VciTokenRequest`] when in the Authorization Code flow.
    fn verify_redirect_uri(&self, token_request: &VciTokenRequest) -> Result<(), TokenRequestError> {
        if let Grant::AuthorizationCode(AuthRequestValues {
            redirect_uri: request_redirect_uri,
            ..
        }) = self
        {
            let redirect_uri = token_request
                .oauth_request
                .redirect_uri
                .as_ref()
                .ok_or(TokenRequestError::MissingRedirectUri)?;

            if redirect_uri != request_redirect_uri {
                return Err(TokenRequestError::RedirectUriMismatch {
                    expected: Box::new(request_redirect_uri.clone()),
                    actual: Box::new(redirect_uri.clone()),
                });
            }
        }

        Ok(())
    }
}

impl Session<AuthCodeIssued> {
    #[expect(
        clippy::too_many_arguments,
        reason = "passes through validate_and_build_token_response's parameters"
    )]
    async fn process_token_request<K, L>(
        self,
        token_request: &VciTokenRequest,
        dpop: Dpop,
        wia_disclosure: &WiaDisclosure,
        server_url: &BaseUrl,
        issuer_data: &IssuerData<K, L>,
        nonce_store: &impl NonceStore,
    ) -> ProcessTokenRequest {
        let result = self
            .validate_and_build_token_response(
                token_request,
                dpop,
                wia_disclosure,
                server_url,
                issuer_data,
                nonce_store,
            )
            .await;

        self.finalize_token_response(result)
    }

    #[expect(clippy::too_many_arguments, reason = "no natural grouping of these parameters")]
    async fn validate_and_build_token_response<K, L>(
        &self,
        token_request: &VciTokenRequest,
        dpop: Dpop,
        wia_disclosure: &WiaDisclosure,
        server_url: &BaseUrl,
        issuer_data: &IssuerData<K, L>,
        nonce_store: &impl NonceStore,
    ) -> Result<(VciTokenResponse, VecNonEmpty<PreparedCredential>, PublicKey), TokenRequestError> {
        let wia_claims = verify_wia_and_consume_nonce(
            issuer_data,
            nonce_store,
            wia_disclosure,
            token_request.oauth_request.client_id.as_deref(),
        )
        .await
        .map_err(TokenRequestError::Wia)?;

        let client_id = wia_claims.sub;
        let session_data = self.session_data();

        session_data.grant.verify_grant_type(token_request)?;
        session_data.grant.verify_pkce(token_request)?;
        session_data
            .grant
            .verify_client_id(client_id, &issuer_data.accepted_wallet_client_ids)?;
        session_data.grant.verify_tx_code(token_request.tx_code())?;

        if token_request.authorization_details.is_some() {
            return Err(TokenRequestError::AuthorizationDetailsUnsupported);
        }

        session_data.grant.verify_scope(token_request)?;
        session_data.grant.verify_redirect_uri(token_request)?;

        build_token_response(
            token_request.code(),
            dpop,
            server_url,
            session_data.credential_ids_and_documents.clone(),
            issuer_data,
        )
    }

    /// Apply the state transition on a `Session<AuthCodeIssued>` based on the result of
    /// [`build_token_response`]: success → `AccessTokenIssued`, failure → `Done`. The `Err`
    /// variant of the returned [`ProcessTokenRequest`] is boxed for size.
    fn finalize_token_response(
        self,
        result: Result<(VciTokenResponse, VecNonEmpty<PreparedCredential>, PublicKey), TokenRequestError>,
    ) -> ProcessTokenRequest {
        match result {
            Ok((token_response, prepared_credentials, dpop_pubkey)) => {
                let next = self.transition(AccessTokenIssued {
                    access_token: token_response.oauth_response.access_token.clone(),
                    prepared_credentials,
                    dpop_public_key: dpop_pubkey,
                });
                Ok((token_response, next))
            }
            Err(error) => {
                let next = ProcessTokenRequestErrorSession::new(self, &error);

                Err(Box::new((error, next)))
            }
        }
    }
}

/// Verify DPoP, prepare credentials from the supplied (pre-provisioned) issuables, and
/// generate a fresh access token. Shared by the pre-authorized-code and
/// authorization-code token-request paths.
fn build_token_response<K, L>(
    token_request_auth_code: &AuthorizationCode,
    dpop: Dpop,
    server_url: &BaseUrl,
    credential_ids_and_documents: VecNonEmpty<(CredentialConfigurationId, IssuableDocument)>,
    issuer_data: &IssuerData<K, L>,
) -> Result<(VciTokenResponse, VecNonEmpty<PreparedCredential>, PublicKey), TokenRequestError> {
    let dpop_public_key = dpop
        .verify(&server_url.join("token"), &Method::POST, None)
        .map_err(|err| TokenRequestError::IssuanceError(IssuanceError::DpopInvalid(err)))?;

    // The issuer has a choice here to either include `scope` values that refer to the Credential Configurations of the
    // credentials offered or include an `authorization_details` field that includes both the Credential Configuration
    // Identifiers and the individual Credential Identifiers. As the former prohibits issuance of multiple credentials
    // within the same Credential Configuration, we choose the latter.
    let authorization_details = AuthorizationDetails::from_credential_ids_and_identifiers(
        credential_ids_and_documents
            .nonempty_iter()
            .map(|(config_id, document)| (config_id, document.id.to_string().into())),
    );

    let prepared_credentials = credential_ids_and_documents
        .into_nonempty_iter()
        .map(|(config_id, document)| {
            PreparedCredential::try_new(config_id, document, issuer_data)
                .map_err(TokenRequestError::CredentialConfigNotOffered)
        })
        .collect::<Result<_, _>>()?;

    // Note that, in the Authorization Code flow, we assume that the implementer of `AuthorizationCodeFlow` provides all
    // of the credentials that are identified by the scopes that the wallet includes in the Authorization Request.
    // Therefore we do not need to include a `scope` value in the Token Response, as the scope that the wallet requested
    // is never curtailed.
    //
    // In the the Pre-Authorized Code flow we do not allow `scope` values from the wallet, so any scope restriction does
    // not apply.
    let token_response =
        VciTokenResponse::new_vci(AccessToken::new(token_request_auth_code), Some(authorization_details));

    Ok((token_response, prepared_credentials, dpop_public_key))
}

impl From<Session<AccessTokenIssued>> for SessionState<IssuanceData> {
    fn from(value: Session<AccessTokenIssued>) -> Self {
        SessionState {
            data: IssuanceData::AccessTokenIssued(Box::new(value.state.data)),
            token: value.state.token,
            last_active: value.state.last_active,
        }
    }
}

impl TryFrom<SessionState<IssuanceData>> for Session<AccessTokenIssued> {
    type Error = IssuanceError;

    fn try_from(value: SessionState<IssuanceData>) -> Result<Self, Self::Error> {
        let IssuanceData::AccessTokenIssued(session_data) = value.data else {
            return Err(IssuanceError::UnexpectedState);
        };
        Ok(Session::<AccessTokenIssued> {
            state: SessionState {
                data: *session_data,
                token: value.token,
                last_active: value.last_active,
            },
        })
    }
}

impl Session<AccessTokenIssued> {
    pub async fn check_credential_endpoint_access(
        &self,
        access_token: &AccessToken,
        dpop: Dpop,
        endpoint: &Url,
        nonce_store: &impl NonceStore,
    ) -> Result<(), CredentialRequestError> {
        let session_data = self.session_data();

        // Check authorization of the request
        if session_data.access_token != *access_token {
            return Err(CredentialRequestError::Unauthorized);
        }

        // Check that the DPoP is valid and its key matches the one from the Token Request
        let nonce = dpop
            .verify_expecting_key(
                session_data.dpop_public_key.to_owned(),
                endpoint,
                &Method::POST,
                Some(access_token),
            )
            .map_err(|err| CredentialRequestError::IssuanceError(IssuanceError::DpopInvalid(err)))?
            .into_inner()
            .ok_or(CredentialRequestError::MissingDpopNonce)?;

        // Only consume the nonce after verifying the proof and its binding to this access token. The store checks
        // expiry and removes it atomically, so concurrent requests cannot reuse the same nonce.
        let nonce_status = nonce_store
            .check_nonce_status_and_remove([&dpop_nonce_storage_key(&nonce)])
            .await
            .map_err(|error| CredentialRequestError::DpopNonceStore(Box::new(error)))?;

        if !matches!(nonce_status, NonceStatus::AllValid) {
            return Err(CredentialRequestError::IssuanceError(IssuanceError::DpopInvalid(
                DpopError::IncorrectNonce,
            )));
        }

        Ok(())
    }

    #[expect(clippy::too_many_arguments, reason = "internal method")]
    async fn process_credential_request<K, L, N, G>(
        &self,
        credential_request_jwe: &str,
        access_token: &AccessToken,
        dpop: Dpop,
        issuer_data: &IssuerData<K, L>,
        nonce_store: &N,
        time: &G,
    ) -> Result<String, CredentialRequestError>
    where
        K: EcdsaKey,
        L: StatusListService,
        N: NonceStore,
        G: Generator<DateTime<Utc>>,
    {
        // First, check that the request is authorized.
        //
        // Note that this removes the DPoP nonce used from the database, effectively invalidating it. RFC 9449 provides
        // a mechanism for supplying the Wallet with a fresh DPoP nonce once it is invalidated. Using this, it should be
        // included as a header in the HTTP response of any subsequent errors from this point onward, in case a Wallet
        // will start a new issuance attempt.
        //
        // However, since our Wallet always retrieves a fresh proof nonce from the Nonce Endpoint just before sending
        // Credential Requests, this will always be accompanied by a fresh DPoP nonce as well. The comment about the
        // proof nonce below explains the reason for the Wallet's behaviour.
        //
        // As this Issuer need not be fully spec compliant, we choose not to implement including a `DPoP-Nonce` header
        // in HTTP error responses caused by any subsequent errors.
        self.check_credential_endpoint_access(
            access_token,
            dpop,
            issuer_data.metadata.endpoints.credential_endpoint.as_url(),
            nonce_store,
        )
        .await?;

        let session_data = self.session_data();

        // Decrypt the Credential Request, which should always be encrypted as we publish `encryption_required: true` in
        // the Issuer Metadata.
        let credential_request = CredentialRequest::decrypt(
            credential_request_jwe,
            &issuer_data.credential_request_decrypter,
            // Disallow Deflate compression in order to prevent a wallet from including zip bombs in the encrypted
            // Credential Request.
            AllowedDecompression::None,
        )
        .map_err(CredentialRequestError::Decryption)?;

        // Verify the received proof of cryptographic key material and collect all of the public keys.
        //
        // As this removes the proof nonce from the database, if an error occurs after this point which causes the
        // Wallet to attempt sending another Credential Request it will first have to retrieve a new nonce from the
        // Nonce Endpoint.
        let public_keys = credential_request
            .verify(
                issuer_data.batch_size,
                &issuer_data.wp_trusted_list_anchors,
                nonce_store,
                time,
            )
            .await?;

        // Check that the Wallet requests the Credential Response to be encrypted, validate that we support the
        // requested parameters and prepare an encrypter.
        let (encrypter, encryption_algorithm) = credential_request
            .credential_response_encryption
            .ok_or(CredentialRequestError::ResponseEncryptionNotRequested)?
            .into_response_encrypter_and_algorithm()?;

        // Find the credential on offer in the session, based on the identifier in the request.
        let credential = match credential_request.identifier {
            CredentialRequestIdentifier::CredentialIdentifier(credential_id) => {
                // Convert the received ID to a UUID in order to find the matching credential. If this fails, the ID
                // will never match any of the to be issued credentials.
                Uuid::parse_str(credential_id.as_ref())
                    .ok()
                    .and_then(|id| {
                        session_data
                            .prepared_credentials
                            .iter()
                            .find(|credential| credential.id == id)
                    })
                    .ok_or(CredentialRequestError::UnknownCredentialIdentifier(credential_id))?
            }
            CredentialRequestIdentifier::CredentialConfigurationId(_) => {
                // As the issuer always sends a Token Response containing `authorization_details`, the wallet must
                // respond with `credential_identifier` in its Credential Request. Use of `credential_configuration_id`
                // is therefore not allowed.
                return Err(CredentialRequestError::CredentialConfigurationIdNotAllowed);
            }
        };

        // Look up the Credential Configuration that the to be issued credential belongs to.
        let credential_config = issuer_data
            .get_credential_config_for_prepared_credential(credential)
            .ok_or_else(|| {
                CredentialRequestError::MissingCredentialConfiguration(credential.credential_configuration_id.clone())
            })?;

        // Issue the same number of credentials as the amount of received holder public keys.
        let credentials = Credentials::sign_batch(
            credential.id,
            credential.format,
            credential.credential_payload.clone(),
            utc_now_truncated_to_days(),
            public_keys.nonempty_iter().collect(),
            credential_config.format.type_metadata(),
            &credential_config.key_pair,
            &credential_config.status_list,
        )
        .await?;

        // Encrypt the Credential Response body.
        let response_jwe = CredentialResponse::new_immediate(credentials)
            .encrypt(&encrypter, encryption_algorithm)
            .map_err(CredentialRequestError::ResponseEncryption)?;

        Ok(response_jwe)
    }
}

impl From<Session<Done>> for SessionState<IssuanceData> {
    fn from(value: Session<Done>) -> Self {
        SessionState {
            data: IssuanceData::Done(value.state.data),
            token: value.state.token,
            last_active: value.state.last_active,
        }
    }
}

// Transitioning functions and helpers valid for any state
impl<T: IssuanceState> Session<T> {
    /// Transition `self` to a new state, consuming the old state, also updating the `last_active` timestamp.
    pub fn transition<NewT: IssuanceState>(self, new_state: NewT) -> Session<NewT> {
        Session {
            state: SessionState::new(self.state.token, new_state),
        }
    }

    fn transition_fail(self, error: &impl ToString) -> Session<Done> {
        self.transition(Done {
            session_result: SessionResult::Failed {
                error: error.to_string(),
            },
        })
    }

    pub fn session_data(&self) -> &T {
        &self.state.data
    }
}

impl CredentialRequest {
    async fn verify<N, G>(
        &self,
        batch_size: NonZeroU8,
        wp_trusted_list_anchors: &TrustAnchors,
        nonce_store: &N,
        time: &G,
    ) -> Result<VecNonEmptyUnique<PublicKey>, CredentialRequestError>
    where
        N: NonceStore,
        G: Generator<DateTime<Utc>>,
    {
        // The issuer requires key binding proofs, as is indicated in the Issuer Metadata.
        let key_attestation = match self.proofs.as_ref() {
            Some(CredentialRequestProofs::Attestation([key_attestation])) => key_attestation,
            Some(CredentialRequestProofs::Other(proofs)) => {
                return Err(CredentialRequestError::ProofTypeUnsupported(
                    proofs.keys().cloned().collect(),
                ));
            }
            None => {
                return Err(CredentialRequestError::MissingCredentialRequestProof);
            }
        };

        // Verify that the Key Attestation JWT is valid, the public keys are distinct and the attack potential
        // resistance is sufficient.
        //
        // NB: We intentionally choose to ignore and not validate both the `status` and `key_storage_status` claims
        //     here. This Issuer implementation does not need to be to be fully compliant and implementing such a check
        //     would involve fetching the Status Lists regularly to evaluate if the key attestation or key storage
        //     respectively has been revoked in the intervening time.
        let KeyAttestationVerificationResult {
            attested_keys, nonce, ..
        } = key_attestation
            .verify(wp_trusted_list_anchors, time)
            .map_err(CredentialRequestError::InvalidAttestationProof)?;

        // As this issuer offers a nonce endpoint, use of the nonce in the proof payload is mandatory.
        let nonce = nonce.ok_or(CredentialRequestError::MissingProofNonce)?;

        // Verify that the used nonce is valid. Note that this consumes the nonce.
        let nonce_status = nonce_store
            .check_nonce_status_and_remove([&proof_nonce_storage_key(&nonce)])
            .await
            .map_err(|error| CredentialRequestError::ProofNonceStore(Box::new(error)))?;

        if !matches!(nonce_status, NonceStatus::AllValid) {
            return Err(CredentialRequestError::InvalidNonce);
        }

        // If the holder povided more attested keys than the `batch_size` indicated in the Issuer Metadata, it is
        // requesting more credentials than the issuer allows, so return an error.
        if attested_keys.len() > batch_size.into() {
            return Err(CredentialRequestError::TooManyCopiesRequested(attested_keys.len()));
        }

        Ok(attested_keys)
    }
}

impl CredentialResponseEncryption {
    /// Convert the received [`CredentialResponseEncryption`] into a single [`JweEncrypter`] and [`EncryptionAlgorithm`]
    /// with which to encrypt the Credential Response while checking if the Issuer supports the requested parameters.
    fn into_response_encrypter_and_algorithm(
        self,
    ) -> Result<(JweEncrypter, EncryptionAlgorithm), CredentialRequestError> {
        let public_key = JwePublicKey::try_from_jwk(&self.jwk).map_err(CredentialRequestError::ResponseJwkPublicKey)?;

        let encryption_algorithm = match self.enc {
            JweEncryptionAlgorithm::Known(encryption_algorithm) => encryption_algorithm,
            JweEncryptionAlgorithm::Unknown(encryption_algorithm) => {
                return Err(CredentialRequestError::ResponseEncryptionAlgorithmUnsupported(
                    encryption_algorithm,
                ));
            }
        };

        if let Some(compression_algorithm) = self.zip {
            return Err(CredentialRequestError::ResponseEncryptionCompressionUnsupported(
                compression_algorithm.to_string(),
            ));
        }

        Ok((JweEncrypter::from(public_key), encryption_algorithm))
    }
}

impl Credentials {
    /// Sign a batch of credentials by constructing a `CredentialPayload` from a `CredentialContents` and signing N
    /// copies in the requested format, where N is based on the number of provided holder public keys. This also
    /// includes obtaining N status claims for the batch as a whole.
    #[expect(clippy::too_many_arguments, reason = "Internal constructor")]
    async fn sign_batch<K, L>(
        batch_id: Uuid,
        format: Format,
        credential_contents: CredentialContents,
        issued_at: DateTime<Utc>,
        holder_public_keys: VecNonEmpty<&PublicKey>,
        type_metadata: Option<&CredentialConfigurationTypeMetadata>,
        key_pair: &KeyPair<K>,
        status_list: &L,
    ) -> Result<Self, CredentialRequestError>
    where
        K: EcdsaKey,
        L: StatusListService,
    {
        let copy_count = holder_public_keys.len();

        // Type Metadata describes an SD-JWT; an mdoc is described by its Credential Metadata and therefore carries no
        // integrity digest for a Type Metadata document.
        let metadata_integrity = matches!(format, Format::SdJwt)
            .then(|| type_metadata.map(|metadata| metadata.first_document_integrity().clone()))
            .flatten();

        // Obtain a status claim for each holder public key, i.e. for each credential copy.
        let status_claims = status_list
            .obtain_status_claims(batch_id, credential_contents.expires, copy_count)
            .await
            .map_err(|error| match error {
                // Identify the claims batch_id already existing in the database as a separate error, as this is the
                // error that will occur if a wallet sends a Credential Request for the same credential multiple times.
                // This particular error will then result in a 400 HTTP status code and a "credential_request_denied"
                // error code, instead of a 500 error.
                ObtainClaimError::BatchIdExists(id) => CredentialRequestError::StatusClaimBatchIdExists(id),
                ObtainClaimError::InternalError(error) => CredentialRequestError::ObtainStatusClaim(Box::new(error)),
            })?;

        if status_claims.len() != copy_count {
            return Err(CredentialRequestError::IncorrectNumberOfStatusClaims {
                expected: copy_count,
                received: status_claims.len(),
            });
        }

        // Clone a `CredentialPayload` for each holder public key, i.e. for each credential copy.
        let payloads = holder_public_keys
            .into_nonempty_iter()
            .zip(utils::vec_at_least::repeat_n(
                (credential_contents, metadata_integrity),
                copy_count,
            ))
            .zip(status_claims)
            .map(
                |((public_key, (credential_contents, metadata_integrity)), status_claim)| {
                    let StatusClaim::StatusList(status_claim) = status_claim;
                    CredentialPayload::from_contents(
                        credential_contents,
                        issued_at,
                        public_key,
                        metadata_integrity,
                        Some(status_claim),
                    )
                    .map_err(CredentialRequestError::JwkConversion)
                },
            )
            .collect::<Result<VecNonEmpty<_>, _>>()?;

        // Convert all of these `CredentialPayload` values into actual credentials by signing them.
        let credentials = match format {
            Format::MsoMdoc => {
                let mdoc_credentials =
                    try_join_all(payloads.into_iter().map(|credential_payload| {
                        MdocCredential::from_credential_payload(credential_payload, key_pair)
                    }))
                    .await
                    .map_err(CredentialRequestError::MdocConversion)?
                    .try_into()
                    .expect("source iterator is non-empty");

                Self::MsoMdoc(mdoc_credentials)
            }
            Format::SdJwt => {
                let type_metadata = type_metadata.map(CredentialConfigurationTypeMetadata::normalized);

                let sd_jwt_credentials = try_join_all(payloads.into_iter().map(|credential_payload| {
                    SdJwtCredential::from_credential_payload(credential_payload, key_pair, type_metadata)
                }))
                .await
                .map_err(CredentialRequestError::SdJwtConversion)?
                .try_into()
                .expect("source iterator is non-empty");

                Self::SdJwt(sd_jwt_credentials)
            }
        };

        Ok(credentials)
    }
}

impl MdocCredential {
    async fn from_credential_payload<K>(
        credential_payload: CredentialPayload,
        key_pair: &KeyPair<K>,
    ) -> Result<Self, CredentialPayloadIntoSignedMdocError>
    where
        K: EcdsaKey,
    {
        let (issuer_signed, _mso) = credential_payload.into_signed_mdoc(key_pair).await?;

        Ok(Self {
            credential: issuer_signed,
        })
    }
}

impl SdJwtCredential {
    async fn from_credential_payload<K>(
        credential_payload: CredentialPayload,
        key_pair: &KeyPair<K>,
        type_metadata: Option<&NormalizedTypeMetadata>,
    ) -> Result<Self, CredentialPayloadIntoSignedSdJwtError>
    where
        K: EcdsaKey,
    {
        let sd_jwt = credential_payload.into_signed_sd_jwt(type_metadata, key_pair).await?;

        Ok(Self {
            credential: sd_jwt.into_unverified(),
        })
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;
    use std::num::NonZeroUsize;
    use std::sync::Arc;

    use attestation_types::status_claim::StatusClaim;
    use base64::prelude::*;
    use chrono::Timelike;
    use crypto::server_keys::generate::Ca;
    use crypto::trust_anchor::TrustAnchors;
    use crypto::utils::random_string;
    use derive_more::Debug;
    use futures::FutureExt;
    use jwe::algorithm::CompressionAlgorithm;
    use jwe::algorithm::EncryptionAlgorithm;
    use jwe::encryption::JweEncrypter;
    use jwe::error::JweDecryptionError;
    use jwe::error::JwkError;
    use jwk_simple::Key;
    use jwk_simple::KeyUse;
    use mdoc::MdocStatus;
    use mdoc::verifier::IssuerSignedVerificationResult;
    use mdoc::verifier::SUPPORTED_ISSUER_ALGORITHMS as MDOC_SUPPORTED_ISSUER_ALGORITHMS;
    use mdoc::verifier::ValidityRequirement;
    use oauth::dpop::Dpop;
    use oauth::errors::ErrorResponse;
    use oauth::errors::ErrorWithCode;
    use oauth::errors::RemoteErrorCode;
    use oauth::issuer_identifier::IssuerIdentifier;
    use oauth::metadata::oauth_metadata::GrantType;
    use oauth::token::AccessToken;
    use p256::ecdsa::SigningKey;
    use p256::ecdsa::VerifyingKey;
    use p256::elliptic_curve::Generate;
    use rstest::rstest;
    use sd_jwt::sd_jwt::ALLOWED_ALGORITHMS as SD_JWT_ALLOWED_ALGORITHMS;
    use sd_jwt_vc_metadata::TypeMetadataDocuments;
    use serde_json::json;
    use thiserror::Error;
    use tracing_test::traced_test;
    use url::Url;
    use utils::generator::mock::MockTimeGenerator;
    use utils::vec_nonempty;
    use wscd::mock_remote::IssuanceMockRemoteWscd;
    use wscd::wia::WiaClient;
    use wscd::wia::mock::MockWiaClient;

    use super::*;
    use crate::cleanup::CLEANUP_INTERVAL;
    use crate::cleanup::start_cleanup_task;
    use crate::client_auth::ClientAttestationChallengeMechanism;
    use crate::credential::CredentialResponseBody;
    use crate::credential_configurations::CredentialConfigurationFormat;
    use crate::credential_offer::CredentialOfferContainer;
    use crate::errors::CredentialErrorCode;
    use crate::errors::VciTokenErrorCode;
    use crate::issuable_document::IssuableDocument;
    use crate::metadata::issuer_metadata::CredentialMetadata;
    use crate::metadata::issuer_metadata::IssuerInfo;
    use crate::nonce::memory_store::MemoryNonceStore;
    use crate::nonce::response::NonceResponse;
    use crate::pre_authorizing_issuer::CredentialOfferType;
    use crate::pre_authorizing_issuer::PreAuthorizingIssuer;
    use crate::server_state::MemorySessionStore;
    use crate::server_state::test::memory_session_store_with_mock_time;
    use crate::server_state::test::test_memory_store_with_cleanup_task;
    use crate::test::MOCK_ATTESTATION_TYPES;
    use crate::test::MOCK_ATTRS;
    use crate::test::MockIssuer;
    use crate::test::MockPreAuthorizingIssuer;
    use crate::test::mock_issuable_document_with_attrs;
    use crate::test::mock_issuable_documents;
    use crate::test::mock_type_metadata;
    use crate::test::setup_mock_issuer;
    use crate::test::setup_mock_issuer_with_metadata;
    use crate::token::VciTokenRequest;
    use crate::token::VciTokenResponse;
    use crate::wallet_issuance::AcceptIssuanceTrustAnchors;
    use crate::wallet_issuance::Attempt;
    use crate::wallet_issuance::IssuanceSession;
    use crate::wallet_issuance::IssuerAlgorithms;
    use crate::wallet_issuance::WalletIssuanceError;
    use crate::wallet_issuance::authorization::AuthorizationServerResponse;
    use crate::wallet_issuance::dpop::DpopState;
    use crate::wallet_issuance::issuance_session::CredentialRequestBody;
    use crate::wallet_issuance::issuance_session::HttpIssuanceSession;
    use crate::wallet_issuance::issuance_session::VcMessageClient;
    use crate::wallet_issuance::issuer_registration::IssuerRegistration;

    #[rstest]
    #[case::none(false, false, vec![])]
    #[case::authorization_code(true, false, vec![GrantType::AuthorizationCode])]
    #[case::pre_authorized_code(false, true, vec![GrantType::PreAuthorizedCode])]
    #[case::both(true, true, vec![GrantType::AuthorizationCode, GrantType::PreAuthorizedCode])]
    #[tokio::test]
    async fn test_oauth_metadata_grant_types_supported(
        #[case] authorization_code_grant: bool,
        #[case] pre_authorized_code_grant: bool,
        #[case] expected_grant_types: Vec<GrantType>,
    ) {
        let (mut issuer, _, _, _, _) = setup_mock_issuer(
            "https://example.com/".parse().unwrap(),
            MOCK_ATTESTATION_TYPES.len().try_into().unwrap(),
            Arc::new(MemorySessionStore::default()),
        );

        if authorization_code_grant {
            issuer.enable_authorization_code_grant();
        }
        if pre_authorized_code_grant {
            issuer.enable_pre_authorized_code_grant();
        }

        assert_eq!(
            issuer.oauth_metadata().oauth_metadata.grant_types_supported,
            expected_grant_types
        );
    }

    #[rstest]
    #[tokio::test]
    async fn test_oauth_metadata_authorization_phase_endpoints(#[values(true, false)] authorization_code_grant: bool) {
        let (mut issuer, _, _, _, _) = setup_mock_issuer(
            "https://example.com/".parse().unwrap(),
            NonZeroUsize::MIN,
            Arc::new(MemorySessionStore::default()),
        );

        // Enable either the Authorization Code grant or only the Pre-Authorized Code grant.
        if authorization_code_grant {
            issuer.enable_authorization_code_grant();
        } else {
            issuer.enable_pre_authorized_code_grant();
        }

        // The PAR and authorize endpoints and the `code` response type should only be announced when the
        // Authorization Code grant is enabled.
        let metadata = issuer.oauth_metadata();

        assert_eq!(
            metadata.oauth_metadata.response_types_supported,
            authorization_code_grant
                .then(|| "code".to_string())
                .into_iter()
                .collect::<IndexSet<_>>()
        );
        assert_eq!(
            metadata.oauth_metadata.authorization_endpoint,
            authorization_code_grant.then(|| "https://example.com/issuance/authorize".parse().unwrap())
        );
        assert_eq!(
            metadata.par_metadata_extension.pushed_authorization_request_endpoint,
            authorization_code_grant.then(|| "https://example.com/issuance/par".parse().unwrap())
        );
        assert_eq!(
            metadata.par_metadata_extension.require_pushed_authorization_requests,
            authorization_code_grant
        );
    }

    #[tokio::test]
    async fn test_validate_issuable_documents_sd_jwt_described_by_credential_metadata() {
        let attestation_type = MOCK_ATTESTATION_TYPES[0];
        let claim_names = MOCK_ATTRS.map(|(name, _)| name);

        let (issuer, _, _, _, _) = setup_mock_issuer_with_metadata(
            "https://example.com/".parse().unwrap(),
            vec![CredentialConfigurationFormat::new_sd_jwt_credential_metadata(
                attestation_type.to_string(),
                CredentialMetadata::new_example(&claim_names),
            )],
            Arc::new(MemorySessionStore::default()),
        );

        let document = mock_issuable_document_with_attrs(Format::SdJwt, attestation_type, &MOCK_ATTRS);

        let validated = issuer
            .validate_issuable_documents(vec_nonempty![document])
            .expect("an SD-JWT described by Credential Metadata should validate against it");

        assert_eq!(validated.len().get(), 1);
    }

    #[tokio::test]
    async fn test_validate_issuable_documents_sd_jwt_credential_metadata_attribute_without_claim() {
        let attestation_type = MOCK_ATTESTATION_TYPES[0];

        let (issuer, _, _, _, _) = setup_mock_issuer_with_metadata(
            "https://example.com/".parse().unwrap(),
            vec![CredentialConfigurationFormat::new_sd_jwt_credential_metadata(
                attestation_type.to_string(),
                CredentialMetadata::new_example(&["first_name"]),
            )],
            Arc::new(MemorySessionStore::default()),
        );

        // The document also contains `family_name`, which the Credential Metadata does not describe.
        let document = mock_issuable_document_with_attrs(Format::SdJwt, attestation_type, &MOCK_ATTRS);

        let error = issuer
            .validate_issuable_documents(vec_nonempty![document])
            .expect_err("attributes not described by the Credential Metadata should not validate");

        assert_matches!(
            error,
            IssuableDocumentError::AttributesError(AttributesError::AttributesWithoutClaim(_))
        );
    }

    #[tokio::test]
    async fn test_validate_issuable_documents_sd_jwt_credential_metadata_missing_mandatory_claim() {
        let attestation_type = MOCK_ATTESTATION_TYPES[0];

        let credential_metadata = serde_json::from_value(json!({
            "claims": [
                { "path": ["first_name"] },
                { "path": ["family_name"], "mandatory": true },
            ]
        }))
        .unwrap();

        let (issuer, _, _, _, _) = setup_mock_issuer_with_metadata(
            "https://example.com/".parse().unwrap(),
            vec![CredentialConfigurationFormat::new_sd_jwt_credential_metadata(
                attestation_type.to_string(),
                credential_metadata,
            )],
            Arc::new(MemorySessionStore::default()),
        );

        // The document does not contain `family_name`, which the Credential Metadata describes as mandatory.
        let document = mock_issuable_document_with_attrs(Format::SdJwt, attestation_type, &MOCK_ATTRS[..1]);

        let error = issuer
            .validate_issuable_documents(vec_nonempty![document])
            .expect_err("a document without a mandatory claim of the Credential Metadata should not validate");

        assert_matches!(
            error,
            IssuableDocumentError::AttributesError(AttributesError::MissingMandatoryAttribute(_))
        );
    }

    #[tokio::test]
    async fn test_signed_metadata() {
        let (_, metadata) = TypeMetadataDocuments::degree_example();
        let (issuer, trust_anchors, _, _, _) = setup_mock_issuer_with_metadata(
            "https://example.com/".parse().unwrap(),
            vec![CredentialConfigurationFormat::new_sd_jwt_type_metadata(
                CredentialConfigurationTypeMetadata::try_new("com.example.degree", metadata).unwrap(),
            )],
            Arc::new(MemorySessionStore::default()),
        );

        let time_generator = MockTimeGenerator::default();
        let ttl = Duration::from_secs(300);
        let now = time_generator.generate();
        let signed_metadata = issuer.signed_metadata(ttl, &time_generator).await.unwrap();

        let payload = signed_metadata
            .into_unverified()
            .into_verified_against_trust_anchors(
                &trust_anchors,
                &time_generator,
                None,
                jwt::DEFAULT_VALIDATION.to_owned(),
            )
            .unwrap()
            .into_payload();
        assert_eq!(payload.iss, None);
        assert_eq!(payload.sub.as_ref(), &payload.metadata.credential_issuer);
        assert_eq!(payload.iat, now.into());
        assert_eq!(payload.exp, Some((now + ttl).into()));
        let issuer_info = payload.metadata.issuer_info.as_ref().unwrap();
        assert_matches!(issuer_info.as_slice(), [IssuerInfo::RegistrationCertificate { .. }]);
        assert_eq!(
            serde_json::to_value(issuer_info).unwrap(),
            serde_json::to_value(issuer.metadata().issuer_info.as_ref().unwrap()).unwrap()
        );
    }

    #[derive(Debug, Error, Clone, Eq, PartialEq)]
    #[error("MyError")]
    struct MyError;

    // Note that this needs to be async because `Issuer::try_new()` requires a tokio reactor.
    #[tokio::test]
    async fn test_prepared_credential_try_new() {
        let (_, metadata) = TypeMetadataDocuments::degree_example();
        let (issuer, _, _, _, _) = setup_mock_issuer_with_metadata(
            "https://example.com/".parse().unwrap(),
            vec![CredentialConfigurationFormat::new_sd_jwt_type_metadata(
                CredentialConfigurationTypeMetadata::try_new("com.example.degree", metadata).unwrap(),
            )],
            Arc::new(MemorySessionStore::default()),
        );

        let document = IssuableDocument::new_mock_degree("Education".to_string());

        let PreparedCredential { credential_payload, .. } = PreparedCredential::try_new(
            "com.example.degree_dc+sd-jwt".to_string().into(),
            document,
            &issuer.issuer_data,
        )
        .unwrap();

        assert_eq!(credential_payload.not_before.unwrap().as_ref().second(), 0);
        assert_eq!(credential_payload.not_before.unwrap().as_ref().minute(), 0);
        assert_eq!(credential_payload.not_before.unwrap().as_ref().hour(), 0);
        assert_eq!(credential_payload.expires.unwrap().as_ref().second(), 0);
        assert_eq!(credential_payload.expires.unwrap().as_ref().minute(), 0);
        assert_eq!(credential_payload.expires.unwrap().as_ref().hour(), 0);
    }

    #[traced_test]
    #[test]
    fn test_logged_issuance_result() {
        let mut input: Result<String, MyError>;

        assert!(!logs_contain("Issuance success"));
        input = Ok("Alright".into());
        let result = logged_issuance_result(input.clone());
        assert_eq!(result, input);
        assert!(logs_contain("Issuance success"));

        assert!(!logs_contain("Issuance error: MyError"));
        input = Err(MyError);
        let result = logged_issuance_result(input.clone());
        assert_eq!(result, input);
        assert!(logs_contain("Issuance error: MyError"));
    }

    // Error injection tests

    fn mock_authorization_code_grant() -> Grant {
        Grant::AuthorizationCode(AuthRequestValues {
            client_id: "client_id".to_string(),
            redirect_uri: "https://example.com/redirect".parse().unwrap(),
            code_challenge: "code_challenge".to_string(),
            scope: HashSet::new(),
        })
    }

    fn mock_pre_authorized_tx_code_grant(failed_attempt_count: u8) -> Grant {
        Grant::PreAuthorizedCode(Some(TransactionCodeState {
            parameters: TransactionCodeParameters::new_mock(),
            failed_attempt_count,
        }))
    }

    #[rstest]
    #[case::pre_authorized_correct_tx_code(mock_pre_authorized_tx_code_grant(0), Some("12345"), Ok(()))]
    #[case::pre_authorized_correct_tx_code_max_attempts(
        mock_pre_authorized_tx_code_grant(2),
        Some("12345"),
        Ok(())
    )]
    #[case::pre_authorized_missing_tx_code(
        mock_pre_authorized_tx_code_grant(0),
        None,
        Err(TokenRequestError::MissingTransactionCode)
    )]
    #[case::pre_authorized_tx_code_mismatch(
        mock_pre_authorized_tx_code_grant(0),
        Some("54321"),
        Err(TokenRequestError::TransactionCodeMismatch { can_retry: true })
    )]
    #[case::pre_authorized_tx_code_mismatch_max_attempts(
        mock_pre_authorized_tx_code_grant(2),
        Some("54321"),
        Err(TokenRequestError::TransactionCodeMismatch { can_retry: false })
    )]
    #[case::pre_authorized_tx_code_too_short(
        mock_pre_authorized_tx_code_grant(0),
        Some("1234"),
        Err(TokenRequestError::TransactionCodeMismatch { can_retry: true })
    )]
    #[case::pre_authorized_tx_code_too_long(
        mock_pre_authorized_tx_code_grant(0),
        Some("123456"),
        Err(TokenRequestError::TransactionCodeMismatch { can_retry: true })
    )]
    #[case::pre_authorized_no_tx_code(Grant::PreAuthorizedCode(None), None, Ok(()))]
    #[case::pre_authorized_no_tx_code_token_request_tx_code(
        Grant::PreAuthorizedCode(None),
        Some("12345"),
        Err(TokenRequestError::UnexpectedTransactionCode)
    )]
    #[case::authorization_code(mock_authorization_code_grant(), None, Ok(()))]
    #[case::authorization_code_token_request_tx_code(
        mock_authorization_code_grant(),
        Some("12345"),
        Err(TokenRequestError::UnexpectedTransactionCode)
    )]
    fn test_grant_verify_tx_code(
        #[case] grant: Grant,
        #[case] tx_code: Option<&str>,
        #[case] expected: Result<(), TokenRequestError>,
    ) {
        let result = grant.verify_tx_code(tx_code);

        assert_eq!(
            result.map_err(|error| (std::mem::discriminant(&error), error.can_retry())),
            expected.map_err(|error| (std::mem::discriminant(&error), error.can_retry()))
        );
    }

    fn setup_simple_mock_issuer() -> (MockIssuer, TrustAnchors, IssuerIdentifier, Ca) {
        let issuer_identifier: IssuerIdentifier = "https://example.com/".parse().unwrap();

        let (attestation_type, _, metadata_documents) =
            TypeMetadataDocuments::from_single_example(mock_type_metadata(MOCK_ATTESTATION_TYPES[0]));
        let attestations = vec![
            CredentialConfigurationFormat::new_mdoc(
                attestation_type.clone(),
                CredentialMetadata::new_mdoc_example(&attestation_type, &MOCK_ATTRS.map(|(name, _)| name)),
            ),
            CredentialConfigurationFormat::new_sd_jwt_type_metadata(
                CredentialConfigurationTypeMetadata::try_new(&attestation_type, metadata_documents).unwrap(),
            ),
        ];

        let (issuer, trust_anchor, wptl_ca, _, _) = setup_mock_issuer_with_metadata(
            issuer_identifier.clone(),
            attestations,
            Arc::new(MemorySessionStore::default()),
        );

        (issuer, trust_anchor, issuer_identifier, wptl_ca)
    }

    /// An implementation of [`VcMessageClient`] that dispatches messages directly to the contained
    /// issuer by function invocation, optionally allowing the caller to mess with the input to trigger
    /// certain error cases.
    ///
    /// NOTE: This bypasses HTTP transport, so the transport part of the OpenID4VCI implementation is
    /// not tested here. See `openid4vc_server/tests/issuance.rs` for full-stack integration tests.
    struct VcMessageClientStub {
        pre_authorizing_issuer: MockPreAuthorizingIssuer,

        wrong_access_token: bool,
        invalidate_dpop: bool,
        wia_override: Option<WiaDisclosure>,
    }

    impl VcMessageClientStub {
        fn new(issuer: MockIssuer) -> Self {
            Self {
                pre_authorizing_issuer: PreAuthorizingIssuer::new(issuer),
                wrong_access_token: false,
                invalidate_dpop: false,
                wia_override: None,
            }
        }

        fn issuer(&self) -> &MockIssuer {
            self.pre_authorizing_issuer.issuer()
        }

        fn access_token(&self, access_token: &AccessToken) -> AccessToken {
            if self.wrong_access_token {
                let code = &access_token.as_ref()[32..];
                AccessToken::from("0".repeat(32) + code)
            } else {
                access_token.clone()
            }
        }

        fn dpop_header(&self, dpop_header: &Dpop) -> Dpop {
            if self.invalidate_dpop {
                invalidate_jwt_str(&dpop_header.to_string()).as_str().parse().unwrap()
            } else {
                dpop_header.clone()
            }
        }
    }

    fn invalidate_jwt_str(jwt: &str) -> String {
        let new_char = if !jwt.ends_with('A') { 'A' } else { 'B' };
        jwt[..jwt.len() - 1].to_string() + &new_char.to_string()
    }

    impl VcMessageClient for VcMessageClientStub {
        async fn request_token(
            &self,
            _url: Url,
            token_request: &VciTokenRequest,
            dpop_header: &Dpop,
            wia: &WiaDisclosure,
        ) -> Result<AuthorizationServerResponse<(VciTokenResponse, Option<DpopNonce>)>, WalletIssuanceError> {
            let wia = self.wia_override.as_ref().unwrap_or(wia);
            let token_response = self
                .issuer()
                .process_token_request(token_request.clone(), dpop_header.clone(), wia.clone())
                .await
                .map_err(|error| {
                    let error_response = ErrorResponse::<VciTokenErrorCode>::from(error);

                    WalletIssuanceError::VciTokenRequest(Box::new(error_response.into()))
                })?;
            Ok(AuthorizationServerResponse::Success((token_response, None)))
        }

        async fn request_challenge(&self, _url: Url) -> Result<Nonce, WalletIssuanceError> {
            Ok(self.issuer().generate_nonce().await.unwrap())
        }

        async fn request_type_metadata(&self, url: Url) -> Result<TypeMetadataDocuments, WalletIssuanceError> {
            let id = url.path_segments().unwrap().next_back().unwrap().to_string().into();
            Ok(self.issuer().type_metadata(&id).unwrap())
        }

        async fn request_nonce(&self, _url: Url) -> Result<(NonceResponse, Option<DpopNonce>), WalletIssuanceError> {
            let c_nonce = self.issuer().generate_nonce().await.unwrap();
            let dpop_nonce = self.issuer().generate_dpop_nonce().await.unwrap();
            Ok((NonceResponse { c_nonce }, Some(dpop_nonce)))
        }

        async fn request_credential<'a>(
            &self,
            _url: Url,
            credential_request: CredentialRequestBody<'a>,
            dpop_header: &Dpop,
            access_token: &AccessToken,
        ) -> Result<Attempt<CredentialResponseBody, DpopNonce>, WalletIssuanceError> {
            let CredentialRequestBody::Encrypted(credential_request_jwe) = credential_request else {
                panic!("credential request should be encrypted");
            };

            let jwe = self
                .issuer()
                .process_credential_request(
                    &self.access_token(access_token),
                    self.dpop_header(dpop_header),
                    &credential_request_jwe,
                    &MockTimeGenerator::default(),
                )
                .await
                .map_err(|error| {
                    let error_response = ErrorResponse::<CredentialErrorCode>::from(error);

                    WalletIssuanceError::CredentialRequest(Box::new(error_response.into()))
                })?;

            Ok(Attempt::Success(CredentialResponseBody::Encrypted(jwe)))
        }
    }

    async fn start_and_accept_err(
        message_client: VcMessageClientStub,
        issuer_identifier: IssuerIdentifier,
        issuer_trust_anchors: TrustAnchors,
        wptl_ca: &Ca,
    ) -> WalletIssuanceError {
        let CredentialOfferContainer::CredentialOffer(credential_offer) = message_client
            .pre_authorizing_issuer
            .new_session(
                mock_issuable_documents(NonZeroUsize::MIN),
                CredentialOfferType::ByValue,
                None,
            )
            .await
            .unwrap()
        else {
            panic!("generated Credential Offer should be by value");
        };

        let issuer_metadata = message_client.issuer().metadata().clone();
        let oauth_metadata = IssuerAuthorizationServerMetadata::new_mock(issuer_identifier);

        let credential_configs = credential_offer
            .credential_configuration_ids
            .into_nonempty_iter()
            .map(|config_id| {
                let config = issuer_metadata
                    .credential_configurations_supported
                    .get(&config_id)
                    .unwrap()
                    .clone();

                (config_id, config)
            })
            .collect();

        let code = credential_offer
            .grants
            .unwrap()
            .pre_authorized_code
            .unwrap()
            .pre_authorized_code;
        let batch_size = issuer_metadata.batch_size().try_into().unwrap();
        let encryption_parameters = issuer_metadata.select_encryption_parameters().unwrap();
        let mut session = HttpIssuanceSession::create(
            message_client,
            credential_configs,
            issuer_metadata.credential_issuer,
            issuer_metadata.endpoints,
            IssuerRegistration::new_mock(),
            batch_size,
            encryption_parameters,
            oauth_metadata.oauth_metadata.token_endpoint,
            ClientAttestationChallengeMechanism::ChallengeEndpoint(
                oauth_metadata
                    .client_attestation_metadata_extension
                    .challenge_endpoint
                    .unwrap(),
            ),
            VciTokenRequest::new_pre_authorized(code, None),
            &MockWiaClient::from_ca(wptl_ca),
            &oauth_metadata.oauth_metadata.issuer,
            DpopState::generate(),
        )
        .await
        .unwrap();

        let wptl_ca = Ca::generate_wptl_mock_ca().unwrap();
        let wptl_trust_anchors = wptl_ca.to_trust_anchors();

        session
            .accept_issuance(
                NonZeroU8::MIN,
                AcceptIssuanceTrustAnchors::new(&issuer_trust_anchors, &wptl_trust_anchors),
                IssuerAlgorithms::all_supported(),
                &IssuanceMockRemoteWscd::new(&wptl_ca),
                &MockTimeGenerator::default(),
            )
            .await
            .unwrap_err()
    }

    /// Like [`start_and_accept_err`] but for errors that happen at token request time (inside
    /// `HttpIssuanceSession::create`). The `wia_override` on the stub is used to inject a bad WIA;
    /// the `wia_client` passed to `create` is a dummy because the stub ignores it.
    async fn start_token_request_err(
        message_client: VcMessageClientStub,
        issuer_identifier: IssuerIdentifier,
        wia_client: &impl WiaClient,
    ) -> WalletIssuanceError {
        let CredentialOfferContainer::CredentialOffer(credential_offer) = message_client
            .pre_authorizing_issuer
            .new_session(
                mock_issuable_documents(NonZeroUsize::MIN),
                CredentialOfferType::ByValue,
                None,
            )
            .await
            .unwrap()
        else {
            panic!("generated Credential Offer should be by value");
        };

        let session_token = credential_offer
            .grants
            .unwrap()
            .pre_authorized_code
            .unwrap()
            .pre_authorized_code;

        let issuer_metadata = message_client.issuer().metadata().clone();
        let oauth_metadata = IssuerAuthorizationServerMetadata::new_mock(issuer_identifier);

        let credential_configs = message_client
            .issuer()
            .credential_configs()
            .all_configuration_ids()
            .into_nonempty_iter()
            .map(|id| {
                (
                    id.clone(),
                    issuer_metadata.credential_configurations_supported[id].clone(),
                )
            })
            .collect();

        let batch_size = issuer_metadata.batch_size().try_into().unwrap();
        HttpIssuanceSession::create(
            message_client,
            credential_configs,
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
            VciTokenRequest::new_pre_authorized(session_token, None),
            wia_client,
            &oauth_metadata.oauth_metadata.issuer,
            DpopState::generate(),
        )
        .await
        .err()
        .expect("HttpIssuanceSession::create should have returned an error")
    }

    #[tokio::test]
    async fn token_request_rejects_wia_from_untrusted_issuer() {
        let (issuer, _trust_anchor, issuer_identifier, _wptl_ca) = setup_simple_mock_issuer();

        // WIA signed by a freshly generated CA that is not in the issuer's trust anchors.
        let bad_wia = MockWiaClient::new()
            .issue_wia(issuer_identifier.to_string(), None)
            .await
            .unwrap();

        let message_client = VcMessageClientStub {
            wia_override: Some(bad_wia),
            ..VcMessageClientStub::new(issuer)
        };

        let error = start_token_request_err(message_client, issuer_identifier, &MockWiaClient::new()).await;
        assert_matches!(
            error,
            WalletIssuanceError::VciTokenRequest(err)
                if matches!(err.error, RemoteErrorCode::Known(VciTokenErrorCode::InvalidClientAttestation))
        );
    }

    #[tokio::test]
    async fn token_request_rejects_wia_with_wrong_audience() {
        let (issuer, _trust_anchor, issuer_identifier, wptl_ca) = setup_simple_mock_issuer();

        // WIA signed by the trusted key pair but targeting a different audience.
        let bad_wia = MockWiaClient::from_ca(&wptl_ca)
            .issue_wia("https://wrong-issuer.example.com".to_string(), None)
            .await
            .unwrap();

        let message_client = VcMessageClientStub {
            wia_override: Some(bad_wia),
            ..VcMessageClientStub::new(issuer)
        };

        let error = start_token_request_err(message_client, issuer_identifier, &MockWiaClient::new()).await;
        assert_matches!(
            error,
            WalletIssuanceError::VciTokenRequest(err)
                if matches!(err.error, RemoteErrorCode::Known(VciTokenErrorCode::InvalidClientAttestation))
        );
    }

    #[tokio::test]
    async fn token_request_rejects_wia_with_disallowed_client_id() {
        let (issuer, _trust_anchor, issuer_identifier, wptl_ca) = setup_simple_mock_issuer();

        // WIA signed by the trusted key pair, targeting the correct audience, but with a client id that
        // is not among the issuer's accepted wallet client ids.
        let bad_wia = MockWiaClient::from_ca_with_client_id(&wptl_ca, "not-an-accepted-client".to_string())
            .issue_wia(issuer_identifier.to_string(), None)
            .await
            .unwrap();

        let message_client = VcMessageClientStub {
            wia_override: Some(bad_wia),
            ..VcMessageClientStub::new(issuer)
        };

        let error = start_token_request_err(message_client, issuer_identifier, &MockWiaClient::new()).await;
        assert_matches!(
            error,
            WalletIssuanceError::VciTokenRequest(err)
                if matches!(err.error, RemoteErrorCode::Known(VciTokenErrorCode::InvalidClientAttestation))
        );
    }

    /// Builds a [`VciTokenRequest`] for a fresh Pre-Authorized session on `Issuer`, along with a `Dpop` proof that
    /// verifies against the issuer's token endpoint.
    async fn mock_token_request_and_dpop(pre_authorizing_issuer: &MockPreAuthorizingIssuer) -> (VciTokenRequest, Dpop) {
        let code = mock_pre_authorized_session(pre_authorizing_issuer, None).await;

        mock_token_request_and_dpop_for_code(pre_authorizing_issuer, code, None)
    }

    /// Creates a fresh Pre-Authorized session on `Issuer`, optionally containing [`TransactionCodeParameters`] and
    /// returns its Pre-Authorized Code.
    async fn mock_pre_authorized_session(
        pre_authorizing_issuer: &MockPreAuthorizingIssuer,
        transaction_code_parameters: Option<TransactionCodeParameters>,
    ) -> AuthorizationCode {
        let CredentialOfferContainer::CredentialOffer(credential_offer) = pre_authorizing_issuer
            .new_session(
                mock_issuable_documents(NonZeroUsize::MIN),
                CredentialOfferType::ByValue,
                transaction_code_parameters,
            )
            .await
            .unwrap()
        else {
            panic!("generated Credential Offer should be by value");
        };

        credential_offer
            .grants
            .unwrap()
            .pre_authorized_code
            .unwrap()
            .pre_authorized_code
    }

    /// Builds a [`VciTokenRequest`] for an existing Pre-Authorized session with an optional `tx_code`, along with a
    /// fresh `Dpop` proof that verifies against the issuer's token endpoint.
    fn mock_token_request_and_dpop_for_code(
        pre_authorizing_issuer: &MockPreAuthorizingIssuer,
        code: AuthorizationCode,
        tx_code: Option<&str>,
    ) -> (VciTokenRequest, Dpop) {
        let token_request = VciTokenRequest::new_pre_authorized(code, tx_code.map(str::to_string));
        let dpop = Dpop::new(
            &SigningKey::generate(),
            pre_authorizing_issuer.issuer().issuer_data.server_url.join("token"),
            &Method::POST,
            None,
            None,
        )
        .unwrap();

        (token_request, dpop)
    }

    #[tokio::test]
    async fn token_request_accepts_valid_wia_nonce() {
        let (issuer, _trust_anchor, issuer_identifier, wptl_ca) = setup_simple_mock_issuer();
        let pre_authorizing_issuer = PreAuthorizingIssuer::new(issuer);
        let issuer = pre_authorizing_issuer.issuer();
        let (token_request, dpop) = mock_token_request_and_dpop(&pre_authorizing_issuer).await;

        let nonce = issuer.generate_nonce().await.unwrap();
        let wia = MockWiaClient::from_ca(&wptl_ca)
            .issue_wia(issuer_identifier.to_string(), Some(nonce))
            .await
            .unwrap();

        issuer.process_token_request(token_request, dpop, wia).await.unwrap();
    }

    #[tokio::test]
    async fn token_request_rejects_missing_wia_nonce() {
        let (issuer, _trust_anchor, issuer_identifier, wptl_ca) = setup_simple_mock_issuer();
        let pre_authorizing_issuer = PreAuthorizingIssuer::new(issuer);
        let issuer = pre_authorizing_issuer.issuer();
        let (token_request, dpop) = mock_token_request_and_dpop(&pre_authorizing_issuer).await;

        let wia = MockWiaClient::from_ca(&wptl_ca)
            .issue_wia(issuer_identifier.to_string(), None)
            .await
            .unwrap();

        let error = issuer
            .process_token_request(token_request, dpop, wia)
            .await
            .unwrap_err();
        assert_matches!(error, TokenRequestError::Wia(WiaError::MissingChallenge));
    }

    #[tokio::test]
    async fn token_request_rejects_unknown_wia_nonce() {
        let (issuer, _trust_anchor, issuer_identifier, wptl_ca) = setup_simple_mock_issuer();
        let pre_authorizing_issuer = PreAuthorizingIssuer::new(issuer);
        let issuer = pre_authorizing_issuer.issuer();

        let (token_request, dpop) = mock_token_request_and_dpop(&pre_authorizing_issuer).await;

        // This nonce was never issued by (and thus never stored in) the issuer.
        let wia = MockWiaClient::from_ca(&wptl_ca)
            .issue_wia(issuer_identifier.to_string(), Some(Nonce::new_random()))
            .await
            .unwrap();

        let error = issuer
            .process_token_request(token_request, dpop, wia)
            .await
            .unwrap_err();
        assert_matches!(error, TokenRequestError::Wia(WiaError::InvalidChallenge));
    }

    #[tokio::test]
    async fn token_request_rejects_replayed_wia_nonce() {
        let (issuer, _trust_anchor, issuer_identifier, wptl_ca) = setup_simple_mock_issuer();
        let pre_authorizing_issuer = PreAuthorizingIssuer::new(issuer);
        let issuer = pre_authorizing_issuer.issuer();

        let nonce = issuer.generate_nonce().await.unwrap();
        let wia = MockWiaClient::from_ca(&wptl_ca)
            .issue_wia(issuer_identifier.to_string(), Some(nonce))
            .await
            .unwrap();

        // The first request consumes the nonce.
        let (token_request, dpop) = mock_token_request_and_dpop(&pre_authorizing_issuer).await;
        issuer
            .process_token_request(token_request, dpop, wia.clone())
            .await
            .unwrap();

        // A second session replaying the same WIA (and therefore the same nonce) must be rejected.
        let (token_request, dpop) = mock_token_request_and_dpop(&pre_authorizing_issuer).await;
        let error = issuer
            .process_token_request(token_request, dpop, wia)
            .await
            .unwrap_err();
        assert_matches!(error, TokenRequestError::Wia(WiaError::InvalidChallenge));
    }

    enum ExpectedTokenRequestOutcome {
        Success,
        RetryableError {
            error: TokenRequestError,
            tx_code_attempt_count: u8,
        },
        NonRetryableError(TokenRequestError),
    }

    fn retryable_tx_code_mismatches(
        tx_code: &str,
        count: u8,
    ) -> impl Iterator<Item = (Option<&str>, ExpectedTokenRequestOutcome)> {
        (1..=count).map(move |attempt_count| {
            (
                Some(tx_code),
                ExpectedTokenRequestOutcome::RetryableError {
                    error: TokenRequestError::TransactionCodeMismatch { can_retry: true },
                    tx_code_attempt_count: attempt_count,
                },
            )
        })
    }

    #[rstest]
    #[case::ok_without_tx_code(false, vec![(None, ExpectedTokenRequestOutcome::Success)])]
    #[case::ok_correct_tx_code(true, vec![(Some("12345"), ExpectedTokenRequestOutcome::Success)])]
    #[case::error_unexpected_tx_code(
        false,
        vec![(
            Some("12345"),
            ExpectedTokenRequestOutcome::NonRetryableError(TokenRequestError::UnexpectedTransactionCode),
        )]
    )]
    #[case::error_missing_tx_code(
        true,
        vec![(None, ExpectedTokenRequestOutcome::NonRetryableError(TokenRequestError::MissingTransactionCode))]
    )]
    #[case::error_tx_code_mismatch(true, retryable_tx_code_mismatches("54321", 1).collect())]
    #[case::ok_tx_code_mismatch_then_correct(
        true,
        retryable_tx_code_mismatches("54321", TRANSACTION_CODE_MAX_ATTEMPTS - 1)
            .chain([(Some("12345"), ExpectedTokenRequestOutcome::Success)])
            .collect()
    )]
    #[case::error_tx_code_max_mismatches(
        true,
        retryable_tx_code_mismatches("54321", TRANSACTION_CODE_MAX_ATTEMPTS - 1)
            .chain([(
                Some("54321"),
                ExpectedTokenRequestOutcome::NonRetryableError(TokenRequestError::TransactionCodeMismatch {
                    can_retry: false
                }),
            )])
            .collect()
    )]
    #[case::error_tx_code_max_mismatches_then_correct(
        true,
        retryable_tx_code_mismatches("54321", TRANSACTION_CODE_MAX_ATTEMPTS - 1)
            .chain([
                (
                    Some("54321"),
                    ExpectedTokenRequestOutcome::NonRetryableError(TokenRequestError::TransactionCodeMismatch {
                        can_retry: false
                    }),
                ),
                (
                    Some("12345"),
                    ExpectedTokenRequestOutcome::NonRetryableError(TokenRequestError::IssuanceError(
                        IssuanceError::UnexpectedState,
                    )),
                ),
            ])
            .collect()
    )]
    #[case::error_tx_code_mismatch_then_missing(
        true,
        retryable_tx_code_mismatches("54321", 1)
            .chain([(None, ExpectedTokenRequestOutcome::NonRetryableError(TokenRequestError::MissingTransactionCode))])
            .collect()
    )]
    #[tokio::test]
    async fn test_pre_authorized_session_process_token_request_tx_code(
        #[case] session_has_transaction_code: bool,
        #[case] tx_code_attempts: Vec<(Option<&str>, ExpectedTokenRequestOutcome)>,
    ) {
        // Set up a `PreAuthorizingIssuer` with a single Pre-Authorized session.
        let (issuer, _trust_anchor, issuer_identifier, wptl_ca) = setup_simple_mock_issuer();
        let pre_authorizing_issuer = PreAuthorizingIssuer::new(issuer);
        let issuer = pre_authorizing_issuer.issuer();
        let code = mock_pre_authorized_session(
            &pre_authorizing_issuer,
            session_has_transaction_code.then(TransactionCodeParameters::new_mock),
        )
        .await;
        let session_token = SessionToken::from(code.clone());

        // Remember last iteration's `last_active` timestamp.
        let mut previous_last_active = issuer
            .sessions
            .get(&session_token)
            .await
            .unwrap()
            .expect("session should be present in storage before processing the Token Request")
            .last_active;

        for (tx_code, expected_outcome) in tx_code_attempts {
            // For each configured attempt, generate a `VciTokenRequest` and `Dpop`, then have the `Issuer` process this
            // Token Request.
            let (token_request, dpop) =
                mock_token_request_and_dpop_for_code(&pre_authorizing_issuer, code.clone(), tx_code);

            let nonce = issuer.generate_nonce().await.unwrap();
            let wia = MockWiaClient::from_ca(&wptl_ca)
                .issue_wia(issuer_identifier.to_string(), Some(nonce))
                .await
                .unwrap();

            let result = issuer.process_token_request(token_request, dpop, wia).await;

            let session = issuer
                .sessions
                .get(&session_token)
                .await
                .unwrap()
                .expect("session should be present in storage after processing the Token Request");

            // Match the result of processing the Token Request with the expected outcome.
            match expected_outcome {
                ExpectedTokenRequestOutcome::Success => {
                    let _token_response = result.expect("processing Token Request should succeed");

                    assert_matches!(session.data, IssuanceData::AccessTokenIssued(_));
                }
                ExpectedTokenRequestOutcome::RetryableError {
                    error: expected_error,
                    tx_code_attempt_count: expected_failed_attempt_count,
                } => {
                    let error = result.expect_err("processing Token Request should fail");

                    assert_eq!(std::mem::discriminant(&error), std::mem::discriminant(&expected_error));
                    assert_eq!(error.can_retry(), expected_error.can_retry());

                    // When the returned error is retryable, check that both `attempt_count` and `last_active` were
                    // updated on the session.
                    assert_matches!(
                        &session.data,
                        IssuanceData::AuthCodeIssued(auth_code_issued) if matches!(
                            &auth_code_issued.grant,
                            Grant::PreAuthorizedCode(Some(tx_code_state))
                                if tx_code_state.failed_attempt_count == expected_failed_attempt_count
                        )
                    );
                    assert!(session.last_active > previous_last_active);
                }
                ExpectedTokenRequestOutcome::NonRetryableError(expected_error) => {
                    let error = result.expect_err("processing Token Request should fail");

                    assert_eq!(std::mem::discriminant(&error), std::mem::discriminant(&expected_error));
                    assert_eq!(error.can_retry(), expected_error.can_retry());
                    assert_matches!(
                        &session.data,
                        IssuanceData::Done(Done {
                            session_result: SessionResult::Failed { .. }
                        })
                    );
                }
            }

            previous_last_active = session.last_active;
        }
    }

    #[tokio::test]
    async fn wrong_access_token() {
        let (issuer, trust_anchor, issuer_identifier, wptl_ca) = setup_simple_mock_issuer();
        let message_client = VcMessageClientStub {
            wrong_access_token: true,
            ..VcMessageClientStub::new(issuer)
        };

        let result = start_and_accept_err(message_client, issuer_identifier, trust_anchor, &wptl_ca).await;
        assert_matches!(
            result,
            WalletIssuanceError::CredentialRequest(err)
                if matches!(err.error, RemoteErrorCode::Known(CredentialErrorCode::InvalidToken))
        );
    }

    #[tokio::test]
    async fn invalid_dpop() {
        let (issuer, trust_anchor, issuer_identifier, wptl_ca) = setup_simple_mock_issuer();
        let message_client = VcMessageClientStub {
            invalidate_dpop: true,
            ..VcMessageClientStub::new(issuer)
        };

        let result = start_and_accept_err(message_client, issuer_identifier, trust_anchor, &wptl_ca).await;
        assert_matches!(
            result,
            WalletIssuanceError::CredentialRequest(err)
                if matches!(err.error, RemoteErrorCode::Known(CredentialErrorCode::InvalidDpopProof))
        );
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum CredentialRequestFailure {
        None,
        WrongDpopNonce,
        MissingDpopNonce,
        ProofNonceAsDpopNonce,
        IncorrectPreparedCredentialFormat,
        SingleProofKey,
        MissingProofNonce,
        UnknownProofNonce,
        DpopNonceAsProofNonce,
        CredentialConfigurationId,
        UnknownCredentialIdentifier,
        NoResponseEncryption,
        BadResponseEncryptionJwkNoAlg,
        BadResponseEncryptionJwkKeyUsage,
        BadResponseEncryptionEncAlgorithm,
        ResponseEncryptionCompressionAlgorithm,
        DeflateCompression,
        JwtProofType,
    }

    /// Create a mock `Issuer`, set it up with a fixture of a credential that is ready to be issued and populate a
    /// `CredentialRequest` with the right contents to actually have it issued.
    fn setup_mock_issuer_and_credential_request(
        format: Format,
        copy_count: NonZeroUsize,
        failure: CredentialRequestFailure,
    ) -> (
        MockIssuer,
        TrustAnchors,
        AccessToken,
        Dpop,
        VecNonEmpty<VerifyingKey>,
        JweDecrypter,
        String,
    ) {
        setup_mock_issuer_and_credential_request_with_response_algorithms(
            format,
            copy_count,
            failure,
            EcdhAlgorithm::EcdhEs,
            EncryptionAlgorithm::A128Gcm,
        )
    }

    fn setup_mock_issuer_and_credential_request_with_response_algorithms(
        format: Format,
        copy_count: NonZeroUsize,
        failure: CredentialRequestFailure,
        response_key_algorithm: EcdhAlgorithm,
        response_encryption_algorithm: EncryptionAlgorithm,
    ) -> (
        MockIssuer,
        TrustAnchors,
        AccessToken,
        Dpop,
        VecNonEmpty<VerifyingKey>,
        JweDecrypter,
        String,
    ) {
        let (issuer, trust_anchors, _issuer_identifier, wptl_ca) = setup_simple_mock_issuer();

        // Create tokens and DPoP variables.
        let session_token = SessionToken::new_random();
        let access_token = AccessToken::new(&session_token.clone().into());

        let dpop_private_key = SigningKey::generate();
        let dpop_public_key = (*dpop_private_key.verifying_key()).into();
        let dpop_nonce = issuer.generate_dpop_nonce().now_or_never().unwrap().unwrap();

        let request_dpop_nonce = match failure {
            CredentialRequestFailure::WrongDpopNonce => Some(DpopNonce::new_random()),
            CredentialRequestFailure::MissingDpopNonce => None,
            CredentialRequestFailure::ProofNonceAsDpopNonce => Some(
                issuer
                    .generate_nonce()
                    .now_or_never()
                    .unwrap()
                    .unwrap()
                    .as_ref()
                    .parse()
                    .unwrap(),
            ),
            _ => Some(dpop_nonce),
        };
        let dpop = Dpop::new(
            &dpop_private_key,
            issuer.issuer_data.server_url.join(CREDENTIAL_ENDPOINT_PATH),
            &Method::POST,
            Some(&access_token),
            request_dpop_nonce,
        )
        .unwrap();

        // Create a `PreparedCredential` to insert into the `Issuer` session.
        let document = mock_issuable_document_with_attrs(format, MOCK_ATTESTATION_TYPES[0], &MOCK_ATTRS);
        let credential_kind = &document.credential_kind;
        let config_id = format!("{}_{}", credential_kind.attestation_type, credential_kind.format).into();
        let mut prepared_credential = PreparedCredential::try_new(config_id, document, &issuer.issuer_data).unwrap();

        if failure == CredentialRequestFailure::IncorrectPreparedCredentialFormat {
            prepared_credential.format = Format::MsoMdoc;
        }

        // Sign a key attestation.
        let nonce = if failure == CredentialRequestFailure::MissingProofNonce {
            None
        } else if failure == CredentialRequestFailure::UnknownProofNonce {
            Some("unknown_nonce".to_string().into())
        } else if failure == CredentialRequestFailure::DpopNonceAsProofNonce {
            let nonce = issuer.generate_dpop_nonce().now_or_never().unwrap().unwrap();
            Some(Nonce::from(nonce.to_string()))
        } else {
            Some(issuer.generate_nonce().now_or_never().unwrap().unwrap())
        };

        let single_proof_key = (failure == CredentialRequestFailure::SingleProofKey).then(SigningKey::generate);
        let verifying_keys = utils::vec_at_least::repeat_n((), copy_count)
            .map(|_| {
                let holder_private_key = match single_proof_key.as_ref() {
                    Some(key) => key,
                    None => &SigningKey::generate(),
                };

                *holder_private_key.verifying_key()
            })
            .collect::<VecNonEmpty<_>>();

        let key_attestation = IssuanceMockRemoteWscd::new(&wptl_ca).sign_key_attestation(
            verifying_keys.clone(),
            nonce,
            &MockTimeGenerator::default(),
        );

        let response_secret_key = JweEcdhSecretKey::new_random(Some("kid123".to_string()), response_key_algorithm);
        let credential_response_encryption = match failure {
            CredentialRequestFailure::NoResponseEncryption => None,
            CredentialRequestFailure::BadResponseEncryptionJwkNoAlg => {
                let mut jwk = serde_json::to_value(Key::from(response_secret_key.to_jwe_public_key())).unwrap();
                jwk.as_object_mut().unwrap().remove("alg");
                let jwk = serde_json::from_value(jwk).unwrap();

                Some(CredentialResponseEncryption {
                    jwk,
                    enc: EncryptionAlgorithm::A128Gcm.into(),
                    zip: None,
                })
            }
            CredentialRequestFailure::BadResponseEncryptionJwkKeyUsage => {
                let jwk = Key::from(response_secret_key.to_jwe_public_key()).with_use(KeyUse::Signature);

                Some(CredentialResponseEncryption {
                    jwk,
                    enc: EncryptionAlgorithm::A128Gcm.into(),
                    zip: None,
                })
            }
            CredentialRequestFailure::BadResponseEncryptionEncAlgorithm => Some(CredentialResponseEncryption {
                jwk: response_secret_key.to_jwe_public_key().into(),
                enc: JweEncryptionAlgorithm::Unknown("foobar".to_string()),
                zip: None,
            }),
            CredentialRequestFailure::ResponseEncryptionCompressionAlgorithm => Some(CredentialResponseEncryption {
                jwk: response_secret_key.to_jwe_public_key().into(),
                enc: EncryptionAlgorithm::A128Gcm.into(),
                zip: Some(CompressionAlgorithm::Deflate.into()),
            }),
            _ => Some(CredentialResponseEncryption::new(
                response_secret_key.to_jwe_public_key(),
                response_encryption_algorithm,
            )),
        };
        let response_decrypter = JweDecrypter::from_ecdh_secret_key(&response_secret_key);

        // Populate a `CredentialRequest` that can be used to have the credential issued, its contents depending on the
        // `CredentialRequestFailure` enum.
        let credential_request = if failure == CredentialRequestFailure::CredentialConfigurationId {
            CredentialRequest::new(
                CredentialRequestIdentifier::CredentialConfigurationId(
                    prepared_credential.credential_configuration_id.clone(),
                ),
                key_attestation,
                credential_response_encryption,
            )
        } else {
            let identifier = if failure == CredentialRequestFailure::UnknownCredentialIdentifier {
                "unknown_credential_id".to_string().into()
            } else {
                prepared_credential.id.to_string().into()
            };

            CredentialRequest::new(
                CredentialRequestIdentifier::CredentialIdentifier(identifier),
                key_attestation,
                credential_response_encryption,
            )
        };

        let credential_request_encrypter = JweEncrypter::from(
            JwePublicKey::try_from_jwk(
                issuer
                    .metadata()
                    .credential_request_encryption
                    .as_ref()
                    .unwrap()
                    .jwks
                    .keys
                    .first(),
            )
            .unwrap(),
        );

        let credential_request_jwe = match failure {
            CredentialRequestFailure::DeflateCompression => credential_request
                .encrypt(
                    &credential_request_encrypter,
                    EncryptionAlgorithm::A128Gcm,
                    Some(CompressionAlgorithm::Deflate),
                )
                .unwrap(),
            CredentialRequestFailure::JwtProofType => {
                // Because a "jwt" proof will make a `CredentialRequest` fail to serialize, convert to
                // `serde_json::Value` first before editing the payload.
                let mut credential_request = serde_json::to_value(credential_request).unwrap();

                credential_request["proofs"] = json!({"jwt": ["eyJ0eXAiOiJvcGVuaWQ0dmNpLXByb29mK2p3dCJ9.e30.c2ln"]});
                credential_request_encrypter
                    .encrypt_json(&credential_request, EncryptionAlgorithm::A128Gcm, None, None, None)
                    .unwrap()
            }
            _ => credential_request
                .encrypt(&credential_request_encrypter, EncryptionAlgorithm::A128Gcm, None)
                .unwrap(),
        };

        // Create a fixture to populate the `Issuer` session, containing the `PreparedCredential`.
        let access_token_issued = AccessTokenIssued {
            access_token: access_token.clone(),
            prepared_credentials: vec_nonempty![prepared_credential],
            dpop_public_key,
        };

        let data = IssuanceData::AccessTokenIssued(Box::new(access_token_issued));
        issuer
            .sessions
            .write(SessionState::new(session_token, data), false)
            .now_or_never()
            .unwrap()
            .unwrap();

        (
            issuer,
            trust_anchors,
            access_token,
            dpop,
            verifying_keys,
            response_decrypter,
            credential_request_jwe,
        )
    }

    #[rstest]
    #[tokio::test]
    async fn test_process_credential_request_ok(
        #[values(EcdhAlgorithm::EcdhEs, EcdhAlgorithm::EcdhEsA256kw)] response_key_algorithm: EcdhAlgorithm,
        #[values(EncryptionAlgorithm::A128Gcm, EncryptionAlgorithm::A256CbcHs512)]
        response_encryption_algorithm: EncryptionAlgorithm,
        #[values(Format::MsoMdoc, Format::SdJwt)] format: Format,
        #[values(1, 4)] copy_count: usize,
    ) {
        let (issuer, trust_anchors, access_token, dpop, holder_public_keys, response_decrypter, credential_request) =
            setup_mock_issuer_and_credential_request_with_response_algorithms(
                format,
                copy_count.try_into().unwrap(),
                CredentialRequestFailure::None,
                response_key_algorithm,
                response_encryption_algorithm,
            );

        let response_jwe = issuer
            .process_credential_request(&access_token, dpop, &credential_request, &MockTimeGenerator::default())
            .await
            .expect("processing CredentialRequest should succeed");

        // Check that the `kid` in the protected header of the Credential Response JWE matches the one that was
        // sent in the Credential Request.
        let protected_header = serde_json::from_slice::<serde_json::Value>(
            &BASE64_URL_SAFE_NO_PAD
                .decode(response_jwe.split_once('.').unwrap().0)
                .unwrap(),
        )
        .unwrap();
        let kid = protected_header
            .as_object()
            .unwrap()
            .get("kid")
            .unwrap()
            .as_str()
            .unwrap();
        assert_eq!(kid, "kid123");

        let response =
            CredentialResponse::decrypt(&response_jwe, &response_decrypter, response_encryption_algorithm).unwrap();

        let time = MockTimeGenerator::default();

        // Verify all issued credentials and extract the "issued_at" timestamps, the metadata integrity values, the
        // status claims and the holder public keys from them.
        let (issued_ats, vct_integrities, status_claims, issued_public_keys): (
            HashSet<_>,
            HashSet<_>,
            HashSet<_>,
            Vec<_>,
        ) = match (format, response.into_immediate_credentials()) {
            (Format::SdJwt, Some(Credentials::SdJwt(sd_jwt_credentials))) => sd_jwt_credentials
                .into_iter()
                .map(|sd_jwt| {
                    let sd_jwt_claims = sd_jwt
                        .credential
                        .into_verified_against_trust_anchors(
                            &trust_anchors,
                            SD_JWT_ALLOWED_ALGORITHMS.as_slice(),
                            &time,
                        )
                        .expect("issued SD-JWT should verify correctly")
                        .into_claims();

                    let issued_at = DateTime::<Utc>::from(sd_jwt_claims.iat);
                    let vct_integrity = Some(
                        sd_jwt_claims
                            .vct_integrity
                            .expect("issued SD-JWT should contain vct#integrity"),
                    );
                    let status_claim = sd_jwt_claims.status.expect("issued SD-JWT should contain status claim");
                    let public_key = sd_jwt_claims.cnf.try_to_public_key().unwrap();

                    (issued_at, vct_integrity, status_claim, public_key)
                })
                .collect_vec(),
            (Format::MsoMdoc, Some(Credentials::MsoMdoc(mdoc_credentials))) => mdoc_credentials
                .into_iter()
                .map(|mdoc_credential| {
                    let IssuerSignedVerificationResult { mso, .. } = mdoc_credential
                        .credential
                        .verify(
                            ValidityRequirement::AllowNotYetValid,
                            &time,
                            &trust_anchors,
                            MDOC_SUPPORTED_ISSUER_ALGORITHMS.as_slice(),
                        )
                        .expect("issued mdoc should verify correctly");

                    let issued_at = DateTime::<Utc>::try_from(&mso.validity_info.signed).unwrap();
                    // An mdoc is described by Credential Metadata, so it carries no Type Metadata integrity digest.
                    let vct_integrity = None;
                    let MdocStatus::StatusList(status_claim) =
                        mso.status.expect("issued mdoc should contain status claim")
                    else {
                        panic!("issued mdoc status should be a status list");
                    };
                    let status_claim = StatusClaim::StatusList(status_claim);
                    let public_key = VerifyingKey::try_from(mso.device_key_info).unwrap().into();

                    (issued_at, vct_integrity, status_claim, public_key)
                })
                .collect_vec(),
            _ => panic!(
                "processing CredentialRequest should result in an immediate CredentialResponse with the requested \
                 format"
            ),
        }
        .into_iter()
        .multiunzip();

        // Check that all the "issued_at" timestamps and type metadata integrity values are the same across the
        // credential copies.
        assert_eq!(issued_ats.len(), 1);
        match format {
            Format::SdJwt => {
                assert_eq!(vct_integrities.len(), 1);
            }
            Format::MsoMdoc => {
                assert!(vct_integrities.iter().flatten().collect_vec().is_empty());
            }
        }

        // Check that each issued credential has a distinct status claim.
        assert_eq!(status_claims.len(), copy_count);

        // Check that the holder public keys are exactly the same as the provided input of the credential endpoint.
        assert_eq!(issued_public_keys.len(), copy_count);
        assert_eq!(
            issued_public_keys,
            holder_public_keys.into_iter().map(PublicKey::from).collect_vec()
        );
    }

    #[tokio::test]
    async fn test_process_credential_request_error_malformed_token() {
        let (issuer, _trust_anchors, _access_token, dpop, _holder_public_keys, _response_decrypter, credential_request) =
            setup_mock_issuer_and_credential_request(Format::SdJwt, NonZeroUsize::MIN, CredentialRequestFailure::None);

        // Processing a Credential Request with an Access Token that is too short to contain an appended Session Token
        // should result in an error.
        let error = issuer
            .process_credential_request(
                &"short".to_string().into(),
                dpop,
                &credential_request,
                &MockTimeGenerator::default(),
            )
            .await
            .expect_err("processing CredentialRequest should fail");

        assert_matches!(error, CredentialRequestError::MalformedToken);
    }

    #[tokio::test]
    async fn test_process_credential_request_error_unknown_session() {
        let (issuer, _trust_anchors, _access_token, dpop, _holder_public_keys, _response_decrypter, credential_request) =
            setup_mock_issuer_and_credential_request(Format::SdJwt, NonZeroUsize::MIN, CredentialRequestFailure::None);

        // Processing a Credential Request with an unknown Session Token should result in an error.
        let error = issuer
            .process_credential_request(
                &random_string(64).into(),
                dpop,
                &credential_request,
                &MockTimeGenerator::default(),
            )
            .await
            .expect_err("processing CredentialRequest should fail");

        assert_matches!(
            error,
            CredentialRequestError::IssuanceError(IssuanceError::UnknownSession(_))
        );
    }

    #[tokio::test]
    async fn test_process_credential_request_error_unauthorized() {
        let (issuer, _trust_anchors, access_token, dpop, _holder_public_keys, _response_decrypter, credential_request) =
            setup_mock_issuer_and_credential_request(Format::SdJwt, NonZeroUsize::MIN, CredentialRequestFailure::None);

        let access_token = AccessToken::new(&access_token.code().unwrap());

        // Processing a Credential Request with an unknown Access Token should result in an error.
        let error = issuer
            .process_credential_request(&access_token, dpop, &credential_request, &MockTimeGenerator::default())
            .await
            .expect_err("processing CredentialRequest should fail");

        assert_matches!(error, CredentialRequestError::Unauthorized);
    }

    #[rstest]
    #[case(CredentialRequestFailure::WrongDpopNonce)]
    #[case(CredentialRequestFailure::ProofNonceAsDpopNonce)]
    #[tokio::test]
    async fn test_process_credential_request_error_dpop_invalid(#[case] failure: CredentialRequestFailure) {
        let (issuer, _trust_anchors, access_token, dpop, _holder_public_keys, _response_decrypter, credential_request) =
            setup_mock_issuer_and_credential_request(Format::SdJwt, NonZeroUsize::MIN, failure);

        // Processing a Credential Request with an incorrect DPoP should result in an error.
        let error = issuer
            .process_credential_request(&access_token, dpop, &credential_request, &MockTimeGenerator::default())
            .await
            .expect_err("processing CredentialRequest should fail");

        assert_eq!(error.error_code(), CredentialErrorCode::InvalidDpopProof);
        assert_matches!(
            error,
            CredentialRequestError::IssuanceError(IssuanceError::DpopInvalid(DpopError::IncorrectNonce))
        );
    }

    #[tokio::test]
    async fn test_missing_dpop_nonce_requires_challenge_before_processing_credential_proof() {
        let (issuer, _trust_anchors, access_token, dpop, _holder_public_keys, _response_decrypter, credential_request) =
            setup_mock_issuer_and_credential_request(
                Format::SdJwt,
                NonZeroUsize::MIN,
                CredentialRequestFailure::MissingDpopNonce,
            );
        let error = issuer
            .process_credential_request(&access_token, dpop, &credential_request, &MockTimeGenerator::default())
            .await
            .unwrap_err();
        assert_eq!(error.error_code(), CredentialErrorCode::UseDpopNonce);
        assert_matches!(error, CredentialRequestError::MissingDpopNonce);
    }

    #[tokio::test]
    async fn test_process_credential_request_rejects_replayed_dpop_nonce() {
        let (issuer, _trust_anchors, access_token, dpop, _holder_public_keys, _response_decrypter, credential_request) =
            setup_mock_issuer_and_credential_request(Format::SdJwt, NonZeroUsize::MIN, CredentialRequestFailure::None);
        let time = MockTimeGenerator::default();
        issuer
            .process_credential_request(&access_token, dpop.clone(), &credential_request, &time)
            .await
            .unwrap();

        let error = issuer
            .process_credential_request(&access_token, dpop, &credential_request, &time)
            .await
            .unwrap_err();
        assert_matches!(
            error,
            CredentialRequestError::IssuanceError(IssuanceError::DpopInvalid(DpopError::IncorrectNonce))
        );
    }

    #[tokio::test]
    async fn test_process_credential_request_consumes_dpop_nonce_once_concurrently() {
        let (issuer, _trust_anchors, access_token, dpop, _holder_public_keys, _response_decrypter, credential_request) =
            setup_mock_issuer_and_credential_request(Format::SdJwt, NonZeroUsize::MIN, CredentialRequestFailure::None);
        let time = MockTimeGenerator::default();
        let (first, second) = tokio::join!(
            issuer.process_credential_request(&access_token, dpop.clone(), &credential_request, &time),
            issuer.process_credential_request(&access_token, dpop, &credential_request, &time),
        );
        let (successes, errors): (Vec<_>, Vec<_>) = [first, second].into_iter().partition(Result::is_ok);
        assert_eq!(successes.len(), 1);
        assert_matches!(
            errors.into_iter().next().unwrap().unwrap_err(),
            CredentialRequestError::IssuanceError(IssuanceError::DpopInvalid(DpopError::IncorrectNonce))
        );
    }

    #[rstest]
    #[case(300, true)]
    #[case(301, false)]
    #[tokio::test]
    async fn test_credential_endpoint_dpop_nonce_expiry(#[case] age_seconds: u64, #[case] valid: bool) {
        let (issuer, _trust_anchors, access_token, dpop, _holder_public_keys, _response_decrypter, _credential_request) =
            setup_mock_issuer_and_credential_request(Format::SdJwt, NonZeroUsize::MIN, CredentialRequestFailure::None);
        let session = issuer
            .get_session::<AccessTokenIssued>(access_token.code().unwrap())
            .await
            .unwrap();
        let endpoint = issuer.issuer_data.metadata.endpoints.credential_endpoint.as_url();
        let nonce = dpop
            .clone()
            .verify_expecting_key(
                session.session_data().dpop_public_key.clone(),
                endpoint,
                &Method::POST,
                Some(&access_token),
            )
            .unwrap()
            .into_inner()
            .unwrap();

        let time = MockTimeGenerator::default();
        let store = MemoryNonceStore::new_with_time_generator(time.clone());
        store.store_nonce(dpop_nonce_storage_key(&nonce)).await.unwrap();
        *time.time.write() += Duration::from_secs(age_seconds);

        let result = session
            .check_credential_endpoint_access(&access_token, dpop, endpoint, &store)
            .await;
        if valid {
            result.unwrap();
        } else {
            assert_matches!(
                result.unwrap_err(),
                CredentialRequestError::IssuanceError(IssuanceError::DpopInvalid(DpopError::IncorrectNonce))
            );
        }
    }

    #[tokio::test]
    async fn test_invalid_dpop_key_does_not_consume_nonce() {
        let (issuer, _trust_anchors, access_token, dpop, _holder_public_keys, _response_decrypter, _credential_request) =
            setup_mock_issuer_and_credential_request(Format::SdJwt, NonZeroUsize::MIN, CredentialRequestFailure::None);
        let mut session = issuer
            .get_session::<AccessTokenIssued>(access_token.code().unwrap())
            .await
            .unwrap();
        let endpoint = issuer.issuer_data.metadata.endpoints.credential_endpoint.as_url();
        let expected_key = session.state.data.dpop_public_key.clone();
        session.state.data.dpop_public_key = (*SigningKey::generate().verifying_key()).into();

        let error = session
            .check_credential_endpoint_access(&access_token, dpop.clone(), endpoint, issuer.nonce_store.as_ref())
            .await
            .unwrap_err();
        assert_matches!(
            error,
            CredentialRequestError::IssuanceError(IssuanceError::DpopInvalid(DpopError::InvalidJwt(_)))
        );

        session.state.data.dpop_public_key = expected_key;
        session
            .check_credential_endpoint_access(&access_token, dpop, endpoint, issuer.nonce_store.as_ref())
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn test_dpop_nonce_cannot_be_used_as_proof_nonce() {
        let (issuer, _, _, _) = setup_simple_mock_issuer();
        let nonce = issuer.generate_dpop_nonce().await.unwrap();
        let proof_nonce = Nonce::from(nonce.to_string());
        assert_matches!(
            issuer
                .nonce_store
                .check_nonce_status_and_remove([&proof_nonce_storage_key(&proof_nonce)])
                .await
                .unwrap(),
            NonceStatus::AtLeastOneAbsentOrExpired
        );
        assert_matches!(
            issuer
                .nonce_store
                .check_nonce_status_and_remove([&dpop_nonce_storage_key(&nonce)])
                .await
                .unwrap(),
            NonceStatus::AllValid
        );
    }

    #[tokio::test]
    async fn test_process_credential_request_error_invalid_attestation_proof() {
        let (issuer, _trust_anchors, access_token, dpop, _holder_public_keys, _response_decrypter, credential_request) =
            setup_mock_issuer_and_credential_request(
                Format::SdJwt,
                3.try_into().unwrap(),
                CredentialRequestFailure::SingleProofKey,
            );

        // Processing a Credential Request with multiple proof JWTs that all contain the same public key should result
        // in an error.
        let error = issuer
            .process_credential_request(&access_token, dpop, &credential_request, &MockTimeGenerator::default())
            .await
            .expect_err("processing CredentialRequest should fail");

        assert_matches!(error, CredentialRequestError::InvalidAttestationProof(_));
    }

    #[tokio::test]
    async fn test_process_credential_request_error_decryption_deflate() {
        // Compress the encrypted Credential Request with Deflate, which the Issuer should reject.
        let (issuer, _trust_anchors, access_token, dpop, _holder_public_keys, _response_decrypter, credential_request) =
            setup_mock_issuer_and_credential_request(
                Format::SdJwt,
                NonZeroUsize::MIN,
                CredentialRequestFailure::DeflateCompression,
            );

        let error = issuer
            .process_credential_request(&access_token, dpop, &credential_request, &MockTimeGenerator::default())
            .await
            .expect_err("processing CredentialRequest should fail");

        assert_matches!(
            error,
            CredentialRequestError::Decryption(JweJsonDecryptionError::JweDecryption(JweDecryptionError::Decryption(
                _
            )))
        );
    }

    #[tokio::test]
    async fn test_process_credential_request_error_proof_type_unsupported() {
        // Replace the proofs with ones of the "jwt" proof type, which the issuer does not support.
        let (issuer, _trust_anchors, access_token, dpop, _holder_public_keys, _response_decrypter, credential_request) =
            setup_mock_issuer_and_credential_request(
                Format::SdJwt,
                NonZeroUsize::MIN,
                CredentialRequestFailure::JwtProofType,
            );

        let error = issuer
            .process_credential_request(&access_token, dpop, &credential_request, &MockTimeGenerator::default())
            .await
            .expect_err("processing CredentialRequest should fail");

        assert_matches!(
            error,
            CredentialRequestError::ProofTypeUnsupported(typ) if typ == HashSet::from_iter(["jwt".to_string()])
        );
    }

    #[tokio::test]
    async fn test_process_credential_request_error_missing_proof_nonce() {
        let (issuer, _trust_anchors, access_token, dpop, _holder_public_keys, _response_decrypter, credential_request) =
            setup_mock_issuer_and_credential_request(
                Format::SdJwt,
                NonZeroUsize::MIN,
                CredentialRequestFailure::MissingProofNonce,
            );

        // Processing a Credential Request with a proof JWT that does not contain a nonce should result in an error.
        let error = issuer
            .process_credential_request(&access_token, dpop, &credential_request, &MockTimeGenerator::default())
            .await
            .expect_err("processing CredentialRequest should fail");

        assert_matches!(error, CredentialRequestError::MissingProofNonce);
    }

    #[rstest]
    #[case(CredentialRequestFailure::UnknownProofNonce)]
    #[case(CredentialRequestFailure::DpopNonceAsProofNonce)]
    #[tokio::test]
    async fn test_process_credential_request_error_invalid_nonce(#[case] failure: CredentialRequestFailure) {
        let (issuer, _trust_anchors, access_token, dpop, _holder_public_keys, _response_decrypter, credential_request) =
            setup_mock_issuer_and_credential_request(Format::SdJwt, NonZeroUsize::MIN, failure);

        // A credential proof must use an unused proof nonce, including when another kind of nonce exists in storage.
        let error = issuer
            .process_credential_request(&access_token, dpop, &credential_request, &MockTimeGenerator::default())
            .await
            .expect_err("processing CredentialRequest should fail");

        assert_matches!(error, CredentialRequestError::InvalidNonce);
    }

    #[tokio::test]
    async fn test_process_credential_request_error_too_many_copies_requested() {
        let (issuer, _trust_anchors, access_token, dpop, _holder_public_keys, _response_decrypter, credential_request) =
            setup_mock_issuer_and_credential_request(
                Format::SdJwt,
                5.try_into().unwrap(),
                CredentialRequestFailure::None,
            );

        // Processing a Credential Request with too many proof JWT should result in an error.
        let error = issuer
            .process_credential_request(&access_token, dpop, &credential_request, &MockTimeGenerator::default())
            .await
            .expect_err("processing CredentialRequest should fail");

        assert_matches!(error, CredentialRequestError::TooManyCopiesRequested(copy_count) if copy_count.get() == 5);
    }

    #[tokio::test]
    async fn test_process_credential_request_error_response_encryption_not_requested() {
        let (issuer, _trust_anchors, access_token, dpop, _holder_public_keys, _response_decrypter, credential_request) =
            setup_mock_issuer_and_credential_request(
                Format::SdJwt,
                NonZeroUsize::MIN,
                CredentialRequestFailure::NoResponseEncryption,
            );

        // Processing a Credential Request that does not contain `credential_response_encryption` should result in an
        // error, as Credential Response encryption is mandatory.
        let error = issuer
            .process_credential_request(&access_token, dpop, &credential_request, &MockTimeGenerator::default())
            .await
            .expect_err("processing CredentialRequest should fail");

        assert_matches!(error, CredentialRequestError::ResponseEncryptionNotRequested);
    }

    #[tokio::test]
    async fn test_process_credential_request_error_response_jwk_public_key_missing_algorithm() {
        let (issuer, _trust_anchors, access_token, dpop, _holder_public_keys, _response_decrypter, credential_request) =
            setup_mock_issuer_and_credential_request(
                Format::SdJwt,
                NonZeroUsize::MIN,
                CredentialRequestFailure::BadResponseEncryptionJwkNoAlg,
            );

        // Processing a Credential Request that contains a Credential Response encryption JWK that does not have an
        // `alg` field should result in an error.
        let error = issuer
            .process_credential_request(&access_token, dpop, &credential_request, &MockTimeGenerator::default())
            .await
            .expect_err("processing CredentialRequest should fail");

        assert_matches!(
            error,
            CredentialRequestError::ResponseJwkPublicKey(EcdhPublicJwkError::MissingAlgorithm)
        );
    }

    #[tokio::test]
    async fn test_process_credential_request_error_response_jwk_public_key_invalid_key_usage() {
        let (issuer, _trust_anchors, access_token, dpop, _holder_public_keys, _response_decrypter, credential_request) =
            setup_mock_issuer_and_credential_request(
                Format::SdJwt,
                NonZeroUsize::MIN,
                CredentialRequestFailure::BadResponseEncryptionJwkKeyUsage,
            );

        // Processing a Credential Request that contains a Credential Response encryption JWK that may only be used for
        // signatures should result in an error.
        let error = issuer
            .process_credential_request(&access_token, dpop, &credential_request, &MockTimeGenerator::default())
            .await
            .expect_err("processing CredentialRequest should fail");

        assert_matches!(
            error,
            CredentialRequestError::ResponseJwkPublicKey(EcdhPublicJwkError::Jwk(JwkError::InvalidKeyUse(
                KeyUse::Signature
            )))
        );
    }

    #[tokio::test]
    async fn test_process_credential_request_error_response_encryption_algorithm_unsupported() {
        let (issuer, _trust_anchors, access_token, dpop, _holder_public_keys, _response_decrypter, credential_request) =
            setup_mock_issuer_and_credential_request(
                Format::SdJwt,
                NonZeroUsize::MIN,
                CredentialRequestFailure::BadResponseEncryptionEncAlgorithm,
            );

        // Processing a Credential Request that contains an unsupported Credential Response encryption algorithm should
        // result in an error.
        let error = issuer
            .process_credential_request(&access_token, dpop, &credential_request, &MockTimeGenerator::default())
            .await
            .expect_err("processing CredentialRequest should fail");

        assert_matches!(
            error,
            CredentialRequestError::ResponseEncryptionAlgorithmUnsupported(algorithm) if algorithm == "foobar"
        );
    }

    #[tokio::test]
    async fn test_process_credential_request_error_response_compression_algorithm_unsupported() {
        let (issuer, _trust_anchors, access_token, dpop, _holder_public_keys, _response_decrypter, credential_request) =
            setup_mock_issuer_and_credential_request(
                Format::SdJwt,
                NonZeroUsize::MIN,
                CredentialRequestFailure::ResponseEncryptionCompressionAlgorithm,
            );

        // Processing a Credential Request that requests use of Deflate compression for the encrypted Credential
        // Response should result in an error.
        let error = issuer
            .process_credential_request(&access_token, dpop, &credential_request, &MockTimeGenerator::default())
            .await
            .expect_err("processing CredentialRequest should fail");

        assert_matches!(
            error,
            CredentialRequestError::ResponseEncryptionCompressionUnsupported(algorithm) if algorithm == "DEF"
        );
    }

    #[tokio::test]
    async fn test_process_credential_request_error_unknown_credential_id() {
        let (issuer, _trust_anchors, access_token, dpop, _holder_public_keys, _response_decrypter, credential_request) =
            setup_mock_issuer_and_credential_request(
                Format::SdJwt,
                NonZeroUsize::MIN,
                CredentialRequestFailure::UnknownCredentialIdentifier,
            );

        // Processing a Credential Request with an unknown Credential ID should result in an error.
        let error = issuer
            .process_credential_request(&access_token, dpop, &credential_request, &MockTimeGenerator::default())
            .await
            .expect_err("processing CredentialRequest should fail");

        assert_matches!(error, CredentialRequestError::UnknownCredentialIdentifier(_));
    }

    #[tokio::test]
    async fn test_process_credential_request_error_credential_configuration_id_not_allowed() {
        let (issuer, _trust_anchors, access_token, dpop, _holder_public_keys, _response_decrypter, credential_request) =
            setup_mock_issuer_and_credential_request(
                Format::SdJwt,
                NonZeroUsize::MIN,
                CredentialRequestFailure::CredentialConfigurationId,
            );

        // Processing a Credential Request for a Credential Configuration ID should result in an error.
        let error = issuer
            .process_credential_request(&access_token, dpop, &credential_request, &MockTimeGenerator::default())
            .await
            .expect_err("processing CredentialRequest should fail");

        assert_matches!(error, CredentialRequestError::CredentialConfigurationIdNotAllowed);
    }

    #[tokio::test]
    async fn test_process_credential_request_error_missing_credential_configuration() {
        let (issuer, _trust_anchors, access_token, dpop, _holder_public_keys, _response_decrypter, credential_request) =
            setup_mock_issuer_and_credential_request(
                Format::SdJwt,
                NonZeroUsize::MIN,
                CredentialRequestFailure::IncorrectPreparedCredentialFormat,
            );

        // Processing a Credential Request when the issuer has an inconsistent `PreparedCredential` in its session state
        // should result in an error.
        let error = issuer
            .process_credential_request(&access_token, dpop, &credential_request, &MockTimeGenerator::default())
            .await
            .expect_err("processing CredentialRequest should fail");

        assert_matches!(error, CredentialRequestError::MissingCredentialConfiguration(_));
    }

    #[tokio::test]
    async fn test_cleanup_task() {
        let documents = mock_issuable_documents(NonZeroUsize::MIN);

        let (sessions, mock_time) = memory_session_store_with_mock_time();
        let sessions = Arc::new(sessions);

        let (issuer, _, _, _, _) = setup_mock_issuer(
            "https://example.com/".parse().unwrap(),
            NonZeroUsize::MIN,
            sessions.clone(),
        );

        let pre_authorizing_issuer = PreAuthorizingIssuer::new(issuer);
        let CredentialOfferContainer::CredentialOffer(credential_offer) = pre_authorizing_issuer
            .new_session(documents, CredentialOfferType::ByValue, None)
            .await
            .unwrap()
        else {
            panic!("generated Credential Offer should be by value");
        };

        let code = credential_offer
            .grants
            .unwrap()
            .pre_authorized_code
            .unwrap()
            .pre_authorized_code;

        // The Issuer doesn't schedules its own cleanup; start one explicitly so the expired session gets purged.
        let _cleanup_task = start_cleanup_task(CLEANUP_INTERVAL, Arc::clone(pre_authorizing_issuer.issuer()));

        test_memory_store_with_cleanup_task(sessions, code.into(), &mock_time, CLEANUP_INTERVAL).await;
    }
}

use std::borrow::Borrow;
use std::borrow::Cow;
use std::collections::HashMap;
use std::collections::HashSet;
use std::num::NonZeroU64;
use std::ops::Not;

use attestation_data::metadata::AttestationClaims;
use attestation_data::metadata::ClaimConstraint;
use attestation_data::registration_certificate::RegistrationCertificateEnvelope;
use attestation_types::claim_path::ClaimPath;
use attestation_types::claim_path::MdocClaimsPathPointer;
use attestation_types::claim_path::MdocClaimsPathPointerError;
use attestation_types::claim_path::SdJwtClaimsPathPointer;
use attestation_types::claim_path::SdJwtClaimsPathPointerError;
use attestation_types::claim_path::TypedClaimsPathPointer;
use attestation_types::credential_format::Format;
use attestation_types::credential_kind::CredentialKindRef;
use coset::iana;
use derive_more::AsRef;
use derive_more::Constructor;
use derive_more::Display;
use derive_more::From;
use derive_more::Into;
use http_utils::urls::BaseUrl;
use itertools::Either;
use itertools::Itertools;
use jwe::algorithm::EcdhAlgorithm;
use jwe::algorithm::EncryptionAlgorithm;
use jwe::encryption::JwePublicKey;
use jwk_simple::Algorithm;
use jwt::JwtTyp;
use nonempty_collections::NESet;
use oauth::issuer_identifier::IssuerIdentifier;
use oauth::issuer_identifier::IssuerUrl;
use oauth::jose::JwsAlgorithm;
use oauth::metadata::well_known::WellKnownMetadata;
use oauth::scope::Scope;
use sd_jwt_vc_metadata::BackgroundImageMetadata;
use sd_jwt_vc_metadata::ClaimMetadata;
use sd_jwt_vc_metadata::DisplayMetadata;
use sd_jwt_vc_metadata::LogoMetadata;
use sd_jwt_vc_metadata::NormalizedTypeMetadata;
use sd_jwt_vc_metadata::RenderingMetadata;
use serde::Deserialize;
use serde::Serialize;
use serde_with::MapPreventDuplicates;
use serde_with::TryFromIntoRef;
use serde_with::serde_as;
use serde_with::skip_serializing_none;
use strum::VariantArray;
use url::Url;
use utils::date_time_seconds::DateTimeSeconds;
use utils::vec_at_least::IntoNonEmptyIterator;
use utils::vec_at_least::NonEmptyIterator;
use utils::vec_at_least::VecNonEmpty;
use utils::vec_nonempty;
use wscd::payload::key_attestation::AttackPotentialResistance;

use crate::cose_algorithm::CoseAlgorithmIdentifier;
use crate::jwe::JweCompressionAlgorithm;
use crate::jwe::JweEncryptionAlgorithm;
use crate::jwks::Jwks;

/// Represents a Credential Configuration Identifier as contained in the `credential_configurations_supported` section
/// of the Issuer Metadata. This is a newtype around [`String`] that exists purely for semantic reasons.
#[derive(Debug, Clone, PartialEq, Eq, Hash, AsRef, From, Into, Display, Serialize, Deserialize)]
#[as_ref(str)]
pub struct CredentialConfigurationId(String);

impl Borrow<str> for CredentialConfigurationId {
    fn borrow(&self) -> &str {
        self.as_ref()
    }
}

pub trait JoinCredentialConfigurationId {
    fn join_config_id(&self, config_id: &CredentialConfigurationId) -> Self;
}

impl JoinCredentialConfigurationId for IssuerUrl {
    fn join_config_id(&self, config_id: &CredentialConfigurationId) -> Self {
        let mut url = self.as_ref().as_ref().clone();
        url.path_segments_mut()
            .expect("issuer URL has a base and is guaranteed to have path segments")
            .push(config_id.as_ref());
        Self::try_from(BaseUrl::try_from(url).expect("issuer URL has a base and is guaranteed to succeed"))
            .expect("if input is HTTPS, the output will be HTTPS")
    }
}

/// Credential issuer metadata, as per
/// <https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#section-12.2.4>.
#[serde_as]
#[skip_serializing_none]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IssuerMetadata {
    /// The Credential Issuer's identifier, as defined in Section 12.2.1.
    pub credential_issuer: IssuerIdentifier,

    /// A non-empty array of strings, where each string is an identifier of the OAuth 2.0 Authorization Server (as
    /// defined in [RFC8414]) the Credential Issuer relies on for authorization. If this parameter is omitted, the
    /// entity providing the Credential Issuer is also acting as the Authorization Server, i.e., the Credential
    /// Issuer's identifier is used to obtain the Authorization Server metadata. The actual OAuth 2.0 Authorization
    /// Server metadata is obtained from the `oauth-authorization-server` well-known location as defined in Section
    /// 3 of [RFC8414]. When there are multiple entries in the array, the Wallet may be able to determine which
    /// Authorization Server to use by querying the metadata; for example, by examining the `grant_types_supported`
    /// values, the Wallet can filter the server to use based on the grant type it plans to use. When the Wallet is
    /// using `authorization_server` parameter in the Credential Offer as a hint to determine which Authorization
    /// Server to use out of multiple, the Wallet MUST NOT proceed with the flow if the `authorization_server`
    /// Credential Offer parameter value does not match any of the entries in the `authorization_servers` array.
    pub authorization_servers: Option<VecNonEmpty<IssuerIdentifier>>,

    #[serde(flatten)]
    pub endpoints: IssuerEndpoints,

    /// Object containing information about whether the Credential Issuer supports encryption of the Credential Request
    /// on top of TLS.
    pub credential_request_encryption: Option<CredentialRequestEncryption>,

    /// Object containing information about whether the Credential Issuer supports encryption of the Credential
    /// Response on top of TLS.
    pub credential_response_encryption: Option<CredentialResponseEncryption>,

    /// Object containing information about the Credential Issuer's support for issuance of multiple Credentials in a
    /// batch in the Credential Endpoint. The presence of this parameter means that the issuer supports more than one
    /// key proof in the proofs parameter in the Credential Request so can issue more than one Verifiable Credential
    /// for the same Credential Dataset in a single request/response.
    pub batch_credential_issuance: Option<BatchCredentialIssuance>,

    /// A non-empty array of objects, where each object contains display properties of a Credential Issuer for a
    /// certain language.
    pub display: Option<VecNonEmpty<IssuerDisplay>>,

    /// Information about the issuer, including its registration certificate.
    pub issuer_info: Option<VecNonEmpty<IssuerInfo>>,

    /// Object that describes specifics of the Credential that the Credential Issuer supports issuance of. This object
    /// contains a list of name/value pairs, where each name is a unique identifier of the supported Credential being
    /// described. This identifier is used in the Credential Offer as defined in Section 4.1.1 to communicate to the
    /// Wallet which Credential is being offered. The value is an object that contains metadata about a specific
    /// Credential.
    #[serde_as(as = "MapPreventDuplicates<_, _>")]
    pub credential_configurations_supported: HashMap<CredentialConfigurationId, CredentialConfiguration>,
}

impl IssuerMetadata {
    pub fn new(
        credential_issuer: IssuerIdentifier,
        endpoints: IssuerEndpoints,
        credential_request_public_key: JwePublicKey,
        batch_size: Option<AtLeastTwoU64>,
        registration_certificate: RegistrationCertificateEnvelope,
        credential_configurations_supported: HashMap<CredentialConfigurationId, CredentialConfiguration>,
    ) -> Self {
        Self {
            credential_issuer,
            authorization_servers: None,
            endpoints,
            credential_request_encryption: Some(CredentialRequestEncryption::new(credential_request_public_key)),
            credential_response_encryption: Some(CredentialResponseEncryption::new_required()),
            batch_credential_issuance: batch_size.map(BatchCredentialIssuance::new),
            display: None,
            issuer_info: Some(vec_nonempty![IssuerInfo::RegistrationCertificate {
                data: registration_certificate,
            }]),
            credential_configurations_supported,
        }
    }

    /// Returns a non-empty slice of authorization servers.
    pub fn authorization_servers(&self) -> VecNonEmpty<&IssuerIdentifier> {
        self.authorization_servers
            .as_ref()
            .map(|servers| servers.nonempty_iter().collect())
            .unwrap_or_else(|| {
                // Per the spec, "If [the authorization_servers] parameter is omitted, the entity
                // providing the Credential Issuer is also acting as the Authorization Server".
                vec_nonempty![&self.credential_issuer]
            })
    }

    /// Returns the maximum batch size that issuer supports. If it does not support batch issuance, this returns 1.
    pub fn batch_size(&self) -> NonZeroU64 {
        self.batch_credential_issuance
            .map(|batch_issuance| batch_issuance.batch_size.into())
            .unwrap_or(NonZeroU64::MIN)
    }
}

impl WellKnownMetadata for IssuerMetadata {
    const PATH: &'static str = "openid-credential-issuer";

    fn issuer_identifier(&self) -> &IssuerIdentifier {
        &self.credential_issuer
    }
}

#[serde_as]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "format")]
pub enum IssuerInfo {
    #[serde(rename = "registration_cert")]
    RegistrationCertificate {
        #[serde_as(as = "TryFromIntoRef<String>")]
        data: RegistrationCertificateEnvelope,
    },

    // Allow the issuer to announce formats that the wallet does not support.
    #[serde(other)]
    Other,
}

#[skip_serializing_none]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignedIssuerMetadataPayload<'a> {
    #[serde(flatten)]
    pub metadata: Cow<'a, IssuerMetadata>,

    // Standard JWT fields.
    // https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#name-signed-metadata
    pub iss: Option<Cow<'a, str>>,
    pub sub: Cow<'a, IssuerIdentifier>,
    pub iat: DateTimeSeconds,
    pub exp: Option<DateTimeSeconds>,
}

impl JwtTyp for SignedIssuerMetadataPayload<'_> {
    const TYP: &'static str = "openidvci-issuer-metadata+jwt";
}

#[skip_serializing_none]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IssuerEndpoints {
    /// URL of the Credential Issuer's Credential Endpoint, as defined in Section 8.2. This URL MUST use the https
    /// scheme and MAY contain port, path, and query parameter components.
    pub credential_endpoint: IssuerUrl,

    /// URL of the Credential Issuer's Nonce Endpoint, as defined in Section 7. This URL MUST use the https scheme and
    /// MAY contain port, path, and query parameter components. If omitted, the Credential Issuer does not require the
    /// use of `c_nonce``.
    pub nonce_endpoint: Option<IssuerUrl>,

    /// URL of the Credential Issuer's Deferred Credential Endpoint, as defined in Section 9. This URL MUST use the
    /// https scheme and MAY contain port, path, and query parameter components. If omitted, the Credential Issuer does
    /// not support the Deferred Credential Endpoint.
    pub deferred_credential_endpoint: Option<IssuerUrl>,

    /// URL of the Credential Issuer's Notification Endpoint, as defined in Section 11. This URL MUST use the https
    /// scheme and MAY contain port, path, and query parameter components. If omitted, the Credential Issuer does not
    /// support the Notification Endpoint.
    pub notification_endpoint: Option<IssuerUrl>,
}

impl IssuerEndpoints {
    pub fn new(credential_endpoint: IssuerUrl, nonce_endpoint: IssuerUrl) -> Self {
        Self {
            credential_endpoint,
            nonce_endpoint: Some(nonce_endpoint),
            deferred_credential_endpoint: None,
            notification_endpoint: None,
        }
    }
}

fn supported_encryption_algorithms() -> NESet<JweEncryptionAlgorithm> {
    NESet::try_from_set(
        EncryptionAlgorithm::VARIANTS
            .iter()
            .copied()
            .map(|algorithm| algorithm.into())
            .collect::<HashSet<_>>(),
    )
    .expect("the EncryptionAlgorithm type has at least one variant")
}

/// Information about whether the Credential Issuer supports encryption of the Credential Request on top of TLS.
#[skip_serializing_none]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CredentialRequestEncryption {
    /// REQUIRED. A JSON Web Key Set, as defined in [RFC7591], that contains one or more public keys, to be used by the
    /// Wallet as an input to a key agreement for encryption of the Credential Request. Each JWK in the set MUST
    /// have a kid (Key ID) parameter that uniquely identifies the key.
    pub jwks: Jwks,

    /// REQUIRED. A non-empty array containing a list of the JWE [RFC7516] encryption algorithms (enc values) [RFC7518]
    /// supported by the Credential Endpoint to decode the Credential Request from a JWT.
    ///
    /// Note that this uses a `NESet`, which makes more sense semantically than a `Vec`.
    pub enc_values_supported: NESet<JweEncryptionAlgorithm>,

    /// OPTIONAL. A non-empty array containing a list of the JWE [RFC7516] compression algorithms (zip values)
    /// [RFC7518] supported by the Credential Endpoint to uncompress the Credential Request after decryption. If
    /// absent then no compression algorithms are supported. The Wallet may use any of the supported compression
    /// algorithm to compress the Credential Request prior to encryption.
    ///
    /// Note that this uses a `HashSet`, which makes more sense semantically than a `Vec`.
    #[serde(default, skip_serializing_if = "HashSet::is_empty")]
    pub zip_values_supported: HashSet<JweCompressionAlgorithm>,

    /// REQUIRED. Boolean value specifying whether the Credential Issuer requires the additional encryption on top of
    /// TLS for the Credential Requests. If the value is true, the Credential Issuer requires encryption for every
    /// Credential Request. If the value is false, the Wallet MAY choose whether it encrypts the request or not.
    pub encryption_required: bool,
}

impl CredentialRequestEncryption {
    pub fn new(public_key: JwePublicKey) -> Self {
        Self {
            jwks: Jwks::new(vec_nonempty![public_key.into()]),
            enc_values_supported: supported_encryption_algorithms(),
            zip_values_supported: HashSet::new(),
            encryption_required: true,
        }
    }
}

/// Information about whether the Credential Issuer supports encryption of the Credential Response on top of TLS.
#[skip_serializing_none]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CredentialResponseEncryption {
    /// REQUIRED. A non-empty array containing a list of the JWE [RFC7516] encryption algorithms (alg values) [RFC7518]
    /// supported by the Credential Endpoint to encode the Credential Response in a JWT.
    ///
    /// Note that this uses a `NESet`, which makes more sense semantically than a `Vec`.
    pub alg_values_supported: NESet<Algorithm>,

    /// REQUIRED. A non-empty array containing a list of the JWE [RFC7516] encryption algorithms (enc values) [RFC7518]
    /// supported by the Credential Endpoint to encode the Credential Response in a JWT
    ///
    /// Note that this uses a `NESet`, which makes more sense semantically than a `Vec`.
    pub enc_values_supported: NESet<JweEncryptionAlgorithm>,

    /// OPTIONAL. A non-empty array containing a list of the JWE [RFC7516] compression algorithms (zip values)
    /// [RFC7518] supported by the Credential Endpoint to compress the Credential Response prior to encryption. If
    /// absent then compression is not supported.
    ///
    /// Note that this uses a `HashSet`, which makes more sense semantically than a `Vec`.
    #[serde(default, skip_serializing_if = "HashSet::is_empty")]
    pub zip_values_supported: HashSet<JweCompressionAlgorithm>,

    /// REQUIRED. Boolean value specifying whether the Credential Issuer requires the additional encryption on top of
    /// TLS for the Credential Response. If the value is true, the Credential Issuer requires encryption for every
    /// Credential Response and therefore the Wallet MUST provide encryption keys in the Credential Request. If the
    /// value is false, the Wallet MAY choose whether it provides encryption keys or not.
    pub encryption_required: bool,
}

impl CredentialResponseEncryption {
    /// Create a [`CredentialResponseEncryption`] that requires Credential Response encryption, supports all key and
    /// encryption algorithms the `jwe` crate supports, but supports no compression algorithms.
    pub fn new_required() -> Self {
        let alg_values_supported = NESet::try_from_set(
            EcdhAlgorithm::VARIANTS
                .iter()
                .copied()
                .map(|algorithm| algorithm.into())
                .collect::<HashSet<_>>(),
        )
        .expect("the EcdhAlgorithm type has at least one variant");

        Self {
            alg_values_supported,
            enc_values_supported: supported_encryption_algorithms(),
            zip_values_supported: HashSet::new(),
            encryption_required: true,
        }
    }
}

#[derive(Debug, thiserror::Error)]
#[error("batch size must be 2 or greater, received: {0}")]
pub struct AtLeastTwoU64Error(NonZeroU64);

#[derive(Debug, Clone, Copy, Into, Serialize, Deserialize)]
#[serde(try_from = "NonZeroU64", into = "NonZeroU64")]
pub struct AtLeastTwoU64(NonZeroU64);

impl AtLeastTwoU64 {
    pub fn try_new(size: NonZeroU64) -> Result<Self, AtLeastTwoU64Error> {
        if size.get() < 2 {
            return Err(AtLeastTwoU64Error(size));
        }

        Ok(Self(size))
    }
}

impl TryFrom<NonZeroU64> for AtLeastTwoU64 {
    type Error = AtLeastTwoU64Error;

    fn try_from(value: NonZeroU64) -> Result<Self, Self::Error> {
        Self::try_new(value)
    }
}

/// Information about the Credential Issuer's support for issuance of multiple Credentials in a batch in the Credential
/// Endpoint. The presence of this parameter means that the issuer supports more than one key proof in the proofs
/// parameter in the Credential Request so can issue more than one Verifiable Credential for the same Credential Dataset
/// in a single request/response.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Constructor)]
pub struct BatchCredentialIssuance {
    // Integer value specifying the maximum array size for the proofs parameter in a Credential Request. It MUST be 2
    // or greater.
    pub batch_size: AtLeastTwoU64,
}

/// Display properties of a Credential Issuer for a certain language.
#[skip_serializing_none]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IssuerDisplay {
    /// A language identifier, and a name in that language.
    #[serde(flatten)]
    pub name_locale: NameLocale,

    /// Object with information about the logo of the Credential Issuer.
    pub logo: Option<Logo>,
}

/// A language identifier, and a name in that language.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NameLocale {
    /// String value of a display name for the Credential Issuer or Credential.
    pub name: Option<String>,

    /// String value that identifies the language of this object represented as a language tag taken from values
    /// defined in BCP47 [RFC5646](https://www.rfc-editor.org/info/rfc5646). There MUST be only one object for each
    /// language identifier.
    pub locale: Option<String>,
}

/// Information about the logo of the Credential Issuer or Credential.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Logo {
    /// String value that contains a URI where the Wallet can obtain the logo. The Wallet needs to determine the
    /// scheme, since the URI value could use the `https:` scheme, the `data:` scheme, etc.
    pub uri: Url,

    /// String value of the alternative text for the logo image.
    pub alt_text: Option<String>,
}

impl From<LogoMetadata> for Logo {
    fn from(value: LogoMetadata) -> Self {
        Self {
            uri: value.uri,
            alt_text: value.alt_text,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum CredentialConfigurationError {
    #[error("invalid SD-JWT claims path pointer in Credential Metadata: {0}")]
    SdJwtClaimPath(#[source] SdJwtClaimsPathPointerError),

    #[error("invalid mdoc claims path pointer in Credential Metadata: {0}")]
    MdocClaimPath(#[source] MdocClaimsPathPointerError),
}

/// Wire format of [`CredentialConfiguration`], of which the claims path pointers in the Credential Metadata are not yet
/// parsed for the format. Parsing them while deserializing [`CredentialFormat`] would make an invalid pointer silently
/// select its untagged `Other` variant.
#[derive(Deserialize)]
struct UncheckedCredentialConfiguration {
    #[serde(flatten)]
    format: UncheckedCredentialFormat,

    scope: Option<Scope>,

    #[serde(flatten)]
    cryptographic_binding: Option<CryptographicBinding>,

    credential_metadata: Option<CredentialMetadata<VecNonEmpty<ClaimPath>>>,
}

/// Wire format of [`CredentialFormat`], without the Credential Metadata.
#[derive(Deserialize)]
#[serde(tag = "format", rename_all = "snake_case")]
enum UncheckedCredentialFormat {
    MsoMdoc {
        doctype: String,
        credential_signing_alg_values_supported: Option<VecNonEmpty<CoseAlgorithmIdentifier>>,
    },
    #[serde(rename = "dc+sd-jwt")]
    SdJwt {
        vct: String,
        credential_signing_alg_values_supported: Option<VecNonEmpty<JwsAlgorithm>>,
        type_metadata_uri: Option<IssuerUrl>,
    },
    #[serde(untagged)]
    Other { format: String },
}

impl TryFrom<UncheckedCredentialConfiguration> for CredentialConfiguration {
    type Error = CredentialConfigurationError;

    fn try_from(value: UncheckedCredentialConfiguration) -> Result<Self, Self::Error> {
        let UncheckedCredentialConfiguration {
            format,
            scope,
            cryptographic_binding,
            credential_metadata,
        } = value;

        let format = match format {
            UncheckedCredentialFormat::MsoMdoc {
                doctype,
                credential_signing_alg_values_supported,
            } => CredentialFormat::MsoMdoc {
                doctype,
                credential_signing_alg_values_supported,
                credential_metadata: credential_metadata
                    .map(|metadata| metadata.try_map_paths(MdocClaimsPathPointer::try_from))
                    .transpose()
                    .map_err(CredentialConfigurationError::MdocClaimPath)?,
            },
            UncheckedCredentialFormat::SdJwt {
                vct,
                credential_signing_alg_values_supported,
                type_metadata_uri,
            } => CredentialFormat::SdJwt {
                vct,
                credential_signing_alg_values_supported,
                type_metadata_uri,
                credential_metadata: credential_metadata
                    .map(|metadata| metadata.try_map_paths(SdJwtClaimsPathPointer::try_from))
                    .transpose()
                    .map_err(CredentialConfigurationError::SdJwtClaimPath)?,
            },
            // The Credential Metadata of an unsupported format is not used.
            UncheckedCredentialFormat::Other { format } => CredentialFormat::Other { format },
        };

        Ok(Self {
            format,
            scope,
            cryptographic_binding,
        })
    }
}

/// Metadata about a specific Credential.
#[skip_serializing_none]
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(try_from = "UncheckedCredentialConfiguration")]
pub struct CredentialConfiguration {
    /// The format of this Credential, i.e., `jwt_vc_json` or `ldp_vc`. Depending on the format value, the object
    /// contains further elements defining the type and (optionally) particular claims the Credential MAY contain and
    /// information about how to display the Credential.
    #[serde(flatten)]
    pub format: CredentialFormat,

    /// A JSON string identifying the scope value that this Credential Issuer supports for this particular Credential.
    /// The value can be the same across multiple `credential_configurations_supported` objects. The Authorization
    /// Server MUST be able to uniquely identify the Credential Issuer based on the scope value. The Wallet can use
    /// this value in the Authorization Request as defined in Section 5.1.2. Scope values in this Credential Issuer
    /// metadata MAY duplicate those in the `scopes_supported` parameter of the Authorization Server. If scope is
    /// absent, the only way to request the Credential is using authorization_details [RFC9396] - in this case, the
    /// OAuth Authorization Server metadata for one of the Authorization Servers found from the Credential Issuer's
    /// Metadata must contain an `authorization_details_types_supported` that contains `openid_credential`.
    pub scope: Option<Scope>,

    /// Combines the presence or absence of the `cryptographic_binding_methods_supported` and `proof_types_supported`
    /// fields.
    #[serde(flatten)]
    pub cryptographic_binding: Option<CryptographicBinding>,
}

impl CredentialConfiguration {
    pub fn new_mdoc_ecdsa_p256_sha256(
        doctype: String,
        scope: Scope,
        credential_metadata: CredentialMetadata<MdocClaimsPathPointer>,
    ) -> Self {
        Self {
            format: CredentialFormat::new_mdoc_ecdsa_p256_sha256(doctype, credential_metadata),
            scope: Some(scope),
            cryptographic_binding: Some(CryptographicBinding::new_mdoc_ecdsa_p256_sha256()),
        }
    }

    pub fn new_sd_jwt_ecdsa_p256_sha256(
        vct: String,
        scope: Scope,
        credential_metadata: CredentialMetadata<SdJwtClaimsPathPointer>,
        type_metadata_uri: Option<IssuerUrl>,
    ) -> Self {
        Self {
            format: CredentialFormat::new_sd_jwt_ecdsa_p256_sha256(vct, credential_metadata, type_metadata_uri),
            scope: Some(scope),
            cryptographic_binding: Some(CryptographicBinding::new_sd_jwt_ecdsa_p256_sha256()),
        }
    }
}

/// Format of a Credential, i.e., `jwt_vc_json` or `ldp_vc`. Depending on the format value, the object contains further
/// elements defining the type and (optionally) particular claims the Credential MAY contain and information about how
/// to display the Credential.
#[skip_serializing_none]
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "format", rename_all = "snake_case")]
pub enum CredentialFormat {
    /// Mobile Documents or mdocs (ISO/IEC 18013).
    MsoMdoc {
        /// String identifying the Credential type, as defined in [ISO.18013-5].
        doctype: String,

        /// A non-empty array of algorithm identifiers that identify the algorithms that the Issuer uses to sign the
        /// issued Credential. Cryptographic algorithm identifiers used in the
        /// `credential_signing_alg_values_supported` parameter correspond to the numeric COSE algorithm
        /// identifiers used to secure the IssuerAuth COSE structure, as defined in [ISO.18013-5].
        credential_signing_alg_values_supported: Option<VecNonEmpty<CoseAlgorithmIdentifier>>,

        /// Object containing information relevant to the usage and display of issued Credentials. Credential
        /// Format-specific mechanisms can overwrite the information in this object to convey Credential metadata.
        /// Format-specific mechanisms, such as SD-JWT VC display metadata are always preferred by the Wallet over the
        /// information in this object, which serves as the default fallback. This is part of the format, as the claims
        /// path pointers in it depend on the format.
        credential_metadata: Option<CredentialMetadata<MdocClaimsPathPointer>>,
    },

    /// IETF SD-JWT VC.
    #[serde(rename = "dc+sd-jwt")]
    SdJwt {
        /// String designating the type of the Credential, as defined in [I-D.ietf-oauth-sd-jwt-vc].
        vct: String,

        /// A non-empty array of algorithm identifiers that identify the algorithms that the Issuer uses to sign the
        /// issued Credential. Cryptographic algorithm identifiers used in the
        /// `credential_signing_alg_values_supported` parameter are case sensitive strings and SHOULD be one of
        /// those JWS Algorithm Names defined in [IANA.JOSE].
        credential_signing_alg_values_supported: Option<VecNonEmpty<JwsAlgorithm>>,

        /// URL to the SD-JWT VC Type Metadata document for this credential. The URI MUST start with the Credential
        /// Issuer's identifier.
        type_metadata_uri: Option<IssuerUrl>,

        /// Object containing information relevant to the usage and display of issued Credentials. Credential
        /// Format-specific mechanisms can overwrite the information in this object to convey Credential metadata.
        /// Format-specific mechanisms, such as SD-JWT VC display metadata are always preferred by the Wallet over the
        /// information in this object, which serves as the default fallback. This is part of the format, as the claims
        /// path pointers in it depend on the format.
        credential_metadata: Option<CredentialMetadata<SdJwtClaimsPathPointer>>,
    },

    // Allow the issuer to announce formats that the wallet doesn't support.
    #[serde(untagged)]
    // Unfortunately serde does not allow us to capture just the format.
    Other { format: String },
}

impl CredentialFormat {
    pub fn is_supported(&self) -> bool {
        !matches!(self, Self::Other { .. })
    }

    pub fn attestation_type(&self) -> Option<&str> {
        match self {
            Self::MsoMdoc { doctype, .. } => Some(doctype),
            Self::SdJwt { vct, .. } => Some(vct),
            Self::Other { .. } => None,
        }
    }

    pub fn format(&self) -> Option<Format> {
        match self {
            Self::MsoMdoc { .. } => Some(Format::MsoMdoc),
            Self::SdJwt { .. } => Some(Format::SdJwt),
            Self::Other { .. } => None,
        }
    }

    pub fn credential_kind_ref(&self) -> Option<CredentialKindRef<'_>> {
        match self {
            Self::MsoMdoc { doctype, .. } => Some(CredentialKindRef::new(Format::MsoMdoc, doctype)),
            Self::SdJwt { vct, .. } => Some(CredentialKindRef::new(Format::SdJwt, vct)),
            Self::Other { .. } => None,
        }
    }

    fn new_mdoc_ecdsa_p256_sha256(
        doctype: String,
        credential_metadata: CredentialMetadata<MdocClaimsPathPointer>,
    ) -> Self {
        Self::MsoMdoc {
            doctype,
            credential_signing_alg_values_supported: Some(vec_nonempty![iana::Algorithm::ESP256.into()]),
            credential_metadata: Some(credential_metadata),
        }
    }

    fn new_sd_jwt_ecdsa_p256_sha256(
        vct: String,
        credential_metadata: CredentialMetadata<SdJwtClaimsPathPointer>,
        type_metadata_uri: Option<IssuerUrl>,
    ) -> Self {
        Self::SdJwt {
            vct,
            credential_signing_alg_values_supported: Some(vec_nonempty![JwsAlgorithm::Known(jwt::Algorithm::ES256)]),
            type_metadata_uri,
            credential_metadata: Some(credential_metadata),
        }
    }
}

#[serde_as]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CryptographicBinding {
    /// A non-empty array of case sensitive strings that identify the representation of the cryptographic key material
    /// that the issued Credential is bound to, as defined in Section 8.1. It MUST be present when Cryptographic Key
    /// Binding is required for a Credential, and omitted otherwise. If absent, Cryptographic Key Binding is not
    /// required for this credential.
    pub cryptographic_binding_methods_supported: VecNonEmpty<CryptographicBindingMethod>,

    /// Object that describes specifics of the key proof(s) that the Credential Issuer supports. It MUST be present if
    /// `cryptographic_binding_methods_supported` is present, and omitted otherwise. If absent, the Wallet is not
    /// required to supply proofs when requesting this credential. This object contains a list of name/value pairs,
    /// where each name is a unique identifier of the supported proof type(s).
    #[serde_as(as = "MapPreventDuplicates<_, _>")]
    pub proof_types_supported: HashMap<ProofType, ProofMetadata>,
}

impl CryptographicBinding {
    fn new_mdoc_ecdsa_p256_sha256() -> Self {
        Self::new_ecdsa_p256_sha256(CryptographicBindingMethod::CoseKey)
    }

    fn new_sd_jwt_ecdsa_p256_sha256() -> Self {
        Self::new_ecdsa_p256_sha256(CryptographicBindingMethod::Jwk)
    }

    fn new_ecdsa_p256_sha256(binding_method: CryptographicBindingMethod) -> Self {
        // Even though support for both the `attestation` and `jwt` proof types is mandatory, we decide to only
        // implement the `attestation` proof type here, as this Issuer implementation need not be fully compliant.
        // The `jwt` proof type does not add significant additional benefits over the `attestation` proof type.
        Self {
            cryptographic_binding_methods_supported: vec_nonempty![binding_method],
            proof_types_supported: HashMap::from([(ProofType::Attestation, ProofMetadata::new_ecdsa_p256_sha256())]),
        }
    }
}

/// Identifiers the representation of the cryptographic key material that the issued Credential is bound to, as defined
/// in Section 8.1. It MUST be present when Cryptographic Key Binding is required for a Credential, and omitted
/// otherwise. If absent, Cryptographic Key Binding is not required for this credential. Support for keys in JWK format
/// [RFC7517] is indicated by the value `jwk`. Support for keys expressed as a COSE Key object [RFC8152] (for example,
/// used in [ISO.18013-5]) is indicated by the value `cose_key`. When the Cryptographic Key Binding method is a DID,
/// valid values are a `did:` prefix followed by a method-name using a syntax as defined in Section 3.1 of [DID-Core],
/// but without a `:` and method-specific-id. For example, support for the DID method with a method-name "example" would
/// be represented by `did:example`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CryptographicBindingMethod {
    Jwk,
    CoseKey,

    // Allow the issuer to announce methods that the wallet doesn't support.
    #[serde(untagged)]
    Other(String),
}

/// A proof type communicates a proof of cryptographic key material used for binding a Credential in the Credential
/// Request.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProofType {
    Attestation,

    // Allow the issuer to announce types that the wallet doesn't support.
    #[serde(untagged)]
    Other(String),
}

/// Metadata of an individual key proof that the Credential Issuer supports.
#[skip_serializing_none]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProofMetadata {
    /// A non-empty array of algorithm identifiers that the Issuer supports for this proof type. The Wallet uses one of
    /// them to sign the proof. For the `jwt` and `attestation` proof types cryptographic algorithm identifiers are
    /// case sensitive strings and SHOULD be one of those defined in [IANA.JOSE].
    pub proof_signing_alg_values_supported: VecNonEmpty<JwsAlgorithm>,

    /// Object that describes the requirement for key attestations as described in Appendix D, which the Credential
    /// Issuer expects the Wallet to send within the proof(s) of the Credential Request. If the Credential Issuer does
    /// not require a key attestation, this parameter MUST NOT be present in the metadata.
    pub key_attestations_required: Option<KeyAttestationsRequired>,
}

impl ProofMetadata {
    fn new_ecdsa_p256_sha256() -> Self {
        Self {
            proof_signing_alg_values_supported: vec_nonempty![JwsAlgorithm::Known(jwt::Algorithm::ES256)],
            key_attestations_required: Some(KeyAttestationsRequired {
                key_storage: HashSet::from([AttackPotentialResistance::Iso18045High]),
                user_authentication: HashSet::from([AttackPotentialResistance::Iso18045High]),
            }),
        }
    }
}

/// Requirement for key attestations as described in Appendix D, which the Credential Issuer expects the Wallet to send
/// within the proof(s) of the Credential Request. If the Credential Issuer does not require a key attestation, this
/// parameter MUST NOT be present in the metadata. If both `key_storage` and `user_authentication` parameters are
/// absent, the `key_attestations_required` parameter may be empty, indicating a key attestation is needed without
/// additional constraints.
#[skip_serializing_none]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyAttestationsRequired {
    /// OPTIONAL. A non-empty array defining values specified in Appendix D.2 accepted by the Credential Issuer.
    #[serde(default, skip_serializing_if = "HashSet::is_empty")]
    pub key_storage: HashSet<AttackPotentialResistance>,

    /// OPTIONAL. A non-empty array defining values specified in Appendix D.2 accepted by the Credential Issuer.
    #[serde(default, skip_serializing_if = "HashSet::is_empty")]
    pub user_authentication: HashSet<AttackPotentialResistance>,
}

/// Information relevant to the usage and display of issued Credentials. Credential Format-specific mechanisms can
/// overwrite the information in this object to convey Credential metadata. Format-specific mechanisms, such as
/// SD-JWT VC display metadata are always preferred by the Wallet over the information in this object, which serves
/// as the default fallback.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CredentialMetadata<P> {
    /// A non-empty array of objects, where each object contains the display properties of the supported Credential
    /// for a certain language.
    pub display: Option<VecNonEmpty<CredentialDisplay>>,

    /// A non-empty array of claims description objects as defined in Appendix B.2.
    pub claims: Option<VecNonEmpty<CredentialClaim<P>>>,
}

#[cfg(any(test, feature = "test"))]
mod example_constructors {
    use attestation_data::metadata::AttestationClaims;
    use attestation_types::claim_path::MdocClaimsPathPointer;
    use attestation_types::claim_path::SdJwtClaimsPathPointer;
    use itertools::Itertools;
    use sd_jwt_vc_metadata::NormalizedTypeMetadata;
    use utils::vec_nonempty;

    use super::BackgroundImage;
    use super::CredentialClaim;
    use super::CredentialDisplay;
    use super::CredentialMetadata;
    use super::Logo;
    use super::NameLocale;

    /// A single transparent pixel, as a PNG.
    const PIXEL_PNG_DATA_URI: &str =
        "data:image/png;base64,\
         iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=";

    fn example_claim(keys: &[&str], mandatory: bool) -> CredentialClaim<SdJwtClaimsPathPointer> {
        CredentialClaim {
            path: SdJwtClaimsPathPointer::from_keys(keys),
            mandatory,
            display: Some(vec_nonempty![NameLocale {
                name: Some(format!("label for {}", keys.join("."))),
                locale: Some(String::from("en")),
            }]),
        }
    }

    impl CredentialMetadata<SdJwtClaimsPathPointer> {
        /// Example Credential Metadata that populates every display property, including images, so that it covers the
        /// full conversion to presentation components.
        pub fn new_full_example() -> Self {
            Self {
                display: Some(vec_nonempty![CredentialDisplay {
                    name_locale: NameLocale {
                        name: Some(String::from("Example credential")),
                        locale: Some(String::from("en")),
                    },
                    logo: Some(Logo {
                        uri: PIXEL_PNG_DATA_URI.parse().unwrap(),
                        alt_text: Some(String::from("a single pixel")),
                    }),
                    description: Some(String::from("An example")),
                    background_color: Some(String::from("#FFFFFF")),
                    background_image: Some(BackgroundImage {
                        uri: PIXEL_PNG_DATA_URI.parse().unwrap(),
                    }),
                    text_color: Some(String::from("#000000")),
                }]),
                claims: Some(vec_nonempty![
                    example_claim(&["birth_date"], true),
                    example_claim(&["place_of_birth", "locality"], false),
                ]),
            }
        }

        pub fn new_example(claim_names: &[&str]) -> Self {
            Self::new_example_with_paths(
                claim_names
                    .iter()
                    .map(|name| SdJwtClaimsPathPointer::from_keys(&[name])),
            )
        }
    }

    impl CredentialMetadata<MdocClaimsPathPointer> {
        /// Example mdoc Credential Metadata describing the same claims as `type_metadata`. This lets a test that
        /// covers both formats derive the mdoc metadata from the Type Metadata it already has, instead of maintaining a
        /// second list of claim names by hand. Since mdoc fields cannot be nested, this takes only the last element of
        /// the claim paths.
        pub fn new_mdoc_example_from_type_metadata(name_space: &str, type_metadata: &NormalizedTypeMetadata) -> Self {
            let claim_names = type_metadata
                .claim_constraints()
                .filter_map(|claim| claim.key_path().map(|path| path.last().to_string()))
                .collect_vec();

            Self::new_mdoc_example(name_space, &claim_names.iter().map(String::as_str).collect_vec())
        }

        pub fn new_mdoc_example(name_space: &str, claim_names: &[&str]) -> Self {
            Self::new_example_with_paths(
                claim_names
                    .iter()
                    .map(|name| MdocClaimsPathPointer::new(String::from(name_space), String::from(*name), Vec::new())),
            )
        }
    }

    impl<P> CredentialMetadata<P> {
        fn new_example_with_paths(paths: impl Iterator<Item = P>) -> Self {
            Self {
                display: Some(vec_nonempty![CredentialDisplay {
                    name_locale: NameLocale {
                        name: Some(String::from("Example credential")),
                        locale: Some(String::from("en")),
                    },
                    logo: None,
                    description: None,
                    background_color: None,
                    background_image: None,
                    text_color: None,
                }]),
                claims: paths
                    .map(|path| CredentialClaim {
                        path,
                        mandatory: false,
                        display: None,
                    })
                    .collect_vec()
                    .try_into()
                    .ok(),
            }
        }
    }
}

/// Display properties of a supported Credential for a certain language.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CredentialDisplay {
    /// A language identifier, and a name in that language.
    #[serde(flatten)]
    pub name_locale: NameLocale,

    /// Object with information about the logo of the Credential.
    pub logo: Option<Logo>,

    /// String value of a description of the Credential.
    pub description: Option<String>,

    /// String value of a background color of the Credential represented as numerical color values defined in CSS Color
    /// Module Level 3 [CSS-Color].
    pub background_color: Option<String>,

    /// Object with information about the background image of the Credential.
    pub background_image: Option<BackgroundImage>,

    /// String value of a text color of the Credential represented as numerical color values defined in CSS Color
    /// Module Level 3 [CSS-Color].
    pub text_color: Option<String>,
}

impl From<DisplayMetadata> for CredentialDisplay {
    fn from(value: DisplayMetadata) -> Self {
        let (logo, background_image, background_color, text_color) = match value.rendering {
            Some(RenderingMetadata::Simple {
                logo,
                background_image,
                background_color,
                text_color,
            }) => (logo, background_image, background_color, text_color),
            Some(RenderingMetadata::SvgTemplates) | None => (None, None, None, None),
        };

        Self {
            name_locale: NameLocale {
                name: Some(value.name),
                locale: Some(value.locale),
            },
            logo: logo.map(Logo::from),
            description: value.description,
            background_color,
            background_image: background_image.map(BackgroundImage::from),
            text_color,
        }
    }
}

/// Information about the background image of the Credential.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackgroundImage {
    /// String value that contains a URI where the Wallet can obtain the background image of the Credential from the
    /// Credential Issuer. The Wallet needs to determine the scheme, since the URI value could use the `https:` scheme,
    /// the `data:` scheme, etc.
    pub uri: Url,
}

impl From<BackgroundImageMetadata> for BackgroundImage {
    fn from(value: BackgroundImageMetadata) -> Self {
        Self { uri: value.uri }
    }
}

const fn bool_value<const B: bool>() -> bool {
    B
}

/// A claims description object as used in the Credential Issuer metadata is an object used to describe how a certain
/// claim in the Credential is displayed to the End-User.
#[skip_serializing_none]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CredentialClaim<P> {
    /// The value MUST be a non-empty array representing a claims path pointer that specifies the path to a claim
    /// within the credential, as defined in Appendix C.
    pub path: P,

    /// Boolean which, when set to `true`, indicates that the Credential Issuer will always include this claim in the
    /// issued Credential. If set to `false`, the claim is not included in the issued Credential if the wallet did not
    /// request the inclusion of the claim, and/or if the Credential Issuer chose to not include the claim. If the
    /// mandatory parameter is omitted, the default value is `false`.
    #[serde(default = "bool_value::<false>", skip_serializing_if = "<&bool>::not")]
    pub mandatory: bool,

    /// A non-empty array of objects, where each object contains display properties of a certain claim in the
    /// Credential for a certain language.
    pub display: Option<VecNonEmpty<NameLocale>>,
}

impl From<ClaimMetadata> for CredentialClaim<SdJwtClaimsPathPointer> {
    fn from(value: ClaimMetadata) -> Self {
        let display = value
            .display
            .into_iter()
            .map(|display| NameLocale {
                name: Some(display.label),
                locale: Some(display.locale),
            })
            .collect_vec()
            .try_into()
            .ok();

        Self {
            path: value.path,
            mandatory: value.mandatory,
            display,
        }
    }
}

/// Derive Credential Metadata from SD-JWT VC Type Metadata, so that it can be published alongside the Type Metadata for
/// wallets that only support the former. Note that some properties of the Type Metadata have no equivalent in
/// Credential Metadata and are therefore omitted: the summary, rendering by SVG template, claim descriptions, selective
/// disclosure and `svg_id`.
impl From<&NormalizedTypeMetadata> for CredentialMetadata<SdJwtClaimsPathPointer> {
    fn from(value: &NormalizedTypeMetadata) -> Self {
        let display = value
            .display()
            .iter()
            .cloned()
            .map(CredentialDisplay::from)
            .collect_vec()
            .try_into()
            .ok();

        let claims = value
            .claims()
            .iter()
            .cloned()
            .map(CredentialClaim::from)
            .collect_vec()
            .try_into()
            .ok();

        Self { display, claims }
    }
}

impl<P> CredentialMetadata<P> {
    fn claim_descriptions(&self) -> impl Iterator<Item = &CredentialClaim<P>> {
        self.claims.iter().flat_map(|claims| claims.iter())
    }

    /// Convert the claims path pointers of all claims, failing on the first one that cannot be converted.
    fn try_map_paths<Q, E>(self, mut f: impl FnMut(P) -> Result<Q, E>) -> Result<CredentialMetadata<Q>, E> {
        let Self { display, claims } = self;

        let claims = claims
            .map(|claims| {
                claims
                    .into_nonempty_iter()
                    .map(|claim| {
                        Ok(CredentialClaim {
                            path: f(claim.path)?,
                            mandatory: claim.mandatory,
                            display: claim.display,
                        })
                    })
                    .collect::<Result<VecNonEmpty<_>, _>>()
            })
            .transpose()?;

        Ok(CredentialMetadata { display, claims })
    }
}

impl<P: TypedClaimsPathPointer> AttestationClaims for CredentialMetadata<P> {
    fn claim_constraints(&self) -> impl Iterator<Item = ClaimConstraint<'_>> {
        self.claim_descriptions().map(|claim| ClaimConstraint {
            path: Cow::Owned(claim.path.to_vec_nonempty()),
            mandatory: claim.mandatory,
        })
    }
}

/// [`CredentialMetadata`] of a Credential in a supported format, which determines the type of its claims path pointers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormatCredentialMetadata {
    MsoMdoc(CredentialMetadata<MdocClaimsPathPointer>),
    SdJwt(CredentialMetadata<SdJwtClaimsPathPointer>),
}

impl AttestationClaims for FormatCredentialMetadata {
    fn claim_constraints(&self) -> impl Iterator<Item = ClaimConstraint<'_>> {
        match self {
            Self::MsoMdoc(metadata) => Either::Left(metadata.claim_constraints()),
            Self::SdJwt(metadata) => Either::Right(metadata.claim_constraints()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;
    use std::borrow::Cow;
    use std::collections::HashMap;
    use std::collections::HashSet;

    use attestation_data::attributes::Attribute;
    use attestation_data::attributes::Attributes;
    use attestation_data::attributes::AttributesError;
    use attestation_data::metadata::AttestationClaims;
    use attestation_data::registration_certificate::mock::MockRegistrationCertificateAuthority;
    use attestation_types::claim_path::ClaimPath;
    use attestation_types::claim_path::SdJwtClaimsPathPointer;
    use base64::prelude::*;
    use chrono::DateTime;
    use coset::iana;
    use crypto::server_keys::generate::Ca;
    use dcql::Query;
    use jwe::algorithm::CompressionAlgorithm;
    use jwe::algorithm::EncryptionAlgorithm;
    use jwk_simple::Algorithm;
    use jwk_simple::KeyParams;
    use jwt::VerifiedJwt;
    use oauth::issuer_identifier::IssuerIdentifier;
    use oauth::issuer_identifier::IssuerUrl;
    use rstest::rstest;
    use sd_jwt_vc_metadata::NormalizedTypeMetadata;
    use sd_jwt_vc_metadata::UncheckedTypeMetadata;
    use serde_json::Value;
    use serde_json::json;
    use utils::vec_nonempty;

    use super::BackgroundImage;
    use super::CoseAlgorithmIdentifier;
    use super::CredentialClaim;
    use super::CredentialConfiguration;
    use super::CredentialConfigurationError;
    use super::CredentialDisplay;
    use super::CredentialFormat;
    use super::CredentialMetadata;
    use super::CryptographicBindingMethod;
    use super::IssuerInfo;
    use super::IssuerMetadata;
    use super::JoinCredentialConfigurationId;
    use super::JwsAlgorithm;
    use super::Logo;
    use super::NameLocale;
    use super::SignedIssuerMetadataPayload;
    use super::UncheckedCredentialConfiguration;
    use crate::jwe::JweCompressionAlgorithm;

    #[derive(Clone, Copy)]
    enum RegistrationCertificateFormat {
        Jwt,
        Cwt,
    }

    fn registration_certificate(format: RegistrationCertificateFormat) -> Vec<u8> {
        let access_key_pair = Ca::generate_wrpac_mock_ca()
            .unwrap()
            .generate_wrpac_issuer_mock()
            .unwrap();
        let authority = MockRegistrationCertificateAuthority::new();
        let query = Query::new_mock_mdoc_pid_example();

        match format {
            RegistrationCertificateFormat::Jwt => authority.issue_jwt(access_key_pair.certificate(), query),
            RegistrationCertificateFormat::Cwt => authority.issue_cwt(access_key_pair.certificate(), query),
        }
    }

    fn issuer_metadata_json() -> Value {
        json!({
            "credential_issuer": "https://issuer.example.com",
            "credential_endpoint": "https://issuer.example.com/credential",
            "credential_configurations_supported": {},
        })
    }

    #[rstest]
    #[case::jwt(RegistrationCertificateFormat::Jwt)]
    #[case::cwt(RegistrationCertificateFormat::Cwt)]
    fn test_issuer_info_registration_certificate_roundtrip(#[case] format: RegistrationCertificateFormat) {
        let certificate = registration_certificate(format);
        let mut expected_json = issuer_metadata_json();
        expected_json["issuer_info"] = json!([{
            "format": "registration_cert",
            "data": BASE64_URL_SAFE_NO_PAD.encode(&certificate),
        }]);

        let metadata: IssuerMetadata = serde_json::from_value(expected_json.clone()).unwrap();
        assert_eq!(serde_json::to_value(&metadata).unwrap(), expected_json);
        assert_matches!(
            metadata.issuer_info.as_ref().unwrap().first(),
            IssuerInfo::RegistrationCertificate { data } if data.to_vec().unwrap() == certificate
        );

        let payload = SignedIssuerMetadataPayload {
            sub: Cow::Owned(metadata.credential_issuer.clone()),
            metadata: Cow::Owned(metadata),
            iss: None,
            iat: DateTime::from_timestamp_secs(1516239022).unwrap().into(),
            exp: None,
        };
        expected_json["sub"] = expected_json["credential_issuer"].clone();
        expected_json["iat"] = json!(1516239022);
        assert_eq!(serde_json::to_value(&payload).unwrap(), expected_json);

        let deserialized: SignedIssuerMetadataPayload = serde_json::from_value(expected_json.clone()).unwrap();
        assert_eq!(serde_json::to_value(deserialized).unwrap(), expected_json);
    }

    #[test]
    fn test_issuer_metadata_without_issuer_info() {
        let expected_json = issuer_metadata_json();
        let metadata: IssuerMetadata = serde_json::from_value(expected_json.clone()).unwrap();

        assert!(metadata.issuer_info.is_none());
        assert_eq!(serde_json::to_value(metadata).unwrap(), expected_json);
    }

    #[test]
    fn test_issuer_metadata_rejects_empty_issuer_info() {
        let mut metadata_json = issuer_metadata_json();
        metadata_json["issuer_info"] = json!([]);

        assert!(serde_json::from_value::<IssuerMetadata>(metadata_json).is_err());
    }

    #[test]
    fn test_issuer_info_accepts_unknown_format_alongside_registration_certificate() {
        let certificate = registration_certificate(RegistrationCertificateFormat::Jwt);
        let mut metadata_json = issuer_metadata_json();
        metadata_json["issuer_info"] = json!([
            { "format": "other_format", "data": { "future": "data" } },
            { "format": "registration_cert", "data": BASE64_URL_SAFE_NO_PAD.encode(&certificate) },
        ]);

        let metadata: IssuerMetadata = serde_json::from_value(metadata_json).unwrap();
        let mut info = metadata.issuer_info.unwrap().into_iter();
        assert_matches!(info.next(), Some(IssuerInfo::Other));
        assert_matches!(
            info.next(),
            Some(IssuerInfo::RegistrationCertificate { data }) if data.to_vec().unwrap() == certificate
        );
        assert!(info.next().is_none());
    }

    #[rstest]
    #[case::missing_data(json!({ "format": "registration_cert" }))]
    #[case::invalid_data_type(json!({ "format": "registration_cert", "data": 42 }))]
    #[case::invalid_base64(json!({ "format": "registration_cert", "data": "***" }))]
    #[case::invalid_envelope(json!({
        "format": "registration_cert",
        "data": BASE64_URL_SAFE_NO_PAD.encode(b"not a registration certificate"),
    }))]
    fn test_issuer_info_rejects_malformed_registration_certificate(#[case] malformed_entry: Value) {
        let certificate = registration_certificate(RegistrationCertificateFormat::Jwt);
        let mut metadata_json = issuer_metadata_json();
        metadata_json["issuer_info"] = json!([
            { "format": "other_format", "data": { "future": "data" } },
            { "format": "registration_cert", "data": BASE64_URL_SAFE_NO_PAD.encode(certificate) },
            malformed_entry,
        ]);

        assert!(serde_json::from_value::<IssuerMetadata>(metadata_json).is_err());
    }

    #[test]
    fn test_sd_jwt_issuer_metadata_deserialization() {
        // Source: https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#appendix-I.1-4
        // Note: the `credential_request_encryption` format in the (non-normative) example from the spec doesn't match
        // the normative text from the spec
        // (https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#section-12.2.4-2.7.1). For that
        // reason, the example below has been changed to adhere to [RFC7591].
        let example_json = json!({
            "credential_issuer": "https://credential-issuer.example.com",
            "authorization_servers": [
                "https://server.example.com"
            ],
            "credential_endpoint": "https://credential-issuer.example.com/credential",
            "nonce_endpoint": "https://credential-issuer.example.com/nonce",
            "deferred_credential_endpoint": "https://credential-issuer.example.com/deferred_credential",
            "notification_endpoint": "https://credential-issuer.example.com/notification",
            "credential_request_encryption": {
                "jwks": {
                    "keys": [
                        {
                            "kty":"EC", "kid":"ac", "use":"enc", "crv":"P-256", "alg":"ECDH-ES",
                            "x":"YO4epjifD-KWeq1sL2tNmm36BhXnkJ0He-WqMYrp9Fk",
                            "y":"Hekpm0zfK7C-YccH5iBjcIXgf6YdUvNUac_0At55Okk"
                        }
                    ]
                },
                "enc_values_supported": ["A128GCM"],
                "zip_values_supported": ["DEF"],
                "encryption_required": true
            },
            "credential_response_encryption": {
                "alg_values_supported": ["ECDH-ES"],
                "enc_values_supported": ["A128GCM"],
                "zip_values_supported": ["DEF"],
                "encryption_required": true
            },
            "batch_credential_issuance": {
                "batch_size": 10
            },
            "display": [
                {
                    "name": "Example University",
                    "locale": "en-US",
                    "logo": {
                        "uri": "https://university.example.edu/public/logo.png",
                        "alt_text":"a square logo of a university"
                    }
                },
                {
                    "name": "Example Université",
                    "locale": "fr-FR",
                    "logo": {
                        "uri": "https://university.example.edu/public/logo.png",
                        "alt_text":"Un logo universitaire carré"
                    }
                }
            ],
            "credential_configurations_supported": {
                "SD_JWT_VC_example_in_OpenID4VCI": {
                    "format": "dc+sd-jwt",
                    "scope": "SD_JWT_VC_example_in_OpenID4VCI",
                    "credential_signing_alg_values_supported": ["ES256"],
                    "cryptographic_binding_methods_supported": ["jwk"],
                    "proof_types_supported": {
                        "jwt": {
                            "proof_signing_alg_values_supported": ["ES256"],
                            "key_attestations_required": {
                                "key_storage": ["iso_18045_moderate"],
                                "user_authentication": ["iso_18045_moderate"]
                            }
                        }
                    },
                    "vct": "SD_JWT_VC_example_in_OpenID4VCI",
                    "credential_metadata": {
                        "display": [
                            {
                                "name": "IdentityCredential",
                                "locale": "en-US",
                                "logo": {
                                    "uri": "https://university.example.edu/public/logo_credential.png",
                                    "alt_text": "a square logo of a university credential"
                                },
                                "description": "A credential that signals the membership of a university",
                                "background_color": "#12107c",
                                "text_color": "#FFFFFF"
                            }
                        ],
                        "claims": [
                            {
                                "path": ["given_name"],
                                "display": [
                                    {
                                        "name": "Given Name",
                                        "locale": "en-US"
                                    },
                                    {
                                        "name": "Vorname",
                                        "locale": "de-DE"
                                    }
                                ]
                            },
                            {
                                "path": ["family_name"],
                                "display": [
                                    {
                                        "name": "Surname",
                                        "locale": "en-US"
                                    },
                                    {
                                        "name": "Nachname",
                                        "locale": "de-DE"
                                    }
                                ]
                            },
                            {"path": ["email"]},
                            {"path": ["phone_number"]},
                            {
                                "path": ["address"],
                                "display": [
                                    {
                                        "name": "Place of residence",
                                        "locale": "en-US"
                                    },
                                    {
                                        "name": "Wohnsitz",
                                        "locale": "de-DE"
                                    }
                                ]
                            },
                            {"path": ["address", "street_address"]},
                            {"path": ["address", "locality"]},
                            {"path": ["address", "region"]},
                            {"path": ["address", "country"]},
                            {"path": ["birthdate"]},
                            {"path": ["is_over_18"]},
                            {"path": ["is_over_21"]},
                            {"path": ["is_over_65"]}
                        ]
                    }
                }
            }
        });

        let metadata = serde_json::from_value::<IssuerMetadata>(example_json.clone())
            .expect("deserializing IssuerMetadata from example JSON should succeed");

        assert_example_metadata(&metadata, 10, true, true, true, true);

        let serialized_metadata =
            serde_json::to_value(metadata).expect("serializing IssuerMetadata to JSON should succeed");
        assert_eq!(serialized_metadata, example_json);
    }

    fn assert_example_metadata(
        metadata: &IssuerMetadata,
        batch_size: u64,
        has_nonce_endpoint: bool,
        has_request_encryption: bool,
        supports_zip_algorithms: bool,
        has_display_logo: bool,
    ) {
        assert_eq!(
            metadata.credential_issuer.as_ref(),
            "https://credential-issuer.example.com"
        );
        assert_eq!(
            metadata.endpoints.credential_endpoint.as_ref().as_ref().as_str(),
            "https://credential-issuer.example.com/credential"
        );
        assert_eq!(
            metadata
                .endpoints
                .nonce_endpoint
                .as_ref()
                .map(|url| url.as_ref().as_ref().as_str()),
            has_nonce_endpoint.then_some("https://credential-issuer.example.com/nonce")
        );

        if has_request_encryption {
            let request_encryption = metadata
                .credential_request_encryption
                .as_ref()
                .expect("IssuerMetadata should contain CredentialRequestEncryption");
            assert_eq!(request_encryption.jwks.keys.len().get(), 1);
            assert_matches!(request_encryption.jwks.keys.first().params(), KeyParams::Ec(_));
            assert!(
                request_encryption
                    .enc_values_supported
                    .iter()
                    .eq(&[EncryptionAlgorithm::A128Gcm.into()])
            );
            assert_eq!(
                request_encryption.zip_values_supported,
                HashSet::from([JweCompressionAlgorithm::Known(CompressionAlgorithm::Deflate)])
            );
            assert!(request_encryption.encryption_required);
        } else {
            assert!(metadata.credential_request_encryption.is_none());
        }

        let response_encryption = metadata
            .credential_response_encryption
            .as_ref()
            .expect("IssuerMetadata should contain CredentialResponseEncryption");
        assert!(response_encryption.alg_values_supported.iter().eq(&[Algorithm::EcdhEs]));
        assert!(
            response_encryption
                .enc_values_supported
                .iter()
                .eq(&[EncryptionAlgorithm::A128Gcm.into()])
        );
        if supports_zip_algorithms {
            assert_eq!(
                response_encryption.zip_values_supported,
                HashSet::from([JweCompressionAlgorithm::Known(CompressionAlgorithm::Deflate)])
            );
        } else {
            assert!(response_encryption.zip_values_supported.is_empty());
        }
        assert_eq!(response_encryption.encryption_required, has_request_encryption);

        assert_eq!(metadata.batch_size().get(), batch_size);
        assert_eq!(
            metadata
                .display
                .as_ref()
                .map(|display| display.len().get())
                .unwrap_or_default(),
            2
        );
        assert!(
            metadata
                .display
                .as_ref()
                .map(|display| display.iter())
                .unwrap_or_default()
                .map(|display| display.name_locale.locale.as_deref())
                .eq([Some("en-US"), Some("fr-FR")])
        );
        if has_display_logo {
            assert!(
                metadata
                    .display
                    .as_ref()
                    .map(|display| display.iter())
                    .unwrap_or_default()
                    .map(|display| display.logo.as_ref().map(|logo| logo.uri.as_str()))
                    .eq([
                        Some("https://university.example.edu/public/logo.png"),
                        Some("https://university.example.edu/public/logo.png")
                    ])
            );
        } else {
            assert!(
                metadata
                    .display
                    .as_ref()
                    .map(|display| display.iter())
                    .unwrap_or_default()
                    .all(|display| display.logo.is_none())
            );
        }

        assert_eq!(metadata.credential_configurations_supported.len(), 1);
        let (config_id, config) = metadata.credential_configurations_supported.iter().next().unwrap();

        assert_eq!(config_id.as_ref(), "SD_JWT_VC_example_in_OpenID4VCI");
        assert_matches!(
            &config.format,
            CredentialFormat::SdJwt {
                vct,
                credential_signing_alg_values_supported,
                ..
            } if vct == "SD_JWT_VC_example_in_OpenID4VCI" &&
                credential_signing_alg_values_supported
                .as_ref()
                    .map(|values| values.iter())
                    .unwrap_or_default()
                    .eq(&[JwsAlgorithm::Known(jwt::Algorithm::ES256)])
        );
        assert_eq!(
            config.scope.as_ref().map(AsRef::as_ref),
            Some("SD_JWT_VC_example_in_OpenID4VCI")
        );

        let binding = config
            .cryptographic_binding
            .as_ref()
            .expect("CredentialConfiguration should contain CryptographicBinding");
        assert!(
            binding
                .cryptographic_binding_methods_supported
                .iter()
                .eq(&[CryptographicBindingMethod::Jwk])
        );

        let CredentialFormat::SdJwt {
            credential_metadata: Some(credential_metadata),
            ..
        } = &config.format
        else {
            panic!("CredentialConfiguration should contain CredentialMetadata");
        };
        assert!(
            credential_metadata
                .display
                .as_ref()
                .map(|display| display.iter())
                .unwrap_or_default()
                .map(|display| display.name_locale.name.as_deref())
                .eq([Some("IdentityCredential")])
        );
        assert_eq!(
            credential_metadata
                .claims
                .as_ref()
                .map(|claims| claims.len().get())
                .unwrap_or_default(),
            13
        );
    }

    #[test]
    fn test_sd_jwt_signed_issuer_metadata_deserialization() {
        // Source: https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#appendix-I.1
        let example_jwt = "eyJhbGciOiJFUzI1NiIsInR5cCI6Im9wZW5pZHZjaS1pc3N1ZXItbWV0YWRhdGErand0Ii\
                           wieDVjIjpbIk1JSUI5RENDQVpxZ0F3SUJBZ0lVRkFIcFd2VjdOR1J4T05JSFQvQ0N3RUU5\
                           QmE0d0NnWUlLb1pJemowRUF3SXdLREVtTUNRR0ExVUVBd3dkWTNKbFpHVnVkR2xoYkMxcG\
                           MzTjFaWEl1WlhoaGJYQnNaUzVqYjIwd0lCY05NalV3TnpJeU1EZ3lPREEyV2hnUE1qQTFO\
                           VEEzTVRVd09ESTRNRFphTUNneEpqQWtCZ05WQkFNTUhXTnlaV1JsYm5ScFlXd3RhWE56ZF\
                           dWeUxtVjRZVzF3YkdVdVkyOXRNRmt3RXdZSEtvWkl6ajBDQVFZSUtvWkl6ajBEQVFjRFFn\
                           QUVsSG50aWhHdTV2Q3RrWituMllhQ28rdW5ubndrd2xVUHBUc25PMk9TdnpvVHNYdGQxaz\
                           E4WWhBUGhPTjYvbERXei9mN0FNcmRWN0xNZ0JZU3BwMndKS09CbnpDQm5EQWRCZ05WSFE0\
                           RUZnUVVhTWo0bmEvUWpjdHA3V2dyR2xxam0zUFQxU2t3SHdZRFZSMGpCQmd3Rm9BVWFNaj\
                           RuYS9RamN0cDdXZ3JHbHFqbTNQVDFTa3dEd1lEVlIwVEFRSC9CQVV3QXdFQi96QkpCZ05W\
                           SFJFRVFqQkFnaDFqY21Wa1pXNTBhV0ZzTFdsemMzVmxjaTVsZUdGdGNHeGxMbU52YllJZk\
                           tpNWpjbVZrWlc1MGFXRnNMV2x6YzNWbGNpNWxlR0Z0Y0d4bExtTnZiVEFLQmdncWhrak9Q\
                           UVFEQWdOSUFEQkZBaUJMWjNuTGhMT1diR2hBTGNSUHhQTGlIdFV1bGRqRFQ0MUZrOTBUan\
                           d5MEpRSWhBT3NtWXpTcHNGenBqTjBPV1R2UEV5dURrL05nUnVmSjNkRGFnOHNaSjZkTSJd\
                           fQ.eyJzdWIiOiJodHRwczovL2NyZWRlbnRpYWwtaXNzdWVyLmV4YW1wbGUuY29tIiwiaWF\
                           0IjoxNTE2MjM5MDIyLCJjcmVkZW50aWFsX2lzc3VlciI6Imh0dHBzOi8vY3JlZGVudGlhb\
                           C1pc3N1ZXIuZXhhbXBsZS5jb20iLCJhdXRob3JpemF0aW9uX3NlcnZlcnMiOlsiaHR0cHM\
                           6Ly9zZXJ2ZXIuZXhhbXBsZS5jb20iXSwiY3JlZGVudGlhbF9lbmRwb2ludCI6Imh0dHBzO\
                           i8vY3JlZGVudGlhbC1pc3N1ZXIuZXhhbXBsZS5jb20vY3JlZGVudGlhbCIsImRlZmVycmV\
                           kX2NyZWRlbnRpYWxfZW5kcG9pbnQiOiJodHRwczovL2NyZWRlbnRpYWwtaXNzdWVyLmV4Y\
                           W1wbGUuY29tL2RlZmVycmVkX2NyZWRlbnRpYWwiLCJjcmVkZW50aWFsX3Jlc3BvbnNlX2V\
                           uY3J5cHRpb24iOnsiYWxnX3ZhbHVlc19zdXBwb3J0ZWQiOlsiRUNESC1FUyJdLCJlbmNfd\
                           mFsdWVzX3N1cHBvcnRlZCI6WyJBMTI4R0NNIl0sImVuY3J5cHRpb25fcmVxdWlyZWQiOmZ\
                           hbHNlfSwiZGlzcGxheSI6W3sibmFtZSI6IkV4YW1wbGUgVW5pdmVyc2l0eSIsImxvY2FsZ\
                           SI6ImVuLVVTIn0seyJuYW1lIjoiRXhhbXBsZSBVbml2ZXJzaXTDqSIsImxvY2FsZSI6ImZ\
                           yLUZSIn1dLCJjcmVkZW50aWFsX2NvbmZpZ3VyYXRpb25zX3N1cHBvcnRlZCI6eyJTRF9KV\
                           1RfVkNfZXhhbXBsZV9pbl9PcGVuSUQ0VkNJIjp7ImZvcm1hdCI6ImRjK3NkLWp3dCIsInN\
                           jb3BlIjoiU0RfSldUX1ZDX2V4YW1wbGVfaW5fT3BlbklENFZDSSIsImNyeXB0b2dyYXBoa\
                           WNfYmluZGluZ19tZXRob2RzX3N1cHBvcnRlZCI6WyJqd2siXSwiY3JlZGVudGlhbF9zaWd\
                           uaW5nX2FsZ192YWx1ZXNfc3VwcG9ydGVkIjpbIkVTMjU2Il0sInByb29mX3R5cGVzX3N1c\
                           HBvcnRlZCI6eyJqd3QiOnsicHJvb2Zfc2lnbmluZ19hbGdfdmFsdWVzX3N1cHBvcnRlZCI\
                           6WyJFUzI1NiJdLCJrZXlfYXR0ZXN0YXRpb25zX3JlcXVpcmVkIjp7ImtleV9zdG9yYWdlI\
                           jpbImlzb18xODA0NV9tb2RlcmF0ZSJdLCJ1c2VyX2F1dGhlbnRpY2F0aW9uIjpbImlzb18\
                           xODA0NV9tb2RlcmF0ZSJdfX19LCJ2Y3QiOiJTRF9KV1RfVkNfZXhhbXBsZV9pbl9PcGVuS\
                           UQ0VkNJIiwiY3JlZGVudGlhbF9tZXRhZGF0YSI6eyJkaXNwbGF5IjpbeyJuYW1lIjoiSWR\
                           lbnRpdHlDcmVkZW50aWFsIiwibG9nbyI6eyJ1cmkiOiJodHRwczovL3VuaXZlcnNpdHkuZ\
                           XhhbXBsZS5lZHUvcHVibGljL2xvZ28ucG5nIiwiYWx0X3RleHQiOiJhIHNxdWFyZSBsb2d\
                           vIG9mIGEgdW5pdmVyc2l0eSJ9LCJsb2NhbGUiOiJlbi1VUyIsImJhY2tncm91bmRfY29sb\
                           3IiOiIjMTIxMDdjIiwidGV4dF9jb2xvciI6IiNGRkZGRkYifV0sImNsYWltcyI6W3sicGF\
                           0aCI6WyJnaXZlbl9uYW1lIl0sImRpc3BsYXkiOlt7Im5hbWUiOiJHaXZlbiBOYW1lIiwib\
                           G9jYWxlIjoiZW4tVVMifSx7Im5hbWUiOiJWb3JuYW1lIiwibG9jYWxlIjoiZGUtREUifV1\
                           9LHsicGF0aCI6WyJmYW1pbHlfbmFtZSJdLCJkaXNwbGF5IjpbeyJuYW1lIjoiU3VybmFtZ\
                           SIsImxvY2FsZSI6ImVuLVVTIn0seyJuYW1lIjoiTmFjaG5hbWUiLCJsb2NhbGUiOiJkZS1\
                           ERSJ9XX0seyJwYXRoIjpbImVtYWlsIl19LHsicGF0aCI6WyJwaG9uZV9udW1iZXIiXX0se\
                           yJwYXRoIjpbImFkZHJlc3MiXSwiZGlzcGxheSI6W3sibmFtZSI6IlBsYWNlIG9mIHJlc2l\
                           kZW5jZSIsImxvY2FsZSI6ImVuLVVTIn0seyJuYW1lIjoiV29obnNpdHoiLCJsb2NhbGUiO\
                           iJkZS1ERSJ9XX0seyJwYXRoIjpbImFkZHJlc3MiLCJzdHJlZXRfYWRkcmVzcyJdfSx7InB\
                           hdGgiOlsiYWRkcmVzcyIsImxvY2FsaXR5Il19LHsicGF0aCI6WyJhZGRyZXNzIiwicmVna\
                           W9uIl19LHsicGF0aCI6WyJhZGRyZXNzIiwiY291bnRyeSJdfSx7InBhdGgiOlsiYmlydGh\
                           kYXRlIl19LHsicGF0aCI6WyJpc19vdmVyXzE4Il19LHsicGF0aCI6WyJpc19vdmVyXzIxI\
                           l19LHsicGF0aCI6WyJpc19vdmVyXzY1Il19XX19fX0.KkM97TGKU9yTAPnbTfSPVFT3Ryw\
                           X9_5QPEtNwMhiu8V_UPBGMYA2mkVc-VxGTm9vdeV482-TWnVfbub_kzS9Eg";

        let jwt: VerifiedJwt<SignedIssuerMetadataPayload> = VerifiedJwt::dangerous_parse_unverified(example_jwt)
            .expect("deserializing signed IssuerMetadata from example JWT should succeed");

        let header = jwt.header();
        assert_eq!(header.alg, jsonwebtoken::Algorithm::ES256);
        assert_eq!(header.typ, "openidvci-issuer-metadata+jwt");

        let payload = jwt.payload();
        let issuer_identifier = IssuerIdentifier::try_new("https://credential-issuer.example.com".into()).unwrap();
        assert_eq!(payload.iss, None);
        assert_eq!(payload.sub.as_ref(), &issuer_identifier,);
        assert_eq!(payload.iat, DateTime::from_timestamp_secs(1516239022).unwrap().into());
        assert_eq!(payload.exp, None);

        assert_example_metadata(payload.metadata.as_ref(), 1, false, false, false, false);
    }

    #[test]
    fn test_mdoc_credential_configuration_deserialization() {
        // Source: https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#appendix-A.2.2-7
        // Note that the "proof_types_supported" entry was added, as this is
        // mandatory when "cryptographic_binding_methods_supported" is present.
        let example_json = json!({
            "org.iso.18013.5.1.mDL": {
                "format": "mso_mdoc",
                "doctype": "org.iso.18013.5.1.mDL",
                "cryptographic_binding_methods_supported": [
                    "cose_key"
                ],
                "proof_types_supported": {
                    "jwt": {
                        "proof_signing_alg_values_supported": [
                            "ES256"
                        ]
                    }
                },
                "credential_signing_alg_values_supported": [
                    -7, -9
                ],
                "credential_metadata": {
                    "display": [
                        {
                            "name": "Mobile Driving License",
                            "locale": "en-US",
                            "logo": {
                            "uri": "https://state.example.org/public/mdl.png",
                                "alt_text": "state mobile driving license"
                            },
                            "background_color": "#12107c",
                            "text_color": "#FFFFFF"
                        },
                        {
                            "name": "モバイル運転免許証",
                            "locale": "ja-JP",
                            "logo": {
                            "uri": "https://state.example.org/public/mdl.png",
                                "alt_text": "米国州発行のモバイル運転免許証"
                            },
                            "background_color": "#12107c",
                            "text_color": "#FFFFFF"
                        }
                    ],
                    "claims": [
                        {
                            "path": ["org.iso.18013.5.1", "given_name"],
                            "display": [
                                {
                                    "name": "Given Name",
                                    "locale": "en-US"
                                },
                                {
                                    "name": "名前",
                                    "locale": "ja-JP"
                                }
                            ]
                        },
                        {
                            "path": ["org.iso.18013.5.1", "family_name"],
                            "display": [
                                {
                                    "name": "Surname",
                                    "locale": "en-US"
                                }
                            ]
                        },
                        {
                            "path": ["org.iso.18013.5.1", "birth_date"],
                            "mandatory": true
                        },
                        {"path": ["org.iso.18013.5.1.aamva", "organ_donor"]}
                    ]
                }
            }
        });

        let credential_configs =
            serde_json::from_value::<HashMap<String, CredentialConfiguration>>(example_json.clone())
                .expect("deserializing CredentialConfiguration values from example JSON should succeed");

        assert_eq!(credential_configs.len(), 1);

        let config = credential_configs
            .get("org.iso.18013.5.1.mDL")
            .expect("key \"org.iso.18013.5.1.mDL\" should contain a credential config");

        assert_matches!(
            &config.format,
            CredentialFormat::MsoMdoc {
                doctype,
                credential_signing_alg_values_supported,
                ..
            } if doctype == "org.iso.18013.5.1.mDL" &&
                credential_signing_alg_values_supported
                .as_ref()
                    .map(|values| values.iter())
                    .unwrap_or_default()
                    .eq(&[
                        CoseAlgorithmIdentifier::Known(iana::Algorithm::ES256),
                        CoseAlgorithmIdentifier::Known(iana::Algorithm::ESP256)
                    ])
        );

        let CredentialFormat::MsoMdoc {
            credential_metadata: Some(credential_metadata),
            ..
        } = &config.format
        else {
            panic!("CredentialConfiguration should contain CredentialMetadata");
        };
        assert!(
            credential_metadata
                .display
                .as_ref()
                .map(|display| display.iter())
                .unwrap_or_default()
                .map(|display| (display.background_color.as_deref(), display.text_color.as_deref()))
                .eq([(Some("#12107c"), Some("#FFFFFF")), (Some("#12107c"), Some("#FFFFFF"))])
        );
        assert_eq!(
            credential_metadata
                .claims
                .as_ref()
                .map(|claims| claims.len().get())
                .unwrap_or_default(),
            4
        );

        let serialized_configs = serde_json::to_value(credential_configs)
            .expect("serializing CredentialConfiguration to JSON should succeed");
        assert_eq!(serialized_configs, example_json);
    }

    #[test]
    fn test_jwt_vc_json_credential_configuration_deserialization() {
        // Source: https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#appendix-A.1.1.2-4
        let example_json = json!({
            "UniversityDegreeCredential": {
                "format": "jwt_vc_json",
                "scope": "UniversityDegree",
                "cryptographic_binding_methods_supported": [
                    "did:example"
                ],
                "credential_signing_alg_values_supported": [
                    "ES256"
                ],
                "credential_definition": {
                    "type": [
                        "VerifiableCredential",
                        "UniversityDegreeCredential"
                    ]
                },
                "proof_types_supported": {
                    "jwt": {
                        "proof_signing_alg_values_supported": [
                            "ES256"
                        ]
                    }
                },
                "credential_metadata": {
                    "claims": [
                        {
                            "path": ["credentialSubject", "given_name"],
                            "display": [
                                {
                                    "name": "Given Name",
                                    "locale": "en-US"
                                }
                            ]
                        },
                        {
                            "path": ["credentialSubject", "family_name"],
                            "display": [
                                {
                                    "name": "Surname",
                                    "locale": "en-US"
                                }
                            ]
                        },
                        {"path": ["credentialSubject", "degree"]},
                        {
                            "path": ["credentialSubject", "gpa"],
                            "mandatory": true,
                            "display": [
                                {
                                    "name": "GPA"
                                }
                            ]
                        }
                    ],
                    "display": [
                        {
                            "name": "University Credential",
                            "locale": "en-US",
                            "logo": {
                            "uri": "https://university.example.edu/public/logo.png",
                            "alt_text": "a square logo of a university"
                            },
                            "background_color": "#12107c",
                            "text_color": "#FFFFFF"
                        }
                    ]
                }
            }
        });

        let credential_configs = serde_json::from_value::<HashMap<String, CredentialConfiguration>>(example_json)
            .expect("deserializing CredentialConfiguration values from example JSON should succeed");

        assert_eq!(credential_configs.len(), 1);

        let (_, credential_config) = credential_configs.iter().next().unwrap();

        assert_matches!(&credential_config.format, CredentialFormat::Other { format } if format == "jwt_vc_json");
        assert!(
            credential_config
                .cryptographic_binding
                .as_ref()
                .map(|binding| binding.cryptographic_binding_methods_supported.iter())
                .unwrap_or_default()
                .eq(&[CryptographicBindingMethod::Other("did:example".to_string())])
        );
    }

    #[test]
    fn test_credential_configuration_with_type_metadata_uri() {
        let example_json = json!({
            "format": "dc+sd-jwt",
            "vct": "com.example",
            "type_metadata_uri": "https://example.com/type_metadata"
        });

        let credential_config = serde_json::from_value::<CredentialConfiguration>(example_json)
            .expect("deserializing CredentialConfiguration from example JSON should succeed");

        let CredentialFormat::SdJwt {
            vct, type_metadata_uri, ..
        } = &credential_config.format
        else {
            panic!("the example JSON should deserialize as an SD-JWT credential configuration")
        };

        assert_eq!(vct, "com.example");
        assert_eq!(
            type_metadata_uri.as_ref(),
            Some(&"https://example.com/type_metadata".parse().unwrap())
        );
    }

    fn credential_configuration_json(mut format: Value, path: &Value) -> Value {
        format["credential_metadata"] = json!({ "claims": [{ "path": path }] });
        format
    }

    fn sd_jwt_format() -> Value {
        json!({ "format": "dc+sd-jwt", "vct": "com.example" })
    }

    fn mdoc_format() -> Value {
        json!({ "format": "mso_mdoc", "doctype": "com.example" })
    }

    fn try_credential_configuration(
        format: Value,
        path: &Value,
    ) -> Result<CredentialConfiguration, CredentialConfigurationError> {
        let unchecked =
            serde_json::from_value::<UncheckedCredentialConfiguration>(credential_configuration_json(format, path))
                .expect("deserializing UncheckedCredentialConfiguration should succeed");

        CredentialConfiguration::try_from(unchecked)
    }

    #[rstest]
    #[case::sd_jwt_key(sd_jwt_format(), json!(["nationalities"]))]
    #[case::sd_jwt_index(sd_jwt_format(), json!(["nationalities", 0]))]
    #[case::sd_jwt_select_all(sd_jwt_format(), json!(["nationalities", null]))]
    #[case::mdoc_data_element(mdoc_format(), json!(["com.example", "family_name"]))]
    #[case::mdoc_text_key(mdoc_format(), json!(["com.example", "address", "street"]))]
    #[case::mdoc_index(mdoc_format(), json!(["com.example", "nationalities", 0]))]
    #[case::mdoc_negative_key(mdoc_format(), json!(["com.example", "address", -1]))]
    #[case::mdoc_select_all(mdoc_format(), json!(["com.example", "nationalities", null, "code"]))]
    #[case::other_format(json!({ "format": "jwt_vc_json" }), json!(["nationalities", -1]))]
    fn test_credential_configuration_accepts_claim_path(#[case] format: Value, #[case] path: Value) {
        let _ = try_credential_configuration(format, &path).expect("claim path should be accepted");
    }

    #[rstest]
    #[case::trailing_negative_index(json!(["nationalities", -1]))]
    #[case::nested_negative_index(json!(["degrees", -2, "type"]))]
    #[case::leading_index(json!([0, "type"]))]
    fn test_sd_jwt_credential_configuration_rejects_claim_path(#[case] path: Value) {
        let error = try_credential_configuration(sd_jwt_format(), &path).expect_err("claim path should be rejected");

        assert_matches!(error, CredentialConfigurationError::SdJwtClaimPath(_));
    }

    #[rstest]
    #[case::namespace_only(json!(["com.example"]))]
    #[case::integer_namespace(json!([0, "family_name"]))]
    #[case::null_namespace(json!([null, "family_name"]))]
    #[case::integer_data_element(json!(["com.example", 0]))]
    #[case::negative_data_element(json!(["com.example", -1]))]
    #[case::null_data_element(json!(["com.example", null, "street"]))]
    fn test_mdoc_credential_configuration_rejects_claim_path(#[case] path: Value) {
        let error = try_credential_configuration(mdoc_format(), &path).expect_err("claim path should be rejected");

        assert_matches!(error, CredentialConfigurationError::MdocClaimPath(_));
    }

    /// An invalid claims path pointer fails deserialization, rather than turning the configuration into an
    /// unsupported format.
    #[rstest]
    #[case::sd_jwt(sd_jwt_format(), json!(["nationalities", -1]))]
    #[case::mdoc(mdoc_format(), json!(["com.example"]))]
    fn test_credential_configuration_deserialization_checks_claim_paths(#[case] format: Value, #[case] path: Value) {
        let _ = serde_json::from_value::<CredentialConfiguration>(credential_configuration_json(format, &path))
            .expect_err("deserializing CredentialConfiguration should fail");
    }

    #[rstest]
    #[case::valid(json!(["nationalities", 0]), true)]
    #[case::invalid(json!(["nationalities", -1]), false)]
    fn test_issuer_metadata_deserialization_checks_claim_paths(#[case] path: Value, #[case] expected_valid: bool) {
        let mut json = issuer_metadata_json();
        json["credential_configurations_supported"]["config"] = credential_configuration_json(sd_jwt_format(), &path);

        let result = serde_json::from_value::<IssuerMetadata>(json);

        assert_eq!(result.is_ok(), expected_valid);
    }

    /// Metadata that describes no claims cannot validate any attributes, regardless of its display properties.
    #[test]
    fn test_credential_metadata_without_claims() {
        let metadata = CredentialMetadata::<SdJwtClaimsPathPointer> {
            display: Some(vec_nonempty![CredentialDisplay {
                name_locale: NameLocale {
                    name: Some(String::from("Example credential")),
                    locale: Some(String::from("en")),
                },
                logo: None,
                description: None,
                background_color: None,
                background_image: None,
                text_color: None,
            }]),
            claims: None,
        };

        assert_eq!(metadata.claim_constraints().count(), 0);

        let error = Attributes::example([(["birth_date"], Attribute::Text(String::from("1963-08-12")))])
            .validate(&metadata)
            .expect_err("attributes should not validate against metadata without claims");

        assert_matches!(error, AttributesError::AttributesWithoutClaim(paths) if paths == vec![vec!["birth_date"]]);
    }

    #[test]
    fn test_credential_metadata_from_type_metadata() {
        const PIXEL_PNG_DATA_URI: &str =
            "data:image/png;base64,\
             iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVQI12P4z8AAAAMBAQAY3Y2wAAAAAElFTkSuQmCC";

        let type_metadata: UncheckedTypeMetadata = serde_json::from_value(json!({
            "vct": "com.example.test",
            "display": [
                {
                    "locale": "en",
                    "name": "Example credential",
                    "description": "An example",
                    "summary": "This has no equivalent in Credential Metadata",
                    "rendering": {
                        "simple": {
                            "logo": { "uri": PIXEL_PNG_DATA_URI, "alt_text": "a single pixel" },
                            "background_image": { "uri": PIXEL_PNG_DATA_URI },
                            "background_color": "#FFFFFF",
                            "text_color": "#000000"
                        }
                    }
                },
                { "locale": "nl", "name": "Voorbeeldattestatie" }
            ],
            "claims": [
                {
                    "path": ["family_name"],
                    "display": [
                        {
                            "locale": "en",
                            "label": "Family name",
                            "description": "This has no equivalent in Credential Metadata"
                        }
                    ],
                    "sd": "always",
                    "mandatory": true
                },
                { "path": ["address", "street"] }
            ]
        }))
        .unwrap();

        let credential_metadata = CredentialMetadata::from(&NormalizedTypeMetadata::from_single_example(type_metadata));

        let expected = CredentialMetadata {
            display: Some(vec_nonempty![
                CredentialDisplay {
                    name_locale: NameLocale {
                        name: Some(String::from("Example credential")),
                        locale: Some(String::from("en")),
                    },
                    logo: Some(Logo {
                        uri: PIXEL_PNG_DATA_URI.parse().unwrap(),
                        alt_text: Some(String::from("a single pixel")),
                    }),
                    description: Some(String::from("An example")),
                    background_color: Some(String::from("#FFFFFF")),
                    background_image: Some(BackgroundImage {
                        uri: PIXEL_PNG_DATA_URI.parse().unwrap(),
                    }),
                    text_color: Some(String::from("#000000")),
                },
                CredentialDisplay {
                    name_locale: NameLocale {
                        name: Some(String::from("Voorbeeldattestatie")),
                        locale: Some(String::from("nl")),
                    },
                    logo: None,
                    description: None,
                    background_color: None,
                    background_image: None,
                    text_color: None,
                },
            ]),
            claims: Some(vec_nonempty![
                CredentialClaim {
                    path: SdJwtClaimsPathPointer::from_keys(&["family_name"]),
                    mandatory: true,
                    display: Some(vec_nonempty![NameLocale {
                        name: Some(String::from("Family name")),
                        locale: Some(String::from("en")),
                    }]),
                },
                CredentialClaim {
                    path: SdJwtClaimsPathPointer::from_keys(&["address", "street"]),
                    mandatory: false,
                    display: None,
                },
            ]),
        };

        assert_eq!(credential_metadata, expected);
    }

    #[test]
    fn test_credential_metadata_from_type_metadata_without_display_and_claims() {
        let type_metadata = UncheckedTypeMetadata {
            display: vec![],
            ..UncheckedTypeMetadata::empty_example()
        };

        let credential_metadata = CredentialMetadata::from(&NormalizedTypeMetadata::from_single_example(type_metadata));

        assert_eq!(credential_metadata.display, None);
        assert_eq!(credential_metadata.claims, None);
    }

    #[test]
    fn test_credential_metadata_validate_attributes() {
        let metadata = CredentialMetadata::new_full_example();

        Attributes::example([
            (vec!["birth_date"], Attribute::Text(String::from("1963-08-12"))),
            (
                vec!["place_of_birth", "locality"],
                Attribute::Text(String::from("The Hague")),
            ),
        ])
        .validate(&metadata)
        .expect("attributes should validate against the credential metadata");

        let error = Attributes::example([(
            vec!["place_of_birth", "locality"],
            Attribute::Text(String::from("The Hague")),
        )])
        .validate(&metadata)
        .expect_err("attributes missing a mandatory claim should not validate");

        assert_matches!(
            error,
            AttributesError::MissingMandatoryAttribute(paths) if paths == vec![ClaimPath::select_by_keys(&["birth_date"])]
        );
    }

    #[rstest]
    #[case::simple("simple", "https://example.com/simple")]
    #[case::colons("urn:example:pid:nl:1", "https://example.com/urn:example:pid:nl:1")]
    #[case::slash("hello/world", "https://example.com/hello%2Fworld")]
    #[case::panda("🐼", "https://example.com/%F0%9F%90%BC")]
    fn test_issuer_url_joining_config_id(#[case] config_id: String, #[case] expected: &str) {
        let issuer_url = IssuerUrl::try_new("https://example.com")
            .unwrap()
            .join_config_id(&config_id.into());

        assert_eq!(issuer_url, expected.parse::<IssuerUrl>().unwrap());
    }
}

//! OAuth 2.0 Authorization Server Metadata, loosely based on https://crates.io/crates/openid.

use derive_more::Constructor;
use http_utils::reqwest::HttpClient;
use indexmap::IndexSet;
use serde::Deserialize;
use serde::Serialize;
use serde_with::DeserializeFromStr;
use serde_with::FromInto;
use serde_with::SerializeDisplay;
use serde_with::serde_as;
use serde_with::skip_serializing_none;
use url::Url;

use super::well_known::WellKnownMetadata;
use crate::issuer_identifier::IssuerIdentifier;
use crate::jose::JwsAlgorithm;
use crate::metadata::well_known::WellKnownError;

/// OAuth 2.0 Authorization Server Metadata as defined by [RFC 8414](https://www.rfc-editor.org/rfc/rfc8414), to be
/// published at `.well-known/oauth-authorization-server`.
///
/// This struct also serves as a lenient representation of
/// [OpenID Connect Discovery 1.0](https://openid.net/specs/openid-connect-discovery-1_0.html) Provider Metadata
/// (see [`OidcProviderMetadata`]), since OIDC Discovery is a superset of RFC 8414. Key differences: OIDC requires
/// `jwks_uri`, `subject_types_supported`, and `id_token_signing_alg_values_supported` to be non-empty; RFC 8414 does
/// not define those fields. This struct accepts both by treating them as optional/defaulting to empty.
#[serde_as]
#[skip_serializing_none]
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AuthorizationServerMetadata {
    pub issuer: IssuerIdentifier,
    #[serde(default)]
    pub authorization_endpoint: Option<Url>,
    pub token_endpoint: Url,
    #[serde(default)]
    pub jwks_uri: Option<Url>,
    #[serde(default)]
    pub registration_endpoint: Option<Url>,
    #[serde(default)]
    pub scopes_supported: Option<IndexSet<String>>,
    // There are only three valid response types, plus combinations of them, and none
    // If we want to make these user friendly we want a struct to represent all 7 types
    // Empty when omitted: RFC 8414 requires this field, but an Authorization Server that only supports the
    // Pre-Authorized Code grant may omit it, see
    // <https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#section-12.2.4-3>.
    #[serde(default)]
    pub response_types_supported: IndexSet<String>,
    // There are only two possible values here, query and fragment. Default is both.
    #[serde(default)]
    pub response_modes_supported: Option<IndexSet<String>>,
    // The grant types supported by this Authorization Server, limited to those modelled by [`GrantType`]: unknown
    // grant types are skipped when deserializing, but values that are not strings are rejected. When omitted, RFC 8414
    // specifies `["authorization_code", "implicit"]` as the default, of which only `authorization_code` is modelled.
    #[serde(default = "GrantType::rfc8414_default")]
    #[serde_as(deserialize_as = "FromInto<GrantTypesWireFormat>")]
    pub grant_types_supported: Vec<GrantType>,
    // Spec options are client_secret_post, client_secret_basic, client_secret_jwt, private_key_jwt
    // If omitted, client_secret_basic is used
    #[serde(default)]
    pub token_endpoint_auth_methods_supported: Option<IndexSet<String>>,
    // Only wanted with jwt auth methods, should have RS256, none not allowed
    #[serde(default)]
    pub token_endpoint_auth_signing_alg_values_supported: Option<IndexSet<String>>,
    #[serde(default)]
    pub service_documentation: Option<Url>,
    #[serde(default)]
    pub ui_locales_supported: Option<IndexSet<String>>,

    #[serde(default)]
    pub op_policy_uri: Option<Url>,
    #[serde(default)]
    pub op_tos_uri: Option<Url>,
    // This is a NONSTANDARD extension Google uses that is a part of the Oauth discovery draft
    #[serde(default)]
    pub code_challenge_methods_supported: Option<IndexSet<String>>,
}

/// OpenID Connect Discovery 1.0 Provider Metadata fields that are not already defined by RFC 8414, see
/// <https://openid.net/specs/openid-connect-discovery-1_0.html#ProviderMetadata>.
#[skip_serializing_none]
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct OpenIdMetadataExtension {
    #[serde(default)]
    pub userinfo_endpoint: Option<Url>,
    #[serde(default)]
    pub acr_values_supported: Option<IndexSet<String>>,
    // pairwise and public are valid by spec, but servers can add more
    #[serde(default = "IndexSet::new")]
    pub subject_types_supported: IndexSet<String>,
    // Must include at least RS256, none is only allowed with response types without id tokens
    #[serde(default = "IndexSet::new")]
    pub id_token_signing_alg_values_supported: IndexSet<String>,
    #[serde(default)]
    pub id_token_encryption_alg_values_supported: Option<IndexSet<String>>,
    #[serde(default)]
    pub id_token_encryption_enc_values_supported: Option<IndexSet<String>>,
    #[serde(default)]
    pub userinfo_signing_alg_values_supported: Option<IndexSet<String>>,
    #[serde(default)]
    pub userinfo_encryption_alg_values_supported: Option<IndexSet<String>>,
    #[serde(default)]
    pub userinfo_encryption_enc_values_supported: Option<IndexSet<String>>,
    #[serde(default)]
    pub request_object_signing_alg_values_supported: Option<IndexSet<String>>,
    #[serde(default)]
    pub request_object_encryption_alg_values_supported: Option<IndexSet<String>>,
    #[serde(default)]
    pub request_object_encryption_enc_values_supported: Option<IndexSet<String>>,
    #[serde(default)]
    pub display_values_supported: Option<IndexSet<String>>,
    // Valid options are normal, aggregated, and distributed. If omitted, only use normal
    #[serde(default)]
    pub claim_types_supported: Option<IndexSet<String>>,
    #[serde(default)]
    pub claims_supported: Option<IndexSet<String>>,
    #[serde(default)]
    pub claims_locales_supported: Option<IndexSet<String>>,
    #[serde(default)]
    pub claims_parameter_supported: bool,
    #[serde(default)]
    pub request_parameter_supported: bool,
    #[serde(default = "bool_value::<true>")]
    pub request_uri_parameter_supported: bool,
    #[serde(default)]
    pub require_request_uri_registration: bool,
}

// Needed for: request_uri_parameter_supported: true,
impl Default for OpenIdMetadataExtension {
    fn default() -> Self {
        Self {
            userinfo_endpoint: None,
            acr_values_supported: None,
            subject_types_supported: IndexSet::new(),
            id_token_signing_alg_values_supported: IndexSet::new(),
            id_token_encryption_alg_values_supported: None,
            id_token_encryption_enc_values_supported: None,
            userinfo_signing_alg_values_supported: None,
            userinfo_encryption_alg_values_supported: None,
            userinfo_encryption_enc_values_supported: None,
            request_object_signing_alg_values_supported: None,
            request_object_encryption_alg_values_supported: None,
            request_object_encryption_enc_values_supported: None,
            display_values_supported: None,
            claim_types_supported: None,
            claims_supported: None,
            claims_locales_supported: None,
            claims_parameter_supported: false,
            request_parameter_supported: false,
            request_uri_parameter_supported: true,
            require_request_uri_registration: false,
        }
    }
}

/// OAuth 2.0 grant types, as announced in the `grant_types_supported` field of [`AuthorizationServerMetadata`]. Only
/// the grant types used by this workspace are modelled.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, strum::Display, strum::EnumString, SerializeDisplay, DeserializeFromStr,
)]
pub enum GrantType {
    #[strum(serialize = "authorization_code")]
    AuthorizationCode,

    #[strum(serialize = "urn:ietf:params:oauth:grant-type:pre-authorized_code")]
    PreAuthorizedCode,
}

impl GrantType {
    /// The value of `grant_types_supported` when it is omitted, as specified by
    /// [RFC 8414](https://www.rfc-editor.org/rfc/rfc8414#section-2), limited to the grant types modelled here.
    fn rfc8414_default() -> Vec<GrantType> {
        vec![GrantType::AuthorizationCode]
    }
}

/// The `grant_types_supported` field as it appears in JSON: an array of strings, which may include grant types that
/// are not modelled by [`GrantType`].
#[derive(Deserialize)]
#[serde(transparent)]
struct GrantTypesWireFormat(Vec<String>);

impl From<GrantTypesWireFormat> for Vec<GrantType> {
    fn from(GrantTypesWireFormat(grant_types): GrantTypesWireFormat) -> Self {
        grant_types
            .iter()
            .filter_map(|grant_type| grant_type.parse().ok())
            .collect()
    }
}

/// Pushed Authorization Requests metadata fields, as defined by
/// [RFC 9126](https://www.rfc-editor.org/rfc/rfc9126.html#section-5).
#[skip_serializing_none]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct ParMetadataExtension {
    /// The URL of the pushed authorization request endpoint at which a client can post an authorization request to
    /// exchange for a request_uri value usable at the authorization server.
    #[serde(default)]
    pub pushed_authorization_request_endpoint: Option<Url>,

    /// Boolean parameter indicating whether the authorization server accepts authorization request data only via PAR.
    /// If omitted, the default value is false.
    #[serde(default)]
    pub require_pushed_authorization_requests: bool,
}

/// Metadata fields for Attestation-Based Client Authentication, as defined by
/// [draft-ietf-oauth-attestation-based-client-auth-07](https://datatracker.ietf.org/doc/html/draft-ietf-oauth-attestation-based-client-auth-07#section-10.1).
#[skip_serializing_none]
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct ClientAttestationMetadataExtension {
    /// JWS signing algorithms supported by the authorization server for validating client attestation JWTs used in
    /// Attestation-Based Client Authentication.
    #[serde(default)]
    pub client_attestation_signing_alg_values_supported: Option<IndexSet<JwsAlgorithm>>,

    /// JWS signing algorithms supported by the authorization server for validating client attestation PoP JWTs used
    /// in Attestation-Based Client Authentication.
    #[serde(default)]
    pub client_attestation_pop_signing_alg_values_supported: Option<IndexSet<JwsAlgorithm>>,

    /// Endpoint for retrieving challenges for use in Attestation-Based Client Authentication.
    /// Empty if the Authorization Server does not have a challenge endpoint. If it is present, then the wallet
    /// MUST invoke the endpoint to obtain a challenge which then MUST be used in its next PoP. See
    /// [draft-ietf-oauth-attestation-based-client-auth-07](https://datatracker.ietf.org/doc/html/draft-ietf-oauth-attestation-based-client-auth-07#section-8)
    #[serde(default)]
    pub challenge_endpoint: Option<Url>,
}

impl AuthorizationServerMetadata {
    /// Returns a new instance with the specified URLs, `grant_types_supported` set to its RFC 8414 default and all
    /// other parameters set to none/empty/false.
    pub fn new(issuer: IssuerIdentifier, token_endpoint: Url) -> Self {
        Self {
            issuer,
            authorization_endpoint: None,
            token_endpoint,
            jwks_uri: None,
            registration_endpoint: None,
            scopes_supported: None,
            response_types_supported: IndexSet::new(),
            response_modes_supported: None,
            grant_types_supported: GrantType::rfc8414_default(),
            token_endpoint_auth_methods_supported: None,
            token_endpoint_auth_signing_alg_values_supported: None,
            service_documentation: None,
            ui_locales_supported: None,
            op_policy_uri: None,
            op_tos_uri: None,
            code_challenge_methods_supported: None,
        }
    }

    /// Returns whether this Authorization Server supports the given grant type.
    pub fn supports_grant_type(&self, grant_type: GrantType) -> bool {
        self.grant_types_supported.contains(&grant_type)
    }
}

impl WellKnownMetadata for AuthorizationServerMetadata {
    const PATH: &'static str = "oauth-authorization-server";

    fn issuer_identifier(&self) -> &IssuerIdentifier {
        &self.issuer
    }
}

/// Metadata obtained from an OpenID Provider's `/.well-known/openid-configuration` endpoint (OpenID Connect
/// Discovery 1.0). Combines the RFC 8414 [`AuthorizationServerMetadata`] fields with the additional fields defined
/// by OIDC Discovery, since OIDC Discovery Provider Metadata is a superset of RFC 8414 Authorization Server
/// Metadata.
#[derive(Clone, Debug, Deserialize, Serialize, Constructor)]
pub struct OidcProviderMetadata {
    #[serde(flatten)]
    pub oauth_metadata: AuthorizationServerMetadata,
    #[serde(flatten)]
    pub oidc_metadata_extension: OpenIdMetadataExtension,
}

pub trait WellKnownOpenIdConfiguration: WellKnownMetadata {
    /// Return the legacy OpenID well-known URL.
    ///
    /// This is the original OpenID behavior, which had it's own mechanism for the WellKnown spec was created, there it
    /// was required to specify the `.well-known` by extending the issuer URL. See also
    /// [https://openid.net/specs/openid-connect-discovery-1_0.html#ProviderConfig] and
    /// [https://www.rfc-editor.org/info/rfc8414/#section-5].
    fn legacy_well_known_url(issuer: &IssuerIdentifier) -> Url {
        issuer
            .as_issuer_url()
            .join_issuer_url(&format!(".well-known/{}", Self::PATH))
            .into_url()
    }

    /// Fetch well known openid-configuration from the standard location, fallback to the legacy OpenID configuration.
    ///
    /// See [https://www.rfc-editor.org/info/rfc8414/#section-5].
    async fn fetch_openid_configuration(
        client: &HttpClient,
        issuer: &IssuerIdentifier,
    ) -> Result<Self, WellKnownError> {
        match Self::fetch_well_known_json_from(client, Self::well_known_url(issuer), issuer).await {
            // Only fall back to the legacy location if the standard location could not be fetched, any other error
            // means the metadata was served but is not acceptable, which should be reported to the caller.
            Err(error @ WellKnownError::Http(_)) => {
                tracing::debug!(
                    "Failed fetching .well-known configuration: {}. Trying fallback...",
                    error
                );

                Self::fetch_well_known_json_from(client, Self::legacy_well_known_url(issuer), issuer).await
            }
            result => result,
        }
    }
}

impl WellKnownOpenIdConfiguration for OidcProviderMetadata {}

impl WellKnownMetadata for OidcProviderMetadata {
    const PATH: &'static str = "openid-configuration";

    fn issuer_identifier(&self) -> &IssuerIdentifier {
        self.oauth_metadata.issuer_identifier()
    }

    async fn fetch_well_known_json(client: &HttpClient, issuer: &IssuerIdentifier) -> Result<Self, WellKnownError> {
        Self::fetch_openid_configuration(client, issuer).await
    }
}

const fn bool_value<const B: bool>() -> bool {
    B
}

#[cfg(test)]
pub mod tests {
    use http::header;
    use http_utils::httpmock::httpmock_reqwest_client_builder;
    use http_utils::reqwest::HttpClient;
    use httpmock::Method::GET;
    use httpmock::MockServer;
    use rstest::rstest;
    use serde_json::json;
    use url::Url;

    use super::AuthorizationServerMetadata;
    use super::GrantType;
    use crate::issuer_identifier::IssuerIdentifier;
    use crate::metadata::oauth_metadata::OidcProviderMetadata;
    use crate::metadata::oauth_metadata::WellKnownOpenIdConfiguration;
    use crate::metadata::well_known::WellKnownMetadata;

    #[tokio::test]
    async fn test_discovery() {
        let server = MockServer::start_async().await;
        let issuer_identifier = server.base_url().parse::<IssuerIdentifier>().unwrap();

        let mock = server
            .mock_async(|when, then| {
                when.method(GET).path("/.well-known/oauth-authorization-server");

                then.status(200)
                    .header(header::CONTENT_TYPE.as_str(), mime::APPLICATION_JSON.as_ref())
                    .json_body(json!({
                        "issuer": server.base_url(),
                        "authorization_endpoint": server.url("/oauth2/authorize"),
                        "token_endpoint": server.url("/oauth2/token"),
                        "jwks_uri": server.url("/.well-known/jwks.json"),
                        "response_types_supported": ["code", "id_token", "token id_token"],
                        "scopes_supported": ["openid"],
                    }));
            })
            .await;

        let client = HttpClient::try_new(httpmock_reqwest_client_builder()).unwrap();
        let metadata = AuthorizationServerMetadata::fetch_well_known_json(&client, &issuer_identifier)
            .await
            .unwrap();

        assert_eq!(metadata.issuer, issuer_identifier);
        mock.assert_async().await;
    }

    #[rstest]
    #[case("https://example.com", "https://example.com/.well-known/openid-configuration".parse().unwrap())]
    #[case("https://example.com/", "https://example.com/.well-known/openid-configuration".parse().unwrap())]
    #[case(
        "https://example.com/my-realm",
        "https://example.com/my-realm/.well-known/openid-configuration".parse().unwrap()
    )]
    #[case(
        "https://example.com/my-realm/",
        "https://example.com/my-realm/.well-known/openid-configuration".parse().unwrap()
    )]
    #[case(
        "https://example.com/realms/my-realm",
        "https://example.com/realms/my-realm/.well-known/openid-configuration".parse().unwrap()
    )]
    #[case(
        "https://example.com/realms/my-realm/",
        "https://example.com/realms/my-realm/.well-known/openid-configuration".parse().unwrap()
    )]
    fn test_legacy_openid_url(#[case] issuer_identifier: &str, #[case] expected: Url) {
        let issuer: IssuerIdentifier = issuer_identifier.parse().unwrap();
        let url = OidcProviderMetadata::legacy_well_known_url(&issuer);
        assert_eq!(url, expected);
    }

    #[tokio::test]
    async fn test_openid_configuration_without_fallback() {
        let server = MockServer::start_async().await;
        let issuer_identifier = server.url("/my-issuer").parse::<IssuerIdentifier>().unwrap();

        let mock_standard = server
            .mock_async(|when, then| {
                when.method(GET).path("/.well-known/openid-configuration/my-issuer");
                then.status(200)
                    .header(header::CONTENT_TYPE.as_str(), mime::APPLICATION_JSON.as_ref())
                    .json_body(json!({
                        "issuer": server.url("/my-issuer"),
                        "authorization_endpoint": server.url("/my-issuer/oauth2/authorize"),
                        "token_endpoint": server.url("/my-issuer/oauth2/token"),
                        "jwks_uri": server.url("/.well-known/jwks.json"),
                        "response_types_supported": ["code", "id_token", "token id_token"],
                        "scopes_supported": ["openid"],
                    }));
            })
            .await;

        let client = HttpClient::try_new(httpmock_reqwest_client_builder()).unwrap();
        let metadata = OidcProviderMetadata::fetch_well_known_json(&client, &issuer_identifier)
            .await
            .unwrap();

        assert_eq!(metadata.issuer_identifier(), &issuer_identifier);
        mock_standard.assert_async().await;
    }

    #[tokio::test]
    async fn test_openid_configuration_with_fallback() {
        let server = MockServer::start_async().await;
        let issuer_identifier = server.url("/my-issuer").parse::<IssuerIdentifier>().unwrap();

        let mock_standard = server
            .mock_async(|when, then| {
                when.method(GET).path("/.well-known/openid-configuration/my-issuer");
                then.status(404)
                    .header(header::CONTENT_TYPE.as_str(), mime::APPLICATION_JSON.as_ref())
                    .json_body(json!({}));
            })
            .await;

        let mock_legacy = server
            .mock_async(|when, then| {
                when.method(GET).path("/my-issuer/.well-known/openid-configuration");
                then.status(200)
                    .header(header::CONTENT_TYPE.as_str(), mime::APPLICATION_JSON.as_ref())
                    .json_body(json!({
                        "issuer": server.url("/my-issuer"),
                        "authorization_endpoint": server.url("/my-issuer/oauth2/authorize"),
                        "token_endpoint": server.url("/my-issuer/oauth2/token"),
                        "jwks_uri": server.url("/.well-known/jwks.json"),
                        "response_types_supported": ["code", "id_token", "token id_token"],
                        "scopes_supported": ["openid"],
                    }));
            })
            .await;

        let client = HttpClient::try_new(httpmock_reqwest_client_builder()).unwrap();
        let metadata = OidcProviderMetadata::fetch_well_known_json(&client, &issuer_identifier)
            .await
            .unwrap();

        assert_eq!(metadata.issuer_identifier(), &issuer_identifier);
        mock_standard.assert_async().await;
        mock_legacy.assert_async().await;
    }

    #[rstest]
    #[case::authorization_code(GrantType::AuthorizationCode, "authorization_code")]
    #[case::pre_authorized_code(GrantType::PreAuthorizedCode, "urn:ietf:params:oauth:grant-type:pre-authorized_code")]
    fn test_grant_type_serialization(#[case] grant_type: GrantType, #[case] expected: &str) {
        assert_eq!(serde_json::to_value(grant_type).unwrap(), json!(expected));
        assert_eq!(
            serde_json::from_value::<GrantType>(json!(expected)).unwrap(),
            grant_type
        );
        assert_eq!(grant_type.to_string(), expected);
    }

    /// Deserialize minimal Authorization Server metadata, with `grant_types_supported` set to the given JSON value or
    /// omitted when `None`.
    fn metadata_with_grant_types(
        grant_types_supported: Option<serde_json::Value>,
    ) -> Result<AuthorizationServerMetadata, serde_json::Error> {
        let mut metadata_json = json!({
            "issuer": "https://example.com",
            "token_endpoint": "https://example.com/token",
            "response_types_supported": ["code"],
        });
        if let Some(grant_types_supported) = grant_types_supported {
            metadata_json["grant_types_supported"] = grant_types_supported;
        }

        serde_json::from_value(metadata_json)
    }

    #[rstest]
    #[case::omitted(None, true, false)]
    #[case::empty(Some(json!([])), false, false)]
    #[case::authorization_code(Some(json!(["authorization_code"])), true, false)]
    #[case::pre_authorized_code(
        Some(json!(["urn:ietf:params:oauth:grant-type:pre-authorized_code"])),
        false,
        true
    )]
    #[case::both(
        Some(json!(["authorization_code", "urn:ietf:params:oauth:grant-type:pre-authorized_code"])),
        true,
        true
    )]
    #[case::known_and_unknown(Some(json!(["implicit", "refresh_token", "authorization_code"])), true, false)]
    #[case::only_unknown(Some(json!(["implicit", "refresh_token"])), false, false)]
    fn test_supports_grant_type(
        #[case] grant_types_supported: Option<serde_json::Value>,
        #[case] expected_authorization_code: bool,
        #[case] expected_pre_authorized_code: bool,
    ) {
        let metadata = metadata_with_grant_types(grant_types_supported).expect("metadata should deserialize");

        assert_eq!(
            metadata.supports_grant_type(GrantType::AuthorizationCode),
            expected_authorization_code
        );
        assert_eq!(
            metadata.supports_grant_type(GrantType::PreAuthorizedCode),
            expected_pre_authorized_code
        );
    }

    #[test]
    fn test_pre_authorized_code_only_without_response_types_supported() {
        let metadata: AuthorizationServerMetadata = serde_json::from_value(json!({
            "issuer": "https://example.com",
            "token_endpoint": "https://example.com/token",
            "grant_types_supported": ["urn:ietf:params:oauth:grant-type:pre-authorized_code"],
        }))
        .expect("metadata without response_types_supported should deserialize");

        assert!(metadata.response_types_supported.is_empty());
        assert!(metadata.supports_grant_type(GrantType::PreAuthorizedCode));
    }

    #[rstest]
    #[case::null(json!(null))]
    #[case::string(json!("authorization_code"))]
    #[case::number_entry(json!(["authorization_code", 7]))]
    #[case::null_entry(json!(["authorization_code", null]))]
    fn test_grant_types_supported_invalid_error(#[case] grant_types_supported: serde_json::Value) {
        let _error = metadata_with_grant_types(Some(grant_types_supported))
            .expect_err("metadata with invalid grant_types_supported should not deserialize");
    }
}

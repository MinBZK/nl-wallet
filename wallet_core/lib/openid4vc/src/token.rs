use derive_more::Debug;
use oauth::pkce::PkceS256CodeVerifier;
use oauth::token::AccessToken;
use oauth::token::AuthorizationCode;
use oauth::token::TokenRequest;
use oauth::token::TokenResponse;
use oauth::token::TokenType;
use serde::Deserialize;
use serde::Serialize;
use serde_with::TryFromInto;
use serde_with::json::JsonString;
use serde_with::serde_as;
use serde_with::skip_serializing_none;
use url::Url;

use crate::authorization_details::IssuerAuthorizationDetails;
use crate::authorization_details::IssuerAuthorizationDetailsEntries;
use crate::authorization_details::WalletAuthorizationDetails;
use crate::authorization_details::WalletAuthorizationDetailsEntries;

/// An OAuth 2.0 Token Request as defined by RFC 6749, extended with the VCI-specific `authorization_details`
/// parameter.
///
/// Sent URL-encoded in request body to POST /token. A DPoP HTTP header may be included.
///
/// See: <https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#section-6.1> and
/// <https://www.rfc-editor.org/rfc/rfc6749.html#section-4.1.3>.
#[serde_as]
#[skip_serializing_none]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VciTokenRequest {
    #[serde(flatten)]
    pub oauth_request: TokenRequest<TokenRequestGrantType>,

    #[serde_as(as = "Option<JsonString<TryFromInto<WalletAuthorizationDetailsEntries>>>")]
    pub authorization_details: Option<WalletAuthorizationDetails>,
}

impl VciTokenRequest {
    pub fn new_authorization_code(
        authorization_code: AuthorizationCode,
        redirect_uri: Url,
        code_verifier: PkceS256CodeVerifier,
    ) -> Self {
        Self::new_authorization_code_with_client_id(authorization_code, redirect_uri, code_verifier, None)
    }

    pub fn new_authorization_code_with_client_id(
        authorization_code: AuthorizationCode,
        redirect_uri: Url,
        code_verifier: PkceS256CodeVerifier,
        client_id: Option<String>,
    ) -> Self {
        Self {
            oauth_request: TokenRequest {
                grant_type: TokenRequestGrantType::AuthorizationCode {
                    code: authorization_code,
                },
                client_id,
                redirect_uri: Some(redirect_uri),
                scope: None,
                code_verifier: Some(code_verifier),
            },
            authorization_details: None,
        }
    }

    pub fn new_pre_authorized(pre_authorized_code: AuthorizationCode, tx_code: Option<String>) -> Self {
        Self {
            oauth_request: TokenRequest {
                grant_type: TokenRequestGrantType::PreAuthorizedCode {
                    pre_authorized_code,
                    tx_code,
                },
                // Not required as our implementation sends a WIA which contains the client_id in the sub
                client_id: None,
                redirect_uri: None,
                scope: None,
                code_verifier: None,
            },
            authorization_details: None,
        }
    }

    /// Retrieve either the authorization code or the pre-authorized code, depending on the authorization grant type.
    pub fn code(&self) -> &AuthorizationCode {
        match &self.oauth_request.grant_type {
            TokenRequestGrantType::AuthorizationCode { code } => code,
            TokenRequestGrantType::PreAuthorizedCode {
                pre_authorized_code, ..
            } => pre_authorized_code,
        }
    }

    /// Retrieve the Transaction Code from this Token Request, if the grant type is Pre-Authorized.
    pub fn tx_code(&self) -> Option<&str> {
        match &self.oauth_request.grant_type {
            TokenRequestGrantType::AuthorizationCode { .. } => None,
            TokenRequestGrantType::PreAuthorizedCode { tx_code, .. } => tx_code.as_deref(),
        }
    }
}

#[skip_serializing_none]
#[derive(Debug, Clone, Serialize, Deserialize, strum::Display)]
#[serde(rename = "snake_case")]
#[serde(tag = "grant_type")]
pub enum TokenRequestGrantType {
    #[serde(rename = "authorization_code")]
    AuthorizationCode { code: AuthorizationCode },

    /// When the Token Request is for the Pre-Authorized Code Flow, it contains the following extension parameters, as
    /// defined in OpenID4VCI.
    ///
    /// Source: <https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#section-6.1>
    #[serde(rename = "urn:ietf:params:oauth:grant-type:pre-authorized_code")]
    PreAuthorizedCode {
        /// The code representing the authorization to obtain Credentials of a certain type. This parameter MUST be
        /// present if the grant_type is `urn:ietf:params:oauth:grant-type:pre-authorized_code`.
        #[serde(rename = "pre-authorized_code")]
        pre_authorized_code: AuthorizationCode,

        /// OPTIONAL. String value containing a Transaction Code value itself. This value MUST be present if a
        /// `tx_code` object was present in the Credential Offer (including if the object was empty). This parameter
        /// MUST only be used if the grant_type is `urn:ietf:params:oauth:grant-type:pre-authorized_code`.
        tx_code: Option<String>,
    },
}

/// See
/// <https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#section-6.2>
/// and <https://www.rfc-editor.org/rfc/rfc6749.html#section-5.1>.
#[serde_as]
#[skip_serializing_none]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VciTokenResponse {
    #[serde(flatten)]
    pub oauth_response: TokenResponse,

    /// REQUIRED when the authorization_details parameter, as defined in Section 5.1.1, is used in either the
    /// Authorization Request or Token Request. OPTIONAL when scope parameter was used to request issuance of a
    /// Credential of a certain Credential Configuration.
    #[serde_as(as = "Option<TryFromInto<IssuerAuthorizationDetailsEntries>>")]
    pub authorization_details: Option<IssuerAuthorizationDetails>,
}

impl VciTokenResponse {
    pub fn new(access_token: AccessToken) -> Self {
        Self::new_vci(access_token, None)
    }

    pub fn new_vci(access_token: AccessToken, authorization_details: Option<IssuerAuthorizationDetails>) -> Self {
        Self {
            oauth_response: TokenResponse::new(access_token, TokenType::DPoP),
            authorization_details,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::time::Duration;

    use itertools::Itertools;
    use oauth::pkce::PkceS256CodeVerifier;
    use rstest::rstest;
    use serde_json::json;
    use utils::vec_nonempty;

    use super::TokenRequestGrantType;
    use super::TokenType;
    use super::VciTokenRequest;
    use super::VciTokenResponse;

    #[rstest]
    fn token_request_serialization(
        #[values(
            /// without_tx_code
            None,
            /// empty_tx_code
            Some(""),
            /// with_tx_code
            Some("transaction-code"),
        )]
        input_tx_code: Option<&str>,
    ) {
        #[rustfmt::skip]
        let expected_query_string = format!(
            "grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Apre-authorized_code\
                &pre-authorized_code=123\
                {}\
                &client_id=myclient\
                &redirect_uri=https%3A%2F%2Fexample.com%2F\
                &code_verifier=myverifier",
            input_tx_code.map(|tx_code| format!("&tx_code={tx_code}")).unwrap_or_default()
        );

        let token_request = VciTokenRequest {
            oauth_request: oauth::token::TokenRequest {
                grant_type: TokenRequestGrantType::PreAuthorizedCode {
                    pre_authorized_code: "123".to_string().into(),
                    tx_code: input_tx_code.map(str::to_string),
                },
                client_id: Some("myclient".to_string()),
                redirect_uri: Some("https://example.com".parse().unwrap()),
                scope: None,
                code_verifier: Some(PkceS256CodeVerifier::new("myverifier".to_string())),
            },
            authorization_details: None,
        };
        let query_string = serde_qs::to_string(&token_request).expect("token request should serialize to query string");

        assert_eq!(query_string, expected_query_string);

        let deserialized_token_request = serde_qs::from_str::<VciTokenRequest>(&query_string)
            .expect("token request should deserialize from query string");

        let TokenRequestGrantType::PreAuthorizedCode {
            pre_authorized_code,
            tx_code,
        } = &deserialized_token_request.oauth_request.grant_type
        else {
            panic!("deserialized grant type should be pre-authorized");
        };

        assert_eq!(pre_authorized_code.as_ref(), "123");
        assert_eq!(tx_code.as_deref(), input_tx_code);
    }

    #[test]
    fn token_response_serialization() {
        let token_response = VciTokenResponse {
            oauth_response: oauth::token::TokenResponse {
                access_token: "access_token".to_string().into(),
                token_type: TokenType::Bearer,
                scope: Some(HashSet::from(["scope1".parse().unwrap(), "scope2".parse().unwrap()])),
                expires_in: None,
                refresh_token: None,
            },
            authorization_details: None,
        };

        let mut json =
            serde_json::to_value(token_response).expect("should be able to serialize VciTokenResponse to JSON value");

        // Sort scope values, as their order is not deterministic.
        json["scope"] = json
            .get("scope")
            .unwrap()
            .as_str()
            .unwrap()
            .split(' ')
            .sorted()
            .join(" ")
            .into();

        let expected_json = json!({
            "access_token": "access_token",
            "token_type": "Bearer",
            "scope": "scope1 scope2"
        });

        assert_eq!(json, expected_json);
    }

    #[test]
    fn token_response_deserialization() {
        let json = json!({
            "access_token": "token",
            "token_type": "DPoP"
        });

        let token_response = serde_json::from_value::<VciTokenResponse>(json.clone())
            .expect("should be able to deserialize VciTokenResponse from JSON value");

        assert_eq!(token_response.oauth_response.access_token.as_ref(), "token");
        assert_eq!(token_response.oauth_response.token_type, TokenType::DPoP);
        assert!(token_response.oauth_response.refresh_token.is_none());
        assert!(token_response.oauth_response.scope.is_none());
        assert!(token_response.oauth_response.expires_in.is_none());

        let serialized_json =
            serde_json::to_value(token_response).expect("should be able to serialize VciTokenResponse to JSON value");

        assert_eq!(json, serialized_json);
    }

    #[test]
    fn token_request_deserialize_pre_authorized_example() {
        // Source: <https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#section-6.1.1-3>
        let example = "grant_type=urn:ietf:params:oauth:grant-type:pre-authorized_code&\
                       pre-authorized_code=SplxlOBeZQQYbYS6WxSbIA&tx_code=493536&authorization_details=%5B%7B%22type%\
                       22%3A%20%22openid_credential%22%2C%20%22credential_configuration_id%22%3A%20%\
                       22UniversityDegreeCredential%22%7D%5D";

        let token_request =
            serde_qs::from_str::<VciTokenRequest>(example).expect("deserializing VciTokenRequest should succeed");

        let TokenRequestGrantType::PreAuthorizedCode {
            pre_authorized_code,
            tx_code,
        } = &token_request.oauth_request.grant_type
        else {
            panic!("grant type should be pre-authorized");
        };

        assert_eq!(pre_authorized_code.as_ref(), "SplxlOBeZQQYbYS6WxSbIA");
        assert_eq!(tx_code.as_deref(), Some("493536"));

        assert!(token_request.oauth_request.client_id.is_none());
        assert!(token_request.oauth_request.redirect_uri.is_none());
        assert!(token_request.oauth_request.scope.is_none());

        let authorization_details = token_request
            .authorization_details
            .as_ref()
            .expect("authorization_details should be present in Authorization Request");

        let entry_container = authorization_details
            .as_ref()
            .iter()
            .exactly_one()
            .expect("there should exactly one authorization_details entry");

        assert_eq!(
            entry_container.entry.credential_configuration_id.as_ref(),
            "UniversityDegreeCredential"
        );
    }

    #[test]
    fn token_response_deserialize_example() {
        // Source: <https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#section-6.2-6>
        let example_json = json!({
            "access_token": "eyJhbGciOiJSUzI1NiIsInR5cCI6Ikp..sHQ",
            "token_type": "Bearer",
            "expires_in": 86400,
            "authorization_details": [
                {
                    "type": "openid_credential",
                    "credential_configuration_id": "UniversityDegreeCredential",
                    "credential_identifiers": [
                        "CivilEngineeringDegree-2023",
                        "ElectricalEngineeringDegree-2023"
                    ]
                }
            ]
        });

        let token_response = serde_json::from_value::<VciTokenResponse>(example_json)
            .expect("deserializing VciTokenResponse should succeed");

        assert_eq!(
            token_response.oauth_response.access_token.as_ref(),
            "eyJhbGciOiJSUzI1NiIsInR5cCI6Ikp..sHQ"
        );
        assert_eq!(token_response.oauth_response.token_type, TokenType::Bearer);
        assert!(token_response.oauth_response.refresh_token.is_none());
        assert!(token_response.oauth_response.scope.is_none());
        assert_eq!(token_response.oauth_response.expires_in, Some(Duration::from_hours(24)));

        let authorization_details = token_response
            .authorization_details
            .as_ref()
            .expect("authorization_details should be present in Authorization Request");

        let entry_container = authorization_details
            .as_ref()
            .iter()
            .exactly_one()
            .expect("there should exactly one authorization_details entry");

        assert_eq!(
            entry_container.entry.config_entry.credential_configuration_id.as_ref(),
            "UniversityDegreeCredential"
        );
        assert_eq!(
            entry_container.entry.credential_identifiers,
            vec_nonempty![
                "CivilEngineeringDegree-2023".to_string().into(),
                "ElectricalEngineeringDegree-2023".to_string().into()
            ]
            .into()
        );
    }
}

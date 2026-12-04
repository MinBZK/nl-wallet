use error_category::ErrorCategory;
use oauth::authorization::ResponseType;
use url::Url;

use crate::metadata::oauth_metadata::IssuerAuthorizationServerMetadata;

#[derive(Debug, thiserror::Error, ErrorCategory)]
#[category(critical)]
pub enum AuthorizationEndpointsError {
    #[error("oauth metadata does not list the \"code\" response type as supported")]
    CodeResponseTypeNotSupported,

    #[error("oauth metadata has no authorization endpoint")]
    NoAuthorizationEndpoint,

    #[error("oauth metadata has no pushed authorization request endpoint")]
    NoPushedAuthorizationEndpoint,
}

/// Helper type that is internal to the `wallet_issuance` sub-module. It represents the subset of OAuth 2.0 metadata
/// that is relevant to the Authorization Code flow. Converting to it checks that the Authorization Server supports
/// the `code` response type, which the Authorization Request of this flow uses.
#[derive(Debug, Clone)]
pub struct AuthorizationEndpoints {
    pub authorization_endpoint: Url,
    pub par_endpoint: Url,
    pub token_endpoint: Url,
    pub challenge_endpoint: Option<Url>,
}

impl TryFrom<IssuerAuthorizationServerMetadata> for AuthorizationEndpoints {
    type Error = AuthorizationEndpointsError;

    fn try_from(value: IssuerAuthorizationServerMetadata) -> Result<Self, Self::Error> {
        // Only an Authorization Server that supports nothing but the Pre-Authorized Code grant may omit
        // `response_types_supported`, see
        // <https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#section-12.2.4-3>. When omitted,
        // it is empty, so this check fails.
        if !value
            .oauth_metadata
            .response_types_supported
            .contains(&ResponseType::Code.to_string())
        {
            return Err(AuthorizationEndpointsError::CodeResponseTypeNotSupported);
        }

        let authorization_endpoint = value
            .oauth_metadata
            .authorization_endpoint
            .ok_or(AuthorizationEndpointsError::NoAuthorizationEndpoint)?;

        let pushed_authorization_request_endpoint = value
            .par_metadata_extension
            .pushed_authorization_request_endpoint
            .ok_or(AuthorizationEndpointsError::NoPushedAuthorizationEndpoint)?;

        let endpoints = Self {
            authorization_endpoint,
            par_endpoint: pushed_authorization_request_endpoint,
            token_endpoint: value.oauth_metadata.token_endpoint,
            challenge_endpoint: value.client_attestation_metadata_extension.challenge_endpoint,
        };

        Ok(endpoints)
    }
}

#[cfg(test)]
mod test {
    use std::assert_matches;

    use rstest::rstest;

    use super::AuthorizationEndpoints;
    use super::AuthorizationEndpointsError;
    use crate::metadata::oauth_metadata::IssuerAuthorizationServerMetadata;

    const ISSUER_URL: &str = "https://example.com";

    #[test]
    fn authorization_endpoints_try_from_authorization_server_metadata_ok() {
        let oauth_metadata = IssuerAuthorizationServerMetadata::new_mock(ISSUER_URL.parse().unwrap());

        let _endpoints = AuthorizationEndpoints::try_from(oauth_metadata)
            .expect("extract authorization enpoints from OAuth metadata should succeed");
    }

    #[rstest]
    #[case::omitted(&[])]
    #[case::other(&["id_token", "code id_token"])]
    fn authorization_endpoints_try_from_authorization_server_metadata_error_code_response_type_not_supported(
        #[case] response_types_supported: &[&str],
    ) {
        let mut oauth_metadata = IssuerAuthorizationServerMetadata::new_mock(ISSUER_URL.parse().unwrap());
        oauth_metadata.oauth_metadata.response_types_supported =
            response_types_supported.iter().map(ToString::to_string).collect();

        let error = AuthorizationEndpoints::try_from(oauth_metadata)
            .expect_err("extract authorization enpoints from OAuth metadata should fail");

        assert_matches!(error, AuthorizationEndpointsError::CodeResponseTypeNotSupported);
    }

    #[test]
    fn authorization_endpoints_try_from_authorization_server_metadata_error_no_authorization_endpoint() {
        let mut oauth_metadata = IssuerAuthorizationServerMetadata::new_mock(ISSUER_URL.parse().unwrap());
        oauth_metadata.oauth_metadata.authorization_endpoint = None;

        let error = AuthorizationEndpoints::try_from(oauth_metadata)
            .expect_err("extract authorization enpoints from OAuth metadata should fail");

        assert_matches!(error, AuthorizationEndpointsError::NoAuthorizationEndpoint);
    }

    #[test]
    fn authorization_endpoints_try_from_authorization_server_metadata_error_no_par_endpoint() {
        let mut oauth_metadata = IssuerAuthorizationServerMetadata::new_mock(ISSUER_URL.parse().unwrap());
        oauth_metadata
            .par_metadata_extension
            .pushed_authorization_request_endpoint = None;

        let error = AuthorizationEndpoints::try_from(oauth_metadata)
            .expect_err("extract authorization enpoints from OAuth metadata should fail");

        assert_matches!(error, AuthorizationEndpointsError::NoPushedAuthorizationEndpoint);
    }
}

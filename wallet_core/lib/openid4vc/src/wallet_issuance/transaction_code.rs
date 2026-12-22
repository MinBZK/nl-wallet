use std::collections::HashMap;
use std::num::NonZeroU8;

use oauth::issuer_identifier::IssuerIdentifier;
use oauth::token::AuthorizationCode;
use url::Url;
use wscd::wia::WiaClient;

use super::TransactionCodeHints;
use super::TransactionCodeSession;
use super::WalletIssuanceError;
use super::encryption::CredentialMessageEncryptionParameters;
use super::issuance_session::HttpIssuanceSession;
use super::issuance_session::HttpVcMessageClient;
use super::issuance_session::VcMessageClient;
use super::issuer_registration::IssuerRegistration;
use crate::metadata::issuer_metadata::CredentialConfiguration;
use crate::metadata::issuer_metadata::CredentialConfigurationId;
use crate::metadata::issuer_metadata::IssuerEndpoints;

/// An issuance session that is waiting for the user to input a Transaction Code before it continues with credential
/// issuance by sending a Token Request. Contained within it is the necessary data from the Credential Offer, Issuer
/// Metadata and OAuth Metadata.
#[derive(Debug)]
pub struct HttpTransactionCodeSession<H = HttpVcMessageClient> {
    message_client: H,
    pre_authorized_code: AuthorizationCode,
    transaction_code_hints: TransactionCodeHints,
    credential_configurations: HashMap<CredentialConfigurationId, CredentialConfiguration>,
    credential_issuer: IssuerIdentifier,
    issuer_endpoints: IssuerEndpoints,
    issuer_registration: IssuerRegistration,
    batch_size: NonZeroU8,
    encryption_parameters: Option<CredentialMessageEncryptionParameters>,
    token_endpoint: Url,
    challenge_endpoint: Option<Url>,
    authorization_server: IssuerIdentifier,
}

impl<H> HttpTransactionCodeSession<H> {
    #[expect(clippy::too_many_arguments, reason = "internal constructor method")]
    pub(super) fn new(
        message_client: H,
        pre_authorized_code: AuthorizationCode,
        transaction_code_hints: TransactionCodeHints,
        credential_configurations: HashMap<CredentialConfigurationId, CredentialConfiguration>,
        credential_issuer: IssuerIdentifier,
        issuer_endpoints: IssuerEndpoints,
        issuer_registration: IssuerRegistration,
        batch_size: NonZeroU8,
        encryption_parameters: Option<CredentialMessageEncryptionParameters>,
        token_endpoint: Url,
        challenge_endpoint: Option<Url>,
        authorization_server: IssuerIdentifier,
    ) -> Self {
        Self {
            message_client,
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
        }
    }
}

impl<H> TransactionCodeSession for HttpTransactionCodeSession<H>
where
    H: VcMessageClient + Clone,
{
    type Issuance = HttpIssuanceSession<H>;

    fn transaction_code_hints(&self) -> &TransactionCodeHints {
        &self.transaction_code_hints
    }

    async fn submit_transaction_code(
        &self,
        transaction_code: String,
        wia_client: &impl WiaClient,
    ) -> Result<Self::Issuance, WalletIssuanceError> {
        HttpIssuanceSession::create_pre_authorized_code(
            self.message_client.clone(),
            self.pre_authorized_code.clone(),
            Some(transaction_code),
            self.credential_configurations.clone(),
            self.credential_issuer.clone(),
            self.issuer_endpoints.clone(),
            self.issuer_registration.clone(),
            self.batch_size,
            self.encryption_parameters.clone(),
            self.token_endpoint.clone(),
            self.challenge_endpoint.clone(),
            wia_client,
            &self.authorization_server,
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;
    use std::sync::Arc;

    use attestation_types::credential_format::Format;
    use attestation_types::credential_kind::CredentialKind;
    use attestation_types::pid_constants::PID_ATTESTATION_TYPE;
    use futures::FutureExt;
    use itertools::Itertools;
    use itertools::Position;
    use jwt::nonce::Nonce;
    use mockall::Sequence;
    use oauth::dpop::DpopNonce;
    use oauth::errors::ErrorResponse;
    use oauth::errors::RemoteErrorCode;
    use rstest::rstest;
    use sd_jwt_vc_metadata::TypeMetadata;
    use sd_jwt_vc_metadata::TypeMetadataDocuments;
    use wscd::wia::mock::MockWiaClient;

    use super::super::Attempt;
    use super::super::TransactionCodeHints;
    use super::super::TransactionCodeInputMode;
    use super::super::TransactionCodeSession;
    use super::super::WalletIssuanceError;
    use super::super::authorization::AuthorizationChallenge;
    use super::super::authorization::AuthorizationServerResponse;
    use super::super::issuance_session::MockVcMessageClient;
    use super::super::issuer_registration::IssuerRegistration;
    use super::HttpTransactionCodeSession;
    use crate::errors::VciTokenErrorCode;
    use crate::metadata::issuer_metadata::CredentialConfigurationId;
    use crate::metadata::issuer_metadata::IssuerMetadata;
    use crate::metadata::oauth_metadata::IssuerAuthorizationServerMetadata;
    use crate::token::VciTokenResponse;

    /// Models responses from the `Issuer` to the Token Request, which is one of four cases:
    ///
    /// 1. The Issuer processed the Token Request successfully and generated a Token Response.
    /// 2. The provided `tx_code` was not correct and the Issuer returned an `invalid_tx_code` error.
    /// 3. The Issuer instructs the Wallet to use a specific DPoP nonce.
    /// 4. The Issuer instructs the Wallet to use a specific attestation challenge.
    #[derive(Debug, Clone, Copy)]
    enum TokenResponse {
        Success,
        InvalidTransactionCode,
        UseDpopNonce,
        UseAttestationChallenge,
    }

    impl TokenResponse {
        /// Create the exact value `VcMessageClient::request_token()` should return to emulate the Issuer response.
        fn response(
            self,
        ) -> Result<AuthorizationServerResponse<(VciTokenResponse, Option<DpopNonce>)>, WalletIssuanceError> {
            match self {
                Self::Success => Ok(Attempt::Success((
                    VciTokenResponse::new("access_token".to_string().into()),
                    None,
                ))),
                Self::InvalidTransactionCode => Err(WalletIssuanceError::VciTokenRequest(Box::new(ErrorResponse {
                    error: RemoteErrorCode::Known(VciTokenErrorCode::InvalidTxCode),
                    error_description: None,
                    error_uri: None,
                }))),
                Self::UseDpopNonce => Ok(Attempt::Challenge(AuthorizationChallenge::UseDpopNonce {
                    nonce: DpopNonce::new_random(),
                    attestation_challenge: None,
                })),
                Self::UseAttestationChallenge => {
                    Ok(Attempt::Challenge(AuthorizationChallenge::UseAttestationChallenge {
                        attestation_challenge: Nonce::from("attestation_challenge".to_string()),
                        nonce: None,
                    }))
                }
            }
        }
    }

    fn create_transaction_code_session(
        message_client: MockVcMessageClient,
    ) -> HttpTransactionCodeSession<Arc<MockVcMessageClient>> {
        let issuer_metadata = IssuerMetadata::new_mock(
            "https://example.com".parse().unwrap(),
            vec![(
                CredentialConfigurationId::from("config_id".to_string()),
                CredentialKind::new(Format::SdJwt, PID_ATTESTATION_TYPE.to_string()),
            )],
        );
        let oauth_metadata = IssuerAuthorizationServerMetadata::new_mock(issuer_metadata.credential_issuer.clone());
        let batch_size = issuer_metadata.batch_size().try_into().unwrap();

        HttpTransactionCodeSession::new(
            Arc::new(message_client),
            "pre_authorized_code".to_string().into(),
            TransactionCodeHints {
                input_mode: TransactionCodeInputMode::Numeric,
                length: None,
                description: None,
            },
            issuer_metadata.credential_configurations_supported,
            issuer_metadata.credential_issuer,
            issuer_metadata.endpoints,
            IssuerRegistration::new_mock(),
            batch_size,
            None,
            oauth_metadata.oauth_metadata.token_endpoint,
            oauth_metadata.client_attestation_metadata_extension.challenge_endpoint,
            oauth_metadata.oauth_metadata.issuer,
        )
    }

    /// Test submitting a sequence of transaction codes to [`HttpTransactionCodeSession`], each with a sequence of
    /// Issuer responses. The test assumes the following about these sequences:
    ///
    /// 1. The last response in a sequence is `TokenResponse::InvalidTransactionCode`, for every Transaction Code but
    ///    the last one.
    /// 2. The last response of the final Transaction Code is `TokenResponse::Success`.
    /// 3. At most one `UseDpopNonce` and one `UseAttestationChallenge` is used per transaction code.
    #[rstest]
    #[case::correct_transaction_code(vec![("123456", vec![TokenResponse::Success])])]
    #[case::correct_transaction_code_use_dpop_nonce(
        vec![("123456", vec![TokenResponse::UseDpopNonce, TokenResponse::Success])]
    )]
    #[case::correct_transaction_code_use_attestation_challenge(
        vec![("123456", vec![TokenResponse::UseAttestationChallenge, TokenResponse::Success])]
    )]
    #[case::retry_after_invalid_transaction_code(
        vec![
            ("654321", vec![TokenResponse::InvalidTransactionCode]),
            ("123456", vec![TokenResponse::Success]),
        ]
    )]
    #[case::many_retries_and_responses(
        vec![
            ("654321", vec![
                TokenResponse::UseAttestationChallenge,
                TokenResponse::UseDpopNonce,
                TokenResponse::InvalidTransactionCode,
            ]),
            ("111111", vec![
                TokenResponse::UseDpopNonce,
                TokenResponse::UseAttestationChallenge,
                TokenResponse::InvalidTransactionCode,
            ]),
            ("666666", vec![TokenResponse::InvalidTransactionCode]),
            ("123456", vec![TokenResponse::UseDpopNonce, TokenResponse::Success]),
        ]
    )]
    fn test_http_transaction_code_session_submit_transaction_code(
        #[case] attempts: Vec<(&'static str, Vec<TokenResponse>)>,
    ) {
        let mut message_client = MockVcMessageClient::new();
        let mut token_request_sequence = Sequence::new();

        // Set up all of the emulated responses in sequence on `MockVcMessageClient`.
        for (transaction_code, responses) in &attempts {
            for &response in responses {
                message_client
                    .expect_request_token()
                    .once()
                    .in_sequence(&mut token_request_sequence)
                    .withf(|_url, token_request, _dpop_header, _wia_disclosure| {
                        token_request.code().as_ref() == "pre_authorized_code"
                            && token_request.tx_code() == Some(*transaction_code)
                    })
                    .return_once(move |_url, _token_request, _dpop_header, _wia_disclosure| response.response());
            }
        }

        message_client
            .expect_request_challenge()
            .returning(|_url| Ok(Nonce::from("endpoint_challenge".to_string())));

        message_client.expect_request_type_metadata().returning(|_url| {
            let (_, _, metadata_documents) = TypeMetadataDocuments::from_single_example(TypeMetadata::pid_example());

            Ok(metadata_documents)
        });

        let session = create_transaction_code_session(message_client);
        let wia_client = MockWiaClient::new();

        // Try all of the transaction codes in sequence and assume that only the very last one succeeds and that the
        // implementation handles retries caused by challenge responses internally.
        for (position, (transaction_code, _responses)) in attempts.into_iter().with_position() {
            let result = session
                .submit_transaction_code(transaction_code.to_string(), &wia_client)
                .now_or_never()
                .unwrap();

            match position {
                Position::First | Position::Middle => {
                    let error = result.expect_err("submitting a wrong Transaction Code should fail");

                    assert_matches!(
                        error,
                        WalletIssuanceError::VciTokenRequest(response)
                            if response.error == RemoteErrorCode::Known(VciTokenErrorCode::InvalidTxCode)
                    );
                }
                Position::Last | Position::Only => {
                    let _issuance_session = result.expect("submitting the correct Transaction Code should succeed");
                }
            }
        }
    }
}

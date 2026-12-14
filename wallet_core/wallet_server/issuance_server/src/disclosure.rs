use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use attestation_data::disclosure::DisclosedAttestations;
use dcql::unique_id_vec::UniqueIdVec;
use http_utils::client::TlsPinningConfig;
use http_utils::reqwest::IntoReqwestClient;
use http_utils::reqwest::ReqwestClient;
use http_utils::reqwest::ReqwestClientUrl;
use itertools::Itertools;
use oauth::errors::BoxedErrorWithCode;
use oauth::errors::ErrorWithCode;
use openid4vc::errors::PostAuthResponseErrorCode;
use openid4vc::issuable_document::IssuableDocument;
use openid4vc::issuer::IssuanceData;
use openid4vc::pre_authorizing_issuer::CredentialOfferType;
use openid4vc::pre_authorizing_issuer::PreAuthorizedSessionError;
use openid4vc::pre_authorizing_issuer::PreAuthorizingIssuer;
use openid4vc::server_state::SessionStore;
use openid4vc::verifier::DisclosureResultHandler;
use utils::vec_at_least::VecNonEmpty;

#[derive(Debug, thiserror::Error)]
pub enum AttributesFetcherError {
    #[error("unknown usecase: {0}")]
    UnknownUsecase(String),
    #[error("failed to fetch attributes to be issued: {0}")]
    AttestationsFetching(#[from] reqwest::Error),
}

/// Represents types that can take disclosed attributes and respond with attestations to be issued.
#[trait_variant::make(Send)]
pub trait AttributesFetcher {
    type Error: std::error::Error + Send + Sync + 'static;

    async fn attributes(
        &self,
        usecase_id: &str,
        disclosed: &UniqueIdVec<DisclosedAttestations>,
    ) -> Result<Vec<IssuableDocument>, Self::Error>;
}

pub struct HttpAttributesFetcher {
    urls: HashMap<String, ReqwestClient>,
}

impl HttpAttributesFetcher {
    pub fn try_new(urls: HashMap<String, TlsPinningConfig>) -> Result<Self, reqwest::Error> {
        let urls = urls
            .into_iter()
            .map(|(id, config)| Ok((id, config.try_into_json_client()?)))
            .try_collect()?;

        Ok(Self { urls })
    }
}

impl AttributesFetcher for HttpAttributesFetcher {
    type Error = AttributesFetcherError;

    async fn attributes(
        &self,
        usecase_id: &str,
        disclosed: &UniqueIdVec<DisclosedAttestations>,
    ) -> Result<Vec<IssuableDocument>, Self::Error> {
        let http_client = self
            .urls
            .get(usecase_id)
            .ok_or_else(|| AttributesFetcherError::UnknownUsecase(usecase_id.to_string()))?;

        let to_issue = http_client
            .send_custom_post(ReqwestClientUrl::Base, |request| request.json(&disclosed))
            .await?
            .error_for_status()?
            .json()
            .await?;

        Ok(to_issue)
    }
}

/// Receives disclosed attributes, exchanges those for attestations to be issued, and creates a new issuance session
/// by implementing [`DisclosureResultHandler`].
pub struct IssuanceResultHandler<AF, K, L, S, N> {
    pub attributes_fetcher: AF,
    pub pre_authorizing_issuer: Arc<PreAuthorizingIssuer<K, L, S, N>>,
}

#[derive(Debug, thiserror::Error)]
pub enum IssuanceResultHandlerError {
    #[error("failed to fetch attributes: {0}")]
    AttributesFetching(#[source] Box<dyn std::error::Error + Send + Sync + 'static>),

    #[error("no attestations to issue")]
    NoIssuableAttestations,

    #[error("could not create Pre-Authorized credential offer: {0}")]
    PreAuthorizedSession(#[source] PreAuthorizedSessionError),

    #[error("credential offer URL serialization failed: {0}")]
    CredentialOfferSerialization(#[source] serde_json::Error),
}

impl ErrorWithCode for IssuanceResultHandlerError {
    type ErrorCode = PostAuthResponseErrorCode;

    fn error_code(&self) -> Self::ErrorCode {
        match self {
            IssuanceResultHandlerError::NoIssuableAttestations => PostAuthResponseErrorCode::NoIssuableAttestations,
            _ => PostAuthResponseErrorCode::ServerError,
        }
    }
}

#[async_trait]
impl<AF, K, L, S, N> DisclosureResultHandler for IssuanceResultHandler<AF, K, L, S, N>
where
    AF: AttributesFetcher + Sync,
    K: Send + Sync,
    L: Send + Sync,
    S: SessionStore<IssuanceData> + Sync,
    N: Send + Sync,
{
    async fn disclosure_result(
        &self,
        usecase_id: &str,
        disclosed: &UniqueIdVec<DisclosedAttestations>,
    ) -> Result<HashMap<String, String>, BoxedErrorWithCode<PostAuthResponseErrorCode>> {
        let to_issue = self
            .attributes_fetcher
            .attributes(usecase_id, disclosed)
            .await
            .map_err(|e| BoxedErrorWithCode::new(IssuanceResultHandlerError::AttributesFetching(e.into())))?;

        // Return a specific error code if there are no attestations to be issued so the wallet
        // can distinguish this case from other (error) cases.
        let to_issue: VecNonEmpty<_> = to_issue
            .try_into()
            .map_err(|_| BoxedErrorWithCode::new(IssuanceResultHandlerError::NoIssuableAttestations))?;

        // Encode the full Credential Offer directly into the redirect URI, do not provide a Transaction Code.
        let credential_offer_container = self
            .pre_authorizing_issuer
            .new_session(to_issue, CredentialOfferType::ByValue, None)
            .await
            .map_err(|e| BoxedErrorWithCode::new(IssuanceResultHandlerError::PreAuthorizedSession(e)))?;

        let query_params = HashMap::from([credential_offer_container.into_query_pair()]);
        Ok(query_params)
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;
    use std::collections::HashSet;
    use std::num::NonZeroU8;
    use std::sync::Arc;

    use attestation_data::attributes::Attribute;
    use attestation_data::disclosure::DisclosedAttestation;
    use attestation_data::disclosure::DisclosedAttestations;
    use attestation_data::disclosure::DisclosedAttributes;
    use attestation_data::registration_certificate::RegistrationCertificateEnvelope;
    use attestation_data::registration_certificate::mock::MockRegistrationCertificate;
    use attestation_data::validity::IssuanceValidity;
    use attestation_types::credential_format::Format;
    use attestation_types::credential_kind::CredentialKind;
    use chrono::Days;
    use chrono::Utc;
    use crypto::server_keys::KeyPair;
    use crypto::server_keys::generate::Ca;
    use dcql::unique_id_vec::UniqueIdVec;
    use indexmap::IndexMap;
    use oauth::errors::ErrorWithCode;
    use openid4vc::credential_configurations::CredentialConfiguration;
    use openid4vc::credential_configurations::CredentialConfigurationFormat;
    use openid4vc::credential_configurations::CredentialConfigurationTypeMetadata;
    use openid4vc::credential_configurations::CredentialConfigurations;
    use openid4vc::credential_offer::CredentialOffer;
    use openid4vc::errors::PostAuthResponseErrorCode;
    use openid4vc::issuable_document::IssuableDocument;
    use openid4vc::issuer::Grant;
    use openid4vc::issuer::IssuanceData;
    use openid4vc::issuer::Issuer;
    use openid4vc::nonce::memory_store::MemoryNonceStore;
    use openid4vc::pre_authorizing_issuer::PreAuthorizingIssuer;
    use openid4vc::server_state::MemorySessionStore;
    use openid4vc::server_state::SessionStore;
    use openid4vc::server_state::SessionStoreTimeouts;
    use openid4vc::server_state::SessionToken;
    use openid4vc::verifier::DisclosureResultHandler;
    use p256::SecretKey;
    use p256::ecdsa::SigningKey;
    use p256::elliptic_curve::Generate;
    use sd_jwt_vc_metadata::TypeMetadataDocuments;
    use token_status_list::status_list_service::mock::MockStatusListService;
    use token_status_list::verification::verifier::RevocationStatus;
    use utils::vec_nonempty;

    use super::AttributesFetcher;
    use super::IssuanceResultHandler;

    pub struct TestAttributesFetcher;

    fn mock_disclosed_attrs(attestation_type: String) -> UniqueIdVec<DisclosedAttestations> {
        UniqueIdVec::try_from(vec![DisclosedAttestations {
            id: "id".try_into().unwrap(),
            attestations: vec_nonempty![DisclosedAttestation {
                attestation_type,
                attributes: DisclosedAttributes::MsoMdoc(IndexMap::new()),
                ca: "ca".to_string(),
                issuance_validity: IssuanceValidity::new(Utc::now(), Some(Utc::now()), Some(Utc::now())),
                revocation_status: Some(RevocationStatus::Valid),
                aki: vec![],
            }],
        }])
        .unwrap()
    }

    impl AttributesFetcher for TestAttributesFetcher {
        type Error = !;

        async fn attributes(
            &self,
            _usecase_id: &str,
            disclosed: &UniqueIdVec<DisclosedAttestations>,
        ) -> Result<Vec<IssuableDocument>, Self::Error> {
            // Insert the received attribute type into the issuable document to demonstrate that the
            // issued attributes can depend on the disclosed attributes.
            let attestation = disclosed.as_ref().first().unwrap().attestations.first();

            Ok(vec![
                IssuableDocument::try_new_with_random_id(
                    CredentialKind::new(Format::SdJwt, attestation.attestation_type.clone()),
                    IndexMap::from([("university".to_string(), Attribute::Text("University".to_string()))]).into(),
                )
                .expect("creating an IssuableDocument should not fail"),
            ])
        }
    }

    pub struct MockAttributesFetcher(pub Vec<IssuableDocument>);

    impl AttributesFetcher for MockAttributesFetcher {
        type Error = !;

        async fn attributes(
            &self,
            _usecase_id: &str,
            _disclosed: &UniqueIdVec<DisclosedAttestations>,
        ) -> Result<Vec<IssuableDocument>, Self::Error> {
            Ok(self.0.clone())
        }
    }

    type MockIssuer = Issuer<SigningKey, MockStatusListService, MemorySessionStore<IssuanceData>, MemoryNonceStore>;

    fn mock_issuer(sessions: Arc<MemorySessionStore<IssuanceData>>) -> MockIssuer {
        let ca = Ca::generate_issuer_mock_ca().unwrap();
        let metadata_keypair = ca.generate_wrpac_issuer_mock().unwrap();
        let issuance_keypair = ca.generate_issuer_mock().unwrap();
        let registration_certificate = MockRegistrationCertificate::new_issuer(
            metadata_keypair.certificate(),
            [CredentialKind::new(Format::SdJwt, "com.example.degree".to_string())],
        );

        let mut status_list = MockStatusListService::new();
        status_list
            .expect_start_refresh_job()
            .return_once(|| tokio::task::spawn(async {}).abort_handle());

        let credential_config = CredentialConfiguration {
            scope: "credential_config_id".parse().unwrap(),
            format: CredentialConfigurationFormat::new_sd_jwt_type_metadata(
                CredentialConfigurationTypeMetadata::try_new(
                    "com.example.degree",
                    TypeMetadataDocuments::degree_example().1,
                )
                .unwrap(),
            ),
            key_pair: KeyPair::new_from_signing_key(
                issuance_keypair.private_key().to_owned(),
                issuance_keypair.certificate().to_owned(),
            )
            .unwrap(),
            status_list,
            valid_days: Days::new(1),
        };

        // Normally this is its own CA; here we just reuse the ca we have.
        let wptl_trust_anchors = ca.to_trust_anchors();

        Issuer::new(
            "https://example.com".parse().unwrap(),
            metadata_keypair,
            RegistrationCertificateEnvelope::from_slice(registration_certificate.certificate.as_slice()).unwrap(),
            SecretKey::generate(),
            NonZeroU8::MIN,
            HashSet::new(),
            CredentialConfigurations::try_new([("credential_config_id".to_string().into(), credential_config)].into())
                .unwrap(),
            wptl_trust_anchors,
            sessions,
            MemoryNonceStore::new(),
        )
    }

    #[tokio::test]
    async fn it_works() {
        let sessions = Arc::new(MemorySessionStore::new(SessionStoreTimeouts::default()));

        let result_handler = IssuanceResultHandler {
            attributes_fetcher: TestAttributesFetcher,
            pre_authorizing_issuer: Arc::new(PreAuthorizingIssuer::new(mock_issuer(Arc::clone(&sessions)))),
        };

        // The MockAttributesFetcher will return this attestation type in the issuable documents.
        let mock_disclosed_type = "com.example.degree";
        let mock_disclosed_attrs = mock_disclosed_attrs(mock_disclosed_type.to_string());

        let query_params = &result_handler
            .disclosure_result("usecase_id", &mock_disclosed_attrs)
            .await
            .unwrap();
        let credential_offer: CredentialOffer = serde_json::from_str(&query_params["credential_offer"]).unwrap();

        let pre_authorized_code = credential_offer.grants.unwrap().pre_authorized_code.unwrap();

        // The session handler should have inserted a new issuance session in the session store.
        let IssuanceData::AuthCodeIssued(session) = sessions
            .get(&SessionToken::from(pre_authorized_code.pre_authorized_code))
            .await
            .unwrap()
            .unwrap()
            .data
        else {
            panic!("session absent or in unexpected state")
        };
        assert_matches!(session.grant, Grant::PreAuthorizedCode(None));

        // The session should contain an issuable attestation with our earlier disclosed attestation type.
        let (_config_id, document) = session.credential_ids_and_documents.as_ref().first().unwrap();
        assert_eq!(document.credential_kind.attestation_type, mock_disclosed_type);
    }

    #[tokio::test]
    async fn no_attestations_error() {
        let result_handler = IssuanceResultHandler {
            attributes_fetcher: MockAttributesFetcher(vec![]),
            pre_authorizing_issuer: Arc::new(PreAuthorizingIssuer::new(mock_issuer(Arc::new(
                MemorySessionStore::new(SessionStoreTimeouts::default()),
            )))),
        };

        let err = result_handler
            .disclosure_result("usecase_id", &mock_disclosed_attrs("vct".to_string()))
            .await
            .unwrap_err();

        assert!(matches!(
            err.error_code(),
            PostAuthResponseErrorCode::NoIssuableAttestations,
        ));
    }
}

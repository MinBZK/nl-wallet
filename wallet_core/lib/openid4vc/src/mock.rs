use std::iter;

use attestation_types::credential_format::Format;
use attestation_types::credential_kind::CredentialKind;
use dcql::disclosure::ExtendingVctRetriever;
use jwe::algorithm::EcdhAlgorithm;
use jwe::encryption::JwePublicKey;
use oauth::issuer_identifier::IssuerIdentifier;
use oauth::token::AuthorizationCode;
use p256::SecretKey;
use p256::elliptic_curve::Generate;
pub use wscd::mock::MOCK_WALLET_CLIENT_ID;

use crate::metadata::issuer_metadata::AtLeastTwoU64;
// Re-exported for convenience
use crate::metadata::issuer_metadata::BatchCredentialIssuance;
use crate::metadata::issuer_metadata::CredentialConfiguration;
use crate::metadata::issuer_metadata::CredentialConfigurationId;
use crate::metadata::issuer_metadata::CredentialMetadata;
use crate::metadata::issuer_metadata::CredentialRequestEncryption;
use crate::metadata::issuer_metadata::CredentialResponseEncryption;
use crate::metadata::issuer_metadata::IssuerEndpoints;
use crate::metadata::issuer_metadata::IssuerMetadata;
use crate::metadata::issuer_metadata::JoinCredentialConfigurationId;
use crate::token::VciTokenRequest;

pub struct ExtendingVctRetrieverStub;
impl ExtendingVctRetriever for ExtendingVctRetrieverStub {
    fn retrieve(&self, _vct_value: &str) -> impl Iterator<Item = &str> {
        iter::empty()
    }
}

impl IssuerMetadata {
    pub fn new_mock(
        issuer_identifier: IssuerIdentifier,
        credential_configs: Vec<(CredentialConfigurationId, CredentialKind)>,
    ) -> IssuerMetadata {
        let endpoints = IssuerEndpoints::new_mock(&issuer_identifier);

        let credential_configurations_supported = credential_configs
            .into_iter()
            .map(|(config_id, credential_kind)| {
                let scope = format!("{config_id}_scope").parse().unwrap();
                let type_metadata_uri = issuer_identifier
                    .as_issuer_url()
                    .join_issuer_url("/issuance/type_metadata")
                    .join_config_id(&config_id);

                let config = match credential_kind.format {
                    Format::MsoMdoc => CredentialConfiguration::new_mdoc_ecdsa_p256_sha256(
                        credential_kind.attestation_type.clone(),
                        scope,
                        CredentialMetadata::new_mdoc_example(&credential_kind.attestation_type, &[]),
                    ),
                    Format::SdJwt => CredentialConfiguration::new_sd_jwt_ecdsa_p256_sha256(
                        credential_kind.attestation_type,
                        scope,
                        CredentialMetadata::new_example(&[]),
                        Some(type_metadata_uri),
                    ),
                };

                (config_id, config)
            })
            .collect();

        Self {
            credential_issuer: issuer_identifier,
            authorization_servers: None,
            endpoints,
            credential_request_encryption: Some(CredentialRequestEncryption::new_mock()),
            credential_response_encryption: Some(CredentialResponseEncryption::new_required()),
            batch_credential_issuance: Some(BatchCredentialIssuance {
                batch_size: AtLeastTwoU64::try_new(10.try_into().unwrap()).unwrap(),
            }),
            display: None,
            issuer_info: None,
            credential_configurations_supported,
        }
    }
}

impl CredentialRequestEncryption {
    pub fn new_mock() -> Self {
        let credential_request_public_key = JwePublicKey::new(
            Some("key".to_string()),
            SecretKey::generate().public_key(),
            EcdhAlgorithm::EcdhEs,
        );

        Self::new(credential_request_public_key)
    }
}

impl IssuerEndpoints {
    pub fn new_mock(issuer_identifier: &IssuerIdentifier) -> Self {
        let issuer_url = issuer_identifier.as_issuer_url();
        let credential_endpoint = issuer_url.join_issuer_url("/issuance/credential");
        let nonce_endpoint = issuer_url.join_issuer_url("/issuance/nonce");
        let credential_preview_endpoint = issuer_url.join_issuer_url("/issuance/credential_preview");

        Self::new(credential_endpoint, nonce_endpoint, Some(credential_preview_endpoint))
    }
}

impl VciTokenRequest {
    pub fn new_mock() -> Self {
        Self::new_mock_with_pre_authorized_code("123".to_string().into())
    }

    pub fn new_mock_with_pre_authorized_code(pre_authorized_code: AuthorizationCode) -> Self {
        VciTokenRequest::new_pre_authorized(pre_authorized_code)
    }
}

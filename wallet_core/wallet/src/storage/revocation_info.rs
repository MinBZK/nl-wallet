use attestation_types::credential_format::Format;
use attestation_types::status_claim::StatusClaim;
use attestation_types::status_claim::StatusListClaim;
use chrono::DateTime;
use chrono::Utc;
use cose::SUPPORTED_SIGN1_ALGORITHMS;
use coset::iana;
use crypto::trust_anchor::TrustAnchors;
use entity::revocation_info;
use token_status_list::status_list_token::StatusListFormat;
use token_status_list::verification::client::StatusListClient;
use token_status_list::verification::verifier::RevocationStatus;
use token_status_list::verification::verifier::RevocationVerifier;
use utils::generator::Generator;
use uuid::Uuid;
use wallet_account::ACCEPTED_MDOC_ISSUER_ALGORITHMS;

/// An instance of an attestation copy's revocation information
#[derive(Debug, Clone)]
#[cfg_attr(test, derive(derive_more::Constructor))]
pub struct RevocationInfo {
    pub(super) attestation_copy_id: Uuid,
    pub(super) format: Format,
    pub(super) status_claim: StatusClaim,
}

impl RevocationInfo {
    pub fn attestation_copy_id(&self) -> Uuid {
        self.attestation_copy_id
    }

    /// For mdocs, ISO 18013-5 allows the same algorithms for the revocation list as it does for the MSO. The status
    /// list spec does not restrict them for SD-JWTs.
    fn accepted_cwt_algorithms(&self) -> &'static [iana::Algorithm] {
        match self.format {
            Format::MsoMdoc => ACCEPTED_MDOC_ISSUER_ALGORITHMS,
            Format::SdJwt => SUPPORTED_SIGN1_ALGORITHMS,
        }
    }

    pub async fn verify_revocation(
        &self,
        issuer_trust_anchors: &TrustAnchors,
        revocation_verifier: &RevocationVerifier<impl StatusListClient>,
        time: &impl Generator<DateTime<Utc>>,
    ) -> RevocationStatus {
        revocation_verifier
            .verify(
                issuer_trust_anchors,
                self.status_claim.clone(),
                StatusListFormat::for_credential_format(self.format),
                self.accepted_cwt_algorithms(),
                time,
            )
            .await
    }
}

impl From<revocation_info::RevocationInfo> for RevocationInfo {
    fn from(value: revocation_info::RevocationInfo) -> Self {
        RevocationInfo {
            attestation_copy_id: value.attestation_copy_id,
            format: value.attestation_format.into(),
            status_claim: StatusClaim::StatusList(StatusListClaim {
                uri: value.status_list_url.parse().expect("URL has been parsed before"),
                idx: value.status_list_index,
            }),
        }
    }
}

#[cfg(test)]
mod test {
    use std::assert_matches;
    use std::sync::Arc;

    use attestation_types::credential_format::Format;
    use attestation_types::status_claim::StatusClaim;
    use crypto::server_keys::generate::Ca;
    use futures::FutureExt;
    use token_status_list::verification::client::mock::StatusListClientStub;
    use token_status_list::verification::verifier::RevocationStatus;
    use token_status_list::verification::verifier::RevocationVerifier;
    use utils::generator::mock::MockTimeGenerator;
    use uuid::Uuid;

    use crate::storage::revocation_info::RevocationInfo;

    #[test]
    fn test_verify_revocation() {
        let ca = Ca::generate_issuer_mock_ca().unwrap();
        let issuer_cert = ca.generate_issuer_status_list_mock().unwrap();
        let issuer_trust_anchors = ca.to_trust_anchors();

        let revocation_verifier =
            RevocationVerifier::new_without_caching(Arc::new(StatusListClientStub::new(issuer_cert)));

        let revocation_info = RevocationInfo::new(Uuid::new_v4(), Format::SdJwt, StatusClaim::new_mock());

        let status = revocation_info
            .verify_revocation(
                &issuer_trust_anchors,
                &revocation_verifier,
                &MockTimeGenerator::default(),
            )
            .now_or_never()
            .unwrap();

        assert_matches!(status, RevocationStatus::Valid);
    }
}

use std::result::Result;

use chrono::DateTime;
use chrono::Utc;
use coset::iana;
use crypto::trust_anchor::TrustAnchors;
use crypto::x509::BorrowingCertificate;
use utils::generator::Generator;
use utils::vec_at_least::VecNonEmpty;

use crate::iso::*;
use crate::utils::cose::CoseError;
use crate::utils::serialization::TaggedBytes;
use crate::verifier::IssuerSignedVerificationResult;
use crate::verifier::ValidityRequirement;

/// A full mdoc: everything needed to disclose attributes from the mdoc.
#[derive(Debug, Clone, PartialEq)]
pub struct Mdoc {
    /// Mobile Security Object of the mdoc. This is also present inside the `issuer_signed`; we include it here for
    /// convenience (fetching it from the `issuer_signed` would involve parsing the COSE inside it).
    mso: MobileSecurityObject,

    issuer_signed: IssuerSigned,

    issuer_certificate_chain: VecNonEmpty<BorrowingCertificate>,
}

impl Mdoc {
    /// Construct a new `Mdoc`, verifying it against the specified thrust anchors before returning it.
    pub fn new(
        issuer_signed: IssuerSigned,
        time: &impl Generator<DateTime<Utc>>,
        trust_anchors: &TrustAnchors,
        accepted_issuer_algorithms: &[iana::Algorithm],
    ) -> crate::Result<Mdoc> {
        // Unfortunately we have to discard the `attributes` here, even though
        // the only consumer of this function will need them right away.
        let IssuerSignedVerificationResult { mso, .. } = issuer_signed.verify(
            ValidityRequirement::AllowNotYetValid,
            time,
            trust_anchors,
            accepted_issuer_algorithms,
        )?;

        let issuer_certificate_chain = issuer_signed.issuer_auth.unprotected_header().x5chain().clone();

        let mdoc = Mdoc {
            mso,
            issuer_signed,
            issuer_certificate_chain,
        };

        Ok(mdoc)
    }

    /// Construct a new `Mdoc` by parsing the `issuer_auth` field of an `IssuerSigned` without validating it.
    pub fn dangerous_parse_unverified(issuer_signed: IssuerSigned) -> Result<Self, CoseError> {
        let TaggedBytes(mso) = issuer_signed.issuer_auth.dangerous_parse_unverified()?;

        let issuer_certificate_chain = issuer_signed.issuer_auth.unprotected_header().x5chain().clone();

        let mdoc = Self {
            mso,
            issuer_signed,
            issuer_certificate_chain,
        };

        Ok(mdoc)
    }

    pub fn doc_type(&self) -> &str {
        &self.mso.doc_type
    }

    pub fn issuer_signed(&self) -> &IssuerSigned {
        &self.issuer_signed
    }

    pub fn into_issuer_signed(self) -> IssuerSigned {
        self.issuer_signed
    }

    pub fn into_components(self) -> (MobileSecurityObject, IssuerSigned) {
        let Self { mso, issuer_signed, .. } = self;

        (mso, issuer_signed)
    }

    pub fn issuer_certificate_chain(&self) -> &VecNonEmpty<BorrowingCertificate> {
        &self.issuer_certificate_chain
    }
}

#[cfg(any(test, feature = "test"))]
mod test {
    use chrono::DateTime;
    use chrono::TimeDelta;
    use chrono::Utc;
    use crypto::keys::CredentialEcdsaKey;
    use crypto::server_keys::generate::Ca;
    use futures::FutureExt;
    use indexmap::IndexMap;
    use utils::generator::Generator;

    use super::Mdoc;
    use crate::iso::disclosure::IssuerSigned;
    use crate::iso::mdocs::DigestAlgorithm;
    use crate::iso::mdocs::Entry;
    use crate::iso::mdocs::IssuerNameSpaces;
    use crate::iso::mdocs::IssuerSignedItemBytes;
    use crate::iso::mdocs::MdocStatus;
    use crate::iso::mdocs::MobileSecurityObject;
    use crate::iso::mdocs::MobileSecurityObjectVersion;
    use crate::iso::mdocs::ValidityInfo;
    use crate::utils::cose::CoseKey;
    use crate::utils::cose::SignedCose;
    use crate::utils::serialization::TaggedBytes;

    impl Mdoc {
        pub fn new_unverified(mso: MobileSecurityObject, issuer_signed: IssuerSigned) -> Self {
            let issuer_certificate_chain = issuer_signed.issuer_auth.unprotected_header().x5chain().clone();

            Self {
                mso,
                issuer_signed,
                issuer_certificate_chain,
            }
        }

        pub async fn new_unverified_from_data(
            doc_type: String,
            name_spaces: IndexMap<String, Vec<Entry>>,
            status: Option<MdocStatus>,
            ca: &Ca,
            device_key: &impl CredentialEcdsaKey,
            time_generator: &impl Generator<DateTime<Utc>>,
        ) -> Self {
            let time = time_generator.generate();

            let issuer_key_pair = ca.generate_issuer_mock().unwrap();

            let device_public_key = &device_key.verifying_key().await.unwrap();
            let cose_pubkey = CoseKey::try_from(device_public_key).unwrap();

            let name_spaces = IssuerNameSpaces::try_from(name_spaces).unwrap();

            let mso = MobileSecurityObject {
                version: MobileSecurityObjectVersion::V1_0,
                digest_algorithm: DigestAlgorithm::SHA256,
                doc_type,
                value_digests: (&name_spaces).try_into().unwrap(),
                device_key_info: cose_pubkey.into(),
                validity_info: ValidityInfo {
                    signed: time.into(),
                    valid_from: time.into(),
                    valid_until: (time + TimeDelta::days(365)).into(),
                    expected_update: None,
                },
                status,
            };

            let mso_tagged = TaggedBytes(mso);
            let issuer_auth = SignedCose::sign_with_certificate(&mso_tagged, &issuer_key_pair)
                .now_or_never()
                .unwrap()
                .unwrap()
                .into_unverified()
                .unwrap();

            let TaggedBytes(mso) = mso_tagged;
            let issuer_signed = IssuerSigned {
                name_spaces: Some(name_spaces),
                issuer_auth,
            };

            Self::new_unverified(mso, issuer_signed)
        }

        pub fn modify_attributes<F>(&mut self, name_space: &str, modify_func: F)
        where
            F: FnOnce(&mut Vec<IssuerSignedItemBytes>),
        {
            let name_spaces = self.issuer_signed.name_spaces.as_mut().unwrap();
            name_spaces.modify_attributes(name_space, modify_func);
        }
    }
}

#[cfg(any(test, feature = "test"))]
pub mod mock {
    use attestation_types::pid_constants::PID_MDOC_DOCTYPE;
    use attestation_types::status_claim::StatusListClaim;
    use chrono::DateTime;
    use chrono::Utc;
    use ciborium::Value;
    use crypto::keys::CredentialEcdsaKey;
    use crypto::mock_remote::MockRemoteEcdsaKey;
    use crypto::server_keys::generate::Ca;
    use indexmap::IndexMap;
    use p256::ecdsa::SigningKey;
    use p256::elliptic_curve::Generate;
    use utils::generator::Generator;
    use utils::generator::mock::MockTimeGenerator;

    use super::Mdoc;
    use crate::examples::IsoCertTimeGenerator;
    use crate::iso::disclosure::DeviceResponse;
    use crate::iso::mdocs::Entry;
    use crate::iso::mdocs::MdocStatus;
    use crate::verifier::SUPPORTED_ISSUER_ALGORITHMS;

    impl Mdoc {
        /// Out of the example data structures in the standard, assemble an mdoc.
        /// The issuer-signed part of the mdoc is based on a [`DeviceResponse`] in which not all attributes of the
        /// originating mdoc are disclosed. Consequentially, the issuer signed-part of the resulting mdoc misses some
        /// [`IssuerSignedItem`] instances, i.e. attributes.
        /// This is because the other attributes are actually nowhere present in the standard so it is impossible to
        /// construct the example mdoc with all attributes present.
        ///
        /// Using tests should not rely on all attributes being present.
        pub async fn new_example_resigned(ca: &Ca) -> Self {
            let issuer_signed = DeviceResponse::example_resigned(ca)
                .await
                .documents
                .unwrap()
                .into_iter()
                .next()
                .unwrap()
                .issuer_signed;

            Mdoc::new(
                issuer_signed,
                &IsoCertTimeGenerator,
                &ca.to_trust_anchors(),
                SUPPORTED_ISSUER_ALGORITHMS.as_slice(),
            )
            .unwrap()
        }

        pub async fn new_mock() -> Self {
            let ca = Ca::generate_issuer_mock_ca().unwrap();
            let key = MockRemoteEcdsaKey::new("identifier".to_owned(), SigningKey::generate());
            Self::new_mock_with_ca_and_key(&ca, &key).await
        }

        pub async fn new_mock_with_ca_and_key(ca: &Ca, device_key: &MockRemoteEcdsaKey) -> Self {
            Self::new_unverified_nl_pid_example(
                ca,
                device_key,
                Some(MdocStatus::StatusList(StatusListClaim::new_mock())),
                &MockTimeGenerator::default(),
            )
            .await
        }

        pub async fn new_mock_with_ca_key_and_status(
            ca: &Ca,
            device_key: &MockRemoteEcdsaKey,
            status: Option<MdocStatus>,
        ) -> Self {
            Self::new_unverified_nl_pid_example(ca, device_key, status, &MockTimeGenerator::default()).await
        }

        pub async fn new_unverified_nl_pid_example(
            ca: &Ca,
            device_key: &impl CredentialEcdsaKey,
            status: Option<MdocStatus>,
            time_generator: &impl Generator<DateTime<Utc>>,
        ) -> Self {
            Self::new_unverified_from_data(
                PID_MDOC_DOCTYPE.to_string(),
                IndexMap::from_iter(vec![(
                    PID_MDOC_DOCTYPE.to_string(),
                    vec![
                        Entry {
                            name: "bsn".to_string(),
                            value: Value::Text("999999999".to_string()),
                        },
                        Entry {
                            name: "given_name".to_string(),
                            value: Value::Text("Willeke Liselotte".to_string()),
                        },
                        Entry {
                            name: "family_name".to_string(),
                            value: Value::Text("De Bruijn".to_string()),
                        },
                    ],
                )]),
                status,
                ca,
                device_key,
                time_generator,
            )
            .await
        }
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;

    use ciborium::Value;
    use cose::COSE_X5CHAIN_HEADER_LABEL;
    use cose::UnverifiedCose;
    use coset::CoseSign1Builder;
    use coset::HeaderBuilder;
    use coset::iana;
    use crypto::mock_remote::MockRemoteEcdsaKey;
    use crypto::server_keys::generate::Ca;
    use crypto::trust_anchor::TrustAnchors;
    use itertools::Itertools;
    use p256::ecdsa::Signature;
    use p256::ecdsa::SigningKey;
    use p256::ecdsa::signature::Signer;
    use p256::elliptic_curve::Generate;
    use rstest::rstest;
    use utils::generator::mock::MockTimeGenerator;

    use super::Mdoc;
    use crate::Error;
    use crate::iso::IssuerSigned;
    use crate::verifier::SUPPORTED_ISSUER_ALGORITHMS;
    use crate::verifier::VerificationError;

    /// Re-sign the issuer authentication of a mock mdoc, announcing `algorithm` in the protected header.
    async fn new_issuer_signed(algorithm: iana::Algorithm) -> (IssuerSigned, TrustAnchors) {
        let ca = Ca::generate_issuer_mock_ca().unwrap();
        let device_key = MockRemoteEcdsaKey::new("identifier".to_owned(), SigningKey::generate());
        let issuer_signed = Mdoc::new_mock_with_ca_and_key(&ca, &device_key)
            .await
            .into_issuer_signed();

        let issuer_key = ca.generate_issuer_mock().unwrap();
        let issuer_auth = CoseSign1Builder::new()
            .protected(HeaderBuilder::new().algorithm(algorithm).build())
            .unprotected(
                HeaderBuilder::new()
                    .value(
                        COSE_X5CHAIN_HEADER_LABEL,
                        Value::Bytes(issuer_key.certificate().to_vec()),
                    )
                    .build(),
            )
            .payload(issuer_signed.issuer_auth.as_ref().payload.clone().unwrap())
            .create_signature(b"", |data| {
                let signature: Signature = issuer_key.private_key().sign(data);
                signature.to_vec()
            })
            .build();

        let issuer_signed = IssuerSigned {
            issuer_auth: UnverifiedCose::try_new(issuer_auth).unwrap(),
            ..issuer_signed
        };

        (issuer_signed, ca.to_trust_anchors())
    }

    #[rstest]
    #[case::es256(iana::Algorithm::ES256)]
    #[case::esp256(iana::Algorithm::ESP256)]
    #[tokio::test]
    async fn new_accepts_issuer_signature(#[case] algorithm: iana::Algorithm) {
        let (issuer_signed, trust_anchors) = new_issuer_signed(algorithm).await;

        Mdoc::new(
            issuer_signed,
            &MockTimeGenerator::default(),
            &trust_anchors,
            SUPPORTED_ISSUER_ALGORITHMS.as_slice(),
        )
        .expect("an mdoc signed with a supported algorithm should be accepted");
    }

    #[rstest]
    #[case::es256(iana::Algorithm::ES256)]
    #[case::esp256(iana::Algorithm::ESP256)]
    #[tokio::test]
    async fn new_rejects_issuer_algorithm_that_is_not_accepted(#[case] algorithm: iana::Algorithm) {
        let (issuer_signed, trust_anchors) = new_issuer_signed(algorithm).await;
        let accepted_issuer_algorithms = SUPPORTED_ISSUER_ALGORITHMS
            .iter()
            .copied()
            .filter(|accepted| *accepted != algorithm)
            .collect_vec();

        let error = Mdoc::new(
            issuer_signed,
            &MockTimeGenerator::default(),
            &trust_anchors,
            &accepted_issuer_algorithms,
        )
        .expect_err("an mdoc signed with an algorithm that is not accepted should be rejected");

        assert_matches!(
            error,
            Error::Verification(VerificationError::IssuerAlgorithmNotAccepted(rejected)) if rejected == algorithm
        );
    }
}

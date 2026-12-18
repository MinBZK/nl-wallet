//! RP software, for verifying mdoc disclosures, see [`DeviceResponse::verify()`].

use std::sync::LazyLock;

use attestation_types::status_claim::StatusClaim;
use chrono::DateTime;
use chrono::Utc;
use cose::SUPPORTED_MAC0_ALGORITHMS;
use cose::SUPPORTED_SIGN1_ALGORITHMS;
use coset::iana;
use crypto::keys::PublicKey;
use crypto::trust_anchor::TrustAnchors;
use crypto::x509::CertificateExtendedKeyUsage;
use crypto::x509::KeyIdentifier;
use error_category::ErrorCategory;
use futures::future::try_join_all;
use indexmap::IndexMap;
use itertools::Itertools;
use p256::SecretKey;
use p256::ecdsa::VerifyingKey;
use token_status_list::status_list_token::StatusListFormat;
use token_status_list::verification::client::StatusListClient;
use token_status_list::verification::verifier::RevocationStatus;
use token_status_list::verification::verifier::RevocationVerifier;
use tracing::debug;
use tracing::warn;
use utils::generator::Generator;
use utils::vec_at_least::VecNonEmpty;

use crate::Error;
use crate::Result;
use crate::iso::*;
use crate::utils::cose::ClonePayload;
use crate::utils::crypto::cbor_digest;
use crate::utils::crypto::dh_hmac_key;
use crate::utils::serialization::TaggedBytes;
use crate::utils::serialization::cbor_serialize;

/// Attributes of an mdoc that was disclosed in a [`DeviceResponse`], as computed by [`DeviceResponse::verify()`].
/// Grouped per namespace. Validity information and the attributes issuer's common_name is also included.
#[derive(Debug, Clone)]
pub struct DisclosedDocument {
    pub doc_type: String,
    pub attributes: IndexMap<NameSpace, IndexMap<DataElementIdentifier, DataElementValue>>,
    pub ca: String,
    pub validity_info: ValidityInfo,
    pub revocation_status: Option<RevocationStatus>,
    pub device_key: VerifyingKey,
    pub aki: Vec<KeyIdentifier>,
}

#[derive(Debug, Clone)]
pub struct IssuerSignedVerificationResult {
    pub mso: MobileSecurityObject,
    pub attributes: IndexMap<NameSpace, IndexMap<DataElementIdentifier, DataElementValue>>,
    pub ca_common_name: String,
}

#[derive(thiserror::Error, Debug, ErrorCategory)]
#[category(pd)]
pub enum VerificationError {
    #[error("errors in device response: {0:#?}")]
    DeviceResponseErrors(VecNonEmpty<DocumentError>),

    #[error("unexpected status: {0:?}")]
    #[category(critical)]
    UnexpectedStatus(DeviceResponseStatus),

    #[error("no documents found in device response")]
    #[category(critical)]
    NoDocuments,

    #[error("inconsistent doctypes: document contained {document}, mso contained {mso}")]
    WrongDocType { document: DocType, mso: DocType },

    #[error("namespace {0} not found in mso")]
    MissingNamespace(NameSpace),

    #[error("digest ID {0} not found in mso")]
    MissingDigestID(DigestID),

    #[error("attribute verification failed: did not hash to the value in the MSO")]
    #[category(critical)]
    AttributeVerificationFailed,

    #[error("missing ephemeral key")]
    #[category(critical)]
    EphemeralKeyMissing,

    #[error("validity error: {0}")]
    #[category(defer)]
    Validity(#[from] ValidityError),

    #[error("unexpected amount of CA Common Names in issuer certificate: expected 1, found {0}")]
    #[category(critical)]
    UnexpectedCACommonNameCount(usize),

    #[error("issuer algorithm not accepted: {0:?}")]
    #[category(critical)]
    IssuerAlgorithmNotAccepted(iana::Algorithm),

    #[error("device algorithm not accepted: {0:?}")]
    #[category(critical)]
    DeviceAlgorithmNotAccepted(iana::Algorithm),

    #[error("accepted issuer algorithm is not allowed: {0:?}")]
    #[category(critical)]
    IssuerAlgorithmNotAllowed(iana::Algorithm),

    #[error("accepted device algorithm is not allowed: {0:?}")]
    #[category(critical)]
    DeviceAlgorithmNotAllowed(iana::Algorithm),
}

/// The algorithms that this crate can verify for the issuer signature, i.e. the `IssuerAuth`: those that ISO/IEC
/// 18013-5 allows and that the `cose` crate can verify.
pub static SUPPORTED_ISSUER_ALGORITHMS: LazyLock<VecNonEmpty<iana::Algorithm>> = LazyLock::new(|| {
    ALLOWED_ISSUER_ALGORITHMS
        .iter()
        .copied()
        .filter(|algorithm| SUPPORTED_SIGN1_ALGORITHMS.contains(algorithm))
        .collect_vec()
        .try_into()
        .expect("ISO/IEC 18013-5 allows at least one issuer algorithm that the cose crate can verify")
});

/// The signature algorithms usable with the device key, which this crate parses as a P-256 key.
const DEVICE_KEY_SIGNATURE_ALGORITHMS: &[iana::Algorithm] = &[iana::Algorithm::ES256, iana::Algorithm::ESP256];

/// The algorithms that this crate can verify for the device signature or MAC, i.e. the `DeviceAuth`: those that
/// ISO/IEC 18013-5 allows and that the `cose` crate can verify, either as a signature with the device key or as a MAC
/// with a key derived from it through ECDH.
pub static SUPPORTED_DEVICE_ALGORITHMS: LazyLock<VecNonEmpty<iana::Algorithm>> = LazyLock::new(|| {
    ALLOWED_DEVICE_ALGORITHMS
        .iter()
        .copied()
        .filter(|algorithm| {
            (SUPPORTED_SIGN1_ALGORITHMS.contains(algorithm) && DEVICE_KEY_SIGNATURE_ALGORITHMS.contains(algorithm))
                || SUPPORTED_MAC0_ALGORITHMS.contains(algorithm)
        })
        .collect_vec()
        .try_into()
        .expect("ISO/IEC 18013-5 allows at least one device algorithm that the cose crate can verify")
});

/// Returns the first of `accepted_algorithms` that is not in `supported_algorithms`, if any.
fn first_not_supported(
    accepted_algorithms: &[iana::Algorithm],
    supported_algorithms: &[iana::Algorithm],
) -> Option<iana::Algorithm> {
    accepted_algorithms
        .iter()
        .find(|algorithm| !supported_algorithms.contains(algorithm))
        .copied()
}

impl DeviceResponse {
    /// Verify a [`DeviceResponse`], returning the verified attributes, grouped per doctype and namespace.
    ///
    /// # Arguments
    /// - `eph_reader_key` - the ephemeral reader public key in case the mdoc is authentication with a MAC.
    /// - `device_authentication_bts` - the [`DeviceAuthenticationBytes`] acting as the challenge, i.e., that have to be
    ///   signed by the holder.
    /// - `time` - a generator of the current time.
    /// - `trust_anchors` - trust anchors against which verification is done.
    /// - `revocation_verifier` - verifies the revocation status of the mdocs.
    /// - `accepted_issuer_algorithms` - the algorithms accepted for the issuer authentication of the mdocs.
    /// - `accepted_device_algorithms` - the algorithms accepted for the device authentication of the mdocs.
    #[expect(clippy::too_many_arguments, reason = "verification needs all of these inputs")]
    pub async fn verify<C>(
        &self,
        eph_reader_key: Option<&SecretKey>,
        session_transcript: &SessionTranscript,
        time: &impl Generator<DateTime<Utc>>,
        trust_anchors: &TrustAnchors,
        revocation_verifier: &RevocationVerifier<C>,
        accepted_issuer_algorithms: &[iana::Algorithm],
        accepted_device_algorithms: &[iana::Algorithm],
    ) -> Result<Vec<DisclosedDocument>>
    where
        C: StatusListClient,
    {
        if let Some(errors) = &self.document_errors {
            return Err(VerificationError::DeviceResponseErrors(errors.clone()).into());
        }

        if self.status != DeviceResponseStatus::Ok {
            return Err(VerificationError::UnexpectedStatus(self.status).into());
        }

        let disclosed_documents = try_join_all(
            self.documents
                .as_ref()
                .ok_or(Error::from(VerificationError::NoDocuments))?
                .iter()
                .map(|document| async {
                    debug!("verifying document with doc_type: {}", document.doc_type);

                    let disclosed_document = document
                        .verify(
                            eph_reader_key,
                            session_transcript,
                            time,
                            trust_anchors,
                            revocation_verifier,
                            accepted_issuer_algorithms,
                            accepted_device_algorithms,
                        )
                        .await
                        .inspect_err(|error| {
                            warn!("document verification failed: {error}");
                        })?;

                    debug!("document OK");

                    Ok::<_, Error>(disclosed_document)
                }),
        )
        .await?;

        Ok(disclosed_documents)
    }
}

#[derive(Debug, Clone, thiserror::Error, ErrorCategory)]
#[category(pd)]
pub enum ValidityError {
    #[error("validity parsing failed: {0}")]
    ParsingFailed(#[from] chrono::ParseError),

    #[error("not yet valid: valid from {0}")]
    NotYetValid(String),

    #[error("expired at {0}")]
    Expired(String),
}

/// Indicate how a [`ValidityInfo`] should be verified against the current date.
#[derive(Debug, Clone, Copy)]
pub enum ValidityRequirement {
    /// The [`ValidityInfo`] must not be expired, but it is allowed to be not yet valid.
    AllowNotYetValid,
    /// The [`ValidityInfo`] must be valid now and not be expired.
    Valid,
}

impl ValidityInfo {
    pub fn verify_is_valid_at(
        &self,
        time: DateTime<Utc>,
        validity: ValidityRequirement,
    ) -> std::result::Result<(), ValidityError> {
        if matches!(validity, ValidityRequirement::Valid) && time < DateTime::<Utc>::try_from(&self.valid_from)? {
            Err(ValidityError::NotYetValid(self.valid_from.0.0.clone()))
        } else if time > DateTime::<Utc>::try_from(&self.valid_until)? {
            Err(ValidityError::Expired(self.valid_until.0.0.clone()))
        } else {
            Ok(())
        }
    }
}

impl IssuerSigned {
    pub fn verify(
        &self,
        validity: ValidityRequirement,
        time: &impl Generator<DateTime<Utc>>,
        trust_anchors: &TrustAnchors,
        accepted_issuer_algorithms: &[iana::Algorithm],
    ) -> Result<IssuerSignedVerificationResult> {
        if let Some(algorithm) = first_not_supported(accepted_issuer_algorithms, SUPPORTED_ISSUER_ALGORITHMS.as_slice())
        {
            Err(VerificationError::IssuerAlgorithmNotAllowed(algorithm))?;
        }

        let algorithm = self.issuer_auth.algorithm()?;
        if !accepted_issuer_algorithms.contains(&algorithm) {
            Err(VerificationError::IssuerAlgorithmNotAccepted(algorithm))?;
        }
        let TaggedBytes(mso) = self.issuer_auth.verify_against_trust_anchors(
            trust_anchors,
            time,
            Some(CertificateExtendedKeyUsage::Mdl),
        )?;

        mso.validity_info
            .verify_is_valid_at(time.generate(), validity)
            .map_err(VerificationError::Validity)?;

        let attributes = self
            .name_spaces
            .as_ref()
            .map(|name_spaces| {
                name_spaces
                    .as_ref()
                    .iter()
                    .map(|(namespace, items)| Ok((namespace.clone(), mso.verify_attrs_in_namespace(items, namespace)?)))
                    .collect::<Result<_>>()
            })
            .transpose()?
            .unwrap_or_default();

        let signing_cert = self.issuer_auth.unprotected_header().x5chain().first();
        let ca_cns = signing_cert
            .issuer_common_names()
            .map_err(Error::CertificateNameError)?;
        let ca_common_name = ca_cns
            .into_iter()
            .exactly_one()
            .map_err(|error| VerificationError::UnexpectedCACommonNameCount(error.into_iter().len()))?;

        let result = IssuerSignedVerificationResult {
            mso,
            attributes,
            ca_common_name: ca_common_name.to_string(),
        };

        Ok(result)
    }
}

impl MobileSecurityObject {
    fn verify_attrs_in_namespace(
        &self,
        attrs: &Attributes,
        namespace: &NameSpace,
    ) -> Result<IndexMap<DataElementIdentifier, DataElementValue>> {
        attrs
            .as_ref()
            .iter()
            .map(|item| {
                self.verify_attr_digest(namespace, item)?;
                Ok((item.0.element_identifier.clone(), item.0.element_value.clone()))
            })
            .collect::<Result<_>>()
    }

    /// Given an `IssuerSignedItem` i.e. an attribute, verify that its digest is correctly included in the MSO.
    fn verify_attr_digest(&self, namespace: &NameSpace, item: &IssuerSignedItemBytes) -> Result<()> {
        let digest_id = item.0.digest_id;
        let digest = self
            .value_digests
            .as_ref()
            .get(namespace)
            .ok_or_else(|| VerificationError::MissingNamespace(namespace.clone()))?
            .as_ref()
            .get(&digest_id)
            .ok_or_else(|| VerificationError::MissingDigestID(digest_id))?;
        if *digest != cbor_digest(item)? {
            return Err(VerificationError::AttributeVerificationFailed.into());
        }
        Ok(())
    }
}

impl Document {
    #[expect(clippy::too_many_arguments, reason = "crate internal function")]
    pub(crate) async fn verify<C>(
        &self,
        eph_reader_key: Option<&SecretKey>,
        session_transcript: &SessionTranscript,
        time: &impl Generator<DateTime<Utc>>,
        trust_anchors: &TrustAnchors,
        revocation_verifier: &RevocationVerifier<C>,
        accepted_issuer_algorithms: &[iana::Algorithm],
        accepted_device_algorithms: &[iana::Algorithm],
    ) -> Result<DisclosedDocument>
    where
        C: StatusListClient,
    {
        // The issuer signature algorithm is checked when verifying the issuer signed.
        self.verify_device_signature_alg(accepted_device_algorithms)?;

        debug!("verifying document with doc_type: {:?}", &self.doc_type);
        debug!("verify issuer_signed");
        let IssuerSignedVerificationResult {
            mso,
            attributes,
            ca_common_name,
        } = self.issuer_signed.verify(
            ValidityRequirement::Valid,
            time,
            trust_anchors,
            accepted_issuer_algorithms,
        )?;

        debug!("verifying mso.doc_type matches document doc_type");
        if self.doc_type != mso.doc_type {
            return Err(VerificationError::WrongDocType {
                document: self.doc_type.clone(),
                mso: mso.doc_type,
            }
            .into());
        }

        debug!("serializing session transcript");
        let session_transcript_bts = cbor_serialize(&TaggedBytes(session_transcript))?;
        debug!("serializing device_authentication");
        let device_authentication_bts = DeviceAuthenticationKeyed::challenge(&self.doc_type, session_transcript)?;

        debug!("extracting device_key");
        let device_key = VerifyingKey::try_from(&mso.device_key_info.device_key)?;
        match &self.device_signed.device_auth {
            DeviceAuth::DeviceSignature(sig) => {
                debug!("verifying DeviceSignature");
                sig.clone_with_payload(device_authentication_bts.to_vec())
                    .verify(&PublicKey::from(device_key))?;
            }
            DeviceAuth::DeviceMac(mac) => {
                debug!("verifying DeviceMac");
                let mac_key = dh_hmac_key(
                    eph_reader_key.ok_or_else(|| VerificationError::EphemeralKeyMissing)?,
                    &device_key.into(),
                    &session_transcript_bts,
                    "EMacKey",
                    32,
                )?;
                mac.clone_with_payload(device_authentication_bts.to_vec())
                    .verify(&mac_key)?;
            }
        }
        debug!("signature valid");

        let issuer_certificate = self.issuer_signed.issuer_auth.unprotected_header().x5chain().first();

        let revocation_status = match &mso.status {
            Some(MdocStatus::StatusList(status_list_claim)) => {
                let revocation_status = revocation_verifier
                    .verify(
                        trust_anchors,
                        StatusClaim::StatusList(status_list_claim.clone()),
                        StatusListFormat::Cwt,
                        // ISO 18013-5 accepts the same algorithms for the revocation list as for the IssuerSigned
                        accepted_issuer_algorithms,
                        time,
                    )
                    .await;
                Some(revocation_status)
            }
            // `identifier_list` status are treated as undetermined for now (PVW-6106)
            Some(MdocStatus::IdentifierList(_)) => Some(RevocationStatus::Undetermined),
            None => None,
        };

        let aki = issuer_certificate.authority_key_id().into_iter().collect();

        let disclosed_document = DisclosedDocument {
            doc_type: mso.doc_type,
            attributes,
            ca: ca_common_name,
            validity_info: mso.validity_info,
            revocation_status,
            device_key,
            aki,
        };

        Ok(disclosed_document)
    }

    fn verify_device_signature_alg(&self, accepted_device_algorithms: &[iana::Algorithm]) -> Result<()> {
        if let Some(algorithm) = first_not_supported(accepted_device_algorithms, SUPPORTED_DEVICE_ALGORITHMS.as_slice())
        {
            Err(VerificationError::DeviceAlgorithmNotAllowed(algorithm))?;
        }

        let device_signature_alg = match &self.device_signed.device_auth {
            DeviceAuth::DeviceSignature(device_sig) => device_sig.algorithm(),
            DeviceAuth::DeviceMac(device_mac) => device_mac.algorithm(),
        }?;

        if !accepted_device_algorithms.contains(&device_signature_alg) {
            Err(VerificationError::DeviceAlgorithmNotAccepted(device_signature_alg))?
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;
    use std::ops::Add;
    use std::sync::Arc;

    use chrono::Duration;
    use chrono::Utc;
    use crypto::examples::Examples;
    use crypto::mock_remote::DisclosureMockRemoteWscd;
    use crypto::mock_remote::MockRemoteEcdsaKey;
    use crypto::server_keys::generate::Ca;
    use p256::ecdsa::SigningKey;
    use p256::elliptic_curve::Generate;
    use token_status_list::verification::client::mock::StatusListClientStub;
    use utils::generator::mock::MockTimeGenerator;
    use utils::vec_nonempty;

    use super::*;
    use crate::examples::EXAMPLE_ATTR_NAME;
    use crate::examples::EXAMPLE_ATTR_VALUE;
    use crate::examples::EXAMPLE_DOC_TYPE;
    use crate::examples::EXAMPLE_NAMESPACE;
    use crate::examples::Example;
    use crate::examples::IsoCertTimeGenerator;
    use crate::holder::disclosure::PartialMdoc;
    use crate::iso::disclosure::DeviceResponse;
    use crate::iso::engagement::DeviceAuthenticationBytes;
    use crate::iso::engagement::SessionTranscript;
    use crate::iso::mdocs::ValidityInfo;
    use crate::test;
    use crate::test::DebugCollapseBts;

    fn new_validity_info(add_from_days: i64, add_until_days: i64) -> ValidityInfo {
        let now = Utc::now();
        ValidityInfo {
            signed: now.into(),
            valid_from: now.add(Duration::days(add_from_days)).into(),
            valid_until: now.add(Duration::days(add_until_days)).into(),
            expected_update: None,
        }
    }

    #[test]
    fn validity_info() {
        let now = Utc::now();

        let validity = new_validity_info(-1, 1);
        validity.verify_is_valid_at(now, ValidityRequirement::Valid).unwrap();
        validity
            .verify_is_valid_at(now, ValidityRequirement::AllowNotYetValid)
            .unwrap();

        let validity = new_validity_info(-2, -1);
        assert_matches!(
            validity.verify_is_valid_at(now, ValidityRequirement::Valid),
            Err(ValidityError::Expired(expired_at)) if expired_at == validity.valid_until.0.0
        );
        assert_matches!(
            validity.verify_is_valid_at(now, ValidityRequirement::AllowNotYetValid),
            Err(ValidityError::Expired(expired_at)) if expired_at == validity.valid_until.0.0
        );

        let validity = new_validity_info(1, 2);
        assert_matches!(
            validity.verify_is_valid_at(now, ValidityRequirement::Valid),
            Err(ValidityError::NotYetValid(valid_from)) if valid_from == validity.valid_from.0.0
        );
        validity
            .verify_is_valid_at(now, ValidityRequirement::AllowNotYetValid)
            .unwrap();
    }

    /// Verify the example disclosure from the standard.
    #[tokio::test]
    async fn verify_iso_example_disclosure() {
        let ca = Ca::generate_issuer_mock_ca().unwrap();
        let device_response = DeviceResponse::example_resigned(&ca).await;

        println!("DeviceResponse: {:#?} ", DebugCollapseBts::from(&device_response));

        // Examine the first attribute in the device response
        let document = device_response.documents.as_ref().unwrap()[0].clone();
        assert_eq!(document.doc_type, EXAMPLE_DOC_TYPE);
        let namespaces = document.issuer_signed.name_spaces.as_ref().unwrap();
        let attrs = namespaces.as_ref().get(EXAMPLE_NAMESPACE).unwrap();
        let issuer_signed_attr = attrs.as_ref().first().unwrap().0.clone();
        assert_eq!(issuer_signed_attr.element_identifier, EXAMPLE_ATTR_NAME);
        assert_eq!(issuer_signed_attr.element_value, *EXAMPLE_ATTR_VALUE);
        println!("issuer_signed_attr: {:#?}", DebugCollapseBts::from(&issuer_signed_attr));

        // Do the verification
        let eph_reader_key = Examples::ephemeral_reader_key();

        let disclosed_attrs = device_response
            .verify(
                Some(&eph_reader_key),
                &DeviceAuthenticationBytes::example().0.0.session_transcript,
                &IsoCertTimeGenerator,
                &ca.to_trust_anchors(),
                &RevocationVerifier::new_without_caching(Arc::new(StatusListClientStub::new(
                    ca.generate_issuer_status_list_mock().unwrap(),
                ))),
                SUPPORTED_ISSUER_ALGORITHMS.as_slice(),
                SUPPORTED_DEVICE_ALGORITHMS.as_slice(),
            )
            .await
            .unwrap();
        println!("DisclosedAttributes: {:#?}", DebugCollapseBts::from(&disclosed_attrs));

        // The first disclosed attribute is the same as we saw earlier in the DeviceResponse
        test::assert_disclosure_contains(
            &disclosed_attrs,
            EXAMPLE_DOC_TYPE,
            EXAMPLE_NAMESPACE,
            EXAMPLE_ATTR_NAME,
            &EXAMPLE_ATTR_VALUE,
        );
    }

    #[tokio::test]
    async fn document_verify_with_identifier_list_status_is_undetermined() {
        let ca = Ca::generate_issuer_mock_ca().unwrap();
        let key = MockRemoteEcdsaKey::new("mdoc_key".to_owned(), SigningKey::generate());
        let status = MdocStatus::IdentifierList(IdentifierListInfo {
            id: hex::decode("cccc").unwrap(),
            uri: "https://example.com/identifierlists/1".parse().unwrap(),
            certificate: None,
        });
        let partial_mdoc = PartialMdoc::new_mock_with_ca_key_and_status(&ca, &key, Some(status));
        let session_transcript = SessionTranscript::new_mock();
        let wscd = DisclosureMockRemoteWscd::new(vec![key.clone()]);

        let device_responses = DeviceResponse::sign_multiple_from_partial_mdocs(
            vec_nonempty![(partial_mdoc, key.identifier.clone())],
            &session_transcript,
            &wscd,
        )
        .await
        .expect("signing DeviceResponse from mdoc should succeed");

        let disclosed_documents = device_responses
            .into_first()
            .verify(
                None,
                &session_transcript,
                &MockTimeGenerator::default(),
                &ca.to_trust_anchors(),
                &RevocationVerifier::new_without_caching(Arc::new(StatusListClientStub::new(
                    ca.generate_issuer_status_list_mock().unwrap(),
                ))),
                SUPPORTED_ISSUER_ALGORITHMS.as_slice(),
                SUPPORTED_DEVICE_ALGORITHMS.as_slice(),
            )
            .await
            .expect("verifying DeviceResponse should succeed");

        let disclosed_document = disclosed_documents.into_iter().exactly_one().unwrap();
        assert_eq!(
            disclosed_document.revocation_status,
            Some(RevocationStatus::Undetermined)
        );
    }

    /// Sign a `DeviceResponse` for a mock mdoc. Both its issuer signature and its device signature use ES256.
    async fn sign_device_response(ca: &Ca) -> (DeviceResponse, SessionTranscript) {
        let key = MockRemoteEcdsaKey::new("mdoc_key".to_owned(), SigningKey::generate());
        let partial_mdoc = PartialMdoc::new_mock_with_ca_key_and_status(ca, &key, None);
        let session_transcript = SessionTranscript::new_mock();
        let wscd = DisclosureMockRemoteWscd::new(vec![key.clone()]);

        let device_responses = DeviceResponse::sign_multiple_from_partial_mdocs(
            vec_nonempty![(partial_mdoc, key.identifier.clone())],
            &session_transcript,
            &wscd,
        )
        .await
        .expect("signing DeviceResponse from mdoc should succeed");

        (device_responses.into_first(), session_transcript)
    }

    #[tokio::test]
    async fn verify_rejects_issuer_algorithm_that_is_not_accepted() {
        let ca = Ca::generate_issuer_mock_ca().unwrap();
        let (device_response, session_transcript) = sign_device_response(&ca).await;

        let error = device_response
            .verify(
                None,
                &session_transcript,
                &MockTimeGenerator::default(),
                &ca.to_trust_anchors(),
                &RevocationVerifier::new_without_caching(Arc::new(StatusListClientStub::new(
                    ca.generate_issuer_status_list_mock().unwrap(),
                ))),
                &[iana::Algorithm::ES384],
                SUPPORTED_DEVICE_ALGORITHMS.as_slice(),
            )
            .await
            .expect_err("an issuer signature with an algorithm that is not accepted should be rejected");

        assert_matches!(
            error,
            Error::Verification(VerificationError::IssuerAlgorithmNotAccepted(iana::Algorithm::ES256))
        );
    }

    #[tokio::test]
    async fn verify_rejects_device_algorithm_that_is_not_accepted() {
        let ca = Ca::generate_issuer_mock_ca().unwrap();
        let (device_response, session_transcript) = sign_device_response(&ca).await;

        let error = device_response
            .verify(
                None,
                &session_transcript,
                &MockTimeGenerator::default(),
                &ca.to_trust_anchors(),
                &RevocationVerifier::new_without_caching(Arc::new(StatusListClientStub::new(
                    ca.generate_issuer_status_list_mock().unwrap(),
                ))),
                SUPPORTED_ISSUER_ALGORITHMS.as_slice(),
                &[iana::Algorithm::ESP256],
            )
            .await
            .expect_err("a device signature with an algorithm that is not accepted should be rejected");

        assert_matches!(
            error,
            Error::Verification(VerificationError::DeviceAlgorithmNotAccepted(iana::Algorithm::ES256))
        );
    }

    #[tokio::test]
    async fn verify_errors_when_accepting_issuer_algorithm_that_is_not_allowed() {
        let ca = Ca::generate_issuer_mock_ca().unwrap();
        let (device_response, session_transcript) = sign_device_response(&ca).await;

        let error = device_response
            .verify(
                None,
                &session_transcript,
                &MockTimeGenerator::default(),
                &ca.to_trust_anchors(),
                &RevocationVerifier::new_without_caching(Arc::new(StatusListClientStub::new(
                    ca.generate_issuer_status_list_mock().unwrap(),
                ))),
                &[iana::Algorithm::ES256, iana::Algorithm::RS256],
                SUPPORTED_DEVICE_ALGORITHMS.as_slice(),
            )
            .await
            .expect_err("accepting an issuer algorithm that is not allowed should be an error");

        assert_matches!(
            error,
            Error::Verification(VerificationError::IssuerAlgorithmNotAllowed(iana::Algorithm::RS256))
        );
    }

    #[tokio::test]
    async fn verify_errors_when_accepting_device_algorithm_that_is_not_allowed() {
        let ca = Ca::generate_issuer_mock_ca().unwrap();
        let (device_response, session_transcript) = sign_device_response(&ca).await;

        let error = device_response
            .verify(
                None,
                &session_transcript,
                &MockTimeGenerator::default(),
                &ca.to_trust_anchors(),
                &RevocationVerifier::new_without_caching(Arc::new(StatusListClientStub::new(
                    ca.generate_issuer_status_list_mock().unwrap(),
                ))),
                SUPPORTED_ISSUER_ALGORITHMS.as_slice(),
                &[iana::Algorithm::ES256, iana::Algorithm::RS256],
            )
            .await
            .expect_err("accepting a device algorithm that is not allowed should be an error");

        assert_matches!(
            error,
            Error::Verification(VerificationError::DeviceAlgorithmNotAllowed(iana::Algorithm::RS256))
        );
    }
}

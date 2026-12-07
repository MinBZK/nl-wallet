use std::assert_matches;
use std::marker::PhantomData;

use bp256::BrainpoolP256r1;
use bp384::BrainpoolP384r1;
use ciborium::tag::Required;
use ciborium::value::Value;
use cose::COSE_TYP_HEADER_LABEL;
use cose::COSE_X5CHAIN_HEADER_LABEL;
use cose::ClonePayload;
use cose::Cose;
use cose::CoseError;
use cose::CoseTyp;
use cose::HeaderWithAlg;
use cose::HeaderWithX5chain;
use cose::SignedCose;
use cose::TaggedCoseSign1;
use cose::UnverifiedCose;
use coset::CoseMac0;
use coset::CoseSign1;
use coset::CoseSign1Builder;
use coset::Header;
use coset::HeaderBuilder;
use coset::Label;
use coset::MacContext;
use coset::ProtectedHeader;
use coset::SignatureContext;
use coset::iana;
use coset::mac_structure_data;
use coset::sig_structure_data;
use crypto::keys::PublicKey;
use crypto::keys::WithVerifyingKey;
use crypto::server_keys::generate::Ca;
use crypto::x509::BorrowingCertificate;
use crypto::x509::CertificateConfiguration;
use crypto::x509::CertificateExtendedKeyUsage;
use crypto::x509::CertificateProfile;
use crypto::x509::CertificateVerifyError;
use crypto::x509::DistinguishedName;
use crypto::x509::crl::CertificateCrlVerificationError;
use crypto::x509::crl::mock::MockCertificateCrlVerifier;
use futures::future::FutureExt;
use hex_literal::hex;
use p256::ecdsa::Signature;
use p256::ecdsa::SigningKey;
use p256::elliptic_curve::Generate;
use ring::hmac;
use ring::rand::SystemRandom;
use rsa::pkcs8::DecodePrivateKey;
use rsa::signature::RandomizedSigner as _;
use rsa::signature::SignatureEncoding as _;
use rsa::signature::Signer as _;
use rstest::rstest;
use serde::Deserialize;
use serde::Serialize;
use utils::generator::TimeGenerator;
use utils::vec_at_least::NonEmptyIterator;
use utils::vec_at_least::VecNonEmpty;
use utils::vec_nonempty;

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct ToyMessage {
    number: u8,
    string: String,
}

impl Default for ToyMessage {
    fn default() -> Self {
        Self {
            number: 42,
            string: "Hello, world!".to_owned(),
        }
    }
}

impl CoseTyp for ToyMessage {
    const TYP: &'static str = "application/toy+cwt";
}

struct NonSerdePayload;

fn create_signed_message(_message: &ToyMessage) -> (UnverifiedCose<CoseSign1, ToyMessage>, PublicKey) {
    let key = SigningKey::generate();
    let public_key = PublicKey::from(*key.verifying_key());

    let cose = SignedCose::sign(&ToyMessage::default(), &key)
        .now_or_never()
        .unwrap()
        .unwrap()
        .into_unverified()
        .unwrap();
    (cose, public_key)
}

/// Sign a message with an arbitrary certificate chain in the unprotected `x5chain` header. A single certificate is
/// encoded as a byte string and multiple certificates as an array of byte strings, see RFC 9360, section 2.
fn sign_with_x5chain(
    x5chain: &VecNonEmpty<BorrowingCertificate>,
    private_key: &impl crypto::keys::EcdsaKey,
) -> UnverifiedCose<CoseSign1, ToyMessage, HeaderWithAlg, HeaderWithX5chain> {
    let mut cose = sign_cose(&ToyMessage::default(), iana::Algorithm::ES256, |data| {
        crypto::keys::EcdsaKey::try_sign(private_key, &data)
            .now_or_never()
            .unwrap()
            .unwrap()
            .to_vec()
    });
    let certificates: VecNonEmpty<Value> = x5chain
        .nonempty_iter()
        .map(|certificate| Value::Bytes(certificate.to_vec()))
        .collect();
    let x5chain = if certificates.len().get() == 1 {
        certificates.into_first()
    } else {
        Value::Array(certificates.into_inner())
    };
    cose.unprotected = HeaderBuilder::new().value(COSE_X5CHAIN_HEADER_LABEL, x5chain).build();

    UnverifiedCose::try_new(cose).unwrap()
}

fn create_signed_message_and_modify_algorithm(
    alg: coset::iana::Algorithm,
) -> (UnverifiedCose<CoseSign1, ToyMessage>, PublicKey) {
    let (cose, public_key) = create_signed_message(&ToyMessage::default());
    let mut cose = cose.into_inner();
    cose.protected.header.alg = Some(coset::Algorithm::Assigned(alg));
    (UnverifiedCose::try_new(cose).unwrap(), public_key)
}

#[test]
fn typed_cose_clone_and_serde_do_not_require_payload_traits() {
    let cose = CoseSign1Builder::new()
        .protected(HeaderBuilder::new().algorithm(iana::Algorithm::ES256).build())
        .build();
    let cose = UnverifiedCose::<CoseSign1, NonSerdePayload>::try_new(cose).unwrap();
    let cloned = cose.clone();
    let mut encoded = Vec::new();
    ciborium::ser::into_writer(&cloned, &mut encoded).unwrap();
    let decoded: UnverifiedCose<CoseSign1, NonSerdePayload> = ciborium::de::from_reader(encoded.as_slice()).unwrap();

    assert_eq!(decoded.as_ref().payload, cose.as_ref().payload);
    assert_eq!(decoded.as_ref().signature, cose.as_ref().signature);
}

#[test]
fn typed_cose_signs_verifies_and_parses() {
    let payload = ToyMessage::default();
    let (cose, public_key) = create_signed_message(&payload);

    assert!(cose.verify(&public_key).is_ok());
    assert_eq!(cose.dangerous_parse_unverified().unwrap(), payload);
    assert_eq!(cose.verify_and_parse(&public_key).unwrap(), payload);
}

#[test]
fn signed_cose_serializes_as_verifiable_message() {
    let key = SigningKey::generate();
    let signed = SignedCose::sign(&ToyMessage::default(), &key)
        .now_or_never()
        .unwrap()
        .unwrap();

    let mut encoded = Vec::new();
    ciborium::ser::into_writer(&signed, &mut encoded).unwrap();
    let decoded: UnverifiedCose<CoseSign1, ToyMessage> = ciborium::de::from_reader(encoded.as_slice()).unwrap();

    assert_eq!(
        decoded
            .verify_and_parse(&PublicKey::from(*key.verifying_key()))
            .unwrap(),
        ToyMessage::default()
    );
}

#[tokio::test]
async fn remove_add_payload() {
    let key = SigningKey::generate();
    let payload = ToyMessage::default();

    let cose = SignedCose::sign(&payload, &key)
        .await
        .unwrap()
        .into_unverified()
        .unwrap();
    let payload_bytes = cose.as_ref().payload.clone().unwrap();

    let without_payload = cose.clone_without_payload();
    assert!(without_payload.as_ref().payload.is_none());

    let with_payload = without_payload.clone_with_payload(payload_bytes);
    let public_key = PublicKey::from(*key.verifying_key());
    assert_eq!(with_payload.verify_and_parse(&public_key).unwrap(), payload);
}

/// A protected header with a text label before `alg`, as in RFC 9052, appendix C.1.3. `coset` would write `alg`
/// first, so the signature or MAC only verifies over the bytes as received.
fn protected_header_as_received(bytes: &[u8]) -> ProtectedHeader {
    ProtectedHeader::from_cbor_bstr(Value::Bytes(bytes.to_vec())).unwrap()
}

/// `{"reserved": false, 1: -7}`, in which -7 is ES256.
const ES256_AFTER_TEXT_LABEL: [u8; 13] = hex!("a2 68 7265736572766564 f4 01 26");

/// `{"reserved": false, 1: 5}`, in which 5 is HMAC 256/256.
const HMAC_256_AFTER_TEXT_LABEL: [u8; 13] = hex!("a2 68 7265736572766564 f4 01 05");

const DETACHED_PAYLOAD: &[u8] = b"payload";

fn verify_with_detached_payload<C: Cose + ClonePayload>(without_payload: C, key: &C::Key) -> Result<(), CoseError> {
    UnverifiedCose::<C, ToyMessage>::try_new(without_payload)
        .unwrap()
        .clone_with_payload(DETACHED_PAYLOAD.to_vec())
        .verify(key)
}

#[test]
fn with_payload_keeps_signed_header_intact() {
    let key = SigningKey::generate();
    let protected = protected_header_as_received(&ES256_AFTER_TEXT_LABEL);
    let data = sig_structure_data(
        SignatureContext::CoseSign1,
        protected.clone(),
        None,
        &[],
        DETACHED_PAYLOAD,
    );
    let signature: Signature = key.sign(&data);
    let cose = CoseSign1 {
        protected,
        unprotected: Header::default(),
        payload: None,
        signature: signature.to_vec(),
    };

    verify_with_detached_payload(cose, &PublicKey::from(*key.verifying_key())).unwrap();
}

#[test]
fn with_payload_keeps_authenticated_header_intact() {
    let key = hmac::Key::generate(hmac::HMAC_SHA256, &SystemRandom::new()).unwrap();
    let protected = protected_header_as_received(&HMAC_256_AFTER_TEXT_LABEL);
    let data = mac_structure_data(MacContext::CoseMac0, protected.clone(), &[], DETACHED_PAYLOAD);
    let cose = CoseMac0 {
        protected,
        unprotected: Header::default(),
        payload: None,
        tag: hmac::sign(&key, &data).as_ref().to_vec(),
    };

    verify_with_detached_payload(cose, &key).unwrap();
}

#[test]
fn invalid_signature_is_rejected() {
    let payload = ToyMessage::default();
    let (cose, public_key) = create_signed_message(&payload);
    let mut cose = cose.into_inner();

    cose.signature[0] ^= u8::MAX;
    assert_matches!(
        UnverifiedCose::<_, ToyMessage>::try_new(cose.clone())
            .unwrap()
            .verify(&public_key),
        Err(CoseError::Esp256SignatureVerificationFailed(_))
    );

    cose.signature.pop();
    assert_matches!(
        UnverifiedCose::<_, ToyMessage>::try_new(cose)
            .unwrap()
            .verify(&public_key),
        Err(CoseError::Esp256SignatureVerificationFailed(_))
    );
}

#[test]
fn missing_algorithm_is_rejected_when_parsing() {
    let (cose, _) = create_signed_message(&ToyMessage::default());
    let mut cose = cose.into_inner();
    cose.protected.header.alg = None;

    assert_matches!(
        UnverifiedCose::<_, ToyMessage>::try_new(cose),
        Err(CoseError::MissingAlgorithm)
    );
}

#[test]
fn signed_message_carries_es256_in_protected_header() {
    let (cose, _) = create_signed_message(&ToyMessage::default());

    assert_eq!(cose.dangerous_protected_header().algorithm(), iana::Algorithm::ES256);
}

#[test]
fn authenticated_message_carries_hmac_256_in_protected_header() {
    let key = hmac::Key::generate(hmac::HMAC_SHA256, &SystemRandom::new()).unwrap();

    let cose = SignedCose::<_, ToyMessage>::mac_without_payload(b"payload".to_vec(), &key)
        .into_unverified()
        .unwrap();

    assert_eq!(
        cose.dangerous_protected_header().algorithm(),
        iana::Algorithm::HMAC_256_256
    );
}

#[test]
fn algorithm_mismatch_with_public_key_is_rejected() {
    let (cose, public_key) = create_signed_message_and_modify_algorithm(coset::iana::Algorithm::ESP384);
    assert_matches!(
        cose.verify(&public_key),
        Err(CoseError::MismatchAlgorithmWithPublicKey(a)) if a == coset::iana::Algorithm::ESP384
    );
}

#[test]
fn unsupported_algorithm_is_rejected() {
    let (cose, public_key) = create_signed_message_and_modify_algorithm(coset::iana::Algorithm::ESP512);
    assert_matches!(cose.verify(&public_key), Err(CoseError::UnsupportedAlgorithm(_)));
}

#[test]
fn signs_and_verifies_with_certificate() {
    let ca = Ca::generate_mock();
    let key_pair = ca.generate_issuer_mock().unwrap();
    let cose = SignedCose::sign_with_certificate(&ToyMessage::default(), &key_pair)
        .now_or_never()
        .unwrap()
        .unwrap()
        .into_unverified()
        .unwrap();

    assert_eq!(cose.dangerous_protected_header().algorithm(), iana::Algorithm::ES256);
    assert_eq!(cose.unprotected_header().x5chain().first(), key_pair.certificate());
    assert_eq!(
        cose.verify_against_trust_anchors(
            &ca.to_trust_anchors(),
            &TimeGenerator,
            Some(CertificateExtendedKeyUsage::Mdl),
        )
        .unwrap(),
        ToyMessage::default()
    );
}

#[tokio::test]
async fn signs_with_typ_and_certificate_in_protected_header() {
    let ca = Ca::generate_mock();
    let key_pair = ca.generate_issuer_mock().unwrap();
    let cose = SignedCose::sign_with_typ_and_certificate(&ToyMessage::default(), &key_pair)
        .await
        .unwrap()
        .into_unverified()
        .unwrap();

    let protected_header = &cose.as_ref().protected.header;
    let protected_value = |label: i64| {
        protected_header
            .rest
            .iter()
            .find(|(candidate, _)| candidate == &Label::Int(label))
            .map(|(_, value)| value)
    };
    assert_eq!(
        protected_header.alg,
        Some(coset::Algorithm::Assigned(iana::Algorithm::ES256))
    );
    assert_eq!(
        protected_value(COSE_TYP_HEADER_LABEL).and_then(|value| value.as_text()),
        Some("application/toy+cwt")
    );
    assert_eq!(
        protected_value(COSE_X5CHAIN_HEADER_LABEL).and_then(|value| value.as_bytes()),
        Some(&key_pair.certificate().to_vec())
    );
    assert_eq!(cose.as_ref().unprotected, Header::default());

    assert_eq!(
        cose.verify_and_parse(&PublicKey::from(key_pair.verifying_key().await.unwrap()))
            .unwrap(),
        ToyMessage::default()
    );
}

#[tokio::test]
async fn verifies_certificate_and_crl() {
    let ca = Ca::generate_mock();
    let key_pair = ca.generate_wrpac_verifier_mock_with_crl().unwrap();
    let crl_verifier = MockCertificateCrlVerifier::new_for_ca(&ca);
    let cose = SignedCose::sign_with_certificate(&ToyMessage::default(), &key_pair)
        .await
        .unwrap()
        .into_unverified()
        .unwrap();

    assert_eq!(
        cose.verify_against_trust_anchors_with_crl(&ca.to_trust_anchors(), &crl_verifier, &TimeGenerator, None,)
            .await
            .unwrap(),
        ToyMessage::default()
    );
}

#[rstest]
#[case::without_root(false)]
#[case::with_root(true)]
#[tokio::test]
async fn crl_verification_requires_distribution_point(#[case] include_root: bool) {
    let ca = Ca::generate_mock();
    let (private_key, certificate) = ca.generate_wrpac_verifier_mock().unwrap().into_components();
    let crl_verifier = MockCertificateCrlVerifier::new_for_ca(&ca);
    let ca_certificate = ca.as_borrowing_certificate().unwrap();
    let mut certs = vec_nonempty![certificate];
    if include_root {
        certs.push(ca_certificate.clone());
    }
    let cose = sign_with_x5chain(&certs, &private_key);

    let error = cose
        .verify_against_trust_anchors_with_crl(&ca.to_trust_anchors(), &crl_verifier, &TimeGenerator, None)
        .await
        .unwrap_err();

    assert_matches!(
        error,
        CoseError::CertificateCrl(CertificateCrlVerificationError::NoCrlDistributionPoint)
    );
}

#[tokio::test]
async fn verifies_trust_anchor_in_x5chain() {
    let ca = Ca::generate_mock();
    let (private_key, certificate) = ca.generate_issuer_mock().unwrap().into_components();
    let ca_certificate = ca.as_borrowing_certificate().unwrap();
    let x5chain = vec_nonempty![certificate, ca_certificate];
    let cose = sign_with_x5chain(&x5chain, &private_key);

    assert_eq!(
        cose.verify_against_trust_anchors(
            &ca.to_trust_anchors(),
            &TimeGenerator,
            Some(CertificateExtendedKeyUsage::Mdl)
        )
        .unwrap(),
        ToyMessage::default()
    );
    assert_eq!(cose.unprotected_header().x5chain(), &x5chain);
}

#[tokio::test]
async fn crl_verification_accepts_trust_anchor_in_x5chain() {
    let ca = Ca::generate_mock();
    let (private_key, certificate) = ca.generate_wrpac_verifier_mock_with_crl().unwrap().into_components();
    let crl_verifier = MockCertificateCrlVerifier::new_for_ca(&ca);
    let ca_certificate = ca.as_borrowing_certificate().unwrap();
    let x5chain = vec_nonempty![certificate, ca_certificate];
    let cose = sign_with_x5chain(&x5chain, &private_key);

    assert_eq!(
        cose.verify_against_trust_anchors_with_crl(&ca.to_trust_anchors(), &crl_verifier, &TimeGenerator, None)
            .await
            .unwrap(),
        ToyMessage::default()
    );
    assert_eq!(cose.unprotected_header().x5chain(), &x5chain);
}

#[rstest]
#[case::without_crl(false)]
#[case::with_crl(true)]
#[tokio::test]
async fn rejects_trust_anchor_as_leaf(#[case] check_crl: bool) {
    let ca = Ca::generate_mock();
    let ca_certificate = ca.as_borrowing_certificate().unwrap();
    let cose = sign_with_x5chain(&vec_nonempty![ca_certificate.clone()], &ca.to_signing_key().unwrap());
    let trust_anchors = ca.to_trust_anchors();

    let result = if check_crl {
        cose.verify_against_trust_anchors_with_crl(
            &trust_anchors,
            &MockCertificateCrlVerifier::default(),
            &TimeGenerator,
            None,
        )
        .await
    } else {
        cose.verify_against_trust_anchors(&trust_anchors, &TimeGenerator, None)
    };
    assert_matches!(
        result,
        Err(CoseError::CertificateVerify(
            CertificateVerifyError::EndEntityIsTrustAnchor
        ))
    );
}

#[rstest]
#[case::without_crl(false)]
#[case::with_crl(true)]
#[tokio::test]
async fn rejects_untrusted_root_in_x5chain(#[case] check_crl: bool) {
    let ca = Ca::generate_mock();
    let (private_key, certificate) = ca.generate_wrpac_verifier_mock_with_crl().unwrap().into_components();
    let ca_certificate = ca.as_borrowing_certificate().unwrap();
    let cose = sign_with_x5chain(&vec_nonempty![certificate, ca_certificate.clone()], &private_key);
    let other_ca = Ca::generate(DistinguishedName::create_mock("other-ca"), Default::default()).unwrap();
    let trust_anchors = other_ca.to_trust_anchors();

    let result = if check_crl {
        cose.verify_against_trust_anchors_with_crl(
            &trust_anchors,
            &MockCertificateCrlVerifier::default(),
            &TimeGenerator,
            None,
        )
        .await
    } else {
        cose.verify_against_trust_anchors(&trust_anchors, &TimeGenerator, None)
    };
    assert_matches!(
        result,
        Err(CoseError::CertificateVerify(CertificateVerifyError::Verification(_)))
    );
}

#[rstest]
#[case::without_crl(false)]
#[case::with_crl(true)]
#[tokio::test]
async fn rejects_invalid_signature_with_trust_anchor_in_x5chain(#[case] check_crl: bool) {
    let ca = Ca::generate_mock();
    let (private_key, certificate) = ca.generate_wrpac_verifier_mock_with_crl().unwrap().into_components();
    let ca_certificate = ca.as_borrowing_certificate().unwrap();
    let mut cose = sign_with_x5chain(&vec_nonempty![certificate, ca_certificate.clone()], &private_key).into_inner();
    cose.signature[0] ^= u8::MAX;
    let cose = UnverifiedCose::<_, ToyMessage, HeaderWithAlg, HeaderWithX5chain>::try_new(cose).unwrap();
    let trust_anchors = ca.to_trust_anchors();

    let result = if check_crl {
        cose.verify_against_trust_anchors_with_crl(
            &trust_anchors,
            &MockCertificateCrlVerifier::new_for_ca(&ca),
            &TimeGenerator,
            None,
        )
        .await
    } else {
        cose.verify_against_trust_anchors(&trust_anchors, &TimeGenerator, None)
    };
    assert_matches!(result, Err(CoseError::Esp256SignatureVerificationFailed(_)));
}

#[rstest]
#[case::without_root(false)]
#[case::with_root(true)]
#[tokio::test]
async fn verifies_certificate_chain_with_intermediate(#[case] include_root: bool) {
    let root_ca =
        Ca::generate_with_intermediate_count(DistinguishedName::create_mock("root-ca"), Default::default(), 1).unwrap();
    let intermediate_ca = root_ca
        .generate_intermediate(
            DistinguishedName::create_mock("intermediate-ca"),
            CertificateConfiguration::with_profile(CertificateProfile::Issuer),
        )
        .unwrap();
    let intermediate_certificate = intermediate_ca.as_borrowing_certificate().unwrap();
    let leaf_key_pair = intermediate_ca
        .generate_key_pair(
            DistinguishedName::create_mock("leaf"),
            CertificateConfiguration::with_profile(CertificateProfile::Issuer),
        )
        .unwrap();
    let root_certificate = root_ca.as_borrowing_certificate().unwrap();
    let mut certs = vec_nonempty![leaf_key_pair.certificate().clone(), intermediate_certificate.clone()];
    if include_root {
        certs.push(root_certificate.clone());
    }
    let cose = sign_with_x5chain(&certs, leaf_key_pair.private_key());

    assert_eq!(
        cose.verify_against_trust_anchors(
            &root_ca.to_trust_anchors(),
            &TimeGenerator,
            Some(CertificateExtendedKeyUsage::Mdl),
        )
        .unwrap(),
        ToyMessage::default()
    );
}

#[tokio::test]
async fn rejects_missing_intermediate_certificate() {
    let root_ca =
        Ca::generate_with_intermediate_count(DistinguishedName::create_mock("root-ca"), Default::default(), 1).unwrap();
    let intermediate_ca = root_ca
        .generate_intermediate(
            DistinguishedName::create_mock("intermediate-ca"),
            CertificateConfiguration::with_profile(CertificateProfile::Issuer),
        )
        .unwrap();
    let leaf_key_pair = intermediate_ca
        .generate_key_pair(
            DistinguishedName::create_mock("leaf"),
            CertificateConfiguration::with_profile(CertificateProfile::Issuer),
        )
        .unwrap();
    let cose = sign_with_x5chain(
        &vec_nonempty![leaf_key_pair.certificate().clone()],
        leaf_key_pair.private_key(),
    );

    assert_matches!(
        cose.verify_against_trust_anchors(
            &root_ca.to_trust_anchors(),
            &TimeGenerator,
            Some(CertificateExtendedKeyUsage::Mdl),
        ),
        Err(CoseError::CertificateVerify(_))
    );
}

fn sign_cose(message: &ToyMessage, algorithm: iana::Algorithm, signer: impl Fn(Vec<u8>) -> Vec<u8>) -> CoseSign1 {
    let mut payload = Vec::new();
    ciborium::ser::into_writer(message, &mut payload).unwrap();

    let protected_header = ProtectedHeader {
        original_data: None,
        header: HeaderBuilder::new().algorithm(algorithm).build(),
    };
    let signature_data = sig_structure_data(
        SignatureContext::CoseSign1,
        protected_header.clone(),
        None,
        &[],
        &payload,
    );
    let signature = signer(signature_data);

    CoseSign1 {
        signature,
        payload: Some(payload),
        protected: protected_header,
        unprotected: Header::default(),
    }
}

fn verify_cose(cose: CoseSign1, public_key: &PublicKey, message: &ToyMessage) {
    assert!(cose.verify(public_key).is_ok());
    let cose = UnverifiedCose::<_, ToyMessage>::try_new(cose).unwrap();
    assert!(cose.verify(public_key).is_ok());
    assert_eq!(cose.verify_and_parse(public_key).unwrap(), *message);
}

#[rstest]
#[case(iana::Algorithm::ES256)]
#[case(iana::Algorithm::ESP256)]
fn typed_cose_verifies_all_es256(#[case] algorithm: iana::Algorithm) {
    let key = SigningKey::generate();
    let message = ToyMessage::default();
    let cose = sign_cose(&message, algorithm, |data| {
        p256::ecdsa::signature::Signer::<p256::ecdsa::Signature>::sign(&key, &data).to_vec()
    });

    let public_key = PublicKey::ESP256(*key.verifying_key());
    verify_cose(cose, &public_key, &message);
}

#[rstest]
#[case(iana::Algorithm::ES384)]
#[case(iana::Algorithm::ESP384)]
fn typed_cose_verifies_all_es384(#[case] algorithm: iana::Algorithm) {
    let key = p384::ecdsa::SigningKey::generate();
    let message = ToyMessage::default();
    let cose = sign_cose(&message, algorithm, |data| {
        p256::ecdsa::signature::Signer::<p384::ecdsa::Signature>::sign(&key, &data).to_vec()
    });

    let public_key = PublicKey::ESP384(*key.verifying_key());
    verify_cose(cose, &public_key, &message);
}

// ISO/IEC 18013-5:2021, section 9.1.3.6 allows ES256 and ES384 with Brainpool keys, while RFC 9864 defines ESB256 and
// ESB384 for brainpoolP256r1 and brainpoolP384r1 specifically.
#[rstest]
#[case(iana::Algorithm::ES256)]
#[case(iana::Algorithm::ESB256)]
fn typed_cose_verifies_all_esb256(#[case] algorithm: iana::Algorithm) {
    let key = ecdsa::SigningKey::<BrainpoolP256r1>::generate();
    let message = ToyMessage::default();
    let cose = sign_cose(&message, algorithm, |data| {
        ecdsa::signature::Signer::<ecdsa::Signature<BrainpoolP256r1>>::sign(&key, &data).to_vec()
    });

    let public_key = PublicKey::ESB256(*key.verifying_key());
    verify_cose(cose, &public_key, &message);
}

#[rstest]
#[case(iana::Algorithm::ES384)]
#[case(iana::Algorithm::ESB384)]
fn typed_cose_verifies_all_esb384(#[case] algorithm: iana::Algorithm) {
    let key = ecdsa::SigningKey::<BrainpoolP384r1>::generate();
    let message = ToyMessage::default();
    let cose = sign_cose(&message, algorithm, |data| {
        ecdsa::signature::Signer::<ecdsa::Signature<BrainpoolP384r1>>::sign(&key, &data).to_vec()
    });

    let public_key = PublicKey::ESB384(*key.verifying_key());
    verify_cose(cose, &public_key, &message);
}

#[rstest]
#[case::esb256_with_p256(PublicKey::ESP256(*SigningKey::generate().verifying_key()), iana::Algorithm::ESB256)]
#[case::esp256_with_brainpool_p256(brainpool_p256_public_key(), iana::Algorithm::ESP256)]
#[case::esb384_with_brainpool_p256(brainpool_p256_public_key(), iana::Algorithm::ESB384)]
#[case::es256_with_brainpool_p384(brainpool_p384_public_key(), iana::Algorithm::ES256)]
#[case::esp384_with_brainpool_p384(brainpool_p384_public_key(), iana::Algorithm::ESP384)]
fn brainpool_algorithm_mismatch_with_public_key_is_rejected(
    #[case] public_key: PublicKey,
    #[case] algorithm: iana::Algorithm,
) {
    // The key and algorithm are checked before the signature, so it does not need to be valid.
    let cose =
        UnverifiedCose::<_, ToyMessage>::try_new(sign_cose(&ToyMessage::default(), algorithm, |_| vec![])).unwrap();

    assert_matches!(
        cose.verify(&public_key),
        Err(CoseError::MismatchAlgorithmWithPublicKey(a)) if a == algorithm
    );
}

fn brainpool_p256_public_key() -> PublicKey {
    PublicKey::ESB256(*ecdsa::SigningKey::<BrainpoolP256r1>::generate().verifying_key())
}

fn brainpool_p384_public_key() -> PublicKey {
    PublicKey::ESB384(*ecdsa::SigningKey::<BrainpoolP384r1>::generate().verifying_key())
}

#[rstest]
#[case::rsa2048(rsa::PrivateKey::from_pkcs8_pem(include_str!("../test/rsa2048.pem")).unwrap(), PhantomData::<sha2::Sha256>, iana::Algorithm::RS256)]
#[case::rsa3072(rsa::PrivateKey::from_pkcs8_pem(include_str!("../test/rsa3072.pem")).unwrap(), PhantomData::<sha2::Sha384>, iana::Algorithm::RS384)]
#[case::rsa4096(rsa::PrivateKey::from_pkcs8_pem(include_str!("../test/rsa4096.pem")).unwrap(), PhantomData::<sha2::Sha512>, iana::Algorithm::RS512)]
fn typed_cose_verifies_all_rsa_pkcs1v15<D: sha2::Digest + rsa::pkcs8::AssociatedOid>(
    #[case] private_key: rsa::PrivateKey,
    #[case] _digest: PhantomData<D>,
    #[case] algorithm: iana::Algorithm,
) {
    let public_key = private_key.to_public_key();
    let signing_key = rsa::pkcs1v15::SigningKey::<D>::new(private_key);
    let message = ToyMessage::default();
    let cose = sign_cose(&message, algorithm, |data| signing_key.sign(&data).to_vec());

    let public_key = PublicKey::RSA(public_key.try_into().unwrap());
    verify_cose(cose, &public_key, &message);
}

#[rstest]
#[case::rsa2048(rsa::PrivateKey::from_pkcs8_pem(include_str!("../test/rsa2048.pem")).unwrap(), PhantomData::<sha2::Sha256>, iana::Algorithm::PS256)]
#[case::rsa3072(rsa::PrivateKey::from_pkcs8_pem(include_str!("../test/rsa3072.pem")).unwrap(), PhantomData::<sha2::Sha384>, iana::Algorithm::PS384)]
#[case::rsa4096(rsa::PrivateKey::from_pkcs8_pem(include_str!("../test/rsa4096.pem")).unwrap(), PhantomData::<sha2::Sha512>, iana::Algorithm::PS512)]
fn typed_cose_verifies_all_rsa_pss<D: sha2::digest::Digest + sha2::digest::FixedOutputReset>(
    #[case] private_key: rsa::PrivateKey,
    #[case] _digest: PhantomData<D>,
    #[case] algorithm: iana::Algorithm,
) {
    let public_key = private_key.to_public_key();
    let signing_key = rsa::pss::SigningKey::<D>::new(private_key);
    let message = ToyMessage::default();
    let cose = sign_cose(&message, algorithm, |data| {
        signing_key.sign_with_rng(&mut rand::rng(), &data).to_vec()
    });

    let public_key = PublicKey::RSA(public_key.try_into().unwrap());
    verify_cose(cose, &public_key, &message);
}

#[tokio::test]
async fn tagged_cose_sign1_requires_tag() {
    let key = SigningKey::generate();
    let cose = SignedCose::sign(&ToyMessage::default(), &key)
        .await
        .unwrap()
        .into_unverified()
        .unwrap();

    // Serialization emits CBOR tag 18 (0xd2) in front of the `COSE_Sign1` array (0x84)
    let tagged_cose: TaggedCoseSign1<ToyMessage> = Required(cose.clone());
    let mut tagged = Vec::new();
    ciborium::ser::into_writer(&tagged_cose, &mut tagged).unwrap();
    assert_eq!(&tagged[..2], &[0xd2, 0x84]);

    let Required(decoded): TaggedCoseSign1<ToyMessage> = ciborium::de::from_reader(tagged.as_slice()).unwrap();
    assert_eq!(
        decoded
            .verify_and_parse(&PublicKey::from(*key.verifying_key()))
            .unwrap(),
        ToyMessage::default()
    );

    // Deserialization rejects an untagged `COSE_Sign1`
    let mut untagged = Vec::new();
    ciborium::ser::into_writer(&cose, &mut untagged).unwrap();
    assert!(ciborium::de::from_reader::<TaggedCoseSign1<ToyMessage>, _>(untagged.as_slice()).is_err());
}

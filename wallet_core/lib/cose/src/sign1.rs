use chrono::DateTime;
use chrono::TimeDelta;
use chrono::Utc;
use ciborium::tag::Required;
use ciborium::value::Value;
use coset::CoseSign1;
use coset::Header;
use coset::ProtectedHeader;
use coset::SignatureContext;
use coset::iana;
use coset::sig_structure_data;
use crypto::keys::CredentialEcdsaKey;
use crypto::keys::EcdsaKey;
use crypto::server_keys::KeyPair;
use crypto::trust_anchor::TrustAnchors;
use crypto::wscd::DisclosureWscd;
use crypto::x509::BorrowingCertificate;
use crypto::x509::CertificateExtendedKeyUsage;
use crypto::x509::crl::CertificateCrlVerificationError;
use crypto::x509::crl::CertificateCrlVerifier;
use crypto::x509::crl::CrlFetcher;
use serde::Serialize;
use serde::de::DeserializeOwned;
use utils::generator::Generator;
use utils::vec_at_least::VecNonEmpty;
use utils::vec_nonempty;

use crate::CborIntMap;
use crate::error::CoseError;
use crate::header::HeaderWithAlg;
use crate::header::HeaderWithTyp;
use crate::header::HeaderWithX5chain;
use crate::header::NoHeader;
use crate::header::validate_headers;
use crate::message::SignedCose;
use crate::message::UnverifiedCose;
use crate::serialization::cbor_serialize;

/// COSE header label for `x5chain`, defined in RFC 9360.
pub const COSE_X5CHAIN_HEADER_LABEL: i64 = 33;

/// COSE header label for `typ`, defined in RFC 9596.
pub const COSE_TYP_HEADER_LABEL: i64 = 16;

// Match jsonwebtoken's default tolerance for clock skew.
const VALIDITY_LEEWAY: TimeDelta = TimeDelta::seconds(60);

/// An ID in the IANA "CoAP Content-Formats" registry (RFC 7252, section 12.3).
///
/// `coset::iana::CoapContentFormat` holds this registry as well, but as of coset 0.4.2 it cannot represent IDs that we
/// need.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoapContentFormat(u16);

impl CoapContentFormat {
    pub const fn new(id: u16) -> Self {
        Self(id)
    }
}

pub trait CoseTyp {
    const TYP: &'static str;

    /// RFC 9596, section 2: instead of the media type, `typ` may hold its ID in the IANA "CoAP Content-Formats"
    /// registry.
    const COAP_CONTENT_FORMAT: Option<CoapContentFormat> = None;

    fn is_valid_typ(header_typ: Option<&Value>) -> Result<(), CoseError> {
        // The `typ` header contains a media type, which is case-insensitive and consists of ASCII characters only.
        match header_typ {
            Some(Value::Text(typ)) if typ.eq_ignore_ascii_case(Self::TYP) => Ok(()),
            Some(Value::Integer(typ)) if Self::COAP_CONTENT_FORMAT.is_some_and(|format| *typ == format.0.into()) => {
                Ok(())
            }
            header_typ => Err(CoseError::UnexpectedTyp(Self::TYP, header_typ.cloned().map(Box::new))),
        }
    }
}

impl<T: CoseTyp> CoseTyp for CborIntMap<T> {
    const TYP: &'static str = T::TYP;
    const COAP_CONTENT_FORMAT: Option<CoapContentFormat> = T::COAP_CONTENT_FORMAT;
}

/// The validity period of a payload, as held by its `exp` and `nbf` claims.
pub trait Validity {
    fn expiration(&self) -> Option<DateTime<Utc>>;

    fn not_before(&self) -> Option<DateTime<Utc>>;
}

impl<T: Validity> Validity for CborIntMap<T> {
    fn expiration(&self) -> Option<DateTime<Utc>> {
        self.0.expiration()
    }

    fn not_before(&self) -> Option<DateTime<Utc>> {
        self.0.not_before()
    }
}

/// A tagged COSE_Sign1 structure is identified by the CBOR tag 18.
///
/// ```cddl
/// COSE_Sign1_Tagged = #6.18(COSE_Sign1)
/// ```
///
/// <https://www.rfc-editor.org/rfc/rfc9052.html#section-4.2>
pub type TaggedCoseSign1<T, P = HeaderWithAlg, U = NoHeader> =
    Required<UnverifiedCose<CoseSign1, T, P, U>, { iana::CborTag::CoseSign1 as u64 }>;

impl<T> SignedCose<CoseSign1, T> {
    pub async fn sign(payload: &T, private_key: &impl EcdsaKey) -> Result<Self, CoseError>
    where
        T: Serialize,
    {
        Self::sign_with_headers(payload, HeaderWithAlg::es256(), NoHeader, private_key).await
    }
}

impl<T, P, U> SignedCose<CoseSign1, T, P, U>
where
    P: Into<Header>,
    U: Into<Header>,
{
    /// Sign a COSE payload with the parameters of `protected_header` and `unprotected_header` in the respective
    /// headers. The algorithm of the protected header has to be one that `private_key` signs with.
    ///
    /// A message that [`validate_headers`] rejects is not signed.
    pub(crate) async fn sign_with_headers(
        payload: &T,
        protected_header: P,
        unprotected_header: U,
        private_key: &impl EcdsaKey,
    ) -> Result<Self, CoseError>
    where
        T: Serialize,
    {
        let protected_header = protected_header.into();
        let unprotected_header = unprotected_header.into();
        validate_headers(&protected_header, &unprotected_header)?;

        let payload = cbor_serialize(payload).map_err(CoseError::Cbor)?;
        let (signature_data, protected) = signature_data_with_header(&payload, protected_header);
        let signature = private_key
            .try_sign(&signature_data)
            .await
            .map_err(|error| CoseError::Signing(error.into()))?
            .to_vec();

        Ok(Self::new(CoseSign1 {
            signature,
            payload: Some(payload),
            protected,
            unprotected: unprotected_header,
        }))
    }
}

impl<T> SignedCose<CoseSign1, T, HeaderWithAlg, HeaderWithX5chain> {
    /// Sign a COSE payload and include the key pair's certificate in the unprotected `x5chain` header.
    pub async fn sign_with_certificate<K: EcdsaKey>(payload: &T, key_pair: &KeyPair<K>) -> Result<Self, CoseError>
    where
        T: Serialize,
    {
        let header = HeaderWithX5chain::new(vec_nonempty![key_pair.certificate().clone()]);
        Self::sign_with_headers(payload, HeaderWithAlg::es256(), header, key_pair).await
    }
}

impl<T: CoseTyp> SignedCose<CoseSign1, T, HeaderWithX5chain<HeaderWithTyp<T>>, NoHeader> {
    /// Sign a COSE payload and include the type from [`CoseTyp::TYP`] and the key pair's certificate in the protected
    /// `typ` and `x5chain` headers.
    pub async fn sign_with_typ_and_certificate<K: EcdsaKey>(
        payload: &T,
        key_pair: &KeyPair<K>,
    ) -> Result<Self, CoseError>
    where
        T: Serialize,
    {
        let header = HeaderWithX5chain::with_header(
            HeaderWithTyp::new(HeaderWithAlg::es256()),
            vec_nonempty![key_pair.certificate().clone()],
        );
        Self::sign_with_headers(payload, header, NoHeader, key_pair).await
    }
}

impl<T> SignedCose<CoseSign1, T> {
    /// Sign each of the challenges with its key in a single WSCD call, returning one COSE message without payload per
    /// challenge.
    pub async fn sign_without_payload<K: CredentialEcdsaKey>(
        keys_and_challenges: Vec<(K, &[u8])>,
        wscd: &impl DisclosureWscd<Key = K>,
    ) -> Result<Vec<Self>, CoseError> {
        let (keys, challenges): (Vec<_>, Vec<_>) = keys_and_challenges.into_iter().unzip();

        let (keys_and_signature_data, protected_headers): (Vec<_>, Vec<_>) = keys
            .iter()
            .zip(&challenges)
            .map(|(key, challenge)| {
                let (signature_data, protected_header) =
                    signature_data_with_header(challenge, HeaderWithAlg::es256().into());

                ((signature_data, vec![key]), protected_header)
            })
            .unzip();

        let result = wscd
            .sign(keys_and_signature_data)
            .await
            .map_err(|error| CoseError::Signing(error.into()))?;

        // Make sure we received the correct number of signatures.
        if result.len() != challenges.len() {
            return Err(CoseError::IncorrectSignatureCount {
                expected: challenges.len(),
                received: result.len(),
            });
        }

        result
            .into_iter()
            .zip(protected_headers)
            .map(|(signature, protected)| {
                let cose = CoseSign1 {
                    signature: signature.first().ok_or(CoseError::SignatureMissing)?.to_vec(),
                    payload: None,
                    protected,
                    unprotected: Header::default(),
                };
                Ok(Self::new(cose))
            })
            .collect()
    }
}

impl<T> UnverifiedCose<CoseSign1, T, HeaderWithAlg, HeaderWithX5chain> {
    /// Verify the certificate path of the unprotected `x5chain` header and the COSE signature, then deserialize the
    /// authenticated payload.
    ///
    /// A `None` certificate usage still validates the certificate path, but does not require a profile-specific
    /// extended key usage.
    ///
    /// Configured trust anchors present among the intermediate certificates are ignored. The leaf certificate
    /// must not itself be a trust anchor.
    pub fn verify_against_trust_anchors(
        &self,
        trust_anchors: &TrustAnchors,
        time: &impl Generator<DateTime<Utc>>,
        certificate_usage: Option<CertificateExtendedKeyUsage>,
    ) -> Result<T, CoseError>
    where
        T: DeserializeOwned,
    {
        self.verify_with_x5chain(
            self.unprotected_header().x5chain(),
            trust_anchors,
            time,
            certificate_usage,
        )
    }

    /// Verify the certificate path of the unprotected `x5chain` header with fail-closed CRL checking and the COSE
    /// signature, then deserialize the authenticated payload.
    ///
    /// Configured trust anchors present among the intermediate certificates are ignored. The leaf certificate
    /// must not itself be a trust anchor.
    pub async fn verify_against_trust_anchors_with_crl(
        &self,
        trust_anchors: &TrustAnchors,
        crl_verifier: &CertificateCrlVerifier<impl CrlFetcher>,
        time: &impl Generator<DateTime<Utc>>,
        certificate_usage: Option<CertificateExtendedKeyUsage>,
    ) -> Result<T, CoseError>
    where
        T: DeserializeOwned,
    {
        self.verify_against_trust_anchors_with_chain_and_crl(
            self.unprotected_header().x5chain(),
            trust_anchors,
            crl_verifier,
            time,
            certificate_usage,
        )
        .await
    }
}

impl<T, H> UnverifiedCose<CoseSign1, T, HeaderWithX5chain<H>, NoHeader> {
    /// Verify the certificate path of the protected `x5chain` header and the COSE signature, then deserialize the
    /// authenticated payload and check its [`Validity`]. Returns the protected header, which the signature covers,
    /// together with the payload. Any other protected header parameters are those of `H`.
    ///
    /// Requires `x5chain` in the protected header, as the working draft ISO 18013-5 second edition v4 (12.3.6.3)
    /// requires for the MSO revocation list; the 2021 edition does not define revocation lists. Note that this differs
    /// from mdoc `IssuerAuth`, which the same draft (12.3.4) puts in the unprotected header.
    ///
    /// Configured trust anchors present among the intermediate certificates are ignored. The leaf certificate
    /// must not itself be a trust anchor.
    pub fn verify_against_trust_anchors(
        &self,
        trust_anchors: &TrustAnchors,
        time: &impl Generator<DateTime<Utc>>,
        certificate_usage: Option<CertificateExtendedKeyUsage>,
    ) -> Result<(&HeaderWithX5chain<H>, T), CoseError>
    where
        T: DeserializeOwned + Validity,
    {
        let header = self.dangerous_protected_header();
        let time = VerificationTime(time.generate());
        let claims = self.verify_with_x5chain(header.x5chain(), trust_anchors, &time, certificate_usage)?;
        verify_validity(&claims, time.0)?;

        Ok((header, claims))
    }
}

impl<T, P, U> UnverifiedCose<CoseSign1, T, P, U> {
    /// Verify the certificate path of `x5chain` and the COSE signature, then deserialize the authenticated payload.
    ///
    /// Configured trust anchors present among the intermediate certificates are ignored. The leaf certificate must not
    /// itself be a trust anchor.
    pub(crate) fn verify_with_x5chain(
        &self,
        x5chain: &VecNonEmpty<BorrowingCertificate>,
        trust_anchors: &TrustAnchors,
        time: &impl Generator<DateTime<Utc>>,
        certificate_usage: Option<CertificateExtendedKeyUsage>,
    ) -> Result<T, CoseError>
    where
        T: DeserializeOwned,
    {
        let (certificate, intermediate_certs) = x5chain.split_first();
        certificate
            .verify(certificate_usage, intermediate_certs, time, trust_anchors)
            .map_err(CoseError::CertificateVerify)?;
        self.verify_and_parse(certificate.public_key())
    }

    async fn verify_against_trust_anchors_with_chain_and_crl(
        &self,
        x5chain: &VecNonEmpty<BorrowingCertificate>,
        trust_anchors: &TrustAnchors,
        crl_verifier: &CertificateCrlVerifier<impl CrlFetcher>,
        time: &impl Generator<DateTime<Utc>>,
        certificate_usage: Option<CertificateExtendedKeyUsage>,
    ) -> Result<T, CoseError>
    where
        T: DeserializeOwned,
    {
        crl_verifier
            .verify_chain(x5chain, trust_anchors, certificate_usage, time)
            .await
            .map_err(|error| match error {
                CertificateCrlVerificationError::CertificateVerify(source) => CoseError::CertificateVerify(source),
                error => CoseError::CertificateCrl(error),
            })?;
        self.verify_and_parse(x5chain.first().public_key())
    }
}

/// The time of a single verification, so that each of its checks uses the same time.
struct VerificationTime(DateTime<Utc>);

impl Generator<DateTime<Utc>> for VerificationTime {
    fn generate(&self) -> DateTime<Utc> {
        self.0
    }
}

/// Check the validity period of a payload against the current time.
///
/// RFC 8392, sections 3.1.4 and 3.1.5 give the `exp` and `nbf` claims of a CWT the processing rules of RFC 7519,
/// sections 4.1.4 and 4.1.5: the current time has to be before `exp` and after or equal to `nbf`, where some leeway
/// for clock skew is allowed.
fn verify_validity(claims: &impl Validity, time: DateTime<Utc>) -> Result<(), CoseError> {
    if claims
        .expiration()
        .is_some_and(|expiration| expiration + VALIDITY_LEEWAY <= time)
    {
        return Err(CoseError::Expired);
    }
    if claims
        .not_before()
        .is_some_and(|not_before| time < not_before - VALIDITY_LEEWAY)
    {
        return Err(CoseError::NotYetValid);
    }

    Ok(())
}

fn signature_data_with_header(payload: &[u8], header: Header) -> (Vec<u8>, ProtectedHeader) {
    let protected_header = ProtectedHeader {
        original_data: None,
        header,
    };
    let signature_data = sig_structure_data(
        SignatureContext::CoseSign1,
        protected_header.clone(),
        None,
        &[],
        payload,
    );
    (signature_data, protected_header)
}

#[cfg(test)]
mod tests {
    use std::assert_matches;

    use chrono::SubsecRound;
    use coset::Label;
    use crypto::mock_remote::DisclosureMockRemoteWscd;
    use crypto::mock_remote::DisclosureMockRemoteWscdError;
    use crypto::mock_remote::MockRemoteEcdsaKey;
    use crypto::server_keys::generate::Ca;
    use p256::ecdsa::Signature;
    use p256::ecdsa::VerifyingKey;
    use rstest::rstest;
    use serde::Deserialize;
    use utils::generator::TimeGenerator;
    use utils::generator::mock::MockTimeGenerator;

    use super::*;
    use crate::serialization::cbor_deserialize;

    const TOY_TYP: &str = "application/toy+cwt";

    #[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
    struct ToyMessage {
        string: String,
    }

    impl CoseTyp for ToyMessage {
        const TYP: &'static str = TOY_TYP;
    }

    impl Validity for ToyMessage {
        fn expiration(&self) -> Option<DateTime<Utc>> {
            None
        }

        fn not_before(&self) -> Option<DateTime<Utc>> {
            None
        }
    }

    fn toy_message() -> ToyMessage {
        ToyMessage {
            string: "Hello, World!".to_owned(),
        }
    }

    type ToyCwt = UnverifiedCose<CoseSign1, ToyMessage, HeaderWithX5chain<HeaderWithTyp<ToyMessage>>, NoHeader>;

    /// Claims that hold a validity period in seconds, for the tests that vary the `exp` and `nbf` claims.
    #[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
    struct ToyClaims {
        exp: Option<i64>,
        nbf: Option<i64>,
    }

    impl CoseTyp for ToyClaims {
        const TYP: &'static str = TOY_TYP;
    }

    impl Validity for ToyClaims {
        fn expiration(&self) -> Option<DateTime<Utc>> {
            self.exp.and_then(|seconds| DateTime::from_timestamp(seconds, 0))
        }

        fn not_before(&self) -> Option<DateTime<Utc>> {
            self.nbf.and_then(|seconds| DateTime::from_timestamp(seconds, 0))
        }
    }

    async fn verify_toy_claims(claims: &ToyClaims, time: &MockTimeGenerator) -> Result<ToyClaims, CoseError> {
        let ca = Ca::generate_mock();
        let key_pair = ca.generate_issuer_status_list_mock().unwrap();

        SignedCose::sign_with_typ_and_certificate(claims, &key_pair)
            .await
            .unwrap()
            .into_unverified()
            .unwrap()
            .verify_against_trust_anchors(&ca.to_trust_anchors(), time, None)
            .map(|(_, claims)| claims)
    }

    /// The claims hold whole seconds, so the current time has to as well for the cases at the leeway boundary.
    fn whole_second_time() -> MockTimeGenerator {
        MockTimeGenerator::new(Utc::now().trunc_subsecs(0))
    }

    /// The timestamp that lies the given number of seconds after the current time.
    fn seconds_from_now(seconds: Option<i64>, time: &MockTimeGenerator) -> Option<i64> {
        seconds.map(|seconds| time.generate().timestamp() + seconds)
    }

    /// RFC 8392, section 3.1.4 gives the `exp` claim of a CWT the processing rules of RFC 7519, section 4.1.4: the
    /// current time has to be before it, where some leeway for clock skew is allowed.
    #[rstest]
    #[case::absent(None)]
    #[case::in_the_future(Some(60))]
    #[case::just_inside_leeway(Some(-59))]
    #[tokio::test]
    async fn verify_against_trust_anchors_accepts_cwt_that_is_not_expired(#[case] seconds: Option<i64>) {
        let time = whole_second_time();
        let claims = ToyClaims {
            exp: seconds_from_now(seconds, &time),
            nbf: None,
        };

        let verified = verify_toy_claims(&claims, &time).await.unwrap();

        assert_eq!(verified, claims);
    }

    #[rstest]
    #[case::at_leeway_boundary(-60)]
    #[case::well_outside_leeway(-120)]
    #[tokio::test]
    async fn verify_against_trust_anchors_rejects_expired_cwt(#[case] seconds: i64) {
        let time = whole_second_time();
        let claims = ToyClaims {
            exp: seconds_from_now(Some(seconds), &time),
            nbf: None,
        };

        let result = verify_toy_claims(&claims, &time).await;

        assert_matches!(result, Err(CoseError::Expired));
    }

    /// RFC 8392, section 3.1.5 gives the `nbf` claim of a CWT the processing rules of RFC 7519, section 4.1.5: the
    /// current time has to be after or equal to it, where some leeway for clock skew is allowed.
    #[rstest]
    #[case::absent(None)]
    #[case::in_the_past(Some(-60))]
    #[case::at_leeway_boundary(Some(60))]
    #[tokio::test]
    async fn verify_against_trust_anchors_accepts_cwt_that_is_valid_already(#[case] seconds: Option<i64>) {
        let time = whole_second_time();
        let claims = ToyClaims {
            exp: None,
            nbf: seconds_from_now(seconds, &time),
        };

        let verified = verify_toy_claims(&claims, &time).await.unwrap();

        assert_eq!(verified, claims);
    }

    #[rstest]
    #[case::just_outside_leeway(61)]
    #[case::well_outside_leeway(120)]
    #[tokio::test]
    async fn verify_against_trust_anchors_rejects_cwt_that_is_not_yet_valid(#[case] seconds: i64) {
        let time = whole_second_time();
        let claims = ToyClaims {
            exp: None,
            nbf: seconds_from_now(Some(seconds), &time),
        };

        let result = verify_toy_claims(&claims, &time).await;

        assert_matches!(result, Err(CoseError::NotYetValid));
    }

    #[tokio::test]
    async fn signs_with_typ_and_certificate_in_protected_header() {
        let ca = Ca::generate_mock();
        let key_pair = ca.generate_issuer_status_list_mock().unwrap();

        let cose = SignedCose::sign_with_typ_and_certificate(&toy_message(), &key_pair)
            .await
            .unwrap()
            .into_unverified()
            .unwrap();

        assert_eq!(
            cose.dangerous_protected_header().x5chain().first(),
            key_pair.certificate()
        );
        assert!(cose.as_ref().unprotected.is_empty());
    }

    #[tokio::test]
    async fn verify_against_trust_anchors_verifies_sign_with_typ_and_certificate() {
        let ca = Ca::generate_mock();
        let key_pair = ca.generate_issuer_status_list_mock().unwrap();

        let cose = SignedCose::sign_with_typ_and_certificate(&toy_message(), &key_pair)
            .await
            .unwrap()
            .into_unverified()
            .unwrap();
        let (header, payload) = cose
            .verify_against_trust_anchors(&ca.to_trust_anchors(), &TimeGenerator, None)
            .unwrap();

        assert_eq!(header.x5chain().first(), key_pair.certificate());
        assert_eq!(payload, toy_message());
    }

    #[tokio::test]
    async fn message_with_unexpected_protected_typ_is_rejected_when_parsing() {
        let ca = Ca::generate_mock();
        let key_pair = ca.generate_issuer_status_list_mock().unwrap();

        let mut protected_header: Header =
            HeaderWithX5chain::with_header(HeaderWithAlg::es256(), vec_nonempty![key_pair.certificate().clone()])
                .into();
        protected_header.rest.push((
            Label::Int(COSE_TYP_HEADER_LABEL),
            Value::Text("application/other+cwt".to_owned()),
        ));

        let cose = SignedCose::sign_with_headers(&toy_message(), protected_header, Header::default(), &key_pair)
            .await
            .unwrap()
            .into_inner();

        let error = ToyCwt::try_new(cose).unwrap_err();

        assert_matches!(
            error,
            CoseError::UnexpectedTyp(TOY_TYP, Some(typ))
                if *typ == Value::Text("application/other+cwt".to_owned())
        );
    }

    #[tokio::test]
    async fn message_with_unprotected_x5chain_is_rejected_when_parsing() {
        let ca = Ca::generate_mock();
        let key_pair = ca.generate_issuer_status_list_mock().unwrap();

        let mut protected_header = Header::default();
        protected_header
            .rest
            .push((Label::Int(COSE_TYP_HEADER_LABEL), Value::Text(TOY_TYP.to_owned())));
        protected_header.alg = Some(coset::Algorithm::Assigned(iana::Algorithm::ES256));
        let unprotected_header: Header = HeaderWithX5chain::new(vec_nonempty![key_pair.certificate().clone()]).into();
        let cose = SignedCose::sign_with_headers(&toy_message(), protected_header, unprotected_header, &key_pair)
            .await
            .unwrap()
            .into_inner();

        let error = ToyCwt::try_new(cose).unwrap_err();

        assert_matches!(error, CoseError::MissingLabel(Label::Int(COSE_X5CHAIN_HEADER_LABEL)));
    }

    /// A message that would be rejected when parsing it is not signed: RFC 9052, section 3 for a label in both headers.
    #[tokio::test]
    async fn signing_with_parameter_in_both_headers_is_rejected() {
        let ca = Ca::generate_mock();
        let key_pair = ca.generate_issuer_status_list_mock().unwrap();
        let x5chain = vec_nonempty![key_pair.certificate().clone()];
        let protected = HeaderWithX5chain::with_header(HeaderWithAlg::es256(), x5chain.clone());

        let error =
            SignedCose::sign_with_headers(&toy_message(), protected, HeaderWithX5chain::new(x5chain), &key_pair)
                .await
                .expect_err("a message with the x5chain in both headers should not be signed");

        assert_matches!(
            error,
            CoseError::DuplicateHeaderParameter(label) if label == Label::Int(COSE_X5CHAIN_HEADER_LABEL)
        );
    }

    #[tokio::test]
    async fn signs_with_typed_protected_header() {
        let ca = Ca::generate_mock();
        let key_pair = ca.generate_issuer_status_list_mock().unwrap();
        let header =
            HeaderWithX5chain::with_header(HeaderWithAlg::es256(), vec_nonempty![key_pair.certificate().clone()]);

        let cose = SignedCose::sign_with_headers(&toy_message(), header.clone(), NoHeader, &key_pair)
            .await
            .unwrap()
            .into_unverified()
            .unwrap();

        assert_eq!(cose.dangerous_protected_header(), &header);
        assert_eq!(cose.algorithm().unwrap(), iana::Algorithm::ES256);

        let bytes = cbor_serialize(&cose).unwrap();
        let parsed: UnverifiedCose<CoseSign1, ToyMessage, HeaderWithX5chain<HeaderWithAlg>> =
            cbor_deserialize(bytes.as_slice()).unwrap();

        assert_eq!(parsed.dangerous_protected_header(), &header);
        assert_eq!(
            parsed.verify_and_parse(key_pair.certificate().public_key()).unwrap(),
            toy_message()
        );
        cbor_deserialize::<UnverifiedCose<CoseSign1, ToyMessage, HeaderWithAlg, HeaderWithX5chain>, _>(
            bytes.as_slice(),
        )
        .expect_err("the x5chain should not be in the unprotected header");
    }

    #[tokio::test]
    async fn signs_with_typed_unprotected_header() {
        let ca = Ca::generate_mock();
        let key_pair = ca.generate_issuer_status_list_mock().unwrap();
        let header = HeaderWithX5chain::new(vec_nonempty![key_pair.certificate().clone()]);

        let algorithm = HeaderWithAlg::es256();
        let cose = SignedCose::sign_with_headers(&toy_message(), algorithm.clone(), header.clone(), &key_pair)
            .await
            .unwrap()
            .into_unverified()
            .unwrap();

        assert_eq!(cose.dangerous_protected_header(), &algorithm);
        assert_eq!(cose.unprotected_header(), &header);

        let bytes = cbor_serialize(&cose).unwrap();
        let parsed: UnverifiedCose<CoseSign1, ToyMessage, HeaderWithAlg, HeaderWithX5chain> =
            cbor_deserialize(bytes.as_slice()).unwrap();

        assert_eq!(parsed.unprotected_header(), &header);
        assert_eq!(
            parsed.verify_and_parse(key_pair.certificate().public_key()).unwrap(),
            toy_message()
        );
        cbor_deserialize::<UnverifiedCose<CoseSign1, ToyMessage, HeaderWithX5chain<HeaderWithAlg>>, _>(
            bytes.as_slice(),
        )
        .expect_err("the x5chain should not be in the protected header");
    }

    /// A WSCD that returns a fixed number of signatures, regardless of how many were requested. Signatures are dropped
    /// or repeated as necessary.
    struct FixedSignatureCountWscd {
        wscd: DisclosureMockRemoteWscd,
        signature_count: usize,
    }

    impl DisclosureWscd for FixedSignatureCountWscd {
        type Key = MockRemoteEcdsaKey;
        type Error = DisclosureMockRemoteWscdError;

        fn new_key<I: Into<String>>(&self, identifier: I, public_key: VerifyingKey) -> Self::Key {
            self.wscd.new_key(identifier, public_key)
        }

        async fn sign(
            &self,
            messages_and_keys: Vec<(Vec<u8>, Vec<&Self::Key>)>,
        ) -> Result<Vec<Vec<Signature>>, Self::Error> {
            let signatures = self.wscd.sign(messages_and_keys).await?;

            Ok(signatures.into_iter().cycle().take(self.signature_count).collect())
        }
    }

    #[tokio::test]
    async fn sign_without_payload_carries_es256_in_protected_header() {
        let wscd = DisclosureMockRemoteWscd::default();
        let keys_and_challenges = vec![(wscd.create_random_key(), b"challenge".as_slice())];

        let coses = SignedCose::<_, ToyMessage>::sign_without_payload(keys_and_challenges, &wscd)
            .await
            .unwrap();

        let [cose] = coses.try_into().unwrap();
        assert_eq!(
            cose.into_unverified().unwrap().dangerous_protected_header().algorithm(),
            iana::Algorithm::ES256
        );
    }

    #[rstest]
    #[case::too_few(1)]
    #[case::too_many(3)]
    #[tokio::test]
    async fn test_sign_without_payload_error_incorrect_signature_count(#[case] signature_count: usize) {
        let wscd = FixedSignatureCountWscd {
            wscd: DisclosureMockRemoteWscd::default(),
            signature_count,
        };
        let keys_and_challenges = [wscd.wscd.create_random_key(), wscd.wscd.create_random_key()]
            .into_iter()
            .map(|key| (key, b"challenge".as_slice()))
            .collect();

        let error = SignedCose::<_, ToyMessage>::sign_without_payload(keys_and_challenges, &wscd)
            .await
            .expect_err("signing COSEs should not succeed");

        assert_matches!(
            error,
            CoseError::IncorrectSignatureCount { expected: 2, received } if received == signature_count
        );
    }
}

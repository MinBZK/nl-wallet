//! Wallet Relying Party Registration Certificates (WRPRCs) encoded as CWTs.
//!
//! The types in this module implement the WRPRC CWT profile from ETSI TS 119 475; they are not generic CWT
//! containers.

use chrono::DateTime;
use chrono::Utc;
use ciborium::tag::Captured;
use ciborium::value::Value;
use coset::AsCborValue;
use coset::CborSerializable;
use coset::CoseSign1;
use coset::Header;
use coset::Label;
use coset::cwt::ClaimsSet;
use coset::cwt::Timestamp;
use coset::iana;
use coset::iana::EnumI64;
use crypto::keys::EcdsaKey;
use crypto::server_keys::KeyPair;
use error_category::ErrorCategory;
use serde::Serialize;
use utils::generator::Generator;
use utils::vec_nonempty;

use crate::CborError;
use crate::Cose;
use crate::CoseError;
use crate::CoseTyp;
use crate::CwtSign1;
use crate::CwtTagError;
use crate::CwtTagged;
use crate::HeaderWithAlg;
use crate::HeaderWithTyp;
use crate::HeaderWithX5chain;
use crate::SignedCose;
use crate::UnverifiedCose;
use crate::header::NoHeader;
use crate::header::remove_critical;
use crate::serialization::cbor_deserialize;
use crate::serialization::cbor_serialize;

/// ETSI TS 119 475 type for a Wallet Relying Party Registration Certificate encoded as a CWT.
pub const WRPRC_CWT_TYPE: &str = "rc-wrp+cwt";

/// CWT Claims COSE header parameter, registered by RFC 9597.
pub const CWT_CLAIMS_HEADER_LABEL: i64 = 15;

/// The protected header of a WRPRC CWT: the certificate chain of the signer around the WRPRC-specific
/// [`WrprcCwtInnerHeader`].
pub type WrprcCwtHeader<T> = HeaderWithX5chain<WrprcCwtInnerHeader<T>>;

/// The algorithm, the type of the payload `T` and optionally the claimed signing time `iat`. The payload type of a
/// WRPRC has [`WRPRC_CWT_TYPE`] as its [`CoseTyp`].
#[derive(derive_more::Debug)]
pub struct WrprcCwtInnerHeader<T> {
    header: HeaderWithTyp<T>,
    issued_at: Option<Timestamp>,
}

impl<T> WrprcCwtInnerHeader<T> {
    pub fn issued_at(&self) -> Option<&Timestamp> {
        self.issued_at.as_ref()
    }
}

impl<T> Clone for WrprcCwtInnerHeader<T> {
    fn clone(&self) -> Self {
        Self {
            header: self.header.clone(),
            issued_at: self.issued_at.clone(),
        }
    }
}

impl<T> PartialEq for WrprcCwtInnerHeader<T> {
    fn eq(&self, other: &Self) -> bool {
        self.header == other.header && self.issued_at == other.issued_at
    }
}

impl<T: CoseTyp> From<WrprcCwtInnerHeader<T>> for Header {
    fn from(value: WrprcCwtInnerHeader<T>) -> Self {
        let mut header: Header = value.header.into();
        if let Some(issued_at) = value.issued_at {
            let issued_at = match issued_at {
                Timestamp::WholeSeconds(seconds) => Value::from(seconds),
                Timestamp::FractionalSeconds(seconds) => Value::from(seconds),
            };
            header.rest.push((
                Label::Int(CWT_CLAIMS_HEADER_LABEL),
                Value::Map(vec![(Value::from(iana::CwtClaimName::Iat.to_i64()), issued_at)]),
            ));
        }

        header
    }
}

impl<T: CoseTyp> TryFrom<Header> for WrprcCwtInnerHeader<T> {
    type Error = CoseError;

    fn try_from(mut header: Header) -> Result<Self, Self::Error> {
        // The CWT Claims have to be well-formed as a whole, but only the claimed signing time is read from them.
        let claims = header
            .rest
            .iter()
            .position(|(label, _)| label == &Label::Int(CWT_CLAIMS_HEADER_LABEL))
            .map(|index| ClaimsSet::from_cbor_value(header.rest.remove(index).1))
            .transpose()
            .map_err(CoseError::InvalidCwtClaims)?;
        // RFC 9052, section 3.1: `crit` may only list a header parameter that is present and processed. The CWT Claims
        // carry the claimed signing time as `iat` (ETSI TS 119 152-1 V1.1.1, 5.1.9), which is the only claim processed.
        if claims.as_ref().is_some_and(holds_only_issued_at) {
            remove_critical(&mut header, iana::HeaderParameter::CwtClaims);
        }

        let issued_at = claims.and_then(|claims| claims.issued_at);
        if matches!(issued_at, Some(Timestamp::FractionalSeconds(value)) if !value.is_finite()) {
            return Err(CoseError::InvalidIssuedAt);
        }

        Ok(Self {
            header: header.try_into()?,
            issued_at,
        })
    }
}

fn holds_only_issued_at(claims: &ClaimsSet) -> bool {
    // Destructure without `..`, so that a claim added to `ClaimsSet` has to be considered here.
    let ClaimsSet {
        issuer,
        subject,
        audience,
        expiration_time,
        not_before,
        issued_at: _,
        cwt_id,
        rest,
    } = claims;

    issuer.is_none()
        && subject.is_none()
        && audience.is_none()
        && expiration_time.is_none()
        && not_before.is_none()
        && cwt_id.is_none()
        && rest.is_empty()
}

#[derive(Debug, thiserror::Error, ErrorCategory)]
#[category(defer)]
pub enum WrprcCwtError {
    #[error("COSE error: {0}")]
    Cose(#[source] CoseError),

    #[error("could not decode or encode the COSE_Sign1 object: {0}")]
    #[category(critical)]
    CoseSerialization(#[source] coset::CoseError),

    #[error("CBOR error: {0}")]
    Cbor(#[source] CborError),

    #[error("invalid CBOR tags: {0}")]
    Tag(#[source] CwtTagError),
}

/// A parsed, but not yet authenticated, WRPRC encoded as a CWT.
///
/// Parsing validates the COSE structure and WRPRC CWT profile, but does not establish the authenticity of the header
/// or payload. Use `verify_against_trust_anchors` before consuming either as trusted input.
pub type UnverifiedWrprcCwt<T> = CwtSign1<T, WrprcCwtHeader<T>>;

/// The `COSE_Sign1` message inside a WRPRC CWT.
type UnverifiedWrprcCose<T> = UnverifiedCose<CoseSign1, T, WrprcCwtHeader<T>>;

/// A freshly signed WRPRC encoded as a CWT.
pub type SignedWrprcCwt<T> = SignedCose<CoseSign1, T, WrprcCwtHeader<T>>;

impl<T: CoseTyp> UnverifiedWrprcCwt<T> {
    /// Parse a WRPRC CWT in any of the forms of [`CwtTagged`], which is kept when serializing it again.
    ///
    /// Deserializing with serde accepts the same forms, but reports every error as text inside a [`CborError`]. This
    /// function returns typed errors instead, and already rejects a message without payload or with an unsupported
    /// algorithm, which is otherwise only found when verifying.
    pub fn from_slice(bytes: &[u8]) -> Result<Self, WrprcCwtError> {
        let captured: Captured<Captured<Value>> = cbor_deserialize(bytes).map_err(WrprcCwtError::Cbor)?;
        let tagged = CwtTagged::from_captured(captured).map_err(WrprcCwtError::Tag)?;

        tagged.try_map(|value| {
            let cose = CoseSign1::from_cbor_value(value).map_err(WrprcCwtError::CoseSerialization)?;

            UnverifiedWrprcCose::from_cose(cose)
        })
    }
}

impl<T> UnverifiedWrprcCwt<T> {
    pub fn to_vec(&self) -> Result<Vec<u8>, WrprcCwtError> {
        cbor_serialize(self).map_err(WrprcCwtError::Cbor)
    }
}

impl<T> SignedWrprcCwt<T> {
    pub fn to_vec(&self) -> Result<Vec<u8>, WrprcCwtError> {
        self.as_ref().clone().to_vec().map_err(WrprcCwtError::CoseSerialization)
    }
}

impl<T> SignedWrprcCwt<T>
where
    T: Serialize + CoseTyp,
{
    /// Sign a WRPRC CWT using ES256, including the signing certificate and an `iat` claimed signing time in the
    /// protected CWT Claims header parameter.
    pub async fn sign_with_iat<K: EcdsaKey>(
        payload: &T,
        key_pair: &KeyPair<K>,
        time: &impl Generator<DateTime<Utc>>,
    ) -> Result<Self, WrprcCwtError> {
        let header = HeaderWithX5chain::with_header(
            WrprcCwtInnerHeader {
                header: HeaderWithTyp::new(HeaderWithAlg::es256()),
                issued_at: Some(Timestamp::WholeSeconds(time.generate().timestamp())),
            },
            vec_nonempty![key_pair.certificate().clone()],
        );

        Self::sign_with_headers(payload, header, NoHeader, key_pair)
            .await
            .map_err(WrprcCwtError::Cose)
    }
}

impl<T: CoseTyp> UnverifiedWrprcCose<T> {
    fn from_cose(cose: CoseSign1) -> Result<Self, WrprcCwtError> {
        if cose.payload.is_none() {
            return Err(WrprcCwtError::Cose(CoseError::MissingPayload));
        }

        // Check algorithm here (is checked again when verifying)
        cose.validate_algorithm().map_err(WrprcCwtError::Cose)?;

        UnverifiedCose::try_new(cose).map_err(WrprcCwtError::Cose)
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;

    use chrono::TimeZone;
    use coset::CoseSign1Builder;
    use coset::HeaderBuilder;
    use coset::RegisteredLabelWithPrivate;
    use coset::iana::CborTag;
    use crypto::server_keys::generate::Ca;
    use crypto::x509::BorrowingCertificate;
    use crypto::x509::CertificateVerifyError;
    use error_category::Category;
    use rstest::rstest;
    use serde::Deserialize;
    use utils::generator::TimeGenerator;
    use utils::generator::mock::MockTimeGenerator;

    use super::*;
    use crate::COSE_TYP_HEADER_LABEL;
    use crate::COSE_X5CHAIN_HEADER_LABEL;
    use crate::Validity;
    use crate::serialization::cbor_serialize;

    #[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
    struct ToyMessage {
        message: String,
    }

    impl CoseTyp for ToyMessage {
        const TYP: &'static str = WRPRC_CWT_TYPE;
    }

    impl Validity for ToyMessage {
        fn expiration(&self) -> Option<DateTime<Utc>> {
            None
        }

        fn not_before(&self) -> Option<DateTime<Utc>> {
            None
        }
    }

    /// A payload that holds a validity period in seconds, for the tests that vary the `exp` and `nbf` claims.
    #[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
    struct ToyClaims {
        exp: Option<i64>,
        nbf: Option<i64>,
    }

    impl CoseTyp for ToyClaims {
        const TYP: &'static str = WRPRC_CWT_TYPE;
    }

    impl Validity for ToyClaims {
        fn expiration(&self) -> Option<DateTime<Utc>> {
            self.exp.and_then(|seconds| DateTime::from_timestamp(seconds, 0))
        }

        fn not_before(&self) -> Option<DateTime<Utc>> {
            self.nbf.and_then(|seconds| DateTime::from_timestamp(seconds, 0))
        }
    }

    impl Default for ToyMessage {
        fn default() -> Self {
            Self {
                message: "authenticated payload".to_owned(),
            }
        }
    }

    fn valid_wrprc_protected_header(key_pair: &KeyPair, claims: Option<Value>) -> Header {
        let mut builder = HeaderBuilder::new()
            .algorithm(iana::Algorithm::ES256)
            .value(COSE_TYP_HEADER_LABEL, Value::Text(WRPRC_CWT_TYPE.to_owned()))
            .value(COSE_X5CHAIN_HEADER_LABEL, Value::Bytes(key_pair.certificate().to_vec()));

        if let Some(claims) = claims {
            builder = builder.value(CWT_CLAIMS_HEADER_LABEL, claims);
        }

        builder.build()
    }

    /// A message signed with headers that are not necessarily those of a WRPRC CWT.
    async fn sign_with_header(header: Header, key_pair: &KeyPair) -> CoseSign1 {
        SignedCose::<_, _, Header, Header>::sign_with_headers(
            &ToyMessage::default(),
            header,
            Header::default(),
            key_pair,
        )
        .await
        .unwrap()
        .into_inner()
    }

    /// A message with headers that are not signed, as parsing rejects it before its signature is looked at.
    fn unsigned_with_headers(protected: Header, unprotected: Header) -> CoseSign1 {
        CoseSign1Builder::new()
            .protected(protected)
            .unprotected(unprotected)
            .payload(cbor_serialize(&ToyMessage::default()).unwrap())
            .build()
    }

    #[tokio::test]
    async fn sign_parse_and_verify_wrprc_cwt() {
        let ca = Ca::generate_wrpac_mock_ca().unwrap();
        let key_pair = ca.generate_wrpac_verifier_mock().unwrap();
        let issued_at = Utc.timestamp_opt(1_700_000_000, 0).unwrap();
        let signed =
            SignedWrprcCwt::sign_with_iat(&ToyMessage::default(), &key_pair, &MockTimeGenerator::new(issued_at))
                .await
                .unwrap();

        let encoded = signed.to_vec().unwrap();
        let parsed = UnverifiedWrprcCwt::<ToyMessage>::from_slice(&encoded).unwrap();
        let tagged = Value::Tag(
            CborTag::CoseSign1 as u64,
            Box::new(Value::from_slice(&encoded).unwrap()),
        )
        .to_vec()
        .unwrap();
        UnverifiedWrprcCwt::<ToyMessage>::from_slice(&tagged).unwrap();
        let cwt_tagged = Value::Tag(CborTag::Cwt as u64, Box::new(Value::from_slice(&tagged).unwrap()))
            .to_vec()
            .unwrap();
        UnverifiedWrprcCwt::<ToyMessage>::from_slice(&cwt_tagged).unwrap();
        let (header, payload) = parsed
            .message()
            .verify_against_trust_anchors(&ca.to_trust_anchors(), &TimeGenerator, None)
            .unwrap();

        assert_eq!(payload, ToyMessage::default());
        assert_eq!(
            header.header().issued_at(),
            Some(&Timestamp::WholeSeconds(issued_at.timestamp()))
        );
        assert_eq!(header.x5chain().first(), key_pair.certificate());
    }

    #[rstest]
    #[case::untagged(&[])]
    #[case::cose_sign1_tag(&[CborTag::CoseSign1])]
    #[case::cwt_tag(&[CborTag::Cwt, CborTag::CoseSign1])]
    #[tokio::test]
    async fn wrprc_cwt_serializes_to_the_bytes_it_was_parsed_from(#[case] tags: &[CborTag]) {
        let key_pair = Ca::generate_wrpac_mock_ca()
            .unwrap()
            .generate_wrpac_verifier_mock()
            .unwrap();
        let untagged = SignedWrprcCwt::sign_with_iat(&ToyMessage::default(), &key_pair, &TimeGenerator)
            .await
            .unwrap()
            .to_vec()
            .unwrap();
        let received = tags
            .iter()
            .rev()
            .fold(Value::from_slice(&untagged).unwrap(), |value, tag| {
                Value::Tag(*tag as u64, Box::new(value))
            })
            .to_vec()
            .unwrap();

        let parsed = UnverifiedWrprcCwt::<ToyMessage>::from_slice(&received).unwrap();

        assert_eq!(parsed.to_vec().unwrap(), received);
    }

    #[tokio::test]
    async fn wrprc_cwt_followed_by_other_data_is_rejected() {
        let key_pair = Ca::generate_wrpac_mock_ca()
            .unwrap()
            .generate_wrpac_verifier_mock()
            .unwrap();
        let mut encoded = SignedWrprcCwt::sign_with_iat(&ToyMessage::default(), &key_pair, &TimeGenerator)
            .await
            .unwrap()
            .to_vec()
            .unwrap();
        encoded.push(0);

        assert_matches!(
            UnverifiedWrprcCwt::<ToyMessage>::from_slice(&encoded),
            Err(WrprcCwtError::Cbor(CborError::TrailingData))
        );
    }

    const NOW: i64 = 1_700_000_000;

    async fn verify_toy_claims(claims: &ToyClaims) -> Result<ToyClaims, CoseError> {
        let ca = Ca::generate_wrpac_mock_ca().unwrap();
        let key_pair = ca.generate_wrpac_verifier_mock().unwrap();
        let time = MockTimeGenerator::new(Utc.timestamp_opt(NOW, 0).unwrap());

        SignedWrprcCwt::sign_with_iat(claims, &key_pair, &time)
            .await
            .unwrap()
            .into_unverified()
            .unwrap()
            .verify_against_trust_anchors(&ca.to_trust_anchors(), &time, None)
            .map(|(_, claims)| claims)
    }

    #[rstest]
    #[case::without_expiry(None)]
    #[case::before_expiry(Some(1))]
    #[case::at_expiry(Some(0))]
    #[case::one_second_after_expiry(Some(-1))]
    #[case::just_inside_leeway(Some(-59))]
    #[tokio::test]
    async fn verify_wrprc_cwt_accepts_payload_that_is_not_expired(#[case] seconds: Option<i64>) {
        let claims = ToyClaims {
            exp: seconds.map(|seconds| NOW + seconds),
            nbf: None,
        };

        let verified = verify_toy_claims(&claims).await.unwrap();

        assert_eq!(verified, claims);
    }

    #[rstest]
    #[case::at_leeway_boundary(-60)]
    #[case::well_outside_leeway(-120)]
    #[tokio::test]
    async fn verify_wrprc_cwt_rejects_expired_payload(#[case] seconds: i64) {
        let claims = ToyClaims {
            exp: Some(NOW + seconds),
            nbf: None,
        };

        assert_matches!(verify_toy_claims(&claims).await, Err(CoseError::Expired));
    }

    #[tokio::test]
    async fn verify_wrprc_cwt_rejects_payload_that_is_not_yet_valid() {
        let claims = ToyClaims {
            exp: None,
            nbf: Some(NOW + 120),
        };

        assert_matches!(verify_toy_claims(&claims).await, Err(CoseError::NotYetValid));
    }

    #[tokio::test]
    async fn verify_wrprc_cwt_with_trust_anchor_in_x5chain() {
        let ca = Ca::generate_wrpac_mock_ca().unwrap();
        let key_pair = ca.generate_wrpac_verifier_mock().unwrap();

        let header = HeaderBuilder::new()
            .algorithm(iana::Algorithm::ES256)
            .value(COSE_TYP_HEADER_LABEL, Value::Text(WRPRC_CWT_TYPE.to_owned()))
            .value(
                COSE_X5CHAIN_HEADER_LABEL,
                Value::Array(vec![
                    Value::Bytes(key_pair.certificate().to_vec()),
                    Value::Bytes(ca.certificate().to_vec()),
                ]),
            )
            .build();
        let parsed = UnverifiedWrprcCose::<ToyMessage>::from_cose(sign_with_header(header, &key_pair).await).unwrap();

        let (header, payload) = parsed
            .verify_against_trust_anchors(&ca.to_trust_anchors(), &TimeGenerator, None)
            .unwrap();

        assert_eq!(payload, ToyMessage::default());
        assert_eq!(header.x5chain().len().get(), 2);
    }

    #[tokio::test]
    async fn verify_wrprc_cwt_rejects_trust_anchor_as_leaf() {
        let ca = Ca::generate_wrpac_mock_ca().unwrap();

        // Sign with the trust anchor itself, so that it is the leaf certificate.
        let key_pair = KeyPair::new_from_signing_key(
            ca.to_signing_key().unwrap(),
            BorrowingCertificate::from_certificate_der(ca.certificate().to_owned()).unwrap(),
        )
        .unwrap();
        let header = valid_wrprc_protected_header(&key_pair, None);
        let parsed = UnverifiedWrprcCose::<ToyMessage>::from_cose(sign_with_header(header, &key_pair).await).unwrap();

        let result = parsed.verify_against_trust_anchors(&ca.to_trust_anchors(), &TimeGenerator, None);

        assert_matches!(
            result,
            Err(CoseError::CertificateVerify(
                CertificateVerifyError::EndEntityIsTrustAnchor
            ))
        );
    }

    #[tokio::test]
    async fn wrprc_cwt_claims_and_iat_are_optional_when_parsing() {
        let ca = Ca::generate_wrpac_mock_ca().unwrap();
        let key_pair = ca.generate_wrpac_verifier_mock().unwrap();
        let cose = sign_with_header(valid_wrprc_protected_header(&key_pair, None), &key_pair).await;
        let cwt = UnverifiedWrprcCose::<ToyMessage>::from_cose(cose).unwrap();

        let (header, payload) = cwt
            .verify_against_trust_anchors(&ca.to_trust_anchors(), &TimeGenerator, None)
            .unwrap();

        assert_eq!(header.header().issued_at(), None);
        assert_eq!(payload, ToyMessage::default());

        let claims_without_iat = ClaimsSet::default().to_cbor_value().unwrap();
        let cose = sign_with_header(
            valid_wrprc_protected_header(&key_pair, Some(claims_without_iat)),
            &key_pair,
        )
        .await;
        let cwt = UnverifiedWrprcCose::<ToyMessage>::from_cose(cose).unwrap();
        assert_eq!(cwt.dangerous_protected_header().header().issued_at(), None);
    }

    #[tokio::test]
    async fn wrprc_cwt_claims_besides_iat_are_ignored() {
        let ca = Ca::generate_wrpac_mock_ca().unwrap();
        let key_pair = ca.generate_wrpac_verifier_mock().unwrap();
        let claims = ClaimsSet {
            issuer: Some("issuer".to_owned()),
            issued_at: Some(Timestamp::WholeSeconds(1_700_000_000)),
            ..Default::default()
        }
        .to_cbor_value()
        .unwrap();

        let cwt = UnverifiedWrprcCose::<ToyMessage>::from_cose(
            sign_with_header(valid_wrprc_protected_header(&key_pair, Some(claims)), &key_pair).await,
        )
        .unwrap();

        assert_eq!(
            cwt.dangerous_protected_header().header().issued_at(),
            Some(&Timestamp::WholeSeconds(1_700_000_000))
        );
    }

    #[tokio::test]
    async fn required_headers_are_rejected_when_missing_or_incorrect() {
        let ca = Ca::generate_wrpac_mock_ca().unwrap();
        let key_pair = ca.generate_wrpac_verifier_mock().unwrap();

        let missing_algorithm = HeaderBuilder::new()
            .value(COSE_TYP_HEADER_LABEL, Value::Text(WRPRC_CWT_TYPE.to_owned()))
            .value(COSE_X5CHAIN_HEADER_LABEL, Value::Bytes(key_pair.certificate().to_vec()))
            .build();
        assert_matches!(
            UnverifiedWrprcCose::<ToyMessage>::from_cose(sign_with_header(missing_algorithm, &key_pair).await),
            Err(WrprcCwtError::Cose(CoseError::MissingAlgorithm))
        );

        let unsupported_algorithm = HeaderBuilder::new()
            .algorithm(iana::Algorithm::ES512)
            .value(COSE_TYP_HEADER_LABEL, Value::Text(WRPRC_CWT_TYPE.to_owned()))
            .value(COSE_X5CHAIN_HEADER_LABEL, Value::Bytes(key_pair.certificate().to_vec()))
            .build();
        assert_matches!(
            UnverifiedWrprcCose::<ToyMessage>::from_cose(sign_with_header(unsupported_algorithm, &key_pair).await),
            Err(WrprcCwtError::Cose(CoseError::UnsupportedAlgorithm(_)))
        );

        let missing_type = HeaderBuilder::new()
            .algorithm(iana::Algorithm::ES256)
            .content_type("application/cwt".to_owned())
            .value(COSE_X5CHAIN_HEADER_LABEL, Value::Bytes(key_pair.certificate().to_vec()))
            .build();
        assert_matches!(
            UnverifiedWrprcCose::<ToyMessage>::from_cose(sign_with_header(missing_type, &key_pair).await),
            Err(WrprcCwtError::Cose(CoseError::UnexpectedTyp(WRPRC_CWT_TYPE, None)))
        );

        let incorrect_type = HeaderBuilder::new()
            .algorithm(iana::Algorithm::ES256)
            .value(COSE_TYP_HEADER_LABEL, Value::Text("application/cwt".to_owned()))
            .value(COSE_X5CHAIN_HEADER_LABEL, Value::Bytes(key_pair.certificate().to_vec()))
            .build();
        assert_matches!(
            UnverifiedWrprcCose::<ToyMessage>::from_cose(sign_with_header(incorrect_type, &key_pair).await),
            Err(WrprcCwtError::Cose(CoseError::UnexpectedTyp(WRPRC_CWT_TYPE, Some(_))))
        );

        let missing_x5chain = HeaderBuilder::new()
            .algorithm(iana::Algorithm::ES256)
            .value(COSE_TYP_HEADER_LABEL, Value::Text(WRPRC_CWT_TYPE.to_owned()))
            .build();
        assert_matches!(
            UnverifiedWrprcCose::<ToyMessage>::from_cose(sign_with_header(missing_x5chain, &key_pair).await),
            Err(WrprcCwtError::Cose(CoseError::MissingLabel(Label::Int(
                COSE_X5CHAIN_HEADER_LABEL
            ))))
        );

        let empty_x5chain = HeaderBuilder::new()
            .algorithm(iana::Algorithm::ES256)
            .value(COSE_TYP_HEADER_LABEL, Value::Text(WRPRC_CWT_TYPE.to_owned()))
            .value(COSE_X5CHAIN_HEADER_LABEL, Value::Array(Vec::new()))
            .build();
        assert_matches!(
            UnverifiedWrprcCose::<ToyMessage>::from_cose(sign_with_header(empty_x5chain, &key_pair).await),
            Err(WrprcCwtError::Cose(CoseError::EmptyCertificateChain))
        );

        let single_certificate_array = HeaderBuilder::new()
            .algorithm(iana::Algorithm::ES256)
            .value(COSE_TYP_HEADER_LABEL, Value::Text(WRPRC_CWT_TYPE.to_owned()))
            .value(
                COSE_X5CHAIN_HEADER_LABEL,
                Value::Array(vec![Value::Bytes(key_pair.certificate().to_vec())]),
            )
            .build();
        let cwt =
            UnverifiedWrprcCose::<ToyMessage>::from_cose(sign_with_header(single_certificate_array, &key_pair).await)
                .unwrap();
        assert_eq!(
            cwt.dangerous_protected_header().x5chain().first(),
            key_pair.certificate()
        );

        let protected = valid_wrprc_protected_header(&key_pair, None);
        let unprotected = HeaderBuilder::new()
            .value(COSE_TYP_HEADER_LABEL, Value::Text(WRPRC_CWT_TYPE.to_owned()))
            .build();
        let cose = unsigned_with_headers(protected, unprotected);
        assert_matches!(
            UnverifiedWrprcCose::<ToyMessage>::from_cose(cose),
            Err(WrprcCwtError::Cose(CoseError::UnprotectedHeaderParameter(Label::Int(
                COSE_TYP_HEADER_LABEL
            ))))
        );
    }

    #[tokio::test]
    async fn critical_headers_are_protected_and_understood() {
        let ca = Ca::generate_wrpac_mock_ca().unwrap();
        let key_pair = ca.generate_wrpac_verifier_mock().unwrap();

        let mut supported = valid_wrprc_protected_header(&key_pair, None);
        supported
            .crit
            .push(RegisteredLabelWithPrivate::Assigned(iana::HeaderParameter::Alg));
        UnverifiedWrprcCose::<ToyMessage>::from_cose(sign_with_header(supported, &key_pair).await).unwrap();

        // RFC 9052, section 3.1: a critical header parameter has to be processed, which holds for all of these.
        let claims = ClaimsSet::default().to_cbor_value().unwrap();
        let mut processed = valid_wrprc_protected_header(&key_pair, Some(claims));
        processed.crit.extend(
            [
                iana::HeaderParameter::Alg,
                iana::HeaderParameter::CwtClaims,
                iana::HeaderParameter::ObjectContentType,
                iana::HeaderParameter::X5Chain,
            ]
            .map(RegisteredLabelWithPrivate::Assigned),
        );
        UnverifiedWrprcCose::<ToyMessage>::from_cose(sign_with_header(processed, &key_pair).await).unwrap();

        let mut unsupported = valid_wrprc_protected_header(&key_pair, None);
        unsupported.key_id = vec![1];
        unsupported
            .crit
            .push(RegisteredLabelWithPrivate::Assigned(iana::HeaderParameter::Kid));
        assert_matches!(
            UnverifiedWrprcCose::<ToyMessage>::from_cose(sign_with_header(unsupported, &key_pair).await),
            Err(WrprcCwtError::Cose(CoseError::UnsupportedCriticalHeader(
                RegisteredLabelWithPrivate::Assigned(iana::HeaderParameter::Kid)
            )))
        );

        let protected = valid_wrprc_protected_header(&key_pair, None);
        let unprotected = HeaderBuilder::new().add_critical(iana::HeaderParameter::Alg).build();
        let cose = unsigned_with_headers(protected, unprotected);
        assert_matches!(
            UnverifiedWrprcCose::<ToyMessage>::from_cose(cose),
            Err(WrprcCwtError::Cose(CoseError::UnprotectedHeaderParameter(label)))
                if label == Label::Int(iana::HeaderParameter::Crit.to_i64())
        );
    }

    /// RFC 9052, section 3.1: it is a fatal error if `crit` lists a header parameter that is not present in the
    /// protected header.
    #[tokio::test]
    async fn critical_cwt_claims_that_are_absent_are_rejected() {
        let ca = Ca::generate_wrpac_mock_ca().unwrap();
        let key_pair = ca.generate_wrpac_verifier_mock().unwrap();

        let mut header = valid_wrprc_protected_header(&key_pair, None);
        header
            .crit
            .push(RegisteredLabelWithPrivate::Assigned(iana::HeaderParameter::CwtClaims));

        assert_matches!(
            UnverifiedWrprcCose::<ToyMessage>::from_cose(sign_with_header(header, &key_pair).await),
            Err(WrprcCwtError::Cose(CoseError::UnsupportedCriticalHeader(
                RegisteredLabelWithPrivate::Assigned(iana::HeaderParameter::CwtClaims)
            )))
        );
    }

    #[test]
    fn malformed_cose_sign1_is_rejected() {
        let not_an_array = cbor_serialize(&Value::Map(Vec::new())).unwrap();
        assert_matches!(
            UnverifiedWrprcCwt::<ToyMessage>::from_slice(&not_an_array),
            Err(WrprcCwtError::CoseSerialization(_))
        );

        let protected_header_not_bytes = cbor_serialize(&Value::Array(vec![
            Value::Map(Vec::new()),
            Value::Map(Vec::new()),
            Value::Bytes(Vec::new()),
            Value::Bytes(vec![0; 64]),
        ]))
        .unwrap();
        assert_matches!(
            UnverifiedWrprcCwt::<ToyMessage>::from_slice(&protected_header_not_bytes),
            Err(WrprcCwtError::CoseSerialization(_))
        );
    }

    #[rstest]
    #[case::cwt_tag_without_cose_tag(&[CborTag::Cwt], CwtTagError::MissingCoseTag(CborTag::CoseSign1 as u64))]
    #[case::cwt_tag_around_other_cose_tag(
        &[CborTag::Cwt, CborTag::CoseMac0],
        CwtTagError::MissingCoseTag(CborTag::CoseSign1 as u64)
    )]
    #[case::other_cose_tag(&[CborTag::CoseMac0], CwtTagError::UnexpectedTag(CborTag::CoseMac0 as u64))]
    #[case::other_cose_tag_inside_cose_sign1_tag(
        &[CborTag::CoseSign1, CborTag::CoseMac0],
        CwtTagError::UnexpectedTag(CborTag::CoseMac0 as u64)
    )]
    #[case::cose_sign1_tag_twice(
        &[CborTag::CoseSign1, CborTag::CoseSign1],
        CwtTagError::UnexpectedTag(CborTag::CoseSign1 as u64)
    )]
    fn wrprc_cwt_with_other_tags_is_rejected(#[case] tags: &[CborTag], #[case] expected: CwtTagError) {
        let tagged = tags
            .iter()
            .rev()
            .fold(Value::Array(Vec::new()), |value, tag| {
                Value::Tag(*tag as u64, Box::new(value))
            })
            .to_vec()
            .unwrap();

        let error = UnverifiedWrprcCwt::<ToyMessage>::from_slice(&tagged).unwrap_err();

        assert_matches!(error, WrprcCwtError::Tag(tag_error) if tag_error == expected);
    }

    #[tokio::test]
    async fn invalid_cwt_claims_are_rejected() {
        let ca = Ca::generate_wrpac_mock_ca().unwrap();
        let key_pair = ca.generate_wrpac_verifier_mock().unwrap();

        let claims_not_a_map = valid_wrprc_protected_header(&key_pair, Some(Value::Array(Vec::new())));
        assert_matches!(
            UnverifiedWrprcCose::<ToyMessage>::from_cose(sign_with_header(claims_not_a_map, &key_pair).await),
            Err(WrprcCwtError::Cose(CoseError::InvalidCwtClaims(_)))
        );

        let invalid_iat = Value::Map(vec![(Value::from(6), Value::Text("not a date".to_owned()))]);
        assert_matches!(
            UnverifiedWrprcCose::<ToyMessage>::from_cose(
                sign_with_header(valid_wrprc_protected_header(&key_pair, Some(invalid_iat)), &key_pair,).await
            ),
            Err(WrprcCwtError::Cose(CoseError::InvalidCwtClaims(_)))
        );

        let non_finite_iat = Value::Map(vec![(Value::from(6), Value::Float(f64::NAN))]);
        assert_matches!(
            UnverifiedWrprcCose::<ToyMessage>::from_cose(
                sign_with_header(valid_wrprc_protected_header(&key_pair, Some(non_finite_iat)), &key_pair,).await
            ),
            Err(WrprcCwtError::Cose(CoseError::InvalidIssuedAt))
        );
    }

    #[tokio::test]
    async fn duplicate_protected_header_and_claim_keys_are_rejected() {
        let duplicate_types = Value::Map(vec![
            (
                Value::from(COSE_TYP_HEADER_LABEL),
                Value::Text(WRPRC_CWT_TYPE.to_owned()),
            ),
            (
                Value::from(COSE_TYP_HEADER_LABEL),
                Value::Text(WRPRC_CWT_TYPE.to_owned()),
            ),
        ]);
        let protected = cbor_serialize(&duplicate_types).unwrap();
        let payload = cbor_serialize(&ToyMessage::default()).unwrap();
        let encoded = cbor_serialize(&Value::Array(vec![
            Value::Bytes(protected),
            Value::Map(Vec::new()),
            Value::Bytes(payload),
            Value::Bytes(vec![0; 64]),
        ]))
        .unwrap();
        assert_matches!(
            UnverifiedWrprcCwt::<ToyMessage>::from_slice(&encoded),
            Err(WrprcCwtError::CoseSerialization(coset::CoseError::DuplicateMapKey))
        );

        let ca = Ca::generate_wrpac_mock_ca().unwrap();
        let key_pair = ca.generate_wrpac_verifier_mock().unwrap();
        let duplicate_iat = Value::Map(vec![
            (Value::from(6), Value::from(1_700_000_000)),
            (Value::from(6), Value::from(1_700_000_001)),
        ]);
        assert_matches!(
            UnverifiedWrprcCose::<ToyMessage>::from_cose(
                sign_with_header(valid_wrprc_protected_header(&key_pair, Some(duplicate_iat)), &key_pair,).await
            ),
            Err(WrprcCwtError::Cose(CoseError::InvalidCwtClaims(
                coset::CoseError::DuplicateMapKey
            )))
        );
    }

    #[tokio::test]
    async fn tampered_payload_is_not_returned() {
        let ca = Ca::generate_wrpac_mock_ca().unwrap();
        let key_pair = ca.generate_wrpac_verifier_mock().unwrap();
        let mut cose = SignedWrprcCwt::sign_with_iat(&ToyMessage::default(), &key_pair, &MockTimeGenerator::default())
            .await
            .unwrap()
            .into_inner();
        cose.payload.as_mut().unwrap()[0] ^= 1;
        let cwt = UnverifiedWrprcCose::<ToyMessage>::from_cose(cose).unwrap();

        assert_matches!(
            cwt.verify_against_trust_anchors(&ca.to_trust_anchors(), &TimeGenerator, None,),
            Err(CoseError::Esp256SignatureVerificationFailed(_))
        );
    }

    #[test]
    fn errors_with_untrusted_header_values_are_personal_data() {
        for error in [
            WrprcCwtError::Cose(CoseError::UnprotectedHeaderParameter(Label::Text(
                "personal data".to_owned(),
            ))),
            WrprcCwtError::Cose(CoseError::UnsupportedAlgorithm(coset::Algorithm::Text(
                "personal data".to_owned(),
            ))),
        ] {
            assert_eq!(error.category(), Category::PersonalData);
        }
    }

    #[test]
    fn structural_errors_without_input_values_are_critical() {
        assert_eq!(
            WrprcCwtError::CoseSerialization(coset::CoseError::DuplicateMapKey).category(),
            Category::Critical
        );
        assert_eq!(
            WrprcCwtError::Tag(CwtTagError::UnexpectedTag(42)).category(),
            Category::Critical
        );
    }
}

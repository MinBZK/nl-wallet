//! Wallet Relying Party Registration Certificates (WRPRCs) encoded as CWTs.
//!
//! The types in this module implement the WRPRC CWT profile from ETSI TS 119 475; they are not generic CWT
//! containers.

use chrono::DateTime;
use chrono::Utc;
use ciborium::value::Value;
use coset::AsCborValue;
use coset::CborSerializable;
use coset::CoseSign1;
use coset::Header;
use coset::HeaderBuilder;
use coset::Label;
use coset::cwt::ClaimsSet;
use coset::cwt::Timestamp;
use coset::iana;
use coset::iana::CborTag;
use crypto::keys::EcdsaKey;
use crypto::server_keys::KeyPair;
use crypto::trust_anchor::TrustAnchors;
use crypto::x509::CertificateExtendedKeyUsage;
use error_category::ErrorCategory;
use serde::Deserialize;
use serde::Deserializer;
use serde::Serialize;
use serde::de::DeserializeOwned;
use utils::generator::Generator;

use crate::COSE_X5CHAIN_HEADER_LABEL;
use crate::Cose;
use crate::CoseError;
use crate::CoseTyp;
use crate::HeaderWithTyp;
use crate::HeaderWithX5chain;
use crate::SignedCose;
use crate::UnverifiedCose;
use crate::header::UnparsedHeader;
use crate::header::remove_critical;
use crate::serialization::cbor_deserialize;

/// ETSI TS 119 475 type for a Wallet Relying Party Registration Certificate encoded as a CWT.
pub const WRPRC_CWT_TYPE: &str = "rc-wrp+cwt";

/// CWT Claims COSE header parameter, registered by RFC 9597.
pub const CWT_CLAIMS_HEADER_LABEL: i64 = 15;

const COSE_ALGORITHM_HEADER_LABEL: i64 = 1;
const COSE_CRITICAL_HEADER_LABEL: i64 = 2;
/// COSE `typ` header parameter, registered by RFC 9596.
const COSE_TYPE_HEADER_LABEL: i64 = 16;

// Match jsonwebtoken's default tolerance for clock skew.
const EXPIRATION_LEEWAY_SECONDS: i64 = 60;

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

impl<T: CoseTyp> TryFrom<Header> for WrprcCwtInnerHeader<T> {
    type Error = CoseError;

    fn try_from(mut header: Header) -> Result<Self, Self::Error> {
        // The CWT Claims have to be well-formed as a whole, but only the claimed signing time is read from them.
        let issued_at = header
            .rest
            .iter()
            .position(|(label, _)| label == &Label::Int(CWT_CLAIMS_HEADER_LABEL))
            .map(|index| ClaimsSet::from_cbor_value(header.rest.remove(index).1))
            .transpose()
            .map_err(CoseError::InvalidCwtClaims)?
            .and_then(|claims| claims.issued_at);
        if matches!(issued_at, Some(Timestamp::FractionalSeconds(value)) if !value.is_finite()) {
            return Err(CoseError::InvalidIssuedAt);
        }
        remove_critical(&mut header, iana::HeaderParameter::CwtClaims);

        Ok(Self {
            header: header.try_into()?,
            issued_at,
        })
    }
}

#[derive(Debug, thiserror::Error, ErrorCategory)]
#[category(defer)]
pub enum WrprcCwtError {
    #[error("COSE error: {0}")]
    Cose(#[source] CoseError),

    #[error("could not decode or encode the COSE_Sign1 object: {0}")]
    #[category(critical)]
    CoseSerialization(#[source] coset::CoseError),

    #[error("invalid COSE_Sign1 structure: {0}")]
    #[category(critical)]
    InvalidCoseSign1(&'static str),

    #[error("unexpected CBOR tag for COSE_Sign1: {0}")]
    #[category(critical)]
    UnexpectedCborTag(u64),

    #[error("WRPRC CWT header parameter {0:?} must be protected")]
    #[category(pd)]
    UnprotectedHeaderParameter(Label),

    #[error("WRPRC CWT has expired")]
    #[category(critical)]
    Expired,
}

#[derive(Deserialize)]
struct ExpirationClaims {
    // An omitted expiry is allowed, but an explicit null is not.
    #[serde(default, deserialize_with = "deserialize_expiration")]
    exp: Option<i64>,
}

fn deserialize_expiration<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<i64>, D::Error> {
    i64::deserialize(deserializer).map(Some)
}

/// A parsed, but not yet authenticated, WRPRC encoded as a CWT.
///
/// Parsing validates the COSE structure and WRPRC CWT profile, but does not establish the authenticity of the header
/// or payload. Use [`UnverifiedWrprcCwt::into_verified_against_trust_anchors`] before consuming either as trusted
/// input.
#[derive(derive_more::Debug, PartialEq)]
pub struct UnverifiedWrprcCwt<T> {
    cose: UnverifiedCose<CoseSign1, T, UnparsedHeader, UnparsedHeader>,
    unverified_header: WrprcCwtHeader<T>,
}

impl<T> Clone for UnverifiedWrprcCwt<T> {
    fn clone(&self) -> Self {
        Self {
            cose: self.cose.clone(),
            unverified_header: self.unverified_header.clone(),
        }
    }
}

impl<T: CoseTyp> UnverifiedWrprcCwt<T> {
    /// Parse a `COSE_Sign1` object that is untagged, tagged as `COSE_Sign1`, or tagged as CWT around a tagged
    /// `COSE_Sign1`.
    pub fn from_slice(bytes: &[u8]) -> Result<Self, WrprcCwtError> {
        Self::try_from(parse_cose_sign1(bytes)?)
    }
}

impl<T> UnverifiedWrprcCwt<T> {
    pub fn to_vec(&self) -> Result<Vec<u8>, WrprcCwtError> {
        self.cose
            .as_ref()
            .clone()
            .to_vec()
            .map_err(WrprcCwtError::CoseSerialization)
    }
}

impl<T> UnverifiedWrprcCwt<T>
where
    T: DeserializeOwned,
{
    /// Parse the payload without verifying the signature. Only use for trusted, previously validated storage.
    pub fn dangerous_parse_unverified(&self) -> Result<T, WrprcCwtError> {
        self.cose.dangerous_parse_unverified().map_err(WrprcCwtError::Cose)
    }

    /// Verify the certificate path and COSE signature, then deserialize the authenticated payload.
    /// If payload `exp` is present, it must be an integer timestamp; expiry allows 60 seconds for clock skew.
    ///
    /// A `None` certificate usage still validates the certificate path, but does not require a profile-specific
    /// extended key usage.
    ///
    /// The trust anchor is allowed to be present in the `x5chain` header, as HAIP does not profile registration
    /// certificates.
    pub fn into_verified_against_trust_anchors(
        self,
        trust_anchors: &TrustAnchors,
        time: &impl Generator<DateTime<Utc>>,
        certificate_usage: Option<CertificateExtendedKeyUsage>,
    ) -> Result<VerifiedWrprcCwt<T>, WrprcCwtError> {
        let payload = self
            .cose
            .verify_with_x5chain(self.unverified_header.x5chain(), trust_anchors, time, certificate_usage)
            .map_err(WrprcCwtError::Cose)?;

        // Inspect the authenticated payload independently of T, as JWT verification does for registered claims.
        let claims: ExpirationClaims = cbor_deserialize(
            self.cose
                .as_ref()
                .payload
                .as_deref()
                .ok_or(WrprcCwtError::Cose(CoseError::MissingPayload))?,
        )
        .map_err(|error| WrprcCwtError::Cose(CoseError::Cbor(error)))?;
        if claims
            .exp
            .is_some_and(|expiration| expiration < time.generate().timestamp() - EXPIRATION_LEEWAY_SECONDS)
        {
            return Err(WrprcCwtError::Expired);
        }

        Ok(VerifiedWrprcCwt {
            unverified: self,
            payload,
        })
    }
}

/// A freshly signed WRPRC encoded as a CWT.
///
/// This type cannot be deserialized from untrusted input. Convert it into an [`UnverifiedWrprcCwt`] for transport or
/// trust anchor verification.
#[derive(Debug, PartialEq)]
pub struct SignedWrprcCwt<T>(UnverifiedWrprcCwt<T>);

impl<T> Clone for SignedWrprcCwt<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> SignedWrprcCwt<T> {
    pub fn to_vec(&self) -> Result<Vec<u8>, WrprcCwtError> {
        self.0.to_vec()
    }

    pub fn as_unverified(&self) -> &UnverifiedWrprcCwt<T> {
        &self.0
    }

    pub fn into_unverified(self) -> UnverifiedWrprcCwt<T> {
        self.0
    }
}

impl<T> From<SignedWrprcCwt<T>> for UnverifiedWrprcCwt<T> {
    fn from(value: SignedWrprcCwt<T>) -> Self {
        value.into_unverified()
    }
}

/// An authenticated WRPRC CWT together with its parsed header and payload.
#[derive(Debug, Clone, PartialEq)]
pub struct VerifiedWrprcCwt<T> {
    unverified: UnverifiedWrprcCwt<T>,
    payload: T,
}

impl<T> VerifiedWrprcCwt<T> {
    pub fn header(&self) -> &WrprcCwtHeader<T> {
        &self.unverified.unverified_header
    }

    pub fn payload(&self) -> &T {
        &self.payload
    }

    pub fn into_payload(self) -> T {
        self.payload
    }

    pub fn as_unverified(&self) -> &UnverifiedWrprcCwt<T> {
        &self.unverified
    }

    pub fn to_vec(&self) -> Result<Vec<u8>, WrprcCwtError> {
        self.unverified.to_vec()
    }
}

impl<T> From<VerifiedWrprcCwt<T>> for UnverifiedWrprcCwt<T> {
    fn from(value: VerifiedWrprcCwt<T>) -> Self {
        value.unverified
    }
}

impl<T> SignedWrprcCwt<T>
where
    T: Serialize + CoseTyp,
{
    /// Sign a WRPRC CWT using ES256, including the signing certificate and an `iat` claimed signing time in the
    /// protected CWT Claims header parameter.
    pub async fn sign_with_certificate<K: EcdsaKey>(
        payload: &T,
        key_pair: &KeyPair<K>,
        time: &impl Generator<DateTime<Utc>>,
    ) -> Result<Self, WrprcCwtError> {
        let claims = ClaimsSet {
            issued_at: Some(Timestamp::WholeSeconds(time.generate().timestamp())),
            ..Default::default()
        };

        let protected_header = HeaderBuilder::new()
            .algorithm(iana::Algorithm::ES256)
            .value(COSE_TYPE_HEADER_LABEL, Value::Text(T::TYP.to_owned()))
            .value(COSE_X5CHAIN_HEADER_LABEL, Value::Bytes(key_pair.certificate().to_vec()))
            .value(
                CWT_CLAIMS_HEADER_LABEL,
                claims.to_cbor_value().map_err(WrprcCwtError::CoseSerialization)?,
            )
            .build();

        let cose = SignedCose::sign_with_protected_header(payload, protected_header, Header::default(), key_pair)
            .await
            .map_err(WrprcCwtError::Cose)?
            .into_unverified();

        Ok(Self(UnverifiedWrprcCwt::try_from(cose)?))
    }
}

impl<T: CoseTyp> TryFrom<CoseSign1> for UnverifiedWrprcCwt<T> {
    type Error = WrprcCwtError;

    fn try_from(value: CoseSign1) -> Result<Self, Self::Error> {
        let Ok(cose) = UnverifiedCose::try_new(value);

        Self::try_from(cose)
    }
}

impl<T: CoseTyp> TryFrom<UnverifiedCose<CoseSign1, T, UnparsedHeader, UnparsedHeader>> for UnverifiedWrprcCwt<T> {
    type Error = WrprcCwtError;

    fn try_from(value: UnverifiedCose<CoseSign1, T, UnparsedHeader, UnparsedHeader>) -> Result<Self, Self::Error> {
        let unverified_header = validate_wrprc_header(&value)?;
        Ok(Self {
            cose: value,
            unverified_header,
        })
    }
}

fn validate_wrprc_header<T: CoseTyp>(
    cose: &UnverifiedCose<CoseSign1, T, UnparsedHeader, UnparsedHeader>,
) -> Result<WrprcCwtHeader<T>, WrprcCwtError> {
    if cose.as_ref().payload.is_none() {
        return Err(WrprcCwtError::Cose(CoseError::MissingPayload));
    }

    let protected = cose.protected_header();
    let unprotected = &cose.as_ref().unprotected;

    for label in [
        Label::Int(COSE_ALGORITHM_HEADER_LABEL),
        Label::Int(COSE_CRITICAL_HEADER_LABEL),
        Label::Int(COSE_TYPE_HEADER_LABEL),
        Label::Int(CWT_CLAIMS_HEADER_LABEL),
        Label::Int(COSE_X5CHAIN_HEADER_LABEL),
    ] {
        if header_contains_label(unprotected, &label) {
            return Err(WrprcCwtError::UnprotectedHeaderParameter(label));
        }
    }

    // Check algorithm here (is checked again when verifying)
    cose.as_ref().validate_algorithm().map_err(WrprcCwtError::Cose)?;

    WrprcCwtHeader::try_from(protected.clone()).map_err(WrprcCwtError::Cose)
}

fn header_contains_label(header: &Header, label: &Label) -> bool {
    match label {
        Label::Int(COSE_ALGORITHM_HEADER_LABEL) => header.alg.is_some(),
        Label::Int(COSE_CRITICAL_HEADER_LABEL) => !header.crit.is_empty(),
        _ => header.rest.iter().any(|(candidate, _)| candidate == label),
    }
}

fn parse_cose_sign1(bytes: &[u8]) -> Result<CoseSign1, WrprcCwtError> {
    let value = Value::from_slice(bytes).map_err(WrprcCwtError::CoseSerialization)?;
    let value = match value {
        Value::Tag(tag, value) if tag == CborTag::Cwt as u64 => match *value {
            Value::Tag(tag, value) if tag == CborTag::CoseSign1 as u64 => *value,
            Value::Tag(tag, _) => return Err(WrprcCwtError::UnexpectedCborTag(tag)),
            _ => {
                return Err(WrprcCwtError::InvalidCoseSign1(
                    "CWT tag must be followed by a COSE_Sign1 tag",
                ));
            }
        },
        Value::Tag(tag, value) if tag == CborTag::CoseSign1 as u64 => *value,
        Value::Tag(tag, _) => return Err(WrprcCwtError::UnexpectedCborTag(tag)),
        value => value,
    };

    CoseSign1::from_cbor_value(value).map_err(WrprcCwtError::CoseSerialization)
}

#[cfg(test)]
mod tests {
    use std::assert_matches;

    use chrono::TimeZone;
    use coset::RegisteredLabelWithPrivate;
    use crypto::server_keys::generate::Ca;
    use crypto::x509::BorrowingCertificate;
    use crypto::x509::CertificateVerifyError;
    use error_category::Category;
    use rstest::rstest;
    use serde::Deserialize;
    use utils::generator::TimeGenerator;
    use utils::generator::mock::MockTimeGenerator;

    use super::*;
    use crate::serialization::cbor_serialize;

    #[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
    struct ToyMessage {
        message: String,
    }

    impl CoseTyp for ToyMessage {
        const TYP: &'static str = WRPRC_CWT_TYPE;
    }

    /// A payload of arbitrary claims, for the tests that vary the `exp` claim.
    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    #[serde(transparent)]
    struct ToyClaims(Value);

    impl CoseTyp for ToyClaims {
        const TYP: &'static str = WRPRC_CWT_TYPE;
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
            .value(COSE_TYPE_HEADER_LABEL, Value::Text(WRPRC_CWT_TYPE.to_owned()))
            .value(COSE_X5CHAIN_HEADER_LABEL, Value::Bytes(key_pair.certificate().to_vec()));

        if let Some(claims) = claims {
            builder = builder.value(CWT_CLAIMS_HEADER_LABEL, claims);
        }

        builder.build()
    }

    async fn sign_with_header(
        header: Header,
        key_pair: &KeyPair,
    ) -> UnverifiedCose<CoseSign1, ToyMessage, UnparsedHeader, UnparsedHeader> {
        SignedCose::sign_with_protected_header(&ToyMessage::default(), header, Header::default(), key_pair)
            .await
            .unwrap()
            .into_unverified()
    }

    #[tokio::test]
    async fn sign_parse_and_verify_wrprc_cwt() {
        let ca = Ca::generate_wrpac_mock_ca().unwrap();
        let key_pair = ca.generate_wrpac_verifier_mock().unwrap();
        let issued_at = Utc.timestamp_opt(1_700_000_000, 0).unwrap();
        let signed = SignedWrprcCwt::sign_with_certificate(
            &ToyMessage::default(),
            &key_pair,
            &MockTimeGenerator::new(issued_at),
        )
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
        let verified = parsed
            .into_verified_against_trust_anchors(&ca.to_trust_anchors(), &TimeGenerator, None)
            .unwrap();

        assert_eq!(verified.payload(), &ToyMessage::default());
        assert_eq!(
            verified.header().header().issued_at(),
            Some(&Timestamp::WholeSeconds(issued_at.timestamp()))
        );
        assert_eq!(verified.header().x5chain().first(), key_pair.certificate());
    }

    #[rstest]
    #[case::without_expiry(None, false)]
    #[case::before_expiry(Some(1), false)]
    #[case::at_expiry(Some(0), false)]
    #[case::one_second_after_expiry(Some(-1), false)]
    #[case::just_inside_leeway(Some(-59), false)]
    #[case::at_leeway_boundary(Some(-60), false)]
    #[case::just_outside_leeway(Some(-61), true)]
    #[case::well_outside_leeway(Some(-120), true)]
    #[tokio::test]
    async fn verify_wrprc_cwt_checks_payload_expiry(#[case] seconds: Option<i64>, #[case] expired: bool) {
        let ca = Ca::generate_wrpac_mock_ca().unwrap();
        let key_pair = ca.generate_wrpac_verifier_mock().unwrap();
        let now = Utc.timestamp_opt(1_700_000_000, 0).unwrap();
        let time = MockTimeGenerator::new(now);

        let payload = ToyClaims(Value::Map(
            seconds
                .map(|seconds| (Value::Text("exp".to_owned()), Value::from(now.timestamp() + seconds)))
                .into_iter()
                .collect(),
        ));
        let signed = SignedWrprcCwt::sign_with_certificate(&payload, &key_pair, &time)
            .await
            .unwrap();

        let result = signed
            .into_unverified()
            .into_verified_against_trust_anchors(&ca.to_trust_anchors(), &time, None);

        if expired {
            assert!(matches!(result, Err(WrprcCwtError::Expired)));
        } else {
            assert_eq!(result.unwrap().into_payload(), payload);
        }
    }

    #[tokio::test]
    async fn verify_wrprc_cwt_rejects_malformed_payload_expiry() {
        let ca = Ca::generate_wrpac_mock_ca().unwrap();
        let key_pair = ca.generate_wrpac_verifier_mock().unwrap();

        for exp in [Value::Null, Value::Text("1700000000".to_owned()), Value::Float(1.5)] {
            let payload = ToyClaims(Value::Map(vec![(Value::Text("exp".to_owned()), exp)]));
            let signed = SignedWrprcCwt::sign_with_certificate(&payload, &key_pair, &TimeGenerator)
                .await
                .unwrap();

            let result = signed.into_unverified().into_verified_against_trust_anchors(
                &ca.to_trust_anchors(),
                &TimeGenerator,
                None,
            );

            assert!(matches!(result, Err(WrprcCwtError::Cose(CoseError::Cbor(_)))));
        }
    }

    #[tokio::test]
    async fn verify_wrprc_cwt_with_trust_anchor_in_x5chain() {
        let ca = Ca::generate_wrpac_mock_ca().unwrap();
        let key_pair = ca.generate_wrpac_verifier_mock().unwrap();

        let header = HeaderBuilder::new()
            .algorithm(iana::Algorithm::ES256)
            .value(COSE_TYPE_HEADER_LABEL, Value::Text(WRPRC_CWT_TYPE.to_owned()))
            .value(
                COSE_X5CHAIN_HEADER_LABEL,
                Value::Array(vec![
                    Value::Bytes(key_pair.certificate().to_vec()),
                    Value::Bytes(ca.certificate().to_vec()),
                ]),
            )
            .build();
        let parsed = UnverifiedWrprcCwt::<ToyMessage>::try_from(sign_with_header(header, &key_pair).await).unwrap();

        let verified = parsed
            .into_verified_against_trust_anchors(&ca.to_trust_anchors(), &TimeGenerator, None)
            .unwrap();

        assert_eq!(verified.payload(), &ToyMessage::default());
        assert_eq!(verified.header().x5chain().len().get(), 2);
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
        let parsed = UnverifiedWrprcCwt::<ToyMessage>::try_from(sign_with_header(header, &key_pair).await).unwrap();

        let result = parsed.into_verified_against_trust_anchors(&ca.to_trust_anchors(), &TimeGenerator, None);

        assert_matches!(
            result,
            Err(WrprcCwtError::Cose(CoseError::CertificateVerify(
                CertificateVerifyError::EndEntityIsTrustAnchor
            )))
        );
    }

    #[tokio::test]
    async fn wrprc_cwt_claims_and_iat_are_optional_when_parsing() {
        let ca = Ca::generate_wrpac_mock_ca().unwrap();
        let key_pair = ca.generate_wrpac_verifier_mock().unwrap();
        let cose = sign_with_header(valid_wrprc_protected_header(&key_pair, None), &key_pair).await;
        let cwt = UnverifiedWrprcCwt::<ToyMessage>::try_from(cose).unwrap();

        let verified = cwt
            .into_verified_against_trust_anchors(&ca.to_trust_anchors(), &TimeGenerator, None)
            .unwrap();

        assert_eq!(verified.header().header().issued_at(), None);
        assert_eq!(verified.payload(), &ToyMessage::default());

        let claims_without_iat = ClaimsSet::default().to_cbor_value().unwrap();
        let cose = sign_with_header(
            valid_wrprc_protected_header(&key_pair, Some(claims_without_iat)),
            &key_pair,
        )
        .await;
        let cwt = UnverifiedWrprcCwt::try_from(cose).unwrap();
        assert_eq!(cwt.unverified_header.header().issued_at(), None);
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

        let cwt = UnverifiedWrprcCwt::try_from(
            sign_with_header(valid_wrprc_protected_header(&key_pair, Some(claims)), &key_pair).await,
        )
        .unwrap();

        assert_eq!(
            cwt.unverified_header.header().issued_at(),
            Some(&Timestamp::WholeSeconds(1_700_000_000))
        );
    }

    #[tokio::test]
    async fn required_headers_are_rejected_when_missing_or_incorrect() {
        let ca = Ca::generate_wrpac_mock_ca().unwrap();
        let key_pair = ca.generate_wrpac_verifier_mock().unwrap();

        let missing_algorithm = HeaderBuilder::new()
            .value(COSE_TYPE_HEADER_LABEL, Value::Text(WRPRC_CWT_TYPE.to_owned()))
            .value(COSE_X5CHAIN_HEADER_LABEL, Value::Bytes(key_pair.certificate().to_vec()))
            .build();
        assert_matches!(
            UnverifiedWrprcCwt::try_from(sign_with_header(missing_algorithm, &key_pair).await),
            Err(WrprcCwtError::Cose(CoseError::MissingAlgorithm))
        );

        let unsupported_algorithm = HeaderBuilder::new()
            .algorithm(iana::Algorithm::ES512)
            .value(COSE_TYPE_HEADER_LABEL, Value::Text(WRPRC_CWT_TYPE.to_owned()))
            .value(COSE_X5CHAIN_HEADER_LABEL, Value::Bytes(key_pair.certificate().to_vec()))
            .build();
        assert_matches!(
            UnverifiedWrprcCwt::try_from(sign_with_header(unsupported_algorithm, &key_pair).await),
            Err(WrprcCwtError::Cose(CoseError::UnsupportedAlgorithm(_)))
        );

        let missing_type = HeaderBuilder::new()
            .algorithm(iana::Algorithm::ES256)
            .content_type("application/cwt".to_owned())
            .value(COSE_X5CHAIN_HEADER_LABEL, Value::Bytes(key_pair.certificate().to_vec()))
            .build();
        assert_matches!(
            UnverifiedWrprcCwt::try_from(sign_with_header(missing_type, &key_pair).await),
            Err(WrprcCwtError::Cose(CoseError::UnexpectedTyp(WRPRC_CWT_TYPE, None)))
        );

        let incorrect_type = HeaderBuilder::new()
            .algorithm(iana::Algorithm::ES256)
            .value(COSE_TYPE_HEADER_LABEL, Value::Text("application/cwt".to_owned()))
            .value(COSE_X5CHAIN_HEADER_LABEL, Value::Bytes(key_pair.certificate().to_vec()))
            .build();
        assert_matches!(
            UnverifiedWrprcCwt::try_from(sign_with_header(incorrect_type, &key_pair).await),
            Err(WrprcCwtError::Cose(CoseError::UnexpectedTyp(WRPRC_CWT_TYPE, Some(_))))
        );

        let missing_x5chain = HeaderBuilder::new()
            .algorithm(iana::Algorithm::ES256)
            .value(COSE_TYPE_HEADER_LABEL, Value::Text(WRPRC_CWT_TYPE.to_owned()))
            .build();
        assert_matches!(
            UnverifiedWrprcCwt::try_from(sign_with_header(missing_x5chain, &key_pair).await),
            Err(WrprcCwtError::Cose(CoseError::MissingLabel(Label::Int(
                COSE_X5CHAIN_HEADER_LABEL
            ))))
        );

        let empty_x5chain = HeaderBuilder::new()
            .algorithm(iana::Algorithm::ES256)
            .value(COSE_TYPE_HEADER_LABEL, Value::Text(WRPRC_CWT_TYPE.to_owned()))
            .value(COSE_X5CHAIN_HEADER_LABEL, Value::Array(Vec::new()))
            .build();
        assert_matches!(
            UnverifiedWrprcCwt::try_from(sign_with_header(empty_x5chain, &key_pair).await),
            Err(WrprcCwtError::Cose(CoseError::EmptyCertificateChain))
        );

        let single_certificate_array = HeaderBuilder::new()
            .algorithm(iana::Algorithm::ES256)
            .value(COSE_TYPE_HEADER_LABEL, Value::Text(WRPRC_CWT_TYPE.to_owned()))
            .value(
                COSE_X5CHAIN_HEADER_LABEL,
                Value::Array(vec![Value::Bytes(key_pair.certificate().to_vec())]),
            )
            .build();
        let cwt = UnverifiedWrprcCwt::try_from(sign_with_header(single_certificate_array, &key_pair).await).unwrap();
        assert_eq!(cwt.unverified_header.x5chain().first(), key_pair.certificate());

        let protected = valid_wrprc_protected_header(&key_pair, None);
        let unprotected = HeaderBuilder::new()
            .value(COSE_TYPE_HEADER_LABEL, Value::Text(WRPRC_CWT_TYPE.to_owned()))
            .build();
        let cose = SignedCose::sign_with_protected_header(&ToyMessage::default(), protected, unprotected, &key_pair)
            .await
            .unwrap()
            .into_unverified();
        assert_matches!(
            UnverifiedWrprcCwt::try_from(cose),
            Err(WrprcCwtError::UnprotectedHeaderParameter(Label::Int(
                COSE_TYPE_HEADER_LABEL
            )))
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
        let cose = sign_with_header(supported, &key_pair).await;
        UnverifiedWrprcCwt::try_from(cose.clone()).unwrap();
        UnverifiedWrprcCwt::<ToyMessage>::try_from(cose.into_inner())
            .expect("a critical algorithm should also be accepted when parsing a raw COSE message");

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
        UnverifiedWrprcCwt::try_from(sign_with_header(processed, &key_pair).await).unwrap();

        let mut unsupported = valid_wrprc_protected_header(&key_pair, None);
        unsupported.key_id = vec![1];
        unsupported
            .crit
            .push(RegisteredLabelWithPrivate::Assigned(iana::HeaderParameter::Kid));
        assert_matches!(
            UnverifiedWrprcCwt::try_from(sign_with_header(unsupported, &key_pair).await),
            Err(WrprcCwtError::Cose(CoseError::UnsupportedCriticalHeader(
                RegisteredLabelWithPrivate::Assigned(iana::HeaderParameter::Kid)
            )))
        );

        let protected = valid_wrprc_protected_header(&key_pair, None);
        let unprotected = HeaderBuilder::new().add_critical(iana::HeaderParameter::Alg).build();
        let cose = SignedCose::sign_with_protected_header(&ToyMessage::default(), protected, unprotected, &key_pair)
            .await
            .unwrap()
            .into_unverified();
        assert_matches!(
            UnverifiedWrprcCwt::try_from(cose),
            Err(WrprcCwtError::UnprotectedHeaderParameter(Label::Int(
                COSE_CRITICAL_HEADER_LABEL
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

        let cwt_tag_without_cose_tag = Value::Tag(
            CborTag::Cwt as u64,
            Box::new(Value::Array(vec![
                Value::Bytes(Vec::new()),
                Value::Map(Vec::new()),
                Value::Bytes(Vec::new()),
                Value::Bytes(vec![0; 64]),
            ])),
        )
        .to_vec()
        .unwrap();
        assert_matches!(
            UnverifiedWrprcCwt::<ToyMessage>::from_slice(&cwt_tag_without_cose_tag),
            Err(WrprcCwtError::InvalidCoseSign1(_))
        );
    }

    #[tokio::test]
    async fn invalid_cwt_claims_are_rejected() {
        let ca = Ca::generate_wrpac_mock_ca().unwrap();
        let key_pair = ca.generate_wrpac_verifier_mock().unwrap();

        let claims_not_a_map = valid_wrprc_protected_header(&key_pair, Some(Value::Array(Vec::new())));
        assert_matches!(
            UnverifiedWrprcCwt::try_from(sign_with_header(claims_not_a_map, &key_pair).await),
            Err(WrprcCwtError::Cose(CoseError::InvalidCwtClaims(_)))
        );

        let invalid_iat = Value::Map(vec![(Value::from(6), Value::Text("not a date".to_owned()))]);
        assert_matches!(
            UnverifiedWrprcCwt::try_from(
                sign_with_header(valid_wrprc_protected_header(&key_pair, Some(invalid_iat)), &key_pair,).await
            ),
            Err(WrprcCwtError::Cose(CoseError::InvalidCwtClaims(_)))
        );

        let non_finite_iat = Value::Map(vec![(Value::from(6), Value::Float(f64::NAN))]);
        assert_matches!(
            UnverifiedWrprcCwt::try_from(
                sign_with_header(valid_wrprc_protected_header(&key_pair, Some(non_finite_iat)), &key_pair,).await
            ),
            Err(WrprcCwtError::Cose(CoseError::InvalidIssuedAt))
        );
    }

    #[tokio::test]
    async fn duplicate_protected_header_and_claim_keys_are_rejected() {
        let duplicate_types = Value::Map(vec![
            (
                Value::from(COSE_TYPE_HEADER_LABEL),
                Value::Text(WRPRC_CWT_TYPE.to_owned()),
            ),
            (
                Value::from(COSE_TYPE_HEADER_LABEL),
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
            UnverifiedWrprcCwt::try_from(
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
        let mut cose =
            SignedWrprcCwt::sign_with_certificate(&ToyMessage::default(), &key_pair, &MockTimeGenerator::default())
                .await
                .unwrap()
                .into_unverified()
                .cose
                .into_inner();
        cose.payload.as_mut().unwrap()[0] ^= 1;
        let cwt = UnverifiedWrprcCwt::<ToyMessage>::try_from(cose).unwrap();

        assert_matches!(
            cwt.into_verified_against_trust_anchors(&ca.to_trust_anchors(), &TimeGenerator, None,),
            Err(WrprcCwtError::Cose(CoseError::Esp256SignatureVerificationFailed(_)))
        );
    }

    #[test]
    fn errors_with_untrusted_header_values_are_personal_data() {
        for error in [
            WrprcCwtError::UnprotectedHeaderParameter(Label::Text("personal data".to_owned())),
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
            WrprcCwtError::InvalidCoseSign1("invalid structure").category(),
            Category::Critical
        );
        assert_eq!(WrprcCwtError::UnexpectedCborTag(42).category(), Category::Critical);
    }
}

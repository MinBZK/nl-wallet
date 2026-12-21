use std::time::Duration;

use chrono::DateTime;
use chrono::Utc;
use chrono::serde::ts_seconds;
use chrono::serde::ts_seconds_option;
use ciborium::tag::Required;
use cose::CborError;
use cose::CborIndexedFields;
use cose::CborIntMap;
use cose::CoapContentFormat;
use cose::CoseError;
use cose::CoseTyp;
use cose::HeaderWithTyp;
use cose::HeaderWithX5chain;
use cose::SignedCose;
use cose::TaggedCoseSign1;
use cose::Validity;
use cose::cbor_deserialize;
use crypto::keys::EcdsaKey;
use crypto::server_keys::KeyPair;
use mdoc_derive::CborIndexedFields;
use serde::Deserialize;
use serde::Serialize;
use serde_with::DurationSeconds;
use serde_with::serde_as;
use url::Url;

use crate::status_list::CborPackedStatusList;
use crate::status_list::PackedStatusList;
use crate::status_list_token::StatusListTokenClaims;

/// COSE `typ` header parameter value (RFC 9596) for a Status List Token in CWT format.
///
/// <https://www.ietf.org/archive/id/draft-ietf-oauth-status-list-21.html#section-5.2>
pub static TOKEN_STATUS_LIST_CWT_TYP: &str = "application/statuslist+cwt";

/// CoAP Content-Format ID of `application/statuslist+cwt`, which the COSE `typ` header parameter may hold instead.
///
/// <https://www.ietf.org/archive/id/draft-ietf-oauth-status-list-21.html#section-5.2>
/// <https://www.iana.org/assignments/core-parameters/core-parameters.xhtml#content-formats>
pub const TOKEN_STATUS_LIST_CWT_COAP_CONTENT_FORMAT: CoapContentFormat = CoapContentFormat::new(279);

/// Status List Token encoded as CWT
///
/// <https://www.ietf.org/archive/id/draft-ietf-oauth-status-list-21.html#section-5.2>
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusListCwt(
    TaggedCoseSign1<CborIntMap<StatusListCwtClaims>, HeaderWithX5chain<HeaderWithTyp<CborIntMap<StatusListCwtClaims>>>>,
);

#[derive(Debug, thiserror::Error)]
pub enum StatusListCwtSigningError {
    #[error("status list CWT requires the exp claim")]
    MissingExpiration,

    #[error("could not sign status list CWT: {0}")]
    Cose(#[source] CoseError),
}

impl StatusListCwt {
    pub async fn sign(
        claims: StatusListTokenClaims,
        keypair: &KeyPair<impl EcdsaKey>,
    ) -> Result<Self, StatusListCwtSigningError> {
        let claims = CborIntMap(StatusListCwtClaims::try_from(claims)?);
        // This parses the headers that were just written, while the token is only serialized afterwards. A type for
        // an outgoing token that holds the `SignedCose` would not need this conversion.
        let cose = SignedCose::sign_with_typ_and_certificate(&claims, keypair)
            .await
            .and_then(SignedCose::into_unverified)
            .map_err(StatusListCwtSigningError::Cose)?;
        Ok(Self(Required(cose)))
    }

    /// Parse a tagged `COSE_Sign1` structure, without verifying it.
    pub fn from_slice(bytes: &[u8]) -> Result<Self, CborError> {
        cbor_deserialize(bytes)
    }
}

/// [`StatusListTokenClaims`] encoded as a CWT Claims Set, using the claim keys from the IANA "CBOR Web Token (CWT)
/// Claims" registry (RFC 8392).
///
/// Note that the keys of `status_list` (65533) and `ttl` (65534) are requested by the status list spec, but not yet
/// assigned by IANA.
///
/// <https://www.ietf.org/archive/id/draft-ietf-oauth-status-list-21.html#section-5.2>
#[serde_as]
#[derive(Debug, Clone, Serialize, Deserialize, CborIndexedFields)]
#[cfg_attr(test, derive(PartialEq, Eq))]
pub struct StatusListCwtClaims {
    #[cbor_index = 2]
    sub: Url,

    /// The status list spec only recommends this claim, but ISO 18013-5 (second edition draft), 12.3.6.3 requires it:
    /// "The exp claim shall be present."
    #[cbor_index = 4]
    #[serde(with = "ts_seconds")]
    exp: DateTime<Utc>,

    #[cbor_index = 5]
    #[serde(default)]
    #[serde(with = "ts_seconds_option")]
    nbf: Option<DateTime<Utc>>,

    #[cbor_index = 6]
    #[serde(with = "ts_seconds")]
    iat: DateTime<Utc>,

    #[cbor_index = 65533]
    #[serde(with = "CborPackedStatusList")]
    status_list: PackedStatusList,

    #[cbor_index = 65534]
    #[serde(default)]
    #[serde_as(as = "Option<DurationSeconds<u64>>")]
    ttl: Option<Duration>,
}

impl CoseTyp for StatusListCwtClaims {
    const TYP: &'static str = TOKEN_STATUS_LIST_CWT_TYP;
    const COAP_CONTENT_FORMAT: Option<CoapContentFormat> = Some(TOKEN_STATUS_LIST_CWT_COAP_CONTENT_FORMAT);
}

impl Validity for StatusListCwtClaims {
    fn expiration(&self) -> Option<DateTime<Utc>> {
        Some(self.exp)
    }

    fn not_before(&self) -> Option<DateTime<Utc>> {
        self.nbf
    }
}

impl TryFrom<StatusListTokenClaims> for StatusListCwtClaims {
    type Error = StatusListCwtSigningError;

    fn try_from(claims: StatusListTokenClaims) -> Result<Self, Self::Error> {
        Ok(Self {
            sub: claims.sub,
            exp: claims.exp.ok_or(StatusListCwtSigningError::MissingExpiration)?,
            nbf: None,
            iat: claims.iat,
            status_list: claims.status_list,
            ttl: claims.ttl,
        })
    }
}

impl From<StatusListCwtClaims> for StatusListTokenClaims {
    fn from(claims: StatusListCwtClaims) -> Self {
        Self {
            iat: claims.iat,
            exp: Some(claims.exp),
            sub: claims.sub,
            ttl: claims.ttl,
            status_list: claims.status_list,
        }
    }
}

#[cfg(feature = "verification")]
pub mod verification {
    use chrono::DateTime;
    use chrono::Utc;
    use cose::CoseError;
    use coset::iana;
    use crypto::trust_anchor::TrustAnchors;
    use url::Url;
    use utils::generator::Generator;

    use crate::status_list_cwt::StatusListCwt;
    use crate::status_list_token::StatusListTokenClaims;
    use crate::status_list_token::verification::StatusListTokenClaimsVerificationError;

    #[derive(Debug, thiserror::Error)]
    pub enum StatusListCwtVerificationError {
        #[error("CWT verification failed: {0}")]
        CwtVerification(#[source] CoseError),

        #[error("CWT algorithm not accepted: {0:?}")]
        AlgorithmNotAccepted(iana::Algorithm),

        #[error("CWT claims verification failed: {0}")]
        Claims(#[source] StatusListTokenClaimsVerificationError),
    }

    impl StatusListCwt {
        /// The status list spec does not restrict the signature algorithm, but ISO 18013-5 does, so the caller passes
        /// the algorithms it accepts.
        pub fn parse_and_verify(
            &self,
            trust_anchors: &TrustAnchors,
            url: &Url,
            accepted_algorithms: &[iana::Algorithm],
            time: &impl Generator<DateTime<Utc>>,
        ) -> Result<StatusListTokenClaims, StatusListCwtVerificationError> {
            let algorithm = self
                .0
                .0
                .algorithm()
                .map_err(StatusListCwtVerificationError::CwtVerification)?;
            if !accepted_algorithms.contains(&algorithm) {
                return Err(StatusListCwtVerificationError::AlgorithmNotAccepted(algorithm));
            }

            let (_, claims) = self
                .0
                .0
                .verify_against_trust_anchors(trust_anchors, time, None)
                .map_err(StatusListCwtVerificationError::CwtVerification)?;

            let claims = StatusListTokenClaims::from(claims.0);
            claims
                .verify_subject(url)
                .map_err(StatusListCwtVerificationError::Claims)?;

            Ok(claims)
        }
    }
}

#[cfg(any(test, feature = "test"))]
pub mod mock {
    use chrono::DateTime;
    use chrono::Utc;
    use crypto::keys::EcdsaKey;
    use crypto::server_keys::KeyPair;
    use utils::generator::TimeGenerator;

    use crate::status_list::PackedStatusList;
    use crate::status_list_cwt::StatusListCwt;
    use crate::status_list_token::StatusListToken;
    use crate::status_list_token::StatusListTokenClaims;

    pub async fn mock_status_list_cwt<S>(
        keypair: &KeyPair<S>,
        exp: DateTime<Utc>,
    ) -> (StatusListCwt, StatusListTokenClaims)
    where
        S: EcdsaKey,
    {
        let claims = StatusListToken::builder(
            "https://example.com/statuslists/1".parse().unwrap(),
            PackedStatusList::new(10),
        )
        .exp(Some(exp))
        .build(&TimeGenerator);
        let status_list_cwt = StatusListCwt::sign(claims.clone(), keypair).await.unwrap();

        (status_list_cwt, claims)
    }
}

#[cfg(all(test, feature = "verification"))]
mod verification_test {
    use std::assert_matches;
    use std::ops::Add;

    use chrono::Days;
    use chrono::SubsecRound;
    use chrono::Utc;
    use ciborium::Value;
    use ciborium::tag::Required;
    use cose::COSE_TYP_HEADER_LABEL;
    use cose::COSE_X5CHAIN_HEADER_LABEL;
    use cose::CborIntMap;
    use cose::CoseError;
    use cose::CoseTyp;
    use cose::SUPPORTED_SIGN1_ALGORITHMS;
    use cose::SignedCose;
    use cose::cbor_serialize;
    use coset::CoseSign1Builder;
    use coset::HeaderBuilder;
    use coset::TaggedCborSerializable;
    use coset::iana;
    use crypto::keys::EcdsaKey;
    use crypto::server_keys::generate::Ca;
    use crypto::trust_anchor::TrustAnchors;
    use serde::Serialize;
    use utils::generator::mock::MockTimeGenerator;

    use crate::status_list_cwt::StatusListCwt;
    use crate::status_list_cwt::StatusListCwtClaims;
    use crate::status_list_cwt::TOKEN_STATUS_LIST_CWT_TYP;
    use crate::status_list_cwt::mock::mock_status_list_cwt;
    use crate::status_list_cwt::verification::StatusListCwtVerificationError;
    use crate::status_list_token::StatusListTokenClaims;
    use crate::status_list_token::verification::StatusListTokenClaimsVerificationError;

    async fn mock_signed_status_list_cwt() -> (StatusListCwt, StatusListTokenClaims, Ca) {
        let ca = Ca::generate_mock();
        let keypair = ca.generate_issuer_status_list_mock().unwrap();
        let exp = Utc::now().add(Days::new(1)).trunc_subsecs(0);
        let (signed, claims) = mock_status_list_cwt(&keypair, exp).await;

        (signed, claims, ca)
    }

    #[tokio::test]
    async fn test_status_list_cwt_verification() {
        let (signed, expected_claims, ca) = mock_signed_status_list_cwt().await;

        let claims = signed
            .parse_and_verify(
                &ca.to_trust_anchors(),
                &expected_claims.sub,
                SUPPORTED_SIGN1_ALGORITHMS,
                &MockTimeGenerator::default(),
            )
            .unwrap();

        // `iat` is encoded in whole seconds, so it loses the subseconds of the signing time
        let expected_claims = StatusListTokenClaims {
            iat: expected_claims.iat.trunc_subsecs(0),
            ..expected_claims
        };
        assert_eq!(claims, expected_claims);
    }

    #[tokio::test]
    async fn test_status_list_cwt_verification_rejects_untrusted_signer() {
        let (signed, claims, _) = mock_signed_status_list_cwt().await;

        let err = signed
            .parse_and_verify(
                &TrustAnchors::empty(),
                &claims.sub,
                SUPPORTED_SIGN1_ALGORITHMS,
                &MockTimeGenerator::default(),
            )
            .unwrap_err();

        assert_matches!(err, StatusListCwtVerificationError::CwtVerification(_));
    }

    #[tokio::test]
    async fn test_status_list_cwt_verification_rejects_unexpected_subject() {
        let (signed, _, ca) = mock_signed_status_list_cwt().await;

        let err = signed
            .parse_and_verify(
                &ca.to_trust_anchors(),
                &"http://example.com/sub".parse().unwrap(),
                SUPPORTED_SIGN1_ALGORITHMS,
                &MockTimeGenerator::default(),
            )
            .unwrap_err();

        assert_matches!(
            err,
            StatusListCwtVerificationError::Claims(StatusListTokenClaimsVerificationError::UnexpectedSubject { .. })
        );
    }

    #[tokio::test]
    async fn test_status_list_cwt_verification_rejects_expired() {
        let (signed, claims, ca) = mock_signed_status_list_cwt().await;

        let err = signed
            .parse_and_verify(
                &ca.to_trust_anchors(),
                &claims.sub,
                SUPPORTED_SIGN1_ALGORITHMS,
                &MockTimeGenerator::new(claims.exp.unwrap().add(Days::new(1))),
            )
            .unwrap_err();

        assert_matches!(err, StatusListCwtVerificationError::CwtVerification(CoseError::Expired));
    }

    /// The key of the `exp` claim in a CWT Claims Set, see RFC 8392, section 3.1.4.
    const EXP_CLAIM_KEY: i64 = 4;

    /// A payload with the type of a status list CWT, for claims that [`StatusListCwt::sign`] does not produce.
    #[derive(Serialize)]
    #[serde(transparent)]
    struct RawClaims(Value);

    impl CoseTyp for RawClaims {
        const TYP: &'static str = TOKEN_STATUS_LIST_CWT_TYP;
    }

    /// ISO 18013-5 (second edition draft), 12.3.6.3: "The exp claim shall be present."
    #[tokio::test]
    async fn test_status_list_cwt_verification_rejects_missing_exp() {
        let (_, claims, ca) = mock_signed_status_list_cwt().await;
        let keypair = ca.generate_issuer_status_list_mock().unwrap();
        let cwt_claims = CborIntMap(StatusListCwtClaims::try_from(claims.clone()).unwrap());
        let Value::Map(mut cwt_claims) = Value::serialized(&cwt_claims).unwrap() else {
            panic!("claims should serialize to a map");
        };
        cwt_claims.retain(|(key, _)| key != &Value::from(EXP_CLAIM_KEY));
        let bytes = SignedCose::sign_with_typ_and_certificate(&RawClaims(Value::Map(cwt_claims)), &keypair)
            .await
            .unwrap()
            .into_inner()
            .to_tagged_vec()
            .unwrap();

        let err = StatusListCwt::from_slice(&bytes)
            .unwrap()
            .parse_and_verify(
                &ca.to_trust_anchors(),
                &claims.sub,
                SUPPORTED_SIGN1_ALGORITHMS,
                &MockTimeGenerator::default(),
            )
            .unwrap_err();

        assert_matches!(err, StatusListCwtVerificationError::CwtVerification(CoseError::Cbor(_)));
    }

    /// The status list spec does not define `nbf`, but it is a registered claim of any CWT, see RFC 8392,
    /// section 3.1.5.
    #[tokio::test]
    async fn test_status_list_cwt_verification_rejects_not_yet_valid() {
        let (_, claims, ca) = mock_signed_status_list_cwt().await;
        let keypair = ca.generate_issuer_status_list_mock().unwrap();
        let cwt_claims = StatusListCwtClaims {
            nbf: Some(Utc::now().add(Days::new(1)).trunc_subsecs(0)),
            ..StatusListCwtClaims::try_from(claims.clone()).unwrap()
        };
        let cose = SignedCose::sign_with_typ_and_certificate(&CborIntMap(cwt_claims), &keypair)
            .await
            .unwrap()
            .into_unverified()
            .unwrap();

        let err = StatusListCwt(Required(cose))
            .parse_and_verify(
                &ca.to_trust_anchors(),
                &claims.sub,
                SUPPORTED_SIGN1_ALGORITHMS,
                &MockTimeGenerator::default(),
            )
            .unwrap_err();

        assert_matches!(
            err,
            StatusListCwtVerificationError::CwtVerification(CoseError::NotYetValid)
        );
    }

    #[tokio::test]
    async fn test_status_list_cwt_verification_rejects_algorithm_that_is_not_accepted() {
        // The mock status list CWT is signed with ES256.
        let (signed, claims, ca) = mock_signed_status_list_cwt().await;

        let err = signed
            .parse_and_verify(
                &ca.to_trust_anchors(),
                &claims.sub,
                &[iana::Algorithm::ES384],
                &MockTimeGenerator::default(),
            )
            .unwrap_err();

        assert_matches!(
            err,
            StatusListCwtVerificationError::AlgorithmNotAccepted(iana::Algorithm::ES256)
        );
    }

    /// The `typ` header parameter may also be the CoAP Content-Format ID registered for `application/statuslist+cwt`.
    ///
    /// <https://www.ietf.org/archive/id/draft-ietf-oauth-status-list-21.html#section-5.2>
    /// <https://www.iana.org/assignments/core-parameters/core-parameters.xhtml#content-formats>
    #[tokio::test]
    async fn test_status_list_cwt_verification_accepts_content_format_as_typ() {
        let (_, claims, ca) = mock_signed_status_list_cwt().await;
        let keypair = ca.generate_issuer_status_list_mock().unwrap();
        let header = HeaderBuilder::new()
            .algorithm(iana::Algorithm::ES256)
            .value(COSE_TYP_HEADER_LABEL, Value::from(279))
            .value(COSE_X5CHAIN_HEADER_LABEL, Value::Bytes(keypair.certificate().to_vec()))
            .build();
        let payload = cbor_serialize(&CborIntMap(StatusListCwtClaims::try_from(claims.clone()).unwrap())).unwrap();
        let mut cose = CoseSign1Builder::new().protected(header).payload(payload).build();
        cose.signature = keypair.try_sign(&cose.tbs_data(&[])).await.unwrap().to_vec();

        let verified = StatusListCwt::from_slice(&cose.to_tagged_vec().unwrap())
            .unwrap()
            .parse_and_verify(
                &ca.to_trust_anchors(),
                &claims.sub,
                SUPPORTED_SIGN1_ALGORITHMS,
                &MockTimeGenerator::default(),
            )
            .unwrap();

        assert_eq!(verified.sub, claims.sub);
    }
}

#[cfg(test)]
mod test {
    use std::assert_matches;
    use std::collections::HashMap;

    use ciborium::Value;
    use cose::COSE_TYP_HEADER_LABEL;
    use cose::COSE_X5CHAIN_HEADER_LABEL;
    use cose::UnverifiedCose;
    use cose::cbor_serialize;
    use coset::CoseSign1;
    use coset::Label;
    use coset::TaggedCborSerializable;
    use crypto::keys::PublicKey;
    use crypto::server_keys::generate::Ca;
    use utils::generator::mock::MockTimeGenerator;

    use super::*;
    use crate::status_list_token::StatusListToken;

    const SLT_EXP: i64 = 2_291_720_170;
    const SLT_TTL: u64 = 43_200;

    #[derive(Serialize)]
    struct CborStatusList<'a>(#[serde(with = "CborPackedStatusList")] &'a PackedStatusList);

    fn cbor_value(value: &impl Serialize) -> Value {
        Value::serialized(value).unwrap()
    }

    fn claims_map(value: &Value) -> HashMap<i128, &Value> {
        value
            .as_map()
            .unwrap()
            .iter()
            .map(|(key, value)| (key.as_integer().unwrap().into(), value))
            .collect()
    }

    /// Check that the CBOR encoding of the claims uses the CWT Claim Keys registered by the status list spec (2, 4, 6,
    /// 65533, 65534) instead of the string keys used by the JWT profile.
    ///
    /// <https://www.ietf.org/archive/id/draft-ietf-oauth-status-list-21.html#section-5.2>
    #[test]
    fn test_status_list_cwt_claims_use_registered_claim_keys() {
        let status_list = PackedStatusList::new(10);
        let claims = CborIntMap(
            StatusListCwtClaims::try_from(StatusListTokenClaims {
                iat: DateTime::from_timestamp(1_686_920_170, 0).unwrap(),
                exp: Some(DateTime::from_timestamp(SLT_EXP, 0).unwrap()),
                sub: "https://example.com/statuslists/1".parse().unwrap(),
                ttl: Some(Duration::from_secs(SLT_TTL)),
                status_list: status_list.clone(),
            })
            .unwrap(),
        );

        let value = cbor_value(&claims);
        let claims = claims_map(&value);

        assert_eq!(
            claims,
            HashMap::from([
                (2, &Value::Text("https://example.com/statuslists/1".to_owned())),
                (4, &Value::from(SLT_EXP)),
                (6, &Value::from(1_686_920_170)),
                (65533, &cbor_value(&CborStatusList(&status_list))),
                (65534, &Value::from(SLT_TTL)),
            ])
        );
    }

    #[test]
    fn test_status_list_cwt_claims_ignore_unknown_claims() {
        let claims = CborIntMap(
            StatusListCwtClaims::try_from(StatusListTokenClaims {
                iat: DateTime::from_timestamp(1_686_920_170, 0).unwrap(),
                exp: Some(DateTime::from_timestamp(SLT_EXP, 0).unwrap()),
                sub: "https://example.com/statuslists/1".parse().unwrap(),
                ttl: Some(Duration::from_secs(SLT_TTL)),
                status_list: PackedStatusList::new(10),
            })
            .unwrap(),
        );

        let Value::Map(mut map) = cbor_value(&claims) else {
            panic!("claims should serialize to a map");
        };
        map.push((Value::from(1), Value::Text("https://example.com".to_owned())));
        map.push((Value::Text("private".to_owned()), Value::Bool(true)));

        let deserialized = Value::Map(map)
            .deserialized::<CborIntMap<StatusListCwtClaims>>()
            .unwrap();

        assert_eq!(deserialized.0, claims.0);
    }

    #[tokio::test]
    async fn test_status_list_cwt_is_tagged_typed_and_signed_by_key_pair() {
        let ca = Ca::generate_mock();
        let keypair = ca.generate_issuer_status_list_mock().unwrap();
        let sub: Url = "https://example.com/statuslists/1".parse().unwrap();
        let status_list = PackedStatusList::new(10);

        let claims = StatusListToken::builder(sub.clone(), status_list.clone())
            .exp(Some(DateTime::from_timestamp(SLT_EXP, 0).unwrap()))
            .ttl(Some(Duration::from_secs(SLT_TTL)))
            .build(&MockTimeGenerator::default());
        let token = StatusListCwt::sign(claims, &keypair).await.unwrap();

        let tagged = cbor_serialize(&token).unwrap();
        let cose = UnverifiedCose::<CoseSign1, Value>::try_new(CoseSign1::from_tagged_slice(&tagged).unwrap()).unwrap();
        let typ = cose
            .as_ref()
            .protected
            .header
            .rest
            .iter()
            .find(|(label, _)| label == &Label::Int(COSE_TYP_HEADER_LABEL))
            .and_then(|(_, value)| value.as_text());
        assert_eq!(typ, Some(TOKEN_STATUS_LIST_CWT_TYP));

        let payload = cose
            .verify_and_parse(&PublicKey::from(keypair.verifying_key().await.unwrap()))
            .unwrap();
        let claims = claims_map(&payload);
        assert_eq!(claims[&2], &Value::Text(sub.as_str().to_owned()));
        assert_eq!(claims[&4], &Value::from(SLT_EXP));
        assert_eq!(claims[&65533], &cbor_value(&CborStatusList(&status_list)));
        assert_eq!(claims[&65534], &Value::from(SLT_TTL));
    }

    /// ISO 18013-5 (second edition draft), 12.3.6.3: "The exp claim shall be present."
    #[tokio::test]
    async fn test_status_list_cwt_is_not_signed_without_exp() {
        let keypair = Ca::generate_mock().generate_issuer_status_list_mock().unwrap();
        let claims = StatusListToken::builder(
            "https://example.com/statuslists/1".parse().unwrap(),
            PackedStatusList::new(10),
        )
        .build(&MockTimeGenerator::default());

        let result = StatusListCwt::sign(claims, &keypair).await;

        assert_matches!(result, Err(StatusListCwtSigningError::MissingExpiration));
    }

    #[derive(Serialize)]
    #[serde(transparent)]
    struct OtherTyp(CborIntMap<StatusListCwtClaims>);

    impl CoseTyp for OtherTyp {
        const TYP: &'static str = "application/other+cwt";
    }

    fn status_list_cwt_claims() -> CborIntMap<StatusListCwtClaims> {
        let claims = StatusListToken::builder(
            "https://example.com/statuslists/1".parse().unwrap(),
            PackedStatusList::new(10),
        )
        .exp(Some(DateTime::from_timestamp(SLT_EXP, 0).unwrap()))
        .build(&MockTimeGenerator::default());

        CborIntMap(StatusListCwtClaims::try_from(claims).unwrap())
    }

    fn serialize_as_tagged_bytes(cose: impl Serialize) -> Vec<u8> {
        cbor_serialize(&Required::<_, 18>(cose)).unwrap()
    }

    #[tokio::test]
    async fn test_status_list_cwt_followed_by_other_data_is_rejected_when_parsing() {
        let keypair = Ca::generate_mock().generate_issuer_status_list_mock().unwrap();
        let cose = SignedCose::sign_with_typ_and_certificate(&status_list_cwt_claims(), &keypair)
            .await
            .unwrap();
        let mut bytes = serialize_as_tagged_bytes(cose);
        StatusListCwt::from_slice(&bytes).expect("a status list CWT should parse");
        bytes.push(0);

        let error =
            StatusListCwt::from_slice(&bytes).expect_err("a status list CWT followed by other data should not parse");

        assert_matches!(error, CborError::TrailingData);
    }

    /// The `typ` header parameter is required to be `application/statuslist+cwt`.
    ///
    /// <https://www.ietf.org/archive/id/draft-ietf-oauth-status-list-21.html#section-5.2>
    #[tokio::test]
    async fn test_status_list_cwt_with_unexpected_typ_is_rejected_when_parsing() {
        let keypair = Ca::generate_mock().generate_issuer_status_list_mock().unwrap();
        let cose = SignedCose::sign_with_typ_and_certificate(&OtherTyp(status_list_cwt_claims()), &keypair)
            .await
            .unwrap();

        let error = StatusListCwt::from_slice(&serialize_as_tagged_bytes(cose))
            .expect_err("a status list CWT with another typ should not parse");

        assert!(error.to_string().contains("expected application/statuslist+cwt"));
    }

    #[tokio::test]
    async fn test_status_list_cwt_with_unprotected_x5chain_is_rejected_when_parsing() {
        let keypair = Ca::generate_mock().generate_issuer_status_list_mock().unwrap();
        let cose = SignedCose::sign_with_certificate(&status_list_cwt_claims(), &keypair)
            .await
            .unwrap();

        let error = StatusListCwt::from_slice(&serialize_as_tagged_bytes(cose))
            .expect_err("a status list CWT without protected x5chain should not parse");

        assert!(
            error
                .to_string()
                .contains(&CoseError::MissingLabel(Label::Int(COSE_X5CHAIN_HEADER_LABEL)).to_string())
        );
    }
}

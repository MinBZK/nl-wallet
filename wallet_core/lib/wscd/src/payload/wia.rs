//! The Wallet Instance Attestation (WIA) and its proof of possession, used for
//! [OAuth 2.0 Attestation-Based Client Authentication](https://datatracker.ietf.org/doc/html/draft-ietf-oauth-attestation-based-client-auth-07).
//!
//! We implement draft -07 of that specification, the version that
//! [OpenID4VCI 1.0, section 14.7](https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#section-14.7)
//! references. As a client, the wallet is also compatible with Authorization Servers that implement later drafts, up
//! to and including -12: the WIA includes `iss` (required in -07) and `iat` (required in -12), and the PoP includes
//! `iss` (required in -07, allowed in later drafts).

use std::sync::LazyLock;
use std::time::Duration;

use chrono::DateTime;
use chrono::Utc;
use crypto::keys::AsPublicKeyRef;
use crypto::trust_anchor::TrustAnchors;
use crypto::x509::CertificateExtendedKeyUsage;
use derive_more::Constructor;
use jwt::DEFAULT_VALIDATION;
use jwt::JwtDecodingKey;
use jwt::JwtTyp;
use jwt::JwtValidation;
use jwt::UnverifiedJwt;
use jwt::confirmation::ConfirmationClaim;
use jwt::error::JwkConversionError;
use jwt::error::JwtVerifyError;
use jwt::error::JwtX5cVerifyError;
use jwt::error::ValidationErrorKind;
use jwt::jades_b_b::JadesbbHeader;
use jwt::nonce::Nonce;
use serde::Deserialize;
use serde::Serialize;
use serde_with::rust::unwrap_or_skip;
use serde_with::skip_serializing_none;
use url::Url;
use utils::date_time_seconds::DateTimeSeconds;
use utils::generator::Generator;
use utils::generator::TimeGenerator;

use super::status_claim::TimeBoundedStatusClaim;

pub const WIA_HEADER_NAME: &str = "oauth-client-attestation";
pub const WIA_POP_HEADER_NAME: &str = "oauth-client-attestation-pop";

pub const WIA_CLIENT_CHALLENGE_HEADER_NAME: &str = "oauth-client-attestation-challenge";

pub const WIA_JWT_TYP: &str = "oauth-client-attestation+jwt";
pub const WIA_POP_JWT_TYP: &str = "oauth-client-attestation-pop+jwt";

/// The `token_endpoint_auth_methods_supported` value for Attestation-Based Client Authentication using a client
/// attestation PoP JWT, as defined by
/// [draft-ietf-oauth-attestation-based-client-auth-07](https://datatracker.ietf.org/doc/html/draft-ietf-oauth-attestation-based-client-auth-07#section-10.1).
pub const WIA_CLIENT_AUTH_METHOD: &str = "attest_jwt_client_auth";

// Returns the JWS validation for WIA verification.
//
// NOTE: the returned validation allows for no clock drift: time-based claims such as `exp` are validated
// without leeway. There must be no clock drift between the WIA issuer and the caller.
pub static WIA_JWT_VALIDATION: LazyLock<JwtValidation> = LazyLock::new(|| {
    let mut validation = DEFAULT_VALIDATION.to_owned();
    validation.set_leeway(Duration::default());

    // Enforce validity of exp and nbf, and presence of exp.
    // (nbf is optional, but if it is present, it needs to be valid.)
    validation.require_exp();
    validation.validate_nbf();

    validation
});

pub type Wia = UnverifiedJwt<WiaClaims, JadesbbHeader>;
pub type WiaPop = UnverifiedJwt<WiaPopClaims>;

#[derive(Debug, thiserror::Error)]
pub enum WiaVerificationError {
    #[error("JWK conversion error: {0}")]
    JwkConversion(#[from] JwkConversionError),

    #[error("JWT verify error: {0}")]
    JwtVerify(#[from] JwtX5cVerifyError),

    #[error("incorrect sub field in WIA: found '{0}', expected '{1}'")]
    IncorrectSub(String, String),

    #[error("WIA has expired")]
    Expired,
}

// Optional claims are omitted when absent and rejected when `null`
#[skip_serializing_none]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WiaClaims {
    pub cnf: ConfirmationClaim,

    // Standard JWT fields.
    pub iss: String,
    pub sub: String,
    pub exp: DateTimeSeconds,
    #[serde(default, with = "unwrap_or_skip")]
    pub iat: Option<DateTimeSeconds>,
    #[serde(default, with = "unwrap_or_skip")]
    pub nbf: Option<DateTimeSeconds>,

    #[serde(flatten)]
    pub wallet_info: WiaWalletInfo,

    pub client_status: TimeBoundedStatusClaim,
}

#[skip_serializing_none]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WiaWalletInfo {
    pub wallet_name: String,
    pub wallet_version: String,
    #[serde(default, with = "unwrap_or_skip")]
    pub wallet_link: Option<Url>,

    // The structure (and therefore) type of this field is not yet defined, but the example in TS3 shows a string.
    pub wallet_solution_certification_information: String,
}

impl JwtTyp for WiaClaims {
    const TYP: &'static str = WIA_JWT_TYP;
}

impl WiaClaims {
    #[expect(clippy::too_many_arguments, reason = "constructor")]
    pub fn new(
        holder_pubkey: &impl AsPublicKeyRef,
        iss: String,
        sub: String,
        exp: DateTimeSeconds,
        wallet_info: WiaWalletInfo,
        client_status: TimeBoundedStatusClaim,
        time: &impl Generator<DateTime<Utc>>,
    ) -> Result<Self, JwkConversionError> {
        let now = time.generate().into();

        Ok(Self {
            cnf: ConfirmationClaim::try_from_public_key(holder_pubkey)?,
            iss,
            sub,
            exp,
            iat: Some(now),
            nbf: Some(now),
            wallet_info,
            client_status,
        })
    }
}

#[skip_serializing_none]
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WiaPopClaims {
    pub iss: String,
    pub aud: String,
    pub iat: DateTimeSeconds,
    pub jti: String,
    /// Omitted when absent and rejected when `null`
    #[serde(default, with = "unwrap_or_skip")]
    pub challenge: Option<Nonce>,
}

impl JwtTyp for WiaPopClaims {
    const TYP: &str = WIA_POP_JWT_TYP;
}

#[derive(Clone, Debug, Serialize, Deserialize, Constructor)]
pub struct WiaDisclosure(Wia, WiaPop);

impl WiaDisclosure {
    pub fn wia(&self) -> &UnverifiedJwt<WiaClaims, JadesbbHeader> {
        &self.0
    }

    pub fn wia_pop(&self) -> &UnverifiedJwt<WiaPopClaims> {
        &self.1
    }
}

impl WiaDisclosure {
    pub fn verify(
        &self,
        trust_anchors: &TrustAnchors,
        expected_aud: &str,
        accepted_wallet_client_ids: impl IntoIterator<Item = impl ToString>,
        client_id: Option<&str>,
    ) -> Result<(WiaClaims, Option<Nonce>), WiaVerificationError> {
        let (_, verified_wia_claims) = self
            .0
            .parse_and_verify_against_trust_anchors(
                trust_anchors,
                &TimeGenerator,
                Some(CertificateExtendedKeyUsage::Wia),
                WIA_JWT_VALIDATION.to_owned(),
            )
            .map_err(|error| match error {
                JwtX5cVerifyError::JwtVerify(JwtVerifyError::Validation(e))
                    if matches!(e.kind(), ValidationErrorKind::ExpiredSignature) =>
                {
                    WiaVerificationError::Expired
                }
                _ => WiaVerificationError::JwtVerify(error),
            })?;

        // "If a client_id is provided in the request containing the Client Attestation, then this client_id
        // matches the sub claim of the Client Attestation JWT."
        if let Some(client_id) = client_id
            && verified_wia_claims.sub != *client_id
        {
            return Err(WiaVerificationError::IncorrectSub(
                verified_wia_claims.sub,
                client_id.to_string(),
            ));
        }

        let wia_pubkey = verified_wia_claims
            .cnf
            .try_to_public_key()
            .map_err(WiaVerificationError::JwkConversion)?;

        tracing::debug!("WIA status claim: {:?}", verified_wia_claims.client_status.status);

        let mut validation = DEFAULT_VALIDATION.to_owned();
        validation.require_aud(expected_aud);
        validation.require_iss(accepted_wallet_client_ids);

        let validation = validation.into_validation(&wia_pubkey);
        let (_, wia_disclosure_claims) = self
            .1
            .parse_and_verify(JwtDecodingKey::from(&wia_pubkey), &validation)
            .map_err(JwtX5cVerifyError::JwtVerify)
            .map_err(WiaVerificationError::JwtVerify)?;

        Ok((verified_wia_claims, wia_disclosure_claims.challenge))
    }
}

#[cfg(any(test, feature = "mock"))]
mod mock {
    use super::WiaWalletInfo;

    impl WiaWalletInfo {
        pub fn new_mock() -> WiaWalletInfo {
            WiaWalletInfo {
                wallet_name: "Test Wallet".to_string(),
                wallet_version: "1.0.0".to_string(),
                wallet_link: None,
                wallet_solution_certification_information: "https://cert.example.com".to_string(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;
    use std::fmt::Debug;

    use chrono::DateTime;
    use chrono::Duration;
    use chrono::TimeDelta;
    use chrono::Utc;
    use crypto::keys::AsPublicKeyRef;
    use crypto::keys::PublicKeyRef;
    use crypto::server_keys::KeyPair;
    use crypto::server_keys::generate::Ca;
    use futures::FutureExt;
    use jwt::SignedJwt;
    use jwt::UnverifiedJwt;
    use jwt::error::JwtVerifyError;
    use jwt::error::JwtX5cVerifyError;
    use jwt::error::ValidationErrorKind;
    use jwt::jades_b_b::JadesbbHeader;
    use jwt::nonce::Nonce;
    use p256::ecdsa::SigningKey;
    use p256::elliptic_curve::Generate;
    use rstest::fixture;
    use rstest::rstest;
    use serde::Serialize;
    use serde::de::DeserializeOwned;
    use serde_json::Value;
    use utils::generator::Generator;
    use utils::generator::TimeGenerator;
    use utils::generator::mock::MockTimeGenerator;

    use super::WiaClaims;
    use super::WiaDisclosure;
    use super::WiaPopClaims;
    use super::WiaVerificationError;
    use super::WiaWalletInfo;
    use crate::payload::status_claim::TimeBoundedStatusClaim;

    const AUD: &str = "https://issuer.example.com/";
    const ISS: &str = "https://wia-issuer.example.com/";
    const WALLET_CLIENT_ID: &str = "wallet-client";

    #[fixture]
    fn ca() -> Ca {
        Ca::generate_wptl_mock_ca().unwrap()
    }

    #[fixture]
    fn holder_key() -> SigningKey {
        SigningKey::generate()
    }

    fn make_wia(
        wia_keypair: &KeyPair,
        holder_pubkey: &impl AsPublicKeyRef,
        time: &impl Generator<DateTime<Utc>>,
    ) -> UnverifiedJwt<WiaClaims, JadesbbHeader> {
        let wia_claims = WiaClaims::new(
            holder_pubkey,
            ISS.to_string(),
            WALLET_CLIENT_ID.to_string(),
            (Utc::now() + Duration::hours(1)).into(),
            WiaWalletInfo::new_mock(),
            TimeBoundedStatusClaim::new_mock(),
            time,
        )
        .unwrap();

        SignedJwt::sign_with_iat(&wia_claims, wia_keypair, &TimeGenerator)
            .now_or_never()
            .unwrap()
            .unwrap()
            .into()
    }

    fn make_pop(holder_key: &SigningKey, nonce: Option<Nonce>, aud: &str) -> UnverifiedJwt<WiaPopClaims> {
        SignedJwt::sign(
            &WiaPopClaims {
                iss: WALLET_CLIENT_ID.to_string(),
                aud: aud.to_string(),
                iat: Utc::now().into(),
                jti: "jti".to_string(),
                challenge: nonce,
            },
            holder_key,
        )
        .now_or_never()
        .unwrap()
        .unwrap()
        .into()
    }

    fn make_wia_disclosure(ca: &Ca, holder_key: &SigningKey, nonce: Option<Nonce>) -> WiaDisclosure {
        let wia_keypair = ca.generate_wia_mock().unwrap();
        WiaDisclosure::new(
            make_wia(
                &wia_keypair,
                &PublicKeyRef::from(holder_key.verifying_key()),
                &MockTimeGenerator::default(),
            ),
            make_pop(holder_key, nonce, AUD),
        )
    }

    #[rstest]
    #[case::absent(None)]
    #[case::present(Some("issuer-challenge"))]
    fn serialize_wia_pop_challenge(#[case] challenge: Option<&str>) {
        let claims = WiaPopClaims {
            iss: WALLET_CLIENT_ID.to_string(),
            aud: AUD.to_string(),
            iat: Utc::now().into(),
            jti: "jti".to_string(),
            challenge: challenge.map(|value| Nonce::from(value.to_string())),
        };
        let payload = serde_json::to_value(claims).unwrap();
        assert_eq!(
            payload.get("challenge"),
            challenge.map(serde_json::Value::from).as_ref()
        );
    }

    /// Asserts that `claim` is omitted from the serialization when absent and rejected when `null`.
    fn assert_optional_claim<T: Debug + Serialize + DeserializeOwned>(claims: &T, claim: &str) {
        let Value::Object(mut payload) = serde_json::to_value(claims).unwrap() else {
            panic!("claims should serialize to a JSON object");
        };
        assert!(payload.contains_key(claim), "claims should contain {claim}");

        payload.remove(claim);
        let without_claim: T = serde_json::from_value(Value::from(payload.clone())).unwrap();
        assert_eq!(
            serde_json::to_value(without_claim).unwrap(),
            Value::from(payload.clone())
        );

        payload.insert(claim.to_owned(), Value::Null);
        let error = serde_json::from_value::<T>(Value::from(payload)).unwrap_err();
        assert!(
            error.to_string().starts_with("invalid type: null"),
            "unexpected error: {error}"
        );
    }

    #[rstest]
    fn wia_claims_optional_claim(holder_key: SigningKey, #[values("iat", "nbf", "wallet_link")] claim: &str) {
        let mut claims = WiaClaims::new(
            &PublicKeyRef::from(holder_key.verifying_key()),
            ISS.to_owned(),
            WALLET_CLIENT_ID.to_owned(),
            (Utc::now() + Duration::hours(1)).into(),
            WiaWalletInfo::new_mock(),
            TimeBoundedStatusClaim::new_mock(),
            &MockTimeGenerator::default(),
        )
        .unwrap();
        claims.wallet_info.wallet_link = Some("https://wallet.example.com/".parse().unwrap());

        assert_optional_claim(&claims, claim);
    }

    #[test]
    fn wia_pop_claims_optional_claim() {
        let claims = WiaPopClaims {
            iss: WALLET_CLIENT_ID.to_owned(),
            aud: AUD.to_owned(),
            iat: Utc::now().into(),
            jti: "jti".to_owned(),
            challenge: Some(Nonce::new_random()),
        };

        assert_optional_claim(&claims, "challenge");
    }

    #[rstest]
    fn verify_valid(ca: Ca, holder_key: SigningKey, #[values(Some(Nonce::new_random()), None)] nonce: Option<Nonce>) {
        let disclosure = make_wia_disclosure(&ca, &holder_key, nonce.clone());
        let (_, verified_nonce) = disclosure
            .verify(&ca.to_trust_anchors(), AUD, [WALLET_CLIENT_ID], None)
            .unwrap();

        assert_eq!(nonce, verified_nonce);
    }

    #[rstest]
    fn verify_pop_signed_with_wrong_key(ca: Ca, holder_key: SigningKey) {
        let wia_keypair = ca.generate_wia_mock().unwrap();
        let wrong_key = SigningKey::generate();
        let disclosure = WiaDisclosure::new(
            make_wia(
                &wia_keypair,
                &PublicKeyRef::from(holder_key.verifying_key()),
                &MockTimeGenerator::default(),
            ),
            make_pop(&wrong_key, None, AUD),
        );
        let error = disclosure
            .verify(&ca.to_trust_anchors(), AUD, [WALLET_CLIENT_ID], None)
            .unwrap_err();
        assert_matches!(error, WiaVerificationError::JwtVerify(_));
    }

    #[rstest]
    fn verify_pop_wrong_audience(ca: Ca, holder_key: SigningKey) {
        let wia_keypair = ca.generate_wia_mock().unwrap();
        let disclosure = WiaDisclosure::new(
            make_wia(
                &wia_keypair,
                &PublicKeyRef::from(holder_key.verifying_key()),
                &MockTimeGenerator::default(),
            ),
            make_pop(&holder_key, None, "https://wrong.example.com/"),
        );
        let error = disclosure
            .verify(&ca.to_trust_anchors(), AUD, [WALLET_CLIENT_ID], None)
            .unwrap_err();
        assert_matches!(error, WiaVerificationError::JwtVerify(_));
    }

    #[rstest]
    fn verify_unaccepted_wallet_client_id(ca: Ca, holder_key: SigningKey) {
        let disclosure = make_wia_disclosure(&ca, &holder_key, None);
        let error = disclosure
            .verify(&ca.to_trust_anchors(), AUD, ["other-client"], None)
            .unwrap_err();
        assert_matches!(error, WiaVerificationError::JwtVerify(_));
    }

    #[rstest]
    fn verify_wia_not_yet_valid(ca: Ca, holder_key: SigningKey) {
        let wia_keypair = ca.generate_wia_mock().unwrap();
        let disclosure = WiaDisclosure::new(
            make_wia(
                &wia_keypair,
                &PublicKeyRef::from(holder_key.verifying_key()),
                &MockTimeGenerator::new(Utc::now() + TimeDelta::weeks(1)), // WIA will be valid in a week from now
            ),
            make_pop(&holder_key, None, AUD),
        );
        let error = disclosure
            .verify(&ca.to_trust_anchors(), AUD, [WALLET_CLIENT_ID], None)
            .unwrap_err();
        assert_matches!(
            error,
            WiaVerificationError::JwtVerify(JwtX5cVerifyError::JwtVerify(JwtVerifyError::Validation(error)))
                if *error.kind() == ValidationErrorKind::ImmatureSignature
        );
    }

    #[rstest]
    fn verify_correct_client_id(ca: Ca, holder_key: SigningKey) {
        let disclosure = make_wia_disclosure(&ca, &holder_key, None);
        disclosure
            .verify(&ca.to_trust_anchors(), AUD, [WALLET_CLIENT_ID], Some(WALLET_CLIENT_ID))
            .unwrap();
    }

    #[rstest]
    fn verify_incorrect_client_id(ca: Ca, holder_key: SigningKey) {
        let disclosure = make_wia_disclosure(&ca, &holder_key, None);
        let error = disclosure
            .verify(&ca.to_trust_anchors(), AUD, [WALLET_CLIENT_ID], Some("wrong-client-id"))
            .unwrap_err();
        assert_matches!(error, WiaVerificationError::IncorrectSub(found, expected)
            if found == WALLET_CLIENT_ID && expected == "wrong-client-id");
    }
}

use std::time::Duration;

use chrono::DateTime;
use chrono::Utc;
use chrono::serde::ts_seconds;
use crypto::keys::CredentialEcdsaKey;
use crypto::keys::EcdsaKey;
use crypto::wscd::DisclosureWscd;
use derive_more::Display;
use derive_more::FromStr;
use jwt::Algorithm;
use jwt::JwtTyp;
use jwt::JwtValidation;
use jwt::SignedJwt;
use jwt::UnverifiedJwt;
use jwt::VerifiedJwt;
use jwt::confirmation::ConfirmationClaim;
use jwt::nonce::Nonce;
use serde::Deserialize;
use serde::Serialize;
use utils::generator::Generator;
use utils::vec_at_least;
use utils::vec_at_least::IntoNonEmptyIterator;
use utils::vec_at_least::NonEmptyIterator;
use utils::vec_at_least::VecNonEmpty;

use crate::error::KeyBindingError;
use crate::error::SigningError;
use crate::hasher::Hasher;
use crate::sd_jwt::SdJwtClaims;
use crate::sd_jwt::VerifiedSdJwt;
use crate::sd_jwt::first_not_allowed;

// <https://www.ietf.org/archive/id/draft-ietf-oauth-selective-disclosure-jwt-22.html#section-4.3-3.1.2.1>
pub const KB_JWT_HEADER_TYP: &str = "kb+jwt";

impl JwtTyp for KeyBindingJwtClaims {
    const TYP: &'static str = KB_JWT_HEADER_TYP;
}

/// Verification options for KB-JWT verification:
/// - `expected_aud`: audience to enforce,
/// - `expected_nonce`: nonce to match,
/// - `iat_leeway`: allowed leeway when verifying `iat` with the current time,
/// - `iat_acceptance_window`: allowed duration after `iat`.
pub struct KbVerificationOptions<'a> {
    pub expected_aud: &'a str,
    pub expected_nonce: &'a Nonce,
    pub iat_leeway: Duration,
    pub iat_acceptance_window: Duration,
}

/// Representation of a [KB-JWT](https://www.ietf.org/archive/id/draft-ietf-oauth-selective-disclosure-jwt-12.html#name-key-binding-jwt).
///
/// Implemented as a wrapper around `UnverifiedJwt`. Can be verified using `into_verified`.
#[derive(Debug, Clone, PartialEq, Eq, Display, FromStr, Serialize, Deserialize)]
pub struct UnverifiedKeyBindingJwt(UnverifiedJwt<KeyBindingJwtClaims>);

/// Verified KB-JWT (claims parsed and signature validated).
pub type VerifiedKeyBindingJwt = VerifiedJwt<KeyBindingJwtClaims>;

/// Freshly signed KB-JWT.
pub type SignedKeyBindingJwt = SignedJwt<KeyBindingJwtClaims>;

impl UnverifiedKeyBindingJwt {
    /// Verifies the KB-JWT by checking the signature using the provided public key and validation options.
    ///
    /// Additionally;
    /// - rejects an `alg` that is not in `accepted_algorithms`
    /// - enforces expected `aud`
    /// - verifies expected `nonce`
    /// - checks that `iat` is within the acceptance window (with leeway),
    ///
    /// <https://www.ietf.org/archive/id/draft-ietf-oauth-selective-disclosure-jwt-12.html#section-8.3-4.5.1>
    pub fn into_verified(
        self,
        cnf: &ConfirmationClaim,
        accepted_algorithms: &[Algorithm],
        kb_verification_options: &KbVerificationOptions,
        time: &impl Generator<DateTime<Utc>>,
    ) -> Result<VerifiedKeyBindingJwt, KeyBindingError> {
        let validation = kb_jwt_validation(kb_verification_options.expected_aud, accepted_algorithms)?;
        let verified = self.0.into_verified_with_cnf(cnf, validation)?;

        let payload = verified.payload();
        if payload.nonce != *kb_verification_options.expected_nonce {
            return Err(KeyBindingError::NonceMismatch(payload.nonce.clone()));
        };

        let now = time.generate();
        let leeway = kb_verification_options.iat_leeway;
        let acceptance_window = kb_verification_options.iat_acceptance_window;
        if !(payload.iat - leeway <= now && now <= payload.iat + leeway + acceptance_window) {
            return Err(KeyBindingError::InvalidSignatureTimestamp {
                iat: payload.iat,
                acceptance_window,
                leeway,
                current_time: now,
            });
        };

        Ok(verified)
    }

    pub fn from_signed(signed: SignedKeyBindingJwt) -> Self {
        Self(signed.into())
    }
}

fn kb_jwt_validation(expected_aud: &str, accepted_algorithms: &[Algorithm]) -> Result<JwtValidation, KeyBindingError> {
    if let Some(algorithm) = first_not_allowed(accepted_algorithms) {
        return Err(KeyBindingError::AlgorithmNotAllowed(algorithm));
    }

    let mut validation = JwtValidation::default_with_algorithms(accepted_algorithms);
    validation.dont_validate_exp();
    validation.require_aud(expected_aud);
    Ok(validation)
}

/// Builder-style struct to ease the creation of a [`SignedKeyBindingJwt`].
#[derive(Debug, Clone)]
pub struct KeyBindingJwtBuilder {
    aud: String,
    nonce: Nonce,
}

impl KeyBindingJwtBuilder {
    pub fn new(aud: String, nonce: Nonce) -> Self {
        Self { aud, nonce }
    }

    fn sd_hash_for_sd_jwt<C: SdJwtClaims, H>(sd_jwt: &VerifiedSdJwt<C, H>) -> Result<String, KeyBindingError> {
        let hasher = sd_jwt.claims()._sd_alg().unwrap_or_default().hasher()?;

        let sd_hash = hasher.encoded_digest(&sd_jwt.to_string());

        Ok(sd_hash)
    }

    /// Builds an [`KeyBindingJwt`] from the data provided to builder.
    pub(crate) async fn finish<C: SdJwtClaims, H>(
        self,
        sd_jwt: &VerifiedSdJwt<C, H>,
        signing_key: &impl EcdsaKey,
        time: &impl Generator<DateTime<Utc>>,
    ) -> Result<SignedKeyBindingJwt, KeyBindingError> {
        let sd_hash = Self::sd_hash_for_sd_jwt(sd_jwt)?;

        let claims = KeyBindingJwtClaims {
            iat: time.generate(),
            aud: self.aud,
            nonce: self.nonce,
            sd_hash,
        };

        let signed_jwt = SignedJwt::sign(&claims, signing_key).await?;
        Ok(signed_jwt)
    }

    /// Builds several [`KeyBindingJwt`]s from the data provided by one builder, using the WSCD.
    pub(crate) async fn finish_multiple<C, H, K, W>(
        self,
        sd_jwts_and_keys: &VecNonEmpty<(VerifiedSdJwt<C, H>, K)>,
        wscd: &W,
        time: &impl Generator<DateTime<Utc>>,
    ) -> Result<VecNonEmpty<SignedKeyBindingJwt>, SigningError>
    where
        C: SdJwtClaims,
        W: DisclosureWscd<Key = K>,
        K: CredentialEcdsaKey,
    {
        // Create a `KeyBindingJwtClaims` for each `SdJwt`, based on the contents of the builder and combine it with the
        // provided key.
        let iat = time.generate();

        let sd_jwt_count = sd_jwts_and_keys.len();
        let payloads_and_keys: VecNonEmpty<_> = sd_jwts_and_keys
            .into_nonempty_iter()
            .zip(vec_at_least::repeat_n(self, sd_jwt_count))
            .map(|((sd_jwt, key), builder)| {
                let KeyBindingJwtBuilder { aud, nonce } = builder;
                let sd_hash = Self::sd_hash_for_sd_jwt(sd_jwt)?;

                let claims = KeyBindingJwtClaims {
                    iat,
                    aud,
                    nonce,
                    sd_hash,
                };

                Ok((claims, key))
            })
            .collect::<Result<VecNonEmpty<_>, KeyBindingError>>()?;

        // Create JWTs from all of these by having the WSCD sign the `KeyBindingJwtClaims` values.
        let signed_jwts = SignedJwt::sign_multiple(
            payloads_and_keys.nonempty_iter().map(|(payload, key)| (payload, *key)),
            wscd,
        )
        .await?;

        Ok(signed_jwts)
    }
}

/// Claims set for key binding JWT.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct KeyBindingJwtClaims {
    #[serde(with = "ts_seconds")]
    pub iat: DateTime<Utc>,
    pub aud: String,
    pub nonce: Nonce,
    pub sd_hash: String,
}

#[cfg(test)]
mod test {
    use std::assert_matches;

    use base64::Engine;
    use base64::prelude::*;
    use chrono::TimeZone;
    use chrono::Utc;
    use crypto::keys::AsPublicKeyRef;
    use crypto::keys::PublicKey;
    use crypto::mock_remote::DisclosureMockRemoteWscd;
    use crypto::mock_remote::MockRemoteEcdsaKey;
    use crypto::server_keys::generate::Ca;
    use futures::FutureExt;
    use itertools::Itertools;
    use jwt::SignedJwt;
    use jwt::error::JwtVerifyError;
    use p256::ecdsa::SigningKey;
    use p256::elliptic_curve::Generate;
    use p384::pkcs8::EncodePrivateKey;
    use rstest::rstest;
    use serde_json::json;
    use utils::generator::mock::MockTimeGenerator;
    use utils::vec_at_least::IntoNonEmptyIterator;
    use utils::vec_at_least::NonEmptyIterator;
    use utils::vec_nonempty;

    use super::*;
    use crate::builder::SdJwtBuilder;
    use crate::hasher::Hasher;
    use crate::hasher::Sha256Hasher;
    use crate::sd_jwt::SdJwtVcClaims;

    async fn example_kb_jwt(signing_key: &SigningKey) -> SignedJwt<KeyBindingJwtClaims> {
        example_kb_jwt_with_iat(
            signing_key,
            Utc::now() - Duration::from_secs(2 * 24 * 60 * 60), // 2 days ago
        )
        .await
    }

    fn example_kb_jwt_claims(iat: DateTime<Utc>) -> KeyBindingJwtClaims {
        KeyBindingJwtClaims {
            iat,
            aud: String::from("aud"),
            nonce: Nonce::from(String::from("abc123")),
            sd_hash: String::from("sd_hash"),
        }
    }

    async fn example_kb_jwt_with_iat(signing_key: &SigningKey, iat: DateTime<Utc>) -> SignedJwt<KeyBindingJwtClaims> {
        SignedJwt::sign(&example_kb_jwt_claims(iat), signing_key).await.unwrap()
    }

    /// Verifies `kb_jwt` against the `aud` and `nonce` of [`example_kb_jwt_claims`].
    fn verify_example_kb_jwt(
        kb_jwt: &str,
        public_key: &impl AsPublicKeyRef,
        accepted_algorithms: &[Algorithm],
    ) -> Result<VerifiedKeyBindingJwt, KeyBindingError> {
        kb_jwt.parse::<UnverifiedKeyBindingJwt>().unwrap().into_verified(
            &ConfirmationClaim::try_from_public_key(public_key).unwrap(),
            accepted_algorithms,
            &KbVerificationOptions {
                expected_aud: "aud",
                expected_nonce: &Nonce::from(String::from("abc123")),
                iat_leeway: Duration::ZERO,
                iat_acceptance_window: Duration::from_secs(3 * 24 * 60 * 60),
            },
            &MockTimeGenerator::default(),
        )
    }

    fn header_and_payload_values_for_kb_jwt(
        signed_jwt: &SignedKeyBindingJwt,
    ) -> (serde_json::Value, serde_json::Value) {
        signed_jwt
            .as_ref()
            .signed_slice()
            .split('.')
            .map(|base64| {
                let json = String::try_from(BASE64_URL_SAFE_NO_PAD.decode(base64).unwrap()).unwrap();

                serde_json::from_str::<serde_json::Value>(&json).unwrap()
            })
            .collect_tuple()
            .unwrap()
    }

    #[test]
    fn test_key_binding_jwt_builder() {
        let sd_jwt = VerifiedSdJwt::spec_sd_jwt_vc();

        let signing_key = SigningKey::generate();
        let hasher = Sha256Hasher;

        let time = MockTimeGenerator::new(Utc::now());

        let kb_jwt = KeyBindingJwtBuilder::new(String::from("receiver"), Nonce::from(String::from("abc123")))
            .finish(&sd_jwt, &signing_key, &time)
            .now_or_never()
            .unwrap()
            .expect("signing a KeyBindingJwt should succeed");

        let (header, payload) = header_and_payload_values_for_kb_jwt(&kb_jwt);

        let expected_header = json!({
            "typ": "kb+jwt",
            "alg": Algorithm::ES256
        });

        let sd_hash = hasher.encoded_digest(sd_jwt.to_string().as_str());
        let expected_payload = json!({
            "iat": time.generate().timestamp(),
            "aud": "receiver",
            "nonce": "abc123",
            "sd_hash": sd_hash,
        });

        assert_eq!(header, expected_header);
        assert_eq!(payload, expected_payload);
    }

    #[test]
    fn test_key_binding_jwt_builder_multi() {
        let ca = Ca::generate_issuer_mock_ca().unwrap();
        let issuer_keypair = ca.generate_issuer_mock().unwrap();
        let key1 = MockRemoteEcdsaKey::new_random("key1".to_string());
        let key2 = MockRemoteEcdsaKey::new_random("key2".to_string());
        let wscd = DisclosureMockRemoteWscd::new(vec![key1.clone(), key2.clone()]);

        let iat = Utc::now();
        let mock_time = MockTimeGenerator::new(iat);

        let sd_jwts_and_keys = vec_nonempty![("Doe", key1), ("Deer", key2)]
            .into_nonempty_iter()
            .map(|(family_name, key)| {
                // Create a minimal SD-JWT that contains the holder verifying key as JWK.
                let sd_jwt = SdJwtBuilder::new(SdJwtVcClaims::example_from_json(
                    key.verifying_key(),
                    json!({ "family_name": family_name}),
                    &mock_time,
                ))
                .finish(&issuer_keypair)
                .now_or_never()
                .unwrap()
                .unwrap()
                .into_verified();

                (sd_jwt, key)
            })
            .collect();

        let kb_jwts = KeyBindingJwtBuilder::new(String::from("receiver"), Nonce::from(String::from("abc123")))
            .finish_multiple(&sd_jwts_and_keys, &wscd, &mock_time)
            .now_or_never()
            .unwrap()
            .expect("signing multiple KeyBindingJwt values using WSCD should succeed");

        let hasher = Sha256Hasher;

        for (sd_jwt, kb_jwt) in sd_jwts_and_keys
            .iter()
            .zip_eq(kb_jwts.iter())
            .map(|((sd_jwt, _), kb_jwt)| (sd_jwt, kb_jwt))
        {
            let (header, payload) = header_and_payload_values_for_kb_jwt(kb_jwt);

            let expected_header = json!({
                "typ": "kb+jwt",
                "alg": Algorithm::ES256
            });

            let sd_hash = hasher.encoded_digest(sd_jwt.to_string().as_str());
            let expected_payload = json!({
                "iat": iat.timestamp(),
                "aud": "receiver",
                "nonce": "abc123",
                "sd_hash": sd_hash,
            });

            assert_eq!(header, expected_header);
            assert_eq!(payload, expected_payload);
        }
    }

    #[tokio::test]
    async fn test_parse_should_validate() {
        let signing_key = SigningKey::generate();
        let kb_jwt = example_kb_jwt(&signing_key).await.to_string();

        verify_example_kb_jwt(
            &kb_jwt,
            signing_key.verifying_key(),
            crate::sd_jwt::ALLOWED_ALGORITHMS.as_slice(),
        )
        .unwrap();
    }

    #[tokio::test]
    async fn test_parse_should_reject_algorithm_that_is_not_accepted() {
        let signing_key = SigningKey::generate();
        let kb_jwt = example_kb_jwt(&signing_key).await.to_string();

        let error = verify_example_kb_jwt(&kb_jwt, signing_key.verifying_key(), &[Algorithm::ES384])
            .expect_err("a KB-JWT signed with an algorithm that is not accepted should be rejected");

        assert_matches!(
            error,
            KeyBindingError::JwtVerify(JwtVerifyError::Validation(error))
                if *error.kind() == jsonwebtoken::errors::ErrorKind::InvalidAlgorithm
        );
    }

    #[tokio::test]
    async fn test_parse_should_error_when_accepting_algorithm_that_is_not_allowed() {
        let signing_key = SigningKey::generate();
        let kb_jwt = example_kb_jwt(&signing_key).await.to_string();

        let error = verify_example_kb_jwt(
            &kb_jwt,
            signing_key.verifying_key(),
            &[Algorithm::ES256, Algorithm::EdDSA],
        )
        .expect_err("accepting an algorithm that is not allowed should be an error");

        assert_matches!(error, KeyBindingError::AlgorithmNotAllowed(Algorithm::EdDSA));
    }

    #[test]
    fn test_parse_should_accept_es384_when_accepted() {
        let signing_key = p384::ecdsa::SigningKey::generate();
        let encoding_key = jsonwebtoken::EncodingKey::from_ec_der(signing_key.to_pkcs8_der().unwrap().as_bytes());
        let header = jwt::Header {
            typ: Some(KB_JWT_HEADER_TYP.to_owned()),
            ..jwt::Header::new(Algorithm::ES384)
        };
        let claims = example_kb_jwt_claims(Utc::now() - Duration::from_secs(2 * 24 * 60 * 60));
        let kb_jwt = jsonwebtoken::encode(&header, &claims, &encoding_key).unwrap();

        verify_example_kb_jwt(
            &kb_jwt,
            &PublicKey::ESP384(*signing_key.verifying_key()),
            &[Algorithm::ES384],
        )
        .expect("a KB-JWT signed with an accepted algorithm should be accepted");
    }

    #[rstest]
    #[case::not_yet_valid(1000, Duration::from_secs(5), 994, Duration::from_secs(500), false)]
    #[case::valid_in_leeway(1000, Duration::from_secs(5), 995, Duration::from_secs(500), true)]
    #[case::valid(1000, Duration::from_secs(5), 1200, Duration::from_secs(500), true)]
    #[case::valid_atwindow_boundary(1000, Duration::from_secs(5), 1505, Duration::from_secs(500), true)]
    #[case::expired(1000, Duration::from_secs(5), 1506, Duration::from_secs(500), false)]
    #[tokio::test]
    async fn test_parse_and_verify_iat(
        #[case] iat_epoch: i64,
        #[case] iat_leeway: Duration,
        #[case] now_epoch: i64,
        #[case] iat_acceptance_window: Duration,
        #[case] expected_valid: bool,
    ) {
        let signing_key = SigningKey::generate();

        let iat_generator = MockTimeGenerator::new(Utc.timestamp_opt(iat_epoch, 0).unwrap());
        let iat = iat_generator.generate();

        let now_generator = MockTimeGenerator::new(Utc.timestamp_opt(now_epoch, 0).unwrap());

        let jwt_str = example_kb_jwt_with_iat(&signing_key, iat).await.to_string();

        let verify_timestamp = |iat: DateTime<Utc>, window: Duration, leeway: Duration, current_time: DateTime<Utc>| {
            window == iat_acceptance_window
                && leeway == iat_leeway
                && iat == iat_generator.generate()
                && current_time == now_generator.generate()
        };

        let kb_verification_options = KbVerificationOptions {
            expected_aud: "aud",
            expected_nonce: &Nonce::from("abc123".to_string()),
            iat_leeway,
            iat_acceptance_window,
        };

        let result = jwt_str.parse::<UnverifiedKeyBindingJwt>().unwrap().into_verified(
            &ConfirmationClaim::try_from_public_key(signing_key.verifying_key()).unwrap(),
            crate::sd_jwt::ALLOWED_ALGORITHMS.as_slice(),
            &kb_verification_options,
            &now_generator,
        );

        if expected_valid {
            let _verified_jwt = result.unwrap();
        } else {
            let err = result.unwrap_err();
            assert_matches!(err, KeyBindingError::InvalidSignatureTimestamp{ iat, acceptance_window, leeway, current_time }
                        if verify_timestamp(iat, acceptance_window, leeway, current_time));
        }
    }

    #[tokio::test]
    async fn test_parse_should_error_for_wrong_nonce() {
        let signing_key = SigningKey::generate();

        let jwt_str = example_kb_jwt(&signing_key).await.to_string();

        let kb_verification_options = KbVerificationOptions {
            expected_aud: "aud",
            expected_nonce: &Nonce::from("def456".to_string()),
            iat_leeway: Duration::ZERO,
            iat_acceptance_window: Duration::from_secs(3 * 24 * 60 * 60),
        };

        let err = jwt_str
            .parse::<UnverifiedKeyBindingJwt>()
            .unwrap()
            .into_verified(
                &ConfirmationClaim::try_from_public_key(signing_key.verifying_key()).unwrap(),
                crate::sd_jwt::ALLOWED_ALGORITHMS.as_slice(),
                &kb_verification_options,
                &MockTimeGenerator::default(),
            )
            .expect_err("should fail validation");
        assert_matches!(
            err,
            KeyBindingError::NonceMismatch(actual) if actual.as_ref() == "abc123"
        );
    }

    #[tokio::test]
    async fn test_parse_should_error_for_invalid_audience() {
        let signing_key = SigningKey::generate();

        let kb_verification_options = KbVerificationOptions {
            expected_aud: "other_aud",
            expected_nonce: &Nonce::from("abc123".to_string()),
            iat_leeway: Duration::ZERO,
            iat_acceptance_window: Duration::from_secs(3 * 24 * 60 * 60),
        };

        let jwt_str = example_kb_jwt(&signing_key).await.to_string();
        let err = jwt_str
            .parse::<UnverifiedKeyBindingJwt>()
            .unwrap()
            .into_verified(
                &ConfirmationClaim::try_from_public_key(signing_key.verifying_key()).unwrap(),
                crate::sd_jwt::ALLOWED_ALGORITHMS.as_slice(),
                &kb_verification_options,
                &MockTimeGenerator::default(),
            )
            .expect_err("should fail validation");
        assert_matches!(
            err,
            KeyBindingError::JwtVerify(JwtVerifyError::Validation(error))
                if *error.kind() == jsonwebtoken::errors::ErrorKind::InvalidAudience
        );
    }
}

use std::borrow::Cow;
use std::collections::HashMap;
use std::marker::PhantomData;
use std::str::FromStr;
use std::sync::LazyLock;
use std::time::Duration;

use base64::prelude::*;
use chrono::DateTime;
use chrono::Utc;
use crypto::keys::AsPublicKeyRef;
use crypto::keys::CredentialEcdsaKey;
use crypto::keys::EcdsaKey;
use crypto::keys::PublicKey;
use crypto::keys::PublicKeyRef;
use crypto::kid::Kid;
use crypto::kid::VerifyingKeyWithKid;
use crypto::server_keys::KeyPair;
use crypto::trust_anchor::TrustAnchors;
use crypto::wscd::DisclosureWscd;
use crypto::x509::BorrowingCertificate;
use crypto::x509::CertificateExtendedKeyUsage;
use crypto::x509::crl::CertificateCrlVerificationError;
use crypto::x509::crl::CertificateCrlVerifier;
use crypto::x509::crl::CrlFetcher;
use derive_more::AsRef;
use derive_more::Display;
use derive_more::From;
use ecdsa::elliptic_curve::AffinePoint;
use ecdsa::elliptic_curve::CurveArithmetic;
use ecdsa::elliptic_curve::FieldBytesSize;
use ecdsa::elliptic_curve::sec1;
use error_category::ErrorCategory;
use itertools::Itertools;
use jsonwebtoken::Algorithm;
use jsonwebtoken::AlgorithmFamily;
use jsonwebtoken::DecodingKey;
use jsonwebtoken::Header;
use jsonwebtoken::Validation;
use jsonwebtoken::jwk::Jwk;
use jsonwebtoken::jwk::JwkSet;
use p256::ecdsa::Signature;
use rsa::traits::PublicKeyParts;
use serde::Deserialize;
use serde::Deserializer;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_with::DeserializeFromStr;
use serde_with::SerializeDisplay;
use serde_with::serde_as;
use utils::generator::Generator;
use utils::vec_at_least::IntoNonEmptyIterator;
use utils::vec_at_least::NonEmptyIterator;
use utils::vec_at_least::VecNonEmpty;
use utils::vec_nonempty;

use crate::confirmation::ConfirmationClaim;
use crate::error::JwkConversionError;
use crate::error::JwtParseError;
use crate::error::JwtSignError;
use crate::error::JwtVerifyError;
use crate::error::JwtX5cVerifyError;
use crate::headers::DEFAULT_JWT_TYP;
use crate::headers::HeaderWithJwk;
use crate::headers::HeaderWithKid;
use crate::headers::HeaderWithTyp;
use crate::headers::HeaderWithX5c;
use crate::jwk::jwk_to_public_key;

/// A JWT/JWS in its unverified state, generic over payload `T` and header `H`.
///
/// Implements `Serialize` and `Deserialize` via `Display` and `FromStr`. To be used to receive a JWT over an untrusted
/// channel.
///
/// - Use one of the `parse_and_verify_*` methods to cryptographically verify the signature and parse the header and
///   payload, yielding a payload `T` and header `H`. Which one to use depends on where the public key comes from, e.g.
///   [`UnverifiedJwt::parse_and_verify_against_trust_anchors`] for an X.509 certificate in the header,
///   [`UnverifiedJwt::parse_and_verify_with_jwk`] for a JWK in the header, [`UnverifiedJwt::parse_and_verify_by_kid`]
///   for a key looked up by `kid` or [`UnverifiedJwt::parse_and_verify_with_cnf`] for a key from a `cnf` claim.
/// - Use the corresponding `into_verified_*` methods to verify the signature, parse the JWT and obtain a
///   [`VerifiedJwt<T, H>`].
/// - Use [`UnverifiedJwt::dangerous_parse_unverified`] only when reading from a trusted source (e.g., a database or
///   config) where signature verification has already been performed earlier.
///
/// # Example
/// ```rust
/// # use jwt::JwtTyp;
/// # use jwt::UnverifiedJwt;
/// # use serde::Deserialize;
///
/// #[derive(Deserialize)]
/// struct Claims {
///     name: String,
/// }
///
/// impl JwtTyp for Claims {}
///
/// let jwt: UnverifiedJwt<Claims> = "eyJhbGciOiJFUzI1NiIsInR5cCI6Imp3ZCJ9.eyJuYW1lIjoiYWxpY2UifQ.signature".parse()?;
///
/// // Note: dangerous_parse_unverified should only be used when the source is trusted.
/// let (_, payload) = jwt.dangerous_parse_unverified()?;
/// assert_eq!(payload.name, "alice");
///
/// # Ok::<(), anyhow::Error>(())
/// ```
#[derive(derive_more::Debug, PartialEq, Eq, Display, SerializeDisplay, DeserializeFromStr)]
#[display("{serialization}")]
pub struct UnverifiedJwt<T, H = HeaderWithTyp> {
    serialization: String,

    payload_end: usize,

    _jwt_type: PhantomData<(T, H)>,
}

impl<T, H> Clone for UnverifiedJwt<T, H> {
    fn clone(&self) -> Self {
        Self {
            serialization: self.serialization.clone(),
            payload_end: self.payload_end,
            _jwt_type: PhantomData,
        }
    }
}

impl<T, H> FromStr for UnverifiedJwt<T, H> {
    type Err = JwtParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let s = s.trim_ascii_end();
        let payload_end = s.rfind(".").ok_or(JwtParseError::UnexpectedNumberOfParts(1))?;

        Ok(Self {
            serialization: s.to_owned(),
            payload_end,
            _jwt_type: PhantomData,
        })
    }
}

impl<T, H> From<VerifiedJwt<T, H>> for UnverifiedJwt<T, H> {
    fn from(value: VerifiedJwt<T, H>) -> Self {
        value.jwt
    }
}

impl<T, H> UnverifiedJwt<T, H> {
    pub fn serialization(&self) -> &str {
        &self.serialization
    }

    pub fn into_serialization(self) -> String {
        self.serialization
    }

    pub fn signed_slice(&self) -> &str {
        &self.serialization[..self.payload_end]
    }
}

impl<T, H: DeserializeOwned> UnverifiedJwt<T, H> {
    pub fn dangerous_parse_header_unverified(&self) -> Result<H, JwtParseError> {
        let header_end = self
            .signed_slice()
            .find(".")
            .ok_or(JwtParseError::UnexpectedNumberOfParts(2))?;
        let header: H = serde_json::from_slice(
            &BASE64_URL_SAFE_NO_PAD
                .decode(&self.serialization[..header_end])
                .map_err(JwtParseError::Base64Error)?,
        )
        .map_err(JwtParseError::JsonParsing)?;
        Ok(header)
    }
}

impl<T: DeserializeOwned, H: DeserializeOwned> UnverifiedJwt<T, H> {
    /// Dangerously parse the header and payload without verifying the signature.
    ///
    /// Only use this when the source is trusted and the token was validated earlier.
    pub fn dangerous_parse_unverified(&self) -> Result<(H, T), JwtParseError> {
        let parts = self.serialization.split('.').collect_vec();
        if parts.len() != 3 {
            return Err(JwtParseError::UnexpectedNumberOfParts(parts.len()));
        }

        let header: H = serde_json::from_slice(
            &BASE64_URL_SAFE_NO_PAD
                .decode(parts[0])
                .map_err(JwtParseError::Base64Error)?,
        )
        .map_err(JwtParseError::JsonParsing)?;
        let payload: T = serde_json::from_slice(
            &BASE64_URL_SAFE_NO_PAD
                .decode(parts[1])
                .map_err(JwtParseError::Base64Error)?,
        )
        .map_err(JwtParseError::JsonParsing)?;

        Ok((header, payload))
    }
}

impl<T, H: DeserializeOwned> UnverifiedJwt<T, HeaderWithX5c<H>> {
    fn extract_x5c_certificates(&self) -> Result<VecNonEmpty<BorrowingCertificate>, JwtX5cVerifyError> {
        let header = self
            .dangerous_parse_header_unverified()
            .map_err(JwtVerifyError::ParseError)
            .map_err(JwtX5cVerifyError::JwtVerify)?;
        Ok(header.x5c)
    }
}

impl<T, H: DeserializeOwned> UnverifiedJwt<T, HeaderWithJwk<H>> {
    fn extract_jwk(&self) -> Result<Jwk, JwtParseError> {
        let header = self.dangerous_parse_header_unverified()?;
        Ok(header.jwk)
    }
}

impl<T, H: DeserializeOwned> UnverifiedJwt<T, HeaderWithKid<H>> {
    fn extract_kid(&self) -> Result<String, JwtParseError> {
        let header = self.dangerous_parse_header_unverified()?;
        Ok(header.kid)
    }
}

impl<T, H, E> UnverifiedJwt<T, H>
where
    T: DeserializeOwned + JwtTyp,
    H: TryFrom<Header, Error = E>,
    E: std::error::Error + Send + Sync + 'static,
{
    /// Verify the JWT using the provided public key and `validation`, then deserialize header and payload.
    ///
    /// - Enforces `JwtTyp::TYP` on the header `typ` value.
    /// - Returns `(header, payload)` on success.
    ///
    /// This is deliberately private: callers outside of this module should use one of the public methods that
    /// establish where the public key comes from.
    fn parse_and_verify(
        &self,
        pubkey: impl AsRef<DecodingKey>,
        validation: impl AsRef<Validation>,
    ) -> Result<(H, T), JwtVerifyError> {
        let token_data = jsonwebtoken::decode::<T>(&self.serialization, pubkey.as_ref(), validation.as_ref())
            .map_err(JwtVerifyError::Validation)?;

        T::is_valid_typ(token_data.header.typ.as_deref())?;

        Ok((
            token_data
                .header
                .try_into()
                .map_err(|e| JwtVerifyError::ParseError(JwtParseError::HeaderConversion(Box::new(e))))?,
            token_data.claims,
        ))
    }
}

#[cfg(any(test, feature = "test"))]
impl<T, H, E> UnverifiedJwt<T, H>
where
    T: DeserializeOwned + JwtTyp,
    H: TryFrom<Header, Error = E>,
    E: std::error::Error + Send + Sync + 'static,
{
    /// Verify the JWT using a bare public key and return a `VerifiedJwt<T, H>`, for use in tests and examples.
    pub fn into_verified(
        self,
        pubkey: &impl AsPublicKeyRef,
        validation: JwtValidation,
    ) -> Result<VerifiedJwt<T, H>, JwtVerifyError> {
        let decoding_key =
            JwtDecodingKey::try_from(pubkey.as_public_key_ref()).map_err(JwtVerifyError::UnsupportedPublicKey)?;
        let validation = validation.into_validation(pubkey);
        let (header, payload) = self.parse_and_verify(decoding_key, validation)?;

        Ok(VerifiedJwt {
            header,
            payload,
            jwt: self,
        })
    }
}

impl<T, H, E> UnverifiedJwt<T, H>
where
    T: DeserializeOwned + JwtTyp,
    H: TryFrom<Header, Error = E>,
    E: std::error::Error + Send + Sync + 'static,
{
    /// Verify the JWT using the public key contained in the provided `cnf` claim, e.g. to verify proof of possession
    /// of the key that an earlier verified JWT was bound to.
    pub fn parse_and_verify_with_cnf(
        &self,
        cnf: &ConfirmationClaim,
        validation: JwtValidation,
    ) -> Result<(H, T), JwtVerifyError> {
        let pubkey = cnf
            .try_to_public_key()
            .map_err(JwtParseError::Jwk)
            .map_err(JwtVerifyError::ParseError)?;

        let decoding_key = JwtDecodingKey::try_from(&pubkey).map_err(JwtVerifyError::UnsupportedPublicKey)?;
        let validation = validation.into_validation(&pubkey);
        self.parse_and_verify(decoding_key, validation)
    }

    /// Calls `parse_and_verify_with_cnf` and returns a `VerifiedJwt<T, H>`.
    pub fn into_verified_with_cnf(
        self,
        cnf: &ConfirmationClaim,
        validation: JwtValidation,
    ) -> Result<VerifiedJwt<T, H>, JwtVerifyError> {
        let (header, payload) = self.parse_and_verify_with_cnf(cnf, validation)?;

        Ok(VerifiedJwt {
            header,
            payload,
            jwt: self,
        })
    }
}

impl<T, H, E> UnverifiedJwt<T, HeaderWithX5c<H>>
where
    T: DeserializeOwned + JwtTyp,
    H: DeserializeOwned + TryFrom<Header, Error = E>,
    E: std::error::Error + Send + Sync + 'static,
{
    fn parse_and_verify_with_leaf_certificate(
        &self,
        leaf_certificate: &BorrowingCertificate,
        validation: JwtValidation,
    ) -> Result<(HeaderWithX5c<H>, T), JwtX5cVerifyError> {
        let pubkey = leaf_certificate.public_key();
        let decoding_key = JwtDecodingKey::try_from(pubkey)
            .map_err(JwtVerifyError::UnsupportedPublicKey)
            .map_err(JwtX5cVerifyError::JwtVerify)?;
        let validation = validation.into_validation(pubkey);
        self.parse_and_verify(decoding_key, validation)
            .map_err(JwtX5cVerifyError::JwtVerify)
    }

    /// Verify the JWS against the provided trust anchors, using the X.509 certificate(s) present in the `x5c` JWT
    /// header.
    ///
    /// Configured trust anchors present among the intermediate certificates are ignored. The leaf certificate
    /// must not itself be a trust anchor.
    pub fn parse_and_verify_against_trust_anchors(
        &self,
        trust_anchors: &TrustAnchors,
        time: &impl Generator<DateTime<Utc>>,
        certificate_usage: Option<CertificateExtendedKeyUsage>,
        validation: JwtValidation,
    ) -> Result<(HeaderWithX5c<H>, T), JwtX5cVerifyError> {
        let certificates = self.extract_x5c_certificates()?;

        // Verify the certificate chain against the trust anchors.
        let (leaf_cert, intermediate_certs) = certificates.split_first();
        leaf_cert
            .verify(certificate_usage, intermediate_certs, time, trust_anchors)
            .map_err(JwtX5cVerifyError::CertificateValidation)?;

        // The leaf certificate is trusted, we can now use its public key to verify the JWS.
        self.parse_and_verify_with_leaf_certificate(leaf_cert, validation)
    }

    /// Verify the X.509 certificate chain, including fail-closed CRL checking, and then verify the JWS.
    ///
    /// Configured trust anchors present among the intermediate certificates are ignored. The leaf certificate
    /// must not itself be a trust anchor.
    pub async fn parse_and_verify_against_trust_anchors_with_crl(
        &self,
        trust_anchors: &TrustAnchors,
        crl_verifier: &CertificateCrlVerifier<impl CrlFetcher>,
        time: &impl Generator<DateTime<Utc>>,
        certificate_usage: Option<CertificateExtendedKeyUsage>,
        validation: JwtValidation,
    ) -> Result<(HeaderWithX5c<H>, T), JwtX5cVerifyError> {
        let certificates = self.extract_x5c_certificates()?;

        crl_verifier
            .verify_chain(certificates.as_ref(), trust_anchors, certificate_usage, time)
            .await
            .map_err(|error| match error {
                CertificateCrlVerificationError::CertificateVerify(source) => {
                    JwtX5cVerifyError::CertificateValidation(source)
                }
                error => JwtX5cVerifyError::CertificateCrlValidation(error),
            })?;

        self.parse_and_verify_with_leaf_certificate(certificates.first(), validation)
    }

    pub fn into_verified_against_trust_anchors(
        self,
        trust_anchors: &TrustAnchors,
        time: &impl Generator<DateTime<Utc>>,
        certificate_usage: Option<CertificateExtendedKeyUsage>,
        validation: JwtValidation,
    ) -> Result<VerifiedJwt<T, HeaderWithX5c<H>>, JwtX5cVerifyError> {
        let (header, payload) =
            self.parse_and_verify_against_trust_anchors(trust_anchors, time, certificate_usage, validation)?;

        Ok(VerifiedJwt {
            header,
            payload,
            jwt: self,
        })
    }

    pub async fn into_verified_against_trust_anchors_with_crl(
        self,
        trust_anchors: &TrustAnchors,
        crl_verifier: &CertificateCrlVerifier<impl CrlFetcher>,
        time: &impl Generator<DateTime<Utc>>,
        certificate_usage: Option<CertificateExtendedKeyUsage>,
        validation: JwtValidation,
    ) -> Result<VerifiedJwt<T, HeaderWithX5c<H>>, JwtX5cVerifyError> {
        let (header, payload) = self
            .parse_and_verify_against_trust_anchors_with_crl(
                trust_anchors,
                crl_verifier,
                time,
                certificate_usage,
                validation,
            )
            .await?;

        Ok(VerifiedJwt {
            header,
            payload,
            jwt: self,
        })
    }
}

impl<T, H, E> UnverifiedJwt<T, HeaderWithJwk<H>>
where
    T: DeserializeOwned + JwtTyp,
    H: DeserializeOwned + TryFrom<Header, Error = E>,
    E: std::error::Error + Send + Sync + 'static,
{
    /// Verify the JWT against the contained JWK in the header, then return the header, payload and public key used to
    /// verify the JWT.
    pub fn parse_and_verify_with_jwk(
        &self,
        validation: JwtValidation,
    ) -> Result<(HeaderWithJwk<H>, T, PublicKey), JwtVerifyError> {
        let pubkey = jwk_to_public_key(&self.extract_jwk().map_err(JwtVerifyError::ParseError)?)
            .map_err(JwtParseError::Jwk)
            .map_err(JwtVerifyError::ParseError)?;

        let validation = validation.into_validation(&pubkey);
        let decoding_key = JwtDecodingKey::try_from(&pubkey).map_err(JwtVerifyError::UnsupportedPublicKey)?;
        let (header, payload) = self.parse_and_verify(decoding_key, validation)?;

        Ok((header, payload, pubkey))
    }

    /// Verify the JWT against an expected JWK in the header.
    ///
    /// This can, for example, be used to pin a specific key to an earlier session.
    pub fn parse_and_verify_with_expected_jwk(
        &self,
        expected_pubkey: PublicKey,
        validation: impl AsRef<Validation>,
    ) -> Result<(HeaderWithJwk<H>, T), JwtVerifyError> {
        let decoding_key = JwtDecodingKey::try_from(&expected_pubkey).map_err(JwtVerifyError::UnsupportedPublicKey)?;
        let (header, payload) = self.parse_and_verify(decoding_key, validation)?;

        // Compare the specified key against the one in the JWT header
        let contained_key = jwk_to_public_key(&header.jwk)
            .map_err(JwtParseError::Jwk)
            .map_err(JwtVerifyError::ParseError)?;
        if contained_key != expected_pubkey {
            return Err(JwtVerifyError::IncorrectJwkPublicKey(
                Box::new(expected_pubkey),
                Box::new(contained_key),
            ));
        }

        Ok((header, payload))
    }
}

/// Trait for looking up a [`PublicKey`] by key ID (`kid`).
///
/// Implement this for custom key stores to use them with
/// [`UnverifiedJwt::parse_and_verify_by_kid`] and
/// [`UnverifiedJwt::parse_and_verify_with_sub_by_kid`].
pub trait PublicKeyByKid<'a> {
    type Key: 'a + AsPublicKeyRef;
    type Error: std::error::Error + Send + Sync + 'static;

    fn find(&'a self, kid: &str) -> Result<Option<Self::Key>, Self::Error>;
}

impl PublicKeyByKid<'_> for JwkSet {
    type Key = PublicKey;
    type Error = JwkConversionError;

    fn find(&self, kid: &str) -> Result<Option<Self::Key>, Self::Error> {
        self.find(kid).map(jwk_to_public_key).transpose()
    }
}

impl<'a, K> PublicKeyByKid<'a> for HashMap<Kid, K>
where
    K: 'a + AsPublicKeyRef,
{
    type Key = PublicKeyRef<'a>;
    type Error = !;

    fn find(&'a self, kid: &str) -> Result<Option<Self::Key>, Self::Error> {
        Ok(self.get(kid).map(AsPublicKeyRef::as_public_key_ref))
    }
}

impl<'a> PublicKeyByKid<'a> for VerifyingKeyWithKid {
    type Key = PublicKeyRef<'a>;
    type Error = !;

    fn find(&'a self, kid: &str) -> Result<Option<Self::Key>, Self::Error> {
        if self.kid.as_ref() == kid {
            Ok(Some(self.public_key.as_public_key_ref()))
        } else {
            Ok(None)
        }
    }
}

impl<T, H, E> UnverifiedJwt<T, HeaderWithKid<H>>
where
    T: DeserializeOwned + JwtTyp,
    H: DeserializeOwned + TryFrom<Header, Error = E>,
    E: std::error::Error + Send + Sync + 'static,
{
    /// Verify the JWT using the key whose `kid` matches the header, looked up from `keys`.
    pub fn parse_and_verify_by_kid<'a>(
        &self,
        keys: &'a impl PublicKeyByKid<'a>,
        validation: JwtValidation,
    ) -> Result<(HeaderWithKid<H>, T), JwtVerifyError> {
        let kid = self.extract_kid().map_err(JwtVerifyError::ParseError)?;
        let pubkey = keys
            .find(&kid)
            .map_err(|e| JwtVerifyError::PublicKeyByKid(Box::new(e)))?
            .ok_or(JwtVerifyError::KeyNotFound(kid))?;

        let validation = validation.into_validation(&pubkey);
        let decoding_key =
            JwtDecodingKey::try_from(pubkey.as_public_key_ref()).map_err(JwtVerifyError::UnsupportedPublicKey)?;
        self.parse_and_verify(decoding_key, validation)
    }
}

/// A freshly signed JWT.
///
/// Implemented as a wrapper over `UnverifiedJwt<T, H>`. Implements `Serialize` (via `Display`), but not `Deserialize`
/// as that would be unsafe.
///
/// - Use helpers [`SignedJwt::sign`], [`SignedJwt::sign_with_certificate`], and [`SignedJwt::sign_with_jwk`] to produce
///   a `SignedJwt`.
/// - Convert to [`UnverifiedJwt<T, H>`] with [`SignedJwt::into_unverified`], or to [`VerifiedJwt<T, H>`] using
///   [`SignedJwt::into_verified`]. This is safe because it was just signed.
///
/// # Example
/// ```
/// # use jwt::DEFAULT_VALIDATION;
/// # use jwt::JwtTyp;
/// # use jwt::SignedJwt;
/// # use p256::ecdsa::SigningKey;
/// # use p256::elliptic_curve::Generate;
/// # use serde::Deserialize;
/// # use serde::Serialize;
///
/// #[derive(Serialize, Deserialize)]
/// struct Claims {
///     name: String,
/// }
/// impl JwtTyp for Claims {}
///
/// # tokio_test::block_on(async {
/// let key = SigningKey::generate();
/// let signed = SignedJwt::sign(&Claims { name: "alice".into() }, &key).await?;
///
/// let unverified = signed.into_unverified();
/// // Verifying with a bare public key requires the "test" feature.
/// let verified = unverified.into_verified(key.verifying_key(), DEFAULT_VALIDATION.to_owned())?;
/// assert_eq!(verified.payload().name, "alice");
/// # Ok::<(), anyhow::Error>(())
/// # });
/// ```
#[derive(Debug, Clone, PartialEq, Eq, AsRef, Display, SerializeDisplay)]
pub struct SignedJwt<T, H = HeaderWithTyp>(UnverifiedJwt<T, H>);

impl<T, H> SignedJwt<T, H> {
    /// Internal constructor that takes an already concatenated header and payload and a signature.
    fn from_header_payload_and_signature(header_and_payload: String, signature: &Signature) -> Self {
        let payload_end = header_and_payload.len();
        let encoded_signature = BASE64_URL_SAFE_NO_PAD.encode(signature.to_bytes());
        let serialization = header_and_payload + "." + &encoded_signature;

        Self(UnverifiedJwt {
            serialization,
            payload_end,
            _jwt_type: PhantomData,
        })
    }
}

impl<T: Serialize + JwtTyp, H: Serialize + Into<Header>> SignedJwt<T, H> {
    pub(crate) async fn sign_with_header(
        header: H,
        payload: &T,
        privkey: &impl EcdsaKey,
    ) -> Result<SignedJwt<T, H>, JwtSignError> {
        let mut header: Header = header.into();
        header.typ = Some(T::TYP.to_owned());

        let encoded_header =
            BASE64_URL_SAFE_NO_PAD.encode(serde_json::to_vec(&header).map_err(JwtSignError::JsonSerializing)?);
        let encoded_payload =
            BASE64_URL_SAFE_NO_PAD.encode(serde_json::to_vec(payload).map_err(JwtSignError::JsonSerializing)?);

        let header_and_payload = encoded_header + "." + &encoded_payload;

        let signature = privkey
            .try_sign(header_and_payload.as_bytes())
            .await
            .map_err(|err| JwtSignError::Signing(Box::new(err)))?;

        let jwt = Self::from_header_payload_and_signature(header_and_payload, &signature);
        Ok(jwt)
    }
}

impl<T: Serialize + JwtTyp> SignedJwt<T> {
    /// Sign a payload `T` into a JWT using the default [`HeaderWithTyp`]. The `typ` value in injected via
    /// [`JwtTyp::TYP`] based on `T`.
    pub async fn sign(payload: &T, privkey: &impl EcdsaKey) -> Result<SignedJwt<T, HeaderWithTyp>, JwtSignError> {
        SignedJwt::sign_with_header(HeaderWithTyp::default(), payload, privkey).await
    }
}

impl<T: Serialize + JwtTyp> SignedJwt<T, HeaderWithX5c> {
    /// Sign a payload into a JWT, and put the certificate of the provided keypair in the `x5c` field in the header. The
    /// resulting JWT can be verified using [`UnverifiedJwt::parse_and_verify_against_trust_anchors`].
    pub async fn sign_with_certificate<K: EcdsaKey>(
        payload: &T,
        keypair: &KeyPair<K>,
    ) -> Result<SignedJwt<T, HeaderWithX5c>, JwtSignError> {
        // The `x5c` header supports certificate chains, but ISO 18013-5 doesn't: it requires that issuer
        // and RP certificates are signed directly by the trust anchor. So we don't support certificate chains
        // here (yet).
        let header = HeaderWithX5c::from_certs(vec_nonempty![keypair.certificate().to_owned()]);
        SignedJwt::sign_with_header(header, payload, keypair.private_key()).await
    }
}

impl<T: Serialize + JwtTyp, H: Serialize + Into<Header>> SignedJwt<T, HeaderWithX5c<H>> {
    pub async fn sign_with_header_and_certificate<K: EcdsaKey>(
        payload: &T,
        header: H,
        keypair: &KeyPair<K>,
    ) -> Result<SignedJwt<T, HeaderWithX5c<H>>, JwtSignError> {
        let header = HeaderWithX5c::new(header, vec_nonempty![keypair.certificate().to_owned()]);
        SignedJwt::sign_with_header(header, payload, keypair.private_key()).await
    }
}

impl<T: Serialize + JwtTyp> SignedJwt<T, HeaderWithJwk> {
    /// Sign a payload into a JWT, and put the public key of the provided keypair in the `jwk` field in the header. The
    /// resulting JWT can be verified using [`UnverifiedJwt::parse_and_verify_with_jwk`].
    pub async fn sign_with_jwk(payload: &T, key: &impl EcdsaKey) -> Result<SignedJwt<T, HeaderWithJwk>, JwtSignError> {
        let header = HeaderWithJwk::try_from_public_key(&PublicKey::from(
            key.verifying_key()
                .await
                .map_err(|e| JwtSignError::VerifyingKey(Box::new(e)))?,
        ))
        .map_err(JwtSignError::Jwk)?;
        SignedJwt::sign_with_header(header, payload, key).await
    }
}

pub trait KeyWithKid {
    fn kid(&self) -> &str;
}

impl<T> SignedJwt<T, HeaderWithKid>
where
    T: Serialize + JwtTyp,
{
    pub async fn sign_with_kid<K: EcdsaKey + KeyWithKid>(payload: &T, privkey: &K) -> Result<Self, JwtSignError> {
        let header = HeaderWithKid::from_kid(privkey.kid().to_string());
        SignedJwt::sign_with_header(header, payload, privkey).await
    }
}

impl<T: Serialize + JwtTyp> SignedJwt<T> {
    /// Have the WSCD sign multiple [`UnverifiedJwt`]s at once.
    pub async fn sign_multiple<'a, W, K>(
        payloads_and_keys: impl IntoNonEmptyIterator<Item = (&'a T, &'a K)>,
        wscd: &W,
    ) -> Result<VecNonEmpty<SignedJwt<T>>, JwtSignError>
    where
        T: Serialize + 'a,
        W: DisclosureWscd<Key = K>,
        K: CredentialEcdsaKey + 'a,
    {
        let header = HeaderWithTyp::new::<T>();
        let encoded_header =
            BASE64_URL_SAFE_NO_PAD.encode(serde_json::to_vec(&header).map_err(JwtSignError::JsonSerializing)?);

        // Prepare the header and payload combinations for signing, while retaining a copy of that we can return.
        let (headers_and_payloads, messages_and_keys) = payloads_and_keys
            .into_iter()
            .map(|(payload, key)| {
                let encoded_payload =
                    BASE64_URL_SAFE_NO_PAD.encode(serde_json::to_vec(payload).map_err(JwtSignError::JsonSerializing)?);

                let header_and_payload = format!("{encoded_header}.{encoded_payload}");
                let message = header_and_payload.clone().into_bytes();

                Ok((header_and_payload, (message, vec![key])))
            })
            .process_results::<_, _, JwtSignError, (Vec<_>, _)>(|iter| iter.unzip())?;

        // Have the WSCD sign the combination of header and payload.
        let signatures = wscd
            .sign(messages_and_keys)
            .await
            .map_err(|err| JwtSignError::Signing(Box::new(err)))?;

        // Make sure we received the correct number of signatures.
        if signatures.len() != headers_and_payloads.len() {
            return Err(JwtSignError::IncorrectSignatureCount {
                expected: headers_and_payloads.len(),
                received: signatures.len(),
            });
        }

        // Actually create the JWTs by combining their header, payload and received signature.
        let jwts = headers_and_payloads
            .into_iter()
            .zip_eq(signatures)
            .map(|(header_and_payload, signatures)| {
                // Again, make sure we received the correct number of signatures.
                let signature = signatures
                    .into_iter()
                    .exactly_one()
                    .map_err(|error| JwtSignError::IncorrectPayloadSignatureCount { received: error.len() })?;

                let jwt = Self::from_header_payload_and_signature(header_and_payload, &signature);
                Ok(jwt)
            })
            .collect::<Result<Vec<_>, JwtSignError>>()?
            .try_into()
            // this is unreachable as the source iterator for `headers_and_payloads` is non-empty and we check the count
            // of the returned signatures.
            .unwrap_or_else(|_| unreachable!());

        Ok(jwts)
    }
}

impl<T, H> SignedJwt<T, H> {
    pub fn into_unverified(self) -> UnverifiedJwt<T, H> {
        self.into()
    }
}

impl<T: DeserializeOwned, H: DeserializeOwned> SignedJwt<T, H> {
    pub fn into_verified(self) -> VerifiedJwt<T, H> {
        self.into()
    }
}

impl<T, H> From<SignedJwt<T, H>> for UnverifiedJwt<T, H> {
    fn from(value: SignedJwt<T, H>) -> Self {
        value.0
    }
}

impl<T: DeserializeOwned, H: DeserializeOwned> From<SignedJwt<T, H>> for VerifiedJwt<T, H> {
    fn from(value: SignedJwt<T, H>) -> Self {
        // a signed JWT was just signed and therefore valid, so we can just parse it without verifying
        Self::dangerous_parse_unverified(&value.0.serialization).expect("should always parse")
    }
}

/// A verified JWT, along with its parsed header and payload. Can be obtained by verifying an `UnverifiedJwt` or
/// converting a `SignedJwt`. Implements `Serialize` (via `Display`), but not `Deserialize` as that would be unsafe.
///
/// # Security
/// Methods `dangerous_parse_unverified` and `dangerous_deserialize` are also provided to be able to parse a JWT that
/// were verified before and are read from a trusted source like a database or config. These should *not* be used for
/// JWTs obtained from untrusted sources.
///
/// # Examples
/// From an `UnverifiedJwt`:
/// ```
/// # use jwt::DEFAULT_VALIDATION;
/// # use jwt::JwtTyp;
/// # use jwt::SignedJwt;
/// # use p256::ecdsa::SigningKey;
/// # use p256::elliptic_curve::Generate;
/// # use serde::Deserialize;
/// # use serde::Serialize;
///
/// #[derive(Serialize, Deserialize)]
/// struct Claims {
///     name: String,
/// }
/// impl JwtTyp for Claims {}
///
/// # tokio_test::block_on(async {
/// let key = SigningKey::generate();
/// let signed = SignedJwt::sign(&Claims { name: "alice".into() }, &key).await?;
///
/// let unverified = signed.into_unverified();
/// // Verifying with a bare public key requires the "test" feature.
/// let verified = unverified.into_verified(key.verifying_key(), DEFAULT_VALIDATION.to_owned())?;
/// assert_eq!(verified.payload().name, "alice");
/// # Ok::<(), anyhow::Error>(())
/// # });
/// ```
///
/// Or directly from a `SignedJwt`:
/// ```
/// # use jwt::DEFAULT_VALIDATION;
/// # use jwt::JwtTyp;
/// # use jwt::SignedJwt;
/// # use p256::ecdsa::SigningKey;
/// # use p256::elliptic_curve::Generate;
/// # use serde::Deserialize;
/// # use serde::Serialize;
///
/// #[derive(Serialize, Deserialize)]
/// struct Claims {
///     name: String,
/// }
/// impl JwtTyp for Claims {}
///
/// # tokio_test::block_on(async {
/// let key = SigningKey::generate();
/// let signed = SignedJwt::sign(&Claims { name: "alice".into() }, &key).await?;
///
/// let verified = signed.into_verified();
/// assert_eq!(verified.payload().name, "alice");
/// # Ok::<(), anyhow::Error>(())
/// # });
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Display, SerializeDisplay)]
#[display("{jwt}")]
pub struct VerifiedJwt<T, H = HeaderWithTyp> {
    header: H,
    payload: T,

    jwt: UnverifiedJwt<T, H>,
}

/// Dangerously parse a JWT without verifying its signature. These methods should only be used for parsing JWTs that are
/// read from trusted sources, i.e. databases or configuration files.
impl<T: DeserializeOwned, H: DeserializeOwned> VerifiedJwt<T, H> {
    pub fn dangerous_parse_unverified(s: &str) -> Result<Self, JwtParseError> {
        let jwt = s.parse::<UnverifiedJwt<T, H>>()?;
        let (header, payload) = jwt.dangerous_parse_unverified()?;

        Ok(Self { header, payload, jwt })
    }

    pub fn dangerous_deserialize<'de, D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        Self::dangerous_parse_unverified(&s).map_err(serde::de::Error::custom)
    }
}

impl<T, H> VerifiedJwt<T, H> {
    pub fn header(&self) -> &H {
        &self.header
    }

    pub fn payload(&self) -> &T {
        &self.payload
    }

    pub fn into_payload(self) -> T {
        self.payload
    }

    pub fn jwt(&self) -> &UnverifiedJwt<T, H> {
        &self.jwt
    }
}

/// `JwtDecodingKey` is a public key to be used to verify JWTs.
///
/// It wraps [`jsonwebtoken::DecodingKey`] and serves as a conversion type between [`crypto::keys::PublicKey`] and
/// [`jsonwebtoken::DecodingKey`].
#[derive(Debug, Clone, AsRef, From)]
struct JwtDecodingKey(DecodingKey);

impl<'a> TryFrom<PublicKeyRef<'a>> for JwtDecodingKey {
    type Error = UnsupportedPublicKeyError;

    fn try_from(value: PublicKeyRef<'a>) -> Result<Self, Self::Error> {
        match value {
            PublicKeyRef::ESP256(key) => Ok(JwtDecodingKey::from_ec_public_key(key)),
            PublicKeyRef::ESP384(key) => Ok(JwtDecodingKey::from_ec_public_key(key)),
            // jsonwebtoken does not support Brainpool curves
            PublicKeyRef::ESB256(_) | PublicKeyRef::ESB384(_) => Err(UnsupportedPublicKeyError),
            PublicKeyRef::RSA(key) => Ok(JwtDecodingKey::from_rsa_public_key(key.as_ref())),
        }
    }
}

impl TryFrom<&PublicKey> for JwtDecodingKey {
    type Error = UnsupportedPublicKeyError;

    fn try_from(value: &PublicKey) -> Result<Self, Self::Error> {
        value.as_public_key_ref().try_into()
    }
}

#[derive(Debug, Clone, thiserror::Error, ErrorCategory)]
#[error("public key type is not supported for JWT verification")]
#[category(critical)]
#[non_exhaustive]
pub struct UnsupportedPublicKeyError;

impl JwtDecodingKey {
    fn from_rsa_public_key(key: &rsa::PublicKey) -> Self {
        let n = key.n().to_be_bytes();
        let e = key.e().to_be_bytes();
        DecodingKey::from_rsa_raw_components(&n, &e).into()
    }

    fn from_ec_public_key<C: ecdsa::EcdsaCurve + CurveArithmetic>(key: &ecdsa::VerifyingKey<C>) -> Self
    where
        AffinePoint<C>: sec1::FromSec1Point<C> + sec1::ToSec1Point<C>,
        FieldBytesSize<C>: sec1::ModulusSize,
    {
        let point = key.to_sec1_point(false);
        DecodingKey::from_ec_der(point.as_bytes()).into()
    }
}

#[derive(Debug, Clone, From, AsRef)]
pub struct ValidationWrapper(pub Validation);

/// `JwtValidation` provides validation settings for JWT verification.
///
/// It wraps [`jsonwebtoken::Validation`] and mainly serves to fix an issue with algorithm validation containing
/// multiple families, which is not supported by [`jsonwebtoken`] by default.
#[derive(Debug, Clone, From)]
pub struct JwtValidation(Validation);

impl Default for JwtValidation {
    fn default() -> Self {
        let default_algorithm_families = [AlgorithmFamily::Ec, AlgorithmFamily::Rsa]; // both EC and RSA are supported by default
        Self::default_with_algorithms(
            default_algorithm_families
                .iter()
                .flat_map(|f| f.algorithms())
                .copied()
                .collect_vec(),
        )
    }
}

impl From<ValidationWrapper> for JwtValidation {
    fn from(value: ValidationWrapper) -> Self {
        Self(value.0)
    }
}

#[derive(Debug, Clone, thiserror::Error, ErrorCategory)]
#[error("the number of algorithm families should be exactly one: {0:?}")]
#[category(critical)]
pub struct InvalidNumberOfAlgorithmFamiliesError(Vec<AlgorithmFamily>);

impl JwtValidation {
    pub fn default_with_algorithms(algorithms: impl Into<Vec<Algorithm>>) -> Self {
        Self(Validation {
            algorithms: algorithms.into(),
            required_spec_claims: Default::default(), // remove "exp" from required claims
            ..Default::default()
        })
    }

    /// Since `jsonwebtoken` only supports one algorithm family at a time, this converts a `JwtValidation` into a valid
    /// `Validation` for the given public key.
    pub fn into_validation(mut self, public_key: &impl AsPublicKeyRef) -> ValidationWrapper {
        let public_key = public_key.as_public_key_ref();

        // only include algorithms supported by the public key
        self.0.algorithms = self
            .0
            .algorithms
            .into_iter()
            .filter(|alg| public_key.supported_algorithms().contains(alg))
            .collect_vec();

        ValidationWrapper(self.0)
    }

    /// Tries to convert the `JwtValidation` into a `Validation`
    pub fn try_into_validation(self) -> Result<ValidationWrapper, InvalidNumberOfAlgorithmFamiliesError> {
        // `AlgorithmFamily` doesn't implement `Hash`, so we need to use a `Vec` to track unique families
        let families = self.0.algorithms.iter().fold(vec![], |mut acc, alg| {
            let family = alg.family();
            if !acc.contains(&family) {
                acc.push(family);
            }

            acc
        });

        // only (exactly) one algorithm family at a time is supported by `jsonwebtoken`
        if families.len() != 1 {
            return Err(InvalidNumberOfAlgorithmFamiliesError(families));
        }

        Ok(ValidationWrapper(self.0))
    }

    // Require the `sub` (subject) claim to be present and validate it.
    pub fn require_sub(&mut self, sub: impl Into<String>) {
        self.0.required_spec_claims.insert("sub".to_owned());
        self.0.sub = Some(sub.into());
    }

    pub fn require_aud(&mut self, aud: impl ToString) {
        self.0.required_spec_claims.insert("aud".to_owned());
        self.0.set_audience(&[aud]);
        self.0.validate_aud = true;
    }

    pub fn require_iss(&mut self, accepted_iss: impl IntoIterator<Item = impl ToString>) {
        self.0.required_spec_claims.insert("iss".to_owned());
        self.0.set_issuer(&accepted_iss.into_iter().collect_vec());
    }

    /// Require the `exp` (expiration) claim to be present and validate it.
    pub fn require_exp(&mut self) {
        self.0.required_spec_claims.insert("exp".to_owned());
        self.0.validate_exp = true;
    }

    /// Disable validation of the `exp` (expiration) claim, even if present.
    pub fn dont_validate_exp(&mut self) {
        self.0.validate_exp = false;
    }

    /// Validate `nbf` (not before) claim, if present.
    pub fn validate_nbf(&mut self) {
        self.0.validate_nbf = true;
    }

    pub fn set_leeway(&mut self, leeway: Duration) {
        self.0.leeway = leeway.as_secs();
    }

    /// DANGEROUS: disable validation of the `aud` (audience) claim, even if present.
    pub fn dangerous_dont_validate_aud(&mut self) {
        self.0.validate_aud = false;
    }
}

pub trait SupportedAlgorithms {
    fn supported_algorithms(&self) -> &[Algorithm];
}

impl SupportedAlgorithms for PublicKeyRef<'_> {
    fn supported_algorithms(&self) -> &[Algorithm] {
        match self {
            PublicKeyRef::ESP256(_) | PublicKeyRef::ESP384(_) => AlgorithmFamily::Ec.algorithms(),
            PublicKeyRef::ESB256(_) | PublicKeyRef::ESB384(_) => &[],
            PublicKeyRef::RSA(_) => AlgorithmFamily::Rsa.algorithms(),
        }
    }
}

pub static DEFAULT_VALIDATION: LazyLock<JwtValidation> = LazyLock::new(JwtValidation::default);

pub static ESP256_ONLY_VALIDATION: LazyLock<ValidationWrapper> = LazyLock::new(|| {
    JwtValidation::default_with_algorithms([Algorithm::ES256])
        .try_into_validation()
        .expect("should succeed because only one family is used to create this validation")
});

/// Trait defining the expected `sub` field value for a JWT payload. To use `sign_with_sub`, types used as payloads of
/// JWTs must implement this trait, which enforces that only JWTs with a matching `sub` field are accepted when using
/// `parse_and_verify_with_sub`.
///
/// When calling `sign_with_sub` the constant `SUB` is injected into the payload. When using `parse_and_verify_with_sub`
/// the `sub` field is enforced during verification.
///
/// # Example
/// ```
/// # use jwt::JwtSub;
///
/// struct ExampleClaims;
///
/// impl JwtSub for ExampleClaims {
///     const SUB: &'static str = "example";
/// }
/// ```
pub trait JwtSub {
    const SUB: &'static str;
}

#[derive(Debug, Serialize, Deserialize)]
struct PayloadWithSub<T> {
    #[serde(flatten)]
    payload: T,

    sub: Cow<'static, str>,
}

impl<T: JwtSub> PayloadWithSub<T> {
    pub fn new(payload: T) -> Self {
        PayloadWithSub {
            payload,
            sub: Cow::Borrowed(T::SUB),
        }
    }
}

// "downcast" the payload, the `sub` claim can just be "ignored" when parsing
impl<T, H> From<SignedJwt<PayloadWithSub<T>, H>> for SignedJwt<T, H> {
    fn from(value: SignedJwt<PayloadWithSub<T>, H>) -> Self {
        SignedJwt(UnverifiedJwt {
            serialization: value.0.serialization,
            payload_end: value.0.payload_end,
            _jwt_type: PhantomData,
        })
    }
}

impl<T: JwtSub> JwtSub for PayloadWithSub<T> {
    const SUB: &'static str = T::SUB;
}

impl<T: JwtTyp> JwtTyp for PayloadWithSub<T> {
    const TYP: &'static str = T::TYP;
}

fn default_sub_validation<T: JwtSub + 'static>() -> LazyLock<ValidationWrapper> {
    LazyLock::new(|| {
        let mut validation = JwtValidation::from(ESP256_ONLY_VALIDATION.to_owned());
        validation.require_sub(T::SUB.to_owned());
        validation.try_into_validation().unwrap()
    })
}

impl<T, H, E> UnverifiedJwt<T, H>
where
    T: DeserializeOwned + JwtTyp + JwtSub + 'static,
    H: DeserializeOwned + TryFrom<Header, Error = E>,
    E: std::error::Error + Send + Sync + 'static,
{
    /// Verify the JWT, and parse and return its payload.
    pub fn parse_and_verify_with_sub(&self, pubkey: &impl AsPublicKeyRef) -> Result<(H, T), JwtVerifyError> {
        let validation = default_sub_validation::<T>();
        let decoding_key =
            JwtDecodingKey::try_from(pubkey.as_public_key_ref()).map_err(JwtVerifyError::UnsupportedPublicKey)?;
        self.parse_and_verify(decoding_key, &*validation)
    }
}

impl<T, H, E> UnverifiedJwt<T, HeaderWithKid<H>>
where
    T: DeserializeOwned + JwtTyp + JwtSub + 'static,
    H: DeserializeOwned + TryFrom<Header, Error = E>,
    E: std::error::Error + Send + Sync + 'static,
{
    /// Verify the JWT using the key whose `kid` matches the header, also enforcing the `sub` claim.
    pub fn parse_and_verify_with_sub_by_kid<'a, K: PublicKeyByKid<'a>>(
        &self,
        keys: &'a K,
    ) -> Result<(HeaderWithKid<H>, T), JwtVerifyError> {
        let validation = default_sub_validation::<T>();
        self.parse_and_verify_by_kid(keys, validation.to_owned().into())
    }
}

impl<T> SignedJwt<T, HeaderWithTyp>
where
    T: Serialize + JwtTyp + JwtSub,
{
    pub async fn sign_with_sub(payload: T, privkey: &impl EcdsaKey) -> Result<Self, JwtSignError> {
        let claims = PayloadWithSub::new(payload);
        SignedJwt::sign(&claims, privkey).await.map(Into::into)
    }
}

impl<T> SignedJwt<T, HeaderWithKid>
where
    T: Serialize + JwtTyp + JwtSub,
{
    pub async fn sign_with_sub_and_kid<K: EcdsaKey + KeyWithKid>(
        payload: T,
        privkey: &K,
    ) -> Result<Self, JwtSignError> {
        let claims = PayloadWithSub::new(payload);
        SignedJwt::sign_with_kid(&claims, privkey).await.map(Into::into)
    }
}

/// Trait defining the expected `typ` header value for a JWT payload. Types used as payloads of JWTs must implement this
/// trait, which enforces that only JWTs with a matching `typ` header are accepted.
///
/// The constant `TYP` is injected into the header during signing and enforced during verification. As `typ` contains a
/// media type, which consists of ASCII characters only, it is compared case-insensitively. By default, `TYP` is
/// `"JWT"`.
///
/// # Example
/// ```
/// # use jwt::JwtTyp;
///
/// struct ExampleClaims;
///
/// impl JwtTyp for ExampleClaims {
///     const TYP: &'static str = "example+jwt";
/// }
/// ```
pub trait JwtTyp {
    const TYP: &'static str = DEFAULT_JWT_TYP;

    fn is_valid_typ(header_typ: Option<&str>) -> Result<(), JwtVerifyError> {
        // The `typ` header contains a media type, which is case-insensitive and consists of ASCII characters only.
        if header_typ.is_none_or(|typ| !typ.eq_ignore_ascii_case(Self::TYP)) {
            return Err(JwtVerifyError::UnexpectedTyp(Self::TYP, header_typ.map(str::to_owned)));
        }
        Ok(())
    }
}

impl JwtTyp for serde_json::Value {}

/// The JWS JSON serialization, see <https://www.rfc-editor.org/rfc/rfc7515.html#section-7.2>,
/// which allows for a single payload to be signed by multiple signatures.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonJwt<T, H = HeaderWithTyp> {
    pub payload: String,
    #[serde(flatten)]
    pub signatures: JsonJwtSignatures,
    #[serde(skip)]
    _phantomdata: PhantomData<(T, H)>,
}

/// Contains the JWS signatures, supporting both the "general" and "flattened" syntaxes.
///
/// The "general" syntax uses `NonEmpty` so this type always contains at least one `JsonJwtSignature`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum JsonJwtSignatures {
    General {
        signatures: VecNonEmpty<JsonJwtSignature>,
    },
    Flattened {
        #[serde(flatten)]
        signature: JsonJwtSignature,
    },
}

impl IntoIterator for JsonJwtSignatures {
    type Item = JsonJwtSignature;

    type IntoIter = std::vec::IntoIter<JsonJwtSignature>;

    fn into_iter(self) -> Self::IntoIter {
        match self {
            JsonJwtSignatures::General { signatures } => signatures.into_inner().into_iter(),
            JsonJwtSignatures::Flattened { signature } => vec![signature].into_iter(),
        }
    }
}

impl From<VecNonEmpty<JsonJwtSignature>> for JsonJwtSignatures {
    fn from(signatures: VecNonEmpty<JsonJwtSignature>) -> Self {
        match signatures.len().get() {
            1 => Self::Flattened {
                signature: signatures.into_first(),
            },
            _ => Self::General { signatures },
        }
    }
}

#[serde_as]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonJwtSignature {
    /// Base64-enoded JWS header, the same as the header of a normal JWS. `alg` is required.
    pub protected: String,

    /// Unsigned JWS header (optional). May contain any of the fields of a normal JWS header, but none of them are
    /// required. Unlike the `protected` header, this field is not included when signing the JWS.
    /// (which is also why it is not Base64-encoded, unlike `protected` and the `payload` of [`JsonJwt<T>`]).
    #[serde(default)]
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub header: HashMap<String, serde_json::Value>,

    /// Signature of the JWS. When (1) the `protected` of this struct, (2) the `payload` of [`JsonJwt<T>`]
    /// and (3) this `signature` are concatenated with a `.` in between, then the result is a valid normal JWS.
    pub signature: String,
}

impl<T, H> From<JsonJwt<T, H>> for Vec<UnverifiedJwt<T, H>> {
    fn from(value: JsonJwt<T, H>) -> Self {
        value
            .signatures
            .into_iter()
            .map(|sig| {
                [sig.protected, value.payload.clone(), sig.signature]
                    .join(".")
                    .parse()
                    .expect("should always parse as a JWT") // we just joined these parts, so this cannot fail
            })
            .collect()
    }
}

impl<T, H> TryFrom<VecNonEmpty<UnverifiedJwt<T, H>>> for JsonJwt<T, H> {
    type Error = JwtParseError;

    fn try_from(jwts: VecNonEmpty<UnverifiedJwt<T, H>>) -> Result<Self, Self::Error> {
        let split_jwts: VecNonEmpty<_> = jwts
            .into_nonempty_iter()
            .map(|jwt| jwt.serialization.split('.').map(str::to_string).collect_vec())
            .collect();

        let mut first = split_jwts.first().clone();
        if first.len() != 3 {
            return Err(JwtParseError::UnexpectedNumberOfParts(first.len()));
        }
        let payload = first.remove(1); // `remove` is like `get`, but also moves out of the vec, so we can avoid cloning

        let signatures: VecNonEmpty<_> = split_jwts
            .into_nonempty_iter()
            .map(|mut split_jwt| {
                if split_jwt.len() != 3 {
                    return Err(JwtParseError::UnexpectedNumberOfParts(split_jwt.len()));
                }
                if split_jwt[1] != payload {
                    return Err(JwtParseError::DifferentPayloads(split_jwt.remove(1), payload.clone()));
                }
                Ok(JsonJwtSignature {
                    signature: split_jwt.remove(2),
                    protected: split_jwt.remove(0),
                    header: HashMap::default(),
                })
            })
            .collect::<Result<VecNonEmpty<_>, _>>()?;

        let json_jwt = Self {
            payload: payload.clone(),
            signatures: signatures.into(),
            _phantomdata: PhantomData,
        };

        Ok(json_jwt)
    }
}

#[cfg(any(test, feature = "axum"))]
mod axum {
    use axum::http::header::CONTENT_TYPE;
    use axum::response::IntoResponse;
    use axum::response::Response;

    use crate::SignedJwt;

    impl<T, H> IntoResponse for SignedJwt<T, H> {
        fn into_response(self) -> Response {
            ([(CONTENT_TYPE, "application/jwt")], self.0.serialization).into_response()
        }
    }
}

#[cfg(any(test, feature = "test"))]
mod test {
    use p256::ecdsa::SigningKey;

    use super::*;

    impl KeyWithKid for SigningKey {
        fn kid(&self) -> &'static str {
            "0"
        }
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;
    use std::collections::HashMap;
    use std::fmt::Debug;

    use ::axum::response::IntoResponse;
    use chrono::TimeDelta;
    use crypto::keys::PublicKey;
    use crypto::mock_remote::DisclosureMockRemoteWscd;
    use crypto::mock_remote::MockRemoteEcdsaKey;
    use crypto::p256_der::DerVerifyingKey;
    use crypto::server_keys::generate::Ca;
    use crypto::x509::CertificateConfiguration;
    use crypto::x509::CertificateVerifyError;
    use crypto::x509::DistinguishedName;
    use crypto::x509::crl::CertificateCrlVerificationError;
    use crypto::x509::crl::CertificateCrlVerifier;
    use crypto::x509::crl::mock::MockCertificateCrlVerifier;
    use ecdsa::elliptic_curve::Generate;
    use futures::FutureExt;
    use http_utils::httpmock::httpmock_reqwest_client_builder;
    use httpmock::Method::GET;
    use httpmock::MockServer;
    use jsonwebtoken::Algorithm;
    use jsonwebtoken::EncodingKey;
    use jsonwebtoken::Header;
    use jsonwebtoken::errors::ErrorKind;
    use jsonwebtoken::jwk::JwkSet;
    use p256::ecdsa::SigningKey;
    use p384::pkcs8::EncodePrivateKey;
    use rsa::pkcs1::EncodeRsaPrivateKey;
    use rsa::pkcs8::DecodePrivateKey;
    use rstest::rstest;
    use serde_json::json;
    use utils::date_time_seconds::DateTimeSeconds;
    use utils::generator::TimeGenerator;
    use utils::vec_at_least::NonEmptyIterator;
    use utils::vec_nonempty;

    use super::*;
    use crate::headers::HeaderWithKid;
    use crate::jwk::jwk_from_public_key;

    impl From<&p256::ecdsa::VerifyingKey> for JwtDecodingKey {
        fn from(value: &p256::ecdsa::VerifyingKey) -> Self {
            JwtDecodingKey::from_ec_public_key(value)
        }
    }

    #[derive(Debug, PartialEq, Eq, Deserialize)]
    struct EmptyPayload {}

    #[rstest]
    #[case(include_str!("../examples/spec/example.jwt"), "eyJ0eXAiOiJKV1QiLA0KICJhbGciOiJIUzI1NiJ9.eyJpc3MiOiJqb2UiLA0KICJleHAiOjEzMDA4MTkzODAsDQogImh0dHA6Ly9leGFtcGxlLmNvbS9pc19yb290Ijp0cnVlfQ", Algorithm::HS256)]
    #[case(include_str!("../examples/spec/example_jws.jwt"), "eyJhbGciOiJSUzI1NiJ9.eyJpc3MiOiJqb2UiLA0KICJleHAiOjEzMDA4MTkzODAsDQogImh0dHA6Ly9leGFtcGxlLmNvbS9pc19yb290Ijp0cnVlfQ", Algorithm::RS256)]
    fn test_unverified_jwt_parse(#[case] jwt: &str, #[case] signed_slice: &str, #[case] alg: Algorithm) {
        let parsed: UnverifiedJwt<EmptyPayload, Header> = jwt.parse().unwrap();
        assert_eq!(
            parsed,
            UnverifiedJwt {
                serialization: jwt.trim_ascii_end().to_string(),
                payload_end: signed_slice.len(),
                _jwt_type: PhantomData
            }
        );
        assert_eq!(parsed.signed_slice(), signed_slice);

        let header = parsed.dangerous_parse_header_unverified().unwrap();
        assert_eq!(header.alg, alg);
        let (header, _) = parsed.dangerous_parse_unverified().unwrap();
        assert_eq!(header.alg, alg);
    }

    #[test]
    fn test_unverified_jwt_clone_without_clone_marker_types() {
        struct NotClone;

        let jwt: UnverifiedJwt<NotClone, NotClone> = "header.payload.signature".parse().unwrap();
        let cloned = jwt.clone();

        assert_eq!(cloned.serialization, jwt.serialization);
        assert_eq!(cloned.payload_end, jwt.payload_end);
    }

    #[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
    struct ToyMessage {
        number: u8,
        string: String,
    }

    impl Default for ToyMessage {
        fn default() -> Self {
            Self {
                number: 42,
                string: "Hello, world!".to_string(),
            }
        }
    }

    impl JwtSub for ToyMessage {
        const SUB: &'static str = "toy_message";
    }

    #[tokio::test]
    async fn test_sign_and_verify_with_sub() {
        let private_key = SigningKey::generate();
        let t = ToyMessage::default();

        let jwt = SignedJwt::sign_with_sub(t.clone(), &private_key)
            .await
            .unwrap()
            .into_unverified();

        // the JWT has a `sub` with the expected value
        let jwt_message: HashMap<String, serde_json::Value> = part(1, &jwt.serialization);
        assert_eq!(
            *jwt_message.get("sub").unwrap(),
            serde_json::Value::String(ToyMessage::SUB.to_string())
        );

        // the JWT can be verified and parsed back into an identical value
        let (_, parsed) = jwt.parse_and_verify_with_sub(private_key.verifying_key()).unwrap();

        assert_eq!(t, parsed);
    }

    impl JwtTyp for ToyMessage {}

    #[tokio::test]
    async fn test_sign_and_verify_with_typ() {
        let private_key = SigningKey::generate();
        let t = ToyMessage::default();

        let jwt = SignedJwt::sign(&t, &private_key).await.unwrap().into_unverified();

        // the JWT header has a `typ` with the expected value
        let jwt_header: HashMap<String, serde_json::Value> = part(0, &jwt.serialization);
        assert_eq!(
            *jwt_header.get("typ").unwrap(),
            serde_json::Value::String(ToyMessage::TYP.to_string())
        );

        // the JWT can be verified and parsed back into an identical value
        let (_, parsed) = jwt
            .parse_and_verify(
                JwtDecodingKey::from(private_key.verifying_key()),
                &*ESP256_ONLY_VALIDATION,
            )
            .unwrap();

        assert_eq!(t, parsed);
    }

    #[tokio::test]
    async fn test_sign_and_verify_with_wrong_typ() {
        let private_key = SigningKey::generate();
        let t = ToyMessage::default();

        #[derive(Debug, Serialize, Deserialize)]
        struct OtherMessage(ToyMessage);

        impl JwtTyp for OtherMessage {
            const TYP: &'static str = "wrong_typ";
        }

        let jwt = SignedJwt::sign(&t, &private_key).await.unwrap();
        // "cast" to an UnverifiedJwt with a `typ` not corresponding to the payload type
        let jwt = UnverifiedJwt {
            serialization: jwt.0.serialization,
            payload_end: jwt.0.payload_end,
            _jwt_type: PhantomData::<(OtherMessage, HeaderWithTyp)>,
        };

        // the JWT has a `typ` with the wrong value
        let jwt_header: HashMap<String, serde_json::Value> = part(0, &jwt.serialization);
        assert_eq!(
            *jwt_header.get("typ").unwrap(),
            serde_json::Value::String(ToyMessage::TYP.to_string())
        );

        // the JWT cannot be verified with `parse_and_verify_with_typ()`
        let parsed = jwt
            .parse_and_verify(
                JwtDecodingKey::from(private_key.verifying_key()),
                &*ESP256_ONLY_VALIDATION,
            )
            .expect_err("should fail because the JWT has the wrong `typ` field");

        assert_matches!(parsed, JwtVerifyError::UnexpectedTyp(expected, Some(found)) if expected == OtherMessage::TYP && found == ToyMessage::TYP);
    }

    #[tokio::test]
    async fn test_sign_and_verify_with_typ_in_other_case() {
        let private_key = SigningKey::generate();

        #[derive(Debug, Serialize, Deserialize)]
        struct LowercaseMessage(ToyMessage);

        impl JwtTyp for LowercaseMessage {
            const TYP: &'static str = "jwt";
        }

        let jwt = SignedJwt::sign(&LowercaseMessage(ToyMessage::default()), &private_key)
            .await
            .unwrap();
        // "cast" to an UnverifiedJwt with a `typ` that only differs in case from the one in the header
        let jwt = UnverifiedJwt {
            serialization: jwt.0.serialization,
            payload_end: jwt.0.payload_end,
            _jwt_type: PhantomData::<(ToyMessage, HeaderWithTyp)>,
        };

        let jwt_header: HashMap<String, serde_json::Value> = part(0, &jwt.serialization);
        assert_eq!(
            *jwt_header.get("typ").unwrap(),
            serde_json::Value::String(LowercaseMessage::TYP.to_string())
        );
        assert_ne!(LowercaseMessage::TYP, ToyMessage::TYP);

        // the JWT should be accepted, as the `typ` header is case-insensitive
        let (_, parsed) = jwt
            .parse_and_verify(
                JwtDecodingKey::from(private_key.verifying_key()),
                &*ESP256_ONLY_VALIDATION,
            )
            .expect("should succeed because the `typ` field only differs in case");

        assert_eq!(parsed, ToyMessage::default());
    }

    /// A payload carrying an RFC 7519 `exp` claim, in order to establish how the validations
    /// in this crate treat that claim when it is present in the payload.
    #[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
    struct ExpiringMessage {
        #[serde(rename = "exp")]
        expires: DateTimeSeconds,
    }

    impl JwtTyp for ExpiringMessage {}

    async fn expiring_jwt(private_key: &SigningKey, expires_in: TimeDelta) -> UnverifiedJwt<ExpiringMessage> {
        let message = ExpiringMessage {
            expires: (Utc::now() + expires_in).into(),
        };

        SignedJwt::sign(&message, private_key).await.unwrap().into_unverified()
    }

    #[tokio::test]
    async fn test_esp256_only_validation_validates_exp_when_present() {
        let private_key = SigningKey::generate();
        let decoding_key = || JwtDecodingKey::from(private_key.verifying_key());

        // A payload without an `exp` claim at all is accepted, since `exp` is not a required claim.
        SignedJwt::sign(&ToyMessage::default(), &private_key)
            .await
            .unwrap()
            .into_unverified()
            .parse_and_verify(decoding_key(), &*ESP256_ONLY_VALIDATION)
            .expect("JWT without an `exp` claim should be accepted");

        // A payload with an `exp` claim in the future is accepted.
        expiring_jwt(&private_key, TimeDelta::hours(1))
            .await
            .parse_and_verify(decoding_key(), &*ESP256_ONLY_VALIDATION)
            .expect("JWT with an `exp` claim in the future should be accepted");

        // A payload with an `exp` claim in the past is rejected.
        let error = expiring_jwt(&private_key, -TimeDelta::hours(1))
            .await
            .parse_and_verify(decoding_key(), &*ESP256_ONLY_VALIDATION)
            .expect_err("JWT with an `exp` claim in the past should be rejected");

        assert_matches!(
            error,
            JwtVerifyError::Validation(error) if *error.kind() == ErrorKind::ExpiredSignature
        );
    }

    #[tokio::test]
    async fn test_sign_and_verify() {
        let private_key = SigningKey::generate();
        let t = ToyMessage::default();

        let unverified_jwt = SignedJwt::sign(&t, &private_key).await.unwrap().into_unverified();

        // the JWT can be verified and parsed back into an identical value
        let (_, parsed) = unverified_jwt
            .parse_and_verify(
                JwtDecodingKey::from(private_key.verifying_key()),
                &*ESP256_ONLY_VALIDATION,
            )
            .unwrap();

        assert_eq!(t, parsed);

        let verified_jwt = unverified_jwt
            .clone()
            .into_verified_with_cnf(
                &ConfirmationClaim::try_from_public_key(private_key.verifying_key()).unwrap(),
                DEFAULT_VALIDATION.to_owned(),
            )
            .unwrap();

        // The inner JWT value of `VerifiedJwt` is exactly the same as the `UnverifiedJwt`.
        let VerifiedJwt { jwt, .. } = verified_jwt;
        assert_eq!(jwt, unverified_jwt);
    }

    #[test]
    fn test_sign_multiple_and_verify() {
        let key1 = MockRemoteEcdsaKey::new_random("key1".to_string());
        let key2 = MockRemoteEcdsaKey::new_random("key2".to_string());
        let wscd = DisclosureMockRemoteWscd::new(vec![key1.clone(), key2.clone()]);

        let message1 = ToyMessage {
            number: 1,
            string: "foo".to_string(),
        };
        let message2 = ToyMessage {
            number: 2,
            string: "bar".to_string(),
        };
        let mut payloads_and_keys = vec_nonempty![(message1.clone(), &key1)];

        // Make a single `SignedJWt`.
        let signed_jwts = SignedJwt::sign_multiple(
            payloads_and_keys.nonempty_iter().map(|(payload, key)| (payload, *key)),
            &wscd,
        )
        .now_or_never()
        .unwrap()
        .expect("signing a single JWTs using WSCD should succeed");

        // Check that the JWT can be parsed back to its input payload.
        let (_, parsed) = signed_jwts
            .iter()
            .exactly_one()
            .unwrap()
            .as_ref()
            .parse_and_verify(JwtDecodingKey::from(key1.verifying_key()), &*ESP256_ONLY_VALIDATION)
            .unwrap();

        assert_eq!(parsed, message1);

        // Make two `UnverifiedJwt`s and two `VerifiedJwt`s.
        payloads_and_keys.push((message2.clone(), &key2));

        let signed_jwts = SignedJwt::sign_multiple(
            payloads_and_keys.nonempty_iter().map(|(payload, key)| (payload, *key)),
            &wscd,
        )
        .now_or_never()
        .unwrap()
        .expect("signing multiple JWTs using WSCD should succeed");

        // Check that the JWTs can be parsed back to their input payload.
        for ((signed_jwt, key), expected_message) in
            signed_jwts.iter().zip_eq([&key1, &key2]).zip_eq([&message1, &message2])
        {
            let (_, parsed) = signed_jwt
                .as_ref()
                .parse_and_verify(JwtDecodingKey::from(key.verifying_key()), &*ESP256_ONLY_VALIDATION)
                .unwrap();

            assert_eq!(parsed, *expected_message);
        }
    }

    #[tokio::test]
    async fn test_sub_required() {
        let private_key = SigningKey::generate();
        let t = ToyMessage::default();

        // create a new JWT without a `sub`
        let jwt = SignedJwt::sign(&t, &private_key).await.unwrap().into_unverified();
        let jwt_message: HashMap<String, serde_json::Value> = part(1, jwt.serialization());
        assert!(!jwt_message.contains_key("sub"));

        // verification fails because `sub` is required
        jwt.parse_and_verify_with_sub(private_key.verifying_key()).unwrap_err();

        // we can parse and verify the JWT if we don't require the `sub` field to be present
        let (_, parsed) = jwt
            .parse_and_verify(
                JwtDecodingKey::from(private_key.verifying_key()),
                &*ESP256_ONLY_VALIDATION,
            )
            .unwrap();

        assert_eq!(t, parsed);
    }

    /// Decode and deserialize the specified part of the JWT.
    fn part<T: DeserializeOwned>(i: u8, jwt: &str) -> T {
        let bts = BASE64_URL_SAFE_NO_PAD
            .decode(jwt.split('.').take((i + 1) as usize).last().unwrap())
            .unwrap();
        serde_json::from_slice(&bts).unwrap()
    }

    #[tokio::test]
    async fn test_json_jwt_serialization() {
        let private_key = SigningKey::generate();

        let jwt = SignedJwt::sign(&ToyMessage::default(), &private_key)
            .await
            .unwrap()
            .into_unverified();

        let json_jwt_one: JsonJwt<_> = vec_nonempty![jwt.clone()].try_into().unwrap();
        assert_matches!(json_jwt_one.signatures, JsonJwtSignatures::Flattened { .. });
        let serialized = serde_json::to_string(&json_jwt_one).unwrap();

        let deserialized: JsonJwt<ToyMessage> = serde_json::from_str(&serialized).unwrap();
        assert_matches!(deserialized.signatures, JsonJwtSignatures::Flattened { .. });

        let json_jwt_two: JsonJwt<_> = vec_nonempty![jwt.clone(), jwt.clone()].try_into().unwrap();
        assert_matches!(json_jwt_two.signatures, JsonJwtSignatures::General { .. });
        let serialized = serde_json::to_string(&json_jwt_two).unwrap();
        let deserialized: JsonJwt<ToyMessage> = serde_json::from_str(&serialized).unwrap();
        assert_matches!(deserialized.signatures, JsonJwtSignatures::General { .. });

        // Construct a JsonJwt having one signature but which uses JsonJwtSignatures::General
        let JsonJwtSignatures::General { signatures } = json_jwt_two.signatures else {
            panic!("expected the JsonJwtSignatures::General variant") // we actually already checked this above
        };
        let mut signatures = signatures.into_inner();
        signatures.pop();
        let json_jwt_mixed = JsonJwt::<ToyMessage> {
            payload: json_jwt_two.payload,
            signatures: JsonJwtSignatures::General {
                signatures: signatures.try_into().unwrap(),
            },
            _phantomdata: PhantomData,
        };

        // We can (de)serialize such instances even though we don't produce them ourselves
        let serialized = serde_json::to_string(&json_jwt_mixed).unwrap();
        let deserialized: JsonJwt<ToyMessage> = serde_json::from_str(&serialized).unwrap();
        assert_matches!(deserialized.signatures, JsonJwtSignatures::General { .. });
    }

    #[tokio::test]
    async fn test_parse_and_verify_jwt_with_cert() {
        let ca = Ca::generate_mock();
        let keypair = ca.generate_wrpac_verifier_mock().unwrap();

        let payload = json!({"hello": "world"});
        let jwt = SignedJwt::sign_with_certificate(&payload, &keypair)
            .await
            .unwrap()
            .into_unverified();

        let (header, deserialized) = jwt
            .parse_and_verify_against_trust_anchors(
                &ca.to_trust_anchors(),
                &TimeGenerator,
                None,
                DEFAULT_VALIDATION.to_owned(),
            )
            .unwrap();

        assert_eq!(deserialized, payload);
        assert_eq!(header.x5c.into_first(), *keypair.certificate());
    }

    #[tokio::test]
    async fn test_parse_and_verify_jwt_with_cert_and_crl() {
        let server = MockServer::start_async().await;
        let crl_url = server.url("/crl.der").parse().unwrap();
        let ca = Ca::generate_mock();
        let keypair = ca
            .generate_key_pair(
                DistinguishedName::create_mock("verifier"),
                CertificateConfiguration {
                    crl_distribution_points: vec![crl_url],
                    ..Default::default()
                },
            )
            .unwrap();
        let crl_mock = server
            .mock_async(|when, then| {
                when.method(GET).path("/crl.der");
                then.status(200).body(ca.generate_crl(vec![], 1).unwrap().der());
            })
            .await;
        let crl_verifier = CertificateCrlVerifier::new(httpmock_reqwest_client_builder().build().unwrap(), 1);

        let payload = json!({"hello": "world"});
        let jwt = SignedJwt::sign_with_certificate(&payload, &keypair)
            .await
            .unwrap()
            .into_unverified();

        let (header, deserialized) = jwt
            .parse_and_verify_against_trust_anchors_with_crl(
                &ca.to_trust_anchors(),
                &crl_verifier,
                &TimeGenerator,
                None,
                DEFAULT_VALIDATION.to_owned(),
            )
            .await
            .unwrap();

        assert_eq!(deserialized, payload);
        assert_eq!(header.x5c.into_first(), *keypair.certificate());
        crl_mock.assert_calls_async(1).await;
    }

    #[rstest]
    #[case::without_root(false)]
    #[case::with_root(true)]
    #[tokio::test]
    async fn test_parse_and_verify_jwt_with_cert_and_crl_requires_distribution_point(#[case] include_root: bool) {
        let ca = Ca::generate_mock();
        let keypair = ca.generate_wrpac_verifier_mock().unwrap();
        let crl_verifier = CertificateCrlVerifier::new(httpmock_reqwest_client_builder().build().unwrap(), 1);
        let mut certs = vec_nonempty![keypair.certificate().clone()];
        if include_root {
            certs.push(ca.as_borrowing_certificate().unwrap());
        }

        let jwt = SignedJwt::sign_with_header(
            HeaderWithX5c::from_certs(certs),
            &json!({"hello": "world"}),
            keypair.private_key(),
        )
        .await
        .unwrap()
        .into_unverified();

        let error = jwt
            .parse_and_verify_against_trust_anchors_with_crl(
                &ca.to_trust_anchors(),
                &crl_verifier,
                &TimeGenerator,
                None,
                DEFAULT_VALIDATION.to_owned(),
            )
            .await
            .expect_err("certificate without a CRL distribution point should be rejected");

        assert_matches!(
            error,
            JwtX5cVerifyError::CertificateCrlValidation(CertificateCrlVerificationError::NoCrlDistributionPoint)
        );
    }

    #[tokio::test]
    async fn test_parse_and_verify_with_cnf() {
        let private_key = SigningKey::generate();
        let payload = ToyMessage::default();
        let jwt = SignedJwt::sign(&payload, &private_key).await.unwrap().into_unverified();

        let cnf = ConfirmationClaim::try_from_public_key(private_key.verifying_key()).unwrap();
        let (_, parsed) = jwt
            .parse_and_verify_with_cnf(&cnf, DEFAULT_VALIDATION.to_owned())
            .unwrap();
        assert_eq!(parsed, payload);

        let verified = jwt
            .clone()
            .into_verified_with_cnf(&cnf, DEFAULT_VALIDATION.to_owned())
            .unwrap();
        assert_eq!(*verified.payload(), payload);

        // The JWT should not verify against the key in another `cnf` claim.
        let other_cnf = ConfirmationClaim::try_from_public_key(SigningKey::generate().verifying_key()).unwrap();
        let error = jwt
            .parse_and_verify_with_cnf(&other_cnf, DEFAULT_VALIDATION.to_owned())
            .expect_err("JWT should not verify against another key");
        assert_matches!(error, JwtVerifyError::Validation(e) if *e.kind() == ErrorKind::InvalidSignature);
    }

    #[tokio::test]
    async fn test_parse_and_verify_jwt_with_jwk() {
        let signing_key = SigningKey::generate();

        let payload = json!({"hello": "world"});
        let jwt = SignedJwt::sign_with_jwk(&payload, &signing_key)
            .await
            .unwrap()
            .into_unverified();

        let (header, deserialized, public_key) = jwt.parse_and_verify_with_jwk(DEFAULT_VALIDATION.to_owned()).unwrap();

        assert_eq!(deserialized, payload);
        assert_eq!(public_key, header.public_key().unwrap());
        assert_eq!(public_key, PublicKey::from(*signing_key.verifying_key()));

        let (header, deserialized) = jwt
            .parse_and_verify_with_expected_jwk(
                PublicKey::from(*signing_key.verifying_key()),
                ESP256_ONLY_VALIDATION.to_owned(),
            )
            .unwrap();

        assert_eq!(deserialized, payload);
        assert_eq!(
            header.public_key().unwrap(),
            PublicKey::from(*signing_key.verifying_key())
        );
    }

    #[tokio::test]
    async fn test_parse_and_verify_jwt_with_wrong_jwk() {
        let signing_key = SigningKey::generate();

        let payload = json!({"hello": "world"});
        let jwt = SignedJwt::sign_with_jwk(&payload, &signing_key)
            .await
            .unwrap()
            .into_unverified();

        let (header, deserialized, public_key) = jwt.parse_and_verify_with_jwk(DEFAULT_VALIDATION.to_owned()).unwrap();

        assert_eq!(deserialized, payload);
        assert_eq!(public_key, header.public_key().unwrap());
        assert_eq!(public_key, PublicKey::from(*signing_key.verifying_key()));

        let wrong_key = SigningKey::generate();
        let error = jwt
            .parse_and_verify_with_expected_jwk(
                PublicKey::from(*wrong_key.verifying_key()),
                ESP256_ONLY_VALIDATION.to_owned(),
            )
            .expect_err("should fail because the expected key is different from the actual key");

        assert_matches!(error, JwtVerifyError::Validation(_));
    }

    #[tokio::test]
    async fn test_parse_and_verify_by_kid() {
        let signing_key = SigningKey::generate();
        let kid = signing_key.kid().to_string();

        let mut jwk = jwk_from_public_key(&PublicKeyRef::from(signing_key.verifying_key())).unwrap();
        jwk.common.key_id = Some(kid.clone());
        let jwks = JwkSet { keys: vec![jwk] };

        let payload = ToyMessage::default();
        let jwt: UnverifiedJwt<ToyMessage, HeaderWithKid> = SignedJwt::sign_with_kid(&payload, &signing_key)
            .await
            .unwrap()
            .into_unverified();

        let (verified_header, deserialized) = jwt
            .parse_and_verify_by_kid(&jwks, DEFAULT_VALIDATION.to_owned())
            .unwrap();

        assert_eq!(deserialized, payload);
        assert_eq!(verified_header.kid, kid);
    }

    #[tokio::test]
    async fn test_parse_and_verify_by_kid_not_found() {
        let signing_key = SigningKey::generate();
        let kid = "my-key-id".to_owned();

        // The JwkSet holds the correct key but under a different kid.
        let mut jwk = jwk_from_public_key(&PublicKeyRef::from(signing_key.verifying_key())).unwrap();
        jwk.common.key_id = Some("other-key-id".to_owned());
        let jwks = JwkSet { keys: vec![jwk] };

        let payload = ToyMessage::default();
        let header = Header {
            alg: Algorithm::ES256,
            kid: Some(kid),
            ..Default::default()
        };
        let jwt: UnverifiedJwt<ToyMessage, HeaderWithKid> = SignedJwt::sign_with_header(header, &payload, &signing_key)
            .await
            .unwrap()
            .into_unverified()
            .serialization()
            .parse()
            .unwrap();

        let err = jwt
            .parse_and_verify_by_kid(&jwks, DEFAULT_VALIDATION.to_owned())
            .unwrap_err();

        assert_matches!(err, JwtVerifyError::KeyNotFound(_));
    }

    #[tokio::test]
    async fn test_parse_and_verify_by_kid_wrong_key() {
        let signing_key = SigningKey::generate();
        let other_key = SigningKey::generate();
        let kid = "my-key-id".to_owned();

        // The JwkSet holds a different key's JWK under the matching kid.
        let mut jwk = jwk_from_public_key(&PublicKeyRef::from(other_key.verifying_key())).unwrap();
        jwk.common.key_id = Some(kid.clone());
        let jwks = JwkSet { keys: vec![jwk] };

        let payload = ToyMessage::default();
        let header = Header {
            alg: Algorithm::ES256,
            kid: Some(kid),
            ..Default::default()
        };
        let jwt: UnverifiedJwt<ToyMessage, HeaderWithKid> = SignedJwt::sign_with_header(header, &payload, &signing_key)
            .await
            .unwrap()
            .into_unverified()
            .serialization()
            .parse()
            .unwrap();

        let err = jwt
            .parse_and_verify_by_kid(&jwks, DEFAULT_VALIDATION.to_owned())
            .unwrap_err();

        assert_matches!(err, JwtVerifyError::Validation(_));
    }

    #[rstest]
    #[case::without_root(false)]
    #[case::with_root(true)]
    #[tokio::test]
    async fn test_parse_and_verify_jwt_with_cert_intermediates(#[case] include_root: bool) {
        // Generate a chain of certificates
        let ca = Ca::generate_with_intermediate_count(
            DistinguishedName::create_mock("myca"),
            CertificateConfiguration::default(),
            3,
        )
        .unwrap();
        let cert_config = CertificateConfiguration::default();
        let intermediate1 = ca
            .generate_intermediate(DistinguishedName::create_mock("myintermediate1"), cert_config.clone())
            .unwrap();
        let intermediate2 = intermediate1
            .generate_intermediate(DistinguishedName::create_mock("myintermediate2"), cert_config.clone())
            .unwrap();
        let intermediate3 = intermediate2
            .generate_intermediate(DistinguishedName::create_mock("myintermediate3"), cert_config)
            .unwrap();
        let keypair = intermediate3.generate_wrpac_verifier_mock().unwrap();

        // Construct a JWT with the `x5c` field containing the X.509 certificates
        // of the leaf certificate and the intermediates, in reverse order.
        let payload = json!({"hello": "world"});
        let mut certs = vec_nonempty![
            keypair.certificate().to_owned(),
            intermediate3.as_borrowing_certificate().unwrap(),
            intermediate2.as_borrowing_certificate().unwrap(),
            intermediate1.as_borrowing_certificate().unwrap(),
        ];
        if include_root {
            certs.push(ca.as_borrowing_certificate().unwrap());
        }

        let jwt = SignedJwt::sign_with_header(HeaderWithX5c::from_certs(certs), &payload, keypair.private_key())
            .await
            .unwrap()
            .into_unverified();

        // Verifying this JWT against the CA's trust anchor should succeed.
        let (header, deserialized) = jwt
            .parse_and_verify_against_trust_anchors(
                &ca.to_trust_anchors(),
                &TimeGenerator,
                None,
                DEFAULT_VALIDATION.to_owned(),
            )
            .unwrap();

        assert_eq!(deserialized, payload);
        assert_eq!(header.x5c.into_first(), *keypair.certificate());
    }

    #[rstest]
    #[case::without_crl(false)]
    #[case::with_crl(true)]
    #[tokio::test]
    async fn test_rejects_jwt_with_untrusted_root_in_x5c(#[case] check_crl: bool) {
        let ca = Ca::generate_mock();
        let keypair = ca.generate_wrpac_verifier_mock_with_crl().unwrap();
        let certs = vec_nonempty![keypair.certificate().clone(), ca.as_borrowing_certificate().unwrap()];

        let payload = json!({"hello": "world"});
        let jwt = SignedJwt::sign_with_header(HeaderWithX5c::from_certs(certs), &payload, keypair.private_key())
            .await
            .unwrap()
            .into_unverified();

        let other_ca = Ca::generate(DistinguishedName::create_mock("otherca"), Default::default()).unwrap();
        let trust_anchors = other_ca.to_trust_anchors();
        let result = if check_crl {
            jwt.parse_and_verify_against_trust_anchors_with_crl(
                &trust_anchors,
                &MockCertificateCrlVerifier::default(),
                &TimeGenerator,
                None,
                DEFAULT_VALIDATION.to_owned(),
            )
            .await
        } else {
            jwt.parse_and_verify_against_trust_anchors(
                &trust_anchors,
                &TimeGenerator,
                None,
                DEFAULT_VALIDATION.to_owned(),
            )
        };
        assert_matches!(
            result,
            Err(JwtX5cVerifyError::CertificateValidation(
                CertificateVerifyError::Verification(_)
            ))
        );
    }

    #[tokio::test]
    async fn test_parse_and_verify_jwt_with_trust_anchor_in_x5c() {
        let ca = Ca::generate_mock();
        let keypair = ca.generate_wrpac_verifier_mock().unwrap();

        let ca_cert = ca.as_borrowing_certificate().unwrap();

        // Put the ca_cert in both the certificate list and the trust anchors.
        let certs = vec_nonempty![keypair.certificate().to_owned(), ca_cert];
        let trust_anchors = ca.to_trust_anchors();

        let payload = json!({"hello": "world"});
        let jwt = SignedJwt::sign_with_header(
            HeaderWithX5c::from_certs(certs.clone()),
            &payload,
            keypair.private_key(),
        )
        .await
        .unwrap()
        .into_unverified();

        let (header, deserialized) = jwt
            .parse_and_verify_against_trust_anchors(&trust_anchors, &TimeGenerator, None, DEFAULT_VALIDATION.to_owned())
            .unwrap();

        assert_eq!(header.x5c, certs);
        assert_eq!(deserialized, payload);
    }

    #[tokio::test]
    async fn test_parse_and_verify_jwt_with_trust_anchor_in_x5c_with_crl() {
        let ca = Ca::generate_mock();
        let keypair = ca.generate_wrpac_verifier_mock_with_crl().unwrap();
        let crl_verifier = MockCertificateCrlVerifier::new_for_ca(&ca);

        let ca_cert = ca.as_borrowing_certificate().unwrap();

        // Put the ca_cert in both the certificate list and the trust anchors.
        let certs = vec_nonempty![keypair.certificate().to_owned(), ca_cert];
        let trust_anchors = ca.to_trust_anchors();

        let payload = json!({"hello": "world"});
        let jwt = SignedJwt::sign_with_header(
            HeaderWithX5c::from_certs(certs.clone()),
            &payload,
            keypair.private_key(),
        )
        .await
        .unwrap()
        .into_unverified();

        let (header, deserialized) = jwt
            .parse_and_verify_against_trust_anchors_with_crl(
                &trust_anchors,
                &crl_verifier,
                &TimeGenerator,
                None,
                DEFAULT_VALIDATION.to_owned(),
            )
            .await
            .unwrap();

        assert_eq!(header.x5c, certs);
        assert_eq!(deserialized, payload);
    }

    #[rstest]
    #[case::without_crl(false)]
    #[case::with_crl(true)]
    #[tokio::test]
    async fn test_rejects_jwt_with_trust_anchor_as_leaf(#[case] check_crl: bool) {
        let ca = Ca::generate_mock();
        let jwt = SignedJwt::sign_with_header(
            HeaderWithX5c::from_certs(vec_nonempty![ca.as_borrowing_certificate().unwrap()]),
            &json!({"hello": "world"}),
            &ca.to_signing_key().unwrap(),
        )
        .await
        .unwrap()
        .into_unverified();
        let trust_anchors = ca.to_trust_anchors();

        let result = if check_crl {
            jwt.parse_and_verify_against_trust_anchors_with_crl(
                &trust_anchors,
                &MockCertificateCrlVerifier::default(),
                &TimeGenerator,
                None,
                DEFAULT_VALIDATION.to_owned(),
            )
            .await
        } else {
            jwt.parse_and_verify_against_trust_anchors(
                &trust_anchors,
                &TimeGenerator,
                None,
                DEFAULT_VALIDATION.to_owned(),
            )
        };
        assert_matches!(
            result,
            Err(JwtX5cVerifyError::CertificateValidation(
                CertificateVerifyError::EndEntityIsTrustAnchor
            ))
        );
    }

    #[rstest]
    #[case::without_crl(false)]
    #[case::with_crl(true)]
    #[tokio::test]
    async fn test_rejects_invalid_signature_with_trust_anchor_in_x5c(#[case] check_crl: bool) {
        let ca = Ca::generate_mock();
        let keypair = ca.generate_wrpac_verifier_mock_with_crl().unwrap();
        let certs = vec_nonempty![keypair.certificate().clone(), ca.as_borrowing_certificate().unwrap()];
        let jwt = SignedJwt::sign_with_header(
            HeaderWithX5c::from_certs(certs),
            &json!({"hello": "world"}),
            &SigningKey::generate(),
        )
        .await
        .unwrap()
        .into_unverified();
        let trust_anchors = ca.to_trust_anchors();

        let result = if check_crl {
            jwt.parse_and_verify_against_trust_anchors_with_crl(
                &trust_anchors,
                &MockCertificateCrlVerifier::new_for_ca(&ca),
                &TimeGenerator,
                None,
                DEFAULT_VALIDATION.to_owned(),
            )
            .await
        } else {
            jwt.parse_and_verify_against_trust_anchors(
                &trust_anchors,
                &TimeGenerator,
                None,
                DEFAULT_VALIDATION.to_owned(),
            )
        };
        assert_matches!(result, Err(JwtX5cVerifyError::JwtVerify(JwtVerifyError::Validation(_))));
    }

    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    enum ToyEnum {
        Variant,
    }

    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    struct MessageWithEnum {
        number: u8,
        string: String,
        enumerate: ToyEnum,
    }

    #[rstest]
    #[case(ToyMessage::default())]
    #[case(ToyMessage { number: 1, string: "a".to_string() })]
    #[case(MessageWithEnum  { number: 1, string: "a".to_string(), enumerate: ToyEnum::Variant })]
    fn test_payload_with_sub_deserialize<U>(#[case] u: U)
    where
        U: Serialize + DeserializeOwned + Debug + PartialEq + Eq,
    {
        let t = PayloadWithSub {
            payload: u,
            sub: Cow::Borrowed("sub"),
        };
        let serialized = serde_json::to_string(&t).unwrap();
        let deserialized: U = serde_json::from_str(&serialized).unwrap();
        assert_eq!(deserialized, t.payload);
        let deserialized: PayloadWithSub<U> = serde_json::from_str(&serialized).unwrap();
        assert_eq!(deserialized.payload, t.payload);
        assert_eq!(deserialized.sub, t.sub);
    }

    #[tokio::test]
    async fn test_verify_with_trailing_spaces() {
        let private_key = SigningKey::generate();
        let t = ToyMessage::default();
        let signed_jwt = SignedJwt::sign(&t, &private_key).await.unwrap();

        // Parse JWT from text with trailing spaces
        let text_jwt = signed_jwt.clone().into_unverified().serialization + "\n";
        let verified_jwt = text_jwt
            .parse::<UnverifiedJwt<_>>()
            .unwrap()
            .into_verified_with_cnf(
                &ConfirmationClaim::try_from_public_key(private_key.verifying_key()).unwrap(),
                DEFAULT_VALIDATION.to_owned(),
            )
            .unwrap();

        assert_eq!(signed_jwt.into_verified(), verified_jwt);
    }

    #[tokio::test]
    async fn axum_response_of_signed_jwt() {
        let signed_jwt = SignedJwt::<()>("abc.def.ghi".parse().unwrap());
        let response = signed_jwt.into_response();

        assert_eq!(response.status(), ::axum::http::StatusCode::OK);
        assert_eq!(
            response.headers()[::axum::http::header::CONTENT_TYPE],
            "application/jwt"
        );

        let body = ::axum::body::to_bytes(response.into_body(), 1024).await.unwrap();
        assert_eq!(body, "abc.def.ghi".as_bytes());
    }

    enum PrivateKey {
        P256(p256::ecdsa::SigningKey),
        P384(p384::ecdsa::SigningKey),
        Rsa(rsa::PrivateKey),
    }

    impl PrivateKey {
        fn encoding_key(&self) -> EncodingKey {
            match self {
                PrivateKey::P256(key) => EncodingKey::from_ec_der(key.to_pkcs8_der().unwrap().as_bytes()),
                PrivateKey::P384(key) => EncodingKey::from_ec_der(key.to_pkcs8_der().unwrap().as_bytes()),
                PrivateKey::Rsa(key) => EncodingKey::from_rsa_der(key.to_pkcs1_der().unwrap().as_bytes()),
            }
        }

        fn public_key(&self) -> PublicKey {
            match self {
                PrivateKey::P256(key) => PublicKey::ESP256(*key.verifying_key()),
                PrivateKey::P384(key) => PublicKey::ESP384(*key.verifying_key()),
                PrivateKey::Rsa(key) => PublicKey::RSA(key.to_public_key().try_into().unwrap()),
            }
        }
    }

    #[rstest]
    #[case::ecdsa_p256(PrivateKey::P256(p256::ecdsa::SigningKey::generate()), Algorithm::ES256)]
    #[case::ecdsa_p384(PrivateKey::P384(p384::ecdsa::SigningKey::generate()), Algorithm::ES384)]
    #[case::rsa2048_rs256(PrivateKey::Rsa(rsa::PrivateKey::from_pkcs8_pem(include_str!("../test/rsa2048.pem")).unwrap()), Algorithm::RS256)]
    #[case::rsa3072_rs384(PrivateKey::Rsa(rsa::PrivateKey::from_pkcs8_pem(include_str!("../test/rsa3072.pem")).unwrap()), Algorithm::RS384)]
    #[case::rsa4096_rs512(PrivateKey::Rsa(rsa::PrivateKey::from_pkcs8_pem(include_str!("../test/rsa4096.pem")).unwrap()), Algorithm::RS512)]
    #[case::rsa2048_ps256(PrivateKey::Rsa(rsa::PrivateKey::from_pkcs8_pem(include_str!("../test/rsa2048.pem")).unwrap()), Algorithm::PS256)]
    #[case::rsa3072_ps384(PrivateKey::Rsa(rsa::PrivateKey::from_pkcs8_pem(include_str!("../test/rsa3072.pem")).unwrap()), Algorithm::PS384)]
    #[case::rsa4096_ps512(PrivateKey::Rsa(rsa::PrivateKey::from_pkcs8_pem(include_str!("../test/rsa4096.pem")).unwrap()), Algorithm::PS512)]
    fn test_sign_and_verify_with_algorithms(#[case] private_key: PrivateKey, #[case] algorithm: Algorithm) {
        let payload = ToyMessage::default();

        let header = Header::new(algorithm);
        let token_str = jsonwebtoken::encode(&header, &payload, &private_key.encoding_key()).unwrap();

        let unverified: UnverifiedJwt<ToyMessage> = token_str.parse().unwrap();

        let public_key = private_key.public_key();
        let validation =
            JwtValidation::default_with_algorithms(public_key.as_public_key_ref().supported_algorithms().to_vec())
                .try_into_validation()
                .unwrap();

        let decoding_key = JwtDecodingKey::try_from(&public_key).unwrap();
        let (_, parsed) = unverified.parse_and_verify(&decoding_key, &validation).unwrap();

        assert_eq!(parsed, payload);
    }

    #[rstest]
    #[case::brainpool_p256(PublicKey::ESB256(*ecdsa::SigningKey::<bp256::BrainpoolP256r1>::generate().verifying_key()))]
    #[case::brainpool_p384(PublicKey::ESB384(*ecdsa::SigningKey::<bp384::BrainpoolP384r1>::generate().verifying_key()))]
    #[tokio::test]
    async fn test_brainpool_key_cannot_verify_jwt(#[case] public_key: PublicKey) {
        let signed = SignedJwt::sign(&ToyMessage::default(), &SigningKey::generate())
            .await
            .unwrap();

        // jsonwebtoken does not support Brainpool curves
        let error = signed
            .into_unverified()
            .into_verified(&public_key, DEFAULT_VALIDATION.to_owned())
            .expect_err("verifying a JWT with a Brainpool key should fail");

        assert_matches!(error, JwtVerifyError::UnsupportedPublicKey(_));
    }

    #[test]
    fn test_config_key_with_kid() {
        let kid = "v1".try_into().unwrap();

        let keypair = SigningKey::generate();
        let public_key = DerVerifyingKey::from(*keypair.verifying_key());

        let key_with_kid = VerifyingKeyWithKid {
            kid,
            public_key: public_key.clone(),
        };
        assert_matches!(key_with_kid.find("v1").unwrap(), Some(PublicKeyRef::ESP256(found_key)) if found_key == public_key.as_inner());
        assert!(key_with_kid.find("v2").unwrap().is_none());
    }
}

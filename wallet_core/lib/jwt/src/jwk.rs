use base64::prelude::*;
use crypto::keys::AsPublicKeyRef;
use crypto::keys::PublicKey;
use crypto::keys::PublicKeyRef;
use ecdsa::elliptic_curve::AffinePoint;
use ecdsa::elliptic_curve::CurveArithmetic;
use ecdsa::elliptic_curve::FieldBytes;
use ecdsa::elliptic_curve::FieldBytesSize;
use ecdsa::elliptic_curve::sec1;
use jsonwebtoken::jwk;
pub use jsonwebtoken::jwk::AlgorithmParameters;
use jsonwebtoken::jwk::EllipticCurve;
pub use jsonwebtoken::jwk::Jwk;
pub use jsonwebtoken::jwk::JwkSet;
use rsa::BoxedUint;
use rsa::traits::PublicKeyParts;

use crate::error::JwkConversionError;

/// Converts a [`PublicKey`] to a JWK.
pub fn jwk_from_public_key(value: &impl AsPublicKeyRef) -> Result<Jwk, JwkConversionError> {
    Ok(Jwk {
        common: Default::default(),
        algorithm: jwk_alg_from_public_key(value)?,
    })
}

pub fn jwk_alg_from_public_key(value: &impl AsPublicKeyRef) -> Result<jwk::AlgorithmParameters, JwkConversionError> {
    match value.as_public_key_ref() {
        PublicKeyRef::ESP256(key) => jwk_alg_from_ecdsa(key),
        PublicKeyRef::ESP384(key) => jwk_alg_from_ecdsa(key),
        // jsonwebtoken cannot represent Brainpool curves in a JWK
        PublicKeyRef::ESB256(_) | PublicKeyRef::ESB384(_) => Err(JwkConversionError::UnsupportedPublicKey),
        PublicKeyRef::RSA(key) => Ok(jwk_alg_from_rsa(key.as_ref())),
    }
}

trait EcdsaCurveInfo {
    fn curve() -> jwk::EllipticCurve;
}

impl EcdsaCurveInfo for p256::NistP256 {
    fn curve() -> jwk::EllipticCurve {
        jwk::EllipticCurve::P256
    }
}

impl EcdsaCurveInfo for p384::NistP384 {
    fn curve() -> jwk::EllipticCurve {
        jwk::EllipticCurve::P384
    }
}

fn jwk_alg_from_ecdsa<C: ecdsa::EcdsaCurve + CurveArithmetic + EcdsaCurveInfo>(
    value: &ecdsa::VerifyingKey<C>,
) -> Result<jwk::AlgorithmParameters, JwkConversionError>
where
    AffinePoint<C>: sec1::FromSec1Point<C> + sec1::ToSec1Point<C>,
    FieldBytesSize<C>: sec1::ModulusSize,
{
    let point = value.to_sec1_point(false);
    Ok(jwk::AlgorithmParameters::EllipticCurve(
        jwk::EllipticCurveKeyParameters {
            key_type: jwk::EllipticCurveKeyType::EC,
            curve: C::curve(),
            x: BASE64_URL_SAFE_NO_PAD.encode(point.x().ok_or(JwkConversionError::MissingCoordinate)?),
            y: BASE64_URL_SAFE_NO_PAD.encode(point.y().ok_or(JwkConversionError::MissingCoordinate)?),
        },
    ))
}

fn jwk_alg_from_rsa(value: &rsa::PublicKey) -> jwk::AlgorithmParameters {
    jwk::AlgorithmParameters::RSA(jwk::RSAKeyParameters {
        key_type: jwk::RSAKeyType::RSA,
        n: BASE64_URL_SAFE_NO_PAD.encode(value.n().to_be_bytes()),
        e: BASE64_URL_SAFE_NO_PAD.encode(value.e().to_be_bytes()),
    })
}

/// Converts a JWK into a [`PublicKey`].
pub fn jwk_to_public_key(value: &Jwk) -> Result<PublicKey, JwkConversionError> {
    match &value.algorithm {
        AlgorithmParameters::EllipticCurve(params) => ec_jwk_to_public_key(params),
        AlgorithmParameters::RSA(params) => rsa_jwk_to_public_key(params),
        alg => Err(JwkConversionError::UnsupportedJwkAlgorithm(alg.to_owned())),
    }
}

fn ec_jwk_to_public_key(params: &jwk::EllipticCurveKeyParameters) -> Result<PublicKey, JwkConversionError> {
    let x = base64url_decode(&params.x)?;
    let y = base64url_decode(&params.y)?;

    match &params.curve {
        EllipticCurve::P256 => coordinates_to_verifying_key(&x, &y).map(PublicKey::ESP256),
        EllipticCurve::P384 => coordinates_to_verifying_key(&x, &y).map(PublicKey::ESP384),
        curve => Err(JwkConversionError::UnsupportedJwkEcCurve(curve.to_owned())),
    }
}

fn coordinates_to_verifying_key<C: ecdsa::EcdsaCurve + CurveArithmetic>(
    x: &[u8],
    y: &[u8],
) -> Result<ecdsa::VerifyingKey<C>, JwkConversionError>
where
    AffinePoint<C>: sec1::FromSec1Point<C> + sec1::ToSec1Point<C>,
    FieldBytesSize<C>: sec1::ModulusSize,
{
    let x: &FieldBytes<C> = x.try_into().map_err(JwkConversionError::InvalidCoordinate)?;
    let y: &FieldBytes<C> = y.try_into().map_err(JwkConversionError::InvalidCoordinate)?;
    ecdsa::VerifyingKey::<C>::from_sec1_point(&ecdsa::Sec1Point::<C>::from_affine_coordinates(x, y, false))
        .map_err(JwkConversionError::InvalidEcKey)
}

fn rsa_jwk_to_public_key(params: &jwk::RSAKeyParameters) -> Result<PublicKey, JwkConversionError> {
    let n = base64url_decode(&params.n)?;
    let e = base64url_decode(&params.e)?;

    rsa::PublicKey::new(
        BoxedUint::from_be_slice_vartime(&n),
        BoxedUint::from_be_slice_vartime(&e),
    )
    .map_err(JwkConversionError::InvalidRsaKey)?
    .try_into()
    .map_err(JwkConversionError::UnsupportedJwkRsaKeySize)
}

fn base64url_decode(s: &str) -> Result<Vec<u8>, JwkConversionError> {
    BASE64_URL_SAFE_NO_PAD
        .decode(s)
        .map_err(JwkConversionError::Base64Error)
}

#[cfg(test)]
mod tests {
    use std::assert_matches;

    use p256::elliptic_curve::Generate;
    use rsa::pkcs8::DecodePrivateKey;
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::p256(PublicKey::ESP256(*p256::ecdsa::SigningKey::generate().verifying_key()))]
    #[case::p384(PublicKey::ESP384(*p384::ecdsa::SigningKey::generate().verifying_key()))]
    #[case::rsa2048(PublicKey::try_from(rsa::PrivateKey::from_pkcs8_pem(include_str!("../test/rsa2048.pem")).unwrap().to_public_key()).unwrap())]
    fn jwk_roundtrip(#[case] public_key: PublicKey) {
        let jwk = jwk_from_public_key(&public_key).unwrap();
        let roundtripped = jwk_to_public_key(&jwk).unwrap();

        assert_eq!(roundtripped, public_key);
    }

    #[rstest]
    #[case::brainpool_p256(PublicKey::ESB256(*ecdsa::SigningKey::<bp256::BrainpoolP256r1>::generate().verifying_key()))]
    #[case::brainpool_p384(PublicKey::ESB384(*ecdsa::SigningKey::<bp384::BrainpoolP384r1>::generate().verifying_key()))]
    fn jwk_from_brainpool_key_is_unsupported(#[case] public_key: PublicKey) {
        // jsonwebtoken cannot represent Brainpool curves in a JWK
        assert_matches!(
            jwk_from_public_key(&public_key),
            Err(JwkConversionError::UnsupportedPublicKey)
        );
    }
}

use std::marker::PhantomData;

use ciborium::value::Value;
use coset::CoseMac0;
use coset::CoseMac0Builder;
use coset::CoseSign1;
use coset::CoseSign1Builder;
use coset::Header;
use coset::Label;
use coset::ProtectedHeader;
use coset::iana;
use crypto::keys::PublicKey;
use derive_more::AsRef;
use p256::ecdsa::signature::Verifier as _;
use ring::hmac;
use serde::de::DeserializeOwned;

use crate::error::CoseError;
use crate::header::CoseHeaderError;
use crate::header::HeaderWithAlg;
use crate::header::NoHeader;
use crate::header::validate_headers;
use crate::serialization::cbor_deserialize;

/// The algorithms with which this crate can verify a `COSE_Sign1` message.
pub const SUPPORTED_SIGN1_ALGORITHMS: &[iana::Algorithm] = &[
    iana::Algorithm::ES256,
    iana::Algorithm::ESP256,
    iana::Algorithm::ES384,
    iana::Algorithm::ESP384,
    iana::Algorithm::ESB256,
    iana::Algorithm::ESB384,
    iana::Algorithm::RS256,
    iana::Algorithm::RS384,
    iana::Algorithm::RS512,
    iana::Algorithm::PS256,
    iana::Algorithm::PS384,
    iana::Algorithm::PS512,
];

/// The algorithms with which this crate can verify a `COSE_Mac0` message.
pub const SUPPORTED_MAC0_ALGORITHMS: &[iana::Algorithm] = &[iana::Algorithm::HMAC_256_256];

/// Trait implemented by the supported COSE message types.
pub trait Cose {
    type Key;
    const ALGORITHMS: &[iana::Algorithm];

    fn payload(&self) -> Option<&[u8]>;
    fn protected(&self) -> &ProtectedHeader;
    fn unprotected(&self) -> &Header;
    fn verify(&self, key: &Self::Key) -> Result<(), CoseError>;

    fn validate_algorithm(&self) -> Result<iana::Algorithm, CoseError> {
        match self.protected().header.alg.as_ref() {
            Some(coset::Algorithm::Assigned(algorithm)) if Self::ALGORITHMS.contains(algorithm) => Ok(*algorithm),
            Some(algorithm) => Err(CoseError::UnsupportedAlgorithm(algorithm.clone())),
            None => Err(CoseError::MissingAlgorithm),
        }
    }
}

impl Cose for CoseSign1 {
    type Key = PublicKey;
    const ALGORITHMS: &[iana::Algorithm] = SUPPORTED_SIGN1_ALGORITHMS;

    fn payload(&self) -> Option<&[u8]> {
        self.payload.as_deref()
    }

    fn protected(&self) -> &ProtectedHeader {
        &self.protected
    }

    fn unprotected(&self) -> &Header {
        &self.unprotected
    }

    fn verify(&self, key: &PublicKey) -> Result<(), CoseError> {
        if self.payload.is_none() {
            return Err(CoseError::MissingPayload);
        }

        let algorithm = self.validate_algorithm()?;
        self.verify_signature(b"", |signature, data| {
            match (key, algorithm) {
                (PublicKey::ESP256(verifying_key), iana::Algorithm::ES256 | iana::Algorithm::ESP256) => {
                    p256::ecdsa::Signature::from_slice(signature)
                        .and_then(|signature| verifying_key.verify(data, &signature))
                        .map_err(CoseError::Esp256SignatureVerificationFailed)
                }
                (PublicKey::ESP384(verifying_key), iana::Algorithm::ES384 | iana::Algorithm::ESP384) => {
                    p384::ecdsa::Signature::from_slice(signature)
                        .and_then(|signature| verifying_key.verify(data, &signature))
                        .map_err(CoseError::Esp384SignatureVerificationFailed)
                }
                // ISO/IEC 18013-5:2021, section 9.1.3.6 allows ES256 and ES384 with Brainpool keys, next to the fully
                // specified ESB256 and ESB384 from RFC 9864.
                (PublicKey::ESB256(verifying_key), iana::Algorithm::ES256 | iana::Algorithm::ESB256) => {
                    bp256::r1::ecdsa::Signature::from_slice(signature)
                        .and_then(|signature| verifying_key.verify(data, &signature))
                        .map_err(CoseError::Esb256SignatureVerificationFailed)
                }
                (PublicKey::ESB384(verifying_key), iana::Algorithm::ES384 | iana::Algorithm::ESB384) => {
                    bp384::r1::ecdsa::Signature::from_slice(signature)
                        .and_then(|signature| verifying_key.verify(data, &signature))
                        .map_err(CoseError::Esb384SignatureVerificationFailed)
                }
                (PublicKey::RSA(rsa_public_key), iana::Algorithm::RS256) => {
                    verify_rsa_pkcs1v15::<sha2::Sha256>(data, signature, rsa_public_key.as_ref().clone())
                }
                (PublicKey::RSA(rsa_public_key), iana::Algorithm::RS384) => {
                    verify_rsa_pkcs1v15::<sha2::Sha384>(data, signature, rsa_public_key.as_ref().clone())
                }
                (PublicKey::RSA(rsa_public_key), iana::Algorithm::RS512) => {
                    verify_rsa_pkcs1v15::<sha2::Sha512>(data, signature, rsa_public_key.as_ref().clone())
                }
                (PublicKey::RSA(rsa_public_key), iana::Algorithm::PS256) => {
                    verify_rsa_pss::<sha2::Sha256>(data, signature, rsa_public_key.as_ref().clone())
                }
                (PublicKey::RSA(rsa_public_key), iana::Algorithm::PS384) => {
                    verify_rsa_pss::<sha2::Sha384>(data, signature, rsa_public_key.as_ref().clone())
                }
                (PublicKey::RSA(rsa_public_key), iana::Algorithm::PS512) => {
                    verify_rsa_pss::<sha2::Sha512>(data, signature, rsa_public_key.as_ref().clone())
                }
                (_, _) => Err(CoseError::MismatchAlgorithmWithPublicKey(algorithm)),
            }?;

            Ok(())
        })
    }
}

fn verify_rsa_pkcs1v15<D>(data: &[u8], signature: &[u8], public_key: rsa::PublicKey) -> Result<(), CoseError>
where
    D: sha2::Digest + rsa::pkcs8::AssociatedOid,
{
    rsa::pkcs1v15::Signature::try_from(signature)
        .and_then(|signature| {
            let verifying_key = rsa::pkcs1v15::VerifyingKey::<D>::new(public_key);
            verifying_key.verify(data, &signature)
        })
        .map_err(CoseError::RsaPkcs1v15SignatureVerificationFailed)
}

fn verify_rsa_pss<D>(data: &[u8], signature: &[u8], public_key: rsa::PublicKey) -> Result<(), CoseError>
where
    D: sha2::digest::Digest + sha2::digest::FixedOutputReset,
{
    rsa::pss::Signature::try_from(signature)
        .and_then(|signature| {
            let verifying_key = rsa::pss::VerifyingKey::<D>::new(public_key);
            verifying_key.verify(data, &signature)
        })
        .map_err(CoseError::RsaPssSignatureVerificationFailed)
}

impl Cose for CoseMac0 {
    type Key = hmac::Key;
    const ALGORITHMS: &[iana::Algorithm] = SUPPORTED_MAC0_ALGORITHMS;

    fn payload(&self) -> Option<&[u8]> {
        self.payload.as_deref()
    }

    fn protected(&self) -> &ProtectedHeader {
        &self.protected
    }

    fn unprotected(&self) -> &Header {
        &self.unprotected
    }

    fn verify(&self, key: &hmac::Key) -> Result<(), CoseError> {
        self.validate_algorithm()?;
        self.verify_payload_tag(
            b"",
            || CoseError::MissingPayload,
            |tag, data| hmac::verify(key, data, tag).map_err(|_| CoseError::MacVerificationFailed),
        )?;
        Ok(())
    }
}

/// A COSE message coupled to the Rust type of its CBOR payload and to the parameters its profile reads from the
/// protected header (`P`) and the unprotected header (`U`), which are parsed together with the message.
///
/// Neither the payload nor the headers are authenticated until the message has been verified.
#[derive(derive_more::Debug, PartialEq, Eq, AsRef)]
pub struct UnverifiedCose<C, T, P = HeaderWithAlg, U = NoHeader> {
    #[as_ref]
    cose: C,
    protected: P,
    unprotected: U,
    payload_type: PhantomData<T>,
}

impl<C, T, P, U> UnverifiedCose<C, T, P, U> {
    pub fn into_inner(self) -> C {
        self.cose
    }

    /// The parameters parsed from the protected header, without the signature or MAC of the message being verified.
    pub fn dangerous_protected_header(&self) -> &P {
        &self.protected
    }

    /// The parameters parsed from the unprotected header, which is not covered by the signature or MAC of the
    /// message.
    pub fn unprotected_header(&self) -> &U {
        &self.unprotected
    }
}

impl<C, T, P, U, PE, UE> UnverifiedCose<C, T, P, U>
where
    C: Cose,
    P: TryFrom<Header, Error = PE>,
    U: TryFrom<Header, Error = UE>,
{
    /// Couple a COSE message to its payload type, converting its headers to the header types of its profile.
    pub fn try_new(cose: C) -> Result<Self, CoseHeaderError<PE, UE>> {
        validate_headers(&cose.protected().header, cose.unprotected()).map_err(CoseHeaderError::Headers)?;

        let protected = P::try_from(cose.protected().header.clone()).map_err(CoseHeaderError::Protected)?;
        let unprotected = U::try_from(cose.unprotected().to_owned()).map_err(CoseHeaderError::Unprotected)?;

        Ok(Self {
            cose,
            protected,
            unprotected,
            payload_type: PhantomData,
        })
    }
}

impl<C: Clone, T, P: Clone, U: Clone> Clone for UnverifiedCose<C, T, P, U> {
    fn clone(&self) -> Self {
        Self {
            cose: self.cose.clone(),
            protected: self.protected.clone(),
            unprotected: self.unprotected.clone(),
            payload_type: PhantomData,
        }
    }
}

/// Replace or remove the payload of a COSE message, for messages of which the payload is transported separately.
pub trait ClonePayload {
    fn clone_with_payload(&self, bytes: Vec<u8>) -> Self;
    fn clone_without_payload(&self) -> Self;
}

impl<C, T, P, U> ClonePayload for UnverifiedCose<C, T, P, U>
where
    C: ClonePayload,
    P: Clone,
    U: Clone,
{
    fn clone_with_payload(&self, bytes: Vec<u8>) -> Self {
        Self {
            cose: self.cose.clone_with_payload(bytes),
            protected: self.protected.clone(),
            unprotected: self.unprotected.clone(),
            payload_type: PhantomData,
        }
    }

    fn clone_without_payload(&self) -> Self {
        Self {
            cose: self.cose.clone_without_payload(),
            protected: self.protected.clone(),
            unprotected: self.unprotected.clone(),
            payload_type: PhantomData,
        }
    }
}

impl ClonePayload for CoseSign1 {
    fn clone_with_payload(&self, bytes: Vec<u8>) -> Self {
        CoseSign1Builder::new()
            .signature(self.signature.clone())
            .protected(self.protected.header.clone())
            .unprotected(self.unprotected.clone())
            .payload(bytes)
            .build()
    }

    fn clone_without_payload(&self) -> Self {
        CoseSign1Builder::new()
            .signature(self.signature.clone())
            .protected(self.protected.header.clone())
            .unprotected(self.unprotected.clone())
            .build()
    }
}

impl ClonePayload for CoseMac0 {
    fn clone_with_payload(&self, bytes: Vec<u8>) -> Self {
        CoseMac0Builder::new()
            .tag(self.tag.clone())
            .protected(self.protected.header.clone())
            .unprotected(self.unprotected.clone())
            .payload(bytes)
            .build()
    }

    fn clone_without_payload(&self) -> Self {
        CoseMac0Builder::new()
            .tag(self.tag.clone())
            .protected(self.protected.header.clone())
            .unprotected(self.unprotected.clone())
            .build()
    }
}

impl<C, T, P, U> UnverifiedCose<C, T, P, U>
where
    C: Cose,
{
    /// Verify the COSE message using the specified key.
    pub fn verify(&self, key: &C::Key) -> Result<(), CoseError> {
        self.as_ref().verify(key)
    }

    pub fn unprotected_header_item(&self, label: &Label) -> Result<&Value, CoseError> {
        self.as_ref()
            .unprotected()
            .rest
            .iter()
            .find(|(candidate, _)| candidate == label)
            .map(|(_, value)| value)
            .ok_or_else(|| CoseError::MissingLabel(label.clone()))
    }

    pub fn protected_header(&self) -> &Header {
        &self.as_ref().protected().header
    }
}

impl<C, T, P, U> UnverifiedCose<C, T, P, U>
where
    C: Cose,
    T: DeserializeOwned,
{
    /// Returns algorithm
    pub fn algorithm(&self) -> Result<iana::Algorithm, CoseError> {
        self.as_ref().validate_algorithm()
    }

    /// Parse the payload without verifying the COSE signature or MAC.
    ///
    /// The authenticity of the returned payload is not established. Prefer [`UnverifiedCose::verify_and_parse`].
    pub fn dangerous_parse_unverified(&self) -> Result<T, CoseError> {
        cbor_deserialize(self.as_ref().payload().ok_or(CoseError::MissingPayload)?).map_err(CoseError::Cbor)
    }

    /// Verify the COSE message and deserialize its authenticated CBOR payload.
    pub fn verify_and_parse(&self, key: &C::Key) -> Result<T, CoseError> {
        self.verify(key)?;
        self.dangerous_parse_unverified()
    }
}

/// A freshly signed COSE message, which can only be obtained by signing a payload.
///
/// This type cannot be deserialized or constructed from a raw COSE message. It only holds the message itself: `P` and
/// `U` name the header types of its profile.
#[derive(derive_more::Debug, AsRef)]
pub struct SignedCose<C, T, P = HeaderWithAlg, U = NoHeader> {
    #[as_ref]
    cose: C,
    profile: PhantomData<(T, P, U)>,
}

impl<C, T, P, U> SignedCose<C, T, P, U> {
    pub(crate) fn new(cose: C) -> Self {
        Self {
            cose,
            profile: PhantomData,
        }
    }

    pub fn into_inner(self) -> C {
        self.cose
    }
}

impl<T> SignedCose<CoseMac0, T> {
    /// Authenticate `payload` with HMAC 256/256 and return the COSE message without that payload.
    pub fn mac_without_payload(payload: Vec<u8>, key: &hmac::Key) -> Self {
        let protected_header = HeaderWithAlg::new(iana::Algorithm::HMAC_256_256);
        let cose = CoseMac0Builder::new()
            .payload(payload)
            .protected(protected_header.into())
            .create_tag(&[], |data| hmac::sign(key, data).as_ref().into())
            .build()
            .clone_without_payload();

        Self::new(cose)
    }
}

impl<C, T, P, U> SignedCose<C, T, P, U>
where
    C: Cose,
    P: TryFrom<Header, Error = CoseError>,
    U: TryFrom<Header, Error = CoseError>,
{
    /// Parse the headers of the signed message as the header types of its profile.
    pub fn into_unverified(self) -> Result<UnverifiedCose<C, T, P, U>, CoseError> {
        Ok(UnverifiedCose::try_new(self.cose)?)
    }
}

impl<C: Clone, T, P, U> Clone for SignedCose<C, T, P, U> {
    fn clone(&self) -> Self {
        Self::new(self.cose.clone())
    }
}

//! Brainpool signature verification algorithms for webpki, which only provides the NIST curves through `ring`.

use std::fmt::Debug;
use std::marker::PhantomData;

use ecdsa::signature::Verifier;
use rustls_pki_types::AlgorithmIdentifier;
use rustls_pki_types::InvalidSignature;
use rustls_pki_types::SignatureVerificationAlgorithm;
use rustls_pki_types::alg_id;

use crate::keys::BrainpoolP256VerifyingKey;
use crate::keys::BrainpoolP384VerifyingKey;

/// ECDSA using brainpoolP256r1 and SHA-256.
pub(super) static ECDSA_BRAINPOOL_P256_SHA256: &dyn SignatureVerificationAlgorithm =
    &EcdsaVerifier::<BrainpoolP256VerifyingKey, bp256::r1::ecdsa::DerSignature> {
        public_key_alg_id: ECDSA_BRAINPOOL_P256R1,
        signature_alg_id: alg_id::ECDSA_SHA256,
        key_and_signature: PhantomData,
    };

/// ECDSA using brainpoolP384r1 and SHA-384.
pub(super) static ECDSA_BRAINPOOL_P384_SHA384: &dyn SignatureVerificationAlgorithm =
    &EcdsaVerifier::<BrainpoolP384VerifyingKey, bp384::r1::ecdsa::DerSignature> {
        public_key_alg_id: ECDSA_BRAINPOOL_P384R1,
        signature_alg_id: alg_id::ECDSA_SHA384,
        key_and_signature: PhantomData,
    };

/// `AlgorithmIdentifier` for `id-ecPublicKey` with named curve `brainpoolP256r1` (RFC 5480, section 2.1.1), without
/// the outer `SEQUENCE`, like the ones in [`alg_id`].
const ECDSA_BRAINPOOL_P256R1: AlgorithmIdentifier = AlgorithmIdentifier::from_slice(&[
    0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, // OBJECT IDENTIFIER 1.2.840.10045.2.1 (id-ecPublicKey)
    0x06, 0x09, 0x2b, 0x24, 0x03, 0x03, 0x02, 0x08, 0x01, 0x01, 0x07, // OBJECT IDENTIFIER 1.3.36.3.3.2.8.1.1.7
]);

/// `AlgorithmIdentifier` for `id-ecPublicKey` with named curve `brainpoolP384r1` (RFC 5480, section 2.1.1), without
/// the outer `SEQUENCE`, like the ones in [`alg_id`].
const ECDSA_BRAINPOOL_P384R1: AlgorithmIdentifier = AlgorithmIdentifier::from_slice(&[
    0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, // OBJECT IDENTIFIER 1.2.840.10045.2.1 (id-ecPublicKey)
    0x06, 0x09, 0x2b, 0x24, 0x03, 0x03, 0x02, 0x08, 0x01, 0x01, 0x0b, // OBJECT IDENTIFIER 1.3.36.3.3.2.8.1.1.11
]);

/// ECDSA signature verification with verifying key type `K` and signature type `S`. X.509 certificates and CRLs
/// contain SEC1 encoded public keys and DER encoded signatures (RFC 5480, sections 2.2 and 2.2.3). The message is
/// hashed with the digest associated with the curve of `K`: SHA-256 for brainpoolP256r1 and SHA-384 for
/// brainpoolP384r1.
#[derive(Debug)]
struct EcdsaVerifier<K, S> {
    public_key_alg_id: AlgorithmIdentifier,
    signature_alg_id: AlgorithmIdentifier,
    key_and_signature: PhantomData<fn() -> (K, S)>,
}

impl<K, S> SignatureVerificationAlgorithm for EcdsaVerifier<K, S>
where
    K: for<'a> TryFrom<&'a [u8]> + Verifier<S> + Debug,
    S: for<'a> TryFrom<&'a [u8]> + Debug,
{
    fn verify_signature(&self, public_key: &[u8], message: &[u8], signature: &[u8]) -> Result<(), InvalidSignature> {
        let public_key = K::try_from(public_key).map_err(|_| InvalidSignature)?;
        let signature = S::try_from(signature).map_err(|_| InvalidSignature)?;
        public_key.verify(message, &signature).map_err(|_| InvalidSignature)
    }

    fn public_key_alg_id(&self) -> AlgorithmIdentifier {
        self.public_key_alg_id
    }

    fn signature_alg_id(&self) -> AlgorithmIdentifier {
        self.signature_alg_id
    }
}

#[cfg(test)]
mod tests {
    use bp256::BrainpoolP256r1;
    use bp256::pkcs8::AssociatedOid;
    use bp256::pkcs8::der::Encode;
    use bp384::BrainpoolP384r1;
    use ecdsa::elliptic_curve::ALGORITHM_OID;
    use rstest::rstest;
    use x509_parser::prelude::FromDer;
    use x509_parser::revocation_list::CertificateRevocationList;

    use super::*;
    use crate::x509::BorrowingCertificate;

    // RDW issues mDLs under an IACA with a brainpoolP384r1 key, see the comment on the fixture in the tests of the
    // parent module. As we have no certificate issued by this IACA, verify its signatures directly.
    const RDW_IACA: &str = include_str!("../../test/rdw_iaca_nl_mdl.pem");
    // The CRL from the CRL distribution point of the RDW IACA: http://www-diensten.rdw.nl/crl/IACANLmDL-01.crl
    const RDW_IACA_CRL: &[u8] = include_bytes!("../../test/rdw_iaca_nl_mdl.crl");

    #[rstest]
    #[case::brainpool_p256(ECDSA_BRAINPOOL_P256R1, BrainpoolP256r1::OID)]
    #[case::brainpool_p384(ECDSA_BRAINPOOL_P384R1, BrainpoolP384r1::OID)]
    fn algorithm_identifier_encodes_curve(
        #[case] algorithm_identifier: AlgorithmIdentifier,
        #[case] curve: bp256::pkcs8::ObjectIdentifier,
    ) {
        let expected = [ALGORITHM_OID.to_der().unwrap(), curve.to_der().unwrap()].concat();

        assert_eq!(algorithm_identifier.as_ref(), expected);
    }

    #[test]
    fn verify_rdw_iaca_signatures() {
        let iaca = BorrowingCertificate::from_pem(RDW_IACA).unwrap();
        let iaca = iaca.x509_certificate();
        let public_key = iaca.public_key().subject_public_key.as_ref();

        ECDSA_BRAINPOOL_P384_SHA384
            .verify_signature(public_key, iaca.tbs_certificate.as_ref(), iaca.signature_value.as_ref())
            .expect("self-signature of the RDW IACA should verify");

        let (_, crl) = CertificateRevocationList::from_der(RDW_IACA_CRL).unwrap();
        ECDSA_BRAINPOOL_P384_SHA384
            .verify_signature(public_key, crl.tbs_cert_list.as_ref(), crl.signature_value.as_ref())
            .expect("CRL of the RDW IACA should verify");

        // Changing a single bit of the signed data must cause verification to fail.
        let mut tbs_certificate = iaca.tbs_certificate.as_ref().to_vec();
        *tbs_certificate.last_mut().unwrap() ^= 1;
        ECDSA_BRAINPOOL_P384_SHA384
            .verify_signature(public_key, &tbs_certificate, iaca.signature_value.as_ref())
            .expect_err("signature over modified data should not verify");

        // The brainpoolP256r1 algorithm cannot verify a brainpoolP384r1 signature.
        ECDSA_BRAINPOOL_P256_SHA256
            .verify_signature(public_key, iaca.tbs_certificate.as_ref(), iaca.signature_value.as_ref())
            .expect_err("brainpoolP384r1 key should not be accepted by the brainpoolP256r1 algorithm");
    }
}

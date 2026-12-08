use std::borrow::Cow;
use std::convert::Into;
use std::hash::Hash;
use std::hash::Hasher;
use std::iter::Iterator;
use std::sync::Arc;
use std::time::Duration;

use bp256::BrainpoolP256r1;
use bp256::pkcs8::AssociatedOid;
use bp384::BrainpoolP384r1;
use chrono::DateTime;
use chrono::Utc;
use derive_more::Debug;
use error_category::ErrorCategory;
use indexmap::IndexMap;
use itertools::Itertools;
use rsa::BoxedUint;
use rustls_pki_types::CertificateDer;
use rustls_pki_types::UnixTime;
use rustls_pki_types::pem::PemObject;
use utils::generator::Generator;
use webpki::CertRevocationList;
use webpki::EndEntityCert;
use webpki::Error;
use webpki::ExpirationPolicy;
use webpki::ExtendedKeyUsageValidator;
use webpki::KeyPurposeIdIter;
use webpki::RevocationCheckDepth;
use webpki::RevocationOptionsBuilder;
use webpki::UnknownStatusPolicy;
use webpki::ring::ECDSA_P256_SHA256;
use webpki::ring::ECDSA_P384_SHA384;
use webpki::ring::RSA_PKCS1_2048_8192_SHA256;
use webpki::ring::RSA_PKCS1_2048_8192_SHA384;
use webpki::ring::RSA_PKCS1_2048_8192_SHA512;
use webpki::ring::RSA_PKCS1_3072_8192_SHA384;
use webpki::ring::RSA_PSS_2048_8192_SHA256_LEGACY_KEY;
use webpki::ring::RSA_PSS_2048_8192_SHA384_LEGACY_KEY;
use webpki::ring::RSA_PSS_2048_8192_SHA512_LEGACY_KEY;
use x509_parser::asn1_rs::Oid;
use x509_parser::nom::AsBytes;
use x509_parser::oid_registry::OID_EC_P256;
use x509_parser::oid_registry::OID_NIST_EC_P384;
use x509_parser::prelude::FromDer;
use x509_parser::prelude::ParsedExtension;
use x509_parser::prelude::X509Certificate;
use x509_parser::prelude::X509Error;
use x509_parser::x509::X509Name;
use yoke::Yoke;
use yoke::Yokeable;

use crate::keys::PublicKey;
use crate::keys::PublicKeyError;
use crate::trust_anchor::TrustAnchors;
use crate::x509::brainpool::ECDSA_BRAINPOOL_P256_SHA256;
use crate::x509::brainpool::ECDSA_BRAINPOOL_P384_SHA384;

mod brainpool;
#[cfg(any(test, feature = "generate"))]
mod config;
pub mod crl;
mod dn;
mod key_identifier;
#[cfg(any(test, feature = "generate"))]
mod profile;
#[cfg(any(test, feature = "generate"))]
mod san;
mod usage;

#[cfg(any(test, feature = "generate"))]
pub use config::CertificateConfiguration;
pub use dn::DistinguishedName;
pub use dn::DistinguishedNameError;
pub use key_identifier::KeyIdentifier;
#[cfg(any(test, feature = "generate"))]
pub use profile::CertificateProfile;
#[cfg(any(test, feature = "generate"))]
pub use san::SubjectAltNameUri;
pub use usage::CertificateExtendedKeyUsage;
pub use usage::CertificateExtendedKeyUsageError;

// The OID registry of x509_parser does not contain the Brainpool curves, so take their OIDs from the curve types.
const OID_EC_BRAINPOOL_P256R1: Oid<'static> = Oid::new(Cow::Borrowed(BrainpoolP256r1::OID.as_bytes()));
const OID_EC_BRAINPOOL_P384R1: Oid<'static> = Oid::new(Cow::Borrowed(BrainpoolP384r1::OID.as_bytes()));

#[derive(thiserror::Error, Debug, ErrorCategory)]
pub enum CertificateVerifyError {
    #[error("certificate verification failed: {0}")]
    #[category(pd)]
    Verification(#[source] Box<webpki::Error>),

    #[error("end-entity certificate must not be a trust anchor")]
    #[category(critical)]
    EndEntityIsTrustAnchor,
}

#[derive(thiserror::Error, Debug, ErrorCategory)]
#[category(pd)]
pub enum CertificateParseError {
    #[error("trust anchor certificate parsing failed: {0}")]
    TrustAnchorCertificateParsing(#[source] Box<webpki::Error>),

    #[error("end entity certificate parsing failed: {0}")]
    EndEntityCertificateParsing(#[source] Box<webpki::Error>),

    #[error("certificate content parsing failed: {0}")]
    X509CertificateParsing(#[source] x509_parser::nom::Err<X509Error>),

    #[error("pem parsing failed: {0}")]
    PemParsing(#[source] rustls_pki_types::pem::Error),

    #[error("unsupported public key algorithm")]
    UnsupportedPublicKeyAlgorithm,

    #[error("EC P256 public key parse error: {0}")]
    EcP256PublicKeyParseError(#[source] p256::ecdsa::Error),

    #[error("EC P384 public key parse error: {0}")]
    EcP384PublicKeyParseError(#[source] p384::ecdsa::Error),

    #[error("EC brainpoolP256r1 public key parse error: {0}")]
    EcBrainpoolP256PublicKeyParseError(#[source] ecdsa::Error),

    #[error("EC brainpoolP384r1 public key parse error: {0}")]
    EcBrainpoolP384PublicKeyParseError(#[source] ecdsa::Error),

    #[error("Missing EC curve in public key")]
    MissingEcCurve,

    #[error("Unsupported EC curve: {0}")]
    UnsupportedEcCurve(Oid<'static>),

    #[error("RSA error: {0}")]
    RsaError(#[source] rsa::Error),

    #[error("unsupported RSA key size: {0}")]
    UnsupportedRsaKeySize(#[source] PublicKeyError),

    #[error("X509 coding error: {0}")]
    X509Error(#[source] X509Error),
}

#[derive(thiserror::Error, Debug, ErrorCategory)]
#[category(pd)]
pub enum CertificateNameError {
    #[error("X509 coding error: {0}")]
    X509Error(#[source] X509Error),
}

/// An x509 certificate, unifying functionality from the following crates:
///
/// - parsing data: `x509_parser`
/// - verification of certificate chains: `webpki`
/// - signing and generating: `rcgen`
/// - verification of ecdsa signatures: `ecdsa`
#[derive(Yokeable, Debug)]
struct ParsedCertificate<'a> {
    #[debug(skip)]
    end_entity_cert: EndEntityCert<'a>,
    #[debug("subject: {}, issuer: {}, serial: {}", x509_cert.subject(), x509_cert.issuer(), x509_cert.tbs_certificate.raw_serial_as_string())]
    x509_cert: X509Certificate<'a>,
    #[debug(skip)]
    public_key: PublicKey,
}

type YokedCertificate = Yoke<ParsedCertificate<'static>, Arc<CertificateDer<'static>>>;

/// The main struct for working with certificates. It represents the following types:
///
/// - webpki::end_entity::EndEntityCert
/// - x509_parser::certificate::X509Certificate
/// - p256::ecdsa::VerifyingKey
///
/// It can be constructed using the `from_der`, `from_pem` or `from_certificate_der` methods. The various types are
/// parsed on construction as borrowed types.
#[derive(Debug)]
pub struct BorrowingCertificate(#[debug("{:?}", _0.get())] YokedCertificate);

struct OptionalExtendedKeyUsageValidator<E: ExtendedKeyUsageValidator>(Option<E>);

impl<E: ExtendedKeyUsageValidator> ExtendedKeyUsageValidator for OptionalExtendedKeyUsageValidator<E> {
    fn validate(&self, iter: KeyPurposeIdIter<'_, '_>) -> Result<(), Error> {
        match self.0.as_ref() {
            None => Ok(()),
            Some(validator) => validator.validate(iter),
        }
    }
}

impl BorrowingCertificate {
    pub fn from_der(der_bytes: impl Into<Vec<u8>>) -> Result<Self, CertificateParseError> {
        let certificate_der = CertificateDer::from(der_bytes.into());
        Self::from_certificate_der(certificate_der)
    }

    pub fn from_pem(pem: impl AsRef<[u8]>) -> Result<Self, CertificateParseError> {
        let certificate_der =
            CertificateDer::from_pem_slice(pem.as_ref()).map_err(CertificateParseError::PemParsing)?;
        Self::from_certificate_der(certificate_der)
    }

    pub fn from_certificate_der(certificate_der: CertificateDer<'_>) -> Result<Self, CertificateParseError> {
        Self::from_certificate_der_arc(Arc::from(certificate_der.into_owned()))
    }

    fn from_certificate_der_arc(certificate_der: Arc<CertificateDer<'static>>) -> Result<Self, CertificateParseError> {
        let yoke = Yoke::try_attach_to_cart(certificate_der, |cert| {
            let end_entity_cert = cert
                .try_into()
                .map_err(|error| CertificateParseError::EndEntityCertificateParsing(Box::new(error)))?;
            let (_, x509_cert) =
                X509Certificate::from_der(cert.as_bytes()).map_err(CertificateParseError::X509CertificateParsing)?;
            let public_key = public_key_from_certificate(&x509_cert)?;

            Ok::<_, CertificateParseError>(ParsedCertificate {
                end_entity_cert,
                x509_cert,
                public_key,
            })
        })?;

        Ok(BorrowingCertificate(yoke))
    }

    /// Verify the certificate against the specified trust anchors.
    ///
    /// The certificate itself must not be a trust anchor, as direct trust is not supported. Any trust anchors present
    /// in `intermediate_certs` are ignored.
    pub fn verify(
        &self,
        usage: Option<CertificateExtendedKeyUsage>,
        intermediate_certs: &[BorrowingCertificate],
        time: &impl Generator<DateTime<Utc>>,
        trust_anchors: &TrustAnchors,
    ) -> Result<(), CertificateVerifyError> {
        self.verify_inner(usage, intermediate_certs, time, trust_anchors, None)
            .map(|_| ())
    }

    fn verify_with_crls<'a>(
        &self,
        usage: Option<CertificateExtendedKeyUsage>,
        intermediate_certs: impl IntoIterator<Item = &'a BorrowingCertificate, IntoIter: Clone>,
        time: &impl Generator<DateTime<Utc>>,
        trust_anchors: &TrustAnchors,
        crls: &[&CertRevocationList<'_>],
    ) -> Result<(), CertificateVerifyError> {
        self.verify_inner(usage, intermediate_certs, time, trust_anchors, Some(crls))
            .map(|_| ())
    }

    /// Verify the certificate and retain only the intermediates used in the verified path.
    fn verify_inner<'a>(
        &self,
        usage: Option<CertificateExtendedKeyUsage>,
        intermediate_certs: impl IntoIterator<Item = &'a BorrowingCertificate, IntoIter: Clone>,
        time: &impl Generator<DateTime<Utc>>,
        trust_anchors: &TrustAnchors,
        crls: Option<&[&CertRevocationList<'_>]>,
    ) -> Result<Vec<&'a BorrowingCertificate>, CertificateVerifyError> {
        // Do not rely on webpki for this, as it accepts a self-signed end-entity certificate that is a trust anchor.
        if trust_anchors.contains(self) {
            return Err(CertificateVerifyError::EndEntityIsTrustAnchor);
        }

        // Do not rely on webpki to handle trust anchors that are also passed as intermediates.
        let intermediate_certs = intermediate_certs.into_iter();
        let intermediate_der = intermediate_certs
            .clone()
            .filter(|cert| !trust_anchors.contains(cert))
            .map(BorrowingCertificate::as_der)
            .cloned()
            .collect_vec();

        let supported_sig_algs = [
            // Recommended (R)
            ECDSA_P256_SHA256,
            ECDSA_P384_SHA384,
            ECDSA_BRAINPOOL_P256_SHA256,
            ECDSA_BRAINPOOL_P384_SHA384,
            RSA_PSS_2048_8192_SHA256_LEGACY_KEY,
            RSA_PSS_2048_8192_SHA384_LEGACY_KEY,
            RSA_PSS_2048_8192_SHA512_LEGACY_KEY,
            // Legacy (L) — still permitted; retained for CA interop until RSA <3000 bits
            // are phased out per ETSI TS 119 312 v2.1.1 Table 6 (cut-off 2026-12-31
            // for new certs, max validity 2028-12-31).
            RSA_PKCS1_2048_8192_SHA256,
            RSA_PKCS1_2048_8192_SHA384,
            RSA_PKCS1_2048_8192_SHA512,
            RSA_PKCS1_3072_8192_SHA384,
        ];
        let time = UnixTime::since_unix_epoch(Duration::from_secs(
            time.generate()
                .timestamp()
                .try_into()
                .expect("time of verification should lie after UNIX epoch"),
        ));
        let key_usage = usage.map(|usage| match usage {
            // EUDI WRPACs may omit EKU; when present it must permit ISO reader authentication.
            CertificateExtendedKeyUsage::MdlReader => webpki::KeyUsage::required_if_present(usage.as_oid_bytes()),
            _ => webpki::KeyUsage::required(usage.as_oid_bytes()),
        });

        let revocation = crls.map(|crls| {
            RevocationOptionsBuilder::new(crls)
                .expect("crl_refs is non-empty, checked above")
                .with_depth(RevocationCheckDepth::Chain)
                .with_expiration_policy(ExpirationPolicy::Enforce)
                .with_status_policy(UnknownStatusPolicy::Deny)
                .build()
        });

        self.end_entity_certificate()
            .verify_for_usage(
                &supported_sig_algs,
                trust_anchors.as_trust_anchor_slice(),
                intermediate_der.as_slice(),
                time,
                OptionalExtendedKeyUsageValidator(key_usage),
                revocation,
                None,
            )
            .map(|path| {
                // Match back to the parsed input certificates before webpki's path and its temporary DER array expire.
                intermediate_certs
                    .filter(|certificate| {
                        path.intermediate_certificates()
                            .any(|intermediate| &intermediate.der() == certificate.as_der())
                    })
                    .collect()
            })
            .map_err(|error| CertificateVerifyError::Verification(Box::new(error)))
    }

    pub fn end_entity_certificate(&self) -> &EndEntityCert<'_> {
        &self.0.get().end_entity_cert
    }

    pub fn x509_certificate(&self) -> &X509Certificate<'_> {
        &self.0.get().x509_cert
    }

    pub fn public_key(&self) -> &PublicKey {
        &self.0.get().public_key
    }

    pub fn to_vec(&self) -> Vec<u8> {
        self.as_ref().to_vec()
    }

    pub fn as_der<'a>(&self) -> &CertificateDer<'a> {
        self.0.backing_cart()
    }

    pub fn subject(&self) -> Result<IndexMap<String, &str>, CertificateNameError> {
        self.x509_certificate()
            .subject
            .iter_attributes()
            .map(|attr| {
                Ok((
                    x509_parser::objects::oid2abbrev(attr.attr_type(), x509_parser::objects::oid_registry())
                        .map_or(attr.attr_type().to_id_string(), String::from),
                    attr.as_str().map_err(CertificateNameError::X509Error)?,
                ))
            })
            .collect::<Result<_, _>>()
    }

    pub fn issuer_common_names(&self) -> Result<Vec<&str>, CertificateNameError> {
        x509_common_names(&self.x509_certificate().issuer)
    }

    pub fn common_names(&self) -> Result<Vec<&str>, CertificateNameError> {
        x509_common_names(&self.x509_certificate().subject)
    }

    /// Returns the first CN, if any, from the certificate.
    pub fn common_name(&self) -> Result<Option<&str>, CertificateNameError> {
        Ok(self.common_names()?.into_iter().next())
    }

    pub fn to_distinguished_name(&self) -> Result<DistinguishedName, DistinguishedNameError> {
        let subject = &self.0.get().x509_cert.subject;
        subject.try_into()
    }

    /// From the AuthorityKeyIdentifier in the certificate, if present, return the key identifier field:
    /// the hash over the public key that signed this certificate.
    pub fn authority_key_id(&self) -> Option<KeyIdentifier> {
        self.x509_certificate().extensions().iter().find_map(|ext| {
            let ParsedExtension::AuthorityKeyIdentifier(aki) = ext.parsed_extension() else {
                return None;
            };
            aki.key_identifier.as_ref().map(|ki| ki.0.to_vec().into())
        })
    }
}

impl Clone for BorrowingCertificate {
    fn clone(&self) -> Self {
        // Unwrap is safe here since the der bytes have been parsed before
        BorrowingCertificate::from_certificate_der_arc(Arc::clone(self.0.backing_cart())).unwrap()
    }
}

impl AsRef<[u8]> for BorrowingCertificate {
    fn as_ref(&self) -> &[u8] {
        self.0.backing_cart().as_ref()
    }
}

impl TryFrom<Vec<u8>> for BorrowingCertificate {
    type Error = CertificateParseError;

    fn try_from(value: Vec<u8>) -> Result<Self, Self::Error> {
        BorrowingCertificate::from_der(value.as_slice())
    }
}

impl From<BorrowingCertificate> for Vec<u8> {
    fn from(value: BorrowingCertificate) -> Self {
        value.to_vec()
    }
}

impl PartialEq for BorrowingCertificate {
    fn eq(&self, other: &Self) -> bool {
        self.as_ref() == other.as_ref()
    }
}

impl Eq for BorrowingCertificate {}

impl Hash for BorrowingCertificate {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_ref().hash(state);
    }
}

fn public_key_from_certificate(x509_cert: &X509Certificate<'_>) -> Result<PublicKey, CertificateParseError> {
    match x509_cert
        .public_key()
        .parsed()
        .map_err(CertificateParseError::X509Error)?
    {
        x509_parser::public_key::PublicKey::RSA(public_key) => {
            let modulus = BoxedUint::from_be_slice_vartime(public_key.modulus);
            let exponent = BoxedUint::from_be_slice_vartime(public_key.exponent);
            let public_key = rsa::PublicKey::new(modulus, exponent).map_err(CertificateParseError::RsaError)?;
            PublicKey::try_from(public_key).map_err(CertificateParseError::UnsupportedRsaKeySize)
        }

        x509_parser::public_key::PublicKey::EC(point) => {
            let curve = x509_cert
                .public_key()
                .algorithm
                .parameters()
                .and_then(|params| params.as_oid().ok())
                .ok_or(CertificateParseError::MissingEcCurve)?;

            match curve {
                c if c == OID_EC_P256 => point
                    .data()
                    .try_into()
                    .map(PublicKey::ESP256)
                    .map_err(CertificateParseError::EcP256PublicKeyParseError),
                c if c == OID_NIST_EC_P384 => point
                    .data()
                    .try_into()
                    .map(PublicKey::ESP384)
                    .map_err(CertificateParseError::EcP384PublicKeyParseError),
                c if c == OID_EC_BRAINPOOL_P256R1 => point
                    .data()
                    .try_into()
                    .map(PublicKey::ESB256)
                    .map_err(CertificateParseError::EcBrainpoolP256PublicKeyParseError),
                c if c == OID_EC_BRAINPOOL_P384R1 => point
                    .data()
                    .try_into()
                    .map(PublicKey::ESB384)
                    .map_err(CertificateParseError::EcBrainpoolP384PublicKeyParseError),
                c => Err(CertificateParseError::UnsupportedEcCurve(c.to_owned()))?,
            }
        }
        _ => Err(CertificateParseError::UnsupportedPublicKeyAlgorithm),
    }
}

fn x509_common_names<'a>(x509name: &'a X509Name) -> Result<Vec<&'a str>, CertificateNameError> {
    x509name
        .iter_common_name()
        .map(|cn| cn.as_str().map_err(CertificateNameError::X509Error))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::assert_matches;
    use std::slice::from_ref;
    use std::sync::LazyLock;

    use base64::Engine;
    use base64::prelude::BASE64_STANDARD;
    use chrono::DateTime;
    use chrono::Duration;
    use chrono::Utc;
    use der::Decode;
    use der::Encode;
    use der::Sequence;
    use der::oid::ObjectIdentifier;
    use p256::ecdsa::SigningKey;
    use p256::elliptic_curve::Generate;
    use p256::pkcs8::EncodePublicKey;
    use rcgen::BasicConstraints;
    use rcgen::CertificateParams;
    use rcgen::CustomExtension;
    use rcgen::IsCa;
    use rcgen::Issuer;
    use rcgen::KeyUsagePurpose;
    use rcgen::PKCS_ECDSA_P384_SHA384;
    use rcgen::RevocationReason;
    use rcgen::RevokedCertParams;
    use rcgen::SerialNumber;
    use ring::digest;
    use rstest::rstest;
    use time::OffsetDateTime;
    use time::macros::datetime;
    use utils::generator::TimeGenerator;
    use x509_parser::certificate::X509Certificate;
    use x509_parser::extensions::GeneralName;

    use super::*;
    use crate::server_keys::generate::Ca;
    use crate::trust_anchor::BorrowingTrustAnchor;
    use crate::trust_anchor::TrustAnchors;
    use crate::x509::crl::parse_crl_der;

    fn encode_pem(tag: &str, contents: &[u8]) -> String {
        format!(
            "-----BEGIN {tag}-----\n{}\n-----END {tag}-----\n",
            BASE64_STANDARD.encode(contents)
        )
    }

    #[test]
    fn borrowing_certificate_from_pem_accepts_certificate_block() {
        let ca = Ca::generate_mock();
        let certificate_pem = encode_pem("CERTIFICATE", ca.certificate().as_ref());

        BorrowingCertificate::from_pem(certificate_pem).expect("certificate PEM block should be accepted");
    }

    #[test]
    fn borrowing_certificate_from_pem_rejects_other_block() {
        let ca = Ca::generate_mock();
        let public_key_pem = encode_pem("PUBLIC KEY", ca.certificate().as_ref());

        BorrowingCertificate::from_pem(public_key_pem).expect_err("non-certificate PEM block should be rejected");
    }

    #[rstest]
    fn borrowing_certificate_works_with_p384() {
        let key_pair = rcgen::KeyPair::generate_for(&PKCS_ECDSA_P384_SHA384).unwrap();
        let ca =
            Ca::create_from_keypair(key_pair, DistinguishedName::create_mock("ca"), Default::default(), 0).unwrap();
        assert_matches!(
            ca.as_borrowing_certificate().unwrap().public_key(),
            PublicKey::ESP384(_)
        );

        // Test if it can verify
        let key_pair = ca
            .generate_key_pair(DistinguishedName::create_mock("test"), Default::default())
            .unwrap();
        key_pair
            .certificate()
            .verify(None, &[], &TimeGenerator, &ca.to_trust_anchors())
            .unwrap();
    }

    #[rstest]
    #[case::rsa2048(include_str!("../../test/rsa2048.pem"))]
    #[case::rsa3072(include_str!("../../test/rsa3072.pem"))]
    #[case::rsa4096(include_str!("../../test/rsa4096.pem"))]
    fn borrowing_certificate_works_with_rsa(#[case] private_key_pem: &str) {
        let key_pair = rcgen::KeyPair::from_pem(private_key_pem).unwrap();
        let ca =
            Ca::create_from_keypair(key_pair, DistinguishedName::create_mock("ca"), Default::default(), 0).unwrap();
        assert_matches!(ca.as_borrowing_certificate().unwrap().public_key(), PublicKey::RSA(_));

        // Test if it can verify
        let key_pair = ca
            .generate_key_pair(DistinguishedName::create_mock("test"), Default::default())
            .unwrap();
        key_pair
            .certificate()
            .verify(None, &[], &TimeGenerator, &ca.to_trust_anchors())
            .unwrap();
    }

    // brainpool_p256.pem was generated with:
    //   openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:brainpoolP256r1 -pkeyopt ec_param_enc:named_curve \
    //     -sha256 -nodes -keyout /dev/null -subj "/CN=Brainpool P-256 test" -days 36500 -out brainpool_p256.pem
    //
    // rdw_iaca_nl_mdl.pem is the IACA certificate of the RDW mDL issuer ("IACA NL mDL"), which uses brainpoolP384r1.
    // Source: the default IACAs of the mdoc web verifier, https://mdoc-web-verifier.stelau.com/js/iaca-defaults.js
    #[rstest]
    #[case::brainpool_p256(include_str!("../../test/brainpool_p256.pem"), |key: &PublicKey| matches!(key, PublicKey::ESB256(_)))]
    #[case::brainpool_p384(include_str!("../../test/rdw_iaca_nl_mdl.pem"), |key: &PublicKey| matches!(key, PublicKey::ESB384(_)))]
    fn borrowing_certificate_works_with_brainpool(
        #[case] certificate_pem: &str,
        #[case] is_expected_key_type: fn(&PublicKey) -> bool,
    ) {
        let certificate = BorrowingCertificate::from_pem(certificate_pem).unwrap();

        assert!(is_expected_key_type(certificate.public_key()));
    }

    fn assert_ca_key_usage(certificate: &X509Certificate<'_>) {
        let key_usage = certificate.key_usage().unwrap().expect("CA must contain Key Usage");
        assert!(key_usage.critical);
        // ISO/IEC 18013-5:2021, Table B.1: only keyCertSign and cRLSign.
        assert_eq!(key_usage.value.flags, 0b0110_0000);
    }

    #[test]
    fn generate_ca() {
        let dn = DistinguishedName::create_mock("myca");
        let ca = Ca::generate(dn.clone(), Default::default()).unwrap();
        let certificate = BorrowingCertificate::from_certificate_der(ca.certificate().clone())
            .expect("self signed CA should contain a valid X.509 certificate");

        let x509_cert = certificate.x509_certificate();
        let basic_constraint = x509_cert.basic_constraints().unwrap().unwrap();
        assert!(basic_constraint.critical);
        assert!(basic_constraint.value.ca);
        assert_eq!(basic_constraint.value.path_len_constraint, Some(0));
        assert_certificate_default_validity(x509_cert);
        assert_ca_key_usage(x509_cert);
    }

    #[test]
    fn generate_ca_with_configuration() {
        let now = Utc::now();
        let later = now + Duration::days(42);

        let config = CertificateConfiguration {
            not_before: Some(now),
            not_after: Some(later),
            ..Default::default()
        };
        let dn = DistinguishedName::new("myca".to_string(), "NL".to_string());
        let ca = Ca::generate(dn.clone(), config).unwrap();
        let certificate = BorrowingCertificate::from_certificate_der(ca.certificate().clone())
            .expect("self signed CA should contain a valid X.509 certificate");

        assert_eq!(dn, certificate.to_distinguished_name().unwrap());

        let x509_cert = certificate.x509_certificate();
        assert_certificate_validity(x509_cert, now, later);
    }

    #[rstest]
    #[case::pid_issuer(Some(CertificateProfile::PidIssuer), Some(0b0000_0001))]
    #[case::issuer(Some(CertificateProfile::Issuer), Some(0b0000_0001))]
    #[case::status_list(Some(CertificateProfile::StatusListSigning), Some(0b0000_0001))]
    #[case::wia(Some(CertificateProfile::Wia), Some(0b0000_0001))]
    #[case::key_attestation(Some(CertificateProfile::KeyAttestation), Some(0b0000_0001))]
    #[case::wrpac(Some(CertificateProfile::Wrpac), Some(0b0000_0001))]
    #[case::wrprc(Some(CertificateProfile::Wrprc), Some(0b0000_0010))]
    #[case::without_profile(None, None)]
    fn generated_leaf_key_usage(#[case] profile: Option<CertificateProfile>, #[case] expected_flags: Option<u16>) {
        let ca = Ca::generate_mock();
        let key_pair = ca
            .generate_key_pair(
                DistinguishedName::create_mock("signer"),
                CertificateConfiguration {
                    profile,
                    ..Default::default()
                },
            )
            .unwrap();
        let key_usage = key_pair.certificate().x509_certificate().key_usage().unwrap();

        // Key Usage is determined by the certificate's purpose, independently of Extended Key Usage.
        // WRPRC signers use contentCommitment; the other profiles use digitalSignature.
        assert_eq!(
            key_usage.as_ref().map(|extension| extension.value.flags),
            expected_flags
        );
        if let Some(key_usage) = key_usage {
            assert!(key_usage.critical);
        }
    }

    #[rstest]
    #[case::pid_issuer(Some(CertificateProfile::PidIssuer), Some(("1.0.18013.5.1.2", false)))]
    #[case::issuer(Some(CertificateProfile::Issuer), Some(("1.0.18013.5.1.2", false)))]
    #[case::wrpac(Some(CertificateProfile::Wrpac), Some(("1.0.18013.5.1.6", false)))]
    #[case::wrprc(Some(CertificateProfile::Wrprc), None)]
    #[case::status_list(Some(CertificateProfile::StatusListSigning), Some(("1.3.6.1.5.5.7.3.127", false)))]
    #[case::wia(Some(CertificateProfile::Wia), Some(("1.3.6.1.5.5.7.3.128", false)))]
    #[case::key_attestation(Some(CertificateProfile::KeyAttestation), Some(("1.3.6.1.5.5.7.3.129", false)))]
    #[case::without_profile(None, None)]
    fn generated_leaf_extended_key_usage(
        #[case] profile: Option<CertificateProfile>,
        #[case] expected: Option<(&str, bool)>,
    ) {
        let ca = Ca::generate_mock();
        let key_pair = ca
            .generate_key_pair(
                DistinguishedName::create_mock("signer"),
                CertificateConfiguration {
                    profile,
                    ..Default::default()
                },
            )
            .unwrap();
        let certificate = key_pair.certificate().x509_certificate();
        let eku = certificate.extended_key_usage().unwrap();
        match expected {
            Some((oid, critical)) => {
                let eku = eku.expect("profile must generate Extended Key Usage");
                assert_eq!(eku.critical, critical);
                assert_eq!(
                    eku.value.other.iter().map(ToString::to_string).collect::<Vec<_>>(),
                    [oid]
                );
            }
            None => assert!(eku.is_none()),
        }
    }

    #[rstest]
    #[case::absent(&[], false, true)]
    #[case::critical_reader(&["1.0.18013.5.1.6"], true, true)]
    #[case::noncritical_reader(&["1.0.18013.5.1.6"], false, true)]
    #[case::critical_issuer(&["1.0.18013.5.1.2"], true, false)]
    #[case::noncritical_issuer(&["1.0.18013.5.1.2"], false, false)]
    #[case::unknown(&["1.2.3.4"], true, false)]
    #[case::reader_with_other_purpose(&["1.2.3.4", "1.0.18013.5.1.6"], true, true)]
    fn verify_reader_extended_key_usage(#[case] oids: &[&str], #[case] critical: bool, #[case] accepted: bool) {
        let ca_key = rcgen::KeyPair::generate().unwrap();
        let mut ca_params = CertificateParams::default();
        ca_params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        ca_params.distinguished_name = DistinguishedName::create_mock("ca").try_into().unwrap();
        ca_params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
        let ca_certificate = ca_params.self_signed(&ca_key).unwrap();
        let trust_anchors = TrustAnchors::try_from(vec![ca_certificate.der().to_vec()]).unwrap();
        let issuer = Issuer::new(ca_params, ca_key);
        let mut params = CertificateParams::default();
        params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
        if !oids.is_empty() {
            let content = oids
                .iter()
                .map(|oid| ObjectIdentifier::new(oid).unwrap())
                .collect::<Vec<_>>()
                .to_der()
                .unwrap();
            let mut eku = CustomExtension::from_oid_content(&[2, 5, 29, 37], content);
            eku.set_criticality(critical);
            params.custom_extensions.push(eku);
        }
        let key = rcgen::KeyPair::generate().unwrap();
        let certificate = params.signed_by(&key, &issuer).unwrap();
        let certificate = BorrowingCertificate::from_certificate_der(certificate.der().clone()).unwrap();

        let result = certificate.verify(
            Some(CertificateExtendedKeyUsage::MdlReader),
            &[],
            &TimeGenerator,
            &trust_anchors,
        );
        if accepted {
            result.unwrap();
        } else {
            assert_matches!(result, Err(CertificateVerifyError::Verification(error))
                if matches!(*error, webpki::Error::RequiredEkuNotFoundContext(_)));
        }
    }

    #[rstest]
    fn other_certificate_usages_still_require_eku(
        #[values(
            CertificateExtendedKeyUsage::Mdl,
            CertificateExtendedKeyUsage::StatusListSigning,
            CertificateExtendedKeyUsage::Wia,
            CertificateExtendedKeyUsage::KeyAttestation
        )]
        usage: CertificateExtendedKeyUsage,
    ) {
        let ca = Ca::generate_mock();
        let key_pair = ca
            .generate_key_pair(DistinguishedName::create_mock("signer"), Default::default())
            .unwrap();
        let result = key_pair
            .certificate()
            .verify(Some(usage), &[], &TimeGenerator, &ca.to_trust_anchors());
        assert_matches!(result, Err(CertificateVerifyError::Verification(error))
            if matches!(*error, webpki::Error::RequiredEkuNotFoundContext(_)));
    }

    #[rstest]
    fn generated_leaf_subject_key_identifier(
        #[values(
            Some(CertificateProfile::PidIssuer),
            Some(CertificateProfile::Issuer),
            Some(CertificateProfile::StatusListSigning),
            Some(CertificateProfile::Wia),
            Some(CertificateProfile::KeyAttestation),
            Some(CertificateProfile::Wrpac),
            Some(CertificateProfile::Wrprc),
            None
        )]
        profile: Option<CertificateProfile>,
        #[values(false, true)] from_public_key: bool,
    ) {
        let ca = Ca::generate_mock();
        let distinguished_name = DistinguishedName::create_mock("signer");
        let configuration = CertificateConfiguration {
            profile,
            ..Default::default()
        };
        let certificate = if from_public_key {
            let public_key = SigningKey::generate().verifying_key().to_public_key_der().unwrap();
            ca.generate_certificate(public_key.as_bytes(), distinguished_name, configuration)
                .unwrap()
        } else {
            ca.generate_key_pair(distinguished_name, configuration)
                .unwrap()
                .certificate()
                .clone()
        };
        let x509_cert = certificate.x509_certificate();

        // ISO/IEC 18013-5, Tables B.3 and B.6: a non-critical subject key identifier, which is the SHA-1 hash of the
        // subjectPublicKey BIT STRING value.
        let (critical, key_id) = x509_cert
            .extensions()
            .iter()
            .find_map(|ext| match ext.parsed_extension() {
                ParsedExtension::SubjectKeyIdentifier(key_id) => Some((ext.critical, key_id.0.to_vec())),
                _ => None,
            })
            .expect("leaf must contain a subject key identifier");
        assert!(!critical);
        let expected_key_id = digest::digest(
            &digest::SHA1_FOR_LEGACY_USE_ONLY,
            &x509_cert.public_key().subject_public_key.data,
        );
        assert_eq!(key_id, expected_key_id.as_ref());

        // ISO/IEC 18013-5, Tables B.3 and B.6 only allow further extensions if they are non-critical.
        assert!(x509_cert.basic_constraints().unwrap().is_none());

        certificate
            .verify(
                profile.and_then(CertificateProfile::extended_key_usage),
                &[],
                &TimeGenerator,
                &ca.to_trust_anchors(),
            )
            .expect("leaf must verify against the CA");
    }

    #[test]
    fn generated_certificate_serial_number() {
        let ca = Ca::generate_mock();
        let public_key = SigningKey::generate().verifying_key().to_public_key_der().unwrap();
        let generate_serial = || {
            ca.generate_certificate(
                public_key.as_bytes(),
                DistinguishedName::create_mock("signer"),
                CertificateConfiguration::default(),
            )
            .unwrap()
            .x509_certificate()
            .raw_serial()
            .to_vec()
        };

        let serial = generate_serial();

        // RFC 5280, section 4.1.2.2: a positive serial number of at most 20 octets.
        assert!(serial.len() <= 20);
        assert_eq!(serial[0] & 0x80, 0);

        // RFC 5280, section 4.1.2.2: unique per issuer, also when reissuing a certificate for the same public key.
        assert_ne!(serial, generate_serial());
    }

    #[rstest]
    #[case::pid_issuer(
        Some(CertificateProfile::PidIssuer),
        Some("2.25.150580842064059311066423755779195795505")
    )]
    #[case::issuer(
        Some(CertificateProfile::Issuer),
        Some("2.25.150580842064059311066423755779195795505")
    )]
    #[case::status_list(Some(CertificateProfile::StatusListSigning), None)]
    #[case::wrpac(
        Some(CertificateProfile::Wrpac),
        Some("2.25.150580842064059311066423755779195795505")
    )]
    #[case::wrprc(
        Some(CertificateProfile::Wrprc),
        Some("2.25.150580842064059311066423755779195795505")
    )]
    #[case::wia(Some(CertificateProfile::Wia), Some("2.25.150580842064059311066423755779195795505"))]
    #[case::key_attestation(
        Some(CertificateProfile::KeyAttestation),
        Some("2.25.150580842064059311066423755779195795505")
    )]
    #[case::without_profile(None, None)]
    fn generated_leaf_certificate_policies(
        #[case] profile: Option<CertificateProfile>,
        #[case] expected: Option<&str>,
    ) {
        let ca = Ca::generate_mock();
        let key_pair = ca
            .generate_key_pair(
                DistinguishedName::create_mock("signer"),
                CertificateConfiguration {
                    profile,
                    ..Default::default()
                },
            )
            .unwrap();
        let x509_cert = key_pair.certificate().x509_certificate();

        let certificate_policies = x509_cert
            .extensions()
            .iter()
            .find_map(|ext| match ext.parsed_extension() {
                ParsedExtension::CertificatePolicies(policies) => Some((ext.critical, policies)),
                _ => None,
            });

        match (certificate_policies, expected) {
            (Some((critical, policies)), Some(expected)) => {
                // ETSI EN 319 412-2, GEN-4.3.3-1 and ETSI TS 119 412-6, PID-4.1-02: a non-critical extension.
                assert!(!critical);
                let [policy] = policies.as_slice() else {
                    panic!("expected exactly one certificate policy, got {}", policies.len());
                };
                assert_eq!(policy.policy_id.to_id_string(), expected);
                assert!(policy.policy_qualifiers.is_none());
            }
            (None, None) => {}
            (actual, expected) => panic!("expected certificate policy {expected:?}, got {actual:?}"),
        }

        key_pair
            .certificate()
            .verify(
                profile.and_then(CertificateProfile::extended_key_usage),
                &[],
                &TimeGenerator,
                &ca.to_trust_anchors(),
            )
            .expect("leaf must verify against the CA");
    }

    /// A URL of more than 127 bytes, of which the DER encoding needs a length in the long form.
    const LONG_CA_ISSUER: &str = concat!(
        "http://ca.example.com/",
        "0123456789012345678901234567890123456789012345678901234567890123456789",
        "0123456789012345678901234567890123456789012345678901234567890123456789",
        "/ca.crt.der",
    );

    #[rstest]
    #[case::none(&[])]
    #[case::one(&["http://localhost:3021/wptl.crt.der"])]
    #[case::multiple(&["http://localhost:3021/wptl.crt.der", "https://ca.example.com/ca.crt.der"])]
    #[case::long(&[LONG_CA_ISSUER])]
    fn generated_leaf_authority_info_access(#[case] ca_issuers: &[&str]) {
        let ca = Ca::generate_mock();
        let key_pair = ca
            .generate_key_pair(
                DistinguishedName::create_mock("signer"),
                CertificateConfiguration {
                    ca_issuers: ca_issuers.iter().map(|url| url.parse().unwrap()).collect(),
                    ..Default::default()
                },
            )
            .unwrap();
        let x509_cert = key_pair.certificate().x509_certificate();

        let authority_info_access = x509_cert
            .extensions()
            .iter()
            .find_map(|ext| match ext.parsed_extension() {
                ParsedExtension::AuthorityInfoAccess(aia) => Some((ext.critical, aia)),
                _ => None,
            });

        if ca_issuers.is_empty() {
            assert!(authority_info_access.is_none());
        } else {
            let (critical, aia) = authority_info_access.expect("leaf must contain authority information access");
            // RFC 5280, section 4.2.2.1: a non-critical extension.
            assert!(!critical);
            let access_descriptions = aia
                .iter()
                .map(|access_description| {
                    let GeneralName::URI(uri) = access_description.access_location else {
                        panic!(
                            "expected a URI access location, got {:?}",
                            access_description.access_location
                        );
                    };
                    (access_description.access_method.to_id_string(), uri)
                })
                .collect_vec();
            let expected = ca_issuers
                .iter()
                .map(|ca_issuer| ("1.3.6.1.5.5.7.48.2".to_string(), *ca_issuer))
                .collect_vec();
            assert_eq!(access_descriptions, expected);
        }

        key_pair
            .certificate()
            .verify(None, &[], &TimeGenerator, &ca.to_trust_anchors())
            .expect("leaf must verify against the CA");
    }

    /// RFC 3739, section 3.2.6: QCStatement, with the statementInfo of a QcType statement (ETSI EN 319 412-5,
    /// section 4.2.3).
    #[derive(derive_more::Debug, PartialEq, Eq, Sequence)]
    struct QcTypeStatement {
        statement_id: ObjectIdentifier,
        statement_info: Vec<ObjectIdentifier>,
    }

    #[rstest]
    #[case::pid_issuer(Some(CertificateProfile::PidIssuer), Some("0.4.0.194126.1.1"))]
    #[case::issuer(Some(CertificateProfile::Issuer), None)]
    #[case::status_list(Some(CertificateProfile::StatusListSigning), None)]
    #[case::wrpac(Some(CertificateProfile::Wrpac), None)]
    #[case::wrprc(Some(CertificateProfile::Wrprc), None)]
    #[case::wia(Some(CertificateProfile::Wia), Some("0.4.0.194126.1.2"))]
    #[case::key_attestation(Some(CertificateProfile::KeyAttestation), Some("0.4.0.194126.1.2"))]
    #[case::without_profile(None, None)]
    fn generated_leaf_qc_statements(
        #[case] profile: Option<CertificateProfile>,
        #[case] expected_qc_type: Option<&str>,
    ) {
        let ca = Ca::generate_mock();
        let key_pair = ca
            .generate_key_pair(
                DistinguishedName::create_mock("signer"),
                CertificateConfiguration {
                    profile,
                    ..Default::default()
                },
            )
            .unwrap();
        let x509_cert = key_pair.certificate().x509_certificate();

        // x509-parser does not parse the QCStatements extension, so look it up by its OID and decode it here.
        let qc_statements = x509_cert
            .extensions()
            .iter()
            .find(|ext| ext.oid.to_id_string() == "1.3.6.1.5.5.7.1.3");

        match (qc_statements, expected_qc_type) {
            (Some(qc_statements), Some(expected_qc_type)) => {
                // ETSI EN 319 412-5, QCS-4.1-02: a non-critical extension.
                assert!(!qc_statements.critical);
                let statements = Vec::<QcTypeStatement>::from_der(qc_statements.value).unwrap();
                assert_eq!(
                    statements,
                    vec![QcTypeStatement {
                        statement_id: ObjectIdentifier::new_unwrap("0.4.0.1862.1.6"),
                        statement_info: vec![ObjectIdentifier::new(expected_qc_type).unwrap()],
                    }]
                );
            }
            (None, None) => {}
            (actual, expected) => panic!("expected QcType {expected:?}, got {actual:?}"),
        }

        key_pair
            .certificate()
            .verify(
                profile.and_then(CertificateProfile::extended_key_usage),
                &[],
                &TimeGenerator,
                &ca.to_trust_anchors(),
            )
            .expect("leaf must verify against the CA");
    }

    #[test]
    fn test_key_usage() {
        let ca = Ca::generate_mock();

        let key_pair = ca
            .generate_key_pair(
                DistinguishedName::create_mock("mycert"),
                CertificateConfiguration::with_profile(CertificateProfile::Wia),
            )
            .unwrap();

        // Test verify with no usage
        key_pair
            .certificate()
            .verify(None, &[], &TimeGenerator, &ca.to_trust_anchors())
            .expect("Expected verify to succeed");

        // Test verify with correct usage
        key_pair
            .certificate()
            .verify(
                Some(CertificateExtendedKeyUsage::Wia),
                &[],
                &TimeGenerator,
                &ca.to_trust_anchors(),
            )
            .expect("Expected verify to succeed");

        // Test verify with different usage
        key_pair
            .certificate()
            .verify(
                Some(CertificateExtendedKeyUsage::StatusListSigning),
                &[],
                &TimeGenerator,
                &ca.to_trust_anchors(),
            )
            .expect_err("Expected verify to fail");
    }

    #[test]
    fn verify_fails_for_revoked_certificate() {
        // Create a CA and a leaf certificate
        let ca = Ca::generate_mock();
        let leaf = ca
            .generate_key_pair(DistinguishedName::create_mock("leaf"), Default::default())
            .unwrap();
        let leaf_certificate = leaf.certificate();

        // Create a CRL with the leaf certificate, signed by the CA.
        let serial = leaf_certificate
            .x509_certificate()
            .tbs_certificate
            .raw_serial()
            .to_vec();
        let revoked = RevokedCertParams {
            serial_number: SerialNumber::from_slice(&serial),
            revocation_time: OffsetDateTime::now_utc(),
            reason_code: Some(RevocationReason::KeyCompromise),
            invalidity_date: None,
        };
        let crl_der = ca.generate_crl(vec![revoked], 1).unwrap().der().to_vec();
        let crl = parse_crl_der(&crl_der).unwrap();
        let crls = [&crl];

        // Verify without CRL should succeed
        leaf_certificate
            .verify(None, &[], &TimeGenerator, &ca.to_trust_anchors())
            .expect("certificate should verify");

        // Verify with CRL should fail
        let error = leaf_certificate
            .verify_with_crls(None, &[], &TimeGenerator, &ca.to_trust_anchors(), &crls)
            .expect_err("revoked certificate should fail verification");
        assert_matches!(
            error,
            CertificateVerifyError::Verification(error) if matches!(*error, webpki::Error::CertRevoked)
        );
    }

    // Generated by test/brainpool_chain/generate.sh: a brainpoolP384r1 root, a brainpoolP256r1 intermediate and two
    // P-256 leaves, one of which is revoked, plus a CRL for each CA.
    static BRAINPOOL_TRUST_ANCHORS: LazyLock<TrustAnchors> = LazyLock::new(|| {
        let root = BorrowingCertificate::from_pem(include_str!("../../test/brainpool_chain/root.pem")).unwrap();
        TrustAnchors::try_from(vec![root.to_vec()]).unwrap()
    });
    static BRAINPOOL_INTERMEDIATES: LazyLock<[BorrowingCertificate; 1]> = LazyLock::new(|| {
        [BorrowingCertificate::from_pem(include_str!("../../test/brainpool_chain/intermediate.pem")).unwrap()]
    });
    static BRAINPOOL_CRLS: LazyLock<[CertRevocationList<'static>; 2]> = LazyLock::new(|| {
        [
            parse_crl_der(include_bytes!("../../test/brainpool_chain/root.crl")).unwrap(),
            parse_crl_der(include_bytes!("../../test/brainpool_chain/intermediate.crl")).unwrap(),
        ]
    });

    #[test]
    fn verify_chain_and_crls_signed_with_brainpool() {
        let leaf = BorrowingCertificate::from_pem(include_str!("../../test/brainpool_chain/leaf.pem")).unwrap();

        leaf.verify(
            None,
            BRAINPOOL_INTERMEDIATES.as_slice(),
            &TimeGenerator,
            &BRAINPOOL_TRUST_ANCHORS,
        )
        .expect("chain signed with Brainpool keys should verify");

        leaf.verify_with_crls(
            None,
            BRAINPOOL_INTERMEDIATES.iter(),
            &TimeGenerator,
            &BRAINPOOL_TRUST_ANCHORS,
            &BRAINPOOL_CRLS.each_ref(),
        )
        .expect("chain signed with Brainpool keys should verify against CRLs signed with Brainpool keys");
    }

    #[test]
    fn verify_fails_for_certificate_revoked_by_crl_signed_with_brainpool() {
        let leaf_revoked =
            BorrowingCertificate::from_pem(include_str!("../../test/brainpool_chain/leaf_revoked.pem")).unwrap();

        let error = leaf_revoked
            .verify_with_crls(
                None,
                BRAINPOOL_INTERMEDIATES.iter(),
                &TimeGenerator,
                &BRAINPOOL_TRUST_ANCHORS,
                &BRAINPOOL_CRLS.each_ref(),
            )
            .expect_err("revoked certificate should fail verification");
        assert_matches!(
            error,
            CertificateVerifyError::Verification(error) if matches!(*error, webpki::Error::CertRevoked)
        );
    }

    fn generate_and_verify_issuer_for_validity(
        not_before: Option<DateTime<Utc>>,
        not_after: Option<DateTime<Utc>>,
    ) -> CertificateVerifyError {
        let ca = generate_ca_for_validity_test();

        let config = CertificateConfiguration {
            not_before,
            not_after,
            ..Default::default()
        };

        let issuer_key_pair = ca
            .generate_key_pair(DistinguishedName::create_mock("mycert"), config)
            .unwrap();
        issuer_key_pair
            .certificate()
            .verify(None, &[], &TimeGenerator, &ca.to_trust_anchors())
            .expect_err("Expected verify to fail")
    }

    #[test]
    fn generate_and_verify_not_yet_valid_issuer_cert() {
        let now = Utc::now();
        let start = Some(now + Duration::days(1));
        let end = Some(now + Duration::days(2));

        let error = generate_and_verify_issuer_for_validity(start, end);
        assert_matches!(
            error,
            CertificateVerifyError::Verification(error) if matches!(*error, webpki::Error::CertNotValidYet { .. })
        );
    }

    #[test]
    fn generate_and_verify_expired_issuer_cert() {
        let now = Utc::now();
        let start = Some(now - Duration::days(2));
        let end = Some(now - Duration::days(1));

        let error = generate_and_verify_issuer_for_validity(start, end);
        assert_matches!(
            error,
            CertificateVerifyError::Verification(error) if matches!(*error, webpki::Error::CertExpired { .. })
        );
    }

    fn assert_certificate_default_validity(certificate: &X509Certificate) {
        let not_before = certificate.validity().not_before.to_datetime();
        let not_after = certificate.validity().not_after.to_datetime();

        assert_eq!(not_before, datetime!(1975-01-01 0:00 UTC));

        assert_eq!(not_after, datetime!(4096-01-01 0:00 UTC));
    }

    fn assert_certificate_validity(
        certificate: &X509Certificate,
        expected_not_before: DateTime<Utc>,
        expected_not_after: DateTime<Utc>,
    ) {
        let expected_not_before = OffsetDateTime::from_unix_timestamp(expected_not_before.timestamp()).unwrap();
        let expected_not_after = OffsetDateTime::from_unix_timestamp(expected_not_after.timestamp()).unwrap();

        let not_before = certificate.validity().not_before.to_datetime();
        let not_after = certificate.validity().not_after.to_datetime();

        assert_eq!(not_before, expected_not_before);
        assert_eq!(not_after, expected_not_after);
    }

    fn generate_ca_for_validity_test() -> Ca {
        let now = Utc::now();
        let start = now - Duration::weeks(52);
        let end = now + Duration::weeks(52);

        let config = CertificateConfiguration {
            not_before: Some(start),
            not_after: Some(end),
            ..Default::default()
        };

        Ca::generate(DistinguishedName::create_mock("myca"), config).unwrap()
    }

    // Cross-signing scenario:
    //
    // An old CA signs the new CA's key (cross-cert), which acts as an intermediate. The new CA
    // later self-signs its own root cert. During the transition:
    //   - Certificates issued under the new key still verify against the old CA trust anchor (using the cross-cert as
    //     intermediate).
    //   - The cross-cert is NOT mistakenly flagged as a trust anchor even when the self-signed new CA IS a trust
    //     anchor, because their issuers differ (the issuer check).
    //   - New certificates issued under the new key verify directly against the new CA trust anchor.
    //   - The self-signed new CA cert IS correctly detected as a trust anchor when included in the chain (its issuer
    //     equals its own subject).
    #[test]
    fn cross_sign_scenario() {
        let time = TimeGenerator;

        // Old CA must allow one intermediate so it can sign the cross-cert.
        let old_ca =
            Ca::generate_with_intermediate_count(DistinguishedName::create_mock("old_ca"), Default::default(), 1)
                .unwrap();
        // new_ca uses the same key pair for both the self-signed root and the cross-cert (signed
        // by old_ca). This is the core of a cross-signing setup.
        let (new_ca, cross_cert_der) = old_ca
            .generate_root_and_cross_cert(DistinguishedName::create_mock("new_ca"), Default::default())
            .unwrap();
        let cross_cert = BorrowingCertificate::from_certificate_der(cross_cert_der).unwrap();
        assert_ca_key_usage(new_ca.as_borrowing_certificate().unwrap().x509_certificate());
        assert_ca_key_usage(cross_cert.x509_certificate());

        // Both leaves are signed by the new CA key (same key in cross-cert and self-signed cert).
        let leaf = new_ca
            .generate_key_pair(DistinguishedName::create_mock("leaf"), Default::default())
            .unwrap();

        // Phase 1: leaf verified against old CA with the cross-cert as intermediate.
        // Path: leaf ← cross-cert (new key, signed by old CA) ← old CA trust anchor.
        leaf.certificate()
            .verify(None, from_ref(&cross_cert), &time, &old_ca.to_trust_anchors())
            .expect("leaf should verify against old CA via cross-cert intermediate");

        // Phase 2: same verification but with the self-signed new CA cert added to the
        // intermediates as well. It is not filtered out as a trust anchor because the trust anchor
        // here is old CA (different subject/SPKI from the new CA cert).
        leaf.certificate()
            .verify(
                None,
                &[cross_cert, new_ca.as_borrowing_certificate().unwrap()],
                &time,
                &old_ca.to_trust_anchors(),
            )
            .expect("leaf should still verify when self-signed new CA cert is added to intermediates");

        // Phase 3: leaf verified directly against the new CA trust anchor (no intermediates).
        leaf.certificate()
            .verify(None, &[], &time, &new_ca.to_trust_anchors())
            .expect("leaf should verify against self-signed new CA");
    }

    #[test]
    fn chain_with_intermediate_scenario() {
        let time = TimeGenerator;

        // CA
        let ca = Ca::generate_with_intermediate_count(
            DistinguishedName::create_mock("ca"),
            CertificateConfiguration::default(),
            2,
        )
        .unwrap();
        let ca_ta = ca.to_borrowing_trust_anchor();
        let ca_cert = ca.as_borrowing_certificate().unwrap();

        // Intermediate
        let intermediate_ca = ca
            .generate_intermediate(DistinguishedName::create_mock("intermediate"), Default::default())
            .unwrap();
        let intermediate_ta = intermediate_ca.to_borrowing_trust_anchor();
        let intermediate_cert = intermediate_ca.as_borrowing_certificate().unwrap();
        assert_ca_key_usage(intermediate_cert.x509_certificate());

        // Leaf
        let leaf_key_pair = intermediate_ca
            .generate_key_pair(DistinguishedName::create_mock("leaf"), Default::default())
            .unwrap();

        // Verify whole chain with leaf, intermediate and ca trust anchor
        leaf_key_pair
            .certificate()
            .verify(None, from_ref(&intermediate_cert), &time, &ca.to_trust_anchors())
            .expect("should verify");

        // Verify leaf with only intermediate as trust anchor
        leaf_key_pair
            .certificate()
            .verify(None, &[], &time, &intermediate_ca.to_trust_anchors())
            .expect("should verify");

        // Verify whole chain with intermediate both in intermediates and trust anchors
        leaf_key_pair
            .certificate()
            .verify(
                None,
                from_ref(&intermediate_cert),
                &time,
                &TrustAnchors::try_from_trust_anchors([intermediate_ta, ca_ta.clone()]).unwrap(),
            )
            .expect("should ignore trust anchor in intermediates");

        // Verify whole chain with ca in both intermediates and trust anchors
        leaf_key_pair
            .certificate()
            .verify(
                None,
                &[intermediate_cert, ca_cert.clone()],
                &time,
                &ca.to_trust_anchors(),
            )
            .expect("should ignore trust anchor in intermediates");

        // Verify the trust anchor itself
        let error = ca_cert
            .verify(None, &[], &time, &ca.to_trust_anchors())
            .expect_err("should detect EndEntityIsTrustAnchor");
        assert_matches!(error, CertificateVerifyError::EndEntityIsTrustAnchor);
    }

    #[test]
    fn self_signed_end_entity_trust_anchor_is_rejected() {
        let key_pair = rcgen::KeyPair::generate().unwrap();
        let certificate = rcgen::CertificateParams::new(vec!["leaf.example.com".to_owned()])
            .unwrap()
            .self_signed(&key_pair)
            .unwrap();
        let leaf_cert = BorrowingCertificate::from_der(certificate.der().to_vec()).unwrap();
        let trust_anchors =
            TrustAnchors::try_from_trust_anchors([BorrowingTrustAnchor::from_der(certificate.der().to_vec()).unwrap()])
                .unwrap();

        let error = leaf_cert
            .verify(None, &[], &TimeGenerator, &trust_anchors)
            .expect_err("should detect EndEntityIsTrustAnchor");
        assert_matches!(error, CertificateVerifyError::EndEntityIsTrustAnchor);
    }
}

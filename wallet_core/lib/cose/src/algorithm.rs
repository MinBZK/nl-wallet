use coset::iana;
use coset::iana::EnumI64;
use serde::Deserialize;
use serde::Serialize;

/// A numeric COSE algorithm identifier suitable for use in protocol messages.
///
/// [`CoseAlgorithmIdentifier::Known`] means that this type explicitly models the registered identifier. It does not
/// imply that every signing or verification operation in this crate supports that algorithm. Identifiers not yet
/// modeled by this type, including registered identifiers, are preserved as [`CoseAlgorithmIdentifier::Unknown`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "i64", into = "i64")]
pub enum CoseAlgorithmIdentifier {
    Known(iana::Algorithm),
    Unknown(i64),
}

impl CoseAlgorithmIdentifier {
    /// The registered COSE algorithm identifier for ML-DSA-44 from FIPS 204.
    pub const ML_DSA_44: i64 = -48;
    /// The registered COSE algorithm identifier for ML-DSA-65 from FIPS 204.
    pub const ML_DSA_65: i64 = -49;
    /// The registered COSE algorithm identifier for ML-DSA-87 from FIPS 204.
    pub const ML_DSA_87: i64 = -50;

    /// Whether this identifier is compatible with ECDSA using P-256 and SHA-256.
    ///
    /// COSE ES256 (-7) specifies ECDSA with SHA-256, but not the curve. When the caller knows that the key uses P-256,
    /// ES256 and fully specified ESP256 (-9) describe the same operation. This classification does not imply that every
    /// cryptographic operation in this crate accepts both identifiers on the wire.
    pub fn is_ecdsa_p256(&self) -> bool {
        matches!(self, Self::Known(iana::Algorithm::ES256 | iana::Algorithm::ESP256))
    }

    /// Whether this identifier names an ML-DSA parameter set from FIPS 204.
    ///
    /// ML-DSA-44, ML-DSA-65 and ML-DSA-87 have the registered COSE identifiers -48, -49 and -50. This classification
    /// reports the algorithm carried on the wire. It does not imply that any signing or verification operation in this
    /// crate accepts ML-DSA.
    pub fn is_mldsa(&self) -> bool {
        let identifier = i64::from(*self);
        identifier == Self::ML_DSA_44 || identifier == Self::ML_DSA_65 || identifier == Self::ML_DSA_87
    }
}

impl From<CoseAlgorithmIdentifier> for i64 {
    fn from(value: CoseAlgorithmIdentifier) -> Self {
        match value {
            CoseAlgorithmIdentifier::Known(identifier) => identifier as i64,
            CoseAlgorithmIdentifier::Unknown(identifier) => identifier,
        }
    }
}

impl From<i64> for CoseAlgorithmIdentifier {
    fn from(value: i64) -> Self {
        iana::Algorithm::from_i64(value)
            .map(Into::into)
            .unwrap_or_else(|| Self::Unknown(value))
    }
}

impl From<iana::Algorithm> for CoseAlgorithmIdentifier {
    fn from(algorithm: iana::Algorithm) -> Self {
        Self::Known(algorithm)
    }
}

#[cfg(test)]
mod tests {
    use coset::iana;

    use super::CoseAlgorithmIdentifier;

    #[test]
    fn mldsa_identifiers_are_recognised() {
        for identifier in [
            CoseAlgorithmIdentifier::ML_DSA_44,
            CoseAlgorithmIdentifier::ML_DSA_65,
            CoseAlgorithmIdentifier::ML_DSA_87,
        ] {
            let algorithm = CoseAlgorithmIdentifier::from(identifier);

            assert!(algorithm.is_mldsa());
            assert!(!algorithm.is_ecdsa_p256());
            assert_eq!(i64::from(algorithm), identifier);
        }
    }

    #[test]
    fn es256_is_not_mldsa() {
        let algorithm = CoseAlgorithmIdentifier::from(iana::Algorithm::ES256);

        assert!(algorithm.is_ecdsa_p256());
        assert!(!algorithm.is_mldsa());
    }
}

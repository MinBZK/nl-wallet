//! This module contains data structures defined in the ISO 18013-5 standards,
//! divided into several submodules.

use coset::iana;

/// The algorithms that ISO/IEC 18013-5 allows for the issuer authentication (`IssuerAuth`). This set may be different
/// from the algorithms supported by the `cose` crate.
pub(crate) const ALLOWED_ISSUER_ALGORITHMS: &[iana::Algorithm] = &[
    iana::Algorithm::ES256,
    iana::Algorithm::ESP256,
    iana::Algorithm::ES384,
    iana::Algorithm::ESP384,
    iana::Algorithm::ES512,
    iana::Algorithm::ESP512,
    iana::Algorithm::ESB256,
    iana::Algorithm::ESB320,
    iana::Algorithm::ESB384,
    iana::Algorithm::ESB512,
    iana::Algorithm::EdDSA,
];

/// The algorithms that ISO/IEC 18013-5 allows for the device authentication (`DeviceAuth`): a signature or a MAC.
/// Everything from the issuer algorithm set plus HMAC-256 is supported.
pub(crate) const ALLOWED_DEVICE_ALGORITHMS: &[iana::Algorithm] = &[
    iana::Algorithm::ES256,
    iana::Algorithm::ESP256,
    iana::Algorithm::ES384,
    iana::Algorithm::ESP384,
    iana::Algorithm::ES512,
    iana::Algorithm::ESP512,
    iana::Algorithm::ESB256,
    iana::Algorithm::ESB320,
    iana::Algorithm::ESB384,
    iana::Algorithm::ESB512,
    iana::Algorithm::EdDSA,
    iana::Algorithm::HMAC_256_256,
];

pub mod mdocs;
pub use mdocs::*;

pub mod device_retrieval;
pub use device_retrieval::*;

pub mod disclosure;
pub use disclosure::*;

pub mod engagement;
pub use engagement::*;

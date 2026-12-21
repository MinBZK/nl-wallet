use coset::iana;
use jwt::Algorithm;
use readable_identifier::ReadableIdentifier;

pub mod error;
pub mod messages;
pub mod signed;

/// Used as the `iss` field in various JWTs, identifying this wallet solution as the issuer of the JWTs.
pub const NL_WALLET_CLIENT_ID: &str = "https://wallet.edi.rijksoverheid.nl";

pub type RevocationCode = ReadableIdentifier<18>;

/// The mdoc issuer signature algorithms that the wallet accepts. ISO/IEC 18013-5 second edition draft (CD ballot
/// resolution v4), 12.3.6.3, requires the same algorithms for MSO revocation lists as for the MSO (12.3.4), so this
/// list also applies to their status lists.
pub const ACCEPTED_MDOC_ISSUER_ALGORITHMS: &[iana::Algorithm] = &[
    iana::Algorithm::ES256,
    iana::Algorithm::ESP256,
    iana::Algorithm::ES384,
    iana::Algorithm::ESP384,
    iana::Algorithm::ESB256,
    iana::Algorithm::ESB384,
];

/// The SD-JWT issuer signature algorithms that the wallet accepts. The wallet discloses its PID, which contains the
/// recovery code, to the wallet provider, so the wallet provider accepts the same algorithms for that PID.
pub const ACCEPTED_SD_JWT_ISSUER_ALGORITHMS: &[Algorithm] = &[Algorithm::ES256, Algorithm::ES384];

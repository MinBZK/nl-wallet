//! mdoc-specific COSE helpers.

pub use ::cose::COSE_X5CHAIN_HEADER_LABEL;
pub use ::cose::ClonePayload;
pub use ::cose::Cose;
pub use ::cose::CoseError;
pub use ::cose::CoseKey;
pub use ::cose::HeaderWithAlg;
pub use ::cose::HeaderWithX5chain;
pub use ::cose::NoHeader;
pub use ::cose::SignedCose;
pub use ::cose::UnverifiedCose;
use error_category::ErrorCategory;

#[derive(thiserror::Error, Debug, ErrorCategory)]
#[category(pd)]
pub enum KeysError {
    #[error("key generation error: {0}")]
    KeyGeneration(#[from] Box<dyn std::error::Error + Send + Sync + 'static>),
}

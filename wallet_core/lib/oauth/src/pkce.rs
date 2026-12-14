use base64::prelude::*;
use crypto::utils::random_string;
use crypto::utils::sha256;
use serde::Deserialize;
use serde::Serialize;

/// The maximum length for a PKCE verifier is 128 characters.
const CODE_VERIFIER_LENGTH: usize = 128;

// The struct contains the code verifier.
#[derive(
    Debug, Clone, PartialEq, Eq, derive_more::Constructor, derive_more::AsRef, derive_more::Into, Serialize, Deserialize,
)]
pub struct PkceS256CodeVerifier(String);

impl PkceS256CodeVerifier {
    pub fn generate() -> Self {
        // This randomly generated string only uses alphanumeric
        // characters and does not use 4 of the characters allowed
        // by the standard.
        Self(random_string(CODE_VERIFIER_LENGTH))
    }

    pub fn to_challenge(&self) -> String {
        BASE64_URL_SAFE_NO_PAD.encode(sha256(self.0.as_bytes()))
    }

    pub fn to_pkce_code_challenge(&self) -> PkceCodeChallenge {
        PkceCodeChallenge::S256 {
            code_challenge: self.to_challenge(),
        }
    }
}

/// The PKCE code challenge as defined by [RFC 7636](https://www.rfc-editor.org/rfc/rfc7636.html), sent by the client
/// in the Authorization Request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "code_challenge_method")]
pub enum PkceCodeChallenge {
    S256 {
        code_challenge: String,
    },
    #[serde(rename = "plain")]
    Plain {
        code_challenge: String,
    },
}

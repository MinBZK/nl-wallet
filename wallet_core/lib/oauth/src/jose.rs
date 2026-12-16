use jwt::Algorithm;
use serde::Deserialize;
use serde::Serialize;

/// Algorithms as defined in [IANA.JOSE].
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum JwsAlgorithm {
    Known(Algorithm),

    // Allow the other party to announce algorithms that `jwt` doesn't know.
    Other(String),
}

impl From<Algorithm> for JwsAlgorithm {
    fn from(algorithm: Algorithm) -> Self {
        Self::Known(algorithm)
    }
}

#[cfg(test)]
mod tests {
    use jwt::Algorithm;
    use rstest::rstest;
    use serde_json::json;

    use super::JwsAlgorithm;

    #[rstest]
    #[case::es256(JwsAlgorithm::Known(Algorithm::ES256), "ES256")]
    #[case::eddsa(JwsAlgorithm::Known(Algorithm::EdDSA), "EdDSA")]
    #[case::other(JwsAlgorithm::Other(String::from("ES512")), "ES512")]
    fn serializes_as_the_jose_name(#[case] algorithm: JwsAlgorithm, #[case] name: &str) {
        assert_eq!(serde_json::to_value(&algorithm).unwrap(), json!(name));
        assert_eq!(serde_json::from_value::<JwsAlgorithm>(json!(name)).unwrap(), algorithm);
    }
}

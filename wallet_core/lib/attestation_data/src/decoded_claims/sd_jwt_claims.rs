use std::collections::HashMap;

use attestation_types::claim_path::ArrayIndex;
use attestation_types::claim_path::SdJwtClaimsPathPointer;
use attestation_types::claim_path::SdJwtPathComponent;
use error_category::ErrorCategory;
use sd_jwt::claims::ObjectClaims;
use sd_jwt::error::DecoderError;
use sd_jwt::sd_jwt::UnsignedSdJwtPresentation;
use sd_jwt::sd_jwt::VerifiedSdJwt;
use serde_json::Value;

/// All decoded claims of an SD-JWT or SD-JWT presentation, i.e. with disclosures substituted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SdJwtClaims(HashMap<String, Value>);

#[derive(Debug, thiserror::Error, ErrorCategory)]
pub enum SdJwtClaimsError {
    #[error("could not decode SD-JWT claims: {0}")]
    #[category(pd)]
    Decoding(#[source] DecoderError),
}

impl SdJwtClaims {
    pub fn from_decoded_claims(claims: ObjectClaims) -> Self {
        Self(claims.into_bare_json().into_iter().collect())
    }

    /// Select borrowed values and their concrete paths, replacing array wildcards with indices, following
    /// [OpenID4VCI App. C.1.1].
    ///
    /// Missing keys or indices drop only the affected branches. If no values remain, or any path
    /// component is applied to an incompatible type, the result is empty.
    /// Selection examines decoded JSON; it does not check selective disclosability.
    ///
    /// [OpenID4VCI App. C.1.1]: https://openid.net/specs/openid-4-verifiable-credential-issuance-1_0.html#appendix-C.1.1
    pub fn select(&self, path: &SdJwtClaimsPathPointer) -> Vec<(SdJwtClaimsPathPointer, &Value)> {
        let Some(value) = self.0.get(path.claim()) else {
            return Vec::new();
        };

        let mut selected = vec![(SdJwtClaimsPathPointer::new(path.claim().to_string(), Vec::new()), value)];
        for component in path.components() {
            let mut next = Vec::new();
            for (mut prefix, value) in selected {
                match component {
                    SdJwtPathComponent::Key(key) => {
                        let Some(object) = value.as_object() else {
                            return Vec::new();
                        };
                        if let Some(child) = object.get(key) {
                            prefix.push(component.clone());
                            next.push((prefix, child));
                        }
                    }
                    SdJwtPathComponent::Index(index) => {
                        let Some(array) = value.as_array() else {
                            return Vec::new();
                        };
                        if let Some(child) = index.get(array) {
                            prefix.push(component.clone());
                            next.push((prefix, child));
                        }
                    }
                    SdJwtPathComponent::All => {
                        let Some(array) = value.as_array() else {
                            return Vec::new();
                        };
                        next.extend(ArrayIndex::enumerate(array).map(|(index, child)| {
                            let mut path = prefix.clone();
                            path.push(SdJwtPathComponent::Index(index));
                            (path, child)
                        }));
                    }
                }
            }
            selected = next;
        }
        selected
    }

    pub fn from_verified_sd_jwt(verified_sd_jwt: &VerifiedSdJwt) -> Result<Self, SdJwtClaimsError> {
        let decoded_claims = verified_sd_jwt.decoded_claims().map_err(SdJwtClaimsError::Decoding)?;

        Ok(Self::from_decoded_claims(decoded_claims))
    }

    pub fn from_unsigned_sd_jwt_presentation(
        sd_jwt_presentation: &UnsignedSdJwtPresentation,
    ) -> Result<Self, SdJwtClaimsError> {
        Self::from_verified_sd_jwt(sd_jwt_presentation.as_ref())
    }
}

#[cfg(test)]
mod test {
    use std::collections::HashMap;

    use attestation_types::claim_path::ClaimPath;
    use crypto::server_keys::generate::Ca;
    use futures::FutureExt;
    use p256::ecdsa::SigningKey;
    use p256::elliptic_curve::Generate;
    use rstest::rstest;
    use sd_jwt::builder::SdJwtBuilder;
    use sd_jwt::sd_jwt::SdJwtVcClaims;
    use sd_jwt::sd_jwt::VerifiedSdJwt;
    use serde_json::Value;
    use serde_json::json;
    use utils::generator::mock::MockTimeGenerator;
    use utils::vec_at_least::VecNonEmpty;
    use utils::vec_nonempty;

    use super::SdJwtClaims;

    fn example_claims_json() -> Value {
        json!({
            "iss": "https://issuer.example.com",
            "given_name": "Willeke",
            "birth_date": "1940-01-01",
            "nationalities": ["NL", "DE"],
            "address": {
                "street": "Turfmarkt",
                "locality": "Den Haag",
            },
        })
    }

    fn claims_from_json(json: Value) -> HashMap<String, Value> {
        let Value::Object(claims) = json else {
            panic!("claims should be a JSON object");
        };

        claims.into_iter().collect()
    }

    fn path(elements: &[ClaimPath]) -> VecNonEmpty<ClaimPath> {
        elements.to_vec().try_into().unwrap()
    }

    fn key(key: &str) -> ClaimPath {
        ClaimPath::SelectByKey(key.to_string())
    }

    /// Paths of the claims in [`example_claims_json`] that are made selectively disclosable. Nested claims have to be
    /// concealed before their parent.
    fn concealable_paths() -> Vec<VecNonEmpty<ClaimPath>> {
        vec![
            path(&[key("birth_date")]),
            path(&[key("nationalities"), ClaimPath::SelectByInteger(1)]),
            path(&[key("address"), key("locality")]),
            path(&[key("address")]),
        ]
    }

    fn example_sd_jwt() -> VerifiedSdJwt {
        let holder_key = SigningKey::generate();
        let issuer_keypair = Ca::generate_issuer_mock_ca().unwrap().generate_issuer_mock().unwrap();

        let claims = SdJwtVcClaims::example_from_json(
            holder_key.verifying_key(),
            example_claims_json(),
            &MockTimeGenerator::default(),
        );

        // Decoys within `address` have to be added before concealing `address` itself.
        let builder = SdJwtBuilder::new(claims).add_decoys(&[key("address")], 1).unwrap();

        concealable_paths()
            .into_iter()
            .try_fold(builder, SdJwtBuilder::make_concealable)
            .unwrap()
            .add_decoys(&[], 2)
            .unwrap()
            .finish(&issuer_keypair)
            .now_or_never()
            .unwrap()
            .unwrap()
            .into_verified()
    }

    #[rstest]
    #[case::nested_wildcards(
        json!(["rows", null, null, "v"]),
        json!([[["rows", 0, 0, "v"], "a"], [["rows", 2, 0, "v"], "b"]])
    )]
    #[case::wildcard_index_skips_short_arrays(json!(["rows", null, 1]), json!([[["rows", 0, 1], {}]]))]
    #[case::nested_key(json!(["mixed", 0, "v"]), json!([[["mixed", 0, "v"], true]]))]
    #[case::object_value(json!(["mixed", 0]), json!([[["mixed", 0], {"v": true}]]))]
    #[case::terminal_wildcard(
        json!(["mixed", null]),
        json!([[["mixed", 0], {"v": true}], [["mixed", 1], 42]])
    )]
    #[case::empty_array_value(json!(["rows", 1]), json!([[["rows", 1], []]]))]
    #[case::empty_array_wildcard(json!(["rows", 1, null]), json!([]))]
    #[case::missing_index(json!(["rows", 3]), json!([]))]
    #[case::missing_key(json!(["missing"]), json!([]))]
    #[case::missing_nested_key(json!(["rows", null, null, "missing"]), json!([]))]
    #[case::null_value(json!(["nullable"]), json!([[["nullable"], null]]))]
    #[case::key_on_array(json!(["rows", "v"]), json!([]))]
    #[case::key_type_mismatch_discards_matches(json!(["mixed", null, "v"]), json!([]))]
    #[case::index_on_scalar(json!(["mixed", 1, 0]), json!([]))]
    #[case::wildcard_on_object(json!(["mixed", null, null]), json!([]))]
    #[case::index_type_mismatch_discards_matches(json!(["mixed_arrays", null, 0]), json!([]))]
    #[case::wildcard_type_mismatch_discards_matches(json!(["mixed_arrays", null, null]), json!([]))]
    fn select_decoded_claims(#[case] query: Value, #[case] expected: Value) {
        let claims = SdJwtClaims(claims_from_json(json!({
            "rows": [[{"v": "a"}, {}], [], [{"v": "b"}]],
            "mixed": [{"v": true}, 42],
            "mixed_arrays": [["a"], 42],
            "nullable": null,
        })));
        let selected = claims.select(&serde_json::from_value(query).unwrap());
        assert_eq!(serde_json::to_value(selected).unwrap(), expected);
    }

    #[test]
    fn test_sd_jwt_claims_from_verified_sd_jwt() {
        let sd_jwt = example_sd_jwt();

        let SdJwtClaims(claims) =
            SdJwtClaims::from_verified_sd_jwt(&sd_jwt).expect("SD-JWT claims should decode successfully");

        // All claims are decoded, without any `_sd` or `...` digests, and registered claims that are not part of the
        // flattened claims (such as `vct`, `iat` and `cnf`) are absent. Note that `iss` is not such a claim.
        assert_eq!(claims, claims_from_json(example_claims_json()));
    }

    #[test]
    fn test_sd_jwt_claims_from_unsigned_sd_jwt_presentation() {
        let presentation = example_sd_jwt()
            .into_presentation_builder()
            .disclose(&vec_nonempty![key("address"), key("street")])
            .unwrap()
            .finish();

        let SdJwtClaims(claims) = SdJwtClaims::from_unsigned_sd_jwt_presentation(&presentation)
            .expect("SD-JWT claims should decode successfully");

        // Only the claims that are not selectively disclosable and the disclosed claims are present.
        let expected = claims_from_json(json!({
            "iss": "https://issuer.example.com",
            "given_name": "Willeke",
            "nationalities": ["NL"],
            "address": {
                "street": "Turfmarkt",
            },
        }));
        assert_eq!(claims, expected);
    }
}

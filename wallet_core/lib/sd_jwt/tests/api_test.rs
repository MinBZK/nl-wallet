use std::assert_matches;
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;

use attestation_types::claim_path::ClaimPath;
use attestation_types::claim_path::SdJwtClaimsPathPointer;
use crypto::keys::PublicKeyRef;
use crypto::mock_remote::DisclosureMockRemoteWscd;
use crypto::mock_remote::MockRemoteEcdsaKey;
use crypto::server_keys::KeyPair;
use crypto::server_keys::generate::Ca;
use crypto::trust_anchor::TrustAnchors;
use futures::FutureExt;
use itertools::Itertools;
use jwt::jwk::jwk_from_public_key;
use jwt::nonce::Nonce;
use p256::ecdsa::SigningKey;
use p256::ecdsa::VerifyingKey;
use p256::elliptic_curve::Generate;
use rstest::rstest;
use sd_jwt::builder::SdJwtBuilder;
use sd_jwt::builder::SignedSdJwt;
use sd_jwt::disclosure::DisclosureContent;
use sd_jwt::error::ClaimError;
use sd_jwt::hasher::Hasher;
use sd_jwt::hasher::Sha256Hasher;
use sd_jwt::key_binding_jwt::KbVerificationOptions;
use sd_jwt::key_binding_jwt::KeyBindingJwtBuilder;
use sd_jwt::sd_jwt::SdJwtVcClaims;
use sd_jwt::sd_jwt::UnsignedSdJwtPresentation;
use sd_jwt::sd_jwt::UnverifiedSdJwt;
use sd_jwt::sd_jwt::UnverifiedSdJwtPresentation;
use sd_jwt::sd_jwt::VerifiedSdJwt;
use sd_jwt::test::ACCEPTED_ISSUER_ALGORITHMS;
use sd_jwt::test::ACCEPTED_KB_ALGORITHMS;
use sd_jwt::test::disclose_claims;
use serde_json::Value;
use serde_json::json;
use token_status_list::verification::client::mock::StatusListClientStub;
use token_status_list::verification::verifier::RevocationVerifier;
use utils::generator::mock::MockTimeGenerator;
use utils::vec_at_least::VecNonEmpty;
use utils::vec_nonempty;

async fn make_sd_jwt(
    claims: Value,
    disclosable_values: impl IntoIterator<Item = VecNonEmpty<ClaimPath>>,
    holder_pubkey: &VerifyingKey,
) -> (SignedSdJwt, TrustAnchors, KeyPair) {
    let ca = Ca::generate_issuer_mock_ca().unwrap();
    let issuer_keypair = ca.generate_issuer_mock().unwrap();

    let claims = SdJwtVcClaims::example_from_json(holder_pubkey, claims, &MockTimeGenerator::default());
    let sd_jwt = disclosable_values
        .into_iter()
        .fold(SdJwtBuilder::new(claims), |builder, paths| {
            builder.make_concealable(paths).unwrap()
        })
        .finish(&issuer_keypair)
        .await
        .unwrap();

    (sd_jwt, ca.to_trust_anchors(), issuer_keypair)
}

#[tokio::test]
async fn wildcard_disclosure_skips_array_elements_without_the_requested_claim() -> Result<(), ClaimError> {
    let holder_key = SigningKey::generate();
    let concealable: Vec<VecNonEmpty<ClaimPath>> = serde_json::from_value(json!([
        ["rows", 0, "city"],
        ["rows", 2, "city"],
        ["rows", 0],
        ["rows", 1],
        ["rows", 2],
        ["rows"]
    ]))
    .unwrap();
    let (sd_jwt, _, _) = make_sd_jwt(
        json!({"rows": [{"city": "Utrecht"}, {"country": "NL"}, {"city": "Den Haag"}]}),
        concealable,
        holder_key.verifying_key(),
    )
    .await;
    let path = serde_json::from_value(json!(["rows", null, "city"])).unwrap();
    let presentation = sd_jwt
        .into_verified()
        .into_presentation_builder()
        .disclose(&path)?
        .finish()?;

    assert_eq!(
        Value::Object(presentation.as_ref().decoded_claims().unwrap().into_bare_json()),
        json!({"rows": [{"city": "Utrecht"}, {"city": "Den Haag"}]})
    );
    Ok(())
}

#[rstest]
#[case::whole_address(json!(["address"]), json!({"address": {"street": "Market Street"}}))]
#[case::degree_types(json!(["degrees", null, "type"]), json!({"degrees": [{"type": "BSc"}, {"type": "MSc"}]}))]
#[case::second_nationality(json!(["nationalities", 1]), json!({"nationalities": ["NL", "BE"]}))]
#[tokio::test]
async fn disclose_openid4vp_section_7_3_examples(
    #[case] path: Value,
    #[case] expected: Value,
) -> Result<(), ClaimError> {
    let holder_key = SigningKey::generate();
    let concealable: Vec<VecNonEmpty<ClaimPath>> = serde_json::from_value(json!([
        ["address", "street"],
        ["address"],
        ["degrees", 0, "university"],
        ["degrees", 1, "university"],
        ["degrees"],
        ["nationalities", 1],
        ["nationalities", 2],
        ["nationalities"]
    ]))
    .unwrap();
    let (sd_jwt, _, _) = make_sd_jwt(
        json!({
            "address": {"street": "Market Street"},
            "degrees": [{"type": "BSc", "university": "A"}, {"type": "MSc", "university": "B"}],
            // The first nationality is plain, so the second retains its index in the presentation.
            "nationalities": ["NL", "BE", "DE"]
        }),
        concealable,
        holder_key.verifying_key(),
    )
    .await;
    let presentation = sd_jwt
        .into_verified()
        .into_presentation_builder()
        .disclose(&serde_json::from_value(path).unwrap())?
        .finish()?;

    assert_eq!(
        Value::Object(presentation.as_ref().decoded_claims().unwrap().into_bare_json()),
        expected
    );
    Ok(())
}

#[rstest]
#[case::missing_key(json!(["missing"]), false)]
#[case::missing_index(json!(["arrays", 3]), false)]
#[case::large_index(json!(["arrays", i64::MAX]), false)]
#[case::empty_wildcard(json!(["empty", null]), false)]
#[case::key_type_mismatch_after_match(json!(["rows", null, "city"]), true)]
#[case::index_type_mismatch_after_match(json!(["arrays", null, 0]), true)]
#[case::wildcard_type_mismatch_after_match(json!(["arrays", null, null]), true)]
#[tokio::test]
async fn disclosure_rejects_nonmatching_claim_paths(#[case] path: Value, #[case] type_mismatch: bool) {
    let holder_key = SigningKey::generate();
    let (sd_jwt, _, _) = make_sd_jwt(
        json!({"rows": [{"city": "Utrecht"}, false], "arrays": [[1], false], "empty": []}),
        [],
        holder_key.verifying_key(),
    )
    .await;

    let path = serde_json::from_value(path).unwrap();
    let error = sd_jwt
        .into_verified()
        .into_presentation_builder()
        .disclose(&path)
        .err()
        .unwrap();
    if type_mismatch {
        assert_matches!(error, ClaimError::UnexpectedElement(_, _));
    } else {
        assert_eq!(error, ClaimError::NoMatchingClaim(path.to_vec()));
    }
}

#[test]
fn complex_sd_jwt_vc() {
    let sd_jwt = VerifiedSdJwt::spec_sd_jwt_vc();
    let disclosed = sd_jwt.decoded_claims().unwrap();
    let expected = json!({
        "iss": "https://issuer.example.com",
        "given_name": "Erika",
        "also_known_as": "Schwester Agnes",
        "family_name": "Mustermann",
        "gender": "female",
        "birthdate": "1963-08-12",
        "nationalities": ["DE"],
        "birth_family_name": "Gabler",
        "source_document_type": "id_card",
        "place_of_birth": {
            "locality": "Berlin",
            "country": "DE"
        },
        "address": {
            "postal_code": "51147",
            "street_address": "Heidestraße 17",
            "locality": "Köln",
            "country": "DE"
        },
        "age_equal_or_over": {
            "12": true,
            "14": true,
            "16": true,
            "18": true,
            "21": true,
            "65": false
        }
    });

    assert_eq!(expected, serde_json::to_value(disclosed).unwrap());
}

#[tokio::test]
async fn concealing_property_of_concealable_value_works() {
    let holder_signing_key = SigningKey::generate();
    let (signed_sd_jwt, _, _) = make_sd_jwt(
        json!({
            "parent": {
                "property1": "value1",
                "property2": [1, 2, 3]
            }
        }),
        [
            vec_nonempty![
                ClaimPath::SelectByKey(String::from("parent")),
                ClaimPath::SelectByKey(String::from("property1")),
            ],
            vec_nonempty![
                ClaimPath::SelectByKey(String::from("parent")),
                ClaimPath::SelectByKey(String::from("property2")),
                ClaimPath::SelectByInteger(0),
            ],
            vec_nonempty![ClaimPath::SelectByKey(String::from("parent"))],
        ],
        holder_signing_key.verifying_key(),
    )
    .await;

    let holder_key = SigningKey::generate();
    let verified_sd_jwt = signed_sd_jwt.into_verified();
    disclose_claims(verified_sd_jwt, [])
        .sign(
            KeyBindingJwtBuilder::new(
                String::from("https://example.com"),
                Nonce::from("abcdefghi".to_string()),
            ),
            &holder_key,
            &MockTimeGenerator::default(),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn sd_jwt_without_disclosures_works() {
    let time = MockTimeGenerator::default();
    let holder_signing_key = SigningKey::generate();
    let (signed_sd_jwt, trust_anchors, issuer_keypair) = make_sd_jwt(
        json!({
            "parent": {
                "property1": "value1",
                "property2": [1, 2, 3]
            }
        }),
        [],
        holder_signing_key.verifying_key(),
    )
    .await;

    // Try to serialize & deserialize `sd_jwt`.
    let verified_sd_jwt = signed_sd_jwt
        .to_string()
        .parse::<UnverifiedSdJwt>()
        .unwrap()
        .into_verified_against_trust_anchors(&trust_anchors, ACCEPTED_ISSUER_ALGORITHMS, &time)
        .unwrap();

    assert!(verified_sd_jwt.disclosures().is_empty());

    let disclosed = disclose_claims(verified_sd_jwt, [])
        .sign(
            KeyBindingJwtBuilder::new(
                String::from("https://example.com"),
                Nonce::from("abcdefghi".to_string()),
            ),
            &holder_signing_key,
            &MockTimeGenerator::default(),
        )
        .await
        .unwrap();

    let kb_verification_options = KbVerificationOptions {
        expected_aud: "https://example.com",
        expected_nonce: &Nonce::from("abcdefghi".to_string()),
        iat_leeway: Duration::ZERO,
        iat_acceptance_window: Duration::from_secs(60),
    };

    // Try to serialize & deserialize `with_kb`.
    let with_kb = &disclosed
        .to_string()
        .parse::<UnverifiedSdJwtPresentation>()
        .unwrap()
        .into_verified_against_trust_anchors(
            &trust_anchors,
            ACCEPTED_ISSUER_ALGORITHMS,
            ACCEPTED_KB_ALGORITHMS,
            &kb_verification_options,
            &MockTimeGenerator::default(),
            &RevocationVerifier::new_without_caching(Arc::new(StatusListClientStub::new(issuer_keypair))),
        )
        .await
        .unwrap();

    assert!(with_kb.sd_jwt().disclosures().is_empty());
}

#[tokio::test]
async fn sd_jwt_sd_hash() {
    let holder_signing_key = SigningKey::generate();
    let (signed_sd_jwt, _, _) = make_sd_jwt(
        json!({
            "parent": {
                "property1": "value1",
                "property2": [1, 2, 3]
            }
        }),
        [
            vec_nonempty![
                ClaimPath::SelectByKey(String::from("parent")),
                ClaimPath::SelectByKey(String::from("property1")),
            ],
            vec_nonempty![
                ClaimPath::SelectByKey(String::from("parent")),
                ClaimPath::SelectByKey(String::from("property2")),
                ClaimPath::SelectByInteger(0),
            ],
            vec_nonempty![ClaimPath::SelectByKey(String::from("parent"))],
        ],
        holder_signing_key.verifying_key(),
    )
    .await;

    let signing_key = SigningKey::generate();

    let verified_sd_jwt = signed_sd_jwt.into_verified();
    let signed_presentation = disclose_claims(verified_sd_jwt, [])
        .sign(
            KeyBindingJwtBuilder::new(
                String::from("https://example.com"),
                Nonce::from("abcdefghi".to_string()),
            ),
            &signing_key,
            &MockTimeGenerator::default(),
        )
        .await
        .unwrap();

    let encoded_kb_jwt = signed_presentation.to_string();
    let (issued_sd_jwt, _) = encoded_kb_jwt.rsplit_once("~").unwrap();

    let actual_sd_hash = signed_presentation
        .key_binding_jwt()
        .to_owned()
        .into_verified()
        .payload()
        .sd_hash
        .clone();

    let expected_sd_hash = Sha256Hasher.encoded_digest(&format!("{issued_sd_jwt}~"));
    assert_eq!(*actual_sd_hash, expected_sd_hash);
}

#[tokio::test]
async fn test_presentation() -> Result<(), ClaimError> {
    let holder_key = SigningKey::generate();

    let claims = SdJwtVcClaims::example_from_json(
        holder_key.verifying_key(),
        json!({
            "given_name": "John",
            "family_name": "Doe",
            "email": "johndoe@example.com",
            "phone_number": "+1-202-555-0101",
            "phone_number_verified": true,
            "address": {
                "street_address": "123 Main St",
                "locality": "Anytown",
                "region": "Anystate",
                "country": "US"
            },
            "birthdate": "1940-01-01",
            "nationalities": [
                "US",
                "DE"
            ]
        }),
        &MockTimeGenerator::default(),
    );

    let ca = Ca::generate_issuer_mock_ca().unwrap();
    let issuer_keypair = ca.generate_issuer_mock().unwrap();

    println!(
        "issuer_privkey pubkey: {0}",
        serde_json::to_string_pretty(&jwk_from_public_key(issuer_keypair.certificate().public_key()).unwrap()).unwrap()
    );
    println!(
        "holder_key pubkey: {0}",
        serde_json::to_string_pretty(&jwk_from_public_key(&PublicKeyRef::from(holder_key.verifying_key())).unwrap())
            .unwrap()
    );

    // issuer signs SD-JWT
    let signed_sd_jwt = SdJwtBuilder::new(claims)
        .make_concealable(vec_nonempty![ClaimPath::SelectByKey(String::from("email"))])
        .unwrap()
        .make_concealable(vec_nonempty![ClaimPath::SelectByKey(String::from("phone_number"))])
        .unwrap()
        .make_concealable(vec_nonempty![
            ClaimPath::SelectByKey(String::from("address")),
            ClaimPath::SelectByKey(String::from("street_address")),
        ])
        .unwrap()
        .make_concealable(vec_nonempty![ClaimPath::SelectByKey(String::from("address"))])
        .unwrap()
        .make_concealable(vec_nonempty![
            ClaimPath::SelectByKey(String::from("nationalities")),
            ClaimPath::SelectByInteger(0),
        ])
        .unwrap()
        .add_decoys(&[ClaimPath::SelectByKey(String::from("nationalities"))], 1)
        .unwrap()
        .add_decoys(&[], 2)
        .unwrap()
        .finish(&issuer_keypair)
        .await
        .unwrap();

    let verified_sd_jwt = signed_sd_jwt.into_verified();
    assert_eq!(
        verified_sd_jwt.issuer_certificate_chain(),
        &vec_nonempty![issuer_keypair.certificate().to_owned()]
    );

    // The holder can withhold from a verifier any concealable claim by calling `conceal`.
    let signed_presentation = verified_sd_jwt
        .into_presentation_builder()
        .disclose(&SdJwtClaimsPathPointer::from_keys(&["email"]))?
        .disclose(&SdJwtClaimsPathPointer::from_keys(&["address", "street_address"]))?
        .finish()?
        .sign(
            KeyBindingJwtBuilder::new(
                String::from("https://example.com"),
                Nonce::from("abcdefghi".to_string()),
            ),
            &holder_key,
            &MockTimeGenerator::default(),
        )
        .await
        .unwrap();

    let kb_verification_options = KbVerificationOptions {
        expected_aud: "https://example.com",
        expected_nonce: &Nonce::from("abcdefghi".to_string()),
        iat_leeway: Duration::ZERO,
        iat_acceptance_window: Duration::from_secs(60),
    };

    let parsed_presentation = signed_presentation
        .to_string()
        .parse::<UnverifiedSdJwtPresentation>()
        .unwrap()
        .into_verified_against_trust_anchors(
            &ca.to_trust_anchors(),
            ACCEPTED_ISSUER_ALGORITHMS,
            ACCEPTED_KB_ALGORITHMS,
            &kb_verification_options,
            &MockTimeGenerator::default(),
            &RevocationVerifier::new_without_caching(Arc::new(StatusListClientStub::new(issuer_keypair))),
        )
        .await
        .unwrap();

    let disclosed_paths = parsed_presentation
        .sd_jwt()
        .disclosures()
        .values()
        .map(|v| match &v.content {
            DisclosureContent::ObjectProperty(_, name, _) => name.as_str(),
            _ => panic!("unexpected disclosure content"),
        })
        .collect::<HashSet<_>>();

    assert_eq!(HashSet::from(["email", "address", "street_address"]), disclosed_paths);
    Ok(())
}

#[test]
fn test_wscd_presentation() {
    let time = MockTimeGenerator::default();

    let holder_key = MockRemoteEcdsaKey::new_random("holder_key".to_string());
    let claims = SdJwtVcClaims::example_from_json(
        holder_key.verifying_key(),
        json!({
            "given_name": "John",
            "family_name": "Doe",
        }),
        &time,
    );

    let ca = Ca::generate_mock();
    let issuer_key_pair = ca.generate_issuer_mock().unwrap();

    let wscd = DisclosureMockRemoteWscd::new(vec![holder_key]);

    // Create a SD-JWT, signed by the issuer.
    let signed_sd_jwt = SdJwtBuilder::new(claims)
        .make_concealable(vec_nonempty![ClaimPath::SelectByKey(String::from("given_name"))])
        .unwrap()
        .make_concealable(vec_nonempty![ClaimPath::SelectByKey(String::from("family_name"))])
        .unwrap()
        .finish(&issuer_key_pair)
        .now_or_never()
        .unwrap()
        .expect("signing SD-JWT should succeed");

    let verified_sd_jwt = signed_sd_jwt.into_verified();
    let unsigned_presentation =
        disclose_claims(verified_sd_jwt, [&SdJwtClaimsPathPointer::from_keys(&["family_name"])]);

    let sd_jwt_presentations = UnsignedSdJwtPresentation::sign_multiple(
        vec_nonempty![(unsigned_presentation, "holder_key")],
        KeyBindingJwtBuilder::new(
            String::from("https://example.com"),
            Nonce::from("abcdefghi".to_string()),
        ),
        &wscd,
        &time,
    )
    .now_or_never()
    .unwrap()
    .expect("signing SD-JWT presentation should succeed");

    let signed_presentation = sd_jwt_presentations.into_iter().exactly_one().unwrap();
    let unverified_sd_jwt_presentation = signed_presentation.into_unverified();

    let kb_verification_options = KbVerificationOptions {
        expected_aud: "https://example.com",
        expected_nonce: &Nonce::from("abcdefghi".to_string()),
        iat_leeway: Duration::ZERO,
        iat_acceptance_window: Duration::from_secs(10 * 60),
    };

    let verified_sd_jwt_presentation = unverified_sd_jwt_presentation
        .into_verified_against_trust_anchors(
            &ca.to_trust_anchors(),
            ACCEPTED_ISSUER_ALGORITHMS,
            ACCEPTED_KB_ALGORITHMS,
            &kb_verification_options,
            &MockTimeGenerator::default(),
            &RevocationVerifier::new_without_caching(Arc::new(StatusListClientStub::new(issuer_key_pair))),
        )
        .now_or_never()
        .unwrap()
        .expect("validating SD-JWT presentation should succeed");

    let disclosed_object = serde_json::to_value(verified_sd_jwt_presentation.sd_jwt().decoded_claims().unwrap())
        .unwrap()
        .as_object()
        .unwrap()
        .to_owned();
    assert_eq!(
        disclosed_object.get("family_name").and_then(|val| val.as_str()),
        Some("Doe")
    );
    assert!(!disclosed_object.contains_key("given_name"));
}

use attestation_types::claim_path::ClaimPath;
use attestation_types::claim_path::SdJwtClaimsPathPointer;
use crypto::server_keys::KeyPair;
use futures::FutureExt;
use jwt::Algorithm;
use utils::vec_at_least::VecNonEmpty;

use crate::builder::SdJwtBuilder;
use crate::builder::SignedSdJwt;
use crate::disclosure::Disclosure;
use crate::disclosure::DisclosureContent;
use crate::hasher::Hasher;
use crate::sd_alg::SdAlg;
use crate::sd_jwt::SdJwtVcClaims;
use crate::sd_jwt::UnsignedSdJwtPresentation;
use crate::sd_jwt::VerifiedSdJwt;

/// The issuer algorithms that tests accept for the issuer-signed JWT of an SD-JWT.
pub const ACCEPTED_ISSUER_ALGORITHMS: &[Algorithm] = &[Algorithm::ES256, Algorithm::ES384];

/// The algorithms that tests accept for a KB-JWT.
pub const ACCEPTED_KB_ALGORITHMS: &[Algorithm] = &[Algorithm::ES256];

pub const DIGESTS_KEY: &str = "_sd";
pub const ARRAY_DIGEST_KEY: &str = "...";

pub fn prepare_disclosure(content: DisclosureContent) -> (String, Disclosure) {
    let disclosure = Disclosure::try_new(content).unwrap();
    let hasher = SdAlg::Sha256.hasher().unwrap();
    let digest = hasher.encoded_digest(disclosure.encoded());
    (digest, disclosure)
}

pub fn object_disclosure(key: &'static str, value: serde_json::Value) -> (String, Disclosure) {
    prepare_disclosure(DisclosureContent::ObjectProperty(
        crypto::utils::random_string(16),
        key.parse().unwrap(),
        serde_json::from_value(value).unwrap(),
    ))
}

pub fn array_disclosure(value: serde_json::Value) -> (String, Disclosure) {
    prepare_disclosure(DisclosureContent::ArrayElement(
        crypto::utils::random_string(16),
        serde_json::from_value(value).unwrap(),
    ))
}

pub fn conceal_and_sign(
    issuer_keypair: &KeyPair,
    input: SdJwtVcClaims,
    claims_to_conceal: Vec<VecNonEmpty<ClaimPath>>,
) -> SignedSdJwt {
    claims_to_conceal
        .into_iter()
        .fold(SdJwtBuilder::new(input), |builder, claim_to_conceal| {
            builder.make_concealable(claim_to_conceal).unwrap()
        })
        .finish(issuer_keypair)
        .now_or_never()
        .unwrap()
        .unwrap()
}

pub fn disclose_claims<'a>(
    verified_sd_jwt: VerifiedSdJwt,
    claim_paths: impl IntoIterator<Item = &'a SdJwtClaimsPathPointer>,
) -> UnsignedSdJwtPresentation {
    claim_paths
        .into_iter()
        .try_fold(verified_sd_jwt.into_presentation_builder(), |builder, claim_path| {
            builder.disclose(claim_path)
        })
        .and_then(|builder| builder.finish())
        .expect("fixture claim paths should produce a valid SD-JWT presentation")
}

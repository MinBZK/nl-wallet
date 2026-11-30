use crate::models::attestation::AttestationPresentation;
use crate::models::organization::Organization;

pub enum IssuanceStartResult {
    AuthorizationUrl(String),
    Previews(Vec<AttestationPresentation>),
    NoPreviews { issuer: Organization },
}

impl From<wallet::IssuanceStartResult> for IssuanceStartResult {
    fn from(source: wallet::IssuanceStartResult) -> IssuanceStartResult {
        use wallet::IssuanceStartResult::*;
        match source {
            AuthorizationUrl(url) => IssuanceStartResult::AuthorizationUrl(url.into()),
            Authorized { issuer } => IssuanceStartResult::NoPreviews {
                issuer: (*issuer).into(),
            },
        }
    }
}

pub struct IssuanceContinueResult {
    pub issuer: Organization,
}

impl From<wallet::IssuanceContinueResult> for IssuanceContinueResult {
    fn from(source: wallet::IssuanceContinueResult) -> IssuanceContinueResult {
        IssuanceContinueResult {
            issuer: source.issuer.into(),
        }
    }
}

pub enum DisclosureBasedIssuanceResult {
    NoIssuableAttestations,
    Previews(Vec<AttestationPresentation>),
    IssuedForReview(Vec<AttestationPresentation>),
}

impl From<wallet::DisclosureBasedIssuanceResult> for DisclosureBasedIssuanceResult {
    fn from(value: wallet::DisclosureBasedIssuanceResult) -> Self {
        match value {
            wallet::DisclosureBasedIssuanceResult::NoIssuableAttestations => {
                DisclosureBasedIssuanceResult::NoIssuableAttestations
            }
            wallet::DisclosureBasedIssuanceResult::IssuedForReview(attestations) => {
                DisclosureBasedIssuanceResult::IssuedForReview(
                    attestations.into_iter().map(AttestationPresentation::from).collect(),
                )
            }
        }
    }
}

use std::num::NonZeroU8;

use crate::models::attestation::AttestationPresentation;
use crate::models::organization::Organization;

pub enum TransactionCodeInputMode {
    Numeric,
    Text,
}

impl From<wallet::openid4vc::TransactionCodeInputMode> for TransactionCodeInputMode {
    fn from(value: wallet::openid4vc::TransactionCodeInputMode) -> Self {
        use wallet::openid4vc::TransactionCodeInputMode::*;
        match value {
            Numeric => Self::Numeric,
            Text => Self::Text,
        }
    }
}

pub enum IssuanceStartResult {
    AuthorizationUrl(String),
    TransactionCode {
        issuer: Organization,
        input_mode: TransactionCodeInputMode,
        /// A length hint for the Transaction Code to be entered. The UI should interpret this length as the number
        /// of Unicode grapheme clusters, as this matches what the user visually interprets as a single character.
        length: Option<u8>,
        description: Option<String>,
    },
    Authorized {
        issuer: Organization,
    },
}

impl From<wallet::IssuanceStartResult> for IssuanceStartResult {
    fn from(source: wallet::IssuanceStartResult) -> IssuanceStartResult {
        use wallet::IssuanceStartResult::*;
        match source {
            AuthorizationUrl(url) => IssuanceStartResult::AuthorizationUrl(url.into()),
            TransactionCode { issuer, hints } => IssuanceStartResult::TransactionCode {
                issuer: (*issuer).into(),
                input_mode: hints.input_mode.into(),
                length: hints.length.map(NonZeroU8::get),
                description: hints.description,
            },
            Authorized { issuer } => IssuanceStartResult::Authorized {
                issuer: (*issuer).into(),
            },
        }
    }
}

pub enum DisclosureBasedIssuanceResult {
    NoIssuableAttestations,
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

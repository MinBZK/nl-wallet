use ciborium::tag::Captured;
use ciborium::tag::Required;
use coset::CoseMac0;
use coset::CoseSign1;
use coset::iana;
use error_category::ErrorCategory;
use serde::Deserialize;
use serde::Deserializer;
use serde::Serialize;
use serde::de;

use crate::HeaderWithAlg;
use crate::UnverifiedCose;
use crate::header::NoHeader;

const CWT_TAG: u64 = iana::CborTag::Cwt as u64;

#[derive(Debug, PartialEq, Eq, thiserror::Error, ErrorCategory)]
#[category(critical)]
pub enum CwtTagError {
    #[error("unexpected CBOR tag: {0}")]
    UnexpectedTag(u64),
    #[error("CWT tag must be followed by CBOR tag {0}")]
    MissingCoseTag(u64),
}

/// The forms in which a CWT can be received: untagged, tagged as COSE message, or tagged as CWT around a tagged
/// COSE message. Serializing writes the form that was received.
///
/// <https://www.rfc-editor.org/rfc/rfc8392.html#section-7.2>
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum CwtTagged<V, const COSE_TAG: u64> {
    Untagged(V),
    Cose(Required<V, COSE_TAG>),
    Cwt(Required<Required<V, COSE_TAG>, CWT_TAG>),
}

/// A CWT that is signed by a single signer.
pub type CwtSign1<T, P = HeaderWithAlg, U = NoHeader> =
    CwtTagged<UnverifiedCose<CoseSign1, T, P, U>, { iana::CborTag::CoseSign1 as u64 }>;

/// A CWT that is authenticated with a MAC.
pub type CwtMac0<T, P = HeaderWithAlg, U = NoHeader> =
    CwtTagged<UnverifiedCose<CoseMac0, T, P, U>, { iana::CborTag::CoseMac0 as u64 }>;

impl<V, const COSE_TAG: u64> CwtTagged<V, COSE_TAG> {
    pub fn message(&self) -> &V {
        match self {
            Self::Untagged(message) | Self::Cose(Required(message)) | Self::Cwt(Required(Required(message))) => message,
        }
    }

    /// Build a CWT from a value and the up to two CBOR tags that were found around it.
    pub(crate) fn from_captured(
        Captured(outer_tag, Captured(inner_tag, value)): Captured<Captured<V>>,
    ) -> Result<Self, CwtTagError> {
        match (outer_tag, inner_tag) {
            (None, None) => Ok(Self::Untagged(value)),
            (Some(tag), None) if tag == COSE_TAG => Ok(Self::Cose(Required(value))),
            (Some(CWT_TAG), Some(tag)) if tag == COSE_TAG => Ok(Self::Cwt(Required(Required(value)))),
            (Some(CWT_TAG), _) => Err(CwtTagError::MissingCoseTag(COSE_TAG)),
            // The outer tag is the expected COSE tag, so the inner tag is the one that should not be there.
            (Some(outer), Some(inner)) if outer == COSE_TAG => Err(CwtTagError::UnexpectedTag(inner)),
            (Some(tag), _) | (None, Some(tag)) => Err(CwtTagError::UnexpectedTag(tag)),
        }
    }

    pub(crate) fn try_map<W, E>(self, map: impl FnOnce(V) -> Result<W, E>) -> Result<CwtTagged<W, COSE_TAG>, E> {
        let mapped = match self {
            Self::Untagged(value) => CwtTagged::Untagged(map(value)?),
            Self::Cose(Required(value)) => CwtTagged::Cose(Required(map(value)?)),
            Self::Cwt(Required(Required(value))) => CwtTagged::Cwt(Required(Required(map(value)?))),
        };

        Ok(mapped)
    }
}

impl<'de, V: Deserialize<'de>, const COSE_TAG: u64> Deserialize<'de> for CwtTagged<V, COSE_TAG> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::from_captured(Captured::deserialize(deserializer)?).map_err(de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use ciborium::tag::Required;
    use hex_literal::hex;
    use rstest::rstest;

    use super::CwtTagged;
    use crate::cbor_deserialize;
    use crate::cbor_serialize;

    type Signed = CwtTagged<u8, 18>;
    type Maced = CwtTagged<u8, 17>;

    #[rstest]
    #[case::untagged(&hex!("01"), Signed::Untagged(1))]
    #[case::cose_sign1_tag(&hex!("d2 01"), Signed::Cose(Required(1)))]
    #[case::cwt_tag(&hex!("d83d d2 01"), Signed::Cwt(Required(Required(1))))]
    fn signed_cwt_serializes_to_the_form_it_was_parsed_from(#[case] received: &[u8], #[case] expected: Signed) {
        let parsed: Signed = cbor_deserialize(received).unwrap();

        assert_eq!(parsed, expected);
        assert_eq!(cbor_serialize(&parsed).unwrap(), received);
    }

    #[rstest]
    #[case::untagged(&hex!("01"), Maced::Untagged(1))]
    #[case::cose_mac0_tag(&hex!("d1 01"), Maced::Cose(Required(1)))]
    #[case::cwt_tag(&hex!("d83d d1 01"), Maced::Cwt(Required(Required(1))))]
    fn maced_cwt_serializes_to_the_form_it_was_parsed_from(#[case] received: &[u8], #[case] expected: Maced) {
        let parsed: Maced = cbor_deserialize(received).unwrap();

        assert_eq!(parsed, expected);
        assert_eq!(cbor_serialize(&parsed).unwrap(), received);
    }

    /// RFC 8392, section 6: "If present, the CWT tag MUST prefix a tagged object using one of the COSE CBOR tags."
    #[rstest]
    #[case::cwt_tag_without_cose_tag(&hex!("d83d 01"))]
    #[case::cwt_tag_around_cose_mac0_tag(&hex!("d83d d1 01"))]
    #[case::cose_mac0_tag(&hex!("d1 01"))]
    #[case::cose_sign1_tag_twice(&hex!("d2 d2 01"))]
    fn signed_cwt_with_other_tags_is_rejected(#[case] received: &[u8]) {
        cbor_deserialize::<Signed>(received).unwrap_err();
    }

    #[rstest]
    #[case::cwt_tag_around_cose_sign1_tag(&hex!("d83d d2 01"))]
    #[case::cose_sign1_tag(&hex!("d2 01"))]
    fn maced_cwt_with_a_signed_tag_is_rejected(#[case] received: &[u8]) {
        cbor_deserialize::<Maced>(received).unwrap_err();
    }
}

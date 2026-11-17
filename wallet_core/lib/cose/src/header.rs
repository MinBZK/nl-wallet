use coset::Header;

/// The error of converting the protected or the unprotected header of a COSE message to the header type of its profile.
#[derive(Debug, thiserror::Error)]
pub enum CoseHeaderError<P, U> {
    #[error("invalid protected header: {0}")]
    Protected(#[source] P),

    #[error("invalid unprotected header: {0}")]
    Unprotected(#[source] U),
}

/// A COSE header of which no parameters are read, besides the algorithm in the protected header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoHeader;

impl From<Header> for NoHeader {
    fn from(_header: Header) -> Self {
        Self
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;

    use ciborium::value::Value;
    use coset::CoseSign1;
    use coset::CoseSign1Builder;
    use coset::Label;

    use super::*;
    use crate::message::UnverifiedCose;

    const TOY_HEADER_LABEL: i64 = 99;

    #[derive(Debug, PartialEq, Eq)]
    struct ToyHeader {
        toy: String,
    }

    #[derive(Debug, thiserror::Error)]
    #[error("missing toy header parameter")]
    struct MissingToyError;

    impl TryFrom<Header> for ToyHeader {
        type Error = MissingToyError;

        fn try_from(header: Header) -> Result<Self, Self::Error> {
            header
                .rest
                .iter()
                .find(|(label, _)| label == &Label::Int(TOY_HEADER_LABEL))
                .and_then(|(_, value)| value.as_text())
                .map(|toy| Self { toy: toy.to_owned() })
                .ok_or(MissingToyError)
        }
    }

    impl From<ToyHeader> for Header {
        fn from(value: ToyHeader) -> Self {
            Header {
                rest: vec![(Label::Int(TOY_HEADER_LABEL), Value::Text(value.toy))],
                ..Default::default()
            }
        }
    }

    fn toy_header(toy: &str) -> Header {
        ToyHeader { toy: toy.to_owned() }.into()
    }

    fn cose_with_headers(protected: Header, unprotected: Header) -> CoseSign1 {
        CoseSign1Builder::new()
            .protected(protected)
            .unprotected(unprotected)
            .build()
    }

    #[test]
    fn headers_are_parsed_together_with_the_message() {
        let cose = cose_with_headers(toy_header("protected"), toy_header("unprotected"));

        let cose = UnverifiedCose::<_, (), ToyHeader, ToyHeader>::try_new(cose).unwrap();
        assert_eq!(cose.dangerous_protected_header().toy, "protected");
        assert_eq!(cose.unprotected_header().toy, "unprotected");

        let mut encoded = Vec::new();
        ciborium::ser::into_writer(&cose, &mut encoded).unwrap();
        let decoded: UnverifiedCose<CoseSign1, (), ToyHeader, ToyHeader> =
            ciborium::de::from_reader(encoded.as_slice()).unwrap();
        assert_eq!(decoded.dangerous_protected_header(), cose.dangerous_protected_header());
        assert_eq!(decoded.unprotected_header(), cose.unprotected_header());
    }

    #[test]
    fn each_header_is_parsed_from_its_own_bucket() {
        let only_unprotected = cose_with_headers(Header::default(), toy_header("toy"));
        assert_matches!(
            UnverifiedCose::<_, (), ToyHeader>::try_new(only_unprotected.clone()),
            Err(CoseHeaderError::Protected(MissingToyError))
        );
        UnverifiedCose::<_, (), NoHeader, ToyHeader>::try_new(only_unprotected).unwrap();

        let only_protected = cose_with_headers(toy_header("toy"), Header::default());
        assert_matches!(
            UnverifiedCose::<_, (), NoHeader, ToyHeader>::try_new(only_protected.clone()),
            Err(CoseHeaderError::Unprotected(MissingToyError))
        );
        UnverifiedCose::<_, (), ToyHeader>::try_new(only_protected).unwrap();
    }

    #[test]
    fn message_with_invalid_header_is_rejected_when_deserializing() {
        let cose = cose_with_headers(Header::default(), Header::default());

        let mut encoded = Vec::new();
        ciborium::ser::into_writer(&UnverifiedCose::<_, ()>::try_new(cose).unwrap(), &mut encoded).unwrap();
        let error =
            ciborium::de::from_reader::<UnverifiedCose<CoseSign1, (), ToyHeader>, _>(encoded.as_slice()).unwrap_err();
        assert!(
            error.to_string().contains("missing toy header parameter"),
            "deserialization should fail on the header, but failed with: {error}"
        );
    }
}

use std::collections::BTreeSet;
use std::marker::PhantomData;

use ciborium::value::Value;
use coset::Algorithm;
use coset::Header;
use coset::Label;
use coset::iana;
use coset::iana::EnumI64;
use crypto::x509::BorrowingCertificate;
use utils::vec_at_least::VecNonEmpty;

use crate::error::CoseError;
use crate::sign1::COSE_TYP_HEADER_LABEL;
use crate::sign1::COSE_X5CHAIN_HEADER_LABEL;
use crate::sign1::CoseTyp;

/// The error of converting the protected or the unprotected header of a COSE message to the header type of its profile,
/// or of the two headers not being allowed together.
#[derive(Debug, thiserror::Error)]
pub enum CoseHeaderError<P, U> {
    #[error("invalid headers: {0}")]
    Headers(#[source] CoseError),

    #[error("invalid protected header: {0}")]
    Protected(#[source] P),

    #[error("invalid unprotected header: {0}")]
    Unprotected(#[source] U),
}

impl From<CoseHeaderError<CoseError, CoseError>> for CoseError {
    fn from(error: CoseHeaderError<CoseError, CoseError>) -> Self {
        match error {
            CoseHeaderError::Headers(error)
            | CoseHeaderError::Protected(error)
            | CoseHeaderError::Unprotected(error) => error,
        }
    }
}

/// Label 16 is the `typ` header parameter of RFC 9596, which `coset` knows under an older name.
const COSE_TYP_HEADER_PARAMETER: iana::HeaderParameter = iana::HeaderParameter::ObjectContentType;

/// The header parameters that are not allowed in the unprotected header, see [`validate_headers`].
const PROTECTED_ONLY_HEADER_PARAMETERS: [iana::HeaderParameter; 2] =
    [iana::HeaderParameter::Crit, COSE_TYP_HEADER_PARAMETER];

/// The labels of the header parameters that are present in a header.
fn header_parameter_labels(header: &Header) -> impl Iterator<Item = Label> {
    [
        (iana::HeaderParameter::Alg, header.alg.is_some()),
        (iana::HeaderParameter::Crit, !header.crit.is_empty()),
        (iana::HeaderParameter::ContentType, header.content_type.is_some()),
        (iana::HeaderParameter::Kid, !header.key_id.is_empty()),
        (iana::HeaderParameter::Iv, !header.iv.is_empty()),
        (iana::HeaderParameter::PartialIv, !header.partial_iv.is_empty()),
        (
            iana::HeaderParameter::CounterSignature,
            !header.counter_signatures.is_empty(),
        ),
    ]
    .into_iter()
    .filter(|(_, present)| *present)
    .map(|(parameter, _)| Label::Int(parameter.to_i64()))
    .chain(header.rest.iter().map(|(label, _)| label.clone()))
}

/// Check the rules that concern the protected and the unprotected header of a COSE message together, which hold for
/// every header type:
///
/// * RFC 9052, section 3: the same label should not occur in both the protected and the unprotected header.
/// * RFC 9052, section 3.1: `crit` may only be in the protected header.
/// * RFC 9596, section 2: `typ` must not be in the unprotected header.
pub(crate) fn validate_headers(protected: &Header, unprotected: &Header) -> Result<(), CoseError> {
    let protected_only = PROTECTED_ONLY_HEADER_PARAMETERS.map(|parameter| Label::Int(parameter.to_i64()));
    let protected: BTreeSet<_> = header_parameter_labels(protected).collect();

    if let Some(label) = header_parameter_labels(unprotected).find(|label| protected_only.contains(label)) {
        return Err(CoseError::UnprotectedHeaderParameter(label));
    }

    if let Some(label) = header_parameter_labels(unprotected).find(|label| protected.contains(label)) {
        return Err(CoseError::DuplicateHeaderParameter(label));
    }

    Ok(())
}

/// Remove a header parameter from the `crit` header parameter, to be called by the header type that processes it.
pub(crate) fn remove_critical(header: &mut Header, parameter: iana::HeaderParameter) {
    header.crit.retain(|label| label != &parameter.into());
}

/// RFC 9052, section 3.1: a message has to be rejected if `crit` lists a header parameter that is not processed. This
/// is to be called by a header type that has no inner header type, as the header types around it have removed the
/// parameters they process.
fn reject_critical(header: &Header) -> Result<(), CoseError> {
    match header.crit.first() {
        Some(label) => Err(CoseError::UnsupportedCriticalHeader(label.clone())),
        None => Ok(()),
    }
}

/// A COSE header of which no parameters are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoHeader;

impl TryFrom<Header> for NoHeader {
    type Error = CoseError;

    fn try_from(header: Header) -> Result<Self, Self::Error> {
        reject_critical(&header)?;

        Ok(Self)
    }
}

impl From<NoHeader> for Header {
    fn from(_header: NoHeader) -> Self {
        Self::default()
    }
}

/// A COSE header that is not parsed, for a message of which the raw headers are validated separately.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UnparsedHeader;

/// A COSE header with a required `alg` parameter that holds an algorithm from the "COSE Algorithms" registry. Whether
/// the algorithm can be used for a message is determined when that message is verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderWithAlg {
    algorithm: iana::Algorithm,
}

impl HeaderWithAlg {
    pub fn new(algorithm: iana::Algorithm) -> Self {
        Self { algorithm }
    }

    pub fn es256() -> Self {
        Self::new(iana::Algorithm::ES256)
    }

    pub fn algorithm(&self) -> iana::Algorithm {
        self.algorithm
    }
}

impl From<HeaderWithAlg> for Header {
    fn from(value: HeaderWithAlg) -> Self {
        Self {
            alg: Some(Algorithm::Assigned(value.algorithm)),
            ..Default::default()
        }
    }
}

impl TryFrom<Header> for HeaderWithAlg {
    type Error = CoseError;

    fn try_from(mut header: Header) -> Result<Self, Self::Error> {
        remove_critical(&mut header, iana::HeaderParameter::Alg);
        reject_critical(&header)?;

        match header.alg {
            Some(Algorithm::Assigned(algorithm)) => Ok(Self { algorithm }),
            Some(algorithm) => Err(CoseError::UnsupportedAlgorithm(algorithm)),
            None => Err(CoseError::MissingAlgorithm),
        }
    }
}

/// A COSE header with a required `typ` parameter, as defined in RFC 9596, that holds the [`CoseTyp::TYP`] of `T`, next
/// to the parameters of `H`.
#[derive(derive_more::Debug)]
pub struct HeaderWithTyp<T, H = HeaderWithAlg> {
    header: H,
    payload_type: PhantomData<T>,
}

impl<T, H> HeaderWithTyp<T, H> {
    pub fn new(header: H) -> Self {
        Self {
            header,
            payload_type: PhantomData,
        }
    }

    pub fn header(&self) -> &H {
        &self.header
    }
}

impl<T, H: Clone> Clone for HeaderWithTyp<T, H> {
    fn clone(&self) -> Self {
        Self::new(self.header.clone())
    }
}

impl<T, H: PartialEq> PartialEq for HeaderWithTyp<T, H> {
    fn eq(&self, other: &Self) -> bool {
        self.header == other.header
    }
}

impl<T, H: Eq> Eq for HeaderWithTyp<T, H> {}

impl<T: CoseTyp, H: Into<Header>> From<HeaderWithTyp<T, H>> for Header {
    fn from(value: HeaderWithTyp<T, H>) -> Self {
        let mut header: Header = value.header.into();
        header
            .rest
            .push((Label::Int(COSE_TYP_HEADER_LABEL), Value::Text(T::TYP.to_owned())));

        header
    }
}

impl<T, H> TryFrom<Header> for HeaderWithTyp<T, H>
where
    T: CoseTyp,
    H: TryFrom<Header, Error = CoseError>,
{
    type Error = CoseError;

    fn try_from(mut header: Header) -> Result<Self, Self::Error> {
        let typ = header
            .rest
            .iter()
            .position(|(label, _)| label == &Label::Int(COSE_TYP_HEADER_LABEL))
            .map(|index| header.rest.remove(index).1);
        T::is_valid_typ(typ.as_ref())?;
        remove_critical(&mut header, COSE_TYP_HEADER_PARAMETER);

        Ok(Self::new(header.try_into()?))
    }
}

/// A COSE header with a required `x5chain` parameter, as defined in RFC 9360, next to the parameters of `H`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeaderWithX5chain<H = NoHeader> {
    header: H,
    x5chain: VecNonEmpty<BorrowingCertificate>,
}

impl HeaderWithX5chain {
    pub fn new(x5chain: VecNonEmpty<BorrowingCertificate>) -> Self {
        Self {
            header: NoHeader,
            x5chain,
        }
    }
}

impl<H> HeaderWithX5chain<H> {
    pub fn with_header(header: H, x5chain: VecNonEmpty<BorrowingCertificate>) -> Self {
        Self { header, x5chain }
    }

    pub fn header(&self) -> &H {
        &self.header
    }

    pub fn x5chain(&self) -> &VecNonEmpty<BorrowingCertificate> {
        &self.x5chain
    }
}

impl<H: Into<Header>> From<HeaderWithX5chain<H>> for Header {
    fn from(value: HeaderWithX5chain<H>) -> Self {
        let mut header: Header = value.header.into();
        header.rest.push((
            Label::Int(COSE_X5CHAIN_HEADER_LABEL),
            x5chain_into_value(value.x5chain.iter()),
        ));

        header
    }
}

impl<H> TryFrom<Header> for HeaderWithX5chain<H>
where
    H: TryFrom<Header, Error = CoseError>,
{
    type Error = CoseError;

    fn try_from(mut header: Header) -> Result<Self, Self::Error> {
        let index = header
            .rest
            .iter()
            .position(|(label, _)| label == &Label::Int(COSE_X5CHAIN_HEADER_LABEL))
            .ok_or(CoseError::MissingLabel(Label::Int(COSE_X5CHAIN_HEADER_LABEL)))?;
        let (_, value) = header.rest.remove(index);
        let x5chain = x5chain_from_value(value)?;
        remove_critical(&mut header, iana::HeaderParameter::X5Chain);

        let header = header.try_into()?;

        Ok(Self { header, x5chain })
    }
}

/// RFC 9360, section 2: a single certificate is placed in a byte string, multiple certificates in an array of byte
/// strings.
pub(crate) fn x5chain_into_value<'a>(chain: impl ExactSizeIterator<Item = &'a BorrowingCertificate>) -> Value {
    let mut certificates = chain.map(|certificate| Value::Bytes(certificate.to_vec()));

    match (certificates.len(), certificates.next()) {
        (1, Some(certificate)) => certificate,
        (_, first) => Value::Array(first.into_iter().chain(certificates).collect()),
    }
}

pub(crate) fn x5chain_from_value(value: Value) -> Result<VecNonEmpty<BorrowingCertificate>, CoseError> {
    let certificates = match value {
        Value::Bytes(bytes) => vec![bytes],
        Value::Array(items) => items
            .into_iter()
            .map(|item| {
                item.into_bytes()
                    .map_err(|_| CoseError::CertificateUnexpectedHeaderType)
            })
            .collect::<Result<_, _>>()?,
        _ => return Err(CoseError::CertificateUnexpectedHeaderType),
    };

    certificates
        .into_iter()
        .map(|bytes| BorrowingCertificate::from_der(bytes).map_err(CoseError::CertificateParse))
        .collect::<Result<Vec<_>, _>>()?
        .try_into()
        .map_err(|_| CoseError::EmptyCertificateChain)
}

#[cfg(test)]
mod tests {
    use std::assert_matches;

    use coset::CoseSign1;
    use coset::CoseSign1Builder;
    use crypto::server_keys::generate::Ca;
    use rstest::rstest;
    use utils::vec_nonempty;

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
        let cose = cose_with_headers(HeaderWithAlg::es256().into(), toy_header("unprotected"));

        let cose = UnverifiedCose::<_, (), HeaderWithAlg, ToyHeader>::try_new(cose).unwrap();
        assert_eq!(cose.dangerous_protected_header().algorithm(), iana::Algorithm::ES256);
        assert_eq!(cose.unprotected_header().toy, "unprotected");

        let mut encoded = Vec::new();
        ciborium::ser::into_writer(&cose, &mut encoded).unwrap();
        let decoded: UnverifiedCose<CoseSign1, (), HeaderWithAlg, ToyHeader> =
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

    /// RFC 9052, section 3.1: `crit` has to be in the protected header. RFC 9596, section 2: `typ` must not be in the
    /// unprotected header.
    #[rstest]
    #[case::crit(
        Header { crit: vec![iana::HeaderParameter::Alg.into()], ..toy_header("toy") },
        iana::HeaderParameter::Crit.to_i64(),
    )]
    #[case::typ(
        Header {
            rest: vec![
                (Label::Int(TOY_HEADER_LABEL), Value::Text("toy".to_owned())),
                (Label::Int(COSE_TYP_HEADER_LABEL), Value::Text("application/toy+cwt".to_owned())),
            ],
            ..Default::default()
        },
        COSE_TYP_HEADER_LABEL,
    )]
    fn message_with_protected_only_parameter_in_unprotected_header_is_rejected(
        #[case] unprotected: Header,
        #[case] label: i64,
    ) {
        let cose = cose_with_headers(HeaderWithAlg::es256().into(), unprotected);

        assert_matches!(
            UnverifiedCose::<_, (), HeaderWithAlg, ToyHeader>::try_new(cose),
            Err(CoseHeaderError::Headers(CoseError::UnprotectedHeaderParameter(rejected))) if rejected == Label::Int(label)
        );
    }

    /// RFC 9052, section 3: the same label should not occur in both the protected and the unprotected header.
    #[rstest]
    #[case::alg(
        Header { alg: Some(Algorithm::Assigned(iana::Algorithm::ES256)), ..Default::default() },
        Label::Int(iana::HeaderParameter::Alg.to_i64()),
    )]
    #[case::kid(
        Header { key_id: b"kid".to_vec(), ..Default::default() },
        Label::Int(iana::HeaderParameter::Kid.to_i64()),
    )]
    #[case::integer_label(
        Header { rest: vec![(Label::Int(98), Value::Bool(true))], ..Default::default() },
        Label::Int(98),
    )]
    #[case::text_label(
        Header { rest: vec![(Label::Text("extra".to_owned()), Value::Bool(true))], ..Default::default() },
        Label::Text("extra".to_owned()),
    )]
    fn message_with_parameter_in_both_headers_is_rejected(#[case] duplicate: Header, #[case] label: Label) {
        let merge = |mut header: Header| {
            header.alg = header.alg.or(duplicate.alg.clone());
            header.key_id = duplicate.key_id.clone();
            header.rest.extend(duplicate.rest.clone());
            header
        };
        let cose = cose_with_headers(merge(HeaderWithAlg::es256().into()), merge(toy_header("toy")));

        assert_matches!(
            UnverifiedCose::<_, (), HeaderWithAlg, ToyHeader>::try_new(cose),
            Err(CoseHeaderError::Headers(CoseError::DuplicateHeaderParameter(rejected))) if rejected == label
        );
    }

    #[test]
    fn message_with_invalid_header_is_rejected_when_deserializing() {
        let cose = cose_with_headers(Header::default(), Header::default());

        let mut encoded = Vec::new();
        ciborium::ser::into_writer(&UnverifiedCose::<_, (), NoHeader>::try_new(cose).unwrap(), &mut encoded).unwrap();
        let error =
            ciborium::de::from_reader::<UnverifiedCose<CoseSign1, (), ToyHeader>, _>(encoded.as_slice()).unwrap_err();
        assert!(
            error.to_string().contains("missing toy header parameter"),
            "deserialization should fail on the header, but failed with: {error}"
        );
    }

    #[test]
    fn x5chain_survives_round_trip_through_header() {
        let ca = Ca::generate_mock();
        let key_pair = ca.generate_issuer_mock().unwrap();
        let x5chain = vec_nonempty![key_pair.certificate().clone(), ca.as_borrowing_certificate().unwrap()];

        let header = Header::from(HeaderWithX5chain::new(x5chain.clone()));
        let parsed = HeaderWithX5chain::<NoHeader>::try_from(header).unwrap();

        assert_eq!(parsed.x5chain(), &x5chain);
    }

    /// RFC 9360, section 2: a single certificate is placed in a byte string, multiple certificates in an array of byte
    /// strings.
    #[test]
    fn x5chain_is_encoded_as_byte_string_or_array() {
        let ca = Ca::generate_mock();
        let certificate = ca.generate_issuer_mock().unwrap().certificate().clone();
        let ca_certificate = ca.as_borrowing_certificate().unwrap();

        let single = Header::from(HeaderWithX5chain::new(vec_nonempty![certificate.clone()]));
        assert_eq!(
            single.rest,
            [(
                Label::Int(COSE_X5CHAIN_HEADER_LABEL),
                Value::Bytes(certificate.to_vec())
            )]
        );

        let multiple = Header::from(HeaderWithX5chain::new(vec_nonempty![
            certificate.clone(),
            ca_certificate.clone()
        ]));
        assert_eq!(
            multiple.rest,
            [(
                Label::Int(COSE_X5CHAIN_HEADER_LABEL),
                Value::Array(vec![
                    Value::Bytes(certificate.to_vec()),
                    Value::Bytes(ca_certificate.to_vec())
                ])
            )]
        );
    }

    #[test]
    fn header_without_x5chain_is_rejected() {
        assert_matches!(
            HeaderWithX5chain::<NoHeader>::try_from(Header::default()),
            Err(CoseError::MissingLabel(Label::Int(COSE_X5CHAIN_HEADER_LABEL)))
        );
    }

    #[rstest]
    #[case::empty_array(Value::Array(vec![]), |error: &CoseError| matches!(error, CoseError::EmptyCertificateChain))]
    #[case::not_bytes(
        Value::Text("certificate".to_owned()),
        |error: &CoseError| matches!(error, CoseError::CertificateUnexpectedHeaderType)
    )]
    #[case::array_without_bytes(
        Value::Array(vec![Value::Text("certificate".to_owned())]),
        |error: &CoseError| matches!(error, CoseError::CertificateUnexpectedHeaderType)
    )]
    #[case::not_a_certificate(
        Value::Bytes(b"certificate".to_vec()),
        |error: &CoseError| matches!(error, CoseError::CertificateParse(_))
    )]
    fn header_with_malformed_x5chain_is_rejected(#[case] x5chain: Value, #[case] is_expected: fn(&CoseError) -> bool) {
        let header = Header {
            rest: vec![(Label::Int(COSE_X5CHAIN_HEADER_LABEL), x5chain)],
            ..Default::default()
        };

        let error = HeaderWithX5chain::<NoHeader>::try_from(header).unwrap_err();

        assert!(is_expected(&error), "unexpected error: {error}");
    }

    const TOY_TYP: &str = "application/toy+cwt";

    #[derive(Debug, PartialEq, Eq)]
    struct ToyPayload;

    impl CoseTyp for ToyPayload {
        const TYP: &'static str = TOY_TYP;
    }

    fn header_with_typ(typ: Value) -> Header {
        Header {
            alg: Some(Algorithm::Assigned(iana::Algorithm::ES256)),
            rest: vec![(Label::Int(COSE_TYP_HEADER_LABEL), typ)],
            ..Default::default()
        }
    }

    fn toy_typ_header() -> HeaderWithTyp<ToyPayload> {
        HeaderWithTyp::new(HeaderWithAlg::es256())
    }

    /// RFC 9596, section 2: the `typ` header parameter has label 16 and holds a media type as text.
    #[test]
    fn typ_of_the_payload_type_is_encoded_in_header() {
        let header = Header::from(toy_typ_header());

        assert_eq!(header, header_with_typ(Value::Text(TOY_TYP.to_owned())));
    }

    #[rstest]
    #[case::exact(TOY_TYP)]
    #[case::other_case("Application/Toy+CWT")]
    fn header_with_typ_of_the_payload_type_is_accepted(#[case] typ: &str) {
        let parsed = HeaderWithTyp::<ToyPayload>::try_from(header_with_typ(Value::Text(typ.to_owned()))).unwrap();

        assert_eq!(parsed, toy_typ_header());
        assert_eq!(parsed.header().algorithm(), iana::Algorithm::ES256);
    }

    #[test]
    fn header_with_typ_without_alg_of_inner_header_is_rejected() {
        let header = Header {
            alg: None,
            ..header_with_typ(Value::Text(TOY_TYP.to_owned()))
        };

        assert_matches!(
            HeaderWithTyp::<ToyPayload>::try_from(header),
            Err(CoseError::MissingAlgorithm)
        );
    }

    #[test]
    fn header_without_typ_is_rejected() {
        assert_matches!(
            HeaderWithTyp::<ToyPayload>::try_from(Header::default()),
            Err(CoseError::UnexpectedTyp(TOY_TYP, None))
        );
    }

    #[rstest]
    #[case::other_typ(Value::Text("application/other+cwt".to_owned()))]
    #[case::not_text(Value::Integer(1.into()))]
    fn header_with_unexpected_typ_is_rejected(#[case] typ: Value) {
        let error = HeaderWithTyp::<ToyPayload>::try_from(header_with_typ(typ.clone())).unwrap_err();

        assert_matches!(error, CoseError::UnexpectedTyp(TOY_TYP, Some(found)) if *found == typ);
    }

    #[test]
    fn x5chain_and_typ_survive_round_trip_through_header() {
        let ca = Ca::generate_mock();
        let x5chain = vec_nonempty![ca.generate_issuer_mock().unwrap().certificate().clone()];
        let typed = HeaderWithX5chain::with_header(toy_typ_header(), x5chain.clone());

        let header = Header::from(typed.clone());
        assert_eq!(header.rest.len(), 2);
        let parsed = HeaderWithX5chain::<HeaderWithTyp<ToyPayload>>::try_from(header).unwrap();

        assert_eq!(parsed, typed);
        assert_eq!(parsed.x5chain(), &x5chain);
    }

    #[test]
    fn x5chain_header_without_typ_of_inner_header_is_rejected() {
        let ca = Ca::generate_mock();
        let x5chain = vec_nonempty![ca.generate_issuer_mock().unwrap().certificate().clone()];
        let header = Header::from(HeaderWithX5chain::new(x5chain));

        assert_matches!(
            HeaderWithX5chain::<HeaderWithTyp<ToyPayload>>::try_from(header),
            Err(CoseError::UnexpectedTyp(TOY_TYP, None))
        );
    }

    #[test]
    fn alg_survives_round_trip_through_header() {
        let header = Header::from(HeaderWithAlg::new(iana::Algorithm::ES256));
        assert_eq!(header.alg, Some(Algorithm::Assigned(iana::Algorithm::ES256)));

        let parsed = HeaderWithAlg::try_from(header).unwrap();
        assert_eq!(parsed.algorithm(), iana::Algorithm::ES256);
    }

    #[test]
    fn header_without_alg_is_rejected() {
        assert_matches!(
            HeaderWithAlg::try_from(Header::default()),
            Err(CoseError::MissingAlgorithm)
        );
    }

    /// RFC 9052, section 3.1: `alg` is either an integer or a text string from the "COSE Algorithms" registry.
    #[rstest]
    #[case::text(Algorithm::Text("ES256".to_owned()))]
    #[case::private_use(Algorithm::PrivateUse(-70000))]
    fn header_with_alg_that_is_not_registered_is_rejected(#[case] algorithm: Algorithm) {
        let header = Header {
            alg: Some(algorithm.clone()),
            ..Default::default()
        };

        assert_matches!(
            HeaderWithAlg::try_from(header),
            Err(CoseError::UnsupportedAlgorithm(rejected)) if rejected == algorithm
        );
    }

    fn with_critical(mut header: Header, critical: &[iana::HeaderParameter]) -> Header {
        header.crit = critical.iter().copied().map(Into::into).collect();
        header
    }

    fn mock_x5chain_header<H>(inner: H) -> Header
    where
        H: Into<Header>,
    {
        let certificate = Ca::generate_mock()
            .generate_issuer_mock()
            .unwrap()
            .certificate()
            .clone();

        HeaderWithX5chain::with_header(inner, vec_nonempty![certificate]).into()
    }

    fn parse<H>(header: Header) -> Result<(), CoseError>
    where
        H: TryFrom<Header, Error = CoseError>,
    {
        H::try_from(header).map(|_| ())
    }

    const TYP: iana::HeaderParameter = COSE_TYP_HEADER_PARAMETER;

    /// RFC 9052, section 3.1: the parameters listed in `crit` have to be processed, which each header type does for
    /// its own parameter.
    #[rstest]
    #[case::none(Header::default(), &[], parse::<NoHeader>)]
    #[case::alg(HeaderWithAlg::es256().into(), &[iana::HeaderParameter::Alg], parse::<HeaderWithAlg>)]
    #[case::typ(toy_typ_header().into(), &[iana::HeaderParameter::Alg, TYP], parse::<HeaderWithTyp<ToyPayload>>)]
    #[case::x5chain(mock_x5chain_header(NoHeader), &[iana::HeaderParameter::X5Chain], parse::<HeaderWithX5chain>)]
    #[case::all(
        mock_x5chain_header(toy_typ_header()),
        &[iana::HeaderParameter::Alg, TYP, iana::HeaderParameter::X5Chain],
        parse::<HeaderWithX5chain<HeaderWithTyp<ToyPayload>>>
    )]
    fn header_with_critical_parameters_of_its_header_types_is_accepted(
        #[case] header: Header,
        #[case] critical: &[iana::HeaderParameter],
        #[case] parse: fn(Header) -> Result<(), CoseError>,
    ) {
        parse(with_critical(header, critical)).unwrap();
    }

    /// RFC 9052, section 3.1: a critical parameter that is not processed has to lead to rejection of the message.
    #[rstest]
    #[case::alg_without_alg_header(
        HeaderWithAlg::es256().into(),
        &[iana::HeaderParameter::Alg],
        parse::<NoHeader>,
        iana::HeaderParameter::Alg
    )]
    #[case::x5chain_without_x5chain_header(
        mock_x5chain_header(HeaderWithAlg::es256()),
        &[iana::HeaderParameter::Alg, iana::HeaderParameter::X5Chain],
        parse::<HeaderWithAlg>,
        iana::HeaderParameter::X5Chain
    )]
    #[case::other_with_alg_header(
        HeaderWithAlg::es256().into(),
        &[iana::HeaderParameter::Alg, iana::HeaderParameter::X5T],
        parse::<HeaderWithAlg>,
        iana::HeaderParameter::X5T
    )]
    #[case::other_with_typ_header(
        toy_typ_header().into(),
        &[TYP, iana::HeaderParameter::X5T],
        parse::<HeaderWithTyp<ToyPayload>>,
        iana::HeaderParameter::X5T
    )]
    #[case::other_with_x5chain_header(
        mock_x5chain_header(NoHeader),
        &[iana::HeaderParameter::X5Chain, iana::HeaderParameter::X5T],
        parse::<HeaderWithX5chain>,
        iana::HeaderParameter::X5T
    )]
    #[case::other_with_all(
        mock_x5chain_header(toy_typ_header()),
        &[iana::HeaderParameter::X5T, iana::HeaderParameter::X5Chain],
        parse::<HeaderWithX5chain<HeaderWithTyp<ToyPayload>>>,
        iana::HeaderParameter::X5T
    )]
    fn header_with_critical_parameter_that_is_not_processed_is_rejected(
        #[case] header: Header,
        #[case] critical: &[iana::HeaderParameter],
        #[case] parse: fn(Header) -> Result<(), CoseError>,
        #[case] rejected: iana::HeaderParameter,
    ) {
        assert_matches!(
            parse(with_critical(header, critical)),
            Err(CoseError::UnsupportedCriticalHeader(label)) if label == rejected.into()
        );
    }
}

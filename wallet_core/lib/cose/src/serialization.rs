use ciborium::value::Value;
use coset::AsCborValue;
use coset::Header;
use error_category::ErrorCategory;
use serde::Deserialize;
use serde::Serialize;
use serde::de;
use serde::de::DeserializeOwned;
use serde::de::Deserializer;
use serde::ser;
use serde::ser::Serializer;

use crate::Cose;
use crate::CoseError;
use crate::SignedCose;
use crate::UnverifiedCose;

#[derive(thiserror::Error, Debug, ErrorCategory)]
#[category(pd)]
pub enum CborError {
    #[error("deserialization failed: {0}")]
    Deserialization(#[from] ciborium::de::Error<std::io::Error>),
    #[error("serialization failed: {0}")]
    Serialization(#[from] ciborium::ser::Error<std::io::Error>),
    #[error("deserialization failed: data found after the CBOR data item")]
    #[category(critical)]
    TrailingData,
}

/// Deserialize a single CBOR data item, rejecting any data that follows it.
pub fn cbor_deserialize<T: DeserializeOwned>(mut bytes: &[u8]) -> Result<T, CborError> {
    let value = ciborium::de::from_reader(&mut bytes)?;
    if !bytes.is_empty() {
        return Err(CborError::TrailingData);
    }

    Ok(value)
}

pub fn cbor_serialize<T: Serialize>(value: &T) -> Result<Vec<u8>, CborError> {
    let mut bytes = Vec::new();
    ciborium::ser::into_writer(value, &mut bytes)?;
    Ok(bytes)
}

pub(crate) fn serialize_as_cbor_value<T: Clone + AsCborValue, S: Serializer>(
    value: &T,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    value
        .clone()
        .to_cbor_value()
        .map_err(ser::Error::custom)?
        .serialize(serializer)
}

pub(crate) fn deserialize_as_cbor_value<'de, T: AsCborValue, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<T, D::Error> {
    T::from_cbor_value(Value::deserialize(deserializer)?).map_err(de::Error::custom)
}

impl<C, T, P, U> Serialize for UnverifiedCose<C, T, P, U>
where
    C: AsCborValue + Clone,
{
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serialize_as_cbor_value(self.as_ref(), serializer)
    }
}

impl<C, T, P, U> Serialize for SignedCose<C, T, P, U>
where
    C: AsCborValue + Clone,
{
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serialize_as_cbor_value(self.as_ref(), serializer)
    }
}

impl<'de, C, T, P, U> Deserialize<'de> for UnverifiedCose<C, T, P, U>
where
    C: AsCborValue + Cose,
    P: TryFrom<Header, Error = CoseError>,
    U: TryFrom<Header, Error = CoseError>,
{
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::try_new(deserialize_as_cbor_value::<C, _>(deserializer)?).map_err(de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;

    use serde::Deserialize;
    use serde::Serialize;

    use super::CborError;
    use super::cbor_deserialize;
    use super::cbor_serialize;

    #[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
    struct ToyMessage {
        string: String,
    }

    fn toy_message() -> ToyMessage {
        ToyMessage {
            string: "Hello, world!".to_owned(),
        }
    }

    #[test]
    fn cbor_deserialize_reads_a_single_data_item() {
        let bytes = cbor_serialize(&toy_message()).unwrap();

        let decoded: ToyMessage = cbor_deserialize(bytes.as_slice()).unwrap();

        assert_eq!(decoded, toy_message());
    }

    #[test]
    fn cbor_deserialize_rejects_data_after_the_data_item() {
        let mut bytes = cbor_serialize(&toy_message()).unwrap();
        bytes.push(0);

        let result = cbor_deserialize::<ToyMessage>(bytes.as_slice());

        assert_matches!(result, Err(CborError::TrailingData));
    }
}
